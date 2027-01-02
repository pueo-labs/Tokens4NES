//! A search for an order of events in which two friends lose each other during renewals.
//!
//! After every event, each friend writes a letter and the other has to open it. That is tried
//! with what is in memory and with what is in the save, on both sides, as if the power had
//! gone at that moment. Codes that both screens would show have to be equal.

use super::bytes::{Quiet, Refusal};
use super::friend::{Friend, RECORD, Renewal, SLOT, Vault, World};
use super::known_bad::Pair;
use super::letter::{self, Kind, Opened, Opening};
use super::must_pass::Failing;
use super::random::Pool;
use super::renew;
use super::runs::vault;
use super::wire::Dice;
use std::collections::{BTreeSet, HashMap, HashSet};

type Record = [u8; RECORD];

fn friend(record: &Record) -> Friend {
    Friend::from_bytes(World::Test, record).unwrap()
}

fn record(friend: &Friend) -> Record {
    *friend.to_bytes().open()
}

/// Whether a new letter of each opens at the other, and no two codes differ.
fn together(records: [&Record; 2]) -> Result<(), String> {
    for from in 0..2 {
        let (mut writer, mut reader) = (friend(records[from]), friend(records[1 - from]));
        let mut save = vault(&writer).unwrap();
        let mut pool = Pool::for_tests("probe");
        let letter = letter::write(
            &mut writer,
            &mut save,
            &mut pool,
            Kind::Text,
            b"Still there?",
        );
        letter::open(&mut reader, &letter.unwrap())
            .map_err(|why| format!("{} cannot read {from}: {why:?}", 1 - from))?;
    }
    if let (Ok(one), Ok(two)) = (friend(records[0]).code(), friend(records[1]).code())
        && one != two
    {
        return Err("both screens show a code, and they differ".into());
    }
    Ok(())
}

/// Hellos both ways, then one whole renewal. This has to work from everywhere.
fn start_over(mut friends: [Friend; 2]) -> Result<(), String> {
    let mut saves = [0, 1].map(|at| vault(&friends[at]).unwrap());
    let mut pools = [Pool::for_tests("over, one"), Pool::for_tests("over, two")];
    let mut send = |friends: &mut [Friend; 2], from: usize, kind: Kind, text: &[u8]| {
        let letter = letter::write(
            &mut friends[from],
            &mut saves[from],
            &mut pools[from],
            kind,
            text,
        );
        letter::open(&mut friends[1 - from], &letter.unwrap()).map_err(|why| format!("{why:?}"))
    };
    for from in [0, 1, 0, 1] {
        send(&mut friends, from, Kind::Hello, b"")?;
    }
    let mut saves = [0, 1].map(|at| vault(&friends[at]).unwrap());
    let mut pools = [Pool::for_tests("again, one"), Pool::for_tests("again, two")];
    // The giver asks, or the taker when the giver has answered and the answer was lost.
    let from = usize::from(friends[0].renewal() == Renewal::Answered);
    let epoch = friends[from].line.epoch;
    let why = |what: &'static str| move |why: Refusal| format!("{what}: {why:?}");
    let public = renew::ask(
        &mut friends[from],
        &mut saves[from],
        &mut pools[from],
        &mut Quiet,
    );
    let asked = send(
        &mut friends,
        from,
        Kind::Renew,
        &public.map_err(why("ask"))?,
    )?;
    let (other, save) = (&mut friends[1 - from], &mut saves[1 - from]);
    let answer = renew::answer(other, save, &mut pools[1 - from], &asked, &mut Quiet);
    let answer = answer.map_err(why("answer"))?;
    renew::finish(&mut friends[from], &mut saves[from], &answer, &mut Quiet)
        .map_err(why("finish"))?;
    for from in [from, 1 - from] {
        send(&mut friends, from, Kind::Hello, b"")?;
    }
    let [one, two] = &friends;
    let same = one.line.secret == two.line.secret && one.line.epoch == epoch + 1;
    let done = one.renewal() == Renewal::No && two.renewal() == Renewal::No;
    (same && done)
        .then_some(())
        .ok_or("the renewal did not end".into())
}

// Every order of a few events

/// A letter or an ANSWER on its way, to either side. The relay keeps all of them for ever, and
/// can hand over any one at any time, never, or again.
type Message = (usize, bool, Vec<u8>);

#[derive(Clone, PartialEq, Eq, Hash)]
struct Moment {
    memory: [Record; 2],
    saved: [Record; 2],
    way: BTreeSet<Message>,
    /// Requests and hellos that each side may still write.
    asks: [u8; 2],
    hellos: [u8; 2],
}

impl Moment {
    /// Let side `at` do something. `act` gives what it sends. With `cut`, the power goes after
    /// the save and before the sending.
    fn act(
        &self,
        at: usize,
        cut: bool,
        act: impl FnOnce(&mut Friend, &mut Vault<Vec<u8>>) -> Option<(bool, Vec<u8>)>,
    ) -> Self {
        let mut next = self.clone();
        let mut friend = friend(&self.memory[at]);
        let mut save = vault(&self::friend(&self.saved[at])).unwrap();
        let sent = act(&mut friend, &mut save);
        next.saved[at] = record(&Vault::open(save.store, World::Test).unwrap().1);
        next.memory[at] = record(&friend);
        if cut {
            next.memory[at] = next.saved[at];
        } else {
            next.way
                .extend(sent.map(|(answer, bytes)| (1 - at, answer, bytes)));
        }
        next
    }

    /// Everything that can happen next.
    fn next(&self) -> Vec<Self> {
        let mut all = Vec::new();
        // The chance depends only on who does what, so that two ways to the same place meet.
        let pool = |label: String| Pool::for_tests(&label);
        for at in 0..2 {
            for cut in [false, true] {
                if let Some(left) = self.asks[at].checked_sub(1) {
                    let mut next = self.act(at, cut, |friend, save| {
                        let mut pool = pool(format!("ask {at} {left}"));
                        let public = renew::ask(friend, save, &mut pool, &mut Quiet).ok()?;
                        letter::write(friend, save, &mut pool, Kind::Renew, &public)
                            .ok()
                            .map(|letter| (false, letter))
                    });
                    next.asks[at] = left;
                    all.push(next);
                }
                if let Some(left) = self.hellos[at].checked_sub(1) {
                    let mut next = self.act(at, cut, |friend, save| {
                        let mut pool = pool("hello".into());
                        let hello = letter::write(friend, save, &mut pool, Kind::Hello, b"");
                        Some((false, hello.unwrap()))
                    });
                    next.hellos[at] = left;
                    all.push(next);
                }
            }
            let mut off = self.clone();
            off.memory[at] = off.saved[at];
            all.push(off);
        }
        for (to, is_answer, bytes) in &self.way {
            for (cut, keep) in [(false, false), (false, true), (true, true)] {
                all.push(self.act(*to, cut, |friend, save| {
                    if *is_answer {
                        let _ = renew::finish(friend, save, bytes, &mut Quiet);
                        return None;
                    }
                    let opened = letter::open(friend, bytes).ok()?;
                    if keep {
                        save.keep_both(friend).unwrap();
                    }
                    let mut pool = pool(format!("answer {to}"));
                    let answer = renew::answer(friend, save, &mut pool, &opened, &mut Quiet);
                    answer.ok().map(|answer| (true, answer))
                }));
            }
        }
        all
    }
}

/// Every moment that can be reached. Gives how many there are.
fn every_order(asks: [u8; 2], hellos: [u8; 2]) -> usize {
    let pair = Pair::proven("every order");
    let records = [0, 1].map(|at| record(&pair.friends[at]));
    let first = Moment {
        memory: records,
        saved: records,
        way: BTreeSet::new(),
        asks,
        hellos,
    };
    let mut known = HashSet::from([first.clone()]);
    let (mut to_do, mut tried) = (vec![first], HashSet::new());
    while let Some(now) = to_do.pop() {
        assert!(known.len() < 20_000, "the numbers run away");
        for one in [&now.memory[0], &now.saved[0]] {
            for two in [&now.memory[1], &now.saved[1]] {
                if tried.insert((*one, *two)) {
                    together([one, two]).unwrap();
                    start_over([friend(one), friend(two)]).unwrap();
                }
            }
        }
        for next in now.next() {
            if known.insert(next.clone()) {
                to_do.push(next);
            }
        }
    }
    known.len()
}

#[test]
fn no_order_of_one_request_each_loses_a_friend() {
    let moments = every_order([1, 1], [0, 0]);
    println!("{moments} moments");
    assert!(moments > 30);
}

#[test]
fn no_order_of_two_requests_of_one_side_loses_a_friend() {
    for asks in [[2, 0], [0, 2]] {
        let moments = every_order(asks, [0, 0]);
        println!("{moments} moments");
        assert!(moments >= 30);
    }
}

#[test]
#[ignore = "takes long"]
fn no_order_of_many_events_loses_a_friend() {
    for (asks, hellos) in [
        ([1, 1], [1, 0]),
        ([1, 1], [0, 1]),
        ([2, 1], [0, 0]),
        ([1, 2], [0, 0]),
        ([2, 0], [1, 0]),
        ([0, 2], [0, 1]),
        ([2, 0], [0, 1]),
        ([0, 2], [1, 0]),
        ([2, 2], [0, 0]),
        ([3, 0], [0, 0]),
        ([1, 1], [1, 1]),
        ([2, 1], [1, 0]),
        ([1, 2], [0, 1]),
    ] {
        println!("{asks:?} {hellos:?}: {} moments", every_order(asks, hellos));
    }
}

// Long games by chance, with cuts at any byte of a save

struct Game {
    dice: Dice,
    friends: [Friend; 2],
    vaults: [Vault<Failing>; 2],
    pools: [Pool; 2],
    way: Vec<Message>,
    /// Requests that were opened, and will be answered later or never.
    later: [Vec<Opened>; 2],
    /// A letter that is half open while other things happen.
    half: [Option<Opening>; 2],
    numbers: HashMap<(usize, u16, u32), Vec<u8>>,
    /// Renewals that were finished, cuts and failed saves.
    count: [u32; 3],
}

impl Game {
    fn new(seed: u64) -> Self {
        let Pair { friends, pools, .. } = Pair::proven("game");
        let vaults = [0, 1].map(|at| {
            let store = Failing {
                bytes: vec![0; 2 * SLOT],
                left: usize::MAX,
            };
            Vault::erase_and_create(store, &friends[at]).unwrap()
        });
        Self {
            dice: Dice(seed),
            friends,
            vaults,
            pools,
            way: Vec::new(),
            later: [Vec::new(), Vec::new()],
            half: [None, None],
            numbers: HashMap::new(),
            count: [0; 3],
        }
    }

    fn saved(&self, at: usize) -> (Vault<Failing>, Friend) {
        let store = Failing {
            bytes: self.vaults[at].store.bytes.clone(),
            left: usize::MAX,
        };
        Vault::open(store, World::Test).unwrap()
    }

    fn restart(&mut self, at: usize) {
        (self.vaults[at], self.friends[at]) = self.saved(at);
        self.later[at].clear();
        self.half[at] = None;
    }

    /// Note that a letter was sealed. A number may never be used for two.
    fn sealed(&mut self, from: usize, letter: &[u8]) {
        let epoch = u16::from_le_bytes([letter[12], letter[13]]);
        let number = u32::from_le_bytes(letter[14..18].try_into().unwrap());
        let old = self.numbers.insert((from, epoch, number), letter.to_vec());
        assert!(old.is_none(), "a number came twice");
    }

    fn write(&mut self, at: usize, kind: Kind, text: &[u8]) {
        let (friend, vault) = (&mut self.friends[at], &mut self.vaults[at]);
        if let Ok(letter) = letter::write(friend, vault, &mut self.pools[at], kind, text) {
            self.sealed(at, &letter);
            self.way.push((1 - at, false, letter));
        }
    }

    fn answer(&mut self, at: usize, asked: &Opened) {
        let (friend, vault) = (&mut self.friends[at], &mut self.vaults[at]);
        if let Ok(answer) = renew::answer(friend, vault, &mut self.pools[at], asked, &mut Quiet) {
            self.way.push((1 - at, true, answer));
        }
    }

    fn opened(&mut self, at: usize, opened: Result<Opened, Refusal>) {
        let Ok(opened) = opened else {
            return;
        };
        if opened.old_secret_gone {
            let _ = self.vaults[at].keep_both(&self.friends[at]);
        } else if self.dice.below(2) == 0 {
            let _ = self.vaults[at].keep(&self.friends[at]);
        }
        if opened.kind == Kind::Renew {
            match self.dice.below(4) {
                0 => self.later[at].push(opened),
                _ => self.answer(at, &opened),
            }
        }
    }

    fn event(&mut self) {
        let at = self.dice.below(2) as usize;
        // One time in six, a write to the save stops somewhere. Then the power is gone, or the
        // machine goes on and the save works again.
        let fails = self.dice.below(6) == 0;
        if fails {
            self.vaults[at].store.left = self.dice.below(5 * SLOT as u64) as usize;
        }
        match self.dice.below(12) {
            0 | 1 => {
                let (friend, vault) = (&mut self.friends[at], &mut self.vaults[at]);
                let public = renew::ask(friend, vault, &mut self.pools[at], &mut Quiet);
                if let Ok(public) = public {
                    self.write(at, Kind::Renew, &public);
                }
            }
            2 => self.write(at, Kind::Hello, b""),
            3 => self.write(at, Kind::Text, b"How are you?"),
            4 => {
                if let Some(asked) = self.later[at].pop() {
                    self.answer(at, &asked);
                }
            }
            5 => {
                if let Some(half) = self.half[at].take() {
                    let opened = half.finish(&mut self.friends[at]);
                    self.opened(at, opened);
                }
            }
            _ => self.deliver(at),
        }
        if fails {
            let cut = self.vaults[at].store.left == 0;
            self.vaults[at].store.left = usize::MAX;
            if cut && self.dice.below(2) == 0 {
                self.count[1] += 1;
                self.restart(at);
            } else {
                self.count[2] += u32::from(cut);
            }
        } else if self.dice.below(12) == 0 {
            self.restart(at);
        }
    }

    /// Any message for this side, new or old. Most are gone after this, and some come again.
    fn deliver(&mut self, at: usize) {
        let mine: Vec<usize> = (0..self.way.len())
            .filter(|n| self.way[*n].0 == at)
            .collect();
        if mine.is_empty() {
            return;
        }
        let pick = mine[self.dice.below(mine.len() as u64) as usize];
        let (_, is_answer, bytes) = match self.dice.below(3) {
            0 => self.way[pick].clone(),
            _ => self.way.remove(pick),
        };
        let friend = &mut self.friends[at];
        if is_answer {
            let done = renew::finish(friend, &mut self.vaults[at], &bytes, &mut Quiet);
            self.count[0] += u32::from(done.is_ok());
        } else if self.dice.below(5) == 0 {
            self.half[at] = Opening::begin(friend, &bytes).ok();
        } else {
            let opened = letter::open(friend, &bytes);
            self.opened(at, opened);
        }
    }

    fn check(&self) -> Result<(), String> {
        let memory = [0, 1].map(|at| record(&self.friends[at]));
        let saved = [0, 1].map(|at| record(&self.saved(at).1));
        let pairs = [
            [&memory[0], &memory[1]],
            [&memory[0], &saved[1]],
            [&saved[0], &memory[1]],
            [&saved[0], &saved[1]],
        ];
        for (n, pair) in pairs.iter().enumerate() {
            if !pairs[..n].contains(pair) {
                together(*pair)?;
            }
        }
        Ok(())
    }
}

/// Plays games. Gives finished renewals, cuts and failed saves, to show that they happened.
fn play(seeds: std::ops::Range<u64>, events: u32) -> [u32; 3] {
    let mut all = [0; 3];
    for seed in seeds {
        let mut game = Game::new(seed);
        for event in 0..events {
            game.event();
            game.check()
                .unwrap_or_else(|why| panic!("game {seed}, event {event}: {why}"));
        }
        for (all, count) in all.iter_mut().zip(game.count) {
            *all += count;
        }
        start_over(game.friends).unwrap_or_else(|why| panic!("game {seed}, at the end: {why}"));
    }
    all
}

#[test]
fn long_games_with_power_cuts_never_lose_a_friend() {
    let [renewals, cuts, failed] = play(0..12, 80);
    println!("{renewals} renewals, {cuts} cuts, {failed} failed saves");
    assert!(renewals > 5 && cuts > 5 && failed > 5);
}

#[test]
#[ignore = "takes long"]
fn many_long_games_never_lose_a_friend() {
    println!("{:?}", play(1000..6000, 100));
}
