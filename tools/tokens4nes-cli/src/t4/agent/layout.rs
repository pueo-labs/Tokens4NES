//! Every byte the kit shares between the host and a machine (docs/agent-kit.md, section 3).
//!
//! One table per record gives the struct, its offsets, its encoder and its decoder, so the
//! four can not drift apart. Two-byte fields are low byte first and sit on even offsets.

/// A field type that knows its place in a byte record.
trait Field: Sized {
    const SIZE: usize;
    fn put(&self, out: &mut [u8]);
    fn get(from: &[u8]) -> Self;
}

macro_rules! number_field {
    ($($kind:ty),*) => {$(impl Field for $kind {
        const SIZE: usize = size_of::<$kind>();
        fn put(&self, out: &mut [u8]) {
            out.copy_from_slice(&self.to_le_bytes());
        }
        fn get(from: &[u8]) -> Self {
            <$kind>::from_le_bytes(from.try_into().expect("field width"))
        }
    })*};
}
number_field!(u8, i8, u16, i16);

impl<const N: usize> Field for [u8; N] {
    const SIZE: usize = N;
    fn put(&self, out: &mut [u8]) {
        out.copy_from_slice(self);
    }
    fn get(from: &[u8]) -> Self {
        from.try_into().expect("field width")
    }
}

/// Name, size in bytes, and each field as name, offset and width.
pub struct Shape {
    pub name: &'static str,
    pub size: usize,
    pub fields: &'static [(&'static str, usize, usize)],
}

macro_rules! records {
    ($($(#[$note:meta])* $name:ident $size:literal { $($field:ident: $kind:ty = $at:literal),* $(,)? })*) => {
        $($(#[$note])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name { $(pub $field: $kind),* }

        impl $name {
            pub const SIZE: usize = $size;
            pub const SHAPE: Shape = Shape {
                name: stringify!($name),
                size: $size,
                fields: &[$((stringify!($field), $at, <$kind as Field>::SIZE)),*],
            };

            pub fn encode(&self) -> [u8; $size] {
                let mut out = [0; $size];
                $(self.$field.put(&mut out[$at..$at + <$kind as Field>::SIZE]);)*
                out
            }

            /// None when the length is wrong. Meaning is checked by whoever uses the record.
            pub fn decode(bytes: &[u8]) -> Option<Self> {
                (bytes.len() == $size).then(|| Self {
                    $($field: Field::get(&bytes[$at..$at + <$kind as Field>::SIZE])),*
                })
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::decode(&[0; $size]).expect("zero record")
            }
        })*

        pub const SHAPES: &[Shape] = &[$($name::SHAPE),*];
    };
}

records! {
    /// The one active run.
    Run 32 {
        state: u8 = 0, stop: u8 = 1, agent: u8 = 2, flags: u8 = 3, epoch: u16 = 4, world: u16 = 6,
        request: u8 = 8, step: u8 = 9, step_limit: u8 = 10, no_change: u8 = 11, ticks_left: u16 = 12,
        goal: u8 = 14, plan_line: u8 = 15, plan_lines: u8 = 16, tool: u8 = 17, slices: u8 = 18,
        result: u8 = 19, value: i16 = 20, last_print: u16 = 22, approved_print: u16 = 24,
        random: u16 = 26, next_event: u16 = 28, zero: u16 = 30,
    }
    /// A value the policy may point at but not write.
    Slot 4 { kind: u8 = 0, origin: u8 = 1, value: i16 = 2 }
    /// The only thing a policy writes.
    Proposal 16 {
        kind: u8 = 0, tool: u8 = 1, count: u8 = 2, sure: u8 = 3, why: u16 = 4, request: u8 = 6,
        who: u8 = 7, epoch: u16 = 8, world: u16 = 10, args: [u8; 4] = 12,
    }
    /// One line of the closed tool table.
    ToolEntry 16 {
        number: u8 = 0, flags: u8 = 1, count: u8 = 2, gives: u8 = 3, takes: [u8; 4] = 4,
        slices: u8 = 8, retries: u8 = 9, routines: u16 = 10, name: u16 = 12, roles: u16 = 14,
    }
    /// One question and its answer.
    Consent 12 {
        state: u8 = 0, tool: u8 = 1, epoch: u16 = 2, world: u16 = 4, print: u16 = 6,
        ticks_left: u16 = 8, step: u8 = 10, zero: u8 = 11,
    }
    /// The first 16 bytes of both cards. Slots and facts follow.
    CardHead 16 {
        version: u8 = 0, length: u8 = 1, epoch: u16 = 2, world: u16 = 4, agent: u8 = 6, goal: u8 = 7,
        steps_left: u8 = 8, tool_count: u8 = 9, tools: [u8; 4] = 10, last_tool: u8 = 14,
        last_result: u8 = 15,
    }
    /// A remembered fact as the card shows it.
    CardFact 4 { key: u8 = 0, origin: u8 = 1, value: i16 = 2 }
    /// An old step as the large card shows it.
    CardStep 4 { tool: u8 = 0, result: u8 = 1, value: i16 = 2 }
    PlanLine 8 { state: u8 = 0, tool: u8 = 1, args: [u8; 4] = 2, result_slot: u8 = 6, needs: u8 = 7 }
    Memory 32 {
        key: u8 = 0, scope: u8 = 1, kind: u8 = 2, flags: u8 = 3, source: u8 = 4, length: u8 = 5,
        agent: u8 = 6, trust: u8 = 7, last_session: u16 = 8, value: [u8; 22] = 10,
    }
    /// A memory record on battery or disk.
    Stored 40 {
        commit: u8 = 0, version: u8 = 1, crc: u16 = 2, turn: u16 = 4, step: u8 = 6, zero: u8 = 7,
        memory: [u8; 32] = 8,
    }
    Agent 16 {
        role: u8 = 0, goal: u8 = 1, mood: i8 = 2, pose: u8 = 3, target: u8 = 4, patience: u8 = 5,
        last_tool: u8 = 6, last_result: u8 = 7, timer: u16 = 8, beliefs: [u8; 4] = 10,
        last_post: u8 = 14, flags: u8 = 15,
    }
    BoardHead 8 {
        epoch: u16 = 0, round: u8 = 2, turn: u8 = 3, posts: u8 = 4, referee: u8 = 5, task: u8 = 6,
        state: u8 = 7,
    }
    Post 8 {
        author: u8 = 0, kind: u8 = 1, subject: u8 = 2, heat: u8 = 3, value: i16 = 4, round: u8 = 6,
        answers: u8 = 7,
    }
    TraceHead 16 {
        magic: [u8; 4] = 0, version: u8 = 4, machine: u8 = 5, agents: u16 = 6, seed: u16 = 8,
        epoch: u16 = 10, count: u16 = 12, crc: u16 = 14,
    }
    /// A data event keeps its kind byte and uses the other seven as raw bytes.
    Event 8 { kind: u8 = 0, who: u8 = 1, ticks: u16 = 2, a: u8 = 4, b: u8 = 5, value: i16 = 6 }
    /// One line of the rule table.
    Rule 12 { goal: u8 = 0, first: [u8; 3] = 1, second: [u8; 3] = 4, tool: u8 = 7, args: [u8; 4] = 8 }
    /// Compiled role. Not in the document, which names a role table but gives no bytes for it.
    Role 16 {
        number: u8 = 0, steps: u8 = 1, ticks: u16 = 2, question_ticks: u16 = 4, says: u8 = 6,
        claim_sessions: u8 = 7, tool_count: u8 = 8, zero: u8 = 9, name: u16 = 10,
        standing: [u8; 4] = 12,
    }
    /// Compiled goal. Not in the document either.
    Goal 8 { number: u8 = 0, role: u8 = 1, flags: u8 = 2, slots: u8 = 3, done: [u8; 3] = 4, zero: u8 = 7 }
    Conversation 16 {
        number: u8 = 0, character: u8 = 1, flags: u8 = 2, next: u8 = 3, title: [u8; 10] = 4,
        crc: u16 = 14,
    }
    Turn 8 {
        number: u16 = 0, crc: u16 = 2, flags: u8 = 4, steps: u8 = 5, request: u8 = 6, answer: u8 = 7,
    }
}

/// A group of named byte values: a module of constants and the same list for the assembler.
pub struct Codes {
    pub name: &'static str,
    pub all: &'static [(&'static str, u8)],
}

macro_rules! codes {
    ($($(#[$note:meta])* $group:ident { $($name:ident = $value:literal),* $(,)? })*) => {
        $($(#[$note])* pub mod $group {
            $(pub const $name: u8 = $value;)*
            pub const ALL: &[(&str, u8)] = &[$((stringify!($name), $name)),*];
        })*
        pub const CODES: &[Codes] = &[$(Codes { name: stringify!($group), all: $group::ALL }),*];
    };
}

codes! {
    state {
        IDLE = 0, OBSERVE = 1, DECIDE = 2, CHECK = 3, ASK = 4, ACT = 5, NOTE = 6, SAY = 7, STOPPED = 8,
    }
    stop {
        NONE = 0, DONE = 1, ASKED = 2, CANNOT = 3, REFUSED = 4, DENIED = 5, STEPS = 6, TIME = 7,
        UNCHANGED = 8, CANCELLED = 9, STALE = 10, ERROR = 11, POWER = 12,
    }
    run_flag { CANCEL = 1, CONSENT = 2, FOREGROUND = 4, REPLAY = 8 }
    /// Kinds 1 to 7 also name what a tool takes and gives.
    slot_kind { EMPTY = 0, NUMBER = 1, TEXT = 2, DAY = 3, CHOICE = 4, ITEM = 5, FACT = 6, WIDE = 7 }
    source { NONE = 0, PLAYER = 1, RULE = 2, SHARE = 3, CLAIM = 4, TOOL = 5, HEARD = 6 }
    proposal { PASS = 0, CALL = 1, SAY = 2, ASK = 3, DONE = 4, CANNOT = 5 }
    chosen_by { RULES = 0, MODEL = 1, PLAYER = 2 }
    effect { PURE = 0, READ = 1, SESSION = 2, LASTING = 3 }
    tool_flag { CLASS = 3, ERASES = 4, UNDO = 8, CANCEL = 16, EARLY = 32, SOUND = 64, ZERO = 128 }
    consent { NONE = 0, ASKED = 1, YES = 2, NO = 3, USED = 4, STANDING = 5 }
    /// LEFT_OUT is a bit in the version byte of a card.
    card { VERSION = 1, LEFT_OUT = 128, SMALL = 64, LARGE = 128 }
    plan { WAITING = 0, WORKING = 1, DONE = 2, FAILED = 3, SKIPPED = 4, NO_LINE = 255 }
    memory_kind { BYTE = 1, NUMBER = 2, BITS = 3, TEXT = 4 }
    memory_flag { CLEARED = 1, SHARED = 2, WITHHELD = 4, SESSION = 8 }
    trust { CLAIM = 0, CHECKED = 1, CONFIRMED = 2 }
    post {
        CLAIM = 1, OBJECT = 2, OFFER = 3, SUPPORT = 4, ASK = 5, RULING = 6, WITHDRAWN = 7, NONE = 255,
    }
    board { CLOSED = 0, OPEN = 1, AGREED = 2, RULED = 3 }
    event {
        BEGIN = 1, INPUT = 2, CARD = 3, PROPOSAL = 4, CHECK = 5, CONSENT = 6, TOOL = 7, RESULT = 8,
        MEMORY = 9, POST = 10, STALE = 11, END = 12, SEED = 13, TIME = 14, DATA = 15,
    }
    /// Byte a of an input event. WAIT only carries time when the gap is over 65,535 ticks.
    input { WAIT = 0, TEXT = 1, PAD = 2, CUE = 3 }
    /// Byte a of a stale event: what was dropped.
    dropped { ANSWER = 1, RESULT = 2, QUESTION = 3 }
    pad { YES = 1, NO = 2, CANCEL = 4 }
    /// Byte a of a check event. 32 and up are for the tools themselves.
    refusal {
        OK = 0, NO_TOOL = 1, NOT_YOURS = 2, COUNT = 3, NO_SLOT = 4, EMPTY = 5, KIND = 6, UNUSED = 7,
        CHOICE = 8, NOT_DONE = 9, ALREADY_DONE = 10, WORLD = 11, BOARD = 12, PROPOSAL = 13, LINE = 14,
        CONSENT = 15, RANGE = 32, ORDER = 33, YEAR = 34, BLOCKED = 35, UNKNOWN = 36,
    }
    result { OK = 0, SLOW = 1, FAILED = 2, FULL = 3, REPEAT = 4, MISSING = 5, NO_ROOM = 6 }
    /// Same numbers as Lifecycle ABI v1.
    policy_refusal { NOT_READY = 1, BUSY = 2, BAD_CARD = 3, TOO_LARGE = 4 }
    /// Tool byte of a rule row below the first real tool. PLAN is an addition to the document.
    row { PASS = 1, SAY = 2, ASK = 3, DONE = 4, CANNOT = 5, PLAN = 6 }
    compare { IS = 0, NOT = 1, BELOW = 2, AT_LEAST = 3 }
    /// What a rule can look at. SLOT, BELIEF and POSTS take a number on top.
    field {
        ALWAYS = 0, PLAN = 1, INPUTS = 2, MISSING = 3, ROUND = 4, POSTED = 5, RULED = 6, LAST_TOOL = 7,
        LAST_RESULT = 8, MOOD = 9, POSE = 10, TARGET = 11, PATIENCE = 12, FLAGS = 13, SAID = 14,
        BELIEF = 16, SLOT = 32, POSTS = 64,
    }
    /// What the PLAN field holds.
    plan_is { NONE = 0, WAITING = 1, FINISHED = 2, FAILED = 3 }
    /// LAST_WORD: one rule of this goal says done, so a met goal gets one more step to say it.
    goal_flag { LAST_WORD = 1 }
    turn_flag { OPEN = 1, DONE = 2, STOPPED = 3, AUTHORED = 0, TOOL = 16, MEMORY = 32, MODEL = 48 }
    limit {
        STEPS = 15, ARGS = 4, NO_CHANGE = 2, ROLES = 16, FIRST_CHOICE = 128, FIRST_TOOL = 10,
        KIT_POST = 192, NOBODY = 127, NO_AGENT = 255, COMMIT = 165, TRACE_VERSION = 1,
    }
}

pub const MAGIC: [u8; 4] = *b"T4TR";

/// CRC-16/CCITT-FALSE: polynomial $1021, start $FFFF, no reflection.
pub fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |crc, byte| {
        (0..8).fold(crc ^ (u16::from(*byte) << 8), |crc, _| {
            if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            }
        })
    })
}

/// The name of a code, for people.
pub fn name_of(all: &[(&'static str, u8)], value: u8) -> &'static str {
    all.iter()
        .find(|(_, code)| *code == value)
        .map_or("UNKNOWN", |(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables of section 3 typed again by hand: record, size, and each field's offset.
    const PINNED: &[(&str, usize, &[usize])] = &[
        (
            "Run",
            32,
            &[
                0, 1, 2, 3, 4, 6, 8, 9, 10, 11, 12, 14, 15, 16, 17, 18, 19, 20, 22, 24, 26, 28, 30,
            ],
        ),
        ("Slot", 4, &[0, 1, 2]),
        ("Proposal", 16, &[0, 1, 2, 3, 4, 6, 7, 8, 10, 12]),
        ("ToolEntry", 16, &[0, 1, 2, 3, 4, 8, 9, 10, 12, 14]),
        ("Consent", 12, &[0, 1, 2, 4, 6, 8, 10, 11]),
        ("CardHead", 16, &[0, 1, 2, 4, 6, 7, 8, 9, 10, 14, 15]),
        ("CardFact", 4, &[0, 1, 2]),
        ("CardStep", 4, &[0, 1, 2]),
        ("PlanLine", 8, &[0, 1, 2, 6, 7]),
        ("Memory", 32, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10]),
        ("Stored", 40, &[0, 1, 2, 4, 6, 7, 8]),
        ("Agent", 16, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 14, 15]),
        ("BoardHead", 8, &[0, 2, 3, 4, 5, 6, 7]),
        ("Post", 8, &[0, 1, 2, 3, 4, 6, 7]),
        ("TraceHead", 16, &[0, 4, 5, 6, 8, 10, 12, 14]),
        ("Event", 8, &[0, 1, 2, 4, 5, 6]),
        ("Rule", 12, &[0, 1, 4, 7, 8]),
        ("Role", 16, &[0, 1, 2, 4, 6, 7, 8, 9, 10, 12]),
        ("Goal", 8, &[0, 1, 2, 3, 4, 7]),
        ("Conversation", 16, &[0, 1, 2, 3, 4, 14]),
        ("Turn", 8, &[0, 2, 4, 5, 6, 7]),
    ];

    #[test]
    fn every_size_and_offset_is_pinned() {
        assert_eq!(SHAPES.len(), PINNED.len());
        for (shape, (name, size, offsets)) in SHAPES.iter().zip(PINNED) {
            let found: Vec<usize> = shape.fields.iter().map(|field| field.1).collect();
            assert_eq!(
                (shape.name, shape.size, found.as_slice()),
                (*name, *size, *offsets)
            );
        }
    }

    #[test]
    fn fields_fill_each_record_and_words_are_even() {
        for shape in SHAPES {
            let mut next = 0;
            for (name, at, width) in shape.fields {
                assert_eq!(*at, next, "{}.{name}", shape.name);
                assert!(*width != 2 || at % 2 == 0, "{}.{name} is odd", shape.name);
                next += width;
            }
            assert_eq!(next, shape.size, "{}", shape.name);
        }
    }

    #[test]
    fn records_survive_a_round_trip_and_refuse_a_wrong_length() {
        let bytes: Vec<u8> = (1..=40).collect();
        macro_rules! trip {
            ($($name:ident),*) => {$(
                let record = $name::decode(&bytes[..$name::SIZE]).unwrap();
                assert_eq!(record.encode(), bytes[..$name::SIZE]);
                assert!($name::decode(&bytes[..$name::SIZE - 1]).is_none());
            )*};
        }
        trip!(
            Run, Slot, Proposal, ToolEntry, Consent, CardHead, CardFact, CardStep, PlanLine, Memory
        );
        trip!(
            Stored,
            Agent,
            BoardHead,
            Post,
            TraceHead,
            Event,
            Rule,
            Role,
            Goal,
            Conversation,
            Turn
        );
        assert_eq!(
            Run {
                epoch: 0x1234,
                ..Run::default()
            }
            .encode()[4..6],
            [0x34, 0x12]
        );
    }

    #[test]
    fn the_checksum_is_ccitt_false() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }
}
