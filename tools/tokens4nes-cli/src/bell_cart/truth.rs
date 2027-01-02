//! Every line must be true when it is said. This file says what each line
//! claims about place, time, company and what the player has done, then plays
//! a great many nights in random order on the real rules and tests each claim
//! at the moment the line is shown.
use super::sim::{Act, Case, Night, RUNG, SEEN, TRUST, WHEN, name};
use super::story::{
    self, FACTS, FIRST_FACT, LAST, LINES, MIDNIGHT, NOUNS, Rule, flag, noun, place, verb,
};
use std::collections::{HashMap, HashSet, VecDeque};

type Test = fn(&Case, &Night) -> bool;

fn ensure(ok: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what()) }
}
fn at(n: &Night, p: &str) -> bool {
    n.place() == place(p)
}
fn with(n: &Night, who: usize) -> bool {
    n.here(who)
}
fn home(n: &Night, who: usize) -> bool {
    n.where_is(who)
        == [
            place("HALL"),
            place("STOVE"),
            place("SLUICE"),
            place("SHORE"),
        ][who]
}
/// Would this command, given now, leave the flag set?
fn works(c: &Case, n: &Night, act: Act, want: &str) -> bool {
    let mut n = n.clone();
    n.act(c, act);
    n.is(want)
}
/// If the bell says this now, does that person come?
fn brings(c: &Case, n: &Night, peal: u8, who: usize, to: &str) -> bool {
    let mut n = n.clone();
    n.st[super::sim::PLACE] = place("BELFRY");
    let held = n.st[super::sim::HOLD + who] != 0;
    n.act(c, Act::Ring(peal));
    held || n.where_is(who) == place(to)
}
fn can_ring(n: &Night) -> bool {
    !n.is("SPENT")
}
const M: usize = 0;
const O: usize = 1;
const S: usize = 2;
const E: usize = 3;

/// Words in a line, and what must hold when they are on screen.
const CLAIMS: &[(&str, Test)] = &[
    // Plain speech that happens to use a tied word: true at any time.
    ("Venn stands on its head", |_, n| at(n, "SHORE")),
    ("STONE standing apart", |_, n| at(n, "YARD")),
    ("From up here", |_, n| at(n, "SLUICE")),
    ("a LOG on the sill", |_, n| at(n, "SLUICE")),
    ("Say that again?", |_, n| !n.is("TRUENAME")),
    ("Say that again. Say it again", |_, _| true),
    ("I do not know you yet", |_, n| n.st[TRUST + S] < 6),
    ("Whose wax? Whose KNOT?", |_, n| !n.is("HANDS")),
    ("You say it aloud", |_, n| n.is("TRUENAME")),
    ("until you have written", |_, n| n.ending == 0),
    ("You have no business", |_, n| at(n, "HALL")),
    ("Not from here", |_, n| at(n, "YARD")),
    ("by midnight", |_, n| n.turn() < LAST),
    ("until you have finished", |_, _| true),
    // Who is where.
    ("nobody in the chair", |_, n| !home(n, M)),
    ("MAREN Holt sits up with", |_, n| home(n, M)),
    ("MAREN is out, and her KEY", |_, n| {
        !home(n, M) && at(n, "HALL") && !n.is("HAVEKEY") && !n.is("NOMINUTES")
    }),
    ("The KEY is on MAREN's belt", |_, n| {
        home(n, M) && !n.is("HAVEKEY") && at(n, "HALL")
    }),
    ("It is in the cabinet door", |c, n| {
        !home(n, M) && works(c, n, Act::Say(verb("LOOK"), 0, noun("MINUTES"), 0), "NINE")
    }),
    ("The KEY turns", |_, n| n.is("HAVEKEY") && at(n, "HALL")),
    ("Nobody to mind, so you turn it round", |_, n| {
        !home(n, O) && at(n, "STOVE")
    }),
    ("ORIN is watching you look", |_, n| {
        with(n, O) && at(n, "STOVE")
    }),
    ("Nobody is here to mind", |_, n| {
        !with(n, E) && at(n, "SHORE")
    }),
    ("EDDA is sitting on it", |_, n| with(n, E) && at(n, "SHORE")),
    ("The hut is empty and", |_, n| {
        !with(n, S) && at(n, "SLUICE")
    }),
    ("SABLE puts her hand flat", |_, n| {
        with(n, S) && at(n, "SLUICE")
    }),
    ("ORIN is not here to ask", |_, n| {
        !with(n, O) && at(n, "STOVE")
    }),
    ("She is standing right there", |_, n| with(n, E)),
    ("There she stands", |_, n| with(n, M)),
    ("Not with her standing there", |_, n| with(n, M)),
    ("I came up to see who was hurt", |_, n| {
        at(n, "BELFRY") && n.is("R_ODD")
    }),
    ("The COUNCIL's call", |_, n| {
        at(n, "SQUARE") && n.is("R_CALL")
    }),
    ("I heard supper, so I sat down", |_, n| {
        at(n, "STOVE") && n.is("R_SOUP")
    }),
    ("Where is the water?", |_, n| {
        at(n, "YARD") && n.is("R_FLOOD") && n.is("CRIED")
    }),
    ("Who calls a meeting at this hour", |_, n| {
        at(n, "SQUARE") && n.is("R_CALL")
    }),
    ("I was six the last time I ran up here", |_, n| {
        at(n, "YARD") && n.is("R_FLOOD")
    }),
    ("I do not come down here", |_, n| at(n, "SHORE")),
    ("Sit by the fire", |_, n| at(n, "STOVE")),
    ("Two and two, and no bowls out", |_, n| {
        at(n, "STOVE") && n.is("R_SOUP")
    }),
    ("Soup first", |_, n| at(n, "STOVE")),
    ("I came to see it written down", |_, n| {
        at(n, "HALL") && n.is("EARLY")
    }),
    ("Mind the step", |_, n| at(n, "SLUICE")),
    ("I do not come to meetings", |_, n| {
        at(n, "SQUARE") && n.is("R_CALL")
    }),
    ("I do not run from water", |_, n| {
        at(n, "YARD") && n.is("R_FLOOD")
    }),
    ("There. That is lit", |_, n| {
        at(n, "YARD") && n.is("LITSTONE")
    }),
    ("I come up once a year", |_, n| at(n, "YARD")),
    ("That was ours, my sister's and mine", |_, n| {
        at(n, "BELFRY") && n.is("RANGHOME")
    }),
    ("It is on my shelf, and I am not", |_, n| {
        !home(n, O) && !n.is("HAVECANDLE") && !n.is("GAVECANDLE")
    }),
    ("It is on my sill, and I am not", |_, n| !home(n, S)),
    ("Go on, then. Read it", |_, n| at(n, "SLUICE")),
    ("She is off her hill just now", |_, n| !home(n, S)),
    ("She comes for soup at nine and leaves", |_, n| {
        n.turn() < 12 && home(n, S)
    }),
    ("She has had her soup", |_, n| n.turn() >= 12 && home(n, S)),
    ("That is what I came down to see", |_, n| at(n, "SHORE")),
    ("This is where you WRITE", |_, n| at(n, "HALL")),
    ("MAREN reaches up", |_, n| at(n, "BELFRY") && with(n, M)),
    ("MAREN opens the cabinet", |_, n| {
        at(n, "HALL") && with(n, M) && !n.is("HAVEKEY")
    }),
    ("EDDA kneels", |_, n| {
        at(n, "YARD") && with(n, E) && n.is("GAVECANDLE")
    }),
    // The hour, and the water.
    ("when the hour strikes", |_, n| n.turn() < MIDNIGHT),
    ("when the clock strikes", |_, n| n.turn() < MIDNIGHT),
    ("when the HOUR strikes", |_, n| n.turn() < MIDNIGHT),
    ("until the HOUR strikes", |_, n| {
        n.turn() < MIDNIGHT && at(n, "SHORE")
    }),
    ("When the HOUR strikes, more than roofs", |_, _| true),
    ("SHORE now. Now, while it rings", |_, n| {
        (MIDNIGHT..LAST).contains(&n.turn())
    }),
    ("It is striking now", |_, n| {
        (MIDNIGHT..LAST).contains(&n.turn())
    }),
    ("It is striking. Be on", |_, n| {
        (MIDNIGHT..LAST).contains(&n.turn())
    }),
    ("The strokes are coming slower", |_, n| n.turn() >= MIDNIGHT),
    ("Midnight.", |_, n| (MIDNIGHT..LAST).contains(&n.turn())),
    ("The hour.", |_, n| n.turn().is_multiple_of(12)),
    ("The hour, from down at", |_, n| {
        n.turn().is_multiple_of(12) && n.is("K_HOME")
    }),
    ("You are standing beside the BELL", |_, n| at(n, "BELFRY")),
    ("it has not moved", |_, n| at(n, "BELFRY")),
    ("Inside the ring it is not", |_, n| !n.is("LAMP")),
    ("The LIGHT is still burning", |_, n| n.is("LAMP")),
    ("Only the moon now. You saw", |_, n| {
        n.is("LAMP") && at(n, "SHORE")
    }),
    ("Only the moon, for now", |_, n| {
        !n.is("LAMP") && at(n, "SHORE")
    }),
    ("You have seen it", |_, n| n.is("LAMP")),
    ("You saw it too", |_, n| n.is("LAMP")),
    ("So it is not only me", |_, n| n.is("LAMP")),
    ("So it was lit", |_, n| n.is("LAMP")),
    ("You saw her lamp", |_, n| n.is("LAMP")),
    ("You saw the LIGHT", |_, n| n.is("LAMP") && can_ring(n)),
    ("You have not seen the LIGHT", |_, n| {
        !n.is("LAMP") && n.is("TRUENAME") && n.is("EARLY") && n.is("WITNESS")
    }),
    // What the player holds, knows or did.
    ("You have it already", |_, n| {
        n.is("HAVESEAL") || n.is("HAVECANDLE") || n.is("HAVEKEY")
    }),
    ("It is in your pocket", |_, n| n.is("HAVESEAL")),
    ("You could TAKE it", |c, n| {
        works(c, n, Act::Say(verb("TAKE"), 0, noun("SEAL"), 0), "HAVESEAL")
    }),
    ("The wax comes away", |_, n| n.is("SEALGONE")),
    ("A green smear where", |_, n| {
        n.is("SEALGONE") && !n.is("HAVESEAL")
    }),
    ("Only a green smear is left", |_, n| {
        n.is("SEALGONE") && !n.is("HAVESEAL")
    }),
    ("only a smear of it left", |_, n| {
        n.is("SEALGONE") && !n.is("HAVESEAL")
    }),
    ("The shelf is bare now", |_, n| {
        n.is("HAVECANDLE") || n.is("GAVECANDLE")
    }),
    ("One white CANDLE in paper", |_, n| {
        !n.is("HAVECANDLE") && !n.is("GAVECANDLE")
    }),
    ("It is being kept for somebody. ASK ORIN", |c, n| {
        works(
            c,
            n,
            Act::Say(verb("ASK"), 2, noun("CANDLE"), 0),
            "HAVECANDLE",
        )
    }),
    ("A new CANDLE burns", |_, n| n.is("LITSTONE")),
    ("It is lit. She will know", |_, n| n.is("LITSTONE")),
    ("She took it from a stranger", |_, n| n.is("GAVECANDLE")),
    ("I will take it up to the YARD tonight", |_, n| {
        n.is("GAVECANDLE") && !n.is("LITSTONE")
    }),
    ("I have not been up for it", |_, n| {
        !n.is("GAVECANDLE") && !n.is("HAVECANDLE")
    }),
    ("You have it. Mind who", |_, n| n.is("HAVECANDLE")),
    ("You have it. I did not see", |_, n| n.is("HAVEKEY")),
    ("You have the KEY", |_, n| n.is("HAVEKEY")),
    ("Here is the KEY", |_, n| {
        n.is("HAVEKEY") && !n.is("NOMINUTES")
    }),
    ("Take the KEY", |_, n| n.is("HAVEKEY") && !n.is("NOMINUTES")),
    ("and she gave it to you", |_, n| n.is("HAVEKEY")),
    ("You are not carrying that", |_, _| true),
    ("EDDA said that", |_, n| n.is("PARDON")),
    ("And I hid the MINUTES", |_, n| n.is("NOMINUTES")),
    ("There is a gap on that shelf", |_, n| n.is("NOMINUTES")),
    ("One shelf is bare", |_, n| n.is("NOMINUTES")),
    ("You could have shouted about that wax", |_, n| {
        n.is("HAVESEAL")
    }),
    ("You have read it?", |_, n| n.is("EIGHT")),
    ("You read it. Eight", |_, n| n.is("EIGHT")),
    ("Eight? They told me nine", |_, n| n.is("EIGHT")),
    ("What did you read up the hill", |_, n| {
        n.is("EIGHT") && !n.is("TRUENAME")
    }),
    ("Then you saw the word he wrote over", |_, n| n.is("NINE")),
    ("the HALL has a good LIGHT", |_, n| {
        n.is("NINE") && !n.is("NOMINUTES")
    }),
    ("You hold the page to the lamp", |_, n| {
        n.is("NINE") && !n.is("NOMINUTES") && at(n, "HALL") && (n.is("HAVEKEY") || !home(n, M))
    }),
    ("Nine, is it?", |_, n| n.is("NINE")),
    ("and you worked it out", |_, n| n.is("EARLY")),
    ("You saw the dot", |_, n| n.is("LASTCART")),
    ("I V, you say", |_, n| n.is("THELINE")),
    ("You found the line it belongs to", |_, n| n.is("THELINE")),
    ("My KNOT and MAREN's wax, you say", |_, n| n.is("HANDS")),
    ("So you pulled it off", |_, n| n.is("HAVESEAL")),
    ("There is room for her", |_, n| n.is("TRUENAME")),
    ("I have it now", |_, n| {
        n.is("TRUENAME") && n.is("GIRL") || n.is("TRUENAME")
    }),
    ("You have her NAME", |_, n| n.is("TRUENAME")),
    ("You have it. ILSA VANE", |_, n| n.is("TRUENAME")),
    ("You have it all on paper", |_, n| {
        n.is("TRUENAME") && n.is("EARLY") && n.is("WITNESS")
    }),
    ("You do not have the HOUR", |_, n| !n.is("EARLY")),
    ("Nobody living has owned to it yet", |_, n| {
        !n.is("WITNESS") && n.is("EARLY")
    }),
    ("You have no source", |_, n| !n.is("TRUENAME")),
    ("The county again. Have we met", |_, n| n.is("BEFORE")),
    ("You do not remember cutting it", |_, n| n.is("BEFORE")),
    ("You again", |_, n| n.is("BEFORE")),
    ("I told all this to before", |_, n| n.is("BEFORE")),
    ("You are the first to ask", |_, _| true),
    ("The one on EDDA's BOAT", |_, n| n.is("BOATKNOT")),
    ("the same KNOT as the bell ROPE", |_, n| n.is("SAWKNOT")),
    // What the bell did.
    ("Our BELL has never said that", |_, n| n.is("RANGHOME")),
    ("Three and one! That is how", |_, n| n.is("RANGHOME")),
    ("That was you ringing", |_, n| n.is("RANGHOME")),
    ("That one I know", |_, n| n.is("RANGHOME")),
    ("You rang the flood", |_, n| n.is("CRIED")),
    ("Rings are still going out", |_, n| {
        n.is("R_HOME") && at(n, "BELFRY")
    }),
    ("Three times is all your arms", |_, n| n.is("SPENT")),
    ("They come to the SQUARE", |_, n| {
        (0..4).any(|w| n.where_is(w) == place("SQUARE")) && n.st[RUNG] == n.turn() + 4
    }),
    ("They come to the STOVE", |_, n| {
        (0..4).any(|w| n.where_is(w) == place("STOVE")) && n.st[RUNG] == n.turn() + 5
    }),
    ("They run up to the YARD", |_, n| {
        (0..4).any(|w| n.where_is(w) == place("YARD")) && n.is("R_FLOOD")
    }),
    ("Nobody runs twice", |_, n| {
        n.is("CRIED") && !n.is("R_FLOOD")
    }),
    ("Nobody comes.", |_, n| {
        !(n.is("R_CALL") && (0..4).any(|w| n.where_is(w) == place("SQUARE")))
    }),
    ("somebody is on your stairs", |_, n| with(n, E)),
    ("the TARN has opened", |_, n| n.is("R_HOME")),
    ("It is open still", |_, n| n.is("R_HOME") && n.is("LAMP")),
    ("You rang it back to her", |_, n| n.is("RANGHOME")),
    ("you have read her STONE", |_, n| n.is("INITIALS")),
    ("you know that somebody stayed", |_, n| n.is("RINGER")),
    ("You rang it well", |_, n| {
        n.is("RANGHOME") && !n.is("INITIALS")
    }),
    ("Who are you ringing for", |_, n| {
        n.is("R_HOME") && at(n, "BELFRY")
    }),
    ("another BELL answers", |_, n| {
        n.is("RANGHOME") && at(n, "BELFRY")
    }),
    ("no rule they know", |_, n| {
        n.is("R_ODD") || n.turn() >= n.st[RUNG]
    }),
    ("If you mean it, RING", |_, n| at(n, "BELFRY")),
    ("There is no ROPE here", |_, n| !at(n, "BELFRY")),
    // The notebook's last page must be something the player can go and do.
    ("The SIGN in the BELFRY says", |_, n| {
        can_ring(n) && !n.is("K_SOUP")
    }),
    ("RING it back from the BELFRY, then go down", |c, n| {
        let mut m = n.clone();
        m.st[super::sim::PLACE] = place("BELFRY");
        m.act(c, Act::Ring(3));
        m.act(c, Act::Go(place("SHORE")));
        can_ring(n) && !n.is("LAMP") && (m.is("LAMP") || n.turn() + 2 >= LAST)
    }),
    ("RING three and one. Somebody", |c, n| {
        can_ring(n) && !n.is("TRUENAME") && brings(c, n, 3, E, "BELFRY")
    }),
    ("RING supper, two and two, and the hut", |c, n| {
        can_ring(n) && !n.is("EIGHT") && brings(c, n, 1, S, "STOVE")
    }),
    ("The hut is empty at supper", |_, n| {
        n.turn() < 17 && !n.is("EIGHT")
    }),
    ("SABLE shows the LOG", |_, n| !n.is("EIGHT")),
    ("There is a STONE in the YARD with", |_, n| {
        !n.is("INITIALS")
    }),
    ("and a gap in the REGISTER. THINK", |c, n| {
        works(
            c,
            n,
            Act::Say(verb("THINK"), 0, noun("STONE"), noun("REGISTER")),
            "THELINE",
        )
    }),
    ("Whoever cut the STONE knows", |_, n| n.is("THELINE")),
    ("nine in the MINUTES. THINK", |c, n| {
        works(
            c,
            n,
            Act::Say(verb("THINK"), 0, noun("LOG"), noun("MINUTES")),
            "EARLY",
        )
    }),
    ("nine on the PICTURE. THINK", |c, n| {
        works(
            c,
            n,
            Act::Say(verb("THINK"), 0, noun("LOG"), noun("PICTURE")),
            "EARLY",
        )
    }),
    ("You have a NAME, a reason and a witness", |_, n| {
        n.is("TRUENAME") && n.is("EARLY") && n.is("WITNESS") && n.is("LAMP")
    }),
    ("Somebody alive must say it", |_, n| !n.is("WITNESS")),
    ("WRITE her NAME while it still rings", |_, n| {
        n.is("TRUENAME")
    }),
    ("WRITE what you can", |_, n| !n.is("TRUENAME")),
    ("When did the last people get out", |_, n| {
        n.is("EIGHT") && !n.is("LASTCART")
    }),
    // Promises that the rules keep, or plain speech.
    ("RING it back to her from the BELFRY", |_, n| can_ring(n)),
    ("Stay here until", |_, n| at(n, "SHORE")),
    ("It is down there, under the town", |_, n| at(n, "SHORE")),
    ("You have until midnight", |_, n| n.turn() == 0),
    ("ring supper, two and two, and she comes at once", |c, n| {
        !can_ring(n) || brings(c, n, 1, S, "STOVE")
    }),
    ("Nothing comes of that here", |_, _| true),
    ("Nobody here says it", |_, n| !n.is("TRUENAME")),
    ("to say to each other yet", |_, _| true),
    ("It is the only thing here that would", |_, n| {
        at(n, "SHORE")
    }),
    ("There was a NAME here", |_, n| at(n, "HALL")),
    ("is down there. People still", |_, n| {
        at(n, "SHORE") && !n.is("LAMP")
    }),
    ("Nobody is missing", |_, n| !n.is("SCRAPE")),
    ("You are here about the BELL", |_, _| true),
    ("You knelt for that", |_, n| n.is("INITIALS")),
    ("She was still up there", |_, n| n.is("EIGHT")),
    ("She is still down there", |_, n| n.is("LAMP")),
    ("MAREN has been up there", |_, _| true),
    ("with nobody up there", |_, _| true),
    ("No crossings tonight", |_, _| true),
    ("your arms have in them tonight", |_, n| n.is("SPENT")),
];

/// Words that tie a line to a place, a moment or the player's own acts. A line
/// that uses one has to appear in `CLAIMS`.
const TIED: &[&str] = &[
    "here",
    "now",
    "tonight",
    "already",
    "yet",
    "again",
    "standing",
    "stands",
    "sitting",
    "watching",
    "empty",
    "met",
    "belt",
    "sill",
    "strikes",
    "striking",
    "strokes",
    "midnight",
    "you have",
    "you saw",
    "you read",
    "you rang",
    "you say",
    "you found",
    "could take",
    "up there",
    "down there",
    "if you mean it",
    "is out",
];

/// Outside the walk: endings and out of story pages, read by hand.
const BY_HAND: &[&str] = &[
    "END1",
    "END2",
    "END3",
    "END4",
    "END5",
    "END6",
    "END6B",
    "END6C",
    "END6R",
    "END6D",
    "END6E",
    "LOST",
    "OLDER",
    "CARE",
    "REAL",
    "SORRY",
    "THANKS",
    "LOVE",
    "JOKE",
    "RAIN",
    "RING_NONE",
];

/// Answers the program gives before any rule is read. `check` tests them on
/// the cartridge.
const BY_PROGRAM: &[&str] = &[
    "NOBODY_HERE",
    "NOT_HERE",
    "EMPTY_HANDS",
    "SAME_PLACE",
    "CANNOT_GO",
    "ACCUSE_WHO",
    "GO_WHERE",
    "WRITE_WHO",
    "EMPTY",
    "UNKNOWN",
    "MEAN",
    "CLOCK",
    "KEPT",
    "FILLED",
];

/// What must be in the text that gives each note. Any one list is enough.
const PROOF: &[(&str, &[&[&str]])] = &[
    ("SCRAPE", &[&["one line has been scraped", "page four"]]),
    ("HAVESEAL", &[&["you have the seal"]]),
    ("SAWKNOT", &[&["mooring hitch", "knot"]]),
    (
        "HALLWAX",
        &[
            &["maren", "wax"],
            &["m:", "my drawer"],
            &["m:", "my wax"],
            &["maren", "green"],
        ],
    ),
    ("BOATKNOT", &[&["edda's boat", "same knot"]]),
    ("INITIALS", &[&["i v"]]),
    ("LASTCART", &[&["last cart, nine o'clock"]]),
    ("EIGHT", &[&["gate opened eight o'clock"]]),
    (
        "NINE",
        &[&["gate to open at nine"], &["minutes", "say nine"]],
    ),
    ("LAMP", &[&["burns a light"], &["light is still burning"]]),
    ("SISTER", &[&["sister"]]),
    ("TRUENAME", &[&["ilsa vane"]]),
    (
        "RINGER",
        &[
            &["stayed to ring"],
            &["still ringing when we left"],
            &["rang us up the hill"],
            &["ringing us home"],
        ],
    ),
    (
        "EARLY",
        &[&["an hour early"], &["eight", "nine", "an hour"]],
    ),
    ("HANDS", &[&["maren", "edda ties"], &["m:", "edda ties"]]),
    ("CONFESS", &[&["m:", "i held the lamp"]]),
    ("SAYSRANG", &[&["o:", "still ringing"]]),
    ("SAYSSTOP", &[&["m:", "bell had stopped"]]),
    ("ORDERED", &[&["s:", "eight", "order"]]),
    ("NOTSTOP", &[&["s:", "she had not stopped"]]),
    ("HAVEKEY", &[&["here is the key"], &["take the key"]]),
    ("HAVECANDLE", &[&["take it to her"]]),
    ("PARDON", &[&["e:", "never hated"]]),
    (
        "TWOBELLS",
        &[
            &["not the first one"],
            &["the one in the belfry came after"],
        ],
    ),
    ("THELINE", &[&["i v", "fit"]]),
    (
        "GIRL",
        &[&["girl", "last cart"], &["she put me on the last cart"]],
    ),
];

fn proven(fact: &str, shown: &str) -> bool {
    let low = shown.to_lowercase();
    PROOF
        .iter()
        .find(|p| p.0 == fact)
        .is_some_and(|p| p.1.iter().any(|all| all.iter().all(|w| low.contains(w))))
}

/// Does rule `a` catch every command that could reach `b`?
fn covers(a: &Rule, b: &Rule) -> bool {
    let noun_ok = |x: u8, y: u8| x == y || (x == 255 && y != 0);
    a.verb == b.verb
        && (a.who == 0 || a.who == b.who)
        && ((noun_ok(a.a, b.a) && noun_ok(a.b, b.b)) || (noun_ok(a.a, b.b) && noun_ok(a.b, b.a)))
        && a.need.iter().all(|n| *n == 0 || b.need.contains(n))
        && a.not.iter().all(|n| *n == 0 || b.not.contains(n))
        && (a.at == 0 || a.at == b.at)
        && a.from <= b.from
        && a.until >= b.until
        && a.trust <= b.trust
}

pub fn wiring(rules: &[Rule]) -> Result<(), String> {
    for (i, b) in rules.iter().enumerate() {
        if let Some(a) = rules[..i].iter().find(|a| covers(a, b)) {
            return Err(format!(
                "rule {i} can never fire, an earlier one always answers first:\n  {}\n  {}",
                a.text, b.text
            ));
        }
    }
    // Every fact a rule waits for must be something a rule can teach.
    let taught = |f: u8| rules.iter().any(|r| r.set.contains(&f));
    for (i, f) in FACTS.iter().enumerate() {
        let id = (FIRST_FACT + i) as u8;
        ensure(taught(id) || f.0 == "LAMP", || {
            format!("nothing in the case can teach {}", f.0)
        })?;
    }
    for r in rules {
        ensure(
            r.need
                .iter()
                .all(|n| *n == 0 || usize::from(*n) < story::FLAGS),
            || format!("unknown flag in {}", r.text),
        )?;
    }
    // Every noun must be met in some text, or nobody can learn to say it.
    let all: Vec<&str> = rules
        .iter()
        .map(|r| r.text)
        .chain(story::LINES.iter().map(|l| l.1))
        .collect();
    for n in NOUNS {
        let met = all
            .iter()
            .any(|t| t.split(|c: char| !c.is_ascii_uppercase()).any(|w| w == n));
        ensure(met || n == "BOTH", || format!("{n} is never mentioned"))?;
    }
    for t in all {
        ensure(
            !t.contains("  ") && !t.contains(" |") && !t.contains("| "),
            || format!("loose spaces: {t}"),
        )?;
    }
    Ok(())
}

/// Without playing: every tied line is claimed, every claim is about a line
/// that exists, every note has proof, and every topic has a plain answer.
pub fn lint(c: &Case) -> Result<(), String> {
    let mut wrong = Vec::new();
    let texts: Vec<&str> = c
        .rules
        .iter()
        .map(|r| r.text)
        .chain(
            LINES
                .iter()
                .filter(|l| !BY_HAND.contains(&l.0) && !BY_PROGRAM.contains(&l.0))
                .map(|l| l.1),
        )
        .collect();
    for t in &texts {
        let body = format!(
            " {} ",
            t[2..]
                .to_lowercase()
                .replace(['|', '.', ',', '?', ':', '!'], " ")
        )
        .replace("  ", " ");
        if let Some(w) = TIED.iter().find(|w| body.contains(&format!(" {w} ")))
            && !CLAIMS.iter().any(|k| t.contains(k.0))
        {
            wrong.push(format!(
                "\"{w}\" ties this line to a place or a moment, and no claim tests it: {t}"
            ));
        }
    }
    for (phrase, _) in CLAIMS {
        if !texts.iter().any(|t| t.contains(phrase)) {
            wrong.push(format!("no line says: {phrase}"));
        }
    }
    for (fact, _) in FACTS {
        for r in c.rules.iter().filter(|r| r.set.contains(&flag(fact))) {
            if !proven(fact, r.text) {
                wrong.push(format!("the note {fact} is not in: {}", r.text));
            }
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("\n  "))
    }
}

#[derive(Default)]
pub struct Tally {
    pub nights: usize,
    pub acts: usize,
    pub lines: usize,
    pub claims: usize,
    pub rules: HashSet<usize>,
    pub endings: [usize; 7],
    /// Nights in which the player saw the street under the water.
    pub water: usize,
    pub claimed: HashSet<usize>,
}

pub struct Dice(pub u64);
impl Dice {
    pub fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

/// A random act: a kind first, so that long lists do not crowd out the rest.
pub fn any_act(c: &Case, n: &Night, dice: &mut Dice) -> Act {
    let all = n.choices(c);
    for _ in 0..40 {
        let kind = dice.roll(16);
        let some: Vec<Act> = all
            .iter()
            .copied()
            .filter(|a| match (kind, a) {
                (0..=3, Act::Go(_)) | (4, Act::Wait) | (5, Act::Notes) | (6, Act::Ring(_)) => true,
                (0..=6, _) => false,
                // Anyone who may write at any time writes too early.
                (7, Act::Write(_)) => n.turn() > 44,
                (8..=15, Act::Say(v, _, a, b)) => match kind {
                    8 | 9 => *v == verb("LOOK"),
                    10 => *v == verb("TAKE") || *v == verb("GIVE") || *v == verb("SHOW"),
                    11 => *v == verb("THINK"),
                    12 => *v == verb("ASK") && *b != 0,
                    13 => *v == verb("ACCUSE") || *v == verb("STOP") || *a == 0,
                    _ => *v == verb("ASK") && *b == 0,
                },
                _ => false,
            })
            .collect();
        if !some.is_empty() {
            return some[dice.roll(some.len())];
        }
    }
    Act::Wait
}

/// Somebody who types: any verb with any word, known or not, sense or not.
fn typed(n: &Night, dice: &mut Dice) -> Act {
    let word = |dice: &mut Dice| dice.roll(NOUNS.len() + 1) as u8;
    match dice.roll(8) {
        0 => Act::Ring(dice.roll(story::PEALS.len()) as u8),
        1 if n.turn() > 44 => Act::Write(word(dice)),
        _ => {
            let v = [
                verb("LOOK"),
                verb("ASK"),
                verb("SHOW"),
                verb("GIVE"),
                verb("TAKE"),
                verb("THINK"),
                verb("PRAY"),
                verb("HELP"),
            ][dice.roll(8)];
            let here = n.people_here();
            if super::sim::person_verb(v) {
                if here.is_empty() {
                    return Act::Wait;
                }
                return Act::Say(
                    v,
                    here[dice.roll(here.len())],
                    word(dice),
                    if v == verb("ASK") { word(dice) } else { 0 },
                );
            }
            Act::Say(
                v,
                0,
                word(dice),
                if v == verb("THINK") { word(dice) } else { 0 },
            )
        }
    }
}

/// Three tempers, because a pure shuffle never gets far into the case: one
/// takes anything, one prefers what it has not heard, one also types.
fn temper(c: &Case, n: &Night, temper: usize, dice: &mut Dice) -> Act {
    if temper == 2 && dice.roll(6) == 0 {
        return typed(n, dice);
    }
    let mut pick = any_act(c, n, dice);
    for _ in 0..if temper == 0 { 0 } else { 6 } {
        let stale = match pick {
            Act::Say(v, who, a, b) => n
                .find(c, v, who, a, b)
                .is_none_or(|i| n.told(i) || c.rules[i].set == [0; 2]),
            Act::Write(w) => w < 5,
            Act::Wait | Act::Notes => dice.roll(2) == 0,
            _ => false,
        };
        if !stale {
            break;
        }
        pick = any_act(c, n, dice);
    }
    pick
}

/// Is the person there, and the page not one that ends the night at once?
fn possible(n: &Night, act: Act) -> bool {
    match act {
        Act::Say(v, who, ..) => !super::sim::person_verb(v) || n.here(usize::from(who) - 1),
        Act::Write(_) => at(n, "HALL") && n.turn() > 44,
        Act::Ring(_) => at(n, "BELFRY"),
        _ => true,
    }
}

/// Play one night in random order. `Err` carries the route and the false line.
fn walk(c: &Case, routes: &[Vec<Act>], seed: u64, tally: &mut Tally) -> Result<(), String> {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let before = dice.roll(3) == 0;
    let mood = dice.roll(4);
    // The fourth temper knows one way through, and wanders off it.
    let mut known = if mood == 3 && !routes.is_empty() {
        routes[dice.roll(routes.len())].iter().copied().collect()
    } else {
        VecDeque::new()
    };
    let stray = 2 + dice.roll(12);
    let mut n = Night::new(before);
    let mut route: Vec<String> = Vec::new();
    // Kept apart from the rules: what this player asked, whom they met, what
    // was told once, and what each listener can only have heard from others.
    let mut asked: HashSet<(u8, u8)> = HashSet::new();
    let mut told: HashSet<usize> = HashSet::new();
    let mut spoken: HashMap<u8, usize> = HashMap::new();
    let mut shown = n.open(c);
    let mut last = Act::Wait;
    let mut was = Night::new(before);
    loop {
        for s in &shown {
            tally.lines += 1;
            let bad = |why: &str| {
                Err(format!(
                    "{why}\n  line: {}\n  at turn {} in {}\n  route: {}",
                    s.text,
                    s.at.turn(),
                    story::PLACES[usize::from(s.at.place())],
                    route.join(", ")
                ))
            };
            if let Some(w) = "MOSE".find(&s.text[..1]) {
                if !s.at.here(w) {
                    return bad("the speaker is somewhere else");
                }
                let who = w as u8 + 1;
                if s.text.contains("I have not met you") && spoken.contains_key(&who) {
                    return bad("they have met");
                }
                let fair =
                    |t: u8| t != 0 && !asked.contains(&(who, t)) && asked.iter().any(|a| a.1 == t);
                if s.prefix == 2 && !matches!(last, Act::Say(_, _, a, b) if fair(a) || fair(b)) {
                    return bad("nobody can have passed that on");
                }
                *spoken.entry(who).or_default() += 1;
            }
            if let Some(i) = s.rule {
                tally.rules.insert(i);
                let nudge = c.rules[i].verb == verb("NUDGE");
                if !nudge && (s.prefix == 1) != told.contains(&i) {
                    return bad("\"as I said\" does not fit");
                }
                told.insert(i);
                // A deduction may only use names the player has met. HOUR is
                // everybody's word.
                if c.rules[i].verb == verb("THINK") {
                    let said = |w: u8| matches!(last, Act::Say(_, _, a, b) if a == w || b == w);
                    for (k, w) in NOUNS.iter().enumerate().filter(|w| *w.1 != "HOUR") {
                        if s.text
                            .split(|c: char| !c.is_ascii_uppercase())
                            .any(|x| x == *w)
                            && !s.at.has(k as u8 + 1)
                            && !said(k as u8 + 1)
                        {
                            return bad(&format!("the player has never met the word {w}"));
                        }
                    }
                    if s.text.contains("EDDA ties") && !(was.is("BOATKNOT") && was.is("HALLWAX")) {
                        return bad("nothing seen says whose wax or whose knot");
                    }
                }
            }
            for (k, (phrase, test)) in CLAIMS.iter().enumerate() {
                if s.text.contains(phrase) {
                    tally.claims += 1;
                    tally.claimed.insert(k);
                    if !test(c, &s.at) {
                        return bad(&format!("not true: \"{phrase}\""));
                    }
                }
            }
        }
        // A new note must be in something that was just shown.
        for (i, (fact, _)) in FACTS.iter().enumerate() {
            let f = (FIRST_FACT + i) as u8;
            if n.has(f) && !was.has(f) && !shown.iter().any(|s| proven(fact, s.text)) {
                return Err(format!(
                    "the notebook says {fact} and nothing shown said so\n  after {}\n  route: {}",
                    name(last),
                    route.join(", ")
                ));
            }
        }
        // Whoever was seen here this minute is here.
        for w in 0..4 {
            if n.st[SEEN + w] == n.place() && n.st[WHEN + w] == n.turn() && !n.here(w) {
                return Err(format!(
                    "the notebook places somebody wrongly\n  route: {}",
                    route.join(", ")
                ));
            }
            if n.st[TRUST + w] > 9 {
                return Err("trust out of range".into());
            }
            // Every word a list offers has an answer.
            if n.here(w) {
                for t in n.topics(c, w as u8 + 1) {
                    if n.find(c, verb("ASK"), w as u8 + 1, t, 0).is_none() {
                        return Err(format!(
                            "{} is offered {} and has no answer\n  route: {}",
                            story::PEOPLE[w],
                            NOUNS[usize::from(t) - 1],
                            route.join(", ")
                        ));
                    }
                }
            }
        }
        if n.ending != 0 {
            tally.endings[usize::from(n.ending)] += 1;
            tally.water += usize::from(n.is("LAMP"));
            tally.nights += 1;
            return Ok(());
        }
        if let Act::Say(_, who, a, b) = last {
            asked.extend([(who, a), (who, b)]);
        }
        last = match known.front() {
            Some(next) if dice.roll(stray) != 0 && possible(&n, *next) => {
                known.pop_front().unwrap_or(Act::Wait)
            }
            _ => temper(c, &n, mood.min(2), &mut dice),
        };
        route.push(name(last));
        was = n.clone();
        shown = n.act(c, last);
        tally.acts += 1;
    }
}

/// Play `nights` random nights and test every line. Each thread takes its own
/// seeds, so any failure can be played again from its route.
pub fn play(c: &Case, routes: &[Vec<Act>], nights: usize, seed: u64) -> Result<Tally, String> {
    let threads = 4;
    let parts: Vec<Result<Tally, String>> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..threads)
            .map(|t| {
                s.spawn(move || {
                    let mut tally = Tally::default();
                    for i in 0..nights.div_ceil(threads) {
                        walk(c, routes, seed + (i * threads + t) as u64, &mut tally)?;
                    }
                    Ok(tally)
                })
            })
            .collect();
        hands
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err("a player crashed".into())))
            .collect()
    });
    let mut sum = Tally::default();
    for p in parts {
        let p = p?;
        sum.nights += p.nights;
        sum.acts += p.acts;
        sum.lines += p.lines;
        sum.claims += p.claims;
        sum.water += p.water;
        sum.rules.extend(p.rules);
        sum.claimed.extend(p.claimed);
        for (a, b) in sum.endings.iter_mut().zip(p.endings) {
            *a += b;
        }
    }
    Ok(sum)
}

/// Lines no random night ever reached, so nobody can say they were tested.
pub fn unseen<'a>(c: &'a Case, t: &Tally) -> Vec<&'a str> {
    let mut out: Vec<&str> = c
        .rules
        .iter()
        .enumerate()
        .filter(|(i, r)| !t.rules.contains(i) && r.verb != verb("PRAY") && r.verb != verb("HELP"))
        .map(|(_, r)| r.text)
        .collect();
    out.extend(
        CLAIMS
            .iter()
            .enumerate()
            .filter(|(i, _)| !t.claimed.contains(i))
            .map(|(_, c)| c.0),
    );
    out
}

/// Faults of the kinds the first playtest found, each put in on purpose. The
/// walk or the lint must stop on every one.
pub fn plants() -> Result<usize, String> {
    let routes = super::search::routes(&Case::new());
    type Fault = (
        &'static str,
        fn(&mut Vec<story::Rule>, &mut Vec<story::Habit>),
    );
    fn row<'a>(r: &'a mut [story::Rule], text: &str) -> &'a mut story::Rule {
        r.iter_mut()
            .find(|r| r.text.contains(text))
            .unwrap_or_else(|| panic!("no row says {text}"))
    }
    let faults: &[Fault] = &[
        (
            "a speaker sends you to the place you are both in",
            |r, _| row(r, "Stay here until").at = 0,
        ),
        ("a hint outlives the hour", |r, _| {
            row(r, "Be on the SHORE when the hour strikes. That is all").until = 255
        }),
        ("a note says what was not said", |r, _| {
            row(r, "Then that is who he meant").set = [flag("ORDERED"), 0]
        }),
        ("a deduction comes before its evidence", |r, _| {
            row(r, "MAREN lends, EDDA ties").need = [flag("SAWKNOT"), 0, 0]
        }),
        ("somebody forgets that you have met", |r, _| {
            row(r, "You again.").not = [0; 3]
        }),
        ("the wax is back on the rope", |r, _| {
            row(r, "The wax comes away").set = [flag("HAVESEAL"), 0]
        }),
        ("people speak as if the call had not been rung", |r, _| {
            let x = row(r, "Who calls a meeting");
            (x.at, x.need) = (0, [0; 3]);
        }),
        ("the picture is watched by nobody", |r, _| {
            row(r, "Nobody to mind, so you turn").need = [flag("LASTCART"), 0, 0]
        }),
        (
            "the notebook sends you to ring with no arms left",
            |r, _| row(r, "RING three and one. Somebody").not = [flag("TRUENAME"), 0, 0],
        ),
        ("Sable stays in the hut when supper is rung", |_, h| {
            h.retain(|h| h.need != flag("R_SOUP") || h.who != 2)
        }),
        ("a list offers a word with no answer", |r, _| {
            row(r, "I work in chain").need = [flag("SAWKNOT"), 0, 0]
        }),
    ];
    for (what, break_it) in faults {
        let (mut rules, mut habits) = (story::rules(), story::habits());
        break_it(&mut rules, &mut habits);
        let c = Case::with(rules, habits);
        if lint(&c).is_ok() && play(&c, &routes, 20_000, 1).is_ok() {
            return Err(format!("the truth check does not notice when {what}"));
        }
    }
    Ok(faults.len())
}

pub fn report(nights: usize) -> Result<(), String> {
    let c = Case::new();
    wiring(&c.rules)?;
    lint(&c)?;
    let t = play(&c, &super::search::routes(&c), nights, 1)?;
    println!(
        "  {} nights, {} acts, {} lines, {} claims tested, endings {:?}",
        t.nights,
        t.acts,
        t.lines,
        t.claims,
        &t.endings[1..]
    );
    println!(
        "  the street under the water was seen in {} of them",
        t.water
    );
    for l in unseen(&c, &t) {
        println!("  never seen: {l}");
    }
    println!("  {} planted faults found", plants()?);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_true_in_random_nights() {
        let c = Case::new();
        lint(&c).unwrap();
        play(&c, &super::super::search::routes(&c), 4_000, 7).unwrap();
    }

    #[test]
    fn planted_lies_are_found() {
        assert!(plants().unwrap() >= 8);
    }
}
