//! One Filter Between Us, section 6.3: three voices, one filter, and the Landlord's rule.

use super::super::board::Board;
use super::super::compile::Tool;
use super::super::layout::*;
use super::super::sim::{App, Call, Outcome, Refusal, State, Work};
use super::Example;

const LANDLORD: u8 = 3;
const ROUNDS: u8 = 3;
/// The winner slot holds a post number, or this when nobody asked.
const NO_WINNER: i16 = 255;

// What each belief byte counts.
const WAITED: usize = 0;
const UNANSWERED: usize = 1;
const GRUDGE: usize = 2;
const HELD: usize = 3;

pub struct Argue {
    members: Vec<u8>,
    pub shared: bool,
    shown: Vec<String>,
}

impl Argue {
    /// Members by name, or all three.
    pub fn new(names: &[String]) -> Self {
        let all = ["murk", "filla", "tsk"];
        let here = |name: &str| names.is_empty() || names.iter().any(|have| have == name);
        let members = (0..)
            .zip(all)
            .filter(|(_, name)| here(name))
            .map(|(at, _)| at)
            .collect();
        Self {
            members,
            shared: false,
            shown: Vec::new(),
        }
    }
}

fn belief(s: &State, which: usize) -> impl Fn(u8) -> u8 + use<> {
    let beliefs: Vec<u8> = s.agents.iter().map(|agent| agent.beliefs[which]).collect();
    move |agent| beliefs[usize::from(agent)]
}

fn scores(s: &State) -> Vec<(u8, i16)> {
    let held = belief(s, HELD);
    s.board.scores(belief(s, WAITED), |agent| held(agent) != 0)
}

fn supported(board: &Board, post: u8) -> bool {
    board
        .this_round()
        .any(|(_, p)| p.kind == post::SUPPORT && p.answers == post)
}

/// An offer that somebody supports and nobody objects to wins. Else the best score does.
fn decide(s: &State) -> i16 {
    let board = &s.board;
    let refused = |post: u8| {
        board
            .this_round()
            .any(|(_, p)| p.kind == post::OBJECT && p.answers == post)
    };
    let offer = board
        .this_round()
        .find(|(at, post)| post.kind == post::OFFER && supported(board, *at) && !refused(*at))
        .map(|(at, _)| at);
    offer
        .or_else(|| board.winner(&scores(s), belief(s, WAITED)))
        .map_or(NO_WINNER, i16::from)
}

/// Whoever held the filter last round does not open the next one: they swap with the second.
fn speaking_order(members: &[u8], held: impl Fn(u8) -> bool) -> Vec<u8> {
    let mut order = members.to_vec();
    if order.len() > 1 && held(order[0]) {
        order.swap(0, 1);
    }
    order
}

impl App for Argue {
    fn setup(&mut self, s: &mut State) {
        s.board.open(1, 1, &self.members, LANDLORD, ROUNDS);
        for agent in &self.members {
            s.agents[usize::from(*agent)].mood = 2;
        }
    }

    fn fill(&mut self, s: &mut State) {
        if let Some(slot) = s.named("winner") {
            let winner = decide(s);
            s.set(slot, slot_kind::ITEM, source::RULE, winner);
        }
    }

    fn check(&self, s: &State, _: &Tool, call: &Call) -> Result<(), Refusal> {
        if call.value(0) == decide(s) {
            Ok(())
        } else {
            Err((refusal::RANGE, 1))
        }
    }

    fn work(&mut self, _: &State, _: &Tool, _: &Call, _: u8) -> Work {
        Work::Ready(Outcome::default())
    }

    /// The ruling: posts it, moves the filter, and settles what everybody now feels.
    fn commit(&mut self, s: &mut State, _: &Tool, call: &Call, _: &Outcome) -> u8 {
        let round = s.board.head.round;
        let scored = scores(s);
        let winner = u8::try_from(call.value(0))
            .ok()
            .filter(|at| *at != post::NONE);
        let won = winner
            .and_then(|at| s.board.posts.get(usize::from(at)))
            .copied();
        let shared = won.is_some_and(|post| post.kind == post::OFFER);
        let score = scored
            .iter()
            .find(|(at, _)| Some(*at) == winner)
            .map_or(0, |(_, score)| *score);
        let posts: Vec<(u8, Post)> = s.board.this_round().map(|(at, post)| (at, *post)).collect();

        let mut holders: Vec<u8> = won.iter().map(|post| post.author).collect();
        if shared {
            holders.extend(
                posts
                    .iter()
                    .filter(|(_, p)| p.kind == post::SUPPORT)
                    .map(|(_, p)| p.author),
            );
        }
        let ruling = Post {
            author: LANDLORD,
            kind: post::RULING,
            subject: won.map_or(0, |post| post.subject),
            heat: 0,
            value: score,
            round,
            answers: winner.unwrap_or(post::NONE),
        };
        if s.board.post(ruling).is_err() {
            return result::FAILED;
        }
        for member in &self.members {
            let own = posts.iter().find(|(_, post)| post.author == *member);
            let asked = own.is_some_and(|(_, post)| post.kind == post::ASK);
            // A post that answers somebody is not a phrase waiting for an answer itself.
            let waiting =
                own.is_some_and(|(at, p)| p.answers == post::NONE && !supported_in(&posts, *at));
            let holds = holders.contains(member);
            let agent = &mut s.agents[usize::from(*member)];
            let up = |count: u8, more: bool| if more { count.saturating_add(1) } else { 0 };
            let beliefs = &mut agent.beliefs;
            beliefs[WAITED] = up(beliefs[WAITED], !holds);
            beliefs[UNANSWERED] = up(beliefs[UNANSWERED], waiting);
            beliefs[GRUDGE] = if asked || holds {
                up(beliefs[GRUDGE], !holds)
            } else {
                beliefs[GRUDGE]
            };
            beliefs[HELD] = u8::from(holds);
            agent.mood = 2 - beliefs[UNANSWERED].min(4) as i8;
        }
        let name = |agent: u8| s.program.roles[usize::from(agent)].name.clone();
        let said = posts.iter().map(|(_, post)| tell(post, &name(post.author)));
        let points: Vec<String> = scored.iter().map(|(_, score)| score.to_string()).collect();
        let result = match holders.first() {
            _ if shared => "Share".into(),
            Some(holder) => name(*holder),
            None => "Nobody asked".into(),
        };
        let points = if shared {
            "offer accepted".into()
        } else {
            points.join(", ")
        };
        let line = format!(
            "{round} | {} | {points} | {result}",
            said.collect::<Vec<_>>().join(". ")
        );
        self.shown.push(line);

        let held = belief(s, HELD);
        s.board.order = speaking_order(&self.members, |agent| held(agent) != 0);
        s.board.agreed = shared;
        self.shared |= shared;
        result::OK
    }
}

fn supported_in(posts: &[(u8, Post)], target: u8) -> bool {
    posts
        .iter()
        .any(|(_, post)| post.kind == post::SUPPORT && post.answers == target)
}

fn tell(post: &Post, name: &str) -> String {
    match post.kind {
        post::ASK => format!("{name} asks, heat {}", post.heat),
        post::SUPPORT => format!("{name} supports"),
        post::OFFER => format!("{name} offers a shared middle"),
        post::CLAIM => format!("{name} claims the cymbal"),
        post::OBJECT => format!("{name} objects, heat {}", post.heat),
        _ => format!("{name} takes it back"),
    }
}

impl Example for Argue {
    fn shown(&self) -> &[String] {
        &self.shown
    }
}
