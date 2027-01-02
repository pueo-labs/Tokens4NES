//! Every line must be true when it is said. This file says what each line
//! claims about place, time, company and what the player has done, then plays
//! a great many nights in random order on the real rules and tests each claim
//! at the moment the line is shown.
use super::search::FOLLOW;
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
    n.act(c, Act::Ring(peal));
    n.where_is(who) == place(to)
}
fn can_ring(n: &Night) -> bool {
    !n.is("SPENT")
}
/// Somebody, somewhere, gave the other hour.
fn knows_nine(n: &Night) -> bool {
    n.is("NINE") || n.is("LASTCART") || n.is("TOLDNINE")
}
/// Somebody else is in the room, and the bell has not called tonight.
fn hush(_: &Case, n: &Night) -> bool {
    n.people_here().len() > 1 && n.rings() == 0
}
/// Somebody else is in the room, and the bell has called.
fn company(_: &Case, n: &Night) -> bool {
    n.people_here().len() > 1 && n.rings() > 0
}
const M: usize = 0;
const O: usize = 1;
const S: usize = 2;
const E: usize = 3;

/// Words in a line, and what must hold when they are on screen.
const CLAIMS: &[(&str, Test)] = &[
    // Plain speech that happens to use a tied word: true at any time.
    ("STONE standing apart", |_, n| at(n, "YARD")),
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
    ("It fits the cabinet and nothing else", |_, n| {
        n.is("HAVEKEY") || home(n, M) && at(n, "HALL")
    }),
    ("the KEY has gone out with MAREN", |_, n| {
        !home(n, M) && at(n, "HALL") && n.is("NOMINUTES") && !n.is("HAVEKEY")
    }),
    ("It opens the cabinet in the HALL", |_, n| n.is("HAVEKEY")),
    ("ORIN said it is for EDDA", |_, n| n.is("HAVECANDLE")),
    ("The KEY is on MAREN's belt", |_, n| {
        home(n, M) && !n.is("HAVEKEY") && at(n, "HALL")
    }),
    ("It is in the cabinet door", |c, n| {
        !home(n, M) && works(c, n, Act::Say(verb("LOOK"), 0, noun("MINUTES"), 0), "NINE")
    }),
    ("The KEY turns", |_, n| n.is("HAVEKEY") && at(n, "HALL")),
    ("ORIN is not here to mind, so", |_, n| {
        !home(n, O) && at(n, "STOVE")
    }),
    ("ORIN is watching you look", |_, n| {
        with(n, O) && at(n, "STOVE")
    }),
    ("EDDA is not here to mind", |_, n| {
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
    ("You have seen it", |_, n| n.is("LAMP")),
    ("You saw it too", |_, n| n.is("LAMP")),
    ("So it is not only me", |_, n| n.is("LAMP")),
    ("So it was lit", |_, n| n.is("LAMP")),
    ("You saw her lamp", |_, n| n.is("LAMP")),
    ("You saw the LIGHT", |_, n| n.is("LAMP") && can_ring(n)),
    ("You have not seen it for yourself", |_, n| {
        !n.is("LAMP") && n.is("TRUENAME") && n.is("EARLY") && n.is("ALOUD")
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
    ("That CANDLE is being kept for somebody", |c, n| {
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
    ("You have it, and I gave it", |_, n| n.is("HAVEKEY")),
    ("and I gave it to you", |_, n| n.is("HAVEKEY")),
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
    ("What is missing is the HOUR: when", |_, n| {
        !n.is("EARLY") && !n.is("EIGHT") && !knows_nine(n)
    }),
    ("and you have read eight", |_, n| {
        !n.is("EARLY") && n.is("EIGHT") && !knows_nine(n)
    }),
    ("and you were told nine", |_, n| {
        !n.is("EARLY") && !n.is("EIGHT") && knows_nine(n)
    }),
    ("You lay the two times side by side", |_, n| {
        n.is("EIGHT") && knows_nine(n)
    }),
    // What was said in company, and who was there to hear it.
    ("They have all heard it", company),
    ("and not only to you", company),
    ("with other people listening", company),
    ("in front of people", company),
    ("Nobody on this hill can say", |_, n| {
        n.is("RANGHOME") && at(n, "BELFRY")
    }),
    ("So it has been said out loud", |_, n| n.is("ALOUD")),
    ("It wants saying with others by", |_, n| !n.is("ALOUD")),
    ("Only you know that", |_, n| {
        !n.is("ALOUD") && n.people_here().len() == 1
    }),
    ("They are all in one room", company),
    ("while there are others here to listen", company),
    ("Bring them in to supper", |_, n| {
        can_ring(n) && !n.is("ALOUD")
    }),
    ("It says eight, then", |_, n| n.is("EIGHT")),
    ("they would call it talk", hush),
    ("That is table talk", hush),
    ("have crossed to each other", |_, n| {
        with(n, M) && with(n, E) && n.is("CARRIED")
    }),
    ("I would not know how to walk up", |_, n| {
        n.is("CARRIED") && can_ring(n) && !with(n, E)
    }),
    ("You told her, then", |_, n| n.is("CARRIED")),
    ("a reason to stand by her", |_, n| {
        n.is("CARRIED") && can_ring(n) && !with(n, M)
    }),
    ("but she kept the stones", |_, n| n.is("MENDED")),
    ("She says I ate them like", |_, n| n.is("MENDED")),
    ("She eats them skins and all", |_, n| n.is("MENDED")),
    ("No NAME, but two accounts", |_, n| {
        !n.is("TRUENAME") && n.has(noun("BOTH"))
    }),
    ("Two accounts are a record too", |_, n| {
        !n.is("TRUENAME") && n.has(noun("BOTH"))
    }),
    ("So far it is only talk", |_, n| {
        n.is("WITNESS") && !n.is("ALOUD")
    }),
    ("It may be too late to bring them", |_, n| {
        n.turn() >= 42 && n.is("SPENT") && !n.is("ALOUD") && !n.is("CROWD")
    }),
    ("There is no time to bring them", |_, n| {
        n.turn() >= 46 && !n.is("ALOUD") && !n.is("CROWD")
    }),
    ("All but SABLE, who", |_, n| {
        n.where_is(S) != place("SQUARE")
    }),
    ("All but EDDA, who", |_, n| n.where_is(E) != place("STOVE")),
    ("You have ORIN's account of the BELL", |_, n| {
        n.is("SAYSRANG") && !n.is("SAYSSTOP")
    }),
    ("You have MAREN's account of the BELL", |_, n| {
        n.is("SAYSSTOP") && !n.is("SAYSRANG")
    }),
    ("Nobody living has owned to it yet", |_, n| {
        !n.is("WITNESS") && n.is("EARLY")
    }),
    ("You have no source", |_, n| !n.is("TRUENAME")),
    ("The county again. Have we met", |_, n| n.is("BEFORE")),
    ("You do not remember cutting it", |_, n| n.is("CUTLINE")),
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
    ("If you mean it, RING", |_, n| {
        at(n, "BELFRY") && can_ring(n)
    }),
    ("There is no ROPE here", |_, n| !at(n, "BELFRY")),
    // The notebook's last page must be something the player can go and do.
    ("When did the last people get out", |_, n| {
        n.is("EIGHT") && !n.is("LASTCART")
    }),
    // What the picture shows, and where.
    ("Venn stands on its head", |_, n| {
        at(n, "SHORE") && !n.is("R_HOME")
    }),
    ("From up here", |_, n| at(n, "SLUICE") && !n.is("R_HOME")),
    ("black and flat", |_, n| at(n, "BELFRY") && !n.is("R_HOME")),
    ("The TARN stands open", |_, n| {
        at(n, "SHORE") && n.is("R_HOME")
    }),
    ("and it does not close", |_, n| {
        at(n, "SLUICE") && n.is("R_HOME")
    }),
    ("You can see all of it", |_, n| {
        at(n, "SHORE") && n.is("R_HOME")
    }),
    ("One small window, lit", |_, n| {
        at(n, "SHORE") && n.is("R_HOME")
    }),
    ("Every WINDOW in Venn is in the water", |_, n| {
        at(n, "SHORE") && !n.is("R_HOME")
    }),
    ("Only the moon now. You saw", |_, n| {
        n.is("LAMP") && at(n, "SHORE") && !n.is("R_HOME")
    }),
    ("Only the moon, for now", |_, n| {
        !n.is("LAMP") && at(n, "SHORE") && !n.is("R_HOME")
    }),
    ("You can see the BELFRY from here", |_, n| at(n, "HALL")),
    ("The WINDOW of the hut", |_, n| at(n, "SLUICE")),
    ("The WINDOW faces the BELFRY", |_, n| at(n, "HALL")),
    ("Steam on the inside", |_, n| at(n, "STOVE")),
    ("Two are lit, the HALL and", |_, n| at(n, "SQUARE")),
    ("Out in the middle of the TARN", |_, n| at(n, "SLUICE")),
    ("It has not changed", |_, n| {
        at(n, "SLUICE") && n.is("EIGHT")
    }),
    ("You put a hand in the TARN", |_, n| at(n, "SHORE")),
    // Who is in the room.
    ("With you here:", |_, n| !n.people_here().is_empty()),
    ("Nobody else is here", |_, n| n.people_here().is_empty()),
    ("Ink on one cuff", |_, n| with(n, M)),
    ("An apron, big hands", |_, n| with(n, O)),
    ("Oilskin and chain grease", |_, n| with(n, S)),
    ("Hands like old rope", |_, n| with(n, E)),
    ("somebody is on your stairs", |_, n| {
        with(n, E) && at(n, "BELFRY")
    }),
    ("EDDA has stopped breathing", |_, n| {
        with(n, E) && at(n, "BELFRY") && n.is("RANGHOME")
    }),
    ("your arms say no", |_, n| !can_ring(n) && at(n, "BELFRY")),
    // What is known of the girl, before and after she has a name.
    ("There was a girl", |_, n| !n.is("TRUENAME")),
    ("A girl rang", |_, n| !n.is("TRUENAME")),
    ("ILSA lifted me", |_, n| n.is("TRUENAME")),
    ("tonight somebody rang it back", |_, n| n.is("RANGHOME")),
    ("nobody rings it back", |_, n| !n.is("RANGHOME")),
    ("The GATE was opened at nine", |_, n| !n.is("EARLY")),
    ("her hut is empty", |_, n| !home(n, S)),
    (
        "She comes for soup at nine and leaves her hut open. She",
        |_, n| n.turn() < 12 && home(n, S),
    ),
    // Two things laid side by side: a nudge is for what is not known yet.
    ("You know whose hands", |_, n| n.is("HANDS")),
    ("Read them both, and then", |_, n| {
        !(n.is("EIGHT") && n.is("NINE"))
    }),
    ("Get the hour from both", |_, n| {
        !(n.is("EIGHT") && n.is("LASTCART"))
    }),
    ("Eight shows through the nine", |_, n| n.is("EARLY")),
    ("But that shelf is bare", |_, n| n.is("NOMINUTES")),
    ("Hold the page to the lamp in the HALL", |_, n| {
        n.is("NINE") && !n.is("EARLY") && !n.is("NOMINUTES")
    }),
    ("Read the MINUTES first", |_, n| {
        !n.is("NINE") && !n.is("NOMINUTES")
    }),
    ("LOOK at the one in the STOVE", |_, n| !n.is("LASTCART")),
    ("LOOK closely at each", |_, n| {
        !(n.is("INITIALS") && n.is("SCRAPE"))
    }),
    ("you know whose it is", |_, n| n.is("TRUENAME")),
    ("you know her NAME", |_, n| n.is("TRUENAME")),
    ("What does the LOG say of the BELL", |_, n| !n.is("EIGHT")),
    ("Somebody wrote that it had", |_, n| n.is("NINE")),
    ("What do the MINUTES say of the BELL", |_, n| !n.is("NINE")),
    ("EDDA ties it every year", |_, n| n.is("HANDS")),
    ("Find out who ties it", |_, n| {
        !n.is("HANDS") && !n.is("TRUENAME")
    }),
    ("If that LIGHT is hers", |_, n| n.is("TRUENAME")),
    ("Somebody lit that lamp", |_, n| n.is("LAMP")),
    ("If there is a LIGHT", |_, n| !n.is("LAMP")),
    ("There is a lamp under the water where", |_, n| {
        n.is("LAMP") && !n.is("TWOBELLS")
    }),
    ("What rings at the hour is not", |_, n| !n.is("LAMP")),
    ("Look for the scraped line", |_, n| {
        !(n.is("SCRAPE") && n.is("NINE"))
    }),
    // The notebook's question, asked once. What it answers the next time is
    // tried out in `FOLLOW`.
    ("Midnight, and it is still ringing", |_, n| {
        (MIDNIGHT..LAST).contains(&n.turn())
    }),
    ("The other BELL answered you", |_, n| n.is("R_HOME")),
    ("What if somebody rang it from", |_, n| {
        can_ring(n) && n.is("K_HOME") && !n.is("RANGHOME")
    }),
    ("You know three and one", |_, n| {
        can_ring(n) && n.is("K_HOME") && !n.is("RANGHOME")
    }),
    ("Two letters on a STONE", |_, n| n.is("INITIALS")),
    ("The STONE and the gap are one person", |_, n| {
        n.is("THELINE")
    }),
    ("This night is spent", |_, n| {
        n.turn() + 1 >= LAST && !at(n, "HALL")
    }),
    ("There is not much night left", |_, n| {
        n.turn() >= 44 && n.is("TRUENAME")
    }),
    ("Two books, two hours", |_, n| {
        n.is("EIGHT") && n.is("NINE") && !n.is("EARLY")
    }),
    ("What would show it", |_, n| n.is("NINE") && !n.is("EARLY")),
    ("Supper is on", |_, n| {
        n.is("R_SOUP") && n.where_is(S) == place("STOVE")
    }),
    ("It is past nine", |_, n| {
        n.turn() > 12 && n.where_is(S) != place("SLUICE")
    }),
    ("What would get her out of the way", |_, n| {
        can_ring(n) && !n.is("EIGHT")
    }),
    ("One book is gone", |_, n| n.is("NOMINUTES")),
    ("Two books have the HOUR in them", |_, n| !n.is("NOMINUTES")),
    ("The MINUTES are open when MAREN is out", |_, n| {
        !n.is("NOMINUTES")
    }),
    ("Eight in the LOG. What does", |_, n| {
        n.is("EIGHT") && n.is("LASTCART")
    }),
    ("It is all on paper. Would", |_, n| !n.is("WITNESS")),
    ("You have a NAME, a reason and a witness", |_, n| {
        n.is("TRUENAME") && n.is("EARLY") && n.is("WITNESS") && n.is("LAMP") && n.is("ALOUD")
    }),
    ("in the SLUICE now, while SABLE", |_, n| {
        n.where_is(S) == place("STOVE")
    }),
    ("WRITE what you can", |_, n| !n.is("TRUENAME")),
    // The endings, read where the player stands when the book closes.
    ("The last stroke, and nothing", |_, n| {
        n.ending == 1 && n.turn() >= LAST
    }),
    ("You write NOBODY", |_, n| n.ending == 2 && at(n, "HALL")),
    ("You write the NAME of someone", |_, n| {
        n.ending == 3 && at(n, "HALL")
    }),
    ("ORIN says it had not.|The record", |_, n| {
        n.is("SAYSRANG") && n.is("SAYSSTOP")
    }),
    ("You write BOTH", |_, n| {
        n.ending == 4 && at(n, "HALL") && n.is("SAYSRANG") && n.is("SAYSSTOP")
    }),
    ("You write ILSA VANE", |_, n| {
        n.ending == 5 && at(n, "HALL") && n.is("TRUENAME")
    }),
    ("You write it all", |_, n| {
        at(n, "HALL") && super::search::NEEDS.iter().all(|f| n.is(f)) && n.is("WITNESS")
    }),
    ("By noon there is a STREET", |_, n| n.ending == 6),
    ("Before it is light SABLE puts", |_, n| n.ending == 6),
    ("and nobody follows her", |_, n| {
        n.ending == 6 && !n.is("MENDED")
    }),
    ("and then beside her", |_, n| {
        n.ending == 6 && n.is("MENDED")
    }),
    ("ORIN stands on the baker", |_, n| {
        n.ending == 6 && n.is("GIRL") && n.is("TRUENAME")
    }),
    ("hangs with its back to the room", |_, n| {
        n.ending == 6 && n.is("LASTCART") && n.is("RINGER")
    }),
    ("SABLE has carried her LOG", |_, n| {
        n.ending == 6 && n.is("ORDERED")
    }),
    ("is still burning at the pale STONE", |_, n| {
        n.ending == 6 && n.is("LITSTONE")
    }),
    ("the first BELL is still hung", |_, n| n.ending == 6),
    ("EDDA holds out the ROPE", |_, n| n.ending == 6),
    ("She tells her yes", |_, n| n.ending == 6),
    ("EDDA tells her yes", |_, n| n.ending == 6),
    // Promises that the rules keep, or plain speech.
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

/// What the narrator can mention that may be otherwise at another time: a
/// place, the clock, who is present, and what the picture shows. Every line of
/// the narrator, the endings too, that mentions one is in `CLAIMS` or has been
/// read and found true at any time, and is in `STANDING`.
const MENTIONS: [(&str, &[&str]); 4] = [
    (
        "a place",
        &[
            "square", "hall", "belfry", "stove", "shore", "yard", "sluice", "stairs", "hut",
            "tower", "room", "chair", "shelf",
        ],
    ),
    (
        "the time",
        &[
            "night",
            "tonight",
            "midnight",
            "hour",
            "supper",
            "morning",
            "nine",
            "eight",
            "now",
            "clock",
            "last stroke",
            "minutes",
            "still",
            "yet",
            "spring",
            "dawn",
            "noon",
        ],
    ),
    (
        "who is there",
        &[
            "maren",
            "orin",
            "sable",
            "edda",
            "she",
            "he",
            "they",
            "somebody",
            "nobody",
            "people",
            "everybody",
        ],
    ),
    (
        "the picture",
        &[
            "tarn", "water", "light", "lit", "lamp", "moon", "window", "candle", "burns", "roofs",
            "boat", "open", "closed",
        ],
    ),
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

/// Read by the narrator, mentions one of those, and is true whenever its row
/// can be shown: painted words, buildings, and what happened thirty years ago.
#[rustfmt::skip]
const STANDING: &[&str] = &[
    "one yellow dot, far behind the CART", "It holds EDDA's BOAT", "LAST NIGHT THE BELL RANG FOR, and", "The BELL hangs in the BELFRY", "The STOVE, inn and kitchen", "HALL on the left, STOVE on the right", "In MAREN's drawer",
    "One good lamp, trimmed", "THREE SLOW, THE CALL", "GIVEN BY THE COUNCIL", "the kind that holds a BOAT", "The BELFRY. One BELL, one ROPE", "THE LAST CART, NINE O'CLOCK",
    "The clock runs five minutes fast", "The STOVE. A fire, a bench", "The road walks down into the TARN", "Thirty stubs of CANDLE", "Nine tons of oak", "A mooring hitch, high in the tower",
    "You look for her where people look", "They look at the paper round it", "They know whose KEY it is", "MAREN's wax over EDDA's KNOT", "Somebody's wax over somebody's KNOT",
    "Nine in the MINUTES, over another word", "For an HOUR they climbed", "the belfry lamp was still lit", "nobody will say who is missing", "So somebody stayed to ring",
    "a lamp burning beside it under the water", "They do not want it", "Where would they paint them", "It says what the BELL can do", "That is where names are kept", "EDDA knows. Her home is the SHORE", "It will stand without the HOUR",
    "People talk about the SHORE, and about", "Everybody in the YARD has a NAME", "It is the one with no NAME on it", "THINK of the LOG and the MINUTES",
    "RING three and one in the BELFRY", "hold the page to the LIGHT: LOOK", "RING supper, two and two, in the BELFRY", "Even SABLE has to eat", "Her hut at the SLUICE is empty at supper",
    "When did the last people get out", "There is a time on it", "THINK of the LOG and the PICTURE", "ASK MAREN or SABLE about the HOUR, or", "Go to the HALL and WRITE", "The TARN is open. Go down",
    "The record is written in the HALL", "Two accounts of what?", "SABLE comes to the HALL after eleven", "Who keeps the names", "SABLE shows the LOG to people she knows", "THINK of the STONE and the REGISTER", "Be on the SHORE when the clock strikes",
];

/// Outside the walk: pages out of the story, read by hand.
const BY_HAND: &[&str] = &[
    "LOST",
    "OLDER",
    "CARE",
    "REAL",
    "SORRY",
    "THANKS",
    "LOVE",
    "JOKE",
    "CUT",
    "QUIET",
    "YES",
    "SAVED",
    "BYE",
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
    "WRITE_ONE",
    "WHERE",
    "GAMEHELP",
    "EMPTY",
    "UNKNOWN",
    "MEAN",
    "CLOCK",
    "KEPT",
    "FILLED",
    "MISS_STAIRS",
    "MISS_BACK",
    "MISS_CANDLE",
    "MISS_BOAT",
    "MISS_LAMP",
    "MISS_PLUMS",
    "MISS_ALOUD",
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
        &[
            &["an hour early"],
            &["eight", "nine", "an hour"],
            &["eight? they told me nine"],
        ],
    ),
    ("HANDS", &[&["maren", "edda ties"], &["m:", "edda ties"]]),
    ("CONFESS", &[&["m:", "i held the lamp"]]),
    ("SAYSRANG", &[&["o:", "still ringing"]]),
    ("SAYSSTOP", &[&["m:", "bell had stopped"]]),
    ("ORDERED", &[&["s:", "eight", "order"]]),
    ("NOTSTOP", &[&["s:", "had not stopped"]]),
    (
        "ALOUD",
        &[
            &["not only to you"],
            &["other people listening"],
            &["in front of people"],
            &["it is said"],
            &["they have all heard it"],
        ],
    ),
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
        && a.act != story::ACT_ONCE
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
        ensure(met, || format!("{n} is never mentioned"))?;
    }
    for t in all {
        ensure(
            !t.contains("  ") && !t.contains(" |") && !t.contains("| "),
            || format!("loose spaces: {t}"),
        )?;
    }
    Ok(())
}

/// A line that seats the player somewhere: the place has to be the real one.
fn seated(text: &str, n: &Night) -> bool {
    [
        "You sit in the ",
        "You sit at the ",
        "You stand in the ",
        "You stand on the ",
        "You are in the ",
        "You are on the ",
    ]
    .iter()
    .flat_map(|p| text.match_indices(p).map(|(i, _)| &text[i + p.len()..]))
    .all(|rest| {
        story::PLACES
            .iter()
            .position(|p| rest.starts_with(p))
            .is_none_or(|p| p == usize::from(n.place()))
    })
}

/// Pairs of clues that a person or a page puts side by side: both are named in
/// one page, or one is asked about and the answer names the other. Somebody who
/// takes the hint will THINK of the two.
pub fn pairs(c: &Case) -> Vec<(u8, u8)> {
    let clues = |text: &str| -> Vec<u8> {
        text.split(|c: char| !c.is_ascii_uppercase())
            .filter(|w| NOUNS.contains(w) && story::class(w) & 2 != 0)
            .map(noun)
            .collect()
    };
    let mut out = std::collections::BTreeSet::new();
    let said = c
        .rules
        .iter()
        .filter(|r| r.verb != verb("THINK"))
        .map(|r| (r.text, [r.a, r.b]))
        .chain(c.lines.iter().map(|l| (l.1, [0, 0])));
    for (text, topic) in said {
        let topic: Vec<u8> = topic
            .into_iter()
            .filter(|n| *n != 0 && *n != 255 && story::class(NOUNS[usize::from(*n) - 1]) & 2 != 0)
            .collect();
        for page in text.split('|') {
            let named = clues(page);
            for a in named.iter().chain(&topic) {
                for b in named.iter().filter(|b| *b != a) {
                    out.insert((*a.min(b), *a.max(b)));
                }
            }
        }
    }
    out.into_iter().collect()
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
            c.lines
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
            && !FOLLOW.iter().any(|k| t.contains(k.0))
        {
            wrong.push(format!(
                "\"{w}\" ties this line to a place or a moment, and no claim tests it: {t}"
            ));
        }
    }
    for t in &texts {
        let known =
            CLAIMS.iter().any(|k| t.contains(k.0)) || STANDING.iter().any(|k| t.contains(k));
        if !t.starts_with("N:") || known {
            continue;
        }
        let body: String = t[2..]
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_lowercase() { c } else { ' ' })
            .collect();
        let body = format!(
            " {} ",
            body.split_whitespace().collect::<Vec<_>>().join(" ")
        );
        if let Some((what, w)) = MENTIONS.iter().find_map(|m| {
            m.1.iter()
                .find(|w| body.contains(&format!(" {w} ")))
                .map(|w| (m.0, w))
        }) {
            wrong.push(format!(
                "this line mentions {what} (\"{w}\"), and nothing tests it: {t}"
            ));
        }
    }
    // Whatever tells the player to ring is tried out, and so is every plain
    // answer of the notebook.
    for r in &c.rules {
        let rings = r.text[2..]
            .split(|c: char| !c.is_ascii_uppercase())
            .any(|w| w == "RING")
            || r.text.contains("ing supper")
            || r.text.contains("supper is rung");
        let hint = r.verb == verb("NUDGE") && r.act != story::ACT_ONCE;
        let help = r.verb == verb("HELP") || r.text.contains("If you mean it, RING");
        let over = r.text.contains("This night is spent");
        if (rings && !help || hint && !over) && !FOLLOW.iter().any(|k| r.text.contains(k.0)) {
            wrong.push(format!("nobody has tried to follow: {}", r.text));
        }
    }
    for (phrase, _, _) in FOLLOW {
        if !texts.iter().any(|t| t.contains(phrase)) {
            wrong.push(format!("no line sends anybody to do this: {phrase}"));
        }
    }
    // Whoever is told to ask about a thing finds its word in the list, because
    // a word is learned from the page that names it.
    for t in &texts {
        let Some(i) = t.find("about it") else {
            continue;
        };
        let Some(who) = story::PEOPLE
            .iter()
            .position(|p| t[..i].ends_with(&format!("ASK {p} ")))
        else {
            continue;
        };
        let named = NOUNS.iter().enumerate().any(|(k, n)| {
            story::class(n) & 1 != 0
                && *n != story::PEOPLE[who]
                && c.topics[who][k + 1]
                && t.split(|c: char| !c.is_ascii_uppercase()).any(|w| w == *n)
        });
        if !named {
            wrong.push(format!("this line does not say what to ask about: {t}"));
        }
    }
    // A pair somebody points to has an answer of its own, whatever is known.
    for (a, b) in pairs(c) {
        let own = c.rules.iter().any(|r| {
            r.verb == verb("THINK")
                && ((r.a, r.b) == (a, b) || (r.a, r.b) == (b, a))
                && (r.need, r.not, r.trust, r.at, r.from, r.until) == ([0; 3], [0; 3], 0, 0, 0, 255)
        });
        if !own {
            wrong.push(format!(
                "somebody points to {} and {}, and THINK has nothing of its own to say",
                NOUNS[usize::from(a) - 1],
                NOUNS[usize::from(b) - 1]
            ));
        }
    }
    for phrase in STANDING {
        if !texts.iter().any(|t| t.contains(phrase)) {
            wrong.push(format!("no line says any more: {phrase}"));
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
    /// Hints that were followed on the spot.
    pub followed: usize,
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
    if before && dice.roll(2) == 0 {
        n = n.carved();
    }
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
                    if s.text.contains("EDDA ties")
                        && !was.is("HANDS")
                        && !(was.is("BOATKNOT") && was.is("HALLWAX"))
                    {
                        return bad("nothing seen says whose wax or whose knot");
                    }
                }
            }
            for (phrase, steps, want) in FOLLOW {
                if s.text.contains(phrase) && n.ending == 0 && !want.is_empty() {
                    tally.followed += 1;
                    let mut m = n.clone();
                    let did = super::search::follow(c, &mut m, steps)
                        .into_iter()
                        .map(name)
                        .collect::<Vec<_>>();
                    let done = match *want {
                        "=" => m.ending > 1,
                        want => m.is(want) && !n.is(want),
                    };
                    if !done {
                        return bad(&format!(
                            "following this brings nothing, after {}",
                            did.join(", ")
                        ));
                    }
                }
            }
            if !seated(s.text, &s.at) {
                return bad("the player is not there");
            }
            if s.text.contains("is on your stairs") && was.here(E) {
                return bad("she was in the room before the rope was pulled");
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
            for s in n.close(c) {
                if !seated(s.text, &n) {
                    return Err(format!(
                        "the ending is in another place than the player, who is in {}: {}",
                        story::PLACES[usize::from(n.place())],
                        s.text
                    ));
                }
                for (k, (phrase, test)) in CLAIMS.iter().enumerate() {
                    if s.text.contains(phrase) {
                        tally.claims += 1;
                        tally.claimed.insert(k);
                        if !test(c, &n) {
                            return Err(format!(
                                "not true at the end: \"{phrase}\"\n  line: {}\n  in {}\n  route: {}",
                                s.text,
                                story::PLACES[usize::from(n.place())],
                                route.join(", ")
                            ));
                        }
                    }
                }
            }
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
        sum.followed += p.followed;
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
        fn(&mut Vec<story::Rule>, &mut Vec<story::Habit>, &mut Vec<(&'static str, &'static str)>),
    );
    fn row<'a>(r: &'a mut [story::Rule], text: &str) -> &'a mut story::Rule {
        r.iter_mut()
            .find(|r| r.text.contains(text))
            .unwrap_or_else(|| panic!("no row says {text}"))
    }
    fn say(l: &mut [(&'static str, &'static str)], name: &str, text: &'static str) {
        for l in l.iter_mut().filter(|l| l.0 == name) {
            l.1 = text;
        }
    }
    let faults: &[Fault] = &[
        (
            "a speaker sends you to the place you are both in",
            |r, _, _| row(r, "Stay here until").at = 0,
        ),
        ("a hint outlives the hour", |r, _, _| {
            row(r, "Be on the SHORE when the hour strikes. That is all").until = 255
        }),
        ("a note says what was not said", |r, _, _| {
            row(r, "Then that is who he meant").set = [flag("ORDERED"), 0]
        }),
        ("a deduction comes before its evidence", |r, _, _| {
            row(r, "MAREN lends, EDDA ties").need = [flag("SAWKNOT"), 0, 0]
        }),
        ("somebody forgets that you have met", |r, _, _| {
            row(r, "You again.").not = [0; 3]
        }),
        ("the wax is back on the rope", |r, _, _| {
            row(r, "The wax comes away").set = [flag("HAVESEAL"), 0]
        }),
        (
            "people speak as if the call had not been rung",
            |r, _, _| {
                let x = row(r, "Who calls a meeting");
                (x.at, x.need) = (0, [0; 3]);
            },
        ),
        ("the picture is watched by nobody", |r, _, _| {
            row(r, "ORIN is not here to mind, so you turn").need = [flag("LASTCART"), 0, 0]
        }),
        (
            "the notebook sends you to ring with no arms left",
            |r, _, _| {
                row(r, "RING three and one in the BELFRY. Somebody").not =
                    [flag("TRUENAME"), flag("RANGHOME"), 0]
            },
        ),
        ("the notebook asks for a ring that was rung", |r, _, _| {
            row(r, "RING three and one in the BELFRY. Somebody").not =
                [flag("TRUENAME"), flag("SPENT"), 0]
        }),
        ("somebody asks for a ring too late to help", |r, _, _| {
            row(r, "She has had her soup. Ring supper").until = 255
        }),
        ("somebody asks for a ring that was rung", |r, _, _| {
            r.retain(|r| !r.text.contains("tonight somebody rang it back"))
        }),
        ("a pair that a page points to has no answer", |r, _, _| {
            r.retain(|r| !r.text.contains("Read the MINUTES first"))
        }),
        ("the lake is open and the text says it is not", |r, _, _| {
            r.retain(|r| !r.text.contains("The TARN stands open"))
        }),
        ("Orin forgets a name he has just said", |r, _, _| {
            r.retain(|r| !r.text.contains("ILSA lifted me"))
        }),
        ("somebody is on the stairs and in the room", |_, _, l| {
            let other = l.iter().find(|l| l.0 == "RANG3").map_or("", |l| l.1);
            say(l, "RANG3_HERE", other);
        }),
        ("the ending seats you in another place", |_, _, l| {
            say(
                l,
                "END1",
                "N:The last stroke, and nothing is written. You sit in the SQUARE in the morning.",
            )
        }),
        ("the room is empty and has people in it", |_, _, l| {
            say(l, "ALONE", "N:With you here:^")
        }),
        ("Sable stays in the hut when supper is rung", |_, h, _| {
            h.retain(|h| h.need != flag("R_SOUP") || h.who != 2)
        }),
        (
            "a page sends you to ask about a thing it does not name",
            |r, _, _| {
                row(r, "That CANDLE is being kept").text =
                    "N:It is being kept for somebody. ASK ORIN about it."
            },
        ),
        ("a list offers a word with no answer", |r, _, _| {
            row(r, "I work in chain").need = [flag("SAWKNOT"), 0, 0]
        }),
    ];
    for (what, break_it) in faults {
        let (mut rules, mut habits, mut lines) = (story::rules(), story::habits(), LINES.to_vec());
        break_it(&mut rules, &mut habits, &mut lines);
        let c = Case::with(rules, habits, lines);
        // Only the lines that are gone may be missed by the first look.
        if lint(&c).is_ok() && play(&c, &routes, 40_000, 1).is_ok() {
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
    println!(
        "  {} hints were followed on the spot, and each brought something new",
        t.followed
    );
    for l in unseen(&c, &t) {
        println!("  never seen: {l}");
    }
    let told: Vec<String> = pairs(&c)
        .iter()
        .map(|(a, b)| {
            format!(
                "{}+{}",
                NOUNS[usize::from(*a) - 1],
                NOUNS[usize::from(*b) - 1]
            )
        })
        .collect();
    println!(
        "  {} pairs of clues are pointed to, and THINK answers each: {}",
        told.len(),
        told.join(" ")
    );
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
