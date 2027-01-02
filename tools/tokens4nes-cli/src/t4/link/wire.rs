//! A bad wire, made from a fixed seed: it loses, repeats, reorders, delays, damages and cuts.
//!
//! It knows nothing about any adapter. The speeds below are estimates for planning, and no
//! machine has been measured.

use super::bytes::Notes;
use super::carry::{Answerer, Asker, Outgoing, Side, State};
use super::packet::{Finder, Kind, Packet};

/// How one machine is expected to send. ESTIMATES until measured on real hardware.
#[derive(Debug)]
pub struct Speed {
    pub name: &'static str,
    /// The machine number of the agent kit.
    pub machine: u8,
    pub bytes_per_second: u64,
    /// Data in one packet.
    pub data: usize,
    /// Longest parcel it is expected to hold.
    pub parcel: usize,
}

const fn speed(
    name: &'static str,
    machine: u8,
    bytes_per_second: u64,
    data: usize,
    parcel: usize,
) -> Speed {
    Speed {
        name,
        machine,
        bytes_per_second,
        data,
        parcel,
    }
}

pub const SPEEDS: [Speed; 6] = [
    speed("nes", 1, 60, 32, 512),
    speed("gb", 2, 500, 32, 2048),
    speed("c64", 3, 240, 64, 2048),
    speed("snes", 4, 960, 64, 2048),
    speed("amiga", 5, 1900, 112, 4096),
    speed("gba", 6, 3800, 112, 4096),
];

pub fn by_name(name: &str) -> Option<&'static Speed> {
    SPEEDS.iter().find(|speed| speed.name == name)
}

/// What goes wrong, each in packets out of a thousand.
#[derive(Clone, Copy, Debug, Default)]
pub struct Faults {
    pub lose: u32,
    pub repeat: u32,
    /// Held back long enough for later packets to pass.
    pub reorder: u32,
    pub delay: u32,
    pub damage: u32,
    /// The end of the packet never comes.
    pub cut: u32,
}

impl Faults {
    pub const NONE: Self = Self::all(0);
    pub const fn all(each: u32) -> Self {
        Self {
            lose: each,
            repeat: each,
            reorder: each,
            delay: each,
            damage: each,
            cut: each,
        }
    }
}

/// SplitMix64. For the simulator only, never for a key.
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }
    fn hit(&mut self, of_thousand: u32) -> bool {
        self.below(1000) < of_thousand.into()
    }
}

/// One direction of the wire. Times are in milliseconds.
pub struct Wire {
    dice: Dice,
    faults: Faults,
    bytes_per_second: u64,
    free: u64,
    order: u64,
    flying: Vec<(u64, u64, Vec<u8>)>,
    /// Nothing passes while it is unplugged.
    pub unplugged: bool,
    pub sent: u64,
}

impl Wire {
    pub fn new(seed: u64, faults: Faults, bytes_per_second: u64) -> Self {
        Self {
            dice: Dice(seed),
            faults,
            bytes_per_second,
            free: 0,
            order: 0,
            flying: Vec::new(),
            unplugged: false,
            sent: 0,
        }
    }

    pub fn is_free(&self, now: u64) -> bool {
        now >= self.free
    }

    pub fn send(&mut self, now: u64, bytes: &[u8]) {
        let time = (bytes.len() as u64 * 1000).div_ceil(self.bytes_per_second);
        self.free = now.max(self.free) + time;
        self.sent += bytes.len() as u64;
        let (faults, dice) = (self.faults, &mut self.dice);
        if dice.hit(faults.lose) || self.unplugged {
            return;
        }
        let mut bytes = bytes.to_vec();
        if dice.hit(faults.damage) {
            let at = dice.below(bytes.len() as u64) as usize;
            bytes[at] ^= 1 << dice.below(8);
        }
        if dice.hit(faults.cut) {
            bytes.truncate(dice.below(bytes.len() as u64) as usize);
        }
        let mut when = self.free;
        if dice.hit(faults.delay) {
            when += dice.below(4 * time + 1);
        }
        if dice.hit(faults.reorder) {
            when += time * (2 + dice.below(4));
        }
        for copy in 0..=u64::from(dice.hit(faults.repeat)) {
            self.order += 1;
            self.flying
                .push((when + copy * time, self.order, bytes.clone()));
        }
    }

    /// Everything that has arrived by now, packet after packet.
    pub fn arrived(&mut self, now: u64) -> Vec<Vec<u8>> {
        let late = self.flying.extract_if(.., |(when, _, _)| *when <= now);
        let mut here: Vec<_> = late.collect();
        here.sort();
        here.into_iter().map(|(_, _, bytes)| bytes).collect()
    }
}

/// Two machines and the wire between them. The first one asks and the second one answers.
pub struct Link {
    pub now: u64,
    pub asker: Asker,
    pub answerer: Answerer,
    finders: [Finder; 2],
    answers: Vec<Packet>,
    /// From the asker to the answerer, and back.
    pub wires: [Wire; 2],
    size: usize,
}

impl Link {
    /// The slower machine sets the pace, and the smaller one the size of a packet.
    pub fn new(seed: u64, faults: Faults, a: &Speed, b: &Speed) -> Self {
        let pace = a.bytes_per_second.min(b.bytes_per_second);
        let size = a.data.min(b.data);
        let wire = |seed| Wire::new(seed, faults, pace);
        // Time for a full packet each way, and some more.
        let wait = 3 * 1000 * (size as u64 + 12) / pace + 50;
        Self {
            now: 0,
            asker: Asker::new(a.parcel, wait),
            answerer: Answerer::new(b.parcel),
            finders: Default::default(),
            answers: Vec::new(),
            wires: [wire(seed), wire(seed ^ 0xffff_0000)],
            size,
        }
    }

    pub fn side(&mut self, end: usize) -> &mut Side {
        match end {
            0 => &mut self.asker.side,
            _ => &mut self.answerer.side,
        }
    }

    /// One millisecond.
    pub fn step(&mut self, notes: &mut impl Notes) {
        let now = self.now;
        let [there, back] = &mut self.wires;
        let [at_asker, at_answerer] = &mut self.finders;
        for byte in back.arrived(now).concat() {
            if let Some(packet) = at_asker.take(byte) {
                self.asker.hear(packet);
            }
        }
        for byte in there.arrived(now).concat() {
            if let Some(packet) = at_answerer.take(byte) {
                self.answers.extend(self.answerer.hear(packet));
            }
        }
        if there.is_free(now)
            && let Some(packet) = self.asker.step(now)
        {
            let bytes = packet.to_bytes();
            there.send(now, &bytes);
            notes.note(&format!("{now} ms, asker sends"), || bytes);
        }
        if back.is_free(now) && !self.answers.is_empty() {
            let bytes = self.answers.remove(0).to_bytes();
            back.send(now, &bytes);
            notes.note(&format!("{now} ms, answerer sends"), || bytes);
        }
        self.now += 1;
    }

    /// Put a parcel in the hands of one end. False when it is too long for any wire.
    pub fn load(&mut self, from: usize, kind: Kind, body: &[u8]) -> bool {
        let out = Outgoing::new(kind, body, self.size);
        self.side(from).out = out;
        self.side(from).out.is_some()
    }

    /// Run until the parcel of `from` is delivered or refused. `None` when the asker pauses.
    pub fn run(&mut self, from: usize, notes: &mut impl Notes) -> Option<State> {
        loop {
            match self.side(from).out.as_ref().map(|out| out.state) {
                Some(State::Sending) if self.asker.paused => return None,
                Some(State::Sending) => self.step(notes),
                state => return state,
            }
        }
    }

    /// Carry one parcel, and give what the other end took.
    pub fn carry(
        &mut self,
        from: usize,
        kind: Kind,
        body: &[u8],
        notes: &mut impl Notes,
    ) -> Option<Vec<Vec<u8>>> {
        let done = self.load(from, kind, body) && self.run(from, notes) == Some(State::Done);
        let got = std::mem::take(&mut self.side(1 - from).got);
        done.then(|| got.into_iter().map(|(_, body)| body).collect())
    }
}
