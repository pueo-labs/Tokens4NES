//! Carrying parcels in pieces over a link where one side asks and the other answers.
//!
//! - The asker sends one request and waits. It sends the same bytes again until the answer
//!   comes. Requests are numbered, and an answer carries the number of its request.
//! - The answerer never speaks first. A repeated request gets the same answer and has no second
//!   effect.
//! - A piece is a request when the asker sends it, and an answer to `Want` when it fetches one.
//!
//! A parcel is its body and the body's CRC-32. Its number comes from that checksum, so after a
//! reset the same parcel has the same number, and the other side still knows which pieces it has.
//!
//! The data of `Have` and `Want` is the CRC-32 of the finished body (zero before that), then one
//! bit for each piece, lowest bit first. `No` says 1 for "too long" and 2 for "begin again".

use super::bytes::{crc16, crc32};
use super::packet::{Kind, Packet};
use std::collections::VecDeque;

pub const TOO_LONG: u8 = 1;
pub const AGAIN: u8 = 2;
/// How often a request is sent before the asker pauses.
pub const PATIENCE: u32 = 12;
/// Finished parcels a receiver remembers, to answer late pieces.
pub const REMEMBER: usize = 8;
/// Whole parcels that wait for the program. While this many wait, the last piece of another one
/// is not taken, and the other side sends it again.
pub const HOLD: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Sending,
    Done,
    /// The other side has no room for this parcel.
    TooLong,
}

/// A parcel on its way out, on either side.
pub struct Outgoing {
    kind: Kind,
    whole: Vec<u8>,
    sum: u32,
    number: u16,
    size: usize,
    have: Vec<bool>,
    pub state: State,
}

impl Outgoing {
    /// `size` is the data in a packet. `None` when the parcel needs more than 255 pieces.
    pub fn new(kind: Kind, body: &[u8], size: usize) -> Option<Self> {
        let sum = crc32(&[body]);
        let whole = [body, &sum.to_le_bytes()].concat();
        let pieces = whole.len().div_ceil(size);
        (kind.is_parcel() && pieces <= 255).then(|| Self {
            kind,
            whole,
            sum,
            number: sum as u16,
            size,
            have: vec![false; pieces],
            state: State::Sending,
        })
    }

    fn next(&self, request: u8) -> Option<Packet> {
        let piece = self.have.iter().position(|have| !have)?;
        let from = piece * self.size;
        (self.state == State::Sending).then(|| Packet {
            kind: self.kind,
            parcel: self.number,
            piece: piece as u8,
            pieces: self.have.len() as u8,
            request,
            data: self.whole[from..self.whole.len().min(from + self.size)].to_vec(),
        })
    }

    /// Learn what the other side has. Anything about another parcel changes nothing.
    fn learn(&mut self, packet: &Packet) {
        if packet.parcel != self.number || self.state != State::Sending {
            return;
        }
        match (packet.kind, &packet.data[..]) {
            (Kind::Have | Kind::Want, [a, b, c, d, bits @ ..]) => {
                if bits.len() != self.have.len().div_ceil(8) {
                    return;
                }
                for (piece, have) in self.have.iter_mut().enumerate() {
                    *have |= bits[piece / 8] >> (piece % 8) & 1 == 1;
                }
                if self.have.iter().all(|have| *have) {
                    if u32::from_le_bytes([*a, *b, *c, *d]) == self.sum {
                        self.state = State::Done;
                    } else {
                        // Another parcel with the same number was finished there.
                        self.number = self.number.wrapping_add(1);
                        self.have.fill(false);
                    }
                }
            }
            (Kind::No, [TOO_LONG]) => self.state = State::TooLong,
            (Kind::No, [AGAIN]) => self.have.fill(false),
            _ => {}
        }
    }
}

/// A parcel that is arriving.
struct Arriving {
    kind: Kind,
    number: u16,
    pieces: Vec<Option<Vec<u8>>>,
}

/// The receiving half of either side. It holds one unfinished parcel.
pub struct Receiver {
    longest: usize,
    now: Option<Arriving>,
    /// Kind, number, checksum and pieces.
    finished: VecDeque<(Kind, u16, u32, usize)>,
}

/// A parcel that is whole.
pub type Whole = (Kind, Vec<u8>);

fn say(kind: Kind, parcel: u16, data: Vec<u8>) -> Packet {
    Packet {
        kind,
        parcel,
        piece: 0,
        pieces: 1,
        request: 0,
        data,
    }
}

fn have(number: u16, sum: u32, pieces: impl ExactSizeIterator<Item = bool>) -> Packet {
    let mut data = sum.to_le_bytes().to_vec();
    data.resize(4 + pieces.len().div_ceil(8), 0);
    for (piece, here) in pieces.enumerate() {
        data[4 + piece / 8] |= u8::from(here) << (piece % 8);
    }
    say(Kind::Have, number, data)
}

impl Receiver {
    pub fn new(longest: usize) -> Self {
        Self {
            longest,
            now: None,
            finished: VecDeque::new(),
        }
    }

    /// Take a piece. Gives what to say about it, and the parcel once, when it becomes whole.
    /// Without `room` nothing becomes whole.
    fn take(&mut self, packet: Packet, room: bool) -> (Packet, Option<Whole>) {
        let Packet {
            kind,
            parcel: number,
            data,
            ..
        } = packet;
        let (piece, pieces) = (usize::from(packet.piece), usize::from(packet.pieces));
        let no = |why: u8| (say(Kind::No, number, vec![why]), None);
        let all = || (0..pieces).map(|_| true);
        let mut old = self.finished.iter();
        if let Some((_, _, sum, _)) =
            old.find(|old| (old.0, old.1, old.3) == (kind, number, pieces))
        {
            return (have(number, *sum, all()), None);
        }
        // Every piece but the last has the same size, so this is the least the parcel can take.
        if piece + 1 < pieces && (pieces - 1) * data.len() > self.longest {
            return no(TOO_LONG);
        }
        let same =
            |now: &Arriving| (now.kind, now.number, now.pieces.len()) == (kind, number, pieces);
        let now = match &mut self.now {
            Some(now) if same(now) => now,
            other => other.insert(Arriving {
                kind,
                number,
                pieces: vec![None; pieces],
            }),
        };
        let missing = now.pieces.iter().filter(|piece| piece.is_none()).count();
        if room || missing > 1 {
            now.pieces[piece].get_or_insert(data);
        }
        let here = now.pieces.iter().map(Option::is_some);
        if !here.clone().all(|here| here) {
            return (have(number, 0, here), None);
        }
        let now = self.now.take().expect("the parcel that just became whole");
        let mut whole: Vec<u8> = now.pieces.into_iter().flatten().flatten().collect();
        let Some(at) = whole
            .len()
            .checked_sub(4)
            .filter(|_| whole.len() <= self.longest)
        else {
            return no(TOO_LONG);
        };
        let sum = whole.split_off(at);
        let found = crc32(&[&whole]);
        if sum != found.to_le_bytes() {
            return no(AGAIN);
        }
        if self.finished.len() == REMEMBER {
            self.finished.pop_front();
        }
        self.finished.push_back((kind, number, found, pieces));
        (have(number, found, all()), Some((kind, whole)))
    }
}

/// What both sides have.
pub struct Side {
    pub out: Option<Outgoing>,
    receiver: Receiver,
    /// What has arrived, at most [`HOLD`] parcels. Take them out to make room.
    pub got: Vec<Whole>,
}

impl Side {
    fn new(longest: usize) -> Self {
        Self {
            out: None,
            receiver: Receiver::new(longest),
            got: Vec::new(),
        }
    }
    fn take(&mut self, packet: Packet) -> Packet {
        let (answer, whole) = self.receiver.take(packet, self.got.len() < HOLD);
        self.got.extend(whole);
        answer
    }
}

/// The side that speaks first. Time is in any unit that all calls agree on.
pub struct Asker {
    pub side: Side,
    number: u8,
    /// The request that has no answer yet, when to send it again, and how often it was sent.
    open: Option<(Packet, u64, u32)>,
    wait: u64,
    /// What to say about the last piece that was fetched.
    about: Option<Packet>,
    pub paused: bool,
}

impl Asker {
    /// `wait` is how long an answer may take.
    pub fn new(longest: usize, wait: u64) -> Self {
        Self {
            side: Side::new(longest),
            number: 0,
            open: None,
            wait,
            about: None,
            paused: false,
        }
    }

    /// The next packet, when it is time for one. Call this only when the wire is free.
    pub fn step(&mut self, now: u64) -> Option<Packet> {
        if self.paused {
            return None;
        }
        if let Some((packet, due, tries)) = &mut self.open {
            if now < *due {
                return None;
            }
            if *tries == PATIENCE {
                self.paused = true;
                return None;
            }
            (*due, *tries) = (now + self.wait, *tries + 1);
            return Some(packet.clone());
        }
        self.number = self.number.wrapping_add(1);
        let piece = self.side.out.as_ref().and_then(|out| out.next(self.number));
        let packet = piece.unwrap_or_else(|| {
            let about = self.about.clone();
            let mut packet = about.unwrap_or_else(|| say(Kind::Want, 0, Vec::new()));
            if packet.kind == Kind::Have {
                packet.kind = Kind::Want;
            }
            packet.request = self.number;
            packet
        });
        self.open = Some((packet.clone(), now + self.wait, 1));
        Some(packet)
    }

    /// Take an answer. Anything that is not the answer to the open request is ignored.
    pub fn hear(&mut self, packet: Packet) {
        let Some((open, _, _)) = &self.open else {
            return;
        };
        let fits = match open.kind {
            Kind::Want | Kind::No => packet.kind == Kind::Nothing || packet.kind.is_parcel(),
            _ => matches!(packet.kind, Kind::Have | Kind::No),
        };
        if packet.request != open.request || !fits {
            return;
        }
        self.open = None;
        match packet.kind {
            Kind::Have | Kind::No => {
                if let Some(out) = &mut self.side.out {
                    out.learn(&packet);
                }
            }
            Kind::Nothing => self.about = None,
            _ => self.about = Some(self.side.take(packet)),
        }
    }

    /// Go on after a pause. Pieces that arrived are not sent again.
    pub fn resume(&mut self) {
        self.paused = false;
        self.open = None;
    }
}

/// The side that only answers.
pub struct Answerer {
    pub side: Side,
    last: Option<(u8, u16, Packet)>,
}

impl Answerer {
    pub fn new(longest: usize) -> Self {
        Self {
            side: Side::new(longest),
            last: None,
        }
    }

    /// Answer a request. `None` for a packet that is not a request.
    pub fn hear(&mut self, packet: Packet) -> Option<Packet> {
        let (number, sum) = (packet.request, crc16(&packet.to_bytes()));
        if let Some((last, same, answer)) = &self.last
            && (*last, *same) == (number, sum)
        {
            return Some(answer.clone());
        }
        let mut answer = match packet.kind {
            Kind::Have | Kind::Nothing => return None,
            Kind::Want | Kind::No => {
                let out = self.side.out.as_mut();
                let piece = out.and_then(|out| {
                    out.learn(&packet);
                    out.next(number)
                });
                piece.unwrap_or_else(|| say(Kind::Nothing, 0, Vec::new()))
            }
            _ => self.side.take(packet),
        };
        answer.request = number;
        self.last = Some((number, sum, answer.clone()));
        Some(answer)
    }
}
