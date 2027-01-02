//! The shared board (docs/agent-kit.md, section 3.12): one post per turn, one referee.

use super::layout::*;

#[derive(Clone, Debug, Default)]
pub struct Board {
    pub head: BoardHead,
    pub posts: Vec<Post>,
    /// Members in speaking order. The referee always follows the last one, and may change the
    /// order for the next round.
    pub order: Vec<u8>,
    /// Set by the referee's tool when its ruling settles the matter.
    pub agreed: bool,
    pub rounds: u8,
    room: usize,
}

impl Board {
    pub fn new(room: usize) -> Self {
        Self {
            room,
            ..Self::default()
        }
    }

    pub fn open(&mut self, epoch: u16, task: u8, order: &[u8], referee: u8, rounds: u8) {
        self.posts.clear();
        self.order = order.to_vec();
        (self.rounds, self.agreed) = (rounds, false);
        let turn = order.first().copied().unwrap_or(referee);
        let state = board::OPEN;
        self.head = BoardHead {
            epoch,
            round: 1,
            turn,
            posts: 0,
            referee,
            task,
            state,
        };
    }

    pub fn is_open(&self) -> bool {
        self.head.state == board::OPEN
    }

    pub fn this_round(&self) -> impl Iterator<Item = (u8, &Post)> {
        let round = self.head.round;
        (0..)
            .zip(&self.posts)
            .filter(move |(_, post)| post.round == round)
    }

    /// The newest post of one author in this round.
    pub fn newest_of(&self, author: u8) -> Option<u8> {
        self.this_round()
            .filter(|(_, post)| post.author == author)
            .last()
            .map(|(at, _)| at)
    }

    /// May this post go up? Posts are never changed afterwards, only answered.
    pub fn check(&self, post: &Post) -> Result<(), u8> {
        let referee = post.author == self.head.referee;
        let target = self.posts.get(usize::from(post.answers));
        let fits = (post::CLAIM..=post::WITHDRAWN).contains(&post.kind)
            && post.heat <= 3
            && post.round == self.head.round
            && (post.answers == post::NONE || target.is_some());
        // Taking a post back is for its author only.
        let own = post.kind != post::WITHDRAWN || target.is_some_and(|t| t.author == post.author);
        let allowed = self.is_open()
            && post.author == self.head.turn
            && referee == (post.kind == post::RULING)
            && self.newest_of(post.author).is_none()
            && self.posts.len() < self.room;
        if fits && own && allowed {
            Ok(())
        } else {
            Err(refusal::BOARD)
        }
    }

    /// Puts a post up and passes the turn on.
    pub fn post(&mut self, post: Post) -> Result<(), u8> {
        self.check(&post)?;
        self.posts.push(post);
        self.head.posts += 1;
        if post.kind != post::RULING {
            self.pass();
        }
        Ok(())
    }

    /// The speaker is finished, with or without a post.
    pub fn pass(&mut self) {
        let at = self
            .order
            .iter()
            .position(|member| *member == self.head.turn);
        let next = at.and_then(|at| self.order.get(at + 1)).copied();
        self.head.turn = next.unwrap_or(self.head.referee);
    }

    /// Called when the referee's turn ends. Nobody gets more rounds than were promised.
    pub fn next_round(&mut self) {
        if self.agreed {
            self.head.state = board::AGREED;
        } else if self.head.round >= self.rounds {
            self.head.state = board::RULED;
        } else {
            self.head.round += 1;
            self.head.turn = self.order.first().copied().unwrap_or(self.head.referee);
        }
    }

    /// Scores every ask of this round: heat, plus rounds waited, plus 2 for each support,
    /// minus 2 for whoever held it last round. Returns (post, score) in board order.
    pub fn scores(&self, waited: impl Fn(u8) -> u8, held: impl Fn(u8) -> bool) -> Vec<(u8, i16)> {
        let support = |target: u8| {
            self.this_round()
                .filter(|(_, p)| p.kind == post::SUPPORT && p.answers == target)
                .count()
        };
        self.this_round()
            .filter(|(_, post)| post.kind == post::ASK)
            .map(|(at, post)| {
                let author = post.author;
                let score =
                    i16::from(post.heat) + i16::from(waited(author)) + 2 * support(at) as i16;
                (at, score - if held(author) { 2 } else { 0 })
            })
            .collect()
    }

    /// The post that wins: highest score, then longest wait, then the lowest agent number.
    pub fn winner(&self, scores: &[(u8, i16)], waited: impl Fn(u8) -> u8) -> Option<u8> {
        let author = |at: u8| self.posts[usize::from(at)].author;
        scores
            .iter()
            .max_by_key(|(at, score)| (*score, waited(author(*at)), u8::MAX - author(*at)))
            .map(|(at, _)| *at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Board {
        let mut board = Board::new(8);
        board.open(1, 1, &[0, 1], 3, 2);
        board
    }

    fn post(author: u8, kind: u8, answers: u8) -> Post {
        Post {
            author,
            kind,
            subject: 1,
            heat: 1,
            value: 0,
            round: 1,
            answers,
        }
    }

    #[test]
    fn only_the_speaker_posts_and_only_once() {
        let mut board = board();
        assert!(
            board.post(post(1, post::ASK, post::NONE)).is_err(),
            "not their turn"
        );
        assert!(board.post(post(0, post::ASK, post::NONE)).is_ok());
        assert!(
            board.post(post(0, post::ASK, post::NONE)).is_err(),
            "a second post"
        );
    }

    #[test]
    fn only_the_referee_rules_and_only_the_author_withdraws() {
        let mut board = board();
        assert!(board.post(post(0, post::RULING, post::NONE)).is_err());
        board.post(post(0, post::ASK, post::NONE)).unwrap();
        assert!(
            board.post(post(1, post::WITHDRAWN, 0)).is_err(),
            "someone else's post"
        );
        board.post(post(1, post::SUPPORT, 0)).unwrap();
        assert!(
            board.post(post(3, post::ASK, post::NONE)).is_err(),
            "a referee does not ask"
        );
        board.post(post(3, post::RULING, 0)).unwrap();
        assert!(
            board.post(post(3, post::RULING, 0)).is_err(),
            "one ruling a round"
        );
        board.next_round();
        let take_back = Post {
            round: 2,
            ..post(0, post::WITHDRAWN, 0)
        };
        assert!(board.post(take_back).is_ok());
    }

    #[test]
    fn a_full_board_refuses() {
        let mut board = Board::new(1);
        board.open(1, 1, &[0, 1], 3, 1);
        board.post(post(0, post::ASK, post::NONE)).unwrap();
        assert!(board.post(post(1, post::ASK, post::NONE)).is_err());
    }

    #[test]
    fn ties_go_to_the_longest_wait_then_to_fixed_order() {
        let mut board = board();
        board.post(post(0, post::ASK, post::NONE)).unwrap();
        board.post(post(1, post::ASK, post::NONE)).unwrap();
        let tied = [(0, 4), (1, 4)];
        assert_eq!(
            board.winner(&tied, |who| who),
            Some(1),
            "agent 1 waited longer"
        );
        assert_eq!(board.winner(&tied, |_| 0), Some(0));
    }
}
