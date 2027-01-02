//! One friendship as it is kept in a save, and how it gets there without losing its place.
//!
//! The rule that matters most: a number is used up in the save before the letter exists.
//! A power cut then wastes a number. It never uses one twice.

use super::bytes::{Refusal, Secret, crc32, take};
use super::hpke::SECRET;
use super::keccak::Kmac;

pub const ID: usize = 8;
pub const NAME: usize = 12;
/// Which algorithms, in every sealed thing next to the version, and in the save. 1 is
/// ChaCha20-Poly1305 with keys from KMAC256, and X-Wing draft 11 in HPKE draft 06 where a key
/// exchange takes part. When the drafts change, the changed recipe gets a new number.
pub const RECIPE: u8 = 1;
/// Bytes of one friendship record.
pub const RECORD: usize = 348;
/// A record with its turn number and checksum. Two of them are kept.
pub const SLOT: usize = RECORD + 8;
/// How far to jump when one of the two copies cannot be read.
pub const SKIP: u32 = 64;
/// Test friendships say so at the start of their public name.
pub const TEST_ID: &[u8; 4] = b"TEST";

const LINE: usize = 146;
/// How many of the last letters are remembered one by one.
pub const WINDOW: usize = 32;

/// What the secret of an epoch is used for. Nothing else is ever made from it.
pub mod label {
    pub const LETTER: &[u8] = b"t4-letter";
    pub const SALT: &[u8] = b"t4-salt";
    pub const CODE: &[u8] = b"t4-code";
    pub const RENEWAL: &[u8] = b"t4-renew";
}

mod flag {
    pub const TAKER: u8 = 1;
    pub const PROVEN: u8 = 2;
    pub const SPARE: u8 = 4;
    pub const ASKED: u8 = 8;
    pub const CHECKED: u8 = 16;
    pub const TEST: u8 = 128;
    pub const ALL: u8 = TAKER | PROVEN | SPARE | ASKED | CHECKED | TEST;
}

/// Whether this program may touch real friendships or only test ones. Never both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum World {
    Real,
    Test,
}

/// How far a renewal is on this side. Show the player anything but `No` as "not finished".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renewal {
    No,
    /// We asked, and have no answer yet.
    Asked,
    /// We answered, and still write with the old secret until the friend uses the new one.
    Answered,
    /// We write with the new secret, and still open letters with the old one.
    Switched,
}

/// One secret and the counters that belong to it.
#[derive(Debug)]
pub struct Line {
    /// 0 for a secret handed over by cable, 1 for one made at a distance. A renewal adds 1.
    pub epoch: u16,
    /// The number of the next letter we write. Starts at 1.
    pub next: u32,
    /// The highest number opened from the friend.
    pub high: u32,
    /// Bit n is set when letter `high - n` was opened.
    window: u32,
    /// The newest request for a renewal that we answered with this secret.
    pub answered: u32,
    /// Two bytes of the tag of every letter in the window. They tell the same letter that came
    /// twice from another one under the same number.
    marks: [[u8; 2]; WINDOW],
    pub secret: Secret<SECRET>,
}

impl Line {
    pub fn new(epoch: u16, secret: Secret<SECRET>) -> Self {
        Self {
            epoch,
            next: 1,
            high: 0,
            window: 0,
            answered: 0,
            marks: [[0; 2]; WINDOW],
            secret,
        }
    }

    /// The key derivation function of SP 800-108r1, section 4.4, with KMAC256: the secret of
    /// the epoch is the key and `label` is the label. Absorb the context, then finish.
    pub fn derive(&self, label: &[u8]) -> Kmac {
        Kmac::new(self.secret.open(), label)
    }

    /// Note a genuine letter as opened, or say why it is not a new one.
    pub fn accept(&mut self, number: u32, mark: [u8; 2]) -> Result<(), Refusal> {
        let place = number as usize % WINDOW;
        if number > self.high {
            let by = number - self.high;
            self.window = self.window.checked_shl(by).unwrap_or(0) | 1;
            self.high = number;
            self.marks[place] = mark;
            return Ok(());
        }
        let back = self.high - number;
        if number == 0 || back >= WINDOW as u32 {
            return Err(Refusal::TooOld);
        }
        if self.window >> back & 1 == 1 {
            return Err(if self.marks[place] == mark {
                Refusal::Repeat
            } else {
                Refusal::WentBack
            });
        }
        self.window |= 1 << back;
        self.marks[place] = mark;
        Ok(())
    }

    fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.epoch.to_le_bytes());
        for number in [self.next, self.high, self.window, self.answered] {
            out.extend(number.to_le_bytes());
        }
        out.extend(self.marks.as_flattened());
        out.extend(self.secret.open());
    }

    fn read(bytes: &[u8]) -> Self {
        let number = |at| u32::from_le_bytes(take(bytes, at));
        Self {
            epoch: u16::from_le_bytes(take(bytes, 0)),
            next: number(2),
            high: number(6),
            window: number(10),
            answered: number(14),
            marks: std::array::from_fn(|i| take(bytes, 18 + 2 * i)),
            secret: Secret::new(take(bytes, 82)),
        }
    }
}

/// Everything one machine knows about one friend.
#[derive(Debug)]
pub struct Friend {
    /// The public name of the friendship. Chosen by chance, and the same on both sides.
    pub id: [u8; ID],
    /// What the friend calls themselves. Only for the screen: it proves nothing.
    pub name: [u8; NAME],
    /// The one who took the secret at the meeting, and not the one who gave it.
    pub taker: bool,
    pub test: bool,
    /// A letter from the friend has opened, so both sides hold the same secret.
    pub proven: bool,
    /// The friends met in person, or have compared the code.
    pub checked: bool,
    pub line: Line,
    /// During a renewal: the secret that is coming, or the one that is going.
    pub spare: Option<Line>,
    /// The private key of a renewal we asked for.
    pub asked: Option<Secret<32>>,
}

impl Friend {
    /// A new friendship. One made by cable starts at epoch 0 and needs no code.
    pub(super) fn new(id: [u8; ID], name: [u8; NAME], taker: bool, test: bool, line: Line) -> Self {
        Self {
            id,
            name,
            taker,
            test,
            proven: false,
            checked: line.epoch == 0,
            line,
            spare: None,
            asked: None,
        }
    }

    pub fn to_bytes(&self) -> Secret<RECORD> {
        let mut out = Vec::with_capacity(RECORD);
        let mut flags = 0;
        for (set, bit) in [
            (self.taker, flag::TAKER),
            (self.proven, flag::PROVEN),
            (self.checked, flag::CHECKED),
            (self.spare.is_some(), flag::SPARE),
            (self.asked.is_some(), flag::ASKED),
            (self.test, flag::TEST),
        ] {
            flags |= if set { bit } else { 0 };
        }
        out.extend([1, flags]);
        out.extend(self.name);
        out.extend(self.id);
        out.extend([RECIPE, 0]);
        self.line.write(&mut out);
        match &self.spare {
            Some(line) => line.write(&mut out),
            None => out.extend([0; LINE]),
        }
        out.extend(self.asked.as_ref().map_or([0; 32], |key| *key.open()));
        let record = Secret::with(|record: &mut [u8; RECORD]| record.copy_from_slice(&out));
        super::bytes::wipe(&mut out);
        record
    }

    /// A test friendship is refused in the real world, and a real one in a test.
    pub fn from_bytes(world: World, bytes: &[u8; RECORD]) -> Result<Self, Refusal> {
        // A flag that is not known here may mean something that must not be ignored.
        if bytes[0] != 1 || bytes[1] & !flag::ALL != 0 || bytes[22..24] != [RECIPE, 0] {
            return Err(Refusal::Version);
        }
        let has = |bit| bytes[1] & bit != 0;
        let id: [u8; ID] = take(bytes, 14);
        let test = has(flag::TEST);
        if test != (world == World::Test) || test != id.starts_with(TEST_ID) {
            return Err(Refusal::TestKey);
        }
        Ok(Self {
            id,
            name: take(bytes, 2),
            taker: has(flag::TAKER),
            test,
            proven: has(flag::PROVEN),
            checked: has(flag::CHECKED),
            line: Line::read(&bytes[24..]),
            spare: has(flag::SPARE).then(|| Line::read(&bytes[24 + LINE..])),
            asked: has(flag::ASKED).then(|| Secret::new(take(bytes, 24 + 2 * LINE))),
        })
    }

    /// How far a renewal is. Letters still written with the old secret are only as safe as
    /// that one was.
    pub fn renewal(&self) -> Renewal {
        match &self.spare {
            Some(spare) if spare.epoch > self.line.epoch => Renewal::Answered,
            Some(_) => Renewal::Switched,
            None if self.asked.is_some() => Renewal::Asked,
            None => Renewal::No,
        }
    }

    /// Twenty letters that are the same on both sides only if the secret is the same.
    ///
    /// During a renewal the two sides may be one epoch apart, so there is no code then.
    ///
    /// Friends read them to each other in person or by voice. Someone in the middle has a
    /// different secret with each of them. To get past the code they would have to try about
    /// 2^100 secrets. One try is only a few cheap hashes on their own machine, for example with
    /// another name each time, and nobody notices. So the code must not get shorter. A listener on a cable has the same secret, and this cannot show that.
    pub fn code(&self) -> Result<String, Refusal> {
        if self.renewal() != Renewal::No {
            return Err(Refusal::Renewing);
        }
        const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
        let mut bytes = [0; 13];
        let mut kmac = self.line.derive(label::CODE);
        kmac.absorb(&self.context());
        kmac.finish(&mut bytes);
        let bit = |at: usize| usize::from(bytes[at / 8] >> (7 - at % 8) & 1);
        let letter = |n: usize| LETTERS[(5 * n..5 * n + 5).fold(0, |all, at| 2 * all + bit(at))];
        let groups: Vec<String> = (0..5)
            .map(|group| (0..4).map(|n| letter(4 * group + n) as char).collect())
            .collect();
        Ok(groups.join(" "))
    }

    /// The context of a value that belongs to the whole epoch: friendship and epoch.
    pub(super) fn context(&self) -> [u8; ID + 2] {
        let mut out = [0; ID + 2];
        out[..ID].copy_from_slice(&self.id);
        out[ID..].copy_from_slice(&self.line.epoch.to_le_bytes());
        out
    }

    /// Use up the next number, in the save first. The ticket is the only way to seal a letter,
    /// and sealing takes it away.
    pub fn reserve(&mut self, vault: &mut Vault<impl Store>) -> Result<Ticket, Refusal> {
        let number = self.line.next;
        let after = number.checked_add(1).ok_or(Refusal::UsedUp)?;
        self.line.next = after;
        vault.keep(self)?;
        Ok(Ticket {
            epoch: self.line.epoch,
            number,
        })
    }

    /// A number without a save, for recorded runs. Only a test friend has one.
    pub(super) fn recorded_ticket(&mut self) -> Ticket {
        assert!(self.test, "a real letter needs its number in the save");
        let number = self.line.next;
        self.line.next += 1;
        Ticket {
            epoch: self.line.epoch,
            number,
        }
    }
}

/// The right to seal one letter. It cannot be copied or made elsewhere.
#[derive(Debug)]
pub struct Ticket {
    epoch: u16,
    number: u32,
}

impl Ticket {
    /// Epoch and number. The ticket is gone after this.
    pub(super) fn spend(self) -> (u16, u32) {
        (self.epoch, self.number)
    }
}

/// Battery memory, a floppy or a file, one byte after another.
pub trait Store {
    fn read(&self, at: usize, out: &mut [u8]);
    fn write(&mut self, at: usize, bytes: &[u8]);
}

impl Store for Vec<u8> {
    fn read(&self, at: usize, out: &mut [u8]) {
        out.copy_from_slice(&self[at..][..out.len()]);
    }
    fn write(&mut self, at: usize, bytes: &[u8]) {
        self[at..][..bytes.len()].copy_from_slice(bytes);
    }
}

impl<S: Store> Store for &mut S {
    fn read(&self, at: usize, out: &mut [u8]) {
        (**self).read(at, out);
    }
    fn write(&mut self, at: usize, bytes: &[u8]) {
        (**self).write(at, bytes);
    }
}

/// Two copies of one friendship. The older one is always the one written over.
///
/// There are two ways to get one, and no third: [`Vault::open`] what is there, or
/// [`Vault::erase_and_create`].
pub struct Vault<S> {
    pub store: S,
    turn: u32,
}

impl<S: Store> Vault<S> {
    pub const SIZE: usize = 2 * SLOT;

    /// Open the friendship in the save. Nothing that can be read is written over here.
    pub fn open(store: S, world: World) -> Result<(Self, Friend), Refusal> {
        let mut vault = Self { store, turn: 0 };
        let friend = vault.load(world)?;
        Ok((vault, friend))
    }

    /// Put a new friendship in this place. Whatever was here before is gone for good, so ask
    /// the player first. An old copy with a high turn number would otherwise come back.
    ///
    /// When this fails, a restart can find the old friend, the new one or nothing. Look again
    /// with [`Vault::open`] before telling the player anything.
    pub fn erase_and_create(store: S, friend: &Friend) -> Result<Self, Refusal> {
        let mut vault = Self { store, turn: 0 };
        vault.store.write(0, &[0; 2 * SLOT]);
        let empty = Secret::<{ 2 * SLOT }>::with(|all| vault.store.read(0, all));
        if *empty.open() != [0; 2 * SLOT] {
            return Err(Refusal::Save);
        }
        vault.keep_both(friend)?;
        Ok(vault)
    }

    fn slot(&self, at: usize) -> Option<(u32, Secret<RECORD>)> {
        let slot = Secret::<SLOT>::with(|slot| self.store.read(at * SLOT, slot));
        let (body, sum) = slot.open().split_at(SLOT - 4);
        let turn = u32::from_le_bytes(take(body, 0));
        let good = turn != 0 && crc32(&[body]).to_le_bytes() == sum;
        good.then(|| (turn, Secret::new(take(body, 4))))
    }

    /// Write the friendship and read it back. Nothing may be sent before this has worked.
    pub fn keep(&mut self, friend: &Friend) -> Result<(), Refusal> {
        let next = self.turn.checked_add(1).ok_or(Refusal::UsedUp)?;
        let record = friend.to_bytes();
        let turn = next.to_le_bytes();
        let sum = crc32(&[&turn, record.open()]).to_le_bytes();
        let at = next as usize % 2;
        // The checksum goes last, so a cut leaves a copy that cannot be read.
        self.store.write(at * SLOT, &turn);
        self.store.write(at * SLOT + 4, record.open());
        self.store.write((at + 1) * SLOT - 4, &sum);
        match self.slot(at) {
            Some((turn, found)) if turn == next && found == record => {
                self.turn = next;
                Ok(())
            }
            // The turn stays, so that another try goes to the same place and the good copy is
            // not touched.
            _ => Err(Refusal::Save),
        }
    }

    /// Write both copies, so that a secret that has gone is in neither.
    pub fn keep_both(&mut self, friend: &Friend) -> Result<(), Refusal> {
        self.keep(friend)?;
        self.keep(friend)
    }

    /// The newer good copy. If the other one cannot be read, it may have been newer still,
    /// so the numbers jump ahead.
    fn load(&mut self, world: World) -> Result<Friend, Refusal> {
        let (even, odd) = (self.slot(0), self.slot(1));
        let alone = even.is_none() || odd.is_none();
        let newest = [even, odd]
            .into_iter()
            .flatten()
            .max_by_key(|(turn, _)| *turn);
        let (turn, record) = newest.ok_or(Refusal::SaveLost)?;
        self.turn = turn;
        let mut friend = Friend::from_bytes(world, record.open())?;
        // After the very first write there is only one copy, and the jump does no harm.
        if alone {
            friend.line.next = friend.line.next.saturating_add(SKIP);
            self.keep(&friend)?;
        }
        Ok(friend)
    }
}
