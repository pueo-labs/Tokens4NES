//! Worked examples: the source files, the small worlds behind them, and a bench to run them on.

pub mod argue;
pub mod desk;
pub mod garden;

use super::compile::{Program, compile};
use super::layout::{Memory, memory_kind, source, state, trust};
use super::machines::{self, Machine};
use super::policy::{Policy, RulePolicy};
use super::save::Saves;
use super::sim::{App, Kit};
use super::source::Source;
use super::trace::Input;
use std::rc::Rc;

pub const DESK_TOOLS: Source = Source {
    path: "agents/desk.tools",
    text: include_str!("desk.tools"),
};
pub const DESK_CASES: Source = Source {
    path: "agents/desk.cases",
    text: include_str!("desk.cases"),
};
const EDITOR: Source = Source {
    path: "agents/editor.agent",
    text: include_str!("editor.agent"),
};
const CLERK: Source = Source {
    path: "agents/clerk.agent",
    text: include_str!("clerk.agent"),
};
const GARDEN_TOOLS: Source = Source {
    path: "agents/garden.tools",
    text: include_str!("garden.tools"),
};
const GARDEN: Source = Source {
    path: "agents/garden.agent",
    text: include_str!("garden.agent"),
};
const ARGUE_TOOLS: Source = Source {
    path: "agents/argue.tools",
    text: include_str!("argue.tools"),
};
const ARGUE: Source = Source {
    path: "agents/argue.agent",
    text: include_str!("argue.agent"),
};

/// Everything a run needs besides its inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    pub example: String,
    pub machine: &'static str,
    pub seed: u16,
    /// Epoch before the first run.
    pub epoch: u16,
    /// Extra slices every tool takes, to test a cancel in the middle of one.
    pub drag: u8,
    /// Notes saved before the run, or the members of a board.
    pub have: Vec<String>,
}

impl Setup {
    pub fn new(example: &str, machine: &'static Machine) -> Self {
        Self {
            example: example.into(),
            machine: machine.name,
            seed: 1,
            epoch: 0,
            drag: 0,
            have: Vec::new(),
        }
    }

    pub fn machine(&self) -> &'static Machine {
        machines::by_name(self.machine).expect("a known machine")
    }

    pub fn program(&self) -> Result<Rc<Program>, String> {
        let (tools, agents) = match self.example.as_str() {
            "desk" => (DESK_TOOLS, EDITOR),
            "first" => (DESK_TOOLS, CLERK),
            "garden" => (GARDEN_TOOLS, GARDEN),
            "argue" => (ARGUE_TOOLS, ARGUE),
            other => return Err(format!("no example named {other}")),
        };
        let all = |findings: Vec<super::source::Finding>| {
            findings
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n\n")
        };
        compile(self.machine(), tools, &[agents])
            .map(Rc::new)
            .map_err(all)
    }

    fn app(&self) -> Box<dyn Example> {
        match self.example.as_str() {
            "garden" => Box::new(garden::Garden::new(self.drag)),
            "argue" => Box::new(argue::Argue::new(&self.have)),
            _ => Box::new(desk::Desk::new(self.drag)),
        }
    }

    /// Battery contents before the run.
    fn saves(&self) -> Saves {
        let mut saves = Saves::new(self.machine());
        if self.example != "argue" {
            for (key, text) in (1_u8..).zip(&self.have) {
                let note = Memory::new(key, memory_kind::TEXT, source::PLAYER, text.as_bytes());
                let note = Memory {
                    trust: trust::CONFIRMED,
                    ..note
                };
                saves
                    .write(note, key.into(), 1)
                    .expect("an example note is well formed");
            }
        }
        saves.changes.clear();
        saves.battery.writes = 0;
        saves
    }

    pub fn bench(&self) -> Result<Bench, String> {
        let rules = Box::new(RulePolicy::new(self.program()?.rules.clone()));
        self.bench_with(rules)
    }

    pub fn bench_with(&self, policy: Box<dyn Policy>) -> Result<Bench, String> {
        self.bench_on(policy, self.saves())
    }

    /// Runs on battery bytes that are already there, as after a power cut.
    pub fn bench_on(&self, policy: Box<dyn Policy>, saves: Saves) -> Result<Bench, String> {
        let mut kit = Kit::new(
            self.program()?,
            self.machine(),
            policy,
            saves,
            self.seed,
            self.epoch,
        );
        let mut app = self.app();
        app.setup(&mut kit.s);
        Ok(Bench { kit, app })
    }
}

/// What the example worlds tell a reader besides the trace.
pub trait Example: App {
    /// What the player saw and heard, one line for each change.
    fn shown(&self) -> &[String];
    /// Called once when a run stops.
    fn ended(&mut self, _: &mut super::sim::State) {}
    /// The final words on screen.
    fn answer(&self, _: &super::sim::State) -> String {
        String::new()
    }
    /// The typed line, which a cancel must not lose.
    fn draft(&self) -> &str {
        ""
    }
}

pub struct Bench {
    pub kit: Kit,
    pub app: Box<dyn Example>,
}

impl Bench {
    pub fn apply(&mut self, input: &Input) {
        match input {
            Input::Begin { agent, goal } => {
                self.kit.begin(*agent, *goal);
            }
            Input::Text(text) => self.kit.read(&mut *self.app, text),
            Input::Pad(level) => self.kit.pad = *level,
            Input::Cue { number, value } => self.kit.cue(&mut *self.app, *number, *value),
        }
    }

    /// One tick, unless the power is gone.
    pub fn step(&mut self) {
        if !self.kit.s.saves.battery.has_power() {
            return;
        }
        let running = self.kit.running();
        self.kit.step(&mut *self.app);
        if running && !self.kit.running() {
            self.app.ended(&mut self.kit.s);
        }
    }

    /// Steps until the run stops, a question waits, or `most` ticks have passed.
    pub fn settle(&mut self, most: u32) {
        for _ in 0..most {
            if !self.kit.running() || self.kit.s.run.state == state::ASK {
                return;
            }
            self.step();
        }
    }

    pub fn start(&mut self, agent: u8, goal: &str) {
        let role = self.kit.s.agents[usize::from(agent)].role;
        let goal = self
            .kit
            .s
            .program
            .goal_of(role, goal)
            .expect("a goal of this role");
        self.kit.begin(agent, goal);
    }

    /// Presses a button for one tick and lets go for one tick.
    pub fn press(&mut self, button: u8) {
        self.kit.pad = button;
        self.step();
        self.kit.pad = 0;
        self.step();
    }

    /// Sends a request and answers its question, if it asks one.
    pub fn request(&mut self, text: &str, button: u8) {
        self.start(0, "answer-request");
        self.kit.read(&mut *self.app, text);
        self.settle(2000);
        if self.kit.s.run.state == state::ASK {
            self.step();
            self.press(button);
            self.settle(2000);
        }
    }

    /// Lets a whole board talk until its referee closes it.
    pub fn argue(&mut self) {
        while self.kit.s.board.is_open() {
            let agent = self.kit.s.board.head.turn;
            let role = self.kit.s.agents[usize::from(agent)].role;
            let goal = self
                .kit
                .s
                .program
                .goals
                .iter()
                .find(|goal| goal.entry.role == role);
            let goal = goal.expect("a goal of this role").entry.number;
            self.kit.begin(agent, goal);
            self.settle(2000);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_builds_for_the_machines_it_is_meant_for() {
        use machines::*;
        let meant: [(&str, &[&Machine]); 4] = [
            ("desk", &[&C64, &SNES, &AMIGA]),
            ("first", &[&NES, &C64, &SNES, &AMIGA, &GBA]),
            ("garden", &[&NES, &C64, &SNES, &AMIGA, &GBA]),
            ("argue", &[&C64, &SNES, &AMIGA, &GBA]),
        ];
        for (example, list) in meant {
            for machine in list {
                let setup = Setup {
                    machine: machine.name,
                    ..Setup::new(example, machine)
                };
                setup
                    .program()
                    .unwrap_or_else(|why| panic!("{example} on {}: {why}", machine.name));
            }
        }
    }
}
