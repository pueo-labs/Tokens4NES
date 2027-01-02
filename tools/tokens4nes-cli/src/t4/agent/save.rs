//! Memory with origin and expiry, and saves that survive a power cut (sections 3.10 and 4.4).

use super::layout::*;
use super::machines::Machine;
use std::collections::BTreeMap;

/// Claims and hearsay fade after this many sessions unless the role says otherwise.
pub const CLAIM_SESSIONS: u8 = 3;
/// Hidden record that keeps the session number. The document gives it no home.
const SESSION_KEY: (u8, u8) = (255, 255);

/// Battery memory that can lose power after any single write.
#[derive(Clone, Debug)]
pub struct Battery {
    pub bytes: Vec<u8>,
    pub writes: usize,
    pub cut_after: Option<usize>,
}

impl Battery {
    pub fn has_power(&self) -> bool {
        self.cut_after.is_none_or(|limit| self.writes < limit)
    }

    fn write(&mut self, at: usize, byte: u8) {
        if self.has_power() {
            self.bytes[at] = byte;
            self.writes += 1;
        }
    }

    /// Clears the commit byte, writes the rest, then writes the commit byte last.
    fn commit(&mut self, at: usize, bytes: &[u8], mark: usize) {
        self.write(at + mark, 0);
        for (offset, byte) in bytes
            .iter()
            .enumerate()
            .filter(|(offset, _)| *offset != mark)
        {
            self.write(at + offset, *byte);
        }
        self.write(at + mark, bytes[mark]);
    }
}

/// For each (key, scope): the operation that wrote it, the record, and its place.
type Newest = BTreeMap<(u8, u8), ((u16, u8), Memory, usize)>;

/// Later in a wrapping 16-bit count, then by step.
fn newer(a: (u16, u8), b: (u16, u8)) -> bool {
    if a.0 == b.0 {
        a.1 > b.1
    } else {
        a.0.wrapping_sub(b.0) < 0x8000
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Breaks a rule of section 3.10.
    Malformed(&'static str),
    Full,
}

/// What a write did, for the trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: u8,
    pub source: u8,
    pub crc: u16,
}

#[derive(Clone, Debug)]
pub struct Saves {
    pub battery: Battery,
    records: usize,
    turn_size: usize,
    pub session: u16,
    session_saved: bool,
    /// Changes the kit has not yet put in its trace.
    pub changes: Vec<Change>,
}

impl Memory {
    /// A record with text or number bytes in place and every other field at its plain value.
    pub fn new(key: u8, kind: u8, source: u8, value: &[u8]) -> Self {
        let mut bytes = [0; 22];
        let length = value.len().min(22);
        bytes[..length].copy_from_slice(&value[..length]);
        // An over-long value keeps its true length, so `fault` refuses it.
        let length = value.len().min(255) as u8;
        let agent = limit::NO_AGENT;
        Self {
            key,
            kind,
            source,
            length,
            agent,
            value: bytes,
            ..Self::default()
        }
    }

    /// An agent's own guess: trust 0, with an expiry.
    pub fn claim(key: u8, kind: u8, value: &[u8], agent: u8, last_session: u16) -> Self {
        Self {
            agent,
            last_session,
            ..Self::new(key, kind, source::CLAIM, value)
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.value[..usize::from(self.length).min(22)]
    }

    pub fn text(&self) -> String {
        match self.kind {
            memory_kind::TEXT => String::from_utf8_lossy(self.bytes()).into_owned(),
            memory_kind::NUMBER => i16::from_le_bytes([self.value[0], self.value[1]]).to_string(),
            _ => self.value[0].to_string(),
        }
    }

    pub fn is_live(&self, session: u16) -> bool {
        self.flags & (memory_flag::CLEARED | memory_flag::WITHHELD) == 0
            && (self.last_session == 0 || session <= self.last_session)
    }

    /// The first rule this record breaks.
    pub fn fault(&self) -> Option<&'static str> {
        let cleared = self.flags & memory_flag::CLEARED != 0;
        let length = match self.kind {
            memory_kind::NUMBER => self.length == 2,
            memory_kind::TEXT => {
                (1..=22).contains(&self.length)
                    && self.bytes().iter().all(|b| (0x20..0x7F).contains(b))
            }
            _ => self.length == 1,
        };
        let by_agent = self.agent != limit::NO_AGENT;
        let guess = matches!(self.source, source::CLAIM | source::HEARD);
        let checks = [
            (self.key == 0, "key 0 is not allowed"),
            (
                !(memory_kind::BYTE..=memory_kind::TEXT).contains(&self.kind),
                "unknown type",
            ),
            (self.flags & 0xF0 != 0, "reserved flag"),
            (
                !(source::PLAYER..=source::HEARD).contains(&self.source),
                "unknown source",
            ),
            (
                if cleared { self.length != 0 } else { !length },
                "length does not fit the type",
            ),
            (self.trust > trust::CONFIRMED, "unknown trust"),
            (guess && !by_agent, "a guess must name its agent"),
            (
                by_agent && !guess && self.source != source::TOOL,
                "an agent can not write as the player or a rule",
            ),
            (
                guess && self.trust == trust::CONFIRMED,
                "a confirmed guess becomes the player's fact",
            ),
            (
                guess && !cleared && self.last_session == 0,
                "a guess must expire",
            ),
        ];
        checks
            .iter()
            .find(|(broken, _)| *broken)
            .map(|(_, why)| *why)
    }
}

impl Saves {
    pub fn new(machine: &Machine) -> Self {
        let size = machine.records * Stored::SIZE + machine.turns * machine.turn_size;
        Self::start(machine, vec![0; size])
    }

    /// Turns the machine on with these battery bytes.
    pub fn start(machine: &Machine, bytes: Vec<u8>) -> Self {
        let battery = Battery {
            bytes,
            writes: 0,
            cut_after: None,
        };
        let (records, turn_size) = (machine.records, machine.turn_size);
        let changes = Vec::new();
        let mut saves = Self {
            battery,
            records,
            turn_size,
            session: 1,
            session_saved: false,
            changes,
        };
        let last = saves
            .newest()
            .get(&SESSION_KEY)
            .map(|(_, stored, _)| *stored);
        saves.session = last.map_or(1, |m| {
            u16::from_le_bytes([m.value[0], m.value[1]]).saturating_add(1)
        });
        saves
    }

    fn stored(&self, place: usize) -> Option<(Stored, Memory)> {
        let at = place * Stored::SIZE;
        let bytes = &self.battery.bytes[at..at + Stored::SIZE];
        let stored = Stored::decode(bytes)?;
        let whole = stored.commit == limit::COMMIT && stored.crc == record_crc(&stored);
        whole.then(|| Memory::decode(&stored.memory).map(|memory| (stored, memory)))?
    }

    /// The newest whole copy of each (key, scope), with its operation number and place.
    fn newest(&self) -> Newest {
        let mut newest = BTreeMap::new();
        for place in 0..self.records {
            let Some((stored, memory)) = self.stored(place) else {
                continue;
            };
            let turn = (stored.turn, stored.step);
            let entry = newest
                .entry((memory.key, memory.scope))
                .or_insert((turn, memory, place));
            if newer(turn, entry.0) {
                *entry = (turn, memory, place);
            }
        }
        newest
    }

    /// Places that were written but can not be trusted. They are named, never shown as empty.
    pub fn damaged(&self) -> Vec<usize> {
        let marked = |place: &usize| self.battery.bytes[place * Stored::SIZE] != 0;
        (0..self.records)
            .filter(marked)
            .filter(|place| self.stored(*place).is_none())
            .collect()
    }

    /// Everything the player can see: newest copies that are not cleared, withheld or expired.
    pub fn live(&self) -> Vec<Memory> {
        let newest = self
            .newest()
            .into_iter()
            .filter(|(key, _)| *key != SESSION_KEY);
        newest
            .map(|(_, (_, memory, _))| memory)
            .filter(|m| m.is_live(self.session))
            .collect()
    }

    pub fn find(&self, key: u8, scope: u8) -> Option<Memory> {
        self.live()
            .into_iter()
            .find(|memory| (memory.key, memory.scope) == (key, scope))
    }

    /// The next operation number that no stored record has used.
    pub fn next_turn(&self) -> u16 {
        let records = (0..self.records)
            .filter_map(|place| self.stored(place))
            .map(|(s, _)| s.turn);
        let turns = self.turns().into_iter().map(|(_, turn, ..)| turn.number);
        let last = records
            .chain(turns)
            .reduce(|a, b| if newer((b, 0), (a, 0)) { b } else { a });
        last.unwrap_or(0).wrapping_add(1).max(1)
    }

    /// Writes one record. False means the same operation had already saved it.
    pub fn write(&mut self, memory: Memory, turn: u16, step: u8) -> Result<bool, Refused> {
        if let Some(why) = memory.fault() {
            return Err(Refused::Malformed(why));
        }
        let key = (memory.key, memory.scope);
        let newest = self.newest();
        if newest
            .get(&key)
            .is_some_and(|(operation, ..)| *operation == (turn, step))
        {
            return Ok(false);
        }
        if !self.session_saved && key != SESSION_KEY {
            let number = self.session.to_le_bytes();
            let mut record = Memory::new(SESSION_KEY.0, memory_kind::NUMBER, source::RULE, &number);
            record.scope = SESSION_KEY.1;
            self.session_saved = true;
            if let Err(refused) = self.write(record, turn, step) {
                self.session_saved = false;
                return Err(refused);
            }
            return self.write(memory, turn, step);
        }
        let place = self.free_place(&newest).ok_or(Refused::Full)?;
        let (commit, memory_bytes) = (limit::COMMIT, memory.encode());
        let mut stored = Stored {
            commit,
            version: 1,
            turn,
            step,
            memory: memory_bytes,
            ..Stored::default()
        };
        stored.crc = record_crc(&stored);
        self.battery
            .commit(place * Stored::SIZE, &stored.encode(), 0);
        if key != SESSION_KEY {
            let crc = crc16(&memory_bytes);
            self.changes.push(Change {
                key: memory.key,
                source: memory.source,
                crc,
            });
        }
        Ok(true)
    }

    /// An empty place, else the oldest copy that a newer whole copy has replaced.
    fn free_place(&self, newest: &Newest) -> Option<usize> {
        let empty = (0..self.records).find(|place| self.stored(*place).is_none());
        let mut old: Option<((u16, u8), usize)> = None;
        for place in 0..self.records {
            let Some((stored, memory)) = self.stored(place) else {
                continue;
            };
            let turn = (stored.turn, stored.step);
            let current = newest
                .get(&(memory.key, memory.scope))
                .is_some_and(|n| n.2 == place);
            let gone = current
                && !memory.is_live(self.session)
                && memory.flags & memory_flag::WITHHELD == 0;
            if (!current || gone) && old.is_none_or(|(best, _)| newer(best, turn)) {
                old = Some((turn, place));
            }
        }
        empty.or(old.map(|(_, place)| place))
    }

    /// Writes a cleared mark first, then wipes the older copies, so a cut never brings them back.
    pub fn erase(&mut self, key: u8, scope: u8, turn: u16, step: u8) -> Result<bool, Refused> {
        let Some(old) = self.find(key, scope) else {
            return Ok(false);
        };
        let value = [0; 22];
        let flags = memory_flag::CLEARED;
        let wrote = self.write(
            Memory {
                flags,
                length: 0,
                value,
                ..old
            },
            turn,
            step,
        )?;
        let keep = self.newest().get(&(key, scope)).map(|n| n.2);
        for place in (0..self.records).filter(|place| Some(*place) != keep) {
            if self
                .stored(place)
                .is_some_and(|(_, m)| (m.key, m.scope) == (key, scope))
            {
                for at in place * Stored::SIZE..(place + 1) * Stored::SIZE {
                    self.battery.write(at, 0);
                }
            }
        }
        Ok(wrote)
    }

    /// The player says a guess is right: it becomes the player's own fact.
    pub fn confirm(&mut self, key: u8, scope: u8, turn: u16, step: u8) -> Result<bool, Refused> {
        let Some(old) = self.find(key, scope) else {
            return Ok(false);
        };
        let (source, agent, trust) = (source::PLAYER, limit::NO_AGENT, trust::CONFIRMED);
        self.write(
            Memory {
                source,
                agent,
                trust,
                last_session: 0,
                ..old
            },
            turn,
            step,
        )
    }

    fn turn_at(&self, place: usize) -> usize {
        self.records * Stored::SIZE + place * self.turn_size
    }

    /// Whole turns as (place, header, request, answer).
    pub fn turns(&self) -> Vec<(usize, Turn, String, String)> {
        let places = (self.battery.bytes.len() - self.turn_at(0)) / self.turn_size;
        let read = |place| {
            let bytes =
                &self.battery.bytes[self.turn_at(place)..self.turn_at(place) + self.turn_size];
            let turn = Turn::decode(&bytes[..Turn::SIZE])?;
            let split = Turn::SIZE + usize::from(turn.request);
            let end = split + usize::from(turn.answer);
            let whole = turn.flags != 0 && end <= bytes.len() && turn.crc == turn_crc(bytes);
            let words = |range| String::from_utf8_lossy(&bytes[range]).into_owned();
            whole.then(|| (place, turn, words(Turn::SIZE..split), words(split..end)))
        };
        (0..places).filter_map(read).collect()
    }

    /// Saves a turn. Its flag byte is the commit mark, because the header has no other.
    pub fn save_turn(&mut self, turn: Turn, request: &str, answer: &str) {
        let (request, answer) = (request.as_bytes(), answer.as_bytes());
        let request = &request[..request.len().min(self.turn_size - Turn::SIZE)];
        let answer = &answer[..answer
            .len()
            .min(self.turn_size - Turn::SIZE - request.len())];
        let (request_length, answer_length) = (request.len() as u8, answer.len() as u8);
        let turn = Turn {
            request: request_length,
            answer: answer_length,
            crc: 0,
            ..turn
        };
        let mut bytes = [&turn.encode(), request, answer].concat();
        bytes.resize(self.turn_size, 0);
        let crc = turn_crc(&bytes).to_le_bytes();
        bytes[2..4].copy_from_slice(&crc);
        let place = self.turn_place();
        self.battery.commit(self.turn_at(place), &bytes, 4);
    }

    /// A free place, else an open copy that is finished elsewhere, else the oldest turn.
    fn turn_place(&self) -> usize {
        let turns = self.turns();
        let places = (self.battery.bytes.len() - self.turn_at(0)) / self.turn_size;
        let free = (0..places).find(|place| turns.iter().all(|turn| turn.0 != *place));
        let finished = |turn: &Turn| {
            turn.flags & 15 == turn_flag::OPEN
                && turns
                    .iter()
                    .any(|(_, t, ..)| t.number == turn.number && t.flags & 15 != turn_flag::OPEN)
        };
        let spent = turns
            .iter()
            .find(|(_, turn, ..)| finished(turn))
            .map(|turn| turn.0);
        let oldest = turns.iter().reduce(|a, b| {
            if newer((a.1.number, 0), (b.1.number, 0)) && a.1.number != b.1.number {
                b
            } else {
                a
            }
        });
        free.or(spent).or(oldest.map(|turn| turn.0)).unwrap_or(0)
    }

    /// A request that was sent and never finished.
    pub fn open_turn(&self) -> Option<(Turn, String)> {
        let turns = self.turns();
        let open = turns.iter().find(|(_, turn, ..)| {
            turn.flags & 15 == turn_flag::OPEN
                && turns
                    .iter()
                    .filter(|(_, other, ..)| other.number == turn.number)
                    .count()
                    == 1
        });
        open.map(|(_, turn, request, _)| (*turn, request.clone()))
    }
}

fn record_crc(stored: &Stored) -> u16 {
    let bytes = Stored {
        commit: 0,
        crc: 0,
        ..*stored
    }
    .encode();
    crc16(&bytes)
}

fn turn_crc(bytes: &[u8]) -> u16 {
    let mut copy = bytes.to_vec();
    copy[2..4].fill(0);
    crc16(&copy)
}

#[cfg(test)]
mod tests {
    use super::super::machines::C64;
    use super::*;

    fn note(text: &str) -> Memory {
        Memory::new(1, memory_kind::TEXT, source::PLAYER, text.as_bytes())
    }

    fn text(saves: &Saves) -> Option<String> {
        saves.find(1, 0).map(|memory| memory.text())
    }

    #[test]
    fn a_correction_replaces_and_the_same_step_twice_is_one_record() {
        let mut saves = Saves::new(&C64);
        assert_eq!(saves.write(note("TEA"), 1, 1), Ok(true));
        assert_eq!(saves.write(note("TEA"), 1, 1), Ok(false));
        assert_eq!(saves.write(note("COFFEE"), 2, 1), Ok(true));
        assert_eq!(text(&saves).as_deref(), Some("COFFEE"));
        assert_eq!(saves.live().len(), 1);
    }

    #[test]
    fn agents_can_not_write_as_the_player_and_guesses_must_expire() {
        let mut saves = Saves::new(&C64);
        let faked = Memory {
            agent: 0,
            ..note("TEA")
        };
        let endless = Memory::claim(1, memory_kind::BYTE, &[1], 0, 0);
        let promoted = Memory {
            trust: trust::CONFIRMED,
            ..Memory::claim(1, memory_kind::BYTE, &[1], 0, 3)
        };
        for bad in [
            faked,
            endless,
            promoted,
            note("THIS TEXT IS TOO LONG FOR IT"),
        ] {
            assert!(
                matches!(saves.write(bad, 1, 1), Err(Refused::Malformed(_))),
                "{bad:?}"
            );
        }
        assert_eq!(saves.battery.writes, 0);
    }

    #[test]
    fn a_guess_fades_after_three_sessions_unless_the_player_confirms_it() {
        let mut saves = Saves::new(&C64);
        let last = saves.session + u16::from(CLAIM_SESSIONS);
        saves
            .write(Memory::claim(1, memory_kind::BYTE, &[7], 0, last), 1, 1)
            .unwrap();
        saves
            .write(Memory::claim(2, memory_kind::BYTE, &[8], 0, last), 1, 2)
            .unwrap();
        saves.confirm(2, 0, 2, 1).unwrap();
        for session in 2..=5 {
            saves = Saves::start(&C64, saves.battery.bytes);
            assert_eq!(saves.session, session);
            assert_eq!(
                saves.find(1, 0).is_some(),
                session <= 4,
                "session {session}"
            );
            let note = Memory {
                key: 9,
                ..note("HELLO")
            };
            saves.write(note, 10 + session, 1).unwrap();
        }
        let kept = saves.find(2, 0).unwrap();
        assert_eq!(
            (kept.source, kept.trust),
            (source::PLAYER, trust::CONFIRMED)
        );
    }

    #[test]
    fn turning_the_machine_on_writes_nothing() {
        let mut saves = Saves::new(&C64);
        saves.write(note("TEA"), 1, 1).unwrap();
        for _ in 0..3 {
            saves = Saves::start(&C64, saves.battery.bytes);
            assert_eq!((saves.session, saves.battery.writes), (2, 0));
        }
    }

    #[test]
    fn a_power_cut_after_any_byte_leaves_the_old_value_or_the_new_one() {
        let mut before = Saves::new(&C64);
        before.write(note("OLD"), 1, 1).unwrap();
        before.write(note("OLD"), 2, 1).unwrap();
        let mut whole = Saves::start(&C64, before.battery.bytes.clone());
        whole.write(note("NEW"), 3, 1).unwrap();
        let total = whole.battery.writes;
        let (mut old, mut new) = (0, 0);
        for cut in 0..=total {
            let mut saves = Saves::start(&C64, before.battery.bytes.clone());
            saves.battery.cut_after = Some(cut);
            let _ = saves.write(note("NEW"), 3, 1);
            match text(&Saves::start(&C64, saves.battery.bytes)).as_deref() {
                Some("OLD") => old += 1,
                Some("NEW") => new += 1,
                other => panic!("cut after {cut}: {other:?}"),
            }
        }
        assert!(old > 0 && new > 0 && old + new == total + 1);
    }

    #[test]
    fn the_commit_mark_goes_down_first_and_comes_up_last() {
        let whole = [limit::COMMIT, 1, 2, 3];
        for (cut, wanted) in [(1, [0, 9, 9, 9]), (4, [0, 1, 2, 3]), (5, whole)] {
            let mut battery = Battery {
                bytes: vec![limit::COMMIT, 9, 9, 9],
                writes: 0,
                cut_after: Some(cut),
            };
            battery.commit(0, &whole, 0);
            assert_eq!(battery.bytes, wanted);
        }
    }

    #[test]
    fn a_power_cut_while_erasing_never_brings_an_older_copy_back() {
        let mut before = Saves::new(&C64);
        before.write(note("OLDER"), 1, 1).unwrap();
        before.write(note("NEWER"), 2, 1).unwrap();
        for cut in 0..400 {
            let mut saves = Saves::start(&C64, before.battery.bytes.clone());
            saves.battery.cut_after = Some(cut);
            let _ = saves.erase(1, 0, 3, 1);
            let after = text(&Saves::start(&C64, saves.battery.bytes));
            assert!(
                matches!(after.as_deref(), None | Some("NEWER")),
                "cut after {cut}: {after:?}"
            );
        }
    }

    #[test]
    fn one_wrong_bit_is_reported_and_the_older_copy_is_used() {
        let mut saves = Saves::new(&C64);
        saves.write(note("OLD"), 1, 1).unwrap();
        saves.write(note("NEW"), 2, 1).unwrap();
        let place = saves.newest()[&(1, 0)].2;
        for bit in 0..Stored::SIZE * 8 {
            let mut hurt = saves.clone();
            hurt.battery.bytes[place * Stored::SIZE + bit / 8] ^= 1 << (bit % 8);
            assert_eq!(hurt.damaged(), [place], "bit {bit}");
            assert_eq!(text(&hurt).as_deref(), Some("OLD"), "bit {bit}");
        }
    }

    #[test]
    fn a_ring_of_twelve_shows_eleven_finished_turns_and_survives_cuts() {
        let mut saves = Saves::new(&C64);
        for number in 1..=20 {
            for flags in [turn_flag::OPEN, turn_flag::DONE] {
                saves.save_turn(
                    Turn {
                        number,
                        flags,
                        ..Turn::default()
                    },
                    "ASK",
                    "ANSWER",
                );
            }
        }
        let done = saves
            .turns()
            .iter()
            .filter(|t| t.1.flags == turn_flag::DONE)
            .count();
        assert_eq!(done, 11);
        assert!(saves.open_turn().is_none());
        for cut in 0..=170 {
            let mut hurt = Saves::start(&C64, saves.battery.bytes.clone());
            hurt.battery.cut_after = Some(cut);
            hurt.save_turn(
                Turn {
                    number: 21,
                    flags: turn_flag::OPEN,
                    ..Turn::default()
                },
                "ASK",
                "",
            );
            let done = hurt
                .turns()
                .iter()
                .filter(|t| t.1.flags == turn_flag::DONE)
                .count();
            assert_eq!(done, 11, "cut after {cut}");
        }
    }

    #[test]
    fn a_full_notebook_refuses_and_keeps_what_it_has() {
        let mut saves = Saves::new(&C64);
        let fits = C64.records as u8 - 1;
        for key in 1..=fits {
            saves
                .write(Memory { key, ..note("TEA") }, key.into(), 1)
                .unwrap();
        }
        let extra = Memory {
            key: 200,
            ..note("TEA")
        };
        assert_eq!(saves.write(extra, 99, 1), Err(Refused::Full));
        assert_eq!(saves.live().len(), usize::from(fits));
    }
}
