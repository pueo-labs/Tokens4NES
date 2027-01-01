//! The case of the scraped line: every word, rule and habit in Venn.
//!
//! All of this is authored. Townsfolk act from the `HABITS` rows through a
//! small tool catalog on the cartridge. Nothing here is a learned model.

/// Nouns. The index plus one is the noun id and its "known" flag.
pub const NOUNS: [&str; 36] = [
    "MAREN", "ORIN", "SABLE", "EDDA", "ILSA", "SQUARE", "HALL", "BELFRY", "STOVE", "SHORE", "YARD", "SLUICE",
    "STREET", "BELL", "REGISTER", "NAME", "SEAL", "ROPE", "KNOT", "STONE", "CANDLE", "PICTURE", "CART", "GATE",
    "LOG", "MINUTES", "FLOOD", "LIGHT", "HOUR", "KEY", "BOAT", "SIGN", "COUNCIL", "TARN", "NOBODY", "BOTH",
];

pub const PEOPLE: [&str; 4] = ["MAREN", "ORIN", "SABLE", "EDDA"];
pub const PLACES: [&str; 7] = ["SQUARE", "HALL", "BELFRY", "STOVE", "SHORE", "YARD", "SLUICE"];

/// Facts, after the noun flags. Each has the line shown in the notebook.
pub const FACTS: [(&str, &str); 22] = [
    ("SCRAPE", "A line scraped from page 4."),
    ("HAVESEAL", "I have the green wax SEAL."),
    ("SAWKNOT", "A mooring KNOT on the ROPE."),
    ("INITIALS", "The STONE says only I V."),
    ("LASTCART", "Last CART left at nine, lit."),
    ("EIGHT", "The LOG: GATE open at eight."),
    ("NINE", "The MINUTES: GATE at nine."),
    ("LAMP", "A LIGHT burns in the TARN."),
    ("TRUENAME", "Her NAME was ILSA VANE."),
    ("RINGER", "Somebody stayed to ring."),
    ("EARLY", "GATE opened an HOUR early."),
    ("HANDS", "EDDA ties. MAREN lends wax."),
    ("CONFESS", "MAREN held the lamp for it."),
    ("SAYSRANG", "ORIN: it rang past the GATE."),
    ("SAYSSTOP", "MAREN: it stopped before."),
    ("ORDERED", "SABLE: COUNCIL said eight."),
    ("HAVEKEY", "I have the cabinet KEY."),
    ("HAVECANDLE", "I have a CANDLE."),
    ("PARDON", "EDDA never hated MAREN."),
    ("TWOBELLS", "The BELL above is the newer."),
    ("THELINE", "The scraped line fits I V."),
    ("GIRL", "A girl put ORIN on the CART."),
];
/// World flags with no notebook line.
pub const WORLD: [&str; 12] = [
    "SEALGONE", "NOMINUTES", "LITSTONE", "RUNG", "ACCUSED", "SHOWNSEAL", "GAVECANDLE", "LATE", "SAWLIGHT", "BEFORE", "ENDED", "SUPPER",
];

/// Noun id from its word.
pub fn noun(w: &str) -> u8 {
    NOUNS.iter().position(|n| *n == w).map_or_else(|| panic!("noun {w}"), |i| i as u8 + 1)
}
pub const FIRST_FACT: usize = NOUNS.len() + 1;
pub const FIRST_WORLD: usize = FIRST_FACT + FACTS.len();
pub const FLAGS: usize = FIRST_WORLD + WORLD.len();

pub fn flag(w: &str) -> u8 {
    if w.is_empty() {
        return 0;
    }
    if let Some(i) = FACTS.iter().position(|f| f.0 == w) {
        return (FIRST_FACT + i) as u8;
    }
    if let Some(i) = WORLD.iter().position(|f| *f == w) {
        return (FIRST_WORLD + i) as u8;
    }
    noun(w)
}

pub const VERBS: [&str; 15] = [
    "LOOK", "ASK", "SHOW", "GO", "THINK", "NOTES", "GIVE", "TAKE", "WAIT", "WRITE", "RING", "HELP", "ACCUSE", "STOP", "PRAY",
];
pub fn verb(w: &str) -> u8 {
    VERBS.iter().position(|v| *v == w).map_or_else(|| panic!("verb {w}"), |i| i as u8 + 1)
}

/// Other words the parser takes, with the word they stand for. "." marks words
/// that are understood and skipped, "?" marks question words, which mean ASK.
pub const SYNONYMS: &[(&str, &str)] = &[
    ("EXAMINE", "LOOK"), ("SEE", "LOOK"), ("READ", "LOOK"), ("SEARCH", "LOOK"), ("INSPECT", "LOOK"), ("WATCH", "LOOK"), ("OPEN", "LOOK"),
    ("TALK", "ASK"), ("TELL", "ASK"), ("SPEAK", "ASK"), ("SAY", "ASK"), ("QUESTION", "ASK"), ("GREET", "ASK"), ("HELLO", "ASK"),
    ("PRESENT", "SHOW"), ("WALK", "GO"), ("VISIT", "GO"), ("LEAVE", "GO"), ("ENTER", "GO"), ("CLIMB", "GO"),
    ("LINK", "THINK"), ("JOIN", "THINK"), ("COMPARE", "THINK"), ("COMBINE", "THINK"), ("CONNECT", "THINK"),
    ("LOOKUP", "NOTES"), ("JOURNAL", "NOTES"), ("BAG", "NOTES"), ("NOTEBOOK", "NOTES"), ("INVENTORY", "NOTES"),
    ("OFFER", "GIVE"), ("RETURN", "GIVE"), ("GET", "TAKE"), ("PICK", "TAKE"), ("PULL", "TAKE"), ("UNTIE", "TAKE"),
    ("SLEEP", "WAIT"), ("REST", "WAIT"), ("LISTEN", "WAIT"), ("RECORD", "WRITE"), ("SIGNED", "WRITE"), ("ENTRY", "WRITE"), ("FILE", "WRITE"),
    ("TOLL", "RING"), ("HINT", "HELP"), ("BLAME", "ACCUSE"), ("LIAR", "ACCUSE"), ("HOLD", "STOP"), ("STAY", "STOP"), ("HALT", "STOP"),
    ("KNEEL", "PRAY"), ("SING", "PRAY"), ("SWIM", "PRAY"), ("DIVE", "PRAY"), ("DRINK", "PRAY"),
    ("REGISTRAR", "MAREN"), ("HOLT", "MAREN"), ("PELL", "ORIN"), ("KEEPER", "SABLE"), ("ROOK", "SABLE"), ("FERRY", "EDDA"), ("SISTER", "ILSA"),
    ("VANE", "ILSA"), ("TOWER", "BELFRY"), ("INN", "STOVE"), ("FIRE", "STOVE"), ("HEARTH", "STOVE"), ("BEACH", "SHORE"),
    ("GRAVES", "YARD"), ("GRAVEYARD", "YARD"), ("CHAPEL", "YARD"), ("DAM", "SLUICE"), ("LOWER", "STREET"), ("VENN", "STREET"), ("ROOFS", "STREET"),
    ("BELLS", "BELL"), ("TOLLS", "BELL"), ("PAGE", "REGISTER"), ("LINE", "REGISTER"), ("BLANK", "REGISTER"), ("SCRAPED", "REGISTER"), ("BOOK", "REGISTER"),
    ("NAMES", "NAME"), ("WHOSE", "NAME"), ("ERASED", "NAME"), ("WAX", "SEAL"), ("STAMP", "SEAL"), ("DRAWER", "SEAL"), ("CORD", "ROPE"),
    ("HITCH", "KNOT"), ("TIED", "KNOT"), ("TIE", "KNOT"), ("GRAVE", "STONE"), ("LETTERS", "STONE"), ("INITIALS", "STONE"),
    ("PAINTING", "PICTURE"), ("PHOTO", "PICTURE"), ("WAGON", "CART"), ("WHEEL", "GATE"), ("GATEBOOK", "LOG"), ("LEDGER", "LOG"),
    ("CABINET", "MINUTES"), ("ORDER", "MINUTES"), ("DROWNED", "FLOOD"), ("DROWN", "FLOOD"), ("LAMP", "LIGHT"), ("WINDOW", "LIGHT"), ("GLOW", "LIGHT"),
    ("TIME", "HOUR"), ("CLOCK", "HOUR"), ("EIGHT", "HOUR"), ("NINE", "HOUR"), ("EARLY", "HOUR"), ("BOARD", "SIGN"),
    ("LAKE", "TARN"), ("WATER", "TARN"), ("NONE", "NOBODY"), ("NOONE", "NOBODY"), ("TWO", "BOTH"), ("ACCOUNTS", "BOTH"),
    ("WHO", "?"), ("WHAT", "?"), ("WHY", "?"), ("WHEN", "?"), ("WHERE", "?"), ("HOW", "?"), ("DID", "?"), ("DO", "?"), ("WAS", "?"), ("IS", "?"),
    ("THE", "."), ("A", "."), ("AN", "."), ("AT", "."), ("TO", "."), ("ABOUT", "."), ("ON", "."), ("OF", "."), ("IN", "."), ("AND", "."), ("WITH", "."),
    ("FOR", "."), ("FROM", "."), ("MY", "."), ("YOUR", "."), ("HER", "."), ("HIS", "."), ("YOU", "."), ("I", "."), ("IT", "."), ("THAT", "."), ("THIS", "."),
    ("UP", "."), ("DOWN", "."), ("UNDER", "."), ("BELOW", "."), ("PLEASE", "."), ("BY", "."), ("ARE", "."), ("WERE", "."), ("HAD", "."), ("HAVE", "."),
    ("LIT", "LIGHT"), ("BURNS", "LIGHT"), ("OPENED", "GATE"), ("CUT", "STONE"), ("LOST", "FLOOD"), ("DIED", "FLOOD"), ("STOPPED", "BELL"), ("RANG", "BELL"), ("RUNG", "BELL"), ("WROTE", "MINUTES"), ("LAST", "."), ("NIGHT", "."), ("ME", "."), ("SHE", "."), ("HE", "."), ("THEY", "."),
];

/// Things worth a look in each place, in the order of `PLACES`.
pub const THINGS: [&[&str]; 7] = [
    &["SIGN", "BELL", "HALL", "STOVE"],
    &["REGISTER", "SEAL", "MINUTES", "BELL"],
    &["BELL", "ROPE", "KNOT", "SEAL", "TARN"],
    &["PICTURE", "CANDLE", "HOUR"],
    &["TARN", "BOAT", "STREET", "LIGHT"],
    &["STONE", "CANDLE", "GATE"],
    &["GATE", "LOG", "TARN", "SIGN"],
];

/// What a noun can be picked for: 1 topic, 2 clue, 4 place, 8 record.
pub fn class(w: &str) -> u8 {
    match w {
        "MAREN" | "ORIN" | "SABLE" | "EDDA" | "ILSA" => 9,
        "NOBODY" | "BOTH" => 8,
        "SQUARE" | "HALL" | "BELFRY" | "STOVE" | "SHORE" | "YARD" | "SLUICE" => 4,
        "REGISTER" | "SEAL" | "KNOT" | "STONE" | "PICTURE" | "LOG" | "MINUTES" | "LIGHT" | "BELL" | "NAME" => 3,
        _ => 1,
    }
}
/// Things you can carry, with the flag that says you do.
pub const ITEMS: [(&str, &str); 4] = [("SEAL", "HAVESEAL"), ("KEY", "HAVEKEY"), ("CANDLE", "HAVECANDLE"), ("NAME", "TRUENAME")];

/// Special steps a rule can ask the cartridge for.
pub const ACT_NONE: u8 = 0;
pub const ACT_ALARM: u8 = 1;
pub const ACT_SCORN: u8 = 2;
pub const ACT_RING: u8 = 3;
pub const ACT_HOLD: u8 = 4;
/// Hand the thing over: clears the first needed flag.
pub const ACT_GIVEN: u8 = 5;

pub struct Rule {
    pub verb: u8,
    /// Person for ASK, SHOW, GIVE, ACCUSE, STOP. Place for everything else.
    pub who: u8,
    pub a: u8,
    pub b: u8,
    pub need: [u8; 2],
    pub not: u8,
    pub trust: u8,
    pub set: [u8; 2],
    pub gain: i8,
    pub cost: u8,
    pub act: u8,
    pub text: &'static str,
}

fn place_or_person(w: &str) -> u8 {
    if w.is_empty() {
        return 0;
    }
    PEOPLE.iter().position(|p| *p == w).or_else(|| PLACES.iter().position(|p| *p == w)).map_or_else(|| panic!("who {w}"), |i| i as u8 + 1)
}

/// A compact row: "VERB WHO A B", "need need !not t3", "set set +1 c1 act".
pub fn r(head: &str, when: &str, then: &str, text: &'static str) -> Rule {
    let h: Vec<&str> = head.split(' ').collect();
    let n = |w: Option<&&str>| match w {
        None | Some(&"-") => 0,
        Some(&"*") => 255,
        Some(w) => noun(w),
    };
    let mut rule = Rule {
        verb: verb(h[0]),
        who: h.get(1).map_or(0, |w| if *w == "-" { 0 } else { place_or_person(w) }),
        a: n(h.get(2)),
        b: n(h.get(3)),
        need: [0; 2],
        not: 0,
        trust: 0,
        set: [0; 2],
        gain: 0,
        cost: 1,
        act: ACT_NONE,
        text,
    };
    let mut k = 0;
    for w in when.split_whitespace() {
        if let Some(f) = w.strip_prefix('!') {
            rule.not = flag(f);
        } else if let Some(t) = w.strip_prefix('t').and_then(|t| t.parse().ok()) {
            rule.trust = t;
        } else {
            rule.need[k] = flag(w);
            k += 1;
        }
    }
    let mut k = 0;
    for w in then.split_whitespace() {
        if let Some(c) = w.strip_prefix('c').and_then(|t| t.parse().ok()) {
            rule.cost = c;
        } else if w.starts_with(['+', '-']) {
            rule.gain = w.parse().unwrap_or_else(|_| panic!("gain {w}"));
        } else {
            match w {
                "alarm" => rule.act = ACT_ALARM,
                "scorn" => rule.act = ACT_SCORN,
                "ring" => rule.act = ACT_RING,
                "hold" => rule.act = ACT_HOLD,
                "given" => rule.act = ACT_GIVEN,
                _ => {
                    rule.set[k] = flag(w);
                    k += 1;
                }
            }
        }
    }
    rule
}

/// Speaker prefixes: M O S E are townsfolk, I is the voice below, N narrates.
/// Words in capitals that are nouns become known when the text is shown.
pub fn rules() -> Vec<Rule> {
    vec![
        // ---- LOOK ----
        r("LOOK SQUARE SIGN", "", "c0", "N:The Hall's public SIGN. LAST NIGHT THE BELL RANG FOR, and then bare board. They paint the NAME in when they have one."),
        r("LOOK SQUARE BELL", "", "c0", "N:The BELL hangs in the BELFRY over the roofs, quite still. Its ROPE runs down inside."),
        r("LOOK SQUARE HALL", "", "c0", "N:The HALL. A lamp in every window and one person awake. MAREN Holt keeps the REGISTER there."),
        r("LOOK SQUARE STOVE", "", "c0", "N:The STOVE. Inn, kitchen and gossip under one roof. ORIN Pell keeps it."),
        r("LOOK SQUARE -", "", "c0", "N:The SQUARE at Upper Venn. The HALL to the left, the STOVE to the right, and the BELFRY behind the public SIGN.|Below the town the road ends at the SHORE. Above it are the YARD and the SLUICE."),
        r("LOOK HALL REGISTER", "", "SCRAPE", "N:The REGISTER of Venn, page four, the winter of the FLOOD.|Between VALE and VARLEY one line has been scraped down to the fibre. Someone took their time. There was a NAME here."),
        r("LOOK HALL SEAL", "", "c0", "N:An unlocked drawer. A stick of green wax and the Hall's SEAL, a small bell. A finger of wax is missing, cut clean."),
        r("LOOK HALL MINUTES", "HAVEKEY !NOMINUTES", "NINE", "N:The KEY turns. The COUNCIL's MINUTES for that night.|GATE TO OPEN AT NINE, WHEN THE BELL STOPS. ALL REPORTED CLEAR. The word nine sits on top of another word."),
        r("LOOK HALL MINUTES", "NOMINUTES", "c0", "N:The cabinet stands open and one shelf is bare. The dust has a clean square in it the size of a book."),
        r("LOOK HALL MINUTES", "", "c0", "N:A cabinet marked COUNCIL, MINUTES. Locked. The KEY is on a ring at MAREN's belt."),
        r("LOOK HALL BELL", "", "c0", "N:From the window you can see the BELFRY. MAREN's chair is turned to face it."),
        r("LOOK HALL -", "", "c0", "N:Shelves of ledgers and one good lamp. The REGISTER lies open on the desk. Behind it, a cabinet of MINUTES.|When you are ready, you WRITE the record here."),
        r("LOOK BELFRY BELL", "", "TWOBELLS", "N:A fine BELL, and not an old one. Cast round the lip: GIVEN BY THE COUNCIL THE SPRING AFTER THE FLOOD.|So this is the second bell."),
        r("LOOK BELFRY ROPE", "!HAVESEAL SEALGONE", "c0", "N:A green smear on the ROPE where wax has been pulled away. The KNOT is still there. Someone came up here before you."),
        r("LOOK BELFRY ROPE", "HAVESEAL", "c0", "N:The ROPE, with a KNOT at the height of your chest."),
        r("LOOK BELFRY ROPE", "", "", "N:Something green is pressed into the ROPE above the KNOT. It is a wax SEAL, torn across. You could TAKE it."),
        r("LOOK BELFRY KNOT", "", "SAWKNOT", "N:Not a ringer's KNOT. It is a mooring hitch, the kind that holds a BOAT, tied wet and pulled tight by someone who has done it all their life."),
        r("LOOK BELFRY SEAL", "HAVESEAL", "c0", "N:Green wax, stamped with a small bell. The HALL uses it. The tear is fresh."),
        r("LOOK BELFRY SEAL", "SEALGONE", "c0", "N:Only a smear is left."),
        r("LOOK BELFRY SEAL", "", "c0", "N:Green wax with a small bell stamped in it, pressed over the KNOT. You could TAKE it."),
        r("LOOK BELFRY TARN", "", "c0", "N:Through the arch, the whole TARN, black and flat. From here it looks like a field someone forgot to plough."),
        r("LOOK BELFRY -", "", "c0", "N:The BELFRY. One BELL, one ROPE, two arches full of night. The floor is dry except for a line of wet footprints."),
        r("LOOK STOVE PICTURE", "", "LASTCART", "N:A painted board: THE LAST CART, NINE O'CLOCK. Children, a mule, a CART on the hill road.|Far behind them is the old belfry, and in its window the painter put one dot of yellow. A LIGHT."),
        r("LOOK STOVE CANDLE", "HAVECANDLE", "c0", "N:The shelf is bare now."),
        r("LOOK STOVE CANDLE", "", "c0", "N:One white CANDLE on the shelf, wrapped in paper, kept for somebody."),
        r("LOOK STOVE HOUR", "", "c0", "N:The clock over the STOVE is five minutes fast, so that people go home."),
        r("LOOK STOVE -", "", "c0", "N:The STOVE. Firelight, one long bench, a smell of onions. A PICTURE hangs by the chimney. There is a CANDLE on the shelf."),
        r("LOOK SHORE TARN", "", "c0", "N:The TARN. Venn stands on its head in it, every window. On a still night it is hard to say which town is the copy."),
        r("LOOK SHORE BOAT", "", "SAWKNOT", "N:EDDA's BOAT, black and narrow. It is moored with a hitch you would know again anywhere. The same KNOT as the BELFRY ROPE."),
        r("LOOK SHORE STREET", "", "c0", "N:The roofs of Lower Venn are down there. People here say the lower STREET, as if it were only a walk away."),
        r("LOOK SHORE LIGHT", "LAMP", "c0", "N:Only the moon now. You saw what you saw."),
        r("LOOK SHORE LIGHT", "", "c0", "N:Nothing but the moon. It is not the hour yet."),
        r("LOOK SHORE -", "", "c0", "N:The SHORE. The road walks down into the TARN and does not come back up. A BOAT knocks against its post."),
        r("LOOK YARD STONE", "BEFORE", "INITIALS", "N:A pale STONE. Low down under the moss, two letters cut in a hurry: I V.|Above them is a newer line. You do not remember cutting it. It reads:^"),
        r("LOOK YARD STONE", "", "INITIALS", "N:The only STONE with no NAME on it. Low down, under the moss, two letters cut by someone in a hurry: I V."),
        r("LOOK YARD CANDLE", "LITSTONE", "c0", "N:A new CANDLE burns at the foot of the pale STONE. It was not there before."),
        r("LOOK YARD CANDLE", "", "c0", "N:Thirty stubs of CANDLE in a neat row. One for each year."),
        r("LOOK YARD GATE", "", "c0", "N:The yard gate. It does not creak. Someone oils it."),
        r("LOOK YARD -", "", "c0", "N:The YARD. Slate for the COUNCIL, oak for everyone else, and one pale STONE standing apart by the wall."),
        r("LOOK SLUICE GATE", "", "c0", "N:The GATE. Nine tons of oak with the whole TARN leaning on it. Since the FLOOD it has only ever been opened a hand's width."),
        r("LOOK SLUICE LOG", "EIGHT", "c0", "N:The gate LOG. Eight o'clock. It has not changed."),
        r("LOOK SLUICE LOG", "SUPPER", "EIGHT", "N:SABLE is at her supper. The gate LOG is on the sill, open, as if it had been left for someone.|GATE OPENED, EIGHT O'CLOCK, BY ORDER. BELL STILL RINGING."),
        r("LOOK SLUICE LOG", "", "c0", "N:The gate LOG is in the hut window. SABLE puts her hand flat on the cover. Not unkindly."),
        r("LOOK SLUICE TARN", "", "c0", "N:From up here the TARN is one long held breath."),
        r("LOOK SLUICE SIGN", "", "c0", "N:A gauge board. One mark near the top is cut deeper than the rest, with a date. The FLOOD."),
        r("LOOK SLUICE -", "", "c0", "N:The SLUICE. Water combs itself white through the GATE. There is a hut with a lamp, and a LOG on the sill."),
        r("LOOK - ILSA", "TRUENAME", "c0", "N:You look for her where people look. Then you look at the water."),
        // ---- TAKE ----
        r("TAKE BELFRY SEAL", "!HAVESEAL SEALGONE", "c0", "N:It is gone. Someone took it first."),
        r("TAKE BELFRY SEAL", "HAVESEAL", "c0", "N:You have it already."),
        r("TAKE BELFRY SEAL", "", "HAVESEAL", "N:The wax comes away in your hand, cold and whole but for the tear. You have the SEAL."),
        r("TAKE BELFRY ROPE", "", "c0", "N:You put your hand on the ROPE and then think about what it does. If you mean it, RING."),
        r("TAKE BELFRY KNOT", "", "SAWKNOT", "N:You try the KNOT. It was tied by a better hand than yours. A mooring hitch."),
        r("TAKE STOVE CANDLE", "HAVECANDLE", "c0", "N:You have it already."),
        r("TAKE STOVE CANDLE", "", "c0", "N:It is wrapped and waiting for somebody. ASK ORIN for it."),
        r("TAKE YARD CANDLE", "", "c0", "N:No. Not from here."),
        r("TAKE HALL REGISTER", "", "c0", "N:It weighs as much as the town. You came to add to it, not to carry it."),
        r("TAKE HALL SEAL", "", "c0", "N:You have no business with a whole stick of it."),
        r("TAKE SHORE BOAT", "", "c0", "N:It is the only thing here that would come back without you."),
        r("TAKE - *", "", "c0", "N:That stays where it is."),
        r("TAKE - -", "", "c0", "N:TAKE what? Name it."),
        // ---- MAREN ----
        r("ASK MAREN ILSA", "TRUENAME", "CONFESS +2", "M:ILSA VANE.|I was nineteen. I held the lamp while my father scraped her out. I have read that blank every day since.|WRITE it. I will not stop you."),
        r("ASK MAREN ILSA", "", "alarm -1 c0", "M:Who said that NAME to you?|Nobody here has said it. Nobody here says it."),
        r("ASK MAREN EDDA", "PARDON", "HAVEKEY +3", "M:She said that? EDDA said that?|Thirty years I have sat facing her belfry.|Take the KEY. The MINUTES are in the cabinet. Read what we wrote."),
        r("ASK MAREN SEAL KNOT", "HAVESEAL", "HANDS +1", "M:My wax. Not my KNOT. I can hardly lace a boot.|Each year on this night I leave the drawer open and look out of the window. I do not ask EDDA. She does not say."),
        r("ASK MAREN LOG MINUTES", "EIGHT NINE", "EARLY CONFESS", "M:Eight in one book, nine in the other.|He scraped the one line that could say which was true. I held the lamp."),
        r("ASK MAREN PICTURE LIGHT", "LASTCART", "+1", "M:It is only a dot of paint.|I know whose lamp it was. Ask me when you have her NAME."),
        r("ASK MAREN HOUR", "EARLY", "CONFESS +1", "M:An hour. Yes. The GATE was opened with the BELL still ringing.|He scraped her line so nobody would ask who rang it. I held the lamp."),
        r("ASK MAREN SEAL", "HANDS", "+1", "M:I leave the drawer open. That is all I have ever done about it. It is not enough."),
        r("ASK MAREN SEAL", "HAVESEAL t4", "HANDS +1", "M:You could have shouted about that wax, and you did not.|I leave the drawer open on this night. EDDA comes. We have never spoken of it."),
        r("ASK MAREN SEAL", "HAVESEAL", "alarm", "M:That is Hall wax. It lives in my drawer, and my drawer lives in my desk.|How it came to be on a ROPE I could not tell you. Could not, or will not. Put down which you like."),
        r("ASK MAREN SEAL", "", "c0", "M:The Hall's SEAL is green, and it stays in the drawer."),
        r("ASK MAREN KNOT", "SAWKNOT", "", "M:I am a clerk. I know red tape and no other kind. Try the SHORE."),
        r("ASK MAREN REGISTER NAME", "SCRAPE", "alarm", "M:There is no NAME there. That is what a blank is."),
        r("ASK MAREN REGISTER", "SCRAPE", "+1", "M:Page four. A blot, my father said.|He had a very steady hand, for a man who made blots."),
        r("ASK MAREN REGISTER", "", "+1", "M:Every soul in Venn, one line each. I have kept it nineteen years and he kept it before me.|Page four is the winter of the FLOOD."),
        r("ASK MAREN NAME", "SCRAPE", "alarm", "M:You want me to tell you what is not written.|Bring me something that is."),
        r("ASK MAREN BELL", "", "+1", "M:It rang last night with nobody in the BELFRY. I was at this window. I saw the ROPE hang still.|The county wants a NAME for it. So do I, if you care to know."),
        r("ASK MAREN FLOOD", "", "SAYSSTOP", "M:The GATE was opened at nine. The BELL had stopped by then and the lower STREET was clear.|That is the record. ORIN will tell you otherwise. ORIN was six."),
        r("ASK MAREN MINUTES", "NINE", "", "M:Then you have seen the word he wrote over. Hold it to the lamp. It is not a long word."),
        r("ASK MAREN MINUTES", "t4", "HAVEKEY", "M:You ask like someone who means to read them and not to wave them.|Here is the KEY. I have to go and look at something in the next room."),
        r("ASK MAREN MINUTES", "", "alarm", "M:The COUNCIL's MINUTES are in the cabinet. The cabinet is locked, and you are not the COUNCIL."),
        r("ASK MAREN KEY", "HAVEKEY", "c0", "M:You have it. I did not see you take it."),
        r("ASK MAREN KEY", "", "", "M:It stays on my belt. Give me a reason."),
        r("ASK MAREN LOG", "EIGHT", "+1", "M:SABLE let you see it? Then she is braver than we were.|Put it beside the MINUTES."),
        r("ASK MAREN PICTURE", "", "", "M:ORIN's last CART. He thinks a PICTURE is a witness."),
        r("ASK MAREN LIGHT", "LAMP", "+1", "M:You saw it too.|I thought it was something wrong with me."),
        r("ASK MAREN LIGHT", "", "", "M:There is no LIGHT in the TARN. There is a moon, and there are people who drink."),
        r("ASK MAREN STONE", "INITIALS", "", "M:The parish paid for no such STONE. I would have the receipt.|I do go there. I do not know why I told you that."),
        r("ASK MAREN COUNCIL", "", "", "M:Five men. Four are in the YARD. The fifth was my father, and he is beside them."),
        r("ASK MAREN ORIN", "", "", "M:He says the HALL stole the town's memory. He says it loudly and pours himself another."),
        r("ASK MAREN SABLE", "", "", "M:She has the GATE and the gate LOG. Her father had both before her. She comes down to the STOVE at nine."),
        r("ASK MAREN EDDA", "", "", "M:She rows. She has not been inside the HALL for thirty years.|She used to bring me plums."),
        r("ASK MAREN TARN", "", "", "M:Forty feet at the middle. I have the survey."),
        r("ASK MAREN -", "BEFORE", "+1 c0", "M:The county again. Have we met?|No. The ink is there. The REGISTER is here."),
        r("ASK MAREN -", "", "+1 c0", "M:You are the county's clerk? MAREN Holt, registrar. The ink is there.|The BELL rang and I have no NAME to paint on the SIGN. Copy the REGISTER if it helps you."),
        // ---- ORIN ----
        r("ASK ORIN ILSA", "TRUENAME", "GIRL +3", "O:ILSA.|ILSA. Yes. That was it.|Give me a moment. The smoke is bad tonight."),
        r("ASK ORIN ILSA", "", "c0", "O:Say that again?|No. It went past. Like a word in a dream. Where did you hear it?"),
        r("ASK ORIN PICTURE LIGHT", "LASTCART", "RINGER SAYSRANG", "O:You saw the dot. Nobody sees the dot.|Somebody was up there with a lamp when we left. Somebody was ringing us up the hill."),
        r("ASK ORIN PICTURE", "LASTCART", "+1", "O:I am the boy at the tailboard. Look at the belfry behind us. Look at the window."),
        r("ASK ORIN PICTURE", "", "+1", "O:My mother painted that. The last CART out. It is on the wall, go and LOOK. That is what it is for."),
        r("ASK ORIN CART", "", "GIRL", "O:Nine o'clock, the last CART. There was a girl. She picked me up with one arm and put me on it.|Then she went back down. I have tried for thirty years to remember what my mother called her."),
        r("ASK ORIN FLOOD", "", "SAYSRANG", "O:The water was already in the STREET when we left. And the BELL was still ringing. I heard it from the hill road.|MAREN's book says it had stopped. Ask who gains by that."),
        r("ASK ORIN BELL", "", "SAYSRANG +1", "O:It rang last night as it does each year on the day. They tell you wind. Wind does not count to nine.|The night of the FLOOD it rang until the water reached it."),
        r("ASK ORIN NAME", "", "GIRL", "O:There was a girl who rang. She put me on the CART. I had her NAME once, and I was six, and I lost it."),
        r("ASK ORIN SEAL KNOT", "HAVESEAL SAWKNOT", "HANDS", "O:HALL wax on a BOAT KNOT. Well.|That is MAREN and EDDA in one fist. I never thought I would see that."),
        r("ASK ORIN SEAL", "HAVESEAL", "", "O:HALL wax. So MAREN does climb those stairs. Or she lends it."),
        r("ASK ORIN KNOT", "SAWKNOT", "", "O:That is a mooring hitch. Nobody on this hill ties that. Go and ask at the SHORE."),
        r("ASK ORIN CANDLE", "HAVECANDLE", "c0", "O:You have it. Mind who you give it to."),
        r("ASK ORIN CANDLE", "GAVECANDLE", "c0", "O:She took it from you? From a stranger? Well."),
        r("ASK ORIN CANDLE", "", "HAVECANDLE", "O:That one is EDDA's. She buys one a year and pays in fish. She has not come up for it tonight.|Take it down to her, would you?"),
        r("ASK ORIN MAREN", "", "", "O:Her father held the pen. She holds the chair. I do not say she is a bad woman. I say she is a quiet one."),
        r("ASK ORIN SABLE", "", "", "O:She comes for soup at nine, if the GATE lets her, and leaves her hut open. Ask her what her father did at eight. She will leave the soup."),
        r("ASK ORIN EDDA", "", "", "O:She talks to the TARN more than to us. It answers her better. She buys one CANDLE a year."),
        r("ASK ORIN REGISTER", "", "", "O:If you want to know what happened in Venn, read the REGISTER. If you want to know what else happened, read the gaps."),
        r("ASK ORIN STONE", "", "", "O:The pale one? It came up overnight, the year after. No mason in the valley owned to it."),
        r("ASK ORIN LIGHT", "LAMP", "RINGER +1", "O:In the water. At the hour. So it is not only me.|She is still up there. Down there. Ringing us home."),
        r("ASK ORIN LIGHT", "", "", "O:Stand on the SHORE when the hour strikes and do not blink. That is all I will say, and I will deny it."),
        r("ASK ORIN GATE", "", "", "O:SABLE's. Her father opened it. On whose word is the question."),
        r("ASK ORIN HOUR", "EARLY", "+1", "O:An hour. I was on that road for that hour.|They drowned the STREET with us still in it and wrote down that we were safe."),
        r("ASK ORIN HOUR", "", "", "O:Nine, when we left. My mother wrote it on the PICTURE so that nobody could tell her different."),
        r("ASK ORIN COUNCIL", "", "", "O:Five men who were sorry for the rest of their lives and never said what about."),
        r("ASK ORIN -", "BEFORE", "+1 c0", "O:Sit by the fire. You have a look of someone I told all this to before."),
        r("ASK ORIN -", "", "+1 c0", "O:Sit by the fire. You look like somebody the road argued with. ORIN Pell. Soup?|You are here about the BELL. Everyone should be. Nobody is."),
        // ---- SABLE ----
        r("ASK SABLE ILSA", "TRUENAME", "ORDERED +2", "S:Then that is who he meant.|At the end my father kept saying, she had not stopped. She had not stopped. We thought he meant my mother."),
        r("ASK SABLE ILSA", "", "c0", "S:I do not know that name. I feel as if I ought to."),
        r("ASK SABLE LOG MINUTES", "EIGHT NINE", "EARLY ORDERED", "S:So they wrote nine.|Every year he asked them to write the true HOUR. Every year, until he died of asking.|If the HALL ever writes it down, I will draw the TARN down and let people see."),
        r("ASK SABLE HOUR", "EARLY", "ORDERED +2", "S:You worked it out. Then put it in ink.|If the HALL writes the true HOUR I will draw the TARN down to the stones. I swear it on his LOG."),
        r("ASK SABLE HOUR", "EIGHT", "ORDERED +1", "S:Eight. By order of the COUNCIL. They told him the STREET was clear, and he could hear that it was not."),
        r("ASK SABLE LOG", "EIGHT", "ORDERED +1", "S:You read it. BELL STILL RINGING. He wrote that so somebody would ask.|You are the first."),
        r("ASK SABLE LOG", "t3", "EIGHT +1", "S:Go on, then. Read the line for that night. I never knew what to do with it.|GATE OPENED, EIGHT O'CLOCK, BY ORDER. BELL STILL RINGING."),
        r("ASK SABLE LOG", "", "", "S:The gate LOG is for keepers. I do not know you yet."),
        r("ASK SABLE GATE", "", "+1", "S:Nine tons, and it does what it is told. So did my father."),
        r("ASK SABLE FLOOD", "", "+1", "S:The dam was going. Open the GATE and lose the lower STREET, or keep it shut and lose the valley. I would have opened it too.|But I would have waited for the BELL to stop."),
        r("ASK SABLE BELL", "", "+1", "S:On this night the water hums in the GATE. Then I hear it. From below, not above.|Be on the SHORE when the clock strikes. Watch the reflection, not the town."),
        r("ASK SABLE LIGHT", "LAMP", "+1", "S:So it was lit. My father used to go down and look. He came back wet to the knee."),
        r("ASK SABLE LIGHT", "", "", "S:Ask that on the SHORE, at the HOUR."),
        r("ASK SABLE KNOT", "SAWKNOT", "", "S:That is a BOAT KNOT. I work in chain. EDDA, on the SHORE, she works in rope."),
        r("ASK SABLE SEAL", "HAVESEAL", "", "S:HALL green. I get a letter with that on it every spring. It always says no."),
        r("ASK SABLE MINUTES", "", "", "S:The COUNCIL's book? I have asked to see it. MAREN says the cabinet sticks."),
        r("ASK SABLE COUNCIL", "", "+1", "S:They sent a boy up with the order. Eight o'clock, in writing. Then they asked for the paper back."),
        r("ASK SABLE PICTURE", "", "", "S:The CART? I eat my soup under it. Nine o'clock, it says. I do the sum every night and I do not like the answer."),
        r("ASK SABLE STONE", "", "", "S:My father used to scrub it. He would not say why."),
        r("ASK SABLE NAME", "", "", "S:Nobody told him one. I think that was the worst of it."),
        r("ASK SABLE MAREN", "", "", "S:Writes a good letter. They all say no."),
        r("ASK SABLE ORIN", "", "", "S:Good soup. Loud."),
        r("ASK SABLE EDDA", "", "", "S:She and I nod. It is a good nod. I would not waste it on a question."),
        r("ASK SABLE TARN", "", "", "S:It could be lower. It has only ever needed somebody to ask."),
        r("ASK SABLE -", "", "+1 c0", "S:Mind the step. Below it there is forty feet of the same step.|SABLE Rook. I keep the GATE, and the LOG, and mostly quiet."),
        // ---- EDDA ----
        r("ASK EDDA ILSA", "TRUENAME", "+1", "E:My sister. She could tie that hitch with one hand and ring with the other.|She rang so they could find the road in the dark."),
        r("ASK EDDA ILSA", "", "TRUENAME c1", "E:Say that again. Say it again, clerk.|ILSA. ILSA VANE. I have not heard it in another mouth since I was forty."),
        r("ASK EDDA SEAL KNOT", "HAVESEAL SAWKNOT", "HANDS +2", "E:The wax is MAREN's. The KNOT is mine. I seal the ROPE so that one night a year nobody rings but her.|MAREN leaves the drawer open. We have never spoken of it. It is a long conversation."),
        r("ASK EDDA NAME STONE", "INITIALS", "TRUENAME +2", "E:Two letters. They stopped me before I could cut the rest.|I L S A. V A N E. ILSA. There. Now it is in your hand."),
        r("ASK EDDA STONE", "INITIALS", "TRUENAME +2", "E:You got down in the moss to read it? Then you can have the rest.|ILSA VANE. My sister. She rang so they could find the road, and they opened the GATE on her."),
        r("ASK EDDA STONE", "", "", "E:There is a STONE in the YARD. Go and read it on your knees. Then ask me."),
        r("ASK EDDA LIGHT", "LAMP", "TRUENAME +2", "E:You saw her lamp.|Then you are the first from up there who ever looked. ILSA VANE. My sister. Put that in your book."),
        r("ASK EDDA LIGHT", "", "+1", "E:Stay until the HOUR strikes. The water shows the town as it is. Then, for a little, it shows it as it was."),
        r("ASK EDDA NAME", "t5", "TRUENAME", "E:You have been kind, and you have been slow, and I have liked both.|ILSA VANE. My sister. Write it carefully."),
        r("ASK EDDA NAME", "", "", "E:You want me to say it so you can write it down.|The last man who had it in writing took a knife to it. Show me you can look at a thing first."),
        r("ASK EDDA KNOT", "SAWKNOT", "+1", "E:My father's hitch. He had two girls, and both of us could tie it blind.|Yes. Two."),
        r("ASK EDDA SEAL", "HANDS", "PARDON", "E:She was nineteen. She held the lamp for him. I have never hated MAREN.|I have never told her so, either."),
        r("ASK EDDA SEAL", "HAVESEAL", "", "E:So you pulled it off. Well. It did its work.|Look at what it was holding."),
        r("ASK EDDA MAREN", "HANDS", "PARDON +1", "E:She was nineteen. She held the lamp for him. I have never hated MAREN.|I have never told her so, either. You could."),
        r("ASK EDDA MAREN", "", "", "E:I used to bring her plums. Ask me something else."),
        r("ASK EDDA BELL", "", "TWOBELLS +1", "E:Which one? The one up there is a good BELL. They bought it the spring after.|Ours is still hung where it was."),
        r("ASK EDDA TARN", "", "+1", "E:Forty feet. On a still night you can see roofs. On this night, when the HOUR strikes, you can see the LIGHT."),
        r("ASK EDDA STREET", "", "+1", "E:Baker, smith, chandler, us. Then the belfry. I could walk it now. I do, some nights."),
        r("ASK EDDA FLOOD", "", "+1", "E:They said the GATE would wait for the BELL. So as long as it rang, everyone below was safe. You see?|So she did not stop."),
        r("ASK EDDA BOAT", "", "", "E:She floats. That is her whole character."),
        r("ASK EDDA CANDLE", "GAVECANDLE", "c0", "E:I will take it up to the YARD before ten. She liked a white one."),
        r("ASK EDDA CANDLE", "HAVECANDLE", "c0", "E:Is that from ORIN? I would be glad of it, if you mean to GIVE it."),
        r("ASK EDDA CANDLE", "", "", "E:ORIN keeps one for me. My knees did not want the hill tonight."),
        r("ASK EDDA ORIN", "", "", "E:She put him on the CART. He was six. He does not know what it is he remembers."),
        r("ASK EDDA SABLE", "", "", "E:Her father came down here every year and stood in the water. He never said a word. I let him."),
        r("ASK EDDA GATE", "", "", "E:It opened while she was ringing. That is all I know about the GATE."),
        r("ASK EDDA HOUR", "EARLY", "+2", "E:An HOUR. They could have waited an HOUR.|No. I always knew. It is different in someone else's voice."),
        r("ASK EDDA -", "BEFORE", "+1 c0", "E:You again.|No. I have not met you. Why did I say again?"),
        r("ASK EDDA -", "", "+1 c0", "E:No crossings tonight. Not on this night.|EDDA. If you have come about the BELL you have come down the right road. Few do."),
        // ---- SHOW ----
        r("SHOW MAREN SEAL", "HAVESEAL", "SHOWNSEAL alarm", "M:Where did you find that? No. I know where.|ORIN will say I put it there. I did not. But it is mine, and I will say that much."),
        r("SHOW ORIN SEAL", "HAVESEAL", "SHOWNSEAL", "O:HALL wax! I knew it. MAREN has been up there!|Hm. And yet that is not her KNOT, is it? She would need a form."),
        r("SHOW SABLE SEAL", "HAVESEAL", "", "S:Green. A letter with no letter. Ask who ties things down for a living."),
        r("SHOW EDDA SEAL", "HAVESEAL", "HANDS +1", "E:That is MAREN's wax on my KNOT. I tie it. She lends it. We do not discuss it.|Keep it. She has been sealed up long enough."),
        r("SHOW EDDA CANDLE", "HAVECANDLE", "c0", "E:A white one. Are you going to GIVE it to me or only hold it?"),
        r("SHOW MAREN KEY", "HAVEKEY", "c0", "M:Put that away before I notice it."),
        r("SHOW - NAME", "TRUENAME", "c0", "N:You say it aloud. ILSA. ASK about her, and watch what it does to a face."),
        r("SHOW - *", "", "c0", "N:You are not carrying that."),
        // ---- GIVE ----
        r("GIVE EDDA CANDLE", "HAVECANDLE", "GAVECANDLE +4 given", "E:For her? From you?|She liked a white one. I will take it up to the YARD. Ask me what you came to ask me."),
        r("GIVE - CANDLE", "HAVECANDLE", "c0", "N:They look at the paper round it. This one is for EDDA."),
        r("GIVE MAREN SEAL", "HAVESEAL", "HANDS +3 given", "M:You are giving it back?|You could have nailed it to the SIGN. Thank you.|I leave the drawer open on this night. EDDA does the rest. There. That is the secret of the HALL."),
        r("GIVE EDDA SEAL", "HAVESEAL", "HANDS +1", "E:No. You keep it. Show MAREN that somebody noticed. Give it to her, if you are gentle."),
        r("GIVE - SEAL", "HAVESEAL", "c0", "N:They do not want it. It belongs to the HALL."),
        r("GIVE MAREN KEY", "HAVEKEY", "c0 +1", "M:Keep it until you have written what you came to write."),
        r("GIVE - *", "", "c0", "N:That is not yours to give."),
        // ---- THINK ----
        r("THINK - SEAL KNOT", "SAWKNOT", "HANDS c0", "N:HALL wax over a BOAT KNOT. Two people who do not speak did this together.|MAREN lends the wax. EDDA ties the hitch."),
        r("THINK - LOG MINUTES", "EIGHT NINE", "EARLY c0", "N:Eight in the gate LOG. Nine in the MINUTES, written over something.|The GATE opened an HOUR early, while the BELL still rang."),
        r("THINK - LOG PICTURE", "EIGHT LASTCART", "EARLY RINGER c0", "N:The GATE opened at eight. The last CART left at nine.|For one HOUR they were climbing out of a rising flood, in the dark, by the sound of a BELL."),
        r("THINK - PICTURE LIGHT", "LASTCART", "RINGER c0", "N:The last CART had gone and the belfry lamp was still lit.|Somebody stayed to ring. The REGISTER says nobody was lost."),
        r("THINK - STONE REGISTER", "INITIALS SCRAPE", "THELINE c0", "N:I V. The register goes by surname. VALE, then a scraped line, then VARLEY.|The line and the STONE are the same person. EDDA would know the STONE."),
        r("THINK - STONE NAME", "INITIALS SCRAPE", "THELINE c0", "N:I V, between VALE and VARLEY. A NAME was cut here and a NAME was scraped there. They are one NAME."),
        r("THINK - BELL LIGHT", "LAMP TWOBELLS", "RINGER c0", "N:The BELL above is the second one. The first is still hung under the TARN, with a lamp beside it.|It was not wind last night. It was the bell below."),
        r("THINK - REGISTER MINUTES", "SCRAPE NINE", "c0", "N:The same steady hand scraped the one and wrote over the other. The registrar before MAREN was her father."),
        r("THINK - * *", "", "c0", "N:You lay the two side by side. They have nothing to say to each other yet."),
        r("THINK - * -", "", "c0", "N:One thing alone is only a thing. THINK of two."),
        // ---- ACCUSE, STOP, RING, WAIT, PRAY ----
        r("ACCUSE MAREN", "", "ACCUSED scorn", "M:I see. You have been to the STOVE.|Put it in writing, then, and put your own NAME under it."),
        r("ACCUSE ORIN", "", "ACCUSED scorn", "O:Me? I was six years old. Finish your soup somewhere else."),
        r("ACCUSE SABLE", "", "ACCUSED scorn", "S:My father turned the wheel. Everybody up here has already thought it. You are only the first to say it to me."),
        r("ACCUSE EDDA", "", "ACCUSED scorn", "E:Of what? Of tying a KNOT?|Go up the hill, clerk. Your sort keep the books up there."),
        r("STOP MAREN", "t2", "hold c0", "M:Very well. I will stay where I am until you have finished."),
        r("STOP ORIN", "", "hold c0", "O:Where would I go? I live here."),
        r("STOP SABLE", "t2", "hold c0", "S:The GATE will keep. I will wait."),
        r("STOP EDDA", "t2", "hold c0", "E:I have waited thirty years. I can wait for a clerk."),
        r("STOP MAREN", "", "c0", "M:I do not take orders in my own HALL."),
        r("STOP SABLE", "", "c0", "S:The GATE does not wait, so I do not."),
        r("STOP EDDA", "", "c0", "E:The TARN does not stop, and neither do I."),
        r("RING BELFRY", "RUNG", "c0", "N:Once was enough. They are still looking at the tower."),
        r("RING BELFRY", "", "RUNG ring", "N:You pull. The whole tower leans into it.|Doors open all over the hill. You will find everyone in the SQUARE for a while, and none of them pleased."),
        r("RING", "", "c0", "N:There is no ROPE here. The BELL is in the BELFRY."),
        r("PRAY YARD", "", "", "N:You stand a while. It is the first quiet you have had since the county road."),
        r("PRAY SHORE", "", "", "N:You put a hand in the TARN. It is so cold that it feels like being held."),
        r("PRAY", "", "c0", "N:This is not the place for that."),
        r("HELP", "", "c0", "N:LOOK at things. ASK people about a word, or about two at once. SHOW and GIVE what you carry. THINK joins two clues.|TAKE the wax, RING the bell, WAIT for the hour. Ask someone to STOP and they will stay. WRITE the record in the HALL before midnight."),
    ]
}

/// Said when a townsperson has no rule for the topic. Two each.
pub const SHRUGS: [[&str; 2]; 4] = [
    ["M:I have nothing written down about that.", "M:That is not in any book I keep."],
    ["O:You have me there. Ask me about the BELL.", "O:That one went up the chimney years ago."],
    ["S:I keep a GATE. I do not keep opinions.", "S:Could not say."],
    ["E:Hm.", "E:The TARN might know that. I do not."],
];
/// First line when you ask the same thing twice, and when gossip got there first.
pub const AGAIN: [&str; 4] = ["I have said this once.", "Again? All right.", "Same as before.", "You asked me that."];
pub const HEARD: [&str; 4] = ["I heard you would ask.", "Word got here first.", "Somebody told me.", "They talk, up there."];

/// Messages the program shows by name.
pub const LINES: &[(&str, &str)] = &[
    ("INTRO1", "N:The county sent you up to Venn to copy one line.|Last night the town's BELL rang by itself. The county wants to know who it rang for.|The registrar cannot say. The public SIGN is blank. You have until midnight."),
    ("NOBODY_HERE", "N:There is nobody here to hear you."),
    ("NOT_HERE", "N:They are not here. NOTES will say where you saw them last."),
    ("NOTHING", "N:You look. Nothing here answers to that."),
    ("SAME_PLACE", "N:You are there already."),
    ("GO_WHERE", "N:GO where? The SQUARE, HALL, BELFRY, STOVE, SHORE, YARD or SLUICE."),
    ("CANNOT_GO", "N:You cannot walk there. Not tonight."),
    ("NO_VERB", "N:Start with something to do. LOOK, ASK, SHOW, GO, THINK."),
    ("UNKNOWN", "N:Nobody in Venn knows that word.^"),
    ("EMPTY", "N:Say it in a few words. LOOK ROPE. ASK MAREN BELL."),
    ("ACCUSE_WHO", "N:Accuse whom? They must be here to hear it."),
    ("WRITE_WHERE", "N:The record is written in the HALL, in the REGISTER."),
    ("WRITE_WHO", "N:WRITE which NAME? One of theirs, NOBODY, or BOTH accounts."),
    ("WRITE_GUESS", "N:You have heard the name but you have no source for it. The REGISTER wants a source."),
    ("WRITE_BOTH", "N:Both accounts of what? You need MAREN's and ORIN's, and you must have heard them say it. ASK each about the FLOOD."),
    ("SURE", "N:Ink does not come out. Not honestly.|Press A to WRITE it. Press B to put the pen down."),
    ("KEPT", "N:You put the pen down."),
    ("WAITED", "N:You wait. The night goes on without asking you."),
    ("TOLL", "N:A bell. Not from the BELFRY. It comes up through the ground, slow, and you count it without meaning to."),
    ("TOLL_BELFRY", "N:A bell strikes the hour. You are standing beside the BELL of Venn, and it has not moved."),
    ("TOLL_SHORE", "N:The hour strikes, under the water.|The ring goes out from the bank, and behind it the town in the TARN is not the town on the hill.|It is the lower STREET. In the old belfry a lamp is burning. There is a LIGHT down there."),
    ("SPEAK_EMPTY", "N:Your question hangs there. Name a thing you know."),
    ("COME0", "N:MAREN comes in, still holding a pen."), ("COME1", "N:ORIN comes in, smelling of smoke."),
    ("COME2", "N:SABLE comes in, wet to the knee."), ("COME3", "N:EDDA comes in quietly, a rope over her shoulder."),
    ("LEAVE0", "N:MAREN takes her keys and goes out."), ("LEAVE1", "N:ORIN banks the fire and goes out."),
    ("LEAVE2", "N:SABLE looks at the clock and goes out."), ("LEAVE3", "N:EDDA nods to nobody and goes."),
    ("GOSSIP", "N:They talk with their backs to you. You hear your own question in it."),
    ("SNATCH", "N:MAREN reaches up, pulls the wax SEAL off the ROPE and puts it in her pocket."),
    ("BURN", "N:MAREN opens the cabinet, takes out one book and locks it again. She does not look at you."),
    ("KINDLE", "N:EDDA kneels and lights a CANDLE at the pale STONE."),
    ("HINT_SCRAPE", "N:The county wants a NAME. The REGISTER in the HALL is where names are kept."),
    ("HINT_KNOT", "N:The BELL rang. Somebody should go up to the BELFRY and LOOK at the ROPE and the KNOT."),
    ("HINT_LAMP", "N:People talk about the SHORE, and the hour. Be there when the clock strikes. WAIT if you must."),
    ("HINT_STONE", "N:There is a STONE in the YARD with no NAME on it."),
    ("HINT_NAME", "N:Two letters, or a lamp in the water. EDDA on the SHORE might finish the word."),
    ("HINT_EIGHT", "N:SABLE's gate LOG has the hour in it. She would show it to someone she trusted. She leaves it open at supper, after nine."),
    ("HINT_CART", "N:ORIN has a PICTURE on the wall of the STOVE. Look behind the CART."),
    ("HINT_EARLY", "N:You have two hours that do not agree. THINK of them together."),
    ("HINT_WITNESS", "N:Someone alive must say it too. ASK MAREN or SABLE about the HOUR, or about ILSA."),
    ("HINT_WRITE", "N:You have a NAME, a reason and a witness. Go to the HALL and WRITE ILSA."),
    ("FILLED", "N:WHAT SHOULD THE STONE SAY?"),
    ("END1", "N:Midnight. You sit in the HALL with a dry pen.|MAREN does not ask. In the morning the SIGN still says LAST NIGHT THE BELL RANG FOR, and then bare board.|Next year it will ring again. It is in no hurry."),
    ("END2", "N:You write NOBODY, in a good clear hand.|The COUNCIL's word stands. The SIGN is painted: THE BELL RANG FOR NO ONE.|That night, from the SHORE, one stroke. Only one. Then somebody down there seems to put down the ROPE."),
    ("END3", "N:You write the NAME of someone who was there and is still here to be hated.|By spring the house is empty and the shutters are nailed. People say it is for the best.|The BELL rings all night. Nobody in Venn looks at the water."),
    ("END4", "N:You write both. MAREN Holt says the BELL had stopped. ORIN Pell says it had not. You sign under neither.|People stop at the SIGN and argue. Then, for the first time in thirty years, they ask EDDA.|A question left open is a kind of lamp."),
    ("END5", "N:You write ILSA VANE on the scraped line. The pen catches on the rough place and goes on.|MAREN paints it on the SIGN herself. ORIN reads it aloud until he is hoarse.|That night the BELL rings once, above and below together. Then it is quiet."),
    ("END6", "N:You write it all. ILSA VANE. Rang until the last cart was clear. GATE opened at eight by order, one HOUR before the time. Nobody argues.|At dawn SABLE puts both hands to the wheel, and the TARN goes down."),
    ("END6B", "N:By noon there is a STREET. Baker, smith, chandler, Vane.|EDDA walks it in dry shoes and nobody follows her.|In the belfry the first BELL is still hung where it was. The KNOT on its ROPE has never been untied."),
    ("END6C", "I:You were a long time coming.|Did they all get up the hill?"),
    ("END6D", "N:EDDA puts her hand on the BELL. She tells her yes. All of them. Every one."),
];

/// Endings in order, with the title card each one earns.
pub const ENDINGS: [&str; 6] = ["THE BLANK LINE", "NO LOSS", "THE EASY NAME", "TWO ACCOUNTS", "ILSA VANE", "THE BELL BELOW"];

/// Hints in order: the first whose flag is missing is the one NOTES shows.
pub const HINTS: [(&str, &str); 9] = [
    ("SCRAPE", "HINT_SCRAPE"), ("SAWKNOT", "HINT_KNOT"), ("INITIALS", "HINT_STONE"), ("LAMP", "HINT_LAMP"), ("TRUENAME", "HINT_NAME"),
    ("LASTCART", "HINT_CART"), ("EIGHT", "HINT_EIGHT"), ("EARLY", "HINT_EARLY"), ("CONFESS", "HINT_WITNESS"),
];

/// The tool catalog for townsfolk. Order matters: it is the id on the cartridge.
pub const TOOLS: [&str; 7] = ["STAY", "WALK", "TELL", "SNATCH", "HIDE", "KINDLE", "GATHER"];

pub struct Habit {
    pub who: u8,
    /// Place they must be in, or 255.
    pub at: u8,
    pub from: u8,
    pub until: u8,
    pub need: u8,
    pub not: u8,
    pub alarm: u8,
    pub tool: u8,
    pub arg: u8,
}

/// The policy table. The first row that fits is the act a person proposes.
/// A turn is five minutes and the night starts at eight.
pub fn habits() -> Vec<Habit> {
    let h = |who: &str, at: &str, span: (u8, u8), need: &str, not: &str, alarm: u8, tool: &str, arg: &str| Habit {
        who: PEOPLE.iter().position(|p| *p == who).unwrap_or_else(|| panic!("{who}")) as u8,
        at: if at.is_empty() { 255 } else { place(at) },
        from: span.0,
        until: span.1,
        need: flag(need),
        not: flag(not),
        alarm,
        tool: TOOLS.iter().position(|t| *t == tool).unwrap_or_else(|| panic!("{tool}")) as u8,
        arg: if arg.is_empty() { 0 } else { place(arg) },
    };
    let always = (0, 48);
    let mut all = Vec::new();
    // Talk first: anyone with fresh news and someone to hear it.
    for who in PEOPLE {
        all.push(h(who, "", always, "", "", 0, "TELL", ""));
    }
    for who in PEOPLE {
        all.push(h(who, "", always, "RUNG", "LATE", 0, "GATHER", "SQUARE"));
    }
    all.extend([
        // Maren: a frightened registrar tidies.
        h("MAREN", "HALL", always, "", "NOMINUTES", 4, "HIDE", ""),
        h("MAREN", "BELFRY", always, "", "SEALGONE", 2, "SNATCH", ""),
        h("MAREN", "", always, "", "HAVESEAL", 2, "WALK", "BELFRY"),
        h("MAREN", "", (30, 36), "", "", 0, "WALK", "YARD"),
        h("MAREN", "", always, "", "", 0, "WALK", "HALL"),
        // Orin: walks down to the water once he has the name.
        h("ORIN", "", (26, 48), "TRUENAME", "", 0, "WALK", "SHORE"),
        h("ORIN", "", always, "", "", 0, "WALK", "STOVE"),
        // Sable: soup at nine.
        h("SABLE", "", (13, 21), "", "", 0, "WALK", "STOVE"),
        h("SABLE", "", (38, 48), "EARLY", "", 0, "WALK", "HALL"),
        h("SABLE", "", always, "", "", 0, "WALK", "SLUICE"),
        // Edda: the candle before ten, then back to the boat.
        h("EDDA", "YARD", (17, 24), "GAVECANDLE", "LITSTONE", 0, "KINDLE", ""),
        h("EDDA", "", (17, 23), "", "", 0, "WALK", "YARD"),
        h("EDDA", "", always, "", "", 0, "WALK", "SHORE"),
    ]);
    all
}

pub fn place(w: &str) -> u8 {
    PLACES.iter().position(|p| *p == w).unwrap_or_else(|| panic!("place {w}")) as u8
}
