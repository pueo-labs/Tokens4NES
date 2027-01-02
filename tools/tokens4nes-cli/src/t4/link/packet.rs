//! What goes over the wire: packets of at most 124 bytes, found again after damage.
//! Every adapter we know of takes 127.
//!
//! | Offset | Size | Field |
//! | ---: | ---: | --- |
//! | 0 | 2 | The letters `T4` |
//! | 2 | 1 | Version, 1 |
//! | 3 | 1 | Kind |
//! | 4 | 2 | Parcel, low byte first |
//! | 6 | 1 | Piece, from 0 |
//! | 7 | 1 | Number of pieces, 1 to 255 |
//! | 8 | 1 | Bytes of data, 0 to 112 |
//! | 9 | 1 | Number of the request, and the same in its answer |
//! | 10 | n | Data |
//! | 10 + n | 2 | CRC-16/CCITT-FALSE of everything before, low byte first |
//!
//! The checksum finds accidents. It does not stop anyone who wants to change a packet.

use super::bytes::crc16;

pub const START: [u8; 2] = *b"T4";
pub const VERSION: u8 = 1;
pub const HEADER: usize = 10;
pub const OVERHEAD: usize = HEADER + 2;
pub const MOST_DATA: usize = 112;
pub const LONGEST: usize = OVERHEAD + MOST_DATA;

/// What a packet, or the parcel it is a piece of, is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Who is there: see [`Greeting`].
    Greeting = 1,
    /// Plain play, readable by anyone. The data begins with a turn number.
    Play = 2,
    Letter = 3,
    Answer = 4,
    /// The two steps of a meeting. Cable only.
    Ask = 5,
    Give = 6,
    /// The two steps of making a friend at a distance.
    Invite = 7,
    Welcome = 8,
    /// A request for the next piece. The data says which are here, as in `Have`.
    Want = 12,
    /// An answer to `Want` when there is nothing to send.
    Nothing = 13,
    /// An answer to a piece: which pieces have arrived.
    Have = 14,
    /// The parcel cannot be taken. One byte of data says why.
    No = 15,
}

impl Kind {
    const ALL: [Self; 12] = [
        Self::Greeting,
        Self::Play,
        Self::Letter,
        Self::Answer,
        Self::Ask,
        Self::Give,
        Self::Invite,
        Self::Welcome,
        Self::Want,
        Self::Nothing,
        Self::Have,
        Self::No,
    ];
    /// Sent in pieces, and not an answer about pieces.
    pub fn is_parcel(self) -> bool {
        (self as u8) < 12
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub kind: Kind,
    pub parcel: u16,
    pub piece: u8,
    pub pieces: u8,
    pub request: u8,
    pub data: Vec<u8>,
}

impl Packet {
    pub fn to_bytes(&self) -> Vec<u8> {
        assert!(self.data.len() <= MOST_DATA && self.piece < self.pieces);
        let mut out = START.to_vec();
        out.extend([VERSION, self.kind as u8]);
        out.extend(self.parcel.to_le_bytes());
        out.extend([self.piece, self.pieces, self.data.len() as u8, self.request]);
        out.extend(&self.data);
        out.extend(crc16(&out).to_le_bytes());
        out
    }
}

/// Finds packets in a stream of bytes that may begin, break or go wrong anywhere.
#[derive(Default)]
pub struct Finder {
    /// Never longer than one packet.
    held: Vec<u8>,
}

enum Found {
    Packet(Packet),
    More,
    Nothing,
}

impl Finder {
    /// Take one byte. After a mistake the bytes held are searched again, so a damaged length
    /// cannot hide the good packet that follows.
    pub fn take(&mut self, byte: u8) -> Option<Packet> {
        self.held.push(byte);
        loop {
            match look(&self.held) {
                Found::More => return None,
                Found::Packet(packet) => {
                    self.held.drain(..OVERHEAD + packet.data.len());
                    return Some(packet);
                }
                Found::Nothing => {
                    self.held.remove(0);
                }
            }
        }
    }
}

fn look(held: &[u8]) -> Found {
    let wrong = |at: usize, good: fn(u8) -> bool| held.get(at).is_some_and(|byte| !good(*byte));
    if wrong(0, |b| b == START[0])
        || wrong(1, |b| b == START[1])
        || wrong(2, |b| b == VERSION)
        || wrong(3, |b| Kind::ALL.iter().any(|kind| *kind as u8 == b))
        || wrong(7, |b| b > 0)
        || wrong(8, |b| usize::from(b) <= MOST_DATA)
    {
        return Found::Nothing;
    }
    let Some(length) = held.get(8).map(|length| usize::from(*length)) else {
        return Found::More;
    };
    if held.len() < OVERHEAD + length {
        return Found::More;
    }
    let (body, sum) = held[..OVERHEAD + length].split_at(HEADER + length);
    let kind = Kind::ALL.iter().find(|kind| **kind as u8 == body[3]);
    match kind {
        Some(kind) if crc16(body).to_le_bytes() == sum && body[6] < body[7] => {
            Found::Packet(Packet {
                kind: *kind,
                parcel: u16::from_le_bytes([body[4], body[5]]),
                piece: body[6],
                pieces: body[7],
                request: body[9],
                data: body[HEADER..].to_vec(),
            })
        }
        _ => Found::Nothing,
    }
}

/// What a machine can take. Both sides then use the smaller numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Greeting {
    pub machine: u8,
    /// Most bytes of data in a packet, 16 to 112.
    pub data: u8,
    /// Longest parcel, its checksum included.
    pub parcel: u16,
}

impl Greeting {
    pub fn to_bytes(self) -> Vec<u8> {
        let [low, high] = self.parcel.to_le_bytes();
        vec![VERSION, self.machine, self.data, 0, low, high]
    }
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let &[VERSION, machine, data, 0, low, high] = bytes else {
            return None;
        };
        (16..=112).contains(&data).then_some(Self {
            machine,
            data,
            parcel: u16::from_le_bytes([low, high]),
        })
    }
    pub fn agree(self, other: Self) -> (u8, u16) {
        (self.data.min(other.data), self.parcel.min(other.parcel))
    }
}

/// The body of a plain message. Two parcels with the same bytes count as one parcel, so
/// every move carries its turn.
pub fn play(turn: u16, text: &[u8]) -> Vec<u8> {
    [&turn.to_le_bytes(), text].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(length: usize) -> Packet {
        Packet {
            kind: Kind::Play,
            parcel: 0x3454,
            piece: 1,
            pieces: 4,
            request: 84,
            // Full of packet starts, to confuse the finder.
            data: b"T4\x01\x02".iter().copied().cycle().take(length).collect(),
        }
    }

    fn find(bytes: &[u8]) -> Vec<Packet> {
        let mut finder = Finder::default();
        let found = bytes.iter().filter_map(|byte| finder.take(*byte)).collect();
        assert!(finder.held.len() < LONGEST);
        found
    }

    #[test]
    fn packets_are_found_between_noise() {
        for length in [0, 1, 31, 112] {
            let bytes = packet(length).to_bytes();
            assert_eq!(bytes.len(), length + OVERHEAD);
            let noisy = [b"TTT4", &bytes[..], b"T4\x01", &bytes, &bytes].concat();
            assert_eq!(find(&noisy), vec![packet(length); 3]);
        }
    }

    #[test]
    fn a_damaged_packet_is_never_taken_and_the_next_one_is() {
        let good = packet(20).to_bytes();
        for at in 0..good.len() {
            for bit in 0..8 {
                let mut bad = good.clone();
                bad[at] ^= 1 << bit;
                // Enough good packets to end any wrong length.
                let all = [&bad[..], &good.repeat(6)].concat();
                let found = find(&all);
                assert!(found.iter().all(|found| *found == packet(20)), "{at}.{bit}");
                assert!(found.len() >= 5, "{at}.{bit}");
            }
            let cut = [&good[..at], &good.repeat(6)].concat();
            assert!(find(&cut).len() >= 5);
        }
    }

    #[test]
    fn greetings_settle_on_the_smaller_numbers() {
        let small = Greeting {
            machine: 1,
            data: 32,
            parcel: 1024,
        };
        let large = Greeting {
            machine: 5,
            data: 112,
            parcel: 4096,
        };
        assert_eq!(small.agree(large), (32, 1024));
        assert_eq!(Greeting::from_bytes(&small.to_bytes()), Some(small));
        assert_eq!(Greeting::from_bytes(&[1, 1, 8, 0, 0, 4]), None);
    }
}
