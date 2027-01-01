//! Limits of the six machines (docs/agent-kit.md, sections 4.1 to 4.3).

use super::layout::*;

#[derive(Debug)]
pub struct Machine {
    pub name: &'static str,
    /// Byte 5 of a trace header.
    pub number: u8,
    pub slots: usize,
    pub card: usize,
    pub agents: usize,
    pub posts: usize,
    pub plan: usize,
    /// Memory records held in RAM at once.
    pub hand: usize,
    pub text: usize,
    pub events: usize,
    pub steps: u8,
    /// Rule rows one policy slice may look at. An estimate until native code is timed.
    pub rows_per_tick: u8,
    /// Ticks OBSERVE takes. An estimate too. Host and machine must use the same number.
    pub observe_ticks: u8,
    /// Letters in one screen line.
    pub columns: usize,
    /// Largest number a calculator tool accepts.
    pub operand: i16,
    pub records: usize,
    pub turns: usize,
    pub turn_size: usize,
    pub conversations: usize,
    pub request: usize,
    pub answer: usize,
}

pub const NES: Machine = Machine {
    name: "nes",
    number: 1,
    slots: 8,
    card: 64,
    agents: 3,
    posts: 8,
    plan: 4,
    hand: 4,
    text: 32,
    events: 32,
    steps: 6,
    rows_per_tick: 8,
    observe_ticks: 2,
    columns: 28,
    operand: 99,
    records: 16,
    turns: 12,
    turn_size: 64,
    conversations: 3,
    request: 26,
    answer: 30,
};

pub const GAME_BOY: Machine = Machine {
    name: "gb",
    number: 2,
    agents: 4,
    events: 64,
    columns: 20,
    operand: i16::MAX,
    records: 48,
    turns: 16,
    conversations: 4,
    ..NES
};

pub const C64: Machine = Machine {
    name: "c64",
    number: 3,
    slots: 16,
    card: 128,
    agents: 4,
    posts: 16,
    plan: 8,
    hand: 8,
    text: 80,
    events: 128,
    steps: 8,
    rows_per_tick: 8,
    observe_ticks: 1,
    columns: 40,
    operand: i16::MAX,
    records: 48,
    turns: 12,
    turn_size: 160,
    conversations: 6,
    request: 72,
    answer: 80,
};

pub const SNES: Machine = Machine {
    name: "snes",
    number: 4,
    agents: 6,
    plan: 12,
    text: 64,
    events: 256,
    steps: 12,
    rows_per_tick: 16,
    columns: 32,
    records: 64,
    turns: 24,
    turn_size: 128,
    conversations: 4,
    request: 60,
    answer: 60,
    ..C64
};

pub const AMIGA: Machine = Machine {
    name: "amiga",
    number: 5,
    agents: 8,
    posts: 32,
    plan: 16,
    hand: 16,
    text: 128,
    events: 1024,
    steps: 15,
    rows_per_tick: 32,
    columns: 80,
    records: 256,
    turns: 32,
    turn_size: 256,
    conversations: 12,
    request: 120,
    answer: 128,
    ..C64
};

pub const GBA: Machine = Machine {
    name: "gba",
    number: 6,
    agents: 8,
    posts: 32,
    hand: 16,
    events: 512,
    rows_per_tick: 32,
    columns: 30,
    records: 96,
    turns: 16,
    conversations: 6,
    ..SNES
};

pub const ALL: [&Machine; 6] = [&NES, &GAME_BOY, &C64, &SNES, &AMIGA, &GBA];

pub fn by_name(name: &str) -> Option<&'static Machine> {
    ALL.into_iter().find(|machine| machine.name == name)
}

impl Machine {
    /// RAM for the full kit, part by part.
    pub fn ram(&self) -> [(&'static str, usize); 11] {
        [
            ("run record", Run::SIZE),
            ("value slots", self.slots * Slot::SIZE),
            ("proposal", Proposal::SIZE),
            ("consent", Consent::SIZE),
            ("card", self.card),
            ("agents", self.agents * Agent::SIZE),
            ("board", BoardHead::SIZE + self.posts * Post::SIZE),
            ("plan", self.plan * PlanLine::SIZE),
            ("memory in hand", self.hand * Memory::SIZE),
            ("request text", self.text),
            ("trace", TraceHead::SIZE + self.events * Event::SIZE),
        ]
    }

    /// Bytes the saved conversations take.
    pub fn conversation_bytes(&self) -> usize {
        self.conversations * (Conversation::SIZE + self.turns * self.turn_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_match_the_document() {
        let full = [740, 1012, 1892, 2964, 9620, 5428];
        let quiet = [468, 484, 852, 900, 1412, 1316];
        let saved = [2352, 4160, 11616, 12352, 98496, 12384];
        for (at, machine) in ALL.into_iter().enumerate() {
            let ram = machine.ram();
            let total: usize = ram.iter().map(|part| part.1).sum();
            assert_eq!(total, full[at], "{}", machine.name);
            assert_eq!(total - ram[10].1, quiet[at], "{}", machine.name);
            assert_eq!(machine.conversation_bytes(), saved[at], "{}", machine.name);
            assert_eq!(
                Turn::SIZE + machine.request + machine.answer,
                machine.turn_size
            );
        }
        let stored = [GAME_BOY, C64, SNES, AMIGA, GBA].map(|m| m.records * Stored::SIZE);
        assert_eq!(stored, [1920, 1920, 2560, 10240, 3840]);
    }

    #[test]
    fn a_game_character_profile_takes_184_bytes() {
        let board = BoardHead::SIZE + 8 * Post::SIZE;
        assert_eq!(
            Run::SIZE + Proposal::SIZE + 4 * Slot::SIZE + 3 * Agent::SIZE + board,
            184
        );
    }
}
