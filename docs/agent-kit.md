# Agent Kit: one native agent framework for six machines

Date: 2027-01-01. Status: the Rust side is built and tested in `tools/tokens4nes-cli/src/t4/agent/`. No native code exists yet, so code sizes and times are still estimates. Where the first build corrected this design, [section 12](#12-corrections-from-the-first-build) is the rule.

Labels used below:

- **Fact**: read in a repository, an issue or a page that was opened. Repository measurements are the repository's own claims. None were run again for this document.
- **Estimate**: arithmetic or judgement that needs a measurement.
- **Opinion** or **Recommend**: a design choice.

All byte sizes in the layout tables are exact parts of this design. All code sizes and time limits for the new kit are estimates.

Out of scope: designing, training, choosing or speeding up language models. The policy is a closed box behind one interface. Authored rules fill it today, and are always called rules on screen.

## The short version

An agent here is a small loop that the player can watch and stop:

```text
look -> choose -> check -> (ask the player) -> act -> note the result -> look again, or stop
```

1. The **policy** only suggests. It picks a tool and points at values. It never changes anything.
2. The **kit** checks the suggestion, asks permission when needed, runs the tool and records what happened.
3. Every run has a step limit, a time limit, a cancel button and a named reason for stopping.
4. Facts remember where they came from. What an agent guessed never becomes a fact by itself.
5. Teams argue on a small shared board. Only one referee changes the world.
6. The same source files, the same rules and the same recorded steps exist on the host and on the machine.

The best existing starting point is not a blank file. The SNES Harbor Desk build already has a bounded loop, a proposal record, a checker, a permission card and a policy with a two-routine interface. The NES already has a tested fact ledger. The kit takes its shape from those and moves the parts that repeat.

---

## 1. Current practice, and what each part becomes here

Each row gives the practice in two or three sentences, its source, and the translation. The translations are opinion.

### 1.1 Loop design and stopping

- **Practice.** Common frameworks end a loop when the model stops asking for tools, and add a hard step or cost limit as a safety net. The reason for stopping is kept, so "finished" and "ran out of steps" are different results. ([agent loop](https://code.claude.com/docs/en/agent-sdk/agent-loop), [loop control](https://ai-sdk.dev/docs/agents/loop-control))
- **Practice.** A loop is only as good as the check at its end. It needs a target state, a state that can be inspected and small local changes, and it will meet the check even when the check misses the real intent. ([knowing when to stop](https://a16z.com/knowing-when-to-stop-the-art-of-making-a-loop-converge/), [practical loop engineering](https://addyosmani.com/blog/practical-loop-engineering/))
- **Here.** At most 15 steps, a tick limit, and a "nothing changed" counter. Twelve named stop reasons. Code decides that a goal is met, from the state, never the policy alone.

### 1.2 Tool design

- **Practice.** A few clear tools beat many thin ones. Join steps that always go together, use names a person understands, return helpful errors, and test on realistic tasks that were held back. ([writing tools for agents](https://www.anthropic.com/engineering/writing-tools-for-agents))
- **Practice.** The tools part of the Model Context Protocol uses typed inputs and optional typed outputs, and says a person should be able to refuse a call. Hints about a tool are not to be trusted unless the server is trusted. ([specification](https://modelcontextprotocol.io/specification/2025-11-25/server/tools))
- **Here.** A closed table in ROM, 16 bytes per tool, with typed arguments. Each agent sees only the tools its role allows. A refusal names the argument that was wrong.

### 1.3 Consent

- **Practice.** One vendor reports that users accept 93 percent of permission prompts, so constant asking teaches people to stop reading. Its answer is to let harmless reads through and stop actions the user did not clearly ask for. ([auto mode](https://www.anthropic.com/engineering/claude-code-auto-mode))
- **Practice.** A run can be paused, saved, approved or refused, and continued. When the approval rule cannot inspect the arguments, the safe answer is no. ([human in the loop](https://openai.github.io/openai-agents-python/human_in_the_loop/))
- **Practice.** After a long pause, read the outside state again before changing it. ([interrupts](https://docs.langchain.com/oss/python/langgraph/interrupts))
- **Here.** Ask only for lasting changes. One yes covers one tool, one set of exact values, one state of the world, once.

### 1.4 Context budgets and compaction

- **Practice.** Context is limited and each addition helps less. Keep the smallest set of useful facts, fetch details when needed, and clear old tool results first, because that is the safest cut. ([context engineering](https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents))
- **Practice.** Common compaction uses a size trigger and a sliding window of recent turns. ([compaction](https://adk.dev/context/compaction/)) Early instructions can be lost, so lasting rules should be added again each time. ([agent loop](https://code.claude.com/docs/en/agent-sdk/agent-loop))
- **Practice.** A November 2026 study of one coding harness compared compaction methods. It reports that compaction disturbs the agent's sense of its own task, and that what is kept of its earlier words and actions affects whether it stays on course. ([paper](https://arxiv.org/abs/2611.38421), abstract read)
- **Here.** There is no history to compact. A fixed card is rebuilt from typed state at each step: goal and limits first, then values, then facts, then the last steps.

### 1.5 Memory with origins

- **Practice.** Guidance on poisoned memory says: record the source, separate memory by session and subject, never feed an agent's own output back in as trusted, let unchecked items expire and allow rollback. ([OWASP ASI06](https://genai.owasp.org/agentic-applications-2026/asi06-memory-context-poisoning/))
- **Practice.** The 2023 generative agents paper built believable characters from observation, planning and reflection, and reports that each part mattered when removed. ([paper](https://arxiv.org/abs/2304.03442), abstract read)
- **Here.** Every record has a source, an owner and an expiry. Reflection becomes counting: "three of the last four exits were on the left" is a rule over saved observations.

### 1.6 Skills as files

- **Practice.** A skill is a folder with a short name and description that are always visible. The full text loads only when it is needed, and extra files one level deeper. ([agent skills](https://www.anthropic.com/engineering/equipping-agents-for-the-real-world-with-agent-skills), [specification](https://agentskills.io/specification))
- **Here.** A plain-text file per role and goal, compiled on the host. On the machine, a "skill" is a bank or a disk file loaded when its goal starts. The one-line descriptions stay in the menu and the help pages.

### 1.7 Subagents and teams

- **Practice.** Helpers need a goal, an output format, tool guidance and limits. In one vendor's figures agents used about 4 times the tokens of a chat, and multi-agent systems about 15 times. Work where everyone needs the same context is a poor fit. ([multi-agent research](https://www.anthropic.com/engineering/multi-agent-research-system))
- **Practice.** What holds up is several agents adding judgement while one thread does the writing. A reviewer with a clean view catches more, and its comments need filtering to avoid endless rounds. ([multi-agents working](https://cognition.com/blog/multi-agents-working), [the earlier warning](https://cognition.com/blog/dont-build-multi-agents))
- **Practice.** A study of 260 configurations reports changes from +80.8 percent on work that splits well to -70.0 percent on step-by-step planning. Errors spread more without a central check. ([paper](https://arxiv.org/abs/2512.08296))
- **Practice.** One team product shares a task list and suggests starting with 3 to 5 members. ([agent teams](https://code.claude.com/docs/en/agent-teams))
- **Here.** Teams are mainly for entertainment, and for work that truly has separate parts. Members take turns, post on a board and never write to the world. A referee does.

### 1.8 Harness, recovery and long work

- **Practice.** Two failures repeat in long work: trying to do everything at once, and saying it is done too early. Small steps and clear notes for the next session help. ([long-running harnesses](https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents)) Work is judged better by a separate reviewer than by its maker. ([harness design](https://www.anthropic.com/engineering/harness-design-long-running-apps))
- **Practice.** Keep the event log, the loop and the place where actions run as separate parts, so a loop can crash and continue from the last event. ([managed agents](https://www.anthropic.com/engineering/managed-agents))
- **Practice.** When an agent fails, make the missing ability visible and enforce it in code. Telling it to try harder is not a fix. ([harness engineering](https://openai.com/index/harness-engineering/))
- **Here.** The maker and the judge are separate: the policy suggests, the checker decides, the goal test decides "done". After a power cut the app offers to continue and never continues by itself.

### 1.9 Traces, replay and evaluation

- **Practice.** A trace is a tree of spans for agent, model call, tool, guard and handoff. ([tracing](https://openai.github.io/openai-agents-python/tracing/))
- **Practice.** Record every boundary that is not predictable, then replay some and run the rest live. In one September 2026 paper, tests cut at a chosen point caught every planted fault, and replacing every boundary with a recording caught none. ([Chronicle](https://arxiv.org/abs/2609.20625))
- **Practice.** Score the final state more than the path. Test where an action should happen and where it should not, use clean trials, and read the transcripts. ([agent evals](https://www.anthropic.com/engineering/demystifying-evals-for-ai-agents))
- **Here.** Eight-byte events, the same on host and machine. Replay can start the real checker, tools and memory from any recorded policy answer.

### 1.10 Failure modes

A study of more than 1,600 traces from 7 frameworks lists 14 failure types in 3 groups: system design, agents out of step with each other, and weak checking ([paper](https://arxiv.org/abs/2503.13657)). Each one we can have gets a guard and a known-bad test:

| Failure | Guard in the kit |
| --- | --- |
| Never stops | Step, tick and no-change limits |
| Says done too early | Goal test in code |
| Repeats the same call | Fingerprint of tool, values and result |
| Uses an old answer | Request, epoch and world numbers must all match |
| Invents a value | The policy points at value slots and cannot write one |
| Forgets its goal | Goal and limits lead every rebuilt card |
| Believes its own guess | Agent claims have their own source, expire and cannot be promoted without a check |
| Team talks forever | Fixed rounds, one post per turn, a referee with the last word |
| Hides a failed step | Every step is shown, including refusals |

---

## 2. What does not transfer

| Practice | Why not | What we do |
| --- | --- | --- |
| Long context windows | The whole NES has 2 KiB of processor RAM | A 64 or 128 byte card |
| Written summaries of history | No trusted writer on the machine. A summary can change a fact | Keep typed state, drop old steps |
| JSON and tool schemas in the prompt | Costs memory, and nothing reads it better than a table | 16-byte entries compiled from text |
| Finding new tools while running, servers, networks | No network | Closed table, chosen at build time |
| Running generated code | Unsafe and hard to check | Authored tools only |
| Parallel agents | One processor and one frame | Turns, one tick each |
| Vector search | Memory and time | Exact keys, scopes and word lists |
| A model as judge during play | Not available, and hard to trust | Rules on the machine. People and final-state checks on the host |
| Asking again and voting | Costs seconds and can hide errors | One try, then an authored line or "I do not know" |
| Hours of open-ended work | Not what a console owner wants | Bounded runs the player starts |
| Full trace forever | 740 bytes is the whole NES kit | The last steps in a ring. Complete logs only on the host |
| Real time and "30 days" expiry | Most boards here have no clock | Count sessions. Ask for the date. A Game Boy board with a clock is an option |
| Automatic retry of a lasting change | Could save twice | An operation number makes a repeat harmless |

**Opinion:** what transfers is the shape: small context, clear tools, a separate check, visible steps, honest memory and replay. The scale does not.

---

## 3. The kit

### 3.1 Common rules

- Numbers of two bytes are low byte first in saves, traces and host files. The Amiga may keep its own order in RAM and swaps when it writes.
- Two-byte fields sit on even offsets so the 68000 and the GBA can read them directly.
- Checksums are CRC-16/CCITT-FALSE, as in the NES gallery and fact ledger.
- A **tick** is one call to the kit's `agent_step`. The main program calls it at most once per frame. The video interrupt never runs the kit and never writes a save.
- Zero is never a valid epoch, request or fact key.
- Values that are not known are marked empty. They are never shown as zero.

### 3.2 Run record: 32 bytes

One run is active at a time. In a team, each member's turn is a short run.

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | State |
| 1 | 1 | Stop reason, 0 while running |
| 2 | 1 | Agent number |
| 3 | 1 | Flags: 1 cancel asked, 2 consent held, 4 foreground, 8 replaying. Others zero |
| 4 | 2 | Epoch. Goes up at each new run and at each cancel |
| 6 | 2 | World number the last card was made from |
| 8 | 1 | Request number, 1 to 255 |
| 9 | 1 | Step now, 1 to 15 |
| 10 | 1 | Step limit |
| 11 | 1 | Times in a row with no change |
| 12 | 2 | Ticks left |
| 14 | 1 | Goal |
| 15 | 1 | Plan line now |
| 16 | 1 | Plan lines |
| 17 | 1 | Tool now |
| 18 | 1 | Tool slices used |
| 19 | 1 | Last result code |
| 20 | 2 | Last result value |
| 22 | 2 | Fingerprint of the last tool, values and result |
| 24 | 2 | Fingerprint of the approved call |
| 26 | 2 | Random state |
| 28 | 2 | Next trace event |
| 30 | 2 | Zero |

### 3.3 Step states

| No. | State | One tick does | Goes to |
| ---: | --- | --- | --- |
| 0 | IDLE | Nothing | OBSERVE when a run starts |
| 1 | OBSERVE | Builds the card. On large machines this may be one tick, on NES it may be several | DECIDE, or STOPPED if the goal is met or a limit is reached |
| 2 | DECIDE | One policy slice | CHECK when an answer is ready |
| 3 | CHECK | Validates the whole proposal | ASK, ACT, SAY or STOPPED |
| 4 | ASK | Waits for the player, music and animation running | ACT on yes. STOPPED on no |
| 5 | ACT | One tool slice into a scratch area | NOTE |
| 6 | NOTE | Commits the result, updates values, records the event | OBSERVE |
| 7 | SAY | Shows words or a pose | STOPPED |
| 8 | STOPPED | Result stays readable | IDLE when the app takes it |

Stop reasons: 1 done, 2 asked the player a question, 3 cannot do this, 4 refused by the check, 5 player said no, 6 step limit, 7 time limit, 8 no change, 9 cancelled, 10 stale, 11 error, 12 power was lost. The app has a plain sentence for each.

The player's time in ASK does not use up the tick limit. Everything else does.

**Fit with the SNES turn machine.** Its states and 17 recorded transcripts stay as they are. OBSERVE is part of Listen, DECIDE is Decide, ACT is Act, SAY covers Compose and Check, NOTE is Commit. The turn machine allows at most two calls in one turn, so the kit never asks it for more: one kit step is one turn with one call. A three-step request is a run over several turns.

### 3.4 Value slots: 4 bytes each

`kind, origin, value (2)`. Kinds: 0 empty, 1 number, 2 text (start and length in the text buffer), 3 day, 4 choice, 5 item or place, 6 fact key, 7 wide value kept by the app.

NES and Game Boy have 8 slots, 32 bytes. The others have 16, 64 bytes.

The parser, the tools and the fact reader fill slots. The policy refers to slot numbers. This extends the existing SNES idea of replacing numbers and names before the policy sees a sentence. Signed 16-bit numbers are enough for games. Apps with larger sums, such as Harbor Desk with its 64-bit values, use kind 7.

### 3.5 Proposal: 16 bytes, the only thing a policy writes

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | Kind: 0 pass, 1 call a tool, 2 say, 3 ask, 4 done, 5 cannot |
| 1 | 1 | Tool, or line number |
| 2 | 1 | Number of arguments, 0 to 4 |
| 3 | 1 | Sure: 0 no, 1 yes |
| 4 | 2 | Why: the source line of the rule that matched |
| 6 | 1 | Request number copied from the start |
| 7 | 1 | Who chose: 0 rules, 1 model, 2 the player picked it from a menu |
| 8 | 2 | Epoch copied from the start |
| 10 | 2 | World number copied from the start |
| 12 | 4 | Arguments |

An argument of `$00` to `$1F` is a slot number. `$80` to `$FF` is a small written choice, 0 to 127, and is allowed only where the tool takes a choice. Every other value is refused. Unused arguments must be zero.

"Done" is also only a suggestion. The goal test must agree.

### 3.6 Tool entry: 16 bytes in ROM

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | Tool number |
| 1 | 1 | Effect and consent flags |
| 2 | 1 | Number of arguments |
| 3 | 1 | Result kinds, two halves for up to two results |
| 4 | 4 | Argument kinds |
| 8 | 1 | Most slices before it counts as failed |
| 9 | 1 | Retries, only for tools that change nothing |
| 10 | 2 | Index of three routines: check, step, cancel |
| 12 | 2 | Name text |
| 14 | 2 | Which of 16 roles may use it |

Numbers 10 to 28 keep the meaning they have in SNES Wire Format v2 (add, subtract, multiply, divide, convert, dice and so on). App and game tools use 128 to 191. They never go into a Wire v2 packet, whose checker rejects them today.

### 3.7 Consent flags and the consent record

Bits 0 and 1 use the four SNES effect classes:

| Class | Example | Rule |
| --- | --- | --- |
| 0 Pure | Divide | Run it. May be prepared early |
| 1 Read | Look up a fact | Run it. May be prepared early |
| 2 Session | Start a timer, move a character | Run it. Show it. Undo or cancel where possible |
| 3 Lasting | Save a note, erase a fact | Ask with the exact words that will be saved |

Other bits: 4 erases something, 8 can be undone, 16 can be cancelled midway, 32 may run early, 64 makes sound. 128 must be zero. The compiler refuses "may run early" on classes 2 and 3.

Consent record, 12 bytes: state, tool, epoch (2), world number (2), fingerprint of tool and exact values (2), ticks left (2), step, zero. States: 0 none, 1 asked, 2 yes, 3 no, 4 used, 5 standing.

- A yes is used once. A new value, a new scene, a cancel or the time limit ends it.
- The checksum catches mistakes. It is not security. Values are locked while the question is on screen.
- **Standing** consent is for a game's own save file. The player agrees when starting a game, the source file names the allowed tools, and it can never cover erasing. Without this, a gardener would ask permission to remember where you ran.
- Assistant apps set the question's time limit to 0, which means it waits. In a game, running out of time means no.
- The default answer is no. The button that sent the request must be released before yes can count.

### 3.8 Context card

Small card, 64 bytes, for NES and Game Boy:

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 2 | Version and length |
| 2 | 2 | Epoch |
| 4 | 2 | World number |
| 6 | 2 | Agent and goal |
| 8 | 2 | Steps left and number of allowed tools |
| 10 | 4 | Allowed tools, one bit each in the role's own list |
| 14 | 2 | Last tool and last result code |
| 16 | 32 | 8 value slots |
| 48 | 16 | 4 facts: key, origin, value or text handle (2) |

Large card, 128 bytes, for the other four: the same 64 bytes, then 8 more slots (32), 4 more facts (16), and the last 4 steps as tool, result code and value (16).

Order of importance is fixed: limits and goal, current request, confirmed facts, other facts, old steps. If facts do not fit, the kit drops agent guesses first, then hearsay, and sets a "more was left out" bit in the version byte. The policy can then ask or look it up. It may not pretend.

On NES the existing `FL_CARD_V1` stays. The kit card takes the facts it needs from that card or from single lookups. The repository reports about 9.3 frames to compile a four-key ledger card and about half a frame for one lookup. **Recommend:** reuse a compiled card until the ledger sequence changes, and do not compile one at every step.

### 3.9 Plans: 8 bytes per line

`state, tool, arguments (4), result slot, line it depends on`. Line states are waiting, working, done, failed and skipped. Only the kit changes the state. A line may use only results from lines that are done. The app's sentence reader, which is authored rules, fills the lines when the request is sent. Lines are optional: Harbor Desk works through clauses without a stored plan and can keep doing so.

### 3.10 Memory record with origin and expiry: 32 bytes

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | Key, 1 to 255 |
| 1 | 1 | Scope: 0 everyone, else a conversation or character |
| 2 | 1 | Type: 1 byte, 2 number, 3 bits, 4 text |
| 3 | 1 | Flags: same meanings as the ledger |
| 4 | 1 | Source |
| 5 | 1 | Value length |
| 6 | 1 | Agent that wrote it |
| 7 | 1 | Trust: 0 claim, 1 checked by a rule, 2 confirmed by the player |
| 8 | 2 | Last session in which it is valid. 0 means no expiry |
| 10 | 22 | Value |

Sources 1 to 3 are the ledger's: player action, game rule, shared copy. New: 4 agent claim, 5 tool result, 6 heard from another agent.

Rules:

- Source 4 and 6 records start at trust 0 and must have an expiry. The compiler sets a default of 3 sessions.
- Only a player confirmation or a named game rule raises trust. Another agent agreeing does not.
- A record made from others takes the lowest trust among them.
- A correction replaces the old value for that key and scope. A shared copy stays as it was until shared again.
- The player can open "What I remember", see source and age in words, and erase one record or all.

**NES compatibility.** The current ledger refuses model sources and reserved flags, and that is right. Nothing in `ledger.inc` changes. Player and rule facts stay as gallery kind 5. Agent claims go to a separate area of 16 slots, in the same 64-byte gallery slot, as a new kind 6 whose payload is the 32 bytes above. That is exactly the payload limit kind 5 already uses. When the player confirms a claim, the app writes a normal kind 5 fact with the player as source, then clears the claim.

On other machines a stored record is 40 bytes: commit byte, version, CRC (2), turn number (2), step, zero, then the 32 bytes.

**Sessions instead of dates.** The session number rises only when the first save of a session is made, so turning the machine on does not wear or risk a save.

### 3.11 Agent state: 16 bytes each

`role, goal, mood (signed), pose, target, patience, last tool, last result, timer (2), beliefs (4), last post, flags`. Four belief bytes are enough for "the last four exits" in Turnip Larceny, or a feeling about each of four others.

### 3.12 Shared board

Header, 8 bytes: epoch (2), round, whose turn, number of posts, referee, task, state.

Post, 8 bytes:

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | Author |
| 1 | 1 | Kind: 1 claim, 2 object, 3 offer, 4 support, 5 ask, 6 ruling, 7 withdrawn |
| 2 | 1 | Subject |
| 3 | 1 | Heat, 0 to 3: how strongly they feel |
| 4 | 2 | Value |
| 6 | 1 | Round |
| 7 | 1 | Post it answers, 255 for none |

One post per turn. Authors cannot edit each other's posts. Only the referee posts a ruling, and only the referee's tool calls reach the world. A board ends after a set number of rounds even if nobody agrees. Then the referee rules, and losing is part of the story.

Each post has a pose, a sound or a colour in the role file. **A disagreement that can only be read in text fails the fun test.**

### 3.13 Trace: 16 byte header, 8 bytes per event

Header: `T4TR`, version, machine, agent set checksum (2), seed (2), epoch (2), count (2), CRC of the events (2).

Event: kind, agent and step in two halves, tick since the last event (2), a, b, value (2).

Kinds: 1 run begins, 2 input, 3 card made, 4 proposal, 5 check, 6 consent, 7 tool begins, 8 result, 9 memory change, 10 post, 11 stale answer dropped, 12 run ends, 13 seed, 14 time limit, 15 more data (one byte kind and 7 raw bytes).

A proposal is two events: one with kind, tool and why, one data event with arguments, count and sure. Text input is stored in data events.

- The ring keeps the newest events. It is never saved during play.
- The player's step list on screen is drawn from it, so what the player sees and what the test checks are the same thing.
- In test runs the host empties the ring through named memory each frame, so long runs are complete.
- Time is counted in ticks. Real frame cost is measured separately by the emulator. Host and machine must match in events and ticks.

### 3.14 Cancel and stale answers

An answer from a policy or a tool is used only if **request, epoch and world number all match**. Request numbers wrap from 255 to 1, so the number alone is not enough.

On cancel, in this order: raise the epoch, clear consent, tell the policy, call the tool's cancel routine, drop the scratch area, show "Stopped", keep the draft. Target: visible on the next frame.

If a lasting save has already written its commit byte, it is finished. The app says so: "Stopped. The note was already saved."

The world number rises only when something the card used has changed: an edit, a scene change, a changed fact. It does not rise for every moving sprite, or no game decision would ever be valid. Each game tool also checks its target again just before acting.

### 3.15 Policy interface

| Call | In | Out |
| --- | --- | --- |
| `pol_init` | Role table | Ready or not |
| `pol_begin` | Card, request, epoch, world | Accepted, busy, bad card |
| `pol_step` | Work allowance | Working, ready, error |
| `pol_take` | Request | One proposal, once |
| `pol_cancel` | Request | Stopped |

It matches Lifecycle ABI v1, already frozen in NES and SNES: `rt_init`, `rt_begin_job`, `rt_step`, `rt_get_fragment`, `rt_cancel`, with the same refusal codes and the same rule that an answer is read once. The eight existing lifecycle cases become tests for every policy. A future model that returns text pieces sits behind an adapter that builds one proposal. The rest of the kit does not know.

Two rule policies are allowed:

1. **Rule table**, 12 bytes per row: goal, two conditions (field, comparison, value each), proposal kind, tool and up to 4 arguments. First match wins. Work can stop between rows.
2. **Native rules**, as in Harbor Desk, when sentence reading needs real code. The same five calls wrap it.

Row: goal (1), condition A (3), condition B (3), tool (1), arguments (4). Tool values 1 to 5 stand for pass, say, ask, done and cannot. They cannot clash, because real tools start at 10.

The screen label comes from the "who chose" byte: "RULES", "MODEL" or "YOUR PICK". No text in an app may call rules a learned model.

---

## 4. Sizes and budgets

### 4.1 RAM per machine, in bytes

| Part | NES | Game Boy | C64 | SNES | Amiga | GBA |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Run record | 32 | 32 | 32 | 32 | 32 | 32 |
| Value slots | 32 | 32 | 64 | 64 | 64 | 64 |
| Proposal | 16 | 16 | 16 | 16 | 16 | 16 |
| Consent | 12 | 12 | 12 | 12 | 12 | 12 |
| Card | 64 | 64 | 128 | 128 | 128 | 128 |
| Agents (number) | 48 (3) | 64 (4) | 64 (4) | 96 (6) | 128 (8) | 128 (8) |
| Board (posts) | 72 (8) | 72 (8) | 136 (16) | 136 (16) | 264 (32) | 264 (32) |
| Plan (lines) | 32 (4) | 32 (4) | 64 (8) | 96 (12) | 128 (16) | 96 (12) |
| Memory in hand (records) | 128 (4) | 128 (4) | 256 (8) | 256 (8) | 512 (16) | 512 (16) |
| Request text | 32 | 32 | 80 | 64 | 128 | 64 |
| Trace (events) | 272 (32) | 528 (64) | 1,040 (128) | 2,064 (256) | 8,208 (1,024) | 4,112 (512) |
| **Full kit** | **740** | **1,012** | **1,892** | **2,964** | **9,620** | **5,428** |
| Without trace | 468 | 484 | 852 | 900 | 1,412 | 1,316 |

**Where it goes.**

- NES: 140 bytes (run, slots, proposal, consent, agents) in processor RAM and 600 in cartridge RAM. At most 8 of the game's 16 zero page bytes at `$B0`, borrowed as pointers during a call.
- Game Boy: 156 bytes in work RAM and 856 in work RAM or battery RAM. A board with no extra RAM fits it all in the 8 KiB of work RAM.
- C64: ordinary RAM below `$D000`. SNES: work RAM. Amiga: any RAM. None of it needs the sound or picture hardware to reach it.
- GBA: 252 bytes in fast RAM and the rest in the 256 KiB area.

**Character profile for games.** A game needs no typed request, plan, consent screen or full card. Run, proposal, 4 slots, 3 agents and an 8-post board come to 184 bytes (32 + 16 + 16 + 48 + 72). This fits inside the 500 bytes planned for Turnip Larceny and the 300 planned for One Filter Between Us, with a smaller trace only in test builds.

### 4.2 Steps, code and time

Code and time are **estimates and limits to measure against**, not results.

| | NES | Game Boy | C64 | SNES | Amiga | GBA |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Step limit | 6 | 6 | 8 | 12 | 15 | 12 |
| Kit code ceiling, without tools | 6 KiB | 6 KiB | 6 KiB | 8 KiB | 10 KiB | 10 KiB |
| One frame, processor cycles | 29,780 | 17,556 | 19,656 | about 44,700 to 59,600 | about 141,900 | 280,896 |
| Kit's share in a game, one tick | 2,900 | 1,750 | 1,850 | 4,400 | 14,000 | 28,000 |

Frame sizes: NES NTSC, Game Boy machine cycles, C64 PAL (about 18,581 left after screen fetches), Amiga PAL. The share is about a tenth of a frame.

- A character makes about one decision every half second. That is opinion, and it also keeps the cost spread out.
- In an assistant app the kit may take most of a frame while it works. Cursor, music and cancel still run every frame.
- The NES kit bank is called through a fixed-bank stub of 128 bytes or less, the same limit the fact ledger meets.

### 4.3 Saves

A conversation is a 16-byte header (number, character, flags, next place, 10-letter title, CRC) and a ring of turns.

Turn header, 8 bytes: turn number (2), CRC (2), flags, steps finished, request length, answer length. Flags hold open, done or stopped, and where the answer came from: authored words, a tool, memory or a model.

| | NES | Game Boy | C64 | SNES | Amiga | GBA |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Turn size | 64 | 64 | 160 | 128 | 256 | 128 |
| Request and answer letters | 26 + 30 | 26 + 30 | 72 + 80 | 60 + 60 | 120 + 128 | 60 + 60 |
| Conversations by turns | 3 by 12 | 4 by 16 | 6 by 12 | 4 by 24 | 12 by 32 | 6 by 16 |
| Conversations, bytes | 2,352 | 4,160 | 11,616 | 12,352 | 98,496 | 12,384 |
| Stored memory | 1,024 new for claims, beside the 4,096 byte ledger | 48 records, 1,920 | 48 records, 1,920 | 64 records, 2,560 | 256 records, 10,240 | 96 records, 3,840 |
| Media | Battery RAM bank | 8 KiB battery RAM or more | Two files each on the 1541 | 32 KiB battery RAM | Two copies on the disk | 32 KiB battery RAM |

SNES note: the 8 KiB Harbor Desk board already uses both 4 KiB pages for notes, lists, facts and a short log. It keeps that layout. Several full conversations need the 32 KiB board.

### 4.4 Power loss

1. Sending a request on a battery machine writes one **open** turn. Finishing writes the same turn number into the next place as done or stopped, and then the open copy's place is free for the next request. One place in each ring is therefore kept spare: a ring of 12 shows 11 turns. Two writes per request, none while idle.
2. A battery write clears the commit mark, writes the body and CRC, then the mark last. The newest whole copy wins. The write never destroys the only good copy of a fact.
3. A lasting tool stores its turn and step number inside the saved record. If that number is already there, a repeat does nothing. On NES, where the ledger has no such field, the tool reads the key first and skips an equal value.
4. At power on, an open turn gives: "We were cut off after step 2 of 3. Go on?" Yes starts a **new** run with the remaining steps and asks for consent again. No keeps the text.
5. Disk machines save when the player asks, when a conversation is closed, or when a lasting tool gets a yes. The screen shows "not saved yet". The older copy is replaced only after the new one is read back.
6. Time for the C64: one conversation is 1,936 bytes, about 7 seconds at the 300 bytes per second used in the repository. Estimate. The app shows progress and keeps the music going only if that proves possible.
7. Damaged data is reported by name and is never shown as an empty notebook.

---

## 5. The Rust side

Standard library only. No new crate in any repository. NES and SNES may keep crates they already use elsewhere, and the agent files must not need them.

### 5.1 Where it lives

The maker tools plan fixes fourteen verbs and says no more without removing one. **Recommend:** add no verb.

| Need | Existing verb |
| --- | --- |
| Compile roles, goals, tools and rules | `cargo t4 build` |
| Play the simulator | `cargo t4 run --agents` |
| Replay, held-out cases, known-bad cases | `cargo t4 test` |
| Read a trace | `cargo t4 explain trace FILE` |
| Show remembered facts in a save | `cargo t4 save` |

The code is written once in Tokens4NES under `t4/agent/` and copied to the others with the manifest already planned. Each repository has one local file, `machine.rs`, with its limits. Until `cargo t4` exists, a repository can call the same module from its current program.

| File | Job |
| --- | --- |
| `source.rs` | Reads the text files with the shelf's line reader |
| `compile.rs` | Checks and writes tables for the assembler |
| `sim.rs` | The reference kit: same states, same limits |
| `replay.rs` | Reads, writes, cuts and compares traces |
| `score.rs` | Held-out cases and reports |
| `view.rs` | Terminal trace viewer |
| `machine.rs` | Local limits, memory names and assembler syntax |

### 5.2 Source files

One line format, as in the maker tools plan. First line `t4 KIND 1`. Indented lines belong to the line above.

```text
t4 tools 1
tool days 128 "Count days"
  takes day day
  gives number
  effect pure
  slices 4
  runs tool_days
tool note 18 "Save a note"
  takes text
  gives nothing
  effect lasting
  asks "Save this note?"
  runs tool_note
```

```text
t4 agent 1
role editor "Dot"
  says "Copy desk. What have you got?"
  label rules
  tools days divide note
  limit steps 8 ticks 900
goal answer-request
  done when plan finished
  rule plan waiting and inputs ready -> call plan
  rule input missing any -> ask missing-input
  rule else -> cannot no-rule
line missing-input "I need one more thing:"
line no-rule "I do not have a way to do that."
```

```text
t4 cases 1
set held-out
case trip-weeks
  type "HOW MANY DAYS FROM 3 MARCH TO 12 JUNE, DIVIDE BY 7, NOTE IT AS TRIP"
  answer consent yes
  want tools days divide note
  want saved "TRIP: 14 WEEKS 3 DAYS"
  want stop done
case no-consent
  type "NOTE THIS AS TRIP"
  answer consent no
  want unchanged save
  want stop denied
```

Examples for makers go in `set guide`. Held-out cases go in `set held-out`. The compiler stops if the same sentence, ignoring spaces and capitals, is in both.

`call plan` means the next plan line whose inputs are ready. It is the only call that names no tool, and the checker still validates the real tool and values.

### 5.3 Errors

Same shape as all maker tools: rule, where, found and limit, what it shows, fix, and the command to run again.

```text
agent.tool-unknown
Where        agents/editor.agent:5
Found        tools days divde note
Shows        "divde" is not in agents/desk.tools
Fix          Did you mean "divide"?
Again        cargo t4 build
```

Other errors: lasting tool without a question, tool marked both early and lasting, goal with no end, rule that can never be reached, more steps than the machine allows, standing consent on an erase tool, agent claim with no expiry, line too wide for the screen, letters missing from the font, disagreement with no pose or sound, two roles with the same number, RAM over the machine's limit, unknown word. Exit codes stay 0 to 4 as in the maker tools plan.

### 5.4 Simulator, replay and scoring

- **Simulator.** Runs the same states one tick at a time, with typed input, a fake button pad and a seed. It can slow the policy down, return bad proposals, cut power after any write and fill memory with a pattern.
- **Exact replay.** Feed recorded inputs, seed and policy answers, then compare every event. The first difference is shown with five events before it.
- **Cut replay.** Keep recorded answers up to one step, then run the chosen part live: policy, checker, tools or memory. A replay with every boundary recorded proves only that the file is readable, so it does not count as a test of the kit.
- **Machine replay.** The emulator plays the same inputs by tick, and the host reads the ring from named memory.
- **Scoring.** One report with final state correct, right refusals, wrong refusals, lasting changes without consent (must be 0), steps used, worst ticks and stop reasons. Always list the rules policy and "do nothing" as baselines beside any other policy. Never mix guide cases into the held-out score.
- **People.** Fun, clarity and character are judged by players with a short written playtest sheet. No score replaces that.

### 5.5 Trace viewer

```text
run 41   Dot   RULES   8 steps allowed
 1  days        3 MAR, 12 JUN     -> 101          ok
 2  divide      101, 7            -> 14 left 3    ok
 3  note        "TRIP: 14 WEEKS 3 DAYS"           asked, yes, saved
 stop: done     checks 4/4   refused 0   stale 0
```

Keys: up and down for steps, Enter for the card at that step, `c` to cut and replay from there, `d` for differences, `q` to leave. It prints plain text when the output is not a terminal. Raw key reading needs terminal settings the standard library does not give, so the first version is line based: type a letter and Enter.

---

## 6. Three cases on paper

### 6.1 A three-step request (C64 assistant)

The player types: `HOW MANY DAYS FROM 3 MARCH TO 12 JUNE, DIVIDE BY 7, NOTE IT AS TRIP`

Dot, the editor, puts three empty boxes on the page at once, so the player sees the plan before anything happens.

| Step | Proposal | Check | Result | On screen |
| ---: | --- | --- | --- | --- |
| 1 | `days` slots 0 and 1 | Both are days, second is later | 101 into slot 3 | `1 COUNT DAYS ........ 101` |
| 2 | `divide` slots 3 and 2 | 7 is not zero | 14 and 3 left, slots 4 and 5 | `2 DIVIDE BY 7 ....... 14, 3 LEFT` |
| 3 | `note` text slot 6 | Lasting, so ask | Yes, saved on disk | `3 NOTE IT? TRIP: 14 WEEKS 3 DAYS  Y/N` |
| 4 | done | Three plan lines done | Stop: done | `14 WEEKS AND 3 DAYS. NOTED UNDER TRIP.` |

The count is 28 + 30 + 31 + 12 = 101. Neither date needs a year, because the span does not cross the end of February.

Trace: 1 begin, 11 for the typed text (1 input and 10 data), 6 for step one, 6 for step two, 10 for step three with its question and saved fact, 4 for done and 1 end. That is 39 events, 312 bytes, inside the C64 ring. The NES ring holds 32, so there the screen shows the newest steps and the host keeps the full log.

What can go wrong, and what the player sees:

- **RUN/STOP during step 2:** "Stopped after step 1. 101 days." Nothing is noted. The draft is still there.
- **N at the question:** "Not saved. The answer is 14 weeks and 3 days."
- **Edit while the question waits:** the yes no longer applies. Dot strikes the line out and asks again.
- **Power off after the yes:** the disk has the old file or the new one. The next start says which.
- **`FROM 31 JUNE`:** "June has 30 days." No guess.

### 6.2 A character with a goal and memory (NES, Turnip Larceny)

Pim is a gardener. Goal: stop the thief. Pim is fast and often wrong.

Memory: four belief bytes hold your last four exits. Say they are left fence, shed, left fence, left fence. All come from game rules: Pim saw them. They are true.

Theory: Pim uses only the newest exit, "left fence". Ode, who is thorough, counts all four. Same facts, different habit, different mistake.

| Look | Pim chooses | Check | What the player sees |
| --- | --- | --- | --- |
| Turnip gone, no thief | `think left-fence` | Known place | A little drawing of the left fence over Pim's head |
| Theory set, trap in hand | `walk left-fence` | Path is open | Pim runs, hat bouncing |
| At the fence | `dig here` | Soil, not rock. One trap per round | A hole and a proud pose |
| Thief leaves by the shed | `note exit shed` | Rule saw it | Pim stares at the shed and forgets the hole |
| Walks back | `walk shed` | Path is open | Pim falls into the trap |
| Next round | `place sign` | A trap was fallen into | A neat warning sign beside the old hole |

This is an agent and not a fixed pattern, because the player can teach it something false on purpose. It stays fair because the theory is always drawn before it is used.

Saving: the last four exits and the sign are written between rounds under standing consent from "New game". A theory is an agent claim. It expires after 3 sessions, so an old grudge fades. Erasing the garden always asks.

Step limit for one turn of thinking: 2. If nothing matches, Pim leans on the spade. That is the authored "pass", and it should be funny enough to stand alone.

### 6.3 A team of three that disagrees (C64, One Filter Between Us)

Murk plays low. Filla plays high and likes to be heard. Tsk plays noise and wants to be included. The sound chip has one filter. One referee, a rule called the Landlord, hands it out.

Score for an ask: heat, plus rounds waited, plus 2 for each support, minus 2 if that player held it last round. Highest wins. Ties go to whoever waited longest, then to fixed order.

| Round | Board | Scores | Ruling | Heard and seen |
| ---: | --- | --- | --- | --- |
| 1 | Murk asks, heat 2. Filla asks, heat 3. Tsk asks, heat 1 | 2, 3, 1 | Filla | Bright sweep. Murk turns away and drops a note from the bass |
| 2 | Murk asks, heat 3. Filla asks, heat 3. Tsk supports Murk | 3+1+2 = 6, 3-2 = 1 | Murk | The floor of the music returns. Filla plays one long rude note |
| 3 | Filla offers a shared middle setting. Murk supports it. Tsk claims the cymbal | Offer accepted | Share | One slow sweep through both voices, then a single perfect tick from Tsk |

Twelve posts: 4 + 4 + 4, with the three rulings. The board holds 16.

Why Filla offers in round 3: a belief byte counts phrases that got no answer. Two in a row lowers pride below the limit where the offer rule can match. Why Murk accepts: round 2 was a win, so the grudge is low. If Murk had lost twice, the same offer would be refused, and the tune would take another path.

This meets the shared-task test. Filla alone cannot make the joint sweep, and Murk alone cannot either. It also works with the sound off: each player's colour block grows, leans away or leans in.

Test with the filter off as well. The music must still please, because the two C64 sound chip versions filter differently.

---

## 7. The assistant app

Each machine gets its own original app. Names and characters are chosen in each repository.

### 7.1 The same everywhere

- **First minute:** the character says one line and offers three example requests that really work. No sign-in and no manual.
- **Screens:** desk, writing, working, answer, conversations, memory, tools, help, settings. A machine may join some of them.
- **Tools:** calculator, dates, notes, lists, fact cards, one creative tool and one small game.
- **Steps:** shown as they happen, with the stop button always named on screen.
- **Conversations:** each has its own draft, character and private facts. Moving a fact to another conversation is a visible choice.
- **Memory page:** "You told me", "I worked it out", "I guessed, and I will forget it in 2 visits". Erase one or all.
- **Honesty:** every answer has a small mark for tool, card, your note or written line. Unknown means "I do not know", with the closest thing the app can really do. Settings say: "This helper follows written rules. It is not a learned model."
- **Time:** the app asks for the date once per visit when it needs one.
- **Idle:** the character has a quiet life on screen and writes nothing to the save. Large still shapes move now and then to protect old screens.

---

## 8. Build plan

### 8.1 Smallest first version on each machine

Shared first slice, as in the issues: one agent, three tools, one memory record, identical steps on the host and on the machine.

| Machine | First version | First three tools | Passes when |
| --- | --- | --- | --- |
| NES | A model-off cartridge that puts the kit loop in front of the existing fact ledger. Saga Chat is not changed | Divide, read fact, save fact | The same trace on SXROM and host, and the ledger check still passes |
| SNES | Harbor Desk emits kit trace events through a small adapter. No rewrite of its loop | Its own date, sum and note tools | Ten existing requests give the same answers as before, now with a trace that replays |
| Amiga | One bootable disk with one window, no disk writing in the first week, then two save copies | Days, divide, note | Steps match while the mouse moves and music plays |
| C64 | One program: type a request, see two steps, save at the end | Days, divide, note | Steps match with sound, screen and keyboard running, and no typed letter is lost |
| Game Boy | One cartridge with a word-starter request and one saved fact | Add, read fact, save fact | Steps match in two emulators with filled start-up memory |
| GBA | One cartridge with the phrase builder and one saved fact | Add, read fact, save fact | Steps match in mGBA with sound on, and the save survives a cut at each byte |

### 8.2 Order of work

1. **Freeze the shared layout.** This document's tables become one Rust file of sizes and a small set of trace fixtures. Nothing else starts from guesses.
2. **Host kit in Tokens4NES.** Compiler, simulator, replay and the known-bad set.
3. **Six first versions in parallel.** They share fixtures only.
4. **Assistant apps and one team scene** on the machines whose first version passes.
5. **Measure, then adjust limits.** Any change to a byte layout gets a new version number.

### 8.3 Parallel work without shared files

| Lane | NES and SNES | C64, Amiga, GBA | Game Boy |
| --- | --- | --- | --- |
| A. Loop, check, consent | `src/agent/loop.inc`, `check.inc` | `asm/agent/loop.s`, `check.s` | `asm/agent/loop.asm`, `check.asm` |
| B. Memory and saves | `src/agent/memory.inc` | `asm/agent/memory.s` | `asm/agent/memory.asm` |
| C. Board and trace | `src/agent/board.inc`, `trace.inc` | `asm/agent/board.s`, `trace.s` | `asm/agent/board.asm`, `trace.asm` |
| D. Rule policy | `src/agent/rules.inc` | `asm/agent/rules.s` | `asm/agent/rules.asm` |
| E. First version | `examples/agent_first/` | `asm/agent_first/` | `asm/agent_first/` |
| F. Host | `t4/agent/` in Tokens4NES only | Copy when A to E need it | Copy |

One owner for each lane. The size file is generated, so no lane edits it. The shared command file gets one line, added last by one person. The assistant app has its own folder and does not touch lanes A to D. Programs still in progress keep their own files.

### 8.4 Tests

**Must pass**

- 50 recorded runs match event by event on host and machine, as the issues ask. Include at least 10 with cancel, 10 with refusal and 5 with two or more agents.
- The eight lifecycle cases pass for the rule policy.
- Two agents with different goals finish a task neither can finish alone, and each one alone is shown to fail.
- A maker adds one tool and one character from the guide without editing the kit.
- RAM, code size and worst frame are measured with picture and sound running.
- Cancel is tested in every state and every tool slice, with no lost key and no lost draft.
- Power is cut after every save write. The result is the old value or the new one.

**Known bad: each must fail in the stated way**

| Planted fault | Expected |
| --- | --- |
| Tool number outside the table, or outside the role | Refused, world unchanged |
| Slot number too high, empty slot, wrong kind | Refused, with the argument named |
| Unused argument not zero | Refused |
| Lasting tool with no yes, an old yes, a used yes, or changed words | Refused, save unchanged |
| The send button held down through the consent question | Does not count as yes |
| Policy that always asks for another step | Stop reason 6 |
| Policy that never answers | Stop reason 7, music still playing |
| Policy that repeats a call with the same result | Stop reason 8 |
| Policy that says done with a plan line open | Refused by the goal test |
| Answer from a cancelled run, including after the request number wraps | Dropped, event 11, world unchanged |
| Answer for an older world number | Dropped |
| Agent claim with the player as source | Refused |
| Agent claim with no expiry, or an expired one on a card | Build error, or left out |
| Agent changes another agent's post, or writes to the world | Refused |
| Board that never agrees | Referee rules at the round limit |
| One wrong bit in a save or a trace | Reported. The older copy is used |
| Same lasting step run twice | One record |
| Held-out sentence copied into the guide set | Build stops |
| One changed byte in a shared host file | Test fails |
| A disabled checker | At least one known-bad case gets through, which proves the cases can detect it |

### 8.5 Issues each part covers

"Covers" means it addresses the text. An issue closes only after its own checks pass.

| Part | NES | SNES | Amiga | C64 | Game Boy | GBA |
| --- | --- | --- | --- | --- | --- | --- |
| Loop, check, teams, replay | #138 (calls), #140 | #139, #27 | #21 | #23 | #22 | #20 |
| Policy interface | #139 (later model) | #144, #140 | #28 | #27 | #22 | #24 |
| Memory and saves | #150, #137 | #145, #26, #82 | #21, #20 | #23, #22 | #22, #21 | #20, #19 |
| Assistant app | #137, #129, #146 | #157, #205, #147 | #20 | #22 | #21 | #19 |
| Fact cards and honest refusal | #137 | #146 | #20 | #22 | #21 | #19 |
| Slot kept clean for a custom model | #139 | #149 | #30 | #28 | #23 | #26 |
| Rust tools | #179 | #306, #139 | #35 | #34 | #24 | #33 |

The four newer repositories have one agent framework issue each. NES and SNES have the parts spread over several issues.

Start-up images for Amiga, C64 and GBA come first where they have not landed.

### 8.6 Contracts that stay as they are

- Lifecycle ABI v1 and its eight cases.
- NES ledger kind 5, `FL_CARD_V1`, its error codes and its refusal of model sources.
- NES rule that saves are written from the main program.
- NES tool routing limits: 0 to 99 in, 0 to 255 out.
- SNES Wire Format v2 numbers, its 24-byte packets and its effect classes.
- SNES turn machine, two-call limit and 17 transcripts.
- SNES save slot formats and the Harbor Desk drawer.
- Save formats of games already in progress.

---

## 9. Largest risks

1. **A framework with no reason to exist.** If three simple `if` lines make a character just as good, use them. Each game should be tried once with the agent off.
2. **Visible steps that are dull.** The step list is honest but can look like a form. The character's reaction to each step matters as much as the result.
3. **The NES and Game Boy text entry.** If a request takes too long to type, the loop behind it does not matter. Test this with people before adding tools.
4. **Rules that read few sentences.** Show what works, offer word starters, and say no quickly and kindly.
5. **Two copies of the truth.** Host and machine code can drift apart. Trace tests must run on every change.
6. **Size creep.** The tables are small, but tools, text and art are not. The 740-byte figure is not the size of an assistant.

## 10. Choices made, open to change

- Starting a new game may allow that game to keep its own memories. Erasing always asks.
- An agent's guess may be saved only when marked as a guess, and it expires after three sessions.
- The Rust side adds no new `cargo t4` verb.
- Disk machines save on request, on closing a conversation and after a lasting tool. The screen shows "not saved yet" until then.
- Battery size and a clock on the cartridge are decided in each repository.

## 11. What was not checked

- No emulator or physical machine was used. Every time and code size for the kit is an estimate.
- Repository results were read, not repeated.
- The November 2026 compaction paper and the 2023 generative agents paper were read only as abstracts.
- Whether the C64 can keep its music going during stock disk access was not tested.

## 12. Corrections from the first build

Building the Rust side showed where the text above was wrong or silent. These rules replace it. The code and its recorded runs are the exact reference.

**Corrected**

- A goal that has a `done` rule gets one last step after its plan is finished, so the closing words are a recorded step. Other goals stop as soon as the goal is met.
- Rule row tool value 6 means "call the next plan line". Values 1 to 5 stay as written.
- The source line of each rule is stored in a separate table, two bytes per row.
- `pol_begin` also receives a read-only view of the plan, the agent and the board.
- After a power cut, going on runs the whole request again under the same operation number. Nothing is saved twice. The app says it was cut off, and does not claim to know which step it had reached.
- In the gardener example, Pim and Ode agree about the four exits given. They differ after the next one. A tie keeps the older opinion.
- On a board, whoever won the last round does not speak first in the next.
- A note with a heading and no value saves the heading alone.

**Decided where the text was silent**

- The no-change limit is two repeats. `pass` stops with reason 8.
- If the world changes while a question or an answer is waiting, the run stops with reason 10 and the app starts a new one.
- The second result of a tool is in byte `b` of its event. 255 means a data event follows.
- A post uses kit tool number 192 and takes two events.
- The session number is kept in a hidden record with key 255.
- In one tick the order is cancel, time limit, then state. Consent and the tool's own check run again just before it starts and just before it commits.

**Still open**

- The character profile has no card, but card events carry a card checksum. Native test builds need a 64 byte scratch card, or the event needs another value.
- The number of ticks for observing and the rule rows per tick are guesses until native code is measured. Recorded runs must be made again if they change.
- No maker has followed written steps yet. A guide comes with the first native version.
