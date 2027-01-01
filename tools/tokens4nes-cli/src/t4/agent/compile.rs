//! Turns tool and agent files into checked tables (docs/agent-kit.md, sections 3.6, 3.15 and 5).

use super::layout::*;
use super::machines::Machine;
use super::policy::RuleLine;
use super::save::CLAIM_SESSIONS;
use super::source::{Block, Finding, Line, Source, read, suggest};
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct Tool {
    pub entry: ToolEntry,
    pub name: String,
    pub title: String,
    /// The question of a lasting tool.
    pub asks: String,
    pub routine: String,
}

impl Tool {
    pub fn class(&self) -> u8 {
        self.entry.flags & tool_flag::CLASS
    }

    /// Kinds of the results, low half first.
    pub fn gives(&self) -> impl Iterator<Item = u8> {
        [self.entry.gives & 15, self.entry.gives >> 4]
            .into_iter()
            .filter(|kind| *kind != 0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct RoleInfo {
    pub entry: Role,
    pub word: String,
    pub name: String,
    /// Positions in the tool table, in the role's own order.
    pub tools: Vec<usize>,
    pub beliefs: Vec<String>,
    /// How each kind of post looks or sounds.
    pub poses: Vec<(u8, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct GoalInfo {
    pub entry: Goal,
    pub name: String,
    pub slots: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub tools: Vec<Tool>,
    pub roles: Vec<RoleInfo>,
    pub goals: Vec<GoalInfo>,
    pub rules: Rc<[RuleLine]>,
    /// Line number 1 is the first.
    pub lines: Vec<(String, String)>,
    /// Named small choices, such as places.
    pub words: Vec<(String, u8)>,
}

/// One compiled table: name, bytes, and bytes per row.
pub struct Table {
    pub name: &'static str,
    pub bytes: Vec<u8>,
    pub row: usize,
}

const KINDS: [(&str, u8); 9] = [
    ("number", slot_kind::NUMBER),
    ("text", slot_kind::TEXT),
    ("day", slot_kind::DAY),
    ("choice", slot_kind::CHOICE),
    ("item", slot_kind::ITEM),
    ("place", slot_kind::ITEM),
    ("fact", slot_kind::FACT),
    ("wide", slot_kind::WIDE),
    ("nothing", 0),
];
const CLASSES: [(&str, u8); 4] = [
    ("pure", effect::PURE),
    ("read", effect::READ),
    ("session", effect::SESSION),
    ("lasting", effect::LASTING),
];
const EFFECT_FLAGS: [(&str, u8); 5] = [
    ("erases", tool_flag::ERASES),
    ("undo", tool_flag::UNDO),
    ("cancel", tool_flag::CANCEL),
    ("early", tool_flag::EARLY),
    ("sound", tool_flag::SOUND),
];
const POSTS: [(&str, u8); 6] = [
    ("claim", post::CLAIM),
    ("object", post::OBJECT),
    ("offer", post::OFFER),
    ("support", post::SUPPORT),
    ("ask", post::ASK),
    ("withdraw", post::WITHDRAWN),
];
const FIELDS: [(&str, u8); 20] = [
    ("plan", field::PLAN),
    ("inputs", field::INPUTS),
    ("round", field::ROUND),
    ("posted", field::POSTED),
    ("ruling", field::RULED),
    ("last-tool", field::LAST_TOOL),
    ("last-result", field::LAST_RESULT),
    ("mood", field::MOOD),
    ("pose", field::POSE),
    ("target", field::TARGET),
    ("patience", field::PATIENCE),
    ("flags", field::FLAGS),
    ("said", field::SAID),
    ("claims", field::POSTS + post::CLAIM),
    ("objections", field::POSTS + post::OBJECT),
    ("offers", field::POSTS + post::OFFER),
    ("supports", field::POSTS + post::SUPPORT),
    ("asks", field::POSTS + post::ASK),
    ("rulings", field::POSTS + post::RULING),
    ("withdrawals", field::POSTS + post::WITHDRAWN),
];
const COMPARE: [(&str, u8); 4] = [
    ("is", compare::IS),
    ("not", compare::NOT),
    ("below", compare::BELOW),
    ("at-least", compare::AT_LEAST),
];
const VALUES: [(&str, u8); 9] = [
    ("no", 0),
    ("yes", 1),
    ("made", 1),
    ("ready", 1),
    ("waiting", plan_is::WAITING),
    ("finished", plan_is::FINISHED),
    ("failed", plan_is::FAILED),
    ("nothing", 0),
    ("nobody", limit::NOBODY),
];

fn lookup(list: &[(&'static str, u8)], word: &str) -> Option<u8> {
    list.iter()
        .find(|(name, _)| *name == word)
        .map(|(_, value)| *value)
}

fn names(list: &[(&'static str, u8)]) -> Vec<&'static str> {
    list.iter().map(|(name, _)| *name).collect()
}

fn position(list: &[String], word: &str) -> Option<u8> {
    list.iter().position(|name| name == word).map(|at| at as u8)
}

/// The kit's own tool for posting on a board. Every program has it.
fn post_tool() -> Tool {
    let entry = ToolEntry {
        number: limit::KIT_POST,
        flags: effect::SESSION,
        count: 4,
        takes: [slot_kind::CHOICE; 4],
        slices: 1,
        ..ToolEntry::default()
    };
    Tool {
        entry,
        name: "post".into(),
        title: "Post".into(),
        routine: "kit_post".into(),
        ..Tool::default()
    }
}

struct Compiler<'a> {
    machine: &'a Machine,
    path: &'a str,
    tools_path: &'a str,
    program: Program,
    rules: Vec<RuleLine>,
    findings: Vec<Finding>,
}

pub fn compile(
    machine: &Machine,
    tools: Source,
    agents: &[Source],
) -> Result<Program, Vec<Finding>> {
    let program = Program {
        tools: vec![post_tool()],
        roles: Vec::new(),
        goals: Vec::new(),
        rules: Rc::new([]),
        lines: Vec::new(),
        words: Vec::new(),
    };
    let (rules, findings) = (Vec::new(), Vec::new());
    let mut c = Compiler {
        machine,
        path: tools.path,
        tools_path: tools.path,
        program,
        rules,
        findings,
    };
    for block in read(tools, "tools").map_err(|finding| vec![finding])? {
        c.tool(&block);
    }
    let mut files = Vec::new();
    for source in agents {
        files.push((
            source.path,
            read(*source, "agent").map_err(|finding| vec![finding])?,
        ));
    }
    // Names first, so that a rule may use a line or a role that is written further down.
    for (path, blocks) in &files {
        c.path = path;
        blocks.iter().for_each(|block| c.declare(block));
    }
    for (path, blocks) in &files {
        c.path = path;
        let mut role = None;
        for block in blocks {
            match block.head.word(0) {
                "role" => role = c.role(block),
                "goal" => c.goal(block, role),
                "line" => {}
                word => c.unknown(&block.head, word, &["role", "goal", "line"]),
            }
        }
    }
    c.finish()
}

impl Compiler<'_> {
    fn report(
        &mut self,
        rule: &'static str,
        line: &Line,
        shows: impl Into<String>,
        fix: impl Into<String>,
    ) {
        self.findings
            .push(Finding::new(rule, self.path, line, shows, fix));
    }

    fn unknown(&mut self, line: &Line, word: &str, known: &[&str]) {
        let fix = suggest(word, known.iter().copied());
        self.report(
            "agent.word-unknown",
            line,
            format!("\"{word}\" is not a word this line knows"),
            fix,
        );
    }

    fn code(&mut self, line: &Line, word: &str, list: &[(&'static str, u8)]) -> u8 {
        lookup(list, word).unwrap_or_else(|| {
            self.unknown(line, word, &names(list));
            0
        })
    }

    fn number(&mut self, line: &Line, word: &str, most: u16) -> u16 {
        word.parse()
            .ok()
            .filter(|number| *number <= most)
            .unwrap_or_else(|| {
                let shows = format!("\"{word}\" is not a number from 0 to {most}");
                self.report(
                    "agent.number",
                    line,
                    shows,
                    format!("Write a number up to {most}."),
                );
                0
            })
    }

    /// Text that will be drawn must fit one line and use letters the font has.
    fn shown(&mut self, line: &Line, text: &str) {
        let columns = self.machine.columns;
        if text.len() > columns {
            let shows = format!(
                "{} letters, and a {} line holds {columns}",
                text.len(),
                self.machine.name
            );
            self.report(
                "agent.line-too-wide",
                line,
                shows,
                format!("Cut {} letters.", text.len() - columns),
            );
        }
        if let Some(letter) = text.chars().find(|c| !(' '..='~').contains(c)) {
            let shows = format!("the font has no {letter:?}");
            self.report(
                "agent.letter-missing",
                line,
                shows,
                "Use plain letters, digits and marks.",
            );
        }
    }

    fn tool(&mut self, block: &Block) {
        let head = &block.head;
        if head.word(0) == "word" {
            let number = self.number(head, head.word(2), 127) as u8;
            self.program.words.push((head.word(1).into(), number));
            return;
        }
        if head.word(0) != "tool" {
            return self.unknown(head, head.word(0), &["tool", "word"]);
        }
        let number = self.number(head, head.word(2), 255) as u8;
        let taken = |tool: &Tool| tool.entry.number == number || tool.name == head.word(1);
        if !matches!(number, 10..=28 | 128..=191) {
            let fix = "Use 10 to 28 for the shared tools and 128 to 191 for your own.";
            self.report(
                "agent.number",
                head,
                format!("tool number {number} is reserved"),
                fix,
            );
        } else if self.program.tools.iter().any(taken) {
            self.report(
                "agent.number",
                head,
                "two tools share a name or number",
                "Pick a free one.",
            );
        }
        let mut tool = Tool {
            name: head.word(1).into(),
            title: head.quote().into(),
            ..Tool::default()
        };
        tool.entry = ToolEntry {
            number,
            slices: 1,
            ..ToolEntry::default()
        };
        for line in &block.body {
            let rest = line.words.get(1..).unwrap_or(&[]);
            match line.word(0) {
                "takes" | "gives" => {
                    let takes = line.word(0) == "takes";
                    let most = if takes { 4 } else { 2 };
                    if rest.len() > most {
                        let fix = format!("Use at most {most}.");
                        self.report(
                            "agent.arguments",
                            line,
                            format!("{} values", rest.len()),
                            fix,
                        );
                    }
                    let kinds: Vec<u8> = rest
                        .iter()
                        .take(most)
                        .map(|w| self.code(line, w, &KINDS))
                        .collect();
                    let kinds: Vec<u8> = kinds.into_iter().filter(|kind| *kind != 0).collect();
                    if takes {
                        tool.entry.count = kinds.len() as u8;
                        tool.entry.takes[..kinds.len()].copy_from_slice(&kinds);
                    } else {
                        tool.entry.gives = (0..)
                            .zip(&kinds)
                            .fold(0, |all, (at, kind)| all | kind << (4 * at));
                    }
                }
                "effect" => {
                    tool.entry.flags = self.code(line, line.word(1), &CLASSES);
                    for word in rest.iter().skip(1) {
                        tool.entry.flags |= self.code(line, word, &EFFECT_FLAGS);
                    }
                    if tool.class() >= effect::SESSION && tool.entry.flags & tool_flag::EARLY != 0 {
                        let shows = "a tool that changes something may not run early";
                        self.report("agent.early-lasting", line, shows, "Remove \"early\".");
                    }
                }
                "slices" => tool.entry.slices = self.number(line, line.word(1), 255).max(1) as u8,
                "retries" => tool.entry.retries = self.number(line, line.word(1), 255) as u8,
                "asks" => {
                    self.shown(line, line.quote());
                    tool.asks = line.quote().into();
                }
                "runs" => tool.routine = line.word(1).into(),
                word => self.unknown(
                    line,
                    word,
                    &[
                        "takes", "gives", "effect", "slices", "retries", "asks", "runs",
                    ],
                ),
            }
        }
        if tool.class() == effect::LASTING && tool.asks.is_empty() {
            let fix = "Add a line: asks \"Save this?\"";
            self.report(
                "agent.lasting-no-question",
                head,
                "a lasting tool needs a question",
                fix,
            );
        }
        if tool.class() >= effect::SESSION && tool.entry.retries > 0 {
            self.report(
                "agent.retry-changes",
                head,
                "only a tool that changes nothing may retry",
                "Remove \"retries\".",
            );
        }
        self.program.tools.push(tool);
    }

    fn declare(&mut self, block: &Block) {
        let head = &block.head;
        match head.word(0) {
            "line" => {
                self.shown(head, head.quote());
                self.program
                    .lines
                    .push((head.word(1).into(), head.quote().into()));
            }
            "role" => {
                let mut number = self.program.roles.len() as u16;
                if let Some(line) = block.body.iter().find(|line| line.word(0) == "number") {
                    number = self.number(line, line.word(1), 15);
                }
                if self
                    .program
                    .roles
                    .iter()
                    .any(|role| u16::from(role.entry.number) == number)
                {
                    let fix = "Give one of them another number from 0 to 15.";
                    self.report(
                        "agent.role-twice",
                        head,
                        format!("two roles have number {number}"),
                        fix,
                    );
                }
                let entry = Role {
                    number: number as u8,
                    ..Role::default()
                };
                let (word, name) = (head.word(1).into(), head.quote().into());
                self.program.roles.push(RoleInfo {
                    entry,
                    word,
                    name,
                    ..RoleInfo::default()
                });
                let (count, room) = (self.program.roles.len(), self.machine.agents);
                if count > room {
                    let need = count * Agent::SIZE;
                    let shows = format!(
                        "{count} agents need {need} bytes, and {} keeps {room}",
                        self.machine.name
                    );
                    self.report("agent.ram", head, shows, "Remove a role.");
                }
            }
            _ => {}
        }
    }

    fn tool_list(&mut self, line: &Line) -> Vec<usize> {
        let mut found = Vec::new();
        for word in &line.words[1..] {
            match self
                .program
                .tools
                .iter()
                .position(|tool| tool.name == *word)
            {
                Some(at) => found.push(at),
                None => {
                    let fix = suggest(
                        word,
                        self.program.tools.iter().map(|tool| tool.name.as_str()),
                    );
                    let shows = format!("\"{word}\" is not in {}", self.tools_path);
                    self.report("agent.tool-unknown", line, shows, fix);
                }
            }
        }
        found
    }

    /// Fills the role that `declare` made and returns its position.
    fn role(&mut self, block: &Block) -> Option<usize> {
        let at = self
            .program
            .roles
            .iter()
            .position(|role| role.word == block.head.word(1))?;
        let mut role = self.program.roles[at].clone();
        (
            role.entry.steps,
            role.entry.ticks,
            role.entry.claim_sessions,
        ) = (self.machine.steps, 900, CLAIM_SESSIONS);
        let mut standing = None;
        for line in &block.body {
            match line.word(0) {
                "number" => {}
                "says" => {
                    self.shown(line, line.quote());
                    self.program
                        .lines
                        .push((format!("{}-says", role.word), line.quote().into()));
                    role.entry.says = self.program.lines.len() as u8;
                }
                "label" if line.word(1) != "rules" => {
                    let fix = "Write: label rules";
                    self.report(
                        "agent.label",
                        line,
                        "authored rules are always called rules",
                        fix,
                    );
                }
                "label" => {}
                "tools" => role.tools = self.tool_list(line),
                "standing" => standing = Some(line),
                "limit" => {
                    for pair in line.words[1..].chunks(2) {
                        let amount = pair.get(1).map_or("", String::as_str);
                        match pair[0].as_str() {
                            "steps" => {
                                let steps = self.number(line, amount, 255);
                                let most = self.machine.steps;
                                if steps == 0 || steps > most.into() {
                                    let shows =
                                        format!("{} allows 1 to {most} steps", self.machine.name);
                                    self.report(
                                        "agent.too-many-steps",
                                        line,
                                        shows,
                                        format!("Use {most} or less."),
                                    );
                                }
                                role.entry.steps = steps as u8;
                            }
                            "ticks" => role.entry.ticks = self.number(line, amount, u16::MAX),
                            "question" => {
                                role.entry.question_ticks = self.number(line, amount, u16::MAX)
                            }
                            word => self.unknown(line, word, &["steps", "ticks", "question"]),
                        }
                    }
                }
                "claims" => {
                    role.entry.claim_sessions = self.number(line, line.word(2), 255) as u8;
                    if role.entry.claim_sessions == 0 {
                        let fix = "Write: claims expire 3";
                        self.report("agent.claim-no-expiry", line, "a guess must expire", fix);
                    }
                }
                "beliefs" => role.beliefs = line.words[1..].to_vec(),
                "pose" | "sound" | "color" => {
                    let kind = self.code(line, line.word(1), &POSTS);
                    role.poses
                        .push((kind, format!("{} {}", line.word(0), line.word(2))));
                }
                word => {
                    let known = [
                        "number", "says", "label", "tools", "standing", "limit", "claims",
                        "beliefs", "pose", "sound", "color",
                    ];
                    self.unknown(line, word, &known);
                }
            }
        }
        role.entry.tool_count = role.tools.len() as u8;
        if role.tools.len() > 32 {
            let shows = format!("{} tools, and a card has room for 32", role.tools.len());
            self.report("agent.ram", &block.head, shows, "Remove some tools.");
            role.tools.truncate(32);
        }
        if let Some(line) = standing {
            for tool in self.tool_list(line) {
                if self.program.tools[tool].entry.flags & tool_flag::ERASES != 0 {
                    let fix = "Remove it. Erasing always asks.";
                    self.report(
                        "agent.standing-erase",
                        line,
                        "standing consent can not cover erasing",
                        fix,
                    );
                }
                match role.tools.iter().position(|own| *own == tool) {
                    Some(bit) => role.entry.standing[bit / 8] |= 1 << (bit % 8),
                    None => self.report(
                        "agent.tool-unknown",
                        line,
                        "the role does not have this tool",
                        "Add it to \"tools\".",
                    ),
                }
            }
        }
        for tool in &role.tools {
            self.program.tools[*tool].entry.roles |= 1 << role.entry.number;
        }
        self.program.roles[at] = role;
        Some(at)
    }

    fn goal(&mut self, block: &Block, role: Option<usize>) {
        let head = &block.head;
        let Some(role) = role else {
            return self.report(
                "agent.syntax",
                head,
                "a goal needs a role above it",
                "Write the role first.",
            );
        };
        let number = self.program.goals.len() as u8 + 1;
        let mut goal = GoalInfo {
            name: head.word(1).into(),
            ..GoalInfo::default()
        };
        goal.entry = Goal {
            number,
            role: self.program.roles[role].entry.number,
            ..Goal::default()
        };
        if let Some(line) = block.body.iter().find(|line| line.word(0) == "slots") {
            goal.slots = line.words[1..].to_vec();
            goal.entry.slots = goal.slots.len() as u8;
            if goal.slots.len() > self.machine.slots {
                let shows = format!("{} has {} slots", self.machine.name, self.machine.slots);
                self.report("agent.ram", line, shows, "Use fewer slots.");
            }
        }
        let first = self.rules.len();
        for line in &block.body {
            match (line.word(0), line.word(1)) {
                ("slots", _) => {}
                ("done", "when") => {
                    goal.entry.done = self.condition(line, &line.words[2..], &goal, role)
                }
                ("rule", _) => {
                    if let Some(rule) = self.rule(line, &goal, role) {
                        self.reachable(line, first, &rule);
                        self.rules.push(rule);
                    }
                }
                (word, _) => self.unknown(line, word, &["slots", "done", "rule"]),
            }
        }
        if goal.entry.done == [0; 3] {
            let fix = "Add a line: done when plan finished";
            self.report(
                "agent.goal-no-end",
                head,
                "nothing says when this goal is met",
                fix,
            );
        }
        if self.rules[first..]
            .iter()
            .any(|line| line.rule.tool == row::DONE)
        {
            goal.entry.flags |= goal_flag::LAST_WORD;
        }
        self.program.goals.push(goal);
    }

    /// An earlier rule with the same conditions, or fewer, always wins.
    fn reachable(&mut self, line: &Line, first: usize, new: &RuleLine) {
        let covers = |condition: &[u8; 3]| {
            condition[0] == field::ALWAYS || [new.rule.first, new.rule.second].contains(condition)
        };
        let old = self.rules[first..]
            .iter()
            .find(|old| covers(&old.rule.first) && covers(&old.rule.second));
        if let Some(why) = old.map(|old| old.why) {
            let shows = format!("line {why} always matches first");
            self.report(
                "agent.rule-unreachable",
                line,
                shows,
                "Move this rule up or remove it.",
            );
        }
    }

    fn rule(&mut self, line: &Line, goal: &GoalInfo, role: usize) -> Option<RuleLine> {
        let Some(arrow) = line.words.iter().position(|word| word == "->") else {
            self.report(
                "agent.syntax",
                line,
                "a rule needs ->",
                "Write: rule else -> pass",
            );
            return None;
        };
        let conditions: Vec<&[String]> = line.words[1..arrow].split(|word| word == "and").collect();
        if conditions.len() > 2 {
            self.report(
                "agent.syntax",
                line,
                "a rule has at most two conditions",
                "Split it into two rules.",
            );
        }
        let first = self.condition(line, conditions[0], goal, role);
        let second = conditions
            .get(1)
            .map_or([0; 3], |words| self.condition(line, words, goal, role));
        let action = &line.words[arrow + 1..];
        let (tool, args, count) = self.action(line, action, goal, role)?;
        let rule = Rule {
            goal: goal.entry.number,
            first,
            second,
            tool,
            args,
        };
        Some(RuleLine {
            rule,
            why: line.number as u16,
            count,
        })
    }

    /// `FIELD VALUE`, `FIELD COMPARE VALUE`, `input missing any` or `else`.
    fn condition(
        &mut self,
        line: &Line,
        words: &[String],
        goal: &GoalInfo,
        role: usize,
    ) -> [u8; 3] {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let (name, compare, value) = match words[..] {
            ["else"] => return [0; 3],
            ["input", "missing", "any"] => return [field::MISSING, compare::AT_LEAST, 1],
            [name, value] => (name, compare::IS, value),
            [name, compare, value] => (name, self.code(line, compare, &COMPARE), value),
            _ => {
                let fix = "Write: FIELD VALUE, or FIELD is VALUE";
                self.report(
                    "agent.syntax",
                    line,
                    "this condition has the wrong number of words",
                    fix,
                );
                return [0; 3];
            }
        };
        let beliefs = &self.program.roles[role].beliefs;
        let found = position(&goal.slots, name)
            .map(|at| field::SLOT + at)
            .or_else(|| position(beliefs, name).map(|at| field::BELIEF + at))
            .or_else(|| lookup(&FIELDS, name));
        let Some(field) = found else {
            let own = goal
                .slots
                .iter()
                .chain(beliefs)
                .cloned()
                .collect::<Vec<_>>();
            let known: Vec<&str> = own
                .iter()
                .map(String::as_str)
                .chain(names(&FIELDS))
                .collect();
            self.unknown(line, name, &known);
            return [0; 3];
        };
        let signed = value.parse::<i8>().ok().filter(|_| field == field::MOOD);
        let plain = signed.map(|n| n as u8).or_else(|| value.parse().ok());
        let tool = || {
            self.program
                .tools
                .iter()
                .find(|tool| tool.name == value)
                .map(|t| t.entry.number)
        };
        let Some(value) = plain.or_else(|| self.word(value)).or_else(tool) else {
            let own = self.program.words.clone();
            let known: Vec<&str> = own
                .iter()
                .map(|w| w.0.as_str())
                .chain(names(&VALUES))
                .collect();
            self.unknown(line, value, &known);
            return [0; 3];
        };
        [field, compare, value]
    }

    /// The maker's own words win over the built-in ones, then role names.
    fn word(&self, word: &str) -> Option<u8> {
        let own = self
            .program
            .words
            .iter()
            .find(|(name, _)| name == word)
            .map(|(_, value)| *value);
        let role = || {
            self.program
                .roles
                .iter()
                .position(|role| role.word == word)
                .map(|at| at as u8)
        };
        own.or_else(|| lookup(&VALUES, word)).or_else(role)
    }

    /// The tool byte of a row, its arguments, and how many there are.
    fn action(
        &mut self,
        line: &Line,
        words: &[String],
        goal: &GoalInfo,
        role: usize,
    ) -> Option<(u8, [u8; 4], u8)> {
        let word = |at: usize| words.get(at).map_or("", String::as_str);
        let code = match word(0) {
            "pass" => return Some((row::PASS, [0; 4], 0)),
            "done" => return Some((row::DONE, [0; 4], 0)),
            "call" if word(1) == "plan" => return Some((row::PLAN, [0; 4], 0)),
            "call" => return self.call(line, words, goal, role),
            "say" => row::SAY,
            "ask" => row::ASK,
            "cannot" => row::CANNOT,
            other => {
                self.unknown(
                    line,
                    other,
                    &["call", "say", "ask", "done", "cannot", "pass"],
                );
                return None;
            }
        };
        let lines: Vec<String> = self
            .program
            .lines
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        let Some(at) = position(&lines, word(1)) else {
            self.unknown(
                line,
                word(1),
                &lines.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            return None;
        };
        Some((code, [at + 1, 0, 0, 0], 0))
    }

    fn call(
        &mut self,
        line: &Line,
        words: &[String],
        goal: &GoalInfo,
        role: usize,
    ) -> Option<(u8, [u8; 4], u8)> {
        let name = words.get(1).map_or("", String::as_str);
        let owned = self.program.roles[role].tools.clone();
        let Some(tool) = owned
            .iter()
            .map(|at| &self.program.tools[*at])
            .find(|tool| tool.name == name)
        else {
            let fix = suggest(
                name,
                owned.iter().map(|at| self.program.tools[*at].name.as_str()),
            );
            self.report(
                "agent.tool-unknown",
                line,
                format!("this role has no tool \"{name}\""),
                fix,
            );
            return None;
        };
        let (entry, given) = (tool.entry, &words[2..]);
        if given.len() != usize::from(entry.count) {
            let shows = format!(
                "\"{name}\" takes {} values, and {} are here",
                entry.count,
                given.len()
            );
            self.report("agent.arguments", line, shows, "Give exactly that many.");
            return None;
        }
        let mut args = [0; 4];
        for (at, word) in given.iter().enumerate() {
            let kind = (entry.number == limit::KIT_POST && at == 0)
                .then(|| lookup(&POSTS, word))
                .flatten();
            let choice = kind
                .or_else(|| word.parse().ok().filter(|n| *n < 128))
                .or_else(|| self.word(word));
            args[at] = match (position(&goal.slots, word), choice) {
                (Some(slot), _) => slot,
                (None, Some(value)) if entry.takes[at] == slot_kind::CHOICE => {
                    limit::FIRST_CHOICE | value
                }
                (None, Some(_)) => {
                    let shows = format!("\"{name}\" wants a slot here, not a written value");
                    self.report(
                        "agent.arguments",
                        line,
                        shows,
                        "Name one of the goal's slots.",
                    );
                    return None;
                }
                (None, None) => {
                    self.unknown(
                        line,
                        word,
                        &goal.slots.iter().map(String::as_str).collect::<Vec<_>>(),
                    );
                    return None;
                }
            };
        }
        // A disagreement that can only be read in text fails the fun test.
        if entry.number == limit::KIT_POST && args[0] >= limit::FIRST_CHOICE {
            let kind = args[0] & 127;
            if !self.program.roles[role]
                .poses
                .iter()
                .any(|pose| pose.0 == kind)
            {
                let shows = format!(
                    "\"{}\" has no pose, sound or color for this",
                    self.program.roles[role].word
                );
                let fix = format!("Add to the role: pose {} NAME", words[2]);
                self.report("agent.silent-disagreement", line, shows, fix);
            }
        }
        Some((entry.number, args, entry.count))
    }

    fn finish(mut self) -> Result<Program, Vec<Finding>> {
        if !self.findings.is_empty() {
            return Err(self.findings);
        }
        self.program.rules = self.rules.into();
        let mut at = 0;
        for (index, tool) in (0..).zip(&mut self.program.tools) {
            (tool.entry.routines, tool.entry.name) = (index, at);
            at += tool.title.len() as u16 + 1;
        }
        for role in &mut self.program.roles {
            role.entry.name = at;
            at += role.name.len() as u16 + 1;
        }
        Ok(self.program)
    }
}

impl Program {
    pub fn tool(&self, number: u8) -> Option<&Tool> {
        self.tools.iter().find(|tool| tool.entry.number == number)
    }

    pub fn role(&self, number: u8) -> Option<&RoleInfo> {
        self.roles.iter().find(|role| role.entry.number == number)
    }

    pub fn goal(&self, number: u8) -> Option<&GoalInfo> {
        self.goals.iter().find(|goal| goal.entry.number == number)
    }

    pub fn goal_of(&self, role: u8, name: &str) -> Option<u8> {
        let found = self
            .goals
            .iter()
            .find(|goal| goal.entry.role == role && goal.name == name);
        found.map(|goal| goal.entry.number)
    }

    /// Line 0 is "no line".
    pub fn line(&self, number: u8) -> Option<&str> {
        let at = usize::from(number).checked_sub(1)?;
        self.lines.get(at).map(|(_, text)| text.as_str())
    }

    pub fn word_for(&self, value: u8) -> Option<&str> {
        self.words
            .iter()
            .find(|(_, number)| *number == value)
            .map(|(name, _)| name.as_str())
    }

    /// Everything a machine puts in ROM, in order.
    pub fn tables(&self) -> Vec<Table> {
        let table = |name, row, bytes| Table { name, bytes, row };
        let rows = |rows: Vec<Vec<u8>>| rows.concat();
        let ended = |text: &str| [text.as_bytes(), &[0]].concat();
        let titles = self.tools.iter().map(|tool| ended(&tool.title));
        let role_names = self.roles.iter().map(|role| ended(&role.name));
        let numbers = |role: &RoleInfo| {
            role.tools
                .iter()
                .map(|at| self.tools[*at].entry.number)
                .collect()
        };
        vec![
            table(
                "tools",
                ToolEntry::SIZE,
                rows(
                    self.tools
                        .iter()
                        .map(|t| t.entry.encode().to_vec())
                        .collect(),
                ),
            ),
            table(
                "roles",
                Role::SIZE,
                rows(
                    self.roles
                        .iter()
                        .map(|r| r.entry.encode().to_vec())
                        .collect(),
                ),
            ),
            table(
                "role_tools",
                16,
                rows(self.roles.iter().map(numbers).collect()),
            ),
            table(
                "goals",
                Goal::SIZE,
                rows(
                    self.goals
                        .iter()
                        .map(|g| g.entry.encode().to_vec())
                        .collect(),
                ),
            ),
            table(
                "rules",
                Rule::SIZE,
                rows(
                    self.rules
                        .iter()
                        .map(|r| r.rule.encode().to_vec())
                        .collect(),
                ),
            ),
            table(
                "rule_lines",
                2,
                rows(
                    self.rules
                        .iter()
                        .map(|r| r.why.to_le_bytes().to_vec())
                        .collect(),
                ),
            ),
            table("names", 16, rows(titles.chain(role_names).collect())),
            table(
                "lines",
                16,
                rows(self.lines.iter().map(|line| ended(&line.1)).collect()),
            ),
        ]
    }

    /// The agent set checksum in a trace header.
    pub fn checksum(&self) -> u16 {
        crc16(
            &self
                .tables()
                .into_iter()
                .flat_map(|table| table.bytes)
                .collect::<Vec<_>>(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::machines::{C64, NES};
    use super::*;

    const TOOLS: &str = "t4 tools 1
word shed 2
tool divide 13 \"Divide\"
  takes number number
  gives number number
  effect pure
  runs tool_divide
tool note 18 \"Save a note\"
  takes text
  effect lasting
  asks \"Save this note?\"
  runs tool_note
tool walk 130 \"Walk\"
  takes choice
  effect session
  runs tool_walk
tool burn 131 \"Burn it\"
  effect lasting erases
  asks \"Erase it all?\"
  runs tool_burn
";
    const AGENT: &str = "t4 agent 1
role dot \"Dot\"
  tools divide note walk burn post
  limit steps 6 ticks 900
  pose ask lean
goal help
  slots one two
  done when plan finished
  rule one is 3 and two below 9 -> call divide one two
  rule mood below -2 -> call walk shed
  rule else -> cannot sorry
line sorry \"I can not.\"
";

    fn build(tools: &str, agent: &str) -> Result<Program, Vec<Finding>> {
        let tools = Source {
            path: "desk.tools",
            text: tools,
        };
        compile(
            &NES,
            tools,
            &[Source {
                path: "dot.agent",
                text: agent,
            }],
        )
    }

    #[test]
    fn a_good_program_compiles_to_the_documented_rows() {
        let program = build(TOOLS, AGENT).unwrap();
        let rows: Vec<[u8; 12]> = program
            .rules
            .iter()
            .map(|line| line.rule.encode())
            .collect();
        assert_eq!(
            rows[0],
            [1, field::SLOT, 0, 3, field::SLOT + 1, 2, 9, 13, 0, 1, 0, 0]
        );
        assert_eq!(
            rows[1],
            [1, field::MOOD, 2, 254, 0, 0, 0, 130, 130, 0, 0, 0]
        );
        assert_eq!(rows[2], [1, 0, 0, 0, 0, 0, 0, row::CANNOT, 1, 0, 0, 0]);
        assert_eq!(program.rules[0].why, 9);
        let divide = program.tool(13).unwrap().entry.encode();
        assert_eq!(divide[..10], [13, 0, 2, 0x11, 1, 1, 0, 0, 1, 0]);
        assert_eq!(divide[14..], [1, 0]);
    }

    /// Change one thing in a good file and expect one named error.
    #[test]
    fn every_planted_mistake_is_named() {
        let both = |tools: (&str, &str), agent: (&str, &str)| {
            assert!(
                TOOLS.contains(tools.0) && AGENT.contains(agent.0),
                "{tools:?} {agent:?}"
            );
            build(
                &TOOLS.replace(tools.0, tools.1),
                &AGENT.replace(agent.0, agent.1),
            )
        };
        let tool = |from, to| both((from, to), ("t4", "t4"));
        let agent = |from, to| both(("t4", "t4"), (from, to));
        let long = "line sorry \"This line has far too many letters\"";
        let cases = [
            ("agent.tool-unknown", agent("divide note", "divde note")),
            (
                "agent.lasting-no-question",
                tool("  asks \"Save this note?\"\n", ""),
            ),
            ("agent.early-lasting", tool("lasting\n", "lasting early\n")),
            (
                "agent.goal-no-end",
                agent("  done when plan finished\n", ""),
            ),
            (
                "agent.rule-unreachable",
                agent("  rule mood", "  rule else -> pass\n  rule mood"),
            ),
            (
                "agent.rule-unreachable",
                agent(
                    "  rule mood",
                    "  rule two below 9 and one is 3 -> pass\n  rule mood",
                ),
            ),
            ("agent.too-many-steps", agent("steps 6", "steps 7")),
            (
                "agent.standing-erase",
                agent("  limit", "  standing burn\n  limit"),
            ),
            (
                "agent.claim-no-expiry",
                agent("  limit", "  claims expire 0\n  limit"),
            ),
            (
                "agent.line-too-wide",
                agent("line sorry \"I can not.\"", long),
            ),
            ("agent.letter-missing", agent("can not", "cann\u{f6}t")),
            (
                "agent.silent-disagreement",
                agent("call walk shed", "call post object 1 3 nobody"),
            ),
            (
                "agent.role-twice",
                agent("line sorry", "role ode \"Ode\"\n  number 0\nline sorry"),
            ),
            (
                "agent.ram",
                agent(
                    "line sorry",
                    "role a \"A\"\nrole b \"B\"\nrole c \"C\"\nline sorry",
                ),
            ),
            ("agent.ram", agent("one two\n", "one two a b c d e f g\n")),
            (
                "agent.word-unknown",
                agent("call walk shed", "call walk shedd"),
            ),
            ("agent.word-unknown", tool("effect pure", "efect pure")),
            ("agent.arguments", agent("divide one two", "divide one")),
            ("agent.arguments", agent("divide one two", "divide one 7")),
            ("agent.number", tool("divide 13", "divide 29")),
            (
                "agent.retry-changes",
                tool("effect session", "effect session\n  retries 2"),
            ),
            ("agent.label", agent("  limit", "  label model\n  limit")),
            ("agent.syntax", agent("t4 agent 1", "t4 agent 2")),
        ];
        for (rule, result) in cases {
            let found: Vec<&str> = result
                .expect_err(rule)
                .iter()
                .map(|finding| finding.rule)
                .collect();
            assert!(found.contains(&rule), "wanted {rule}, found {found:?}");
        }
    }

    #[test]
    fn the_message_has_the_shared_shape() {
        let agent = AGENT.replace("divide note", "divde note");
        let message = build(TOOLS, &agent).unwrap_err()[0].to_string();
        assert_eq!(
            message,
            "agent.tool-unknown
Where        dot.agent:3
Found        tools divde note walk burn post
Shows        \"divde\" is not in desk.tools
Fix          Did you mean \"divide\"?
Again        cargo t4 build"
        );
    }

    #[test]
    fn the_same_files_may_allow_more_on_a_larger_machine() {
        let agent = AGENT.replace("steps 6", "steps 8");
        assert!(build(TOOLS, &agent).is_err());
        assert!(
            compile(
                &C64,
                Source {
                    path: "t",
                    text: TOOLS
                },
                &[Source {
                    path: "a",
                    text: &agent
                }]
            )
            .is_ok()
        );
    }
}
