//! A sealed letter: a 34 byte header that anyone can read, the hidden text, and a 16 byte tag.
//!
//! | Offset | Size | Field |
//! | ---: | ---: | --- |
//! | 0 | 1 | Version, 1 |
//! | 1 | 1 | Kind of parcel, 1 |
//! | 2 | 1 | 1 written by the taker, 128 test only. Others zero |
//! | 3 | 1 | Recipe, 1 |
//! | 4 | 8 | Friendship |
//! | 12 | 2 | Epoch, low byte first |
//! | 14 | 4 | Number, low byte first |
//! | 18 | 16 | Salt |
//!
//! Every letter has its own key and nonce. They come from KMAC256 with the secret of the epoch
//! as its key and the whole header as the context: three permutations of 24 rounds, or one when
//! the state for the label is kept ready.
//!
//! [`Writing`] and [`Opening`] work in small slices. [`write`] and [`open`] do all at once.

use super::bytes::{Notes, Quiet, Refusal, Secret, same, take, wipe};
use super::chacha::{Job, TAG};
use super::friend::{Friend, ID, Line, RECIPE, Renewal, Store, Ticket, Vault, label};
use super::hpke::SECRET;
use super::keccak::Kmac;
use super::random::Pool;

pub const HEADER: usize = 34;
pub const SALT: usize = 16;
/// Kind and "seen" number, in front of the text and hidden with it.
pub const INSIDE: usize = 5;
pub const OVERHEAD: usize = HEADER + INSIDE + TAG;
pub const LONGEST: usize = 1400;
/// Bytes of text in one slice of work.
pub const SLICE: usize = 64;

const WITHOUT_SALT: usize = HEADER - SALT;

/// What a letter carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text = 0,
    /// Always empty. Shows that the sender holds the secret.
    Hello = 1,
    /// A public key that asks for a renewal.
    Renew = 2,
}

/// A letter that opened.
#[derive(Debug, PartialEq, Eq)]
pub struct Opened {
    /// The friendship it belongs to.
    pub friend: [u8; ID],
    pub kind: Kind,
    /// Which secret it was sealed with, and its number there.
    pub epoch: u16,
    pub number: u32,
    /// The highest of our letters that the friend had opened when writing.
    pub seen: u32,
    /// Our own save had gone back. The numbers have been moved past what the friend has seen.
    pub we_went_back: bool,
    /// A renewal is complete here. Write the friendship with `keep_both`.
    pub old_secret_gone: bool,
    /// Anything but `No` means that a renewal is not finished here. Tell the player.
    pub renewal: Renewal,
    pub text: Vec<u8>,
}

fn header(friend: &Friend, taker: bool, epoch: u16, number: u32) -> [u8; WITHOUT_SALT] {
    let mut out = [0; WITHOUT_SALT];
    out[..4].copy_from_slice(&[1, 1, u8::from(taker) | u8::from(friend.test) << 7, RECIPE]);
    out[4..12].copy_from_slice(&friend.id);
    out[12..14].copy_from_slice(&epoch.to_le_bytes());
    out[14..18].copy_from_slice(&number.to_le_bytes());
    out
}

/// The key and the nonce of one letter.
fn key(line: &Line, header: &[u8], notes: &mut impl Notes) -> (Secret<32>, [u8; 12]) {
    let both = Secret::<44>::with(|out| {
        let mut kmac = line.derive(label::LETTER);
        kmac.absorb(header);
        kmac.finish(out);
    });
    notes.note("letter key", || both.open()[..32].to_vec());
    notes.note("letter nonce", || both.open()[32..].to_vec());
    (Secret::new(take(both.open(), 0)), take(both.open(), 32))
}

/// A friend made at a distance hears nothing but hello until the codes were compared. A hello
/// has no text for anyone, so that it cannot be used to say something before that.
fn allowed(friend: &Friend, kind: Kind, text: usize) -> Result<(), Refusal> {
    match kind {
        Kind::Hello if text > 0 => Err(Refusal::Shape),
        Kind::Text | Kind::Renew if !friend.checked => Err(Refusal::CompareFirst),
        _ => Ok(()),
    }
}

/// Use up a number, then seal. What comes back may be sent again as often as needed,
/// but the letter is never sealed a second time.
pub fn write(
    friend: &mut Friend,
    vault: &mut Vault<impl Store>,
    pool: &mut Pool,
    kind: Kind,
    text: &[u8],
) -> Result<Vec<u8>, Refusal> {
    let mut writing = Writing::begin(friend, vault, pool, kind, text)?;
    loop {
        if let Some(letter) = writing.step(pool, &mut Quiet)? {
            return Ok(letter);
        }
    }
}

/// A letter being sealed.
pub struct Writing {
    head: Vec<u8>,
    inside: Vec<u8>,
    line: Line,
    /// The hash that the salt comes from, and how much of the text is in it.
    salt: Option<(Kmac, usize)>,
    job: Option<Job>,
}

impl Writing {
    /// Check everything that can be refused, and use up a number in the save.
    pub fn begin(
        friend: &mut Friend,
        vault: &mut Vault<impl Store>,
        pool: &Pool,
        kind: Kind,
        text: &[u8],
    ) -> Result<Self, Refusal> {
        if text.len() > LONGEST {
            return Err(Refusal::Shape);
        }
        if pool.is_test() != friend.test {
            return Err(Refusal::TestKey);
        }
        allowed(friend, kind, text.len())?;
        pool.ready_for_letters()?;
        let ticket = friend.reserve(vault)?;
        Ok(Self::with(friend, ticket, kind, text))
    }

    /// The same without a save, for recorded runs. Only for test friends.
    pub(super) fn recorded(friend: &mut Friend, kind: Kind, text: &[u8]) -> Self {
        let ticket = friend.recorded_ticket();
        Self::with(friend, ticket, kind, text)
    }

    fn with(friend: &Friend, ticket: Ticket, kind: Kind, text: &[u8]) -> Self {
        let (epoch, number) = ticket.spend();
        let head = header(friend, friend.taker, epoch, number).to_vec();
        let mut inside = Vec::with_capacity(INSIDE + text.len());
        inside.push(kind as u8);
        inside.extend(friend.line.high.to_le_bytes());
        inside.extend(text);
        let line = &friend.line;
        let mut salt = line.derive(label::SALT);
        salt.absorb(&head);
        Self {
            head,
            inside,
            line: Line::new(line.epoch, line.secret.copy()),
            salt: Some((salt, 0)),
            job: None,
        }
    }

    /// Do one slice. Gives the letter when it is ready.
    pub fn step(
        &mut self,
        pool: &mut Pool,
        notes: &mut impl Notes,
    ) -> Result<Option<Vec<u8>>, Refusal> {
        if let Some((kmac, at)) = &mut self.salt {
            let to = self.inside.len().min(*at + SLICE);
            kmac.absorb(&self.inside[*at..to]);
            *at = to;
            if to < self.inside.len() {
                return Ok(None);
            }
        }
        if let Some((kmac, _)) = self.salt.take() {
            // The salt is also made from the text and the secret. Even if a restored machine
            // repeats its number and its chance exactly, another text gets another salt, and
            // with it another key and nonce.
            let bound = Secret::<32>::with(|out| kmac.finish(out));
            notes.note("salt input", || bound.open().to_vec());
            self.head.extend(pool.salt::<SALT>(bound.open())?);
            notes.note("letter header", || self.head.clone());
            notes.note("inside", || self.inside.clone());
            let (key, nonce) = key(&self.line, &self.head, notes);
            let inside = std::mem::take(&mut self.inside);
            self.job = Some(Job::seal(key.open(), &nonce, &self.head, inside));
            return Ok(None);
        }
        let mut job = self.job.take().ok_or(Refusal::NotNow)?;
        if !job.step()? {
            self.job = Some(job);
            return Ok(None);
        }
        let (hidden, tag) = job.finish()?;
        let letter = [&self.head[..], &hidden, &tag].concat();
        notes.note("letter", || letter.clone());
        Ok(Some(letter))
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        wipe(&mut self.inside);
    }
}

/// Open a letter and note it in `friend`.
///
/// Store the text first, then `friend`, and only then tell the sender. After a cut between the
/// two, the letter comes once more with the same number, and the app drops the second copy.
pub fn open(friend: &mut Friend, letter: &[u8]) -> Result<Opened, Refusal> {
    let mut opening = Opening::begin(friend, letter)?;
    while !opening.step()? {}
    opening.finish(friend)
}

/// A letter being opened. It gives nothing of the text before [`Opening::finish`].
///
/// It belongs to the exact secret it began with. If a renewal replaces that secret in between,
/// even by another one of the same epoch, the letter is refused and changes nothing. A small
/// machine can instead throw away every unfinished opening when a secret changes.
pub struct Opening {
    epoch: u16,
    secret: Secret<SECRET>,
    number: u32,
    mark: [u8; 2],
    job: Job,
}

impl Opening {
    /// Check the header, which costs nothing, and make the key.
    pub fn begin(friend: &Friend, letter: &[u8]) -> Result<Self, Refusal> {
        if letter.len() < OVERHEAD || letter.len() > OVERHEAD + LONGEST {
            return Err(Refusal::Shape);
        }
        let (head, rest) = letter.split_at(HEADER);
        if head[..2] != [1, 1] || head[3] != RECIPE {
            return Err(Refusal::Version);
        }
        if head[2] >> 7 != u8::from(friend.test) {
            return Err(Refusal::TestKey);
        }
        if head[4..12] != friend.id {
            return Err(Refusal::Stranger);
        }
        if head[2] & 1 == u8::from(friend.taker) {
            return Err(Refusal::Mirror);
        }
        let epoch = u16::from_le_bytes(take(head, 12));
        let number = u32::from_le_bytes(take(head, 14));
        if head[..WITHOUT_SALT] != header(friend, !friend.taker, epoch, number) {
            return Err(Refusal::Shape);
        }
        let lines = [Some(&friend.line), friend.spare.as_ref()];
        let line = lines.into_iter().flatten().find(|line| line.epoch == epoch);
        let line = line.ok_or(Refusal::OtherEpoch)?;
        let (key, nonce) = key(line, head, &mut Quiet);
        let (hidden, tag) = rest.split_last_chunk().ok_or(Refusal::Shape)?;
        Ok(Self {
            epoch,
            secret: line.secret.copy(),
            number,
            mark: take(tag, 0),
            job: Job::open(key.open(), &nonce, head, hidden.to_vec(), *tag),
        })
    }

    /// Do one slice. True when the letter is checked and ready.
    pub fn step(&mut self) -> Result<bool, Refusal> {
        self.job.step()
    }

    /// From here on the letter is known to come from someone who holds the secret.
    pub fn finish(self, friend: &mut Friend) -> Result<Opened, Refusal> {
        let (mut inside, _) = self.job.finish()?;
        let kind = match inside[0] {
            0 => Kind::Text,
            1 => Kind::Hello,
            2 => Kind::Renew,
            _ => return Err(Refusal::Version),
        };
        allowed(friend, kind, inside.len() - INSIDE)?;
        let on_spare = self.epoch != friend.line.epoch;
        let line = match on_spare {
            true => friend.spare.as_mut(),
            false => Some(&mut friend.line),
        };
        let line = line
            .filter(|line| line.epoch == self.epoch && same(line.secret.open(), self.secret.open()))
            .ok_or(Refusal::OtherEpoch)?;
        let seen = u32::from_le_bytes(take(&inside, 1));
        // This also counts for a letter that is refused below: it is genuine, and the numbers
        // only ever move up.
        let we_went_back = seen >= line.next;
        if we_went_back {
            line.next = seen.checked_add(1).ok_or(Refusal::UsedUp)?;
        }
        line.accept(self.number, self.mark)?;
        friend.proven = true;
        let old_secret_gone = super::renew::heard_from(friend, on_spare);
        Ok(Opened {
            friend: friend.id,
            kind,
            epoch: self.epoch,
            number: self.number,
            seen,
            we_went_back,
            old_secret_gone,
            renewal: friend.renewal(),
            text: inside.split_off(INSIDE),
        })
    }
}
