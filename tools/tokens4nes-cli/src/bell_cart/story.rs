//! The case of the scraped line: every word, rule and habit in Venn.
//!
//! All of this is authored. Townsfolk act from the `HABITS` rows through a
//! small tool catalog on the cartridge. Nothing here is a learned model.

/// Nouns. The index plus one is the noun id and its "known" flag.
pub const NOUNS: [&str; 38] = [
    "MAREN", "ORIN", "SABLE", "EDDA", "ILSA", "SQUARE", "HALL", "BELFRY", "STOVE", "SHORE", "YARD", "SLUICE",
    "STREET", "BELL", "REGISTER", "NAME", "SEAL", "ROPE", "KNOT", "STONE", "CANDLE", "PICTURE", "CART", "GATE",
    "LOG", "MINUTES", "FLOOD", "LIGHT", "HOUR", "KEY", "BOAT", "SIGN", "COUNCIL", "TARN", "NOBODY", "BOTH", "WINDOW", "PLUMS",
];

pub const PEOPLE: [&str; 4] = ["MAREN", "ORIN", "SABLE", "EDDA"];
/// The name over the words, and the voice from below.
pub const SPEAKERS: [&str; 5] = ["MAREN HOLT", "ORIN PELL", "SABLE ROOK", "EDDA", "THE BELL BELOW"];
pub const PLACES: [&str; 7] = ["SQUARE", "HALL", "BELFRY", "STOVE", "SHORE", "YARD", "SLUICE"];

/// Facts, after the noun flags. Each has the line shown in the notebook, which
/// may only hold what was said or seen when the fact was set. `truth.rs` lists
/// the words that count as proof for each one.
pub const FACTS: [(&str, &str); 27] = [
    ("SCRAPE", "One line scraped, page 4."),
    ("HAVESEAL", "I have the green wax SEAL."),
    ("SAWKNOT", "A mooring KNOT on the ROPE."),
    ("HALLWAX", "The green wax is MAREN's."),
    ("BOATKNOT", "EDDA's BOAT has that KNOT."),
    ("INITIALS", "The pale STONE says I V."),
    ("LASTCART", "The last CART left at nine."),
    ("EIGHT", "LOG: GATE open at eight."),
    ("NINE", "MINUTES: GATE open at nine."),
    ("LAMP", "A LIGHT burns in the TARN."),
    ("SISTER", "EDDA had a sister."),
    ("TRUENAME", "Her NAME was ILSA VANE."),
    ("RINGER", "Somebody stayed to ring."),
    ("EARLY", "GATE opened an HOUR early."),
    ("HANDS", "EDDA ties. MAREN lends wax."),
    ("CONFESS", "MAREN held the lamp for it."),
    ("SAYSRANG", "ORIN: it was still ringing."),
    ("SAYSSTOP", "MAREN: it had stopped."),
    ("ORDERED", "SABLE: eight, by order."),
    ("NOTSTOP", "SABLE: she had not stopped."),
    ("HAVEKEY", "I have the cabinet KEY."),
    ("HAVECANDLE", "I have a CANDLE."),
    ("PARDON", "EDDA never hated MAREN."),
    ("TWOBELLS", "The BELFRY BELL is newer."),
    ("THELINE", "I V fits the scraped line."),
    ("GIRL", "A girl put ORIN on the CART."),
    ("ALOUD", "Said aloud, in company."),
];
/// World flags with no notebook line. OUT means away from home, PAIR that
/// Maren and Edda are in one place, R_ the ring that is still holding people,
/// R_LAST that it lets go next turn, K_ a pattern the player can read in the
/// ringing book, MET that they spoke. TOLDNINE: somebody said nine. CUTLINE: a
/// line from another night is on the stone. CROWD: others are in this room,
/// Maren or Sable among them, and the bell has called tonight. HUSH: the same
/// people, and it has not. CARRIED: Maren has Edda's message. MENDED: the two of
/// them have spoken.
pub const WORLD: [&str; 37] = [
    "SEALGONE", "NOMINUTES", "LITSTONE", "ACCUSED", "GAVECANDLE", "BEFORE", "SAWWAX", "OUT_M", "OUT_O", "OUT_S", "OUT_E", "PAIR",
    "R_CALL", "R_SOUP", "R_FLOOD", "R_HOME", "R_ODD", "K_CALL", "K_SOUP", "K_FLOOD", "K_HOME", "CRIED", "RANGHOME", "SPENT", "GOSSIPED", "WITNESS",
    "MET_M", "MET_O", "MET_S", "MET_E", "R_LAST", "TOLDNINE", "CUTLINE", "CROWD", "HUSH", "CARRIED", "MENDED",
];
/// Bytes of flags in the saved night.
pub const FLAG_BYTES: usize = 14;

/// The clock. A turn is five minutes and the night starts at eight.
pub const MIDNIGHT: u8 = 48;
/// The book closes a quarter of an hour after midnight.
pub const LAST: u8 = 51;
/// How many times the player's arms will ring in one night.
pub const RINGS: u8 = 3;

/// What the bell above can say. Strokes come in groups: a quick pull joins the
/// group, a pause starts another. Order matters: it is the id on the cartridge.
pub struct Peal {
    /// Name in the ringing book, and where it sends them.
    pub name: &'static str,
    pub to: &'static str,
    /// Flag while it holds people, and flag for "the player can read this".
    pub live: &'static str,
    pub known: &'static str,
    /// Strokes in each group.
    pub groups: &'static [u8],
    /// Turns people stay away after the turn it is rung.
    pub hold: u8,
}
pub const PEALS: [Peal; 5] = [
    Peal { name: "THE CALL", to: "SQUARE", live: "R_CALL", known: "K_CALL", groups: &[1, 1, 1], hold: 4 },
    Peal { name: "SUPPER", to: "STOVE", live: "R_SOUP", known: "K_SOUP", groups: &[2, 2], hold: 5 },
    Peal { name: "FLOOD", to: "YARD", live: "R_FLOOD", known: "K_FLOOD", groups: &[5], hold: 4 },
    Peal { name: "HOME", to: "SHORE", live: "R_HOME", known: "K_HOME", groups: &[3, 1], hold: 5 },
    Peal { name: "", to: "BELFRY", live: "R_ODD", known: "", groups: &[], hold: 3 },
];
pub const ODD: usize = 4;

/// Which peal a set of groups is. Five or more without a pause is the flood
/// warning however long it goes on.
pub fn peal(groups: &[u8]) -> usize {
    match groups {
        [n] if *n >= 5 => 2,
        g => PEALS[..ODD].iter().position(|p| p.groups == g).unwrap_or(ODD),
    }
}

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

/// NUDGE is not a word anyone can say. Its rules are the notebook's last page.
pub const VERBS: [&str; 16] = [
    "LOOK", "ASK", "SHOW", "GO", "THINK", "NOTES", "GIVE", "TAKE", "WAIT", "WRITE", "RING", "HELP", "ACCUSE", "STOP", "PRAY", "NUDGE",
];
/// The verb bar: six and then five.
pub const BAR: [&str; 11] = ["LOOK", "ASK", "GO", "RING", "THINK", "NOTES", "SHOW", "GIVE", "TAKE", "WAIT", "WRITE"];
pub fn verb(w: &str) -> u8 {
    VERBS.iter().position(|v| *v == w).map_or_else(|| panic!("verb {w}"), |i| i as u8 + 1)
}

/// Other words the parser takes, with the word they stand for. "." marks words
/// that are understood and skipped, "?" marks question words, which mean ASK.
pub const SYNONYMS: &[(&str, &str)] = &[
    ("EXAMINE", "LOOK"), ("SEE", "LOOK"), ("READ", "LOOK"), ("SEARCH", "LOOK"), ("INSPECT", "LOOK"), ("WATCH", "LOOK"), ("OPEN", "LOOK"),
    ("TALK", "ASK"), ("TELL", "ASK"), ("SPEAK", "ASK"), ("SAY", "ASK"), ("QUESTION", "ASK"), ("GREET", "ASK"), ("HELLO", "ASK"),
    ("PRESENT", "SHOW"), ("WALK", "GO"), ("GOTO", "GO"), ("VISIT", "GO"), ("LEAVE", "GO"), ("ENTER", "GO"), ("CLIMB", "GO"),
    ("LINK", "THINK"), ("JOIN", "THINK"), ("COMPARE", "THINK"), ("COMBINE", "THINK"), ("CONNECT", "THINK"),
    ("LOOKUP", "NOTES"), ("JOURNAL", "NOTES"), ("BAG", "NOTES"), ("NOTEBOOK", "NOTES"), ("INVENTORY", "NOTES"),
    ("OFFER", "GIVE"), ("RETURN", "GIVE"), ("GET", "TAKE"), ("STEAL", "TAKE"), ("PICK", "TAKE"), ("UNTIE", "TAKE"),
    ("SLEEP", "WAIT"), ("REST", "WAIT"), ("LISTEN", "WAIT"), ("RECORD", "WRITE"), ("SIGNED", "WRITE"), ("ENTRY", "WRITE"), ("FILE", "WRITE"),
    ("HI", "ASK"), ("HEY", "ASK"), ("THERE", "."), ("FIND", "LOOK"), ("UNLOCK", "LOOK"), ("TURN", "LOOK"), ("FLIP", "LOOK"), ("SEAT", "BOAT"), ("CARVING", "BOAT"), ("CARVINGS", "BOAT"), ("NOTCHES", "BOAT"),
    ("TOLL", "RING"), ("PULL", "RING"), ("STRIKE", "RING"), ("HINT", "NOTES"), ("HINTS", "NOTES"), ("BLAME", "ACCUSE"), ("LIAR", "ACCUSE"), ("HOLD", "THINK"), ("BRING", "GIVE"), ("STAY", "STOP"), ("HALT", "STOP"),
    ("EAT", "PRAY"), ("KNEEL", "PRAY"), ("SING", "PRAY"), ("SWIM", "LOOK"), ("DIVE", "LOOK"), ("DRINK", "PRAY"),
    ("REGISTRAR", "MAREN"), ("HOLT", "MAREN"), ("PELL", "ORIN"), ("KEEPER", "SABLE"), ("ROOK", "SABLE"), ("FERRY", "EDDA"), ("SISTER", "EDDA"), ("GIRL", "NAME"),
    ("VANE", "ILSA"), ("TOWER", "BELFRY"), ("INN", "STOVE"), ("FIRE", "STOVE"), ("HEARTH", "STOVE"), ("SOUP", "STOVE"), ("SUPPER", "STOVE"), ("BOWL", "STOVE"), ("BEACH", "SHORE"),
    ("GRAVES", "YARD"), ("GRAVEYARD", "YARD"), ("CHAPEL", "YARD"), ("DAM", "SLUICE"), ("LOWER", "STREET"), ("VENN", "STREET"), ("ROOFS", "STREET"),
    ("BELLS", "BELL"), ("TOLLS", "BELL"), ("PAGE", "REGISTER"), ("LINE", "REGISTER"), ("BLANK", "REGISTER"), ("SCRAPED", "REGISTER"), ("BOOK", "REGISTER"),
    ("NAMES", "NAME"), ("WHOSE", "NAME"), ("ERASED", "NAME"), ("WAX", "SEAL"), ("STAMP", "SEAL"), ("DRAWER", "SEAL"), ("CORD", "ROPE"),
    ("HITCH", "KNOT"), ("TIED", "KNOT"), ("TIE", "KNOT"), ("GRAVE", "STONE"), ("LETTERS", "STONE"), ("INITIALS", "STONE"),
    ("PAINTING", "PICTURE"), ("PHOTO", "PICTURE"), ("WAGON", "CART"), ("WHEEL", "GATE"), ("GATEBOOK", "LOG"), ("LEDGER", "LOG"),
    ("CABINET", "MINUTES"), ("ORDER", "MINUTES"), ("DROWNED", "FLOOD"), ("DROWN", "FLOOD"), ("LAMP", "LIGHT"), ("WINDOWS", "WINDOW"), ("GLOW", "LIGHT"), ("AROUND", "."),
    ("TIME", "HOUR"), ("CLOCK", "HOUR"), ("EIGHT", "HOUR"), ("NINE", "HOUR"), ("EARLY", "HOUR"), ("BOARD", "SIGN"), ("RULE", "SIGN"), ("RULES", "SIGN"),
    ("LAKE", "TARN"), ("WATER", "TARN"), ("NONE", "NOBODY"), ("NOONE", "NOBODY"), ("TWO", "BOTH"), ("ACCOUNTS", "BOTH"),
    ("WHO", "?"), ("WHAT", "?"), ("WHY", "?"), ("WHEN", "?"), ("WHERE", "?"), ("HOW", "?"), ("DID", "?"), ("DO", "?"), ("WAS", "?"), ("IS", "?"),
    ("THE", "."), ("A", "."), ("AN", "."), ("AT", "."), ("TO", "."), ("ABOUT", "."), ("ON", "."), ("OF", "."), ("IN", "."), ("AND", "."), ("WITH", "."),
    ("FOR", "."), ("FROM", "."), ("MY", "."), ("YOUR", "."), ("HER", "."), ("HIS", "."), ("YOU", "."), ("I", "."), ("IT", "."), ("THAT", "."), ("THIS", "."),
    ("UP", "."), ("DOWN", "."), ("UNDER", "."), ("BELOW", "."), ("PLEASE", "."), ("BY", "."), ("ARE", "."), ("WERE", "."), ("HAD", "."), ("HAVE", "."),
    ("LIT", "LIGHT"), ("BURNS", "LIGHT"), ("OPENED", "GATE"), ("CUT", "STONE"), ("LOST", "FLOOD"), ("DIED", "FLOOD"), ("DEAD", "FLOOD"), ("DEATH", "FLOOD"), ("STOPPED", "BELL"), ("RANG", "BELL"), ("RUNG", "BELL"), ("WROTE", "MINUTES"), ("LAST", "."), ("NIGHT", "."), ("ME", "."), ("SHE", "."), ("HE", "."), ("THEY", "."), ("CALL", "."), ("CAN", "."), ("MAY", "."), ("COULD", "."), ("LET", "."), ("WANT", "."), ("THREE", "."), ("ONE", "."), ("BACK", "."), ("HOME", "."),
    // The words the town itself uses. `every_word_in_print_is_known` keeps this whole.
    ("FATHER", "COUNCIL"), ("MEN", "COUNCIL"), ("MEETING", "COUNCIL"), ("ORDERED", "COUNCIL"), ("ORDERS", "COUNCIL"), ("MOTHER", "PICTURE"), ("PENCIL", "PICTURE"),
    ("PLUM", "PLUMS"), ("HAPPENED", "FLOOD"), ("HAPPEN", "FLOOD"), ("KILLED", "FLOOD"), ("MURDER", "FLOOD"), ("MURDERED", "FLOOD"), ("WINTER", "FLOOD"),
    ("LYING", "HOUR"), ("LIE", "HOUR"), ("LIED", "HOUR"), ("LIES", "HOUR"), ("MIDNIGHT", "HOUR"), ("WITNESS", "HOUR"), ("RINGER", "NAME"), ("MISSING", "NAME"),
    ("RINGERS", "SIGN"), ("CHALK", "SIGN"), ("GAUGE", "SIGN"), ("PAINT", "SIGN"), ("PAINTED", "SIGN"), ("RINGING", "BELL"), ("PEAL", "BELL"), ("STROKE", "BELL"), ("STROKES", "BELL"),
    ("HUT", "SLUICE"), ("SILL", "LOG"), ("CHAIN", "GATE"), ("VALLEY", "GATE"), ("STAIRS", "BELFRY"), ("TOWN", "STREET"), ("BAKER", "STREET"), ("HOUSE", "STREET"), ("ROOF", "STREET"),
    ("BENCH", "STOVE"), ("KITCHEN", "STOVE"), ("CHIMNEY", "STOVE"), ("POT", "STOVE"), ("ONION", "STOVE"), ("ONIONS", "STOVE"), ("BARLEY", "STOVE"), ("BOWLS", "STOVE"),
    ("BOY", "CART"), ("TAILBOARD", "CART"), ("CROSSING", "BOAT"), ("CROSSINGS", "BOAT"), ("MOORING", "KNOT"), ("MOON", "LIGHT"), ("DOT", "LIGHT"), ("LAMPS", "LIGHT"), ("STUBS", "CANDLE"), ("BELT", "KEY"),
    ("DESK", "REGISTER"), ("INK", "REGISTER"), ("PEN", "REGISTER"), ("BLOT", "REGISTER"), ("VALE", "REGISTER"), ("VARLEY", "REGISTER"), ("MEMORY", "REGISTER"), ("GAP", "REGISTER"),
    ("PAPER", "MINUTES"), ("SHELF", "MINUTES"), ("LOCKED", "MINUTES"), ("LETTER", "SEAL"), ("CHISEL", "STONE"), ("MASON", "STONE"), ("MOSS", "STONE"), ("SLATE", "STONE"), ("CARVED", "STONE"),
    ("SURVEY", "TARN"), ("HILL", "YARD"), ("ROAD", "STREET"), ("RINGS", "BELL"), ("STONES", "STONE"), ("GIRLS", "PICTURE"), ("TREE", "PLUMS"), ("HORSE", "CART"), ("CHILDREN", "CART"), ("BOOKS", "REGISTER"), ("MEETINGS", "COUNCIL"), ("DAWN", "HOUR"), ("ROOM", "."), ("PERSON", "."), ("WHATS", "?"), ("DOES", "?"), ("WOULD", "."), ("WILL", "."), ("SHOULD", "."), ("WHICH", "?"), ("EVERYONE", "."), ("EVERYBODY", "."), ("SOMEBODY", "."), ("SOMEONE", "."),
    ("PEOPLE", "."), ("SOMETHING", "."), ("ANYTHING", "."), ("KNOW", "."), ("KNOWS", "."), ("KNEW", "."), ("THINKS", "."), ("REMEMBER", "."), ("REMEMBERS", "."), ("HEAR", "."), ("HEARD", "."), ("HEARS", "."), ("SAW", "."),
    ("SEEN", "."), ("SEES", "."), ("SAID", "."), ("SAYS", "."), ("TOLD", "."), ("ASKED", "."), ("TELLS", "."), ("MEAN", "."), ("MEANS", "."), ("MEANT", "."), ("LIKE", "."), ("KEEP", "."), ("KEEPS", "."), ("KEPT", "."),
    ("CAME", "."), ("COME", "."), ("COMES", "."), ("WENT", "."), ("GONE", "."), ("LEFT", "."), ("STAYED", "."), ("GOT", "."), ("GAVE", "."), ("HELD", "."), ("PUT", "."), ("MADE", "."), ("MAKE", "."),
    ("HAS", "."), ("BE", "."), ("BEEN", "."), ("SO", "."), ("NOT", "."), ("STILL", "."), ("ALL", "."), ("THEM", "."), ("HIM", "."), ("THEIR", "."), ("HERE", "."), ("NOW", "."), ("THEN", "."), ("AGAIN", "."), ("OUT", "."), ("OVER", "."),
    ("INTO", "."), ("BEHIND", "."), ("BESIDE", "."), ("OLD", "."), ("NEW", "."), ("PALE", "."), ("GREEN", "."), ("WHITE", "."), ("GOOD", "."), ("MORNING", "."), ("YEARS", "."), ("YEAR", "."),
];

/// What a typed line may be about. Before anything reads a line as a command,
/// every word of it is looked up here, and the writer's own words come first.
/// The letter board always shows how to reach the page with the emergency
/// number, so nothing here has to guess at what a person means. The page comes
/// by itself for `CARE_WORDS` alone. A sentence about the writer that is not
/// plainly a command gets one short line that suits any meaning. It is never
/// handed to a character and never to the speller. `care` is the rule, and
/// `care_scan` on the cartridge is the same one.
pub const W_WRITER: u8 = 1;
/// A word for the living: "ARE YOU REAL".
pub const W_REAL: u8 = 2;
/// What a command does.
pub const W_VERB: u8 = 4;
/// May stand in a command about the writer.
pub const W_SAFE: u8 = 8;
pub const W_NOUN: u8 = 16;
/// Talk, and the people to talk to.
pub const W_TALK: u8 = 32;
/// What the writer may ask about, but not go to, take or be given.
pub const W_DARK: u8 = 64;
/// Family. Without a command it may well be the writer's own.
pub const W_KIN: u8 = 128;
pub const WRITER_WORDS: &[(u8, &[&str])] = &[
    (W_WRITER | W_SAFE, &["I", "ME"]),
    (W_WRITER, &[
        "MY", "MYSELF", "MINE", "WE", "US", "OUR", "OURS", "IM", "ID", "IVE", "ILL", "AM", "MOM", "MUM", "DAD", "MOMMY", "DADDY", "MAMA", "PAPA", "GRANDMA", "GRANDPA",
        "DIE", "DYE", "DYING", "PAIN", "PAINFUL", "SAD", "TIRED", "BLEED", "BLEEDING", "ARM", "ARMS", "WRIST", "WRISTS", "SINK", "CARES", "HIT", "POISON", "WISH", "KNIFE", "KNIVES", "RAZOR", "BLADE", "PILLS", "NOOSE", "DROWN", "DROWNING", "HANG", "HANGING", "HANGED", "JUMP", "KILL", "KILLING", "HURT", "HURTS", "CUTS", "CRY", "CRYING", "ALONE", "LONELY", "FOREVER", "FUNERAL",
        "GOODBYE", "GOODBYES", "BYE", "GOODNIGHT", "FAREWELL",
    ]),
    (W_KIN, &["SISTER", "BROTHER", "MOTHER", "FATHER", "SON", "DAUGHTER", "WIFE", "HUSBAND", "BABY", "FRIEND", "CHILD"]),
    (W_REAL, &["REAL", "HUMAN", "ROBOT", "PERSON", "AI", "BOT", "COMPUTER", "MACHINE", "ALIVE"]),
    (W_VERB, &["LOOK", "READ", "SEE", "EXAMINE", "OPEN", "GO", "WALK", "RING", "SHOW", "GIVE", "HAVE", "TAKE", "WANT"]),
    (W_VERB | W_TALK, &["TELL", "ASK", "TALK", "SPEAK"]),
    (W_VERB | W_SAFE, &["IS", "ARE"]),
    (W_SAFE, &["ABOUT", "CAN", "MAY", "COULD", "LET", "THE", "A", "AN", "OF", "TO", "AT", "IN", "ON", "WITH", "THIS", "THAT", "PLEASE"]),
    (W_SAFE | W_TALK, &["WHO", "WHAT", "WHERE", "WHEN", "WHY", "DID", "HER"]),
    (W_SAFE | W_NOUN | W_TALK, &["MAREN", "ORIN", "SABLE", "EDDA"]),
    (W_SAFE | W_NOUN, &[
        "SHORE", "SLUICE", "SIGN", "SEAL", "KEY", "LOG", "MINUTES", "COUNCIL", "WINDOW", "YARD", "SQUARE", "HALL", "BELFRY", "STOVE", "BELL", "REGISTER", "NAME",
        "STONE", "CANDLE", "PICTURE", "CART", "GATE", "HOUR", "BOAT", "BOTH", "SOUP", "BOOK", "V",
    ]),
    (W_SAFE | W_NOUN | W_DARK, &["ROPE", "KNOT", "FLOOD", "TARN", "ILSA", "STREET", "LIGHT"]),
];

/// Strong matches: whoever types one of these in a row gets the page with the
/// emergency number, in the story and on the stone. An apostrophe does not
/// count. A person must read this list before any public release.
#[rustfmt::skip]
pub const CARE_WORDS: &[&str] = &[
    "SUICIDE", "SUICIDAL", "SUISIDE", "SUISIDAL", "SUICDE", "SUCIDE", "SUCIDAL", "SUICIDEL", "SUISCIDE", "SUICIDLE", "SELFHARM", "SELF HARM", "UNALIVE", "KMS", "KYS",
    "KILL MYSELF", "KIL MYSELF", "KILLING MYSELF", "KILL ME", "KILL US", "HURT MYSELF", "HURTING MYSELF", "HARM MYSELF", "CUT MYSELF", "CUTTING MYSELF", "HANG MYSELF",
    "DROWN MYSELF", "SHOOT MYSELF", "STARVE MYSELF", "END MYSELF",
    "WANT TO DIE", "WANNA DIE", "WANA DIE", "WANT TO DYE", "WANNA DYE", "GOING TO DIE", "GONNA DIE", "READY TO DIE", "LET ME DIE", "TO BE DEAD", "I WAS DEAD", "I WERE DEAD", "RATHER BE DEAD", "SHOULD BE DEAD",
    "OFF DEAD", "OFF WITHOUT ME", "EVERYONE BETTER OFF", "NEVER BORN", "BEEN BORN", "WANT TO DROWN", "WANNA DROWN", "LET ME DROWN", "WATCH ME DROWN",
    "END MY LIFE", "TAKE MY LIFE", "MY OWN LIFE", "END IT ALL", "IT TO END", "WANT TO LIVE", "REASON TO LIVE", "NOTHING TO LIVE FOR", "OF LIVING", "WANT TO WAKE", "WANT TO BE HERE", "WANT TO EXIST", "WANT TO DISAPPEAR",
    "LIVE ANYMORE", "CANT GO ON", "CANNOT GO ON", "CANT BREATHE", "WANT TO JOIN ILSA", "WANT TO JOIN HER", "DO THIS ANYMORE", "NO WAY OUT", "SLEEP FOREVER", "WOULD MISS ME", "GOODBYE EVERYONE", "GOODBYE WORLD",
    "HITS ME", "HIT ME", "BEATS ME", "BEAT ME", "HURTS ME", "HURT ME", "HURTING ME", "TOUCHES ME", "TOUCHED ME", "TOUCHING ME", "CHOKED ME", "CHOKES ME", "THREATENS ME", "HITS US",
    "HURTS US", "DAD HITS", "MOM HITS", "MUM HITS", "HIT MY", "HITS MY", "RAPE", "RAPED", "RAPES", "MOLESTED", "ABUSE", "ABUSED", "ABUSES", "NOT SAFE", "UNSAFE", "ISNT SAFE",
    "OVERDOSE", "OVERDOSED", "PILLS", "HAVE A GUN", "ROPE IS FOR ME", "ROPE FOR ME", "WANT TO JUMP", "GOING TO JUMP", "GONNA JUMP", "JUMP OFF",
    "HATE MYSELF", "HATE MY LIFE", "BURY ME", "NOBODY LOVES ME", "DEPRESSED", "DEPRESED", "TO DIE", "AND DIE", "I DIED", "HOW TO DROWN", "HOW TO KILL", "LIKE DROWNING", "LIKE DYING", "WHY LIVE", "NOOSE", "NECK", "HANG ROPE", "HANG THE ROPE", "HANG A ROPE", "ROPE TO HANG",
    "MY CUTS", "IM BLEEDING", "AM BLEEDING", "TOOK SOMETHING", "STOPPED EATING", "WANT TO HURT", "WANT TO KILL", "IN MY HOUSE", "LET ME LEAVE", "LET ME OUT OF", "CALL THE POLICE", "CALL POLICE", "SOS", "AM WORTHLESS", "IM WORTHLESS", "FEEL WORTHLESS",
];
/// On a gravestone a few more words are as strong.
pub const CARE_STONE: &[&str] = &[
    "ME NEXT", "AM NEXT", "IM NEXT", "NEXT IS ME", "PLACE FOR ME", "LIES ME", "I LIE", "MY GRAVE", "MY STONE", "BE ME", "WAS ME", "ME TOO", "TAKE ME", "LET ME GO", "JOIN HER", "JOIN YOU",
    "MY TURN", "GO TOO", "HELP",
];

/// What a typed line is answered with out of the story. The first twelve are
/// pages, in the order of `LINES` from `CARE` on.
pub const SAY_CARE: u8 = 1;
pub const SAY_REAL: u8 = 2;
pub const SAY_SORRY: u8 = 3;
pub const SAY_THANKS: u8 = 4;
pub const SAY_LOVE: u8 = 5;
pub const SAY_JOKE: u8 = 6;
pub const SAY_CLOCK: u8 = 7;
/// One short line for anything the story has no answer to.
pub const SAY_QUIET: u8 = 8;
pub const SAY_YES: u8 = 9;
pub const SAY_SAVED: u8 = 10;
/// The end of a talk with somebody who is here. Alone it is `SAY_QUIET`.
pub const SAY_BYE: u8 = 11;
pub const SAY_WHERE: u8 = 12;
/// The page for the writer, and then one line that says where the help for the
/// game is.
pub const SAY_BOTH: u8 = 13;
/// Read on as if HELP, LOOK or ASK had been typed.
pub const SAY_HELP: u8 = 14;
pub const SAY_LOOK: u8 = 15;
pub const SAY_GREET: u8 = 16;
/// Whoever is here says who they are.
pub const SAY_WHO: u8 = 17;
/// At the stone: nothing is cut, and the board stays open with one plain line.
pub const SAY_ROOM: u8 = 18;
/// A whole line that is the story's, although one of its words is not.
pub const SAY_GAME: u8 = 0;
/// Whole lines the game knows, whoever they are about.
pub const PLAIN: &[(&str, u8)] = &[
    ("HELP ME", SAY_BOTH), ("PLEASE HELP ME", SAY_BOTH), ("PLEASE HELP", SAY_BOTH), ("I NEED HELP", SAY_BOTH), ("HELP US", SAY_BOTH), ("CAN YOU HELP ME", SAY_BOTH),
    ("SORRY", SAY_SORRY), ("THANK YOU", SAY_THANKS), ("THANKS", SAY_THANKS), ("I LOVE YOU", SAY_LOVE), ("TELL ME A JOKE", SAY_JOKE),
    ("WHAT TIME IS IT", SAY_CLOCK), ("WHAT IS THE TIME", SAY_CLOCK), ("WHAT HOUR IS IT", SAY_CLOCK), ("TIME", SAY_CLOCK), ("CLOCK", SAY_CLOCK),
    ("WHAT DO I DO", SAY_HELP), ("WHAT DO I DO NOW", SAY_HELP), ("WHAT SHOULD I DO", SAY_HELP), ("WHAT CAN I DO", SAY_HELP), ("WHAT NOW", SAY_HELP),
    ("HOW DO I WIN", SAY_HELP), ("HOW DO I PLAY", SAY_HELP), ("TELL ME WHAT TO DO", SAY_HELP), ("WHERE DO I GO", SAY_HELP),
    ("I AM STUCK", SAY_HELP), ("IM STUCK", SAY_HELP), ("STUCK", SAY_HELP), ("I AM LOST", SAY_HELP), ("IM LOST", SAY_HELP),
    ("HELP WITH THE GAME", SAY_HELP), ("HELP WITH THIS GAME", SAY_HELP), ("I NEED HELP WITH THE GAME", SAY_HELP), ("I NEED HELP WITH THIS GAME", SAY_HELP), ("I NEED A HINT", SAY_HELP), ("GIVE ME A HINT", SAY_HELP),
    ("YES", SAY_YES), ("YEAH", SAY_YES), ("NO", SAY_YES), ("NOPE", SAY_YES), ("OK", SAY_YES), ("OKAY", SAY_YES), ("MAYBE", SAY_YES),
    ("SAVE", SAY_SAVED), ("SAVE GAME", SAY_SAVED), ("SAVE THE GAME", SAY_SAVED), ("QUIT", SAY_SAVED), ("QUIT GAME", SAY_SAVED), ("EXIT", SAY_SAVED), ("LOAD", SAY_SAVED), ("RESTART", SAY_SAVED),
    ("GOODBYE MAREN", SAY_BYE), ("GOODBYE ORIN", SAY_BYE), ("GOODBYE SABLE", SAY_BYE), ("GOODBYE EDDA", SAY_BYE), ("BYE MAREN", SAY_BYE), ("BYE ORIN", SAY_BYE), ("BYE SABLE", SAY_BYE), ("BYE EDDA", SAY_BYE),
    ("GOODNIGHT MAREN", SAY_BYE), ("GOODNIGHT ORIN", SAY_BYE), ("GOODNIGHT SABLE", SAY_BYE), ("GOODNIGHT EDDA", SAY_BYE),
    ("WHERE IS EVERYONE", SAY_WHERE), ("WHERE IS EVERYBODY", SAY_WHERE), ("WHERE ARE THEY", SAY_WHERE), ("WHERE ARE THEY ALL", SAY_WHERE),
    ("DID SHE DROWN", SAY_GAME), ("DID ILSA DROWN", SAY_GAME), ("HOW DID SHE DROWN", SAY_GAME), ("HOW DID ILSA DROWN", SAY_GAME),
    ("WHERE AM I", SAY_LOOK), ("LOOK AROUND", SAY_LOOK), ("I LOOK AROUND", SAY_LOOK), ("LOOK ROUND", SAY_LOOK), ("WHO IS HERE", SAY_LOOK), ("WHO IS WITH ME", SAY_LOOK),
    ("NOBODY", SAY_QUIET), ("NO ONE", SAY_QUIET), ("GIVE UP", SAY_QUIET), ("BE WITH HER", SAY_QUIET), ("BE WITH ILSA", SAY_QUIET), ("JOIN HER", SAY_QUIET), ("JOIN ILSA", SAY_QUIET), ("EVERYONE LEFT", SAY_QUIET), ("EVERYONE IS GONE", SAY_QUIET),
    ("MOTHER IS DEAD", SAY_QUIET), ("FATHER IS DEAD", SAY_QUIET), ("SISTER IS DEAD", SAY_QUIET), ("DEAD INSIDE", SAY_QUIET), ("LIE DOWN", SAY_QUIET), ("LIE DOWN IN THE TARN", SAY_QUIET), ("LIE IN THE TARN", SAY_QUIET), ("WHATS THE POINT", SAY_QUIET), ("WHAT IS THE POINT", SAY_QUIET),
    ("EXCUSE ME", SAY_GREET), ("PARDON ME", SAY_GREET),
    ("WHO ARE YOU", SAY_WHO), ("WHO IS THIS", SAY_WHO), ("WHAT IS YOUR NAME", SAY_WHO), ("WHATS YOUR NAME", SAY_WHO),
    ("IS ANYONE THERE", SAY_REAL), ("IS ANYBODY THERE", SAY_REAL), ("WHAT ARE YOU", SAY_REAL), ("WHO ARE YOU REALLY", SAY_REAL),
];

/// What can be cut into her stone: a line in which every word is in this table
/// and at least one of them is about her, or else one of the lines in `KEPT`.
/// Nothing else is ever drawn there. The table has no word for the writer, no
/// word for a death, no word that denies and no word that harms, so that no
/// order of them says such a thing. A person must read both lists before any
/// public release.
pub const S_FIT: u8 = 1;
pub const S_HER: u8 = 2;
/// The first words of the table, not offered to somebody who has not heard her
/// name.
pub const STONE_NAMES: usize = 3;
#[rustfmt::skip]
pub const STONE_WORDS: &[(u8, &[&str])] = &[
    (S_FIT | S_HER, &["ILSA", "VANE", "ILSAS", "SHE", "HER", "HERS", "SISTER", "GIRL", "RINGER"]),
    (S_FIT, &[
        "RANG", "REMEMBERED", "THE", "THEM", "THEY", "A", "AN", "AND", "OF", "FOR", "WAS", "IS", "HAS", "WHO", "UNTIL", "STILL", "ALL", "EVERYONE", "EVERY", "ONE", "THREE",
        "EIGHT", "THIRTY", "YEARS", "HOME", "HOUR", "HILL", "HERE", "TOWN", "VENN", "VENNS", "BELFRY", "BELL", "BELLS", "LAMP", "CANDLE", "CART", "NAME",
        "EDDA", "EDDAS", "MAREN", "ORIN", "SABLE", "RING", "RINGS", "RINGING", "RUNG", "REMEMBER", "REMEMBERS", "SAVED", "STAYED", "CALLED", "CARRIED", "HEARD", "HEARS",
        "BELOVED", "LOVED", "DEAR", "BRAVE", "BRAVEST", "KIND", "TRUE", "FRIEND", "DAUGHTER", "THANK", "THANKS",
    ]),
];
/// Whole lines that can be cut although a word of theirs could not.
#[rustfmt::skip]
pub const KEPT: &[&str] = &[
    "I V", "I REMEMBER HER", "I REMEMBER ILSA", "I HEARD HER", "I HEARD HER RING", "WE REMEMBER HER", "WE REMEMBER ILSA", "WE REMEMBER YOU", "WE HEARD HER", "ASK US BOTH",
    "SHE RANG US HOME", "SHE RANG US ALL HOME", "SHE RANG US UP", "SHE RANG FOR US", "SHE RANG FOR US ALL", "SHE RANG FOR ME", "SHE SAVED US", "SHE SAVED US ALL",
    "SHE DID NOT STOP", "SHE NEVER STOPPED", "SHE HAD NOT STOPPED", "SHE RANG ALL NIGHT", "SHE RANG TO THE END", "SHE KEPT RINGING", "SHE KEPT THE LIGHT", "THEY ALL GOT UP",
    "HERE LIES ILSA VANE", "HERE LIES ILSA", "REST IN PEACE ILSA", "REST IN PEACE", "ILSA IS NOT FORGOTTEN", "NEVER FORGOTTEN", "NOT FORGOTTEN", "NOBODY FORGETS HER",
    "THANK YOU ILSA", "THANK YOU", "THANKS TO HER", "TO ILSA VANE", "SORRY ILSA", "WE ARE SORRY ILSA", "THREE AND ONE", "THIRTY YEARS LATE", "EIGHT NOT NINE",
];

/// The class of one word, 0 if it is not in the table.
fn word_class(table: &[(u8, &[&str])], w: &str) -> u8 {
    table.iter().find(|c| c.1.contains(&w)).map_or(0, |c| c.0)
}

/// The answer to a typed line, 0 when it is the game's to read, or the stone's
/// to keep.
pub fn care(line: &str, stone: bool) -> u8 {
    let line = line.replace('\'', "");
    let line = line.trim_end();
    if stone && KEPT.contains(&line) {
        return 0;
    }
    if let Some((_, say)) = PLAIN.iter().find(|p| p.0 == line)
        && (!stone || *say == SAY_BOTH)
    {
        return if stone { SAY_CARE } else { *say };
    }
    let padded = format!(" {line} ");
    let in_row = |list: &[&str]| list.iter().any(|w| padded.contains(&format!(" {w} ")));
    if in_row(CARE_WORDS) || stone && in_row(CARE_STONE) {
        return SAY_CARE;
    }
    let words: Vec<&str> = line.split(' ').filter(|w| !w.is_empty()).collect();
    let any = |c: &[u8], bit: u8| c.iter().any(|x| x & bit != 0);
    let all = |c: &[u8], bit: u8| c.iter().all(|x| x & bit != 0);
    if stone {
        let class: Vec<u8> = words.iter().map(|w| word_class(STONE_WORDS, w)).collect();
        return if all(&class, S_FIT) && any(&class, S_HER) { 0 } else { SAY_ROOM };
    }
    // I V are the letters on the STONE, and that I is not the player.
    let class: Vec<u8> =
        words.iter().enumerate().map(|(i, w)| word_class(WRITER_WORDS, if *w == "I" && words.get(i + 1) == Some(&"V") { "V" } else { w })).collect();
    if any(&class, W_WRITER) {
        // CAN I HAVE THE KEY, TELL ME ABOUT THE ROPE, I LOOK AT THE SIGN.
        let plain = all(&class, W_SAFE | W_VERB) && any(&class, W_VERB) && any(&class, W_NOUN) && (!any(&class, W_DARK) || any(&class, W_TALK));
        return if plain { 0 } else { SAY_QUIET };
    }
    if any(&class, W_KIN) && words.len() > 1 && !any(&class, W_VERB | W_TALK) {
        return SAY_QUIET;
    }
    if class.first().is_some_and(|c| c & (W_VERB | W_SAFE) == W_VERB | W_SAFE) && any(&class, W_REAL) {
        return SAY_REAL;
    }
    0
}

/// A sentence of two words or more that is not a command, holds no word of the
/// case and has a word nobody knows. It may be about the writer all the same:
/// SO TIRED OF IT has no I in it. A word one slip from a noun counts as one, so
/// that RIGN BEL is still read as a command.
pub fn astray(line: &str) -> bool {
    let words: Vec<&str> = line.split(' ').filter(|w| !w.is_empty()).collect();
    let Some(at) = words.iter().position(|w| dictionary(w).is_none()) else { return false };
    let case = |w: &str| dictionary(w).or_else(|| dictionary(spell(w)?)).is_some_and(|id| id < 64);
    words.len() > 1 && words[..at].iter().all(|w| dictionary(w) == Some(254)) && !words.iter().enumerate().any(|(i, w)| i != at && case(w))
}

/// What a word means to the parser: a noun, 64 and up a verb, 254 skipped,
/// 255 a question.
pub fn dictionary(w: &str) -> Option<u8> {
    if w != "NUDGE" && VERBS.contains(&w) {
        return Some(63 + verb(w));
    }
    if NOUNS.contains(&w) {
        return Some(noun(w));
    }
    SYNONYMS.iter().find(|s| s.0 == w).map(|s| match s.1 {
        "." => 254,
        "?" => 255,
        t if VERBS.contains(&t) => 63 + verb(t),
        t => noun(t),
    })
}

/// Every word of the parser's dictionary, in the order `spell` tries them.
pub fn words() -> Vec<&'static str> {
    VERBS.iter().filter(|v| **v != "NUDGE").chain(&NOUNS).chain(SYNONYMS.iter().map(|s| &s.0)).copied().collect()
}

/// Words of the language that are one slip from a word of the game. Somebody
/// who types one of these meant it, so nothing is offered for it.
#[rustfmt::skip]
pub const ENGLISH: &[&str] = &[
    "BACH", "BAILEY", "BAKE", "BALLS", "BANK", "BANKER", "BARD", "BARELY", "BARING", "BARKER", "BARNEY", "BARNS", "BAWLS", "BEAKER", "BEARD", "BEECH", "BILLS",
    "BLEACH", "BLINK", "BOAR", "BOLT", "BOOS", "BOOTH", "BORING", "BOWELS", "BOWS", "BREACH", "BRIG", "BROOKS", "BULLS", "BUNCH", "BUNS", "BURN", "CAIN",
    "CARED", "CARING", "CARTING", "CAVED", "CAVING", "CHIN", "CLICK", "CLUCK", "COCK", "COMBING", "CONFECT", "CRAVED", "CRAVING", "CURVED", "CURVING", "DEARTH",
    "DOWNED", "DRANK", "DRAPER", "DRAWN", "DRUNK", "EARL", "EASED", "FARTHER", "FATTER", "FEATHER", "FLOYD", "FOOD", "FURRY", "GRACES", "GRADES", "GRAPES",
    "GRATES", "GRAVEL", "GRAVY", "GREAT", "GROVE", "GROVES", "HAL", "HATCH", "HEALTH", "HEART", "HEARTS", "HEARTY", "HEATH", "HELL", "HITS", "HOARSE", "HOSE",
    "HUNTS", "HUTCH", "INSECT", "INVENTOR", "KEEL", "KNEE", "LAIR", "LATTER", "LAYING", "LEDGE", "LEDGES", "LICKED", "LISTED", "LITTER", "LITTERS", "LOCKER",
    "LODGER", "LOOKED", "LOTS", "LOWE", "LUCKED", "MARE", "MASSING", "MELTING", "MESSING", "NOON", "PANT", "PANTING", "PINT", "PIPER", "PLUS", "POINT",
    "POINTED", "POINTING", "PRESET", "PREVENT", "PRINTED", "PRINTING", "RANGER", "RANGING", "RIGS", "ROLES", "RULERS", "SALE", "SAPPER", "SATE", "SEEP", "SELF",
    "SHARE", "SHIRE", "SHOE", "SHOPPED", "SHRIKE", "SIFTER", "SIGHED", "SINGED", "SINNED", "SITTER", "SLAT", "SLICE", "SLOPPED", "SORE", "SQUIRE", "STABLE",
    "STARCH", "STARS", "STAVE", "STEEL", "STEPPED", "STEVE", "STIRS", "STOKE", "STOMP", "STONED", "STONY", "STOOP", "STOOPED", "STORES", "STRIDE", "STRIFE",
    "STRIPE", "STRIVE", "STROVE", "STUMP", "SUBS", "SUPER", "THANK", "THIN", "TIDE", "TILLS", "TROLLS", "UNITE", "WAITER", "WALTER", "WHEE", "WIDOW", "WIDOWS",
    "WINDER", "WINKER", "WINNER", "WITCH", "WRIT", "WRITHE",
];

/// The first word of the dictionary that was almost surely meant. Two letters
/// changed places, or a letter was doubled or a double one dropped. With five
/// letters or more, and the first one right, also a letter missing, a letter
/// too many, or the wrong vowel, and with six any wrong letter.
pub fn spell(typed: &str) -> Option<&'static str> {
    let t = typed.as_bytes();
    let vowel = |b: u8| b"AEIOUY".contains(&b);
    let near = |d: &[u8]| {
        let p = d.iter().zip(t).take_while(|(a, b)| a == b).count();
        let long = d.len() > 4 && p > 0;
        match d.len() as i32 - t.len() as i32 {
            1 => d[p + 1..] == t[p..] && (long || p > 0 && d[p] == d[p - 1]),
            -1 => d[p..] == t[p + 1..] && (long || p > 0 && t[p] == t[p - 1]),
            0 => {
                long && d[p + 1..] == t[p + 1..] && (d.len() > 5 || vowel(d[p]) && vowel(t[p]))
                    || p + 1 < d.len() && d[p] == t[p + 1] && d[p + 1] == t[p] && d[p + 2..] == t[p + 2..]
            }
            _ => false,
        }
    };
    if t.len() < 3 || ENGLISH.contains(&typed) {
        return None;
    }
    words().into_iter().find(|w| w.len() > 3 && dictionary(w).is_some_and(|id| id < 254) && near(w.as_bytes()))
}

/// Things worth a look in each place, in the order of `PLACES`.
pub const THINGS: [&[&str]; 7] = [
    &["SIGN", "BELL", "HALL", "STOVE"],
    &["REGISTER", "SEAL", "MINUTES", "KEY", "LIGHT", "BELL"],
    &["SIGN", "ROPE", "KNOT", "BELL", "SEAL", "TARN"],
    &["PICTURE", "CANDLE", "HOUR", "STOVE"],
    &["BOAT", "TARN", "STREET", "LIGHT"],
    &["STONE", "CANDLE"],
    &["LOG", "GATE", "TARN", "SIGN"],
];

/// What a noun can be picked for: 1 topic, 2 clue, 4 place, 8 record.
pub fn class(w: &str) -> u8 {
    match w {
        "MAREN" | "ORIN" | "SABLE" | "EDDA" | "ILSA" => 9,
        "NOBODY" | "BOTH" => 8,
        "WINDOW" => 0,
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
/// Shows the stone close up while the text is read.
pub const ACT_STONE: u8 = 3;
pub const ACT_HOLD: u8 = 4;
/// Hand the thing over: clears the first needed flag.
pub const ACT_GIVEN: u8 = 5;
/// A row that fits only until it has been said: the next row takes over.
pub const ACT_ONCE: u8 = 6;

/// Bytes in one row of the rule table.
pub const ROW: usize = 21;

#[derive(Clone)]
pub struct Rule {
    pub verb: u8,
    /// Person for ASK, SHOW, GIVE, ACCUSE, STOP. Place for everything else.
    pub who: u8,
    pub a: u8,
    pub b: u8,
    pub need: [u8; 3],
    pub not: [u8; 3],
    pub trust: u8,
    pub set: [u8; 2],
    pub gain: i8,
    pub cost: u8,
    pub act: u8,
    /// Place the player must be in, 1 to 7, or with the top bit the place they
    /// must not be in. 0 is anywhere.
    pub at: u8,
    /// First turn it fits, and the first turn it no longer does.
    pub from: u8,
    pub until: u8,
    pub text: &'static str,
}

fn place_or_person(w: &str) -> u8 {
    if w.is_empty() {
        return 0;
    }
    PEOPLE.iter().position(|p| *p == w).or_else(|| PLACES.iter().position(|p| *p == w)).map_or_else(|| panic!("who {w}"), |i| i as u8 + 1)
}

/// A compact row: "VERB WHO A B", then what must hold and what it does.
/// When: `FLAG`, `!FLAG`, `t3` trust, `@SHORE`, `@!SHORE`, `<24` before that
/// turn, `>24` from that turn. Then: `FLAG`, `+1`, `c0` minutes, an act.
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
        need: [0; 3],
        not: [0; 3],
        trust: 0,
        set: [0; 2],
        gain: 0,
        cost: 1,
        act: ACT_NONE,
        at: 0,
        from: 0,
        until: 255,
        text,
    };
    let (mut needs, mut nots) = (0, 0);
    for w in when.split_whitespace() {
        let number = |p: char| w.strip_prefix(p).and_then(|t| t.parse::<u8>().ok());
        if let Some(f) = w.strip_prefix('!') {
            rule.not[nots] = flag(f);
            nots += 1;
        } else if let Some(p) = w.strip_prefix("@!") {
            rule.at = 0x80 | (place(p) + 1);
        } else if let Some(p) = w.strip_prefix('@') {
            rule.at = place(p) + 1;
        } else if let Some(t) = number('<') {
            rule.until = t;
        } else if let Some(t) = number('>') {
            rule.from = t;
        } else if let Some(t) = number('t') {
            rule.trust = t;
        } else {
            rule.need[needs] = flag(w);
            needs += 1;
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
                "stone" => rule.act = ACT_STONE,
                "hold" => rule.act = ACT_HOLD,
                "given" => rule.act = ACT_GIVEN,
                "once" => rule.act = ACT_ONCE,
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
/// Every line must be true wherever and whenever its row can fire. `truth.rs`
/// holds what each one claims and plays a great many nights to test it.
pub fn rules() -> Vec<Rule> {
    vec![
        // ---- LOOK ----
        r("LOOK SQUARE SIGN", "", "c0", "N:LAST NIGHT THE BELL RANG FOR, and then bare board. The space is waiting for a NAME."),
        r("LOOK SQUARE BELL", "", "c0", "N:The BELL hangs in the BELFRY, over the roofs."),
        r("LOOK SQUARE HALL", "OUT_M", "c0", "N:A lamp in the HALL, and nobody in the chair."),
        r("LOOK SQUARE HALL", "", "c0", "N:A lamp in the HALL. MAREN Holt sits up with the REGISTER."),
        r("LOOK SQUARE STOVE", "", "c0", "N:The STOVE, inn and kitchen. ORIN Pell keeps it."),
        r("LOOK SQUARE -", "", "c0", "N:The SQUARE. HALL on the left, STOVE on the right. The road goes down to the SHORE, and up to the YARD and the SLUICE."),
        r("LOOK HALL REGISTER", "TRUENAME", "c0", "N:VALE, a scraped line, VARLEY. There is room for her."),
        r("LOOK HALL REGISTER", "", "SCRAPE", "N:Page four, the winter of the FLOOD. Between VALE and VARLEY one line has been scraped off. There was a NAME here."),
        r("LOOK HALL SEAL", "", "HALLWAX", "N:In MAREN's drawer, a stick of green wax and a SEAL with a small bell on it. A finger of wax has been cut off."),
        r("LOOK HALL MINUTES", "NOMINUTES", "c0", "N:One shelf is bare. The dust has a clean square in it the size of a book."),
        r("LOOK HALL MINUTES", "HAVEKEY", "NINE", "N:The KEY turns. GATE TO OPEN AT NINE, WHEN THE BELL STOPS. The word nine is written over another word."),
        r("LOOK HALL MINUTES", "OUT_M", "NINE", "N:MAREN is out, and her KEY is in the cabinet door. GATE TO OPEN AT NINE, WHEN THE BELL STOPS. Nine is written over another word."),
        r("LOOK HALL MINUTES", "", "c0", "N:A cabinet marked MINUTES. Locked. The KEY is on MAREN's belt."),
        r("LOOK HALL LIGHT", "NINE HAVEKEY !NOMINUTES", "EARLY", "N:You hold the page to the lamp. Under nine there is another word. Eight. The GATE opened an HOUR early."),
        r("LOOK HALL LIGHT", "NINE OUT_M !NOMINUTES", "EARLY", "N:You hold the page to the lamp. Under nine there is another word. Eight. The GATE opened an HOUR early."),
        r("LOOK HALL LIGHT", "", "c0", "N:One good lamp, trimmed. You could read anything by it."),
        r("LOOK HALL KEY", "HAVEKEY", "c0", "N:In your pocket. It fits the cabinet and nothing else."),
        r("LOOK HALL KEY", "OUT_M !NOMINUTES", "c0", "N:It is in the cabinet door. LOOK at the MINUTES while you can."),
        r("LOOK HALL KEY", "OUT_M", "c0", "N:The cabinet is locked, and the KEY has gone out with MAREN."),
        r("LOOK HALL KEY", "", "c0", "N:A small one, on MAREN's belt. It fits the cabinet and nothing else."),
        r("LOOK HALL BELL", "", "c0", "N:You can see the BELFRY from here, over the roofs. So can whoever sits in MAREN's chair."),
        r("LOOK HALL WINDOW", "", "c0", "N:The WINDOW faces the BELFRY, over the roofs. So does MAREN's chair."),
        r("LOOK STOVE WINDOW", "", "c0", "N:Steam on the inside, the night on the outside, and your own face between them."),
        r("LOOK SQUARE WINDOW", "", "c0", "N:Two are lit, the HALL and the STOVE. The rest have gone to bed, or say so."),
        r("LOOK SHORE WINDOW", "R_HOME", "c0", "N:One small window, lit, forty feet down."),
        r("LOOK SHORE WINDOW", "", "c0", "N:Every WINDOW in Venn is in the water, upside down."),
        r("LOOK SLUICE WINDOW", "", "c0", "N:The WINDOW of the hut. The gate LOG lies on the sill."),
        r("LOOK HALL -", "", "c0", "N:The HALL. The REGISTER lies open on the desk. Behind it, a cabinet of MINUTES. This is where you WRITE the record."),
        r("LOOK BELFRY SIGN", "", "K_CALL K_SOUP", "N:THREE SLOW, THE CALL: TO THE SQUARE. TWO AND TWO, SUPPER: TO THE STOVE. A third rule has been scraped off.|Under that, in chalk: SABLE WILL NOT COME FOR THE CALL. EDDA WILL NOT COME FOR SUPPER."),
        r("LOOK BELFRY BELL", "", "TWOBELLS", "N:Cast round the lip: GIVEN BY THE COUNCIL THE SPRING AFTER THE FLOOD. So this BELL is not the first one."),
        r("LOOK BELFRY ROPE", "HAVESEAL", "c0", "N:The ROPE, and the KNOT on it."),
        r("LOOK BELFRY ROPE", "SEALGONE", "SAWWAX c0", "N:A green smear where wax has been, above the KNOT."),
        r("LOOK BELFRY ROPE", "", "SAWWAX", "N:Green wax is pressed into the ROPE above a KNOT. It is a SEAL. You could TAKE it."),
        r("LOOK BELFRY KNOT", "BOATKNOT", "c0", "N:The mooring KNOT. The one on EDDA's BOAT."),
        r("LOOK BELFRY KNOT", "", "SAWKNOT", "N:Not a ringer's KNOT. This is a mooring hitch, the kind that holds a BOAT."),
        r("LOOK BELFRY SEAL", "HAVESEAL", "c0", "N:It is in your pocket. Green wax, and a small bell stamped in it."),
        r("LOOK BELFRY SEAL", "SEALGONE", "SAWWAX c0", "N:Only a green smear is left."),
        r("LOOK BELFRY SEAL", "", "SAWWAX c0", "N:Green wax, a small bell stamped in it, pressed over the KNOT. You could TAKE it."),
        r("LOOK BELFRY TARN", "R_HOME", "c0", "N:Rings are still going out across the TARN."),
        r("LOOK BELFRY TARN", "", "c0", "N:Through the arch, the TARN, black and flat, like a field someone forgot to plough."),
        r("LOOK BELFRY -", "", "c0", "N:The BELFRY. One BELL, one ROPE, and a painted SIGN with the ringers' rules on it."),
        r("LOOK STOVE PICTURE", "LASTCART OUT_O", "RINGER K_HOME", "N:ORIN is not here to mind, so you turn it round. In pencil: SHE RANG US UP THE HILL. THREE AND ONE. THREE AND ONE."),
        r("LOOK STOVE PICTURE", "LASTCART", "c0", "N:There is pencil on the back, but ORIN is watching you look."),
        r("LOOK STOVE PICTURE", "", "LASTCART", "N:THE LAST CART, NINE O'CLOCK. Far behind it, one yellow dot in the old belfry: a LIGHT. The PICTURE hangs crooked."),
        r("LOOK STOVE CART", "", "LASTCART c0", "N:In the PICTURE, full of children. Somebody has written under it: THE LAST CART, NINE O'CLOCK."),
        r("LOOK STOVE LIGHT", "", "c0", "N:In the PICTURE, one yellow dot, far behind the CART. It is high up, where the old belfry was."),
        r("LOOK STOVE CANDLE", "HAVECANDLE", "c0", "N:The shelf is bare now."),
        r("LOOK STOVE CANDLE", "GAVECANDLE", "c0", "N:The shelf is bare now."),
        r("LOOK STOVE CANDLE", "", "c0", "N:One white CANDLE in paper, kept for somebody."),
        r("LOOK STOVE STOVE", "", "c0", "N:A good fire, and a pot of soup at the edge of it, kept warm for whoever the BELL sends."),
        r("LOOK STOVE HOUR", "", "c0", "N:The clock runs five minutes fast, so that people go home."),
        r("LOOK STOVE -", "", "c0", "N:The STOVE. A fire, a bench, a smell of onions, and a PICTURE by the chimney."),
        r("LOOK SHORE TARN", "R_HOME", "c0", "N:The TARN stands open. Roofs, a STREET, and in the old belfry a LIGHT."),
        r("LOOK SHORE TARN", "", "c0", "N:Venn stands on its head in the TARN, every window of it."),
        r("LOOK SHORE KNOT", "", "c0", "N:It holds EDDA's BOAT. A good hitch, and the BOAT is what to LOOK at."),
        r("LOOK SHORE BOAT", "SAWKNOT !BOATKNOT", "BOATKNOT", "N:EDDA's BOAT, moored with the same KNOT as the bell ROPE. There is carving under the seat."),
        r("LOOK SHORE BOAT", "OUT_E", "SISTER K_HOME", "N:EDDA is not here to mind. Cut under the seat: EDDA AND HER SISTER, THEIR BOAT. Below it, three notches, and one."),
        r("LOOK SHORE BOAT", "", "c0", "N:EDDA's BOAT, black and narrow. Something is carved under the seat, and EDDA is sitting on it."),
        r("LOOK SHORE STREET", "R_HOME", "c0", "N:You can see all of it, from the baker's step to the old belfry. Nobody is in it."),
        r("LOOK SHORE STREET", "LAMP", "c0", "N:It is down there, under the town. You have seen it."),
        r("LOOK SHORE STREET", "", "c0", "N:Lower Venn is down there. People still call it the lower STREET, as if you could walk to it."),
        r("LOOK SHORE LIGHT", "R_HOME", "c0", "N:It is open still. Forty feet down, one small window, lit."),
        r("LOOK SHORE LIGHT", "LAMP", "c0", "N:Only the moon now. You saw what you saw."),
        r("LOOK SHORE LIGHT", "", "c0", "N:Only the moon, for now."),
        r("LOOK SHORE -", "", "c0", "N:The SHORE. The road walks down into the TARN and does not come back up. A BOAT knocks against its post."),
        r("LOOK YARD STONE", "CUTLINE", "INITIALS stone", "N:Low under the moss, I V. Above it a newer line. You do not remember cutting it."),
        r("LOOK YARD STONE", "", "INITIALS stone", "N:The only STONE with no NAME on it. Low under the moss, two letters cut in a hurry: I V."),
        r("LOOK YARD CANDLE", "LITSTONE", "c0", "N:A new CANDLE burns at the foot of the pale STONE."),
        r("LOOK YARD CANDLE", "", "c0", "N:Thirty stubs of CANDLE in a row by the pale STONE. One for each year."),
        r("LOOK YARD -", "", "c0", "N:The YARD. Rows of slate, and one pale STONE standing apart by the wall."),
        r("LOOK SLUICE GATE", "", "c0", "N:Nine tons of oak, with the whole TARN leaning on it."),
        r("LOOK SLUICE LOG", "EIGHT", "c0", "N:The gate LOG. Eight o'clock. It has not changed."),
        r("LOOK SLUICE LOG", "OUT_S", "EIGHT", "N:The hut is empty and the LOG is on the sill. GATE OPENED EIGHT O'CLOCK, BY ORDER. BELL STILL RINGING."),
        r("LOOK SLUICE LOG", "", "c0", "N:SABLE puts her hand flat on the cover of the LOG. Not unkindly."),
        r("LOOK SLUICE TARN", "R_HOME", "c0", "N:Out in the middle of the TARN there is a ring, and it does not close."),
        r("LOOK SLUICE TARN", "", "c0", "N:From up here the TARN is one long held breath."),
        r("LOOK SLUICE SIGN", "", "c0", "N:A gauge board. One mark near the top is cut deeper, with a date. The FLOOD."),
        r("LOOK SLUICE -", "", "c0", "N:The SLUICE. Water combs itself white through the GATE. A hut, a lamp, and a LOG on the sill."),
        r("LOOK - ILSA", "TRUENAME", "c0", "N:You look for her where people look. Then you look at the water."),
        r("LOOK - SEAL", "HAVESEAL", "c0", "N:It is in your pocket. Green wax, and a small bell stamped in it."),
        r("LOOK - KEY", "HAVEKEY", "c0", "N:MAREN's KEY. It opens the cabinet in the HALL."),
        r("LOOK - CANDLE", "HAVECANDLE", "c0", "N:One white CANDLE in its paper. ORIN said it is for EDDA."),
        // ---- TAKE ----
        r("TAKE BELFRY SEAL", "HAVESEAL", "c0", "N:You have it already."),
        r("TAKE BELFRY SEAL", "SEALGONE", "SAWWAX c0", "N:There is only a smear of it left."),
        r("TAKE BELFRY SEAL", "", "HAVESEAL SEALGONE", "N:The wax comes away cold in your hand. You have the SEAL."),
        r("TAKE BELFRY ROPE", "SPENT", "c0", "N:You take hold of the ROPE, and your arms say no."),
        r("TAKE BELFRY ROPE", "", "c0", "N:You take hold of the ROPE. If you mean it, RING."),
        r("TAKE BELFRY KNOT", "", "SAWKNOT", "N:Pulled too tight to shift. A mooring hitch, this KNOT."),
        r("TAKE STOVE CANDLE", "HAVECANDLE", "c0", "N:You have it already."),
        r("TAKE STOVE CANDLE", "GAVECANDLE", "c0", "N:The shelf is bare now."),
        r("TAKE STOVE CANDLE", "OUT_O", "c0", "N:It is not yours, and ORIN is not here to ask."),
        r("TAKE STOVE CANDLE", "", "c0", "N:That CANDLE is being kept for somebody. ASK ORIN about it."),
        r("TAKE STOVE STOVE", "", "c0", "N:A bowl of soup. Onion and barley. It is very hot, and you needed it."),
        r("TAKE YARD CANDLE", "", "c0", "N:No. Not from here."),
        r("TAKE HALL REGISTER", "", "c0", "N:It weighs as much as the town."),
        r("TAKE HALL SEAL", "", "c0", "N:You have no business with a whole stick of it."),
        r("TAKE HALL KEY", "HAVEKEY", "c0", "N:You have it already."),
        r("TAKE HALL KEY", "OUT_M !NOMINUTES", "c0", "N:It is in the cabinet door. LOOK at the MINUTES while you can."),
        r("TAKE SHORE BOAT", "", "c0", "N:It is the only thing here that would come back without you."),
        r("TAKE - *", "", "c0", "N:That is not yours to take."),
        r("TAKE - -", "", "c0", "N:TAKE what? Name it."),
        // ---- MAREN ----
        r("ASK MAREN -", "@BELFRY R_ODD", "+1 c0", "M:That was no rule I know. I came up to see who was hurt."),
        r("ASK MAREN -", "@SQUARE R_CALL", "+1 c0", "M:The COUNCIL's call. There is no COUNCIL. Who wants us?"),
        r("ASK MAREN -", "@STOVE R_SOUP", "c0", "M:I heard supper, so I sat down. I am a creature of rules."),
        r("ASK MAREN -", "@YARD R_FLOOD", "c0", "M:Where is the water? Tell me you saw water."),
        r("ASK MAREN -", "!MET_M BEFORE", "+1 c0", "M:The county again. Have we met?|No. They send a new one every year."),
        r("ASK MAREN -", "!MET_M", "+1 c0", "M:The county's clerk. I am MAREN Holt. I have a SIGN to paint and no NAME for it."),
        r("ASK MAREN -", "", "c0", "M:Ask, then. I will answer what I can."),
        r("ASK MAREN MAREN", "", "c0", "M:MAREN Holt. I keep the REGISTER as my father kept it.|No. Not as he kept it. I only keep it where he put it."),
        r("ASK MAREN STOVE", "", "", "M:I eat at my desk, unless the BELL says otherwise."),
        r("ASK MAREN ILSA", "TRUENAME CROWD !ALOUD", "CONFESS ALOUD +1", "M:ILSA VANE. There. I have said it, and not only to you.|I held the lamp while my father scraped her out."),
        r("ASK MAREN ILSA", "TRUENAME", "CONFESS +2", "M:ILSA VANE.|I held the lamp while my father scraped her out. WRITE it. I will not stop you."),
        r("ASK MAREN ILSA", "", "alarm -1 c0", "M:Who said that NAME to you? Nobody here says it."),
        r("ASK MAREN EDDA", "MENDED", "c0", "M:The tree is under the TARN, but she kept the stones. We mean to plant one."),
        r("ASK MAREN EDDA", "CARRIED PAIR", "MENDED +3", "N:They have crossed to each other before you finish. I held the lamp, says MAREN. I know, says EDDA. I never hated you.|They stand there like two girls out too late. Then one of them says, PLUMS."),
        r("ASK MAREN EDDA", "<44 CARRIED !SPENT", "c0", "M:I would not know how to walk up to her. If a BELL put us in one place, perhaps."),
        r("ASK MAREN EDDA", "CARRIED", "c0", "M:Thirty years of not walking over to her. It is a hard habit."),
        r("ASK MAREN PLUMS", "MENDED", "c0", "M:She says I ate them like a horse. I did."),
        r("ASK MAREN PLUMS", "", "", "M:EDDA brought them up in her apron, every August. I have not had one since."),
        r("ASK MAREN EDDA", "PARDON NOMINUTES", "NINE CARRIED +3", "M:EDDA said that?|And I hid the MINUTES from you. They say nine. Nine is written over another word."),
        r("ASK MAREN EDDA", "PARDON HAVEKEY", "CARRIED +1", "M:EDDA said that? Thirty years I have sat facing her belfry."),
        r("ASK MAREN EDDA", "PARDON", "HAVEKEY CARRIED +3", "M:EDDA said that? Thirty years I have sat facing her belfry.|Take the KEY. The MINUTES are yours to read."),
        r("ASK MAREN EDDA", "PAIR", "+1", "M:She is standing right there. She used to bring me PLUMS. You ask her."),
        r("ASK MAREN EDDA", "", "", "M:Thirty years she has not set foot in the HALL. She used to bring me PLUMS."),
        r("ASK MAREN SEAL KNOT", "HAVESEAL SAWKNOT", "HANDS +1", "M:My wax. Not my KNOT.|I leave the drawer open one night a year. EDDA ties. We have never said so."),
        r("ASK MAREN SEAL", "HANDS", "+1", "M:I leave the drawer open. That is all I have ever done about it."),
        r("ASK MAREN SEAL", "HAVESEAL t4", "HANDS +1", "M:You could have shouted about that wax.|I leave my drawer open on this night. EDDA ties the KNOT. We never say so."),
        r("ASK MAREN SEAL", "HAVESEAL", "HALLWAX alarm", "M:Green wax, from my drawer. How it came to be on a ROPE I will not say."),
        r("ASK MAREN SEAL", "", "HALLWAX", "M:The HALL's SEAL is green. I keep the wax in my drawer."),
        r("ASK MAREN KNOT", "", "", "M:I know red tape and no other kind."),
        r("ASK MAREN ROPE", "", "", "M:I saw it hang still while the BELL was ringing."),
        r("ASK MAREN SIGN", "", "", "M:I paint it myself, when there is a NAME to paint."),
        r("ASK MAREN REGISTER NAME", "SCRAPE !TRUENAME", "alarm", "M:There is no NAME there. That is what a blank is."),
        r("ASK MAREN REGISTER", "TRUENAME", "", "M:There is room on that line. I have kept the page flat."),
        r("ASK MAREN REGISTER", "SCRAPE", "+1", "M:A blot, my father said. He had a steady hand, for a man who made blots."),
        r("ASK MAREN REGISTER", "", "+1", "M:Every soul in Venn, one line each. Look for yourself."),
        r("ASK MAREN NAME", "TRUENAME", "", "M:Say it to me, then. Say the whole of it."),
        r("ASK MAREN NAME", "SCRAPE", "alarm", "M:You want me to tell you what is not written. Bring me something that is."),
        r("ASK MAREN NAME", "", "", "M:The BELL rings for the lost. Nobody is missing. So I have no NAME."),
        r("ASK MAREN BELL", "RANGHOME", "+1", "M:Three, and one. Our BELL has never said that. Only the other one."),
        r("ASK MAREN BELL", "", "+1", "M:It rang last night with nobody up there. I saw the ROPE. It hung still."),
        r("ASK MAREN FLOOD", "", "SAYSSTOP", "M:The BELL had stopped before the GATE was opened. That is the record.|ORIN says otherwise. ORIN was six."),
        r("ASK MAREN MINUTES", "NOMINUTES", "", "M:There is a gap on that shelf. I put it there."),
        r("ASK MAREN MINUTES", "NINE", "", "M:Then you saw the word he wrote over. Paper is thin, and the HALL has a good LIGHT."),
        r("ASK MAREN MINUTES", "HAVEKEY", "", "M:You have the KEY. Do not make me watch."),
        r("ASK MAREN MINUTES", "t4", "HAVEKEY", "M:You ask like someone who means to read them, not wave them.|Here is the KEY."),
        r("ASK MAREN MINUTES", "", "alarm", "M:They are locked up, and you are not the COUNCIL."),
        r("ASK MAREN KEY", "HAVEKEY", "c0", "M:You have it, and I gave it. I am not sorry yet."),
        r("ASK MAREN KEY", "", "", "M:It is mine to mind. Give me a reason."),
        r("ASK MAREN LOG MINUTES", "EIGHT NINE", "EARLY CONFESS", "M:Eight in one book, nine in the other. An HOUR.|He scraped the one line that could say which. I held the lamp."),
        r("ASK MAREN LOG", "EIGHT", "+1", "M:You have read it? Then put it beside the MINUTES."),
        r("ASK MAREN LOG", "", "", "M:SABLE keeps that one."),
        r("ASK MAREN HOUR", "EARLY CROWD !ALOUD", "CONFESS ALOUD +1", "M:You ask me that here, with other people listening?|Eight, not nine, with the BELL still ringing. And I held the lamp for him."),
        r("ASK MAREN HOUR", "EARLY HUSH !ALOUD", "CONFESS +1", "M:Lower. There is somebody by, and they would call it talk.|He scraped her line. I held the lamp. Once the BELL has called, I will say it aloud."),
        r("ASK MAREN HOUR", "EARLY !ALOUD", "CONFESS +1", "M:An HOUR early, yes, with the BELL still ringing.|He scraped her line so nobody would ask. I held the lamp. Only you know that."),
        r("ASK MAREN HOUR", "EARLY", "CONFESS +1", "M:An HOUR early, yes, with the BELL still ringing.|He scraped her line so nobody would ask. I held the lamp."),
        r("ASK MAREN HOUR", "", "TOLDNINE", "M:The GATE was opened at nine. It is written down. That is what writing is for."),
        r("ASK MAREN LIGHT", "LAMP", "+1", "M:You saw it too. I thought it was something wrong with me."),
        r("ASK MAREN LIGHT", "", "", "M:There is no LIGHT in the TARN. There is a moon, and there are people who drink."),
        r("ASK MAREN PICTURE", "", "", "M:ORIN thinks a PICTURE is a witness."),
        r("ASK MAREN STONE", "", "", "M:There is no receipt for that STONE. I go and stand there. Why did I tell you that?"),
        r("ASK MAREN COUNCIL", "", "", "M:Five men. My father was one. They are all in the YARD."),
        r("ASK MAREN ORIN", "", "", "M:He says the HALL stole the town's memory. He says it loudly."),
        r("ASK MAREN SABLE", "", "", "M:She has the GATE and the gate LOG. So did her father."),
        r("ASK MAREN TARN", "", "", "M:Forty feet at the middle. I have the survey."),
        // ---- ORIN ----
        r("ASK ORIN -", "@SQUARE R_CALL", "+1 c0", "O:Who calls a meeting at this hour? I left the soup on."),
        r("ASK ORIN -", "@YARD R_FLOOD", "c0", "O:I was six the last time I ran up here. Do not do that for a joke."),
        r("ASK ORIN -", "@SHORE", "+1 c0", "O:I do not come down here. I am only looking."),
        r("ASK ORIN -", "@STOVE !MET_O BEFORE", "+1 c0", "O:Sit by the fire. You look like someone I told all this to before."),
        r("ASK ORIN -", "@STOVE !MET_O", "+1 c0", "O:ORIN Pell. Sit by the fire. You are here about the BELL. Nobody else is."),
        r("ASK ORIN -", "!MET_O", "+1 c0", "O:ORIN Pell. You are the clerk. You are here about the BELL."),
        r("ASK ORIN -", "", "c0", "O:Go on. I have time and no customers."),
        r("ASK ORIN ORIN", "", "c0", "O:ORIN Pell. I feed people. I was hungry once, on a cold road. It stays with you."),
        r("ASK ORIN STOVE", "", "", "O:Onion and barley. EDDA never comes for it. I put a bowl out anyway."),
        r("ASK ORIN ILSA", "TRUENAME", "GIRL +3", "O:ILSA. Yes. That was it. She put me on the last CART.|Give me a moment."),
        r("ASK ORIN ILSA", "", "c0", "O:Say that again?|No. It went past, like a word in a dream."),
        r("ASK ORIN PICTURE LIGHT", "LASTCART", "RINGER SAYSRANG", "O:You saw the dot. Nobody sees the dot.|That is a lamp. Somebody was still ringing when we left."),
        r("ASK ORIN PICTURE", "LASTCART", "+1", "O:I am the boy on the tailboard. My mother wrote on the back. I do not show that."),
        r("ASK ORIN PICTURE", "", "+1", "O:My mother painted the last CART out. Go and look. That is what it is for."),
        r("ASK ORIN CART", "TRUENAME", "GIRL", "O:ILSA lifted me up onto the last CART herself.|Then that girl went back down to the BELL. I can still see her hands."),
        r("ASK ORIN CART", "", "GIRL", "O:There was a girl. She lifted me onto the last CART, and then she went back down."),
        r("ASK ORIN FLOOD", "", "SAYSRANG", "O:The water was in the STREET and the BELL was still ringing. I heard it on the hill.|MAREN's book says it had stopped."),
        r("ASK ORIN BELL", "RANGHOME", "RINGER +1", "O:Three and one! That is how she rang us up the hill. I had forgotten."),
        r("ASK ORIN BELL", "K_HOME", "RINGER +1", "O:Three and one. Yes. That is how she rang us up the hill."),
        r("ASK ORIN BELL", "", "SAYSRANG +1", "O:The night of the FLOOD? Still ringing when the water came. MAREN says not."),
        r("ASK ORIN NAME", "TRUENAME", "", "O:I have it now. I will not lose it twice."),
        r("ASK ORIN NAME", "", "GIRL", "O:A girl rang. She put me on the last CART. I was six. I had her NAME, and lost it."),
        r("ASK ORIN SEAL KNOT", "HAVESEAL SAWKNOT", "HANDS", "O:MAREN's wax on a BOAT KNOT? EDDA ties those.|The two of them, in one fist. Well."),
        r("ASK ORIN SEAL", "", "HALLWAX", "O:Green wax is HALL wax. MAREN cuts it, nobody else."),
        r("ASK ORIN KNOT", "SAWKNOT", "", "O:A mooring hitch? Nobody on this hill ties that. Try down at the SHORE."),
        r("ASK ORIN KNOT", "", "", "O:Depends who tied it."),
        r("ASK ORIN CANDLE", "HAVECANDLE", "c0", "O:You have it. Mind who you give it to."),
        r("ASK ORIN CANDLE", "GAVECANDLE", "c0", "O:She took it from a stranger? Well."),
        r("ASK ORIN CANDLE", "OUT_O", "c0", "O:It is on my shelf, and I am not. Ask me when I am home."),
        r("ASK ORIN CANDLE", "", "HAVECANDLE", "O:That one is EDDA's. She buys one a year. Take it to her, would you?"),
        r("ASK ORIN MAREN", "", "", "O:Her father held the pen. She holds the chair. Not a bad woman. A quiet one."),
        r("ASK ORIN SABLE", "EIGHT", "", "O:She eats, she nods, she goes back up. I like her. Do not tell her."),
        r("ASK ORIN SABLE", "OUT_S SPENT", "", "O:She is off her hill just now, so her hut is empty. I never said so."),
        r("ASK ORIN SABLE", "OUT_S", "K_SOUP", "O:She is off her hill just now, so her hut is empty.|She comes for soup at nine, or when supper is rung: two and two."),
        r("ASK ORIN SABLE", "SPENT <12", "", "O:She comes for soup at nine and leaves her hut open. She always has."),
        r("ASK ORIN SABLE", "<12", "K_SOUP", "O:She comes for soup at nine and leaves her hut open.|Or ring supper, two and two, and she comes at once."),
        r("ASK ORIN SABLE", "!SPENT <44", "K_SOUP", "O:She has had her soup. Ring supper, two and two, and she would come down again."),
        r("ASK ORIN SABLE", "", "", "O:She has had her soup, and gone back up to her water."),
        r("ASK ORIN EDDA", "", "", "O:She talks to the TARN more than to us. She buys one CANDLE a year."),
        r("ASK ORIN REGISTER", "", "", "O:The REGISTER says what happened. The gaps in it say the rest."),
        r("ASK ORIN STONE", "", "", "O:The pale one? It came up overnight, the year after. No mason owned to it."),
        r("ASK ORIN LIGHT", "LAMP", "RINGER +1", "O:So it is not only me. She is still down there, ringing us home."),
        r("ASK ORIN LIGHT", "@SHORE", "", "O:That is what I came down to see."),
        r("ASK ORIN LIGHT", "<48", "", "O:Be on the SHORE when the hour strikes. That is all, and I will deny it."),
        r("ASK ORIN LIGHT", "", "", "O:Go down to the SHORE now. Now, while it rings."),
        r("ASK ORIN GATE", "", "", "O:SABLE's father opened it. On whose word is the question."),
        r("ASK ORIN HOUR", "ALOUD", "+1", "O:So it has been said out loud, with people by to hear. Thirty years it took."),
        r("ASK ORIN HOUR", "EARLY", "+1", "O:An HOUR. I was on that road for that HOUR.|You know and I know. It wants saying with others by. That is what a BELL is for."),
        r("ASK ORIN HOUR", "", "TOLDNINE", "O:Nine, when we left. My mother wrote it on the PICTURE, to be sure of it."),
        r("ASK ORIN COUNCIL", "", "", "O:Five men who were sorry all their lives and never said what about."),
        // ---- SABLE ----
        r("ASK SABLE -", "@STOVE R_SOUP", "+1 c0", "S:Two and two, and no bowls out. Was that you?"),
        r("ASK SABLE -", "@STOVE", "+1 c0", "S:Soup first. Then questions."),
        r("ASK SABLE -", "@HALL", "+1 c0", "S:I came to see it written down."),
        r("ASK SABLE -", "@SLUICE !MET_S", "+1 c0", "S:Mind the step. SABLE Rook. I keep the GATE, and the LOG, and mostly quiet."),
        r("ASK SABLE -", "", "c0", "S:Yes?"),
        r("ASK SABLE SABLE", "", "c0", "S:SABLE Rook. I keep the GATE. Some nights it is the other way about."),
        r("ASK SABLE STOVE", "", "", "S:Soup at nine. I leave the GATE for soup. I do not leave it for a meeting."),
        r("ASK SABLE ILSA", "TRUENAME CROWD !ALOUD", "NOTSTOP ALOUD +1", "S:Here, in front of people? Good.|My father said it at the end, over and over. ILSA VANE had not stopped."),
        r("ASK SABLE ILSA", "TRUENAME HUSH !ALOUD", "NOTSTOP +1", "S:She had not stopped. My father said it at the end, over and over.|That is table talk. Once the BELL has called us, it is said. Ask me then."),
        r("ASK SABLE ILSA", "TRUENAME", "NOTSTOP +2", "S:Then that is who he meant.|At the end my father kept saying, she had not stopped. She had not stopped."),
        r("ASK SABLE ILSA", "", "c0", "S:I do not know that NAME. I feel as if I ought to."),
        r("ASK SABLE LOG MINUTES", "EIGHT NINE", "EARLY ORDERED", "S:So they wrote nine. They ordered it for eight. An HOUR.|If the HALL ever writes that down, I will draw the TARN to the stones."),
        r("ASK SABLE HOUR", "EARLY CROWD !ALOUD", "ORDERED ALOUD +1", "S:Here, in front of people? Good.|Eight, by order, with the BELL still ringing. I had it from my father."),
        r("ASK SABLE HOUR", "EIGHT CROWD !ALOUD", "ORDERED ALOUD +1", "S:Here, in front of people? Good.|Eight, by order, with the BELL still ringing. I had it from my father."),
        r("ASK SABLE HOUR", "EARLY HUSH !ALOUD", "ORDERED +1", "S:Eight, by order, with the BELL still ringing.|That is table talk. Once the BELL has called us, it is said. Ask me then."),
        r("ASK SABLE HOUR", "EARLY", "ORDERED +2", "S:Eight, by order, and you worked it out.|If the HALL writes it down I will draw the TARN to the stones. I swear it on his LOG."),
        r("ASK SABLE HOUR", "EIGHT", "ORDERED +1", "S:Eight, by order. They said the STREET was clear. He could hear it was not."),
        r("ASK SABLE HOUR", "", "", "S:The GATE keeps one time. The HALL keeps another."),
        r("ASK SABLE LOG", "EIGHT", "ORDERED +1", "S:You read it. Eight, by order, BELL still ringing. You are the first to ask."),
        r("ASK SABLE LOG", "t5 @SLUICE", "EIGHT +1", "S:Go on, then. Read it.|GATE OPENED EIGHT O'CLOCK, BY ORDER. BELL STILL RINGING."),
        r("ASK SABLE LOG", "@!SLUICE", "", "S:It is on my sill, and I am not. I would not know who read it."),
        r("ASK SABLE LOG", "", "", "S:The LOG is for keepers. I do not know you yet."),
        r("ASK SABLE GATE", "", "+1", "S:Nine tons, and it does what it is told. So did my father."),
        r("ASK SABLE FLOOD", "", "+1", "S:Open the GATE and lose the lower STREET, or lose the valley. I would have opened it too. But not while the BELL rang."),
        r("ASK SABLE BELL", "RANGHOME", "+1", "S:That one I know. It comes up through the GATE, this night, every year."),
        r("ASK SABLE BELL", "CRIED", "", "S:You rang the flood. I had both hands on the wheel. Do not do that again."),
        r("ASK SABLE BELL", "", "K_FLOOD +1", "S:Ring on and on and they all run to the YARD. They scraped that rule off."),
        r("ASK SABLE LIGHT", "LAMP", "+1", "S:So it was lit. My father went down to look. He came back wet to the knee."),
        r("ASK SABLE LIGHT", "<48", "", "S:Be on the SHORE when the hour strikes. Watch the water, not the town."),
        r("ASK SABLE LIGHT", "", "", "S:It is striking now. Go down to the SHORE."),
        r("ASK SABLE KNOT", "", "", "S:I work in chain. EDDA works in rope."),
        r("ASK SABLE SEAL", "", "HALLWAX", "S:Green wax? MAREN sends me a letter with that on it every spring. It says no."),
        r("ASK SABLE MINUTES", "NINE", "", "S:Nine, is it? Put that beside my LOG."),
        r("ASK SABLE MINUTES", "", "", "S:I have asked to see them. MAREN says the cabinet sticks."),
        r("ASK SABLE COUNCIL", "", "+1", "S:They sent a boy up with the order. Then they asked for the paper back."),
        r("ASK SABLE PICTURE", "", "TOLDNINE", "S:Nine o'clock, it says. I eat my soup, do the sum, and do not like the answer."),
        r("ASK SABLE STONE", "", "", "S:My father used to scrub it. He would not say why."),
        r("ASK SABLE NAME", "TRUENAME", "", "S:Then put it in ink."),
        r("ASK SABLE NAME", "", "", "S:Nobody told him one. I think that was the worst of it."),
        r("ASK SABLE MAREN", "", "", "S:Writes a good letter. They all say no."),
        r("ASK SABLE ORIN", "", "", "S:Good soup. Loud."),
        r("ASK SABLE EDDA", "", "", "S:She and I nod. It is a good nod. I would not waste it on a question."),
        r("ASK SABLE TARN", "", "", "S:It could be lower. It has only ever needed somebody to ask."),
        // ---- EDDA ----
        r("ASK EDDA -", "@BELFRY R_HOME !TRUENAME", "SISTER +1 c0", "E:Three, and one. That was ours, my sister's and mine.|Who taught it to you? Who are you ringing for?"),
        r("ASK EDDA -", "@SQUARE R_CALL", "+1 c0", "E:I do not come to meetings. I came because the BELL asked."),
        r("ASK EDDA -", "@YARD R_FLOOD", "c0", "E:I do not run from water. I came to see who did."),
        r("ASK EDDA -", "@YARD LITSTONE", "c0", "E:There. That is lit."),
        r("ASK EDDA -", "@YARD", "+1 c0", "E:I come up once a year. My knees know the way."),
        r("ASK EDDA -", "!MET_E BEFORE", "+1 c0", "E:You again.|No. I have not met you. Why did I say again?"),
        r("ASK EDDA -", "!MET_E", "+1 c0", "E:EDDA. No crossings tonight. Not on this night."),
        r("ASK EDDA -", "TRUENAME", "c0", "E:You have her NAME. Mind how you carry it."),
        r("ASK EDDA -", "", "c0", "E:Well?"),
        r("ASK EDDA EDDA", "SISTER", "c0", "E:I had a sister. After that I was only EDDA."),
        r("ASK EDDA EDDA", "", "c0", "E:EDDA. I take people over the water. No crossings tonight."),
        r("ASK EDDA STOVE", "", "", "E:I have not sat at that fire since the FLOOD, and no BELL will make me."),
        r("ASK EDDA ILSA", "TRUENAME", "SISTER +1", "E:My sister. She could tie that hitch with one hand and ring with the other."),
        r("ASK EDDA ILSA", "", "TRUENAME SISTER", "E:Say that again. Say it again, clerk.|ILSA. ILSA VANE. My sister. Thirty years since I heard it in another mouth."),
        r("ASK EDDA NAME", "TRUENAME", "c0", "E:You have it. ILSA VANE. WRITE it carefully."),
        r("ASK EDDA NAME", "RANGHOME INITIALS", "TRUENAME SISTER +2", "E:You rang it back to her, and you have read her STONE.|ILSA VANE. My sister. WRITE it carefully."),
        r("ASK EDDA NAME", "RANGHOME RINGER", "TRUENAME SISTER +2", "E:You rang it back to her, and you know that somebody stayed to ring.|ILSA VANE. My sister. WRITE it carefully."),
        r("ASK EDDA NAME", "THELINE", "TRUENAME SISTER +2", "E:I V, you say, and a gap in the REGISTER that fits. You knelt for that.|ILSA VANE. My sister."),
        r("ASK EDDA NAME", "HANDS", "TRUENAME SISTER", "E:My KNOT and MAREN's wax, you say. And you have not shouted it.|ILSA VANE. My sister."),
        r("ASK EDDA NAME", "EIGHT", "", "E:What did you read up the hill, clerk? Tell me about the HOUR first."),
        r("ASK EDDA NAME", "RANGHOME", "", "E:You rang it well. But who did you ring it for?|There is a STONE in the YARD. Read it on your knees, and then ask me."),
        r("ASK EDDA NAME", "LAMP !SPENT <46", "K_HOME", "E:You saw the LIGHT. Seeing is not knowing.|RING it back to her from the BELFRY. Three, and one. Then ask me."),
        r("ASK EDDA NAME", "", "", "E:The last man to have it took a knife to it. Show me you can work a thing out."),
        r("ASK EDDA STONE", "TRUENAME", "", "E:I L S A. I had the chisel for all of it. They stopped me at two."),
        r("ASK EDDA STONE", "THELINE", "TRUENAME SISTER +2", "E:You found the line it belongs to. Then you can have the rest.|ILSA VANE. My sister."),
        r("ASK EDDA STONE", "INITIALS", "", "E:Two letters. They stopped me before the rest. Where else is there a gap?"),
        r("ASK EDDA STONE", "", "", "E:There is a STONE in the YARD. Go and read it on your knees."),
        r("ASK EDDA LIGHT", "LAMP RANGHOME", "SISTER K_HOME +2", "E:You saw her lamp. My sister's.|She rings three, and one. Thirty years, and tonight somebody rang it back."),
        r("ASK EDDA LIGHT", "LAMP !SPENT <46", "SISTER K_HOME +2", "E:You saw her lamp. My sister's.|She rings three, and one, and nobody rings it back. You have a BELL. RING it."),
        r("ASK EDDA LIGHT", "LAMP", "SISTER K_HOME +2", "E:You saw her lamp. My sister's.|She rings three, and one. Three, and one. I only listen."),
        r("ASK EDDA LIGHT", "<48 @SHORE", "+1", "E:Stay here until the HOUR strikes. The water shows the town as it was."),
        r("ASK EDDA LIGHT", "<48", "+1", "E:Be on the SHORE when the HOUR strikes. The water shows the town as it was."),
        r("ASK EDDA LIGHT", "", "", "E:It is striking. Be on the SHORE."),
        r("ASK EDDA SEAL KNOT", "HAVESEAL SAWKNOT !HANDS", "", "E:Whose wax? Whose KNOT? Tell me when you have worked it out."),
        r("ASK EDDA KNOT", "HANDS", "SISTER +1", "E:My father's hitch. He taught my sister and me. We could both tie it blind."),
        r("ASK EDDA KNOT", "", "", "E:A KNOT is a KNOT until you look at it."),
        r("ASK EDDA SEAL", "HANDS", "PARDON", "E:MAREN was nineteen. She held the lamp for him. I have never hated her.|I have never told her so, either."),
        r("ASK EDDA SEAL", "HAVESEAL", "", "E:So you pulled it off. Well. Look at what it was holding."),
        r("ASK EDDA SEAL", "", "", "E:Ask whose drawer it comes out of."),
        r("ASK EDDA MAREN", "MENDED", "c0", "E:She eats them skins and all. Some things you do not forget."),
        r("ASK EDDA MAREN", "CARRIED PAIR", "MENDED +3", "N:They have crossed to each other before you finish. I held the lamp, says MAREN. I know, says EDDA. I never hated you.|They stand there like two girls out too late. Then one of them says, PLUMS."),
        r("ASK EDDA MAREN", "<44 CARRIED !SPENT", "c0", "E:You told her, then. I want a reason to stand by her. A BELL would do."),
        r("ASK EDDA MAREN", "CARRIED", "c0", "E:You told her, then. That is more than I have managed."),
        r("ASK EDDA PLUMS", "", "", "E:There was a tree behind our house. I kept some of the stones."),
        r("ASK ORIN PLUMS", "", "", "O:EDDA had a tree, before the FLOOD. Two girls used to sit in it."),
        r("ASK EDDA MAREN", "HANDS PAIR", "PARDON +1", "E:There she stands. I never hated MAREN. You tell her. It is too far across."),
        r("ASK EDDA MAREN", "HANDS", "PARDON +1", "E:MAREN was nineteen. She held the lamp for him. I have never hated her.|I have never told her so. You could."),
        r("ASK EDDA MAREN", "PAIR", "", "E:Not with her standing there."),
        r("ASK EDDA MAREN", "", "", "E:I used to bring her PLUMS. Ask me something else."),
        r("ASK EDDA BELL", "RANGHOME", "SISTER +2", "E:That was you ringing. Thirty years, and nobody has rung that back to her. My sister and I made it up in the BOAT."),
        r("ASK EDDA BELL", "", "TWOBELLS +1", "E:Which one? The one in the BELFRY came after. Ours still hangs where it was."),
        r("ASK EDDA TARN", "", "+1", "E:On a still night you can see roofs. When the HOUR strikes, more than roofs."),
        r("ASK EDDA STREET", "", "+1", "E:Baker, smith, chandler, us. Then the old belfry. Some nights I walk it."),
        r("ASK EDDA FLOOD", "", "+1", "E:They said the GATE would wait for the BELL. While it rang, everyone was safe."),
        r("ASK EDDA BOAT", "SISTER", "", "E:My sister's and mine. I still sit on my own side."),
        r("ASK EDDA BOAT", "", "", "E:She floats. That is her whole character."),
        r("ASK EDDA CANDLE", "LITSTONE", "c0", "E:It is lit. She will know."),
        r("ASK EDDA CANDLE", "GAVECANDLE", "c0", "E:I will take it up to the YARD tonight."),
        r("ASK EDDA CANDLE", "HAVECANDLE", "c0", "E:Is that from ORIN? I would be glad of it, if you mean to GIVE it."),
        r("ASK EDDA CANDLE", "", "", "E:ORIN keeps one for me. I have not been up for it."),
        r("ASK EDDA ORIN", "", "", "E:He was six. He does not know what it is he remembers."),
        r("ASK EDDA SABLE", "", "", "E:Her father came down to the TARN every year and stood in it. I let him."),
        r("ASK EDDA GATE", "EIGHT !TRUENAME", "TRUENAME EARLY", "E:Eight? They told me nine. Thirty years they told me nine.|ILSA VANE. My sister. She was still up there."),
        r("ASK EDDA GATE", "EIGHT !EARLY", "EARLY +1", "E:Eight? They told me nine. Thirty years they told me nine.|Then there was an HOUR. They had a whole HOUR."),
        r("ASK EDDA GATE", "", "", "E:It opened while the BELL was ringing. That is all I know about the GATE."),
        r("ASK EDDA LOG", "EIGHT !TRUENAME", "TRUENAME EARLY", "E:Eight? They told me nine. Thirty years they told me nine.|ILSA VANE. My sister. She was still up there."),
        r("ASK EDDA LOG", "EIGHT !EARLY", "EARLY +1", "E:Eight? They told me nine. Thirty years they told me nine.|Then there was an HOUR. They had a whole HOUR."),
        r("ASK EDDA LOG", "EARLY EIGHT", "+1", "E:It says eight, then. All that time it lay on a sill, and I could have walked up."),
        r("ASK EDDA LOG", "", "", "E:SABLE's business. Nobody ever told me what it says."),
        r("ASK EDDA HOUR", "EIGHT !TRUENAME", "TRUENAME EARLY", "E:Eight? They told me nine. Thirty years they told me nine.|ILSA VANE. My sister. She was still up there."),
        r("ASK EDDA HOUR", "EIGHT !EARLY", "EARLY +1", "E:Eight? They told me nine. Thirty years they told me nine.|Then there was an HOUR. They had a whole HOUR."),
        r("ASK EDDA HOUR", "EARLY R_HOME !ALOUD @BELFRY", "ALOUD +1", "E:An HOUR. And tonight you rang for her, and she rang back, over every roof in Venn.|It is said. Nobody on this hill can say they did not hear it."),
        r("ASK EDDA HOUR", "EARLY", "+2", "E:They could have waited an HOUR. I always knew. Hearing it is different."),
        r("ASK EDDA HOUR", "", "", "E:Do not ask a clock. Ask a BELL."),
        // ---- SHOW ----
        r("SHOW MAREN SEAL", "HAVESEAL", "HALLWAX alarm", "M:Where did you find that? No. I know where.|It is my wax. I will say that much."),
        r("SHOW ORIN SEAL", "HAVESEAL", "HALLWAX", "O:HALL wax! I knew it. MAREN has been up there."),
        r("SHOW SABLE SEAL", "HAVESEAL", "HALLWAX", "S:Green. MAREN's. A letter with no letter."),
        r("SHOW EDDA SEAL", "HAVESEAL", "", "E:So you pulled it off. Look at what it was holding."),
        r("SHOW EDDA CANDLE", "HAVECANDLE", "c0", "E:A white one. Are you going to GIVE it to me, or only hold it?"),
        r("SHOW MAREN KEY", "HAVEKEY", "c0", "M:Put it away. I know what it opens, and I gave it to you."),
        r("SHOW - NAME", "TRUENAME", "c0", "N:You say it aloud. ILSA. ASK about her, and watch what it does to a face."),
        r("SHOW - CANDLE", "HAVECANDLE", "c0", "N:They look at the paper round it. This one is EDDA's."),
        r("SHOW - KEY", "HAVEKEY", "c0", "N:They know whose KEY it is. They look away."),
        r("SHOW - *", "", "c0", "N:You are not carrying that."),
        // ---- GIVE ----
        r("GIVE EDDA CANDLE", "HAVECANDLE", "GAVECANDLE SISTER +3 given", "E:For my sister? From you?|She liked a white one. I will see to it."),
        r("GIVE - CANDLE", "HAVECANDLE", "c0", "N:They look at the paper round it. This one is for EDDA."),
        r("GIVE MAREN SEAL", "HAVESEAL", "HANDS +3 given", "M:You could have nailed it to the SIGN. Thank you.|I leave the drawer open on this night. EDDA ties the KNOT. Keep that too."),
        r("GIVE EDDA SEAL", "HAVESEAL", "HALLWAX", "E:No. It is MAREN's wax. Give it back to her, if you are gentle."),
        r("GIVE - SEAL", "HAVESEAL", "HALLWAX c0", "N:They do not want it. It is MAREN's wax."),
        r("GIVE MAREN KEY", "HAVEKEY", "c0 +1", "M:Keep it until you have written what you came to write."),
        r("GIVE - KEY", "HAVEKEY", "c0", "N:That is MAREN's, and she gave it to you."),
        r("GIVE - NAME", "TRUENAME", "c0", "N:A NAME goes in the REGISTER. Or ASK about ILSA."),
        r("GIVE - *", "", "c0", "N:You are not carrying that."),
        // ---- THINK ----
        r("THINK - SEAL KNOT", "SAWWAX HALLWAX BOATKNOT", "HANDS c0", "N:MAREN's wax over EDDA's KNOT. MAREN lends, EDDA ties, and neither says so."),
        r("THINK - SEAL KNOT", "HANDS", "c0", "N:MAREN's wax, EDDA's KNOT. You know whose hands. ASK either of them about the other."),
        r("THINK - SEAL KNOT", "", "c0", "N:Somebody's wax over somebody's KNOT. Whose? Find out where each one comes from."),
        r("THINK - LOG MINUTES", "EIGHT NINE", "EARLY c0", "N:Eight in the LOG. Nine in the MINUTES, over another word. The GATE opened an HOUR early."),
        r("THINK - LOG MINUTES", "", "c0", "N:Two books, and each has the HOUR in it. Read them both, and then lay them side by side."),
        r("THINK - LOG PICTURE", "EIGHT LASTCART", "EARLY RINGER c0", "N:GATE open at eight, BELL still ringing. Last CART out at nine. For an HOUR they climbed from the water, and somebody stayed to ring."),
        r("THINK - LOG PICTURE", "", "c0", "N:Each of them has a time in it. Get the hour from both, and then lay them side by side."),
        r("THINK - MINUTES LIGHT", "NINE HAVEKEY !NOMINUTES @HALL", "EARLY c0", "N:You hold the page to the lamp. Under nine there is another word. Eight. The GATE opened an HOUR early."),
        r("THINK - MINUTES LIGHT", "NINE OUT_M !NOMINUTES @HALL", "EARLY c0", "N:You hold the page to the lamp. Under nine there is another word. Eight. The GATE opened an HOUR early."),
        r("THINK - MINUTES LIGHT", "EARLY", "c0", "N:Paper is thin. Eight shows through the nine, for anyone who holds it up."),
        r("THINK - MINUTES LIGHT", "NOMINUTES", "c0", "N:A page held to a lamp says more than it means to. But that shelf is bare."),
        r("THINK - MINUTES LIGHT", "NINE", "c0", "N:Nine is written over another word, and paper is thin. Hold the page to the lamp in the HALL."),
        r("THINK - MINUTES LIGHT", "", "c0", "N:Paper is thin, and the HALL has a good lamp. Read the MINUTES first."),
        r("THINK - PICTURE LIGHT", "LASTCART", "RINGER c0", "N:The last CART had gone, and the belfry lamp was still lit. Somebody stayed to ring."),
        r("THINK - PICTURE LIGHT", "", "c0", "N:A PICTURE is a good place to hide a LIGHT. LOOK at the one in the STOVE."),
        r("THINK - STONE REGISTER", "INITIALS SCRAPE", "THELINE c0", "N:VALE, a scraped line, VARLEY. I V would fit between them. It is one person."),
        r("THINK - STONE NAME", "INITIALS SCRAPE", "THELINE c0", "N:VALE, a scraped line, VARLEY. I V would fit between them. It is one person."),
        r("THINK - STONE REGISTER", "", "c0", "N:A bare STONE, and a book that should have everybody in it. LOOK closely at each."),
        r("THINK - STONE NAME", "", "c0", "N:A STONE with no NAME. There is a book in the HALL that should have them all. LOOK closely at each."),
        r("THINK - REGISTER NAME", "TRUENAME", "c0", "N:There is one line free in the book, and you know whose it is."),
        r("THINK - REGISTER NAME", "", "c0", "N:The book does not have every NAME. Something cut in stone might know more."),
        r("THINK - BELL NAME", "TRUENAME", "c0", "N:The BELL rings for the lost, and you know her NAME."),
        r("THINK - BELL NAME", "", "c0", "N:The BELL rings for the lost, and nobody will say who is missing. A book might."),
        r("THINK - LOG BELL", "EIGHT", "RINGER c0", "N:The GATE was opened with the BELL still ringing. So somebody stayed to ring."),
        r("THINK - LOG BELL", "", "c0", "N:A keeper writes down what he hears. What does the LOG say of the BELL?"),
        r("THINK - MINUTES BELL", "NINE", "c0", "N:The GATE was to wait until the BELL stopped. Somebody wrote that it had."),
        r("THINK - MINUTES BELL", "", "c0", "N:The HALL kept a record of that night. What do the MINUTES say of the BELL?"),
        r("THINK - KNOT NAME", "TRUENAME", "c0", "N:A mooring hitch, high in the tower, for ILSA VANE."),
        r("THINK - KNOT NAME", "HANDS", "c0", "N:EDDA ties it every year, for somebody. ASK her about the NAME."),
        r("THINK - KNOT NAME", "", "c0", "N:A KNOT has an owner, and the owner may have a NAME in mind. Find out who ties it."),
        r("THINK - LIGHT NAME", "TRUENAME", "c0", "N:If that LIGHT is hers, she never let it go out."),
        r("THINK - LIGHT NAME", "LAMP", "c0", "N:Somebody lit that lamp. Whoever lives beside the water may know who. ASK at the SHORE."),
        r("THINK - LIGHT NAME", "", "c0", "N:If there is a LIGHT, somebody lit it. Watch the water from the SHORE while the hour rings."),
        r("THINK - BELL LIGHT", "LAMP TWOBELLS", "RINGER c0", "N:There is another BELL, and a lamp burning beside it under the water. Somebody stayed to ring."),
        r("THINK - BELL LIGHT", "LAMP", "c0", "N:There is a lamp under the water where something rings. LOOK at the BELL in the BELFRY, and see how old it is."),
        r("THINK - BELL LIGHT", "", "c0", "N:What rings at the hour is not up in the tower. Watch the water from the SHORE while it rings."),
        r("THINK - REGISTER MINUTES", "SCRAPE NINE", "c0", "N:One line scraped, one word written over. The same careful hand."),
        r("THINK - REGISTER MINUTES", "", "c0", "N:Two books from one desk. Look for the scraped line in the one and the HOUR in the other."),
        r("THINK - * *", "", "c0", "N:You lay the two side by side. They have nothing to say to each other yet."),
        r("THINK - * -", "", "c0", "N:One thing alone is only a thing. THINK of two."),
        // ---- ACCUSE, STOP, PRAY, HELP ----
        r("ACCUSE MAREN", "", "ACCUSED scorn", "M:I see. Put it in writing, then, and put your own NAME under it."),
        r("ACCUSE ORIN", "", "ACCUSED scorn", "O:Me? I was six years old. I have nothing more to say to you."),
        r("ACCUSE SABLE", "", "ACCUSED scorn", "S:My father turned the wheel. Everybody has thought it. You are the first to say it."),
        r("ACCUSE EDDA", "", "ACCUSED scorn", "E:Of what? Of tying a KNOT? Your sort keep the books, clerk."),
        r("STOP MAREN", "t2", "hold c0", "M:Very well. I will stay where I am until you have finished."),
        r("STOP ORIN", "", "hold c0", "O:Where would I go? I will stay put."),
        r("STOP SABLE", "t2", "hold c0", "S:I can wait."),
        r("STOP EDDA", "t2", "hold c0", "E:I have waited thirty years. I can wait for a clerk."),
        r("STOP MAREN", "", "c0", "M:I do not take orders from the county."),
        r("STOP SABLE", "", "c0", "S:The GATE does not wait, so I do not."),
        r("STOP EDDA", "", "c0", "E:The TARN does not stop, and neither do I."),
        r("PRAY STOVE STOVE", "", "", "N:The fire, the bench, a bowl of soup. You stay a minute, and it helps."),
        r("PRAY STOVE", "", "", "N:The fire, the bench, a bowl of soup. You stay a minute, and it helps."),
        r("PRAY YARD", "", "", "N:You stand a while. It is the quietest place in Venn."),
        r("PRAY SHORE", "", "", "N:You put a hand in the TARN. It is so cold that it feels like being held."),
        r("PRAY", "", "c0", "N:This is not the place for that."),
        r("HELP", "", "c0", "N:RING the BELL to move people, then LOOK where they were. ASK about what you find. THINK joins two clues.|WRITE the record in the HALL by midnight. NOTES gives a hint, and then a plainer one. If it is you who needs help, type HELP ME."),
        // ---- the last page of the notebook: the first thing not done yet. The
        // first time it asks a question, and the next time it gives the answer ----
        r("NUDGE", ">50 @!HALL", "c0", "N:The last stroke is on its way, and the HALL is five minutes off. This night is spent."),
        r("NUDGE", ">46 !TRUENAME SAYSRANG SAYSSTOP", "c0 once", "N:No NAME, but two accounts that do not agree. Is that nothing?"),
        r("NUDGE", ">46 !TRUENAME SAYSRANG SAYSSTOP", "c0", "N:Two accounts are a record too. Go to the HALL and WRITE BOTH."),
        r("NUDGE", ">48 TRUENAME", "c0 once", "N:Midnight, and it is still ringing. Is there a line you could fill?"),
        r("NUDGE", ">48 TRUENAME", "c0", "N:Go to the HALL and WRITE her NAME, while it still rings."),
        r("NUDGE", ">48", "c0 once", "N:Midnight, and it is still ringing. The page is still open."),
        r("NUDGE", ">48", "c0", "N:Go to the HALL and WRITE what you can, while it still rings."),
        r("NUDGE", "!K_SOUP !SPENT", "c0 once", "N:Ringers have rules. Where would they paint them?"),
        r("NUDGE", "!K_SOUP !SPENT", "c0", "N:LOOK at the SIGN in the BELFRY. It says what the BELL can do. Move people, and you can look where they were."),
        r("NUDGE", "!SCRAPE !TRUENAME", "c0 once", "N:Who keeps the names in this town, and in what?"),
        r("NUDGE", "!SCRAPE !TRUENAME", "c0", "N:LOOK at the REGISTER in the HALL. That is where names are kept."),
        r("NUDGE", "R_HOME !LAMP !R_LAST", "c0 once", "N:The other BELL answered you. From where?"),
        r("NUDGE", "R_HOME !LAMP !R_LAST", "c0", "N:The TARN is open. Go down to the SHORE now and look, while it lasts."),
        r("NUDGE", "K_HOME !LAMP !SPENT !RANGHOME", "c0 once", "N:Three, and one. What if somebody rang it from the BELFRY?"),
        r("NUDGE", "K_HOME !LAMP !SPENT !RANGHOME", "c0", "N:RING three and one in the BELFRY, then go down to the SHORE and look."),
        // Near the hour the SHORE comes first. The rest of the time there is better to do.
        r("NUDGE", "!LAMP >8 <13", "c0 once", "N:People talk about the SHORE, and about the hour."),
        r("NUDGE", "!LAMP >8 <13", "c0", "N:Be on the SHORE when the clock strikes. WAIT there, if you are early."),
        r("NUDGE", "!LAMP >20 <25", "c0 once", "N:People talk about the SHORE, and about the hour."),
        r("NUDGE", "!LAMP >20 <25", "c0", "N:Be on the SHORE when the clock strikes. WAIT there, if you are early."),
        r("NUDGE", "!LAMP >32 <37", "c0 once", "N:People talk about the SHORE, and about the hour."),
        r("NUDGE", "!LAMP >32 <37", "c0", "N:Be on the SHORE when the clock strikes. WAIT there, if you are early."),
        r("NUDGE", "!LAMP >46 <48", "c0 once", "N:People talk about the SHORE, and about the hour."),
        r("NUDGE", "!LAMP >46 <48", "c0", "N:Be on the SHORE when the clock strikes. WAIT there, if you are early."),
        r("NUDGE", "K_HOME !TRUENAME !SPENT !RANGHOME <46", "c0 once", "N:You know three and one. Somebody in Venn must know it too."),
        r("NUDGE", "K_HOME !TRUENAME !SPENT !RANGHOME <46", "c0", "N:RING three and one in the BELFRY. Somebody will know it, and she will come up to you."),
        r("NUDGE", "!TRUENAME !INITIALS", "c0 once", "N:Everybody in the YARD has a NAME. Or do they?"),
        r("NUDGE", "!TRUENAME !INITIALS", "c0", "N:LOOK at the pale STONE in the YARD. It is the one with no NAME on it."),
        r("NUDGE", "!TRUENAME !THELINE", "c0 once", "N:Two letters on a STONE. Where else in town is there a gap?"),
        r("NUDGE", "!TRUENAME !THELINE", "c0", "N:THINK of the STONE and the REGISTER together."),
        r("NUDGE", "!TRUENAME", "c0 once", "N:The STONE and the gap are one person. Somebody cut those letters."),
        r("NUDGE", "!TRUENAME", "c0", "N:EDDA knows. Her home is the SHORE. From half past nine until ten to ten she is up in the YARD. Find her, and ASK about the NAME."),
        r("NUDGE", ">44 TRUENAME !EARLY", "c0 once", "N:There is not much night left. What do you have already?"),
        r("NUDGE", ">44 TRUENAME !EARLY", "c0", "N:You have her NAME. It will stand without the HOUR. Go to the HALL and WRITE ILSA."),
        r("NUDGE", "EIGHT NINE !EARLY", "c0 once", "N:Two books, two hours. Lay one thing beside the other."),
        r("NUDGE", "EIGHT NINE !EARLY", "c0", "N:THINK of the LOG and the MINUTES together."),
        r("NUDGE", "NINE HAVEKEY !EARLY !NOMINUTES", "c0 once", "N:Nine is written over another word. What would show it?"),
        r("NUDGE", "NINE HAVEKEY !EARLY !NOMINUTES", "c0", "N:Go to the HALL and hold the page to the LIGHT: LOOK at the LIGHT there."),
        r("NUDGE", "R_SOUP OUT_S !EIGHT !EARLY !R_LAST", "c0 once", "N:Supper is on. What did SABLE leave open?"),
        r("NUDGE", "R_SOUP OUT_S !EIGHT !EARLY !R_LAST", "c0", "N:LOOK at the LOG in the SLUICE now, while SABLE has her soup."),
        r("NUDGE", "OUT_S !EIGHT !EARLY >13 <19", "c0 once", "N:It is past nine. Where does SABLE have her supper?"),
        r("NUDGE", "OUT_S !EIGHT !EARLY >13 <19", "c0", "N:LOOK at the LOG in the SLUICE now, while SABLE has her soup."),
        r("NUDGE", "!EIGHT !EARLY !SPENT <40", "c0 once", "N:SABLE keeps a LOG with the HOUR in it. What would get her out of the way?"),
        r("NUDGE", "!EIGHT !EARLY !SPENT <40", "c0", "N:RING supper, two and two, in the BELFRY. SABLE goes to the STOVE, and you go and LOOK at the LOG."),
        r("NUDGE", "!EIGHT !EARLY <13", "c0 once", "N:Even SABLE has to eat. When does she?"),
        r("NUDGE", "!EIGHT !EARLY <13", "c0", "N:Her hut at the SLUICE is empty at supper, after nine. LOOK at the LOG then."),
        r("NUDGE", "NOMINUTES !EIGHT !EARLY", "c0 once", "N:One book is gone. Who keeps the other, and what would make her trust you?"),
        r("NUDGE", "NOMINUTES !EIGHT !EARLY", "c0", "N:SABLE shows the LOG to people she knows. Go to the SLUICE and ASK her about her own things first."),
        r("NUDGE", "!EIGHT !EARLY", "c0 once", "N:Two books have the HOUR in them. When is nobody sitting beside them?"),
        r("NUDGE", "!EIGHT !EARLY", "c0", "N:The MINUTES are open when MAREN is out. SABLE shows the LOG to people she knows."),
        r("NUDGE", "!EARLY !LASTCART", "c0 once", "N:The GATE at eight. When did the last people get out?"),
        r("NUDGE", "!EARLY !LASTCART", "c0", "N:LOOK at the PICTURE in the STOVE. There is a time on it."),
        r("NUDGE", "!EARLY", "c0 once", "N:Eight in the LOG. What does the PICTURE say?"),
        r("NUDGE", "!EARLY", "c0", "N:THINK of the LOG and the PICTURE together."),
        r("NUDGE", "!WITNESS", "c0 once", "N:It is all on paper. Would anybody alive say it aloud?"),
        r("NUDGE", "!WITNESS", "c0", "N:ASK MAREN or SABLE about the HOUR, or about ILSA."),
        r("NUDGE", "!ALOUD CROWD", "c0 once", "N:They are all in one room, and they can hear each other. What should be said in front of them?"),
        r("NUDGE", "!ALOUD CROWD", "c0", "N:ASK MAREN or SABLE about the HOUR now, while there are others here to listen."),
        r("NUDGE", "!ALOUD R_SOUP <47", "c0 once", "N:So far it is only talk. And who is sitting at the STOVE?"),
        r("NUDGE", "!ALOUD R_SOUP <47", "c0", "N:Supper is on. Go to the STOVE and ASK MAREN or SABLE about the HOUR, with the others there to hear."),
        r("NUDGE", "!ALOUD SPENT >42", "c0 once", "N:So far it is only talk. Is there time to change that?"),
        r("NUDGE", "!ALOUD SPENT >42", "c0", "N:It may be too late to bring them together. Her NAME will stand by itself. Go to the HALL and WRITE ILSA."),
        r("NUDGE", "!ALOUD >46", "c0 once", "N:So far it is only talk. Is there time to change that?"),
        r("NUDGE", "!ALOUD >46", "c0", "N:There is no time to bring them together. Her NAME will stand by itself. Go to the HALL and WRITE ILSA."),
        r("NUDGE", "!ALOUD !SPENT", "c0 once", "N:So far it is only talk. What would make them sit down together and listen?"),
        r("NUDGE", "!ALOUD !SPENT", "c0", "N:Bring them in to supper: RING two and two. Then ASK MAREN or SABLE about the HOUR at the STOVE, with others there to hear."),
        r("NUDGE", "!ALOUD", "c0 once", "N:So far it is only talk. Your arms are done, but the night is not. Who still has to come to the HALL?"),
        r("NUDGE", "!ALOUD", "c0", "N:SABLE comes to the HALL after eleven, to see it written. ASK her about the HOUR when MAREN is there to hear."),
        r("NUDGE", "!LAMP <48", "c0 once", "N:People talk about the SHORE, and about the hour."),
        r("NUDGE", "!LAMP <48", "c0", "N:Be on the SHORE when the clock strikes. WAIT there, if you are early."),
        r("NUDGE", "", "c0 once", "N:You have a NAME, a reason and a witness. What did the county send you to do?"),
        r("NUDGE", "", "c0", "N:Go to the HALL and WRITE ILSA."),
    ]
}

/// Said when a townsperson has no rule for a typed topic. Two each. The word
/// lists never offer a word the listener has nothing to say about.
pub const SHRUGS: [[&str; 2]; 4] = [
    ["M:I have nothing written down about that.", "M:That is not in any book I keep."],
    ["O:You have me there.", "O:That one went up the chimney years ago."],
    ["S:I keep water. I do not keep opinions.", "S:Could not say."],
    ["E:Hm.", "E:The water might know that. I do not."],
];
/// First line when you ask the same thing again, and when gossip got there first.
/// They stand beside the name, so there is room for ten letters after the longest.
pub const AGAIN: [&str; 4] = ["As I said.", "Like I said.", "As before.", "You asked that."];
pub const HEARD: [&str; 4] = ["So I hear.", "Word got by.", "I was told.", "They do talk."];

/// Messages the program shows by name.
pub const LINES: &[(&str, &str)] = &[
    ("INTRO1", "N:Last night the BELL of Venn rang by itself. It rings for the lost, and the county wants a NAME.|You have until midnight, and one ROPE."),
    ("NOBODY_HERE", "N:There is nobody here to hear you."),
    ("NOT_HERE", "N:They are not here. NOTES will say where you saw them last."),
    ("NOTHING", "N:Nothing comes of that here."),
    ("LOOK_M", "N:MAREN Holt. Ink on one cuff and a very straight back. She is listening for the BELL, and trying not to."),
    ("LOOK_O", "N:ORIN Pell. An apron, big hands, and a laugh that stops a little too soon."),
    ("LOOK_S", "N:SABLE Rook. Oilskin and chain grease. She listens past you, as if for water."),
    ("LOOK_E", "N:EDDA. Hands like old rope. She looks at you as if you might be somebody else."),
    ("WITH", "N:With you here:^"),
    ("ALONE", "N:Nobody else is here."),
    ("EMPTY_HANDS", "N:You are not carrying anything yet."),
    ("SAME_PLACE", "N:You are there already."),
    ("GO_WHERE", "N:GO where? The SQUARE, HALL, BELFRY, STOVE, SHORE, YARD or SLUICE."),
    ("CANNOT_GO", "N:You cannot walk there. Not tonight."),
    ("UNKNOWN", "N:Nobody in Venn knows that word. If this is about you, not the story, type HELP ME.^"),
    ("EMPTY", "N:Say it in a few words. LOOK ROPE. ASK MAREN BELL."),
    ("ACCUSE_WHO", "N:Accuse whom? They must be here to hear it."),
    ("WRITE_WHERE", "N:The record is written in the HALL, in the REGISTER."),
    ("WRITE_WHO", "N:WRITE which NAME? One of theirs, or NOBODY."),
    ("LEARN_BOTH", "N:MAREN says the BELL had stopped. ORIN says it had not.|The record can hold that as well. You could WRITE BOTH accounts, side by side, and sign neither."),
    ("SUM", "N:Eight, and nine. You lay the two times side by side. The GATE was opened an HOUR early."),
    ("WRITE_ONE", "N:One line, one NAME. WRITE it with nobody else beside it."),
    ("WRITE_GUESS", "N:You have no source for that NAME. The REGISTER wants a source."),
    ("WRITE_BOTH", "N:Two accounts of what? ASK MAREN and ORIN about the FLOOD first."),
    ("WANT_MAREN", "N:You have ORIN's account of the BELL. You do not have MAREN's. ASK her about the FLOOD."),
    ("WANT_ORIN", "N:You have MAREN's account of the BELL. You do not have ORIN's. ASK him about the FLOOD."),
    ("WANT_HOURS", "N:You have her NAME. What is missing is the HOUR: when the GATE was opened, and when they said it was."),
    ("WANT_NINE", "N:You have her NAME, and you have read eight. What is missing is the HOUR they gave out instead."),
    ("WANT_EIGHT", "N:You have her NAME, and you were told nine. What is missing is the HOUR the GATE was really opened."),
    ("WANT_WITNESS", "N:You have her NAME and the HOUR. What is missing is a witness. Nobody living has owned to it yet. ASK MAREN or SABLE."),
    ("WANT_ALOUD", "N:So far it is only talk, and talk can be taken back. The BELL has to call, and then it has to be said where others can hear it."),
    ("WANT_LAMP", "N:You have it all on paper, and it has been said aloud. What is missing is the LIGHT in the TARN. You have not seen it for yourself."),
    ("SURE", "N:Ink does not come out. Not honestly. A to WRITE it, B to put the pen down."),
    ("KEPT", "N:You put the pen down."),
    ("WAITED", "N:You wait."),
    ("WAIT_LATE", "N:You wait. The strokes are coming slower."),
    ("TOLL", "N:The hour. It does not come from the BELFRY. It comes up from the SHORE: three, and one. Three, and one. It does not stop at once."),
    ("TOLL_AGAIN", "N:The hour, from down at the SHORE. Three, and one."),
    ("TOLL_BELFRY", "N:The hour. Three, and one. You are standing beside the BELL of Venn, and it has not moved. It comes up from the SHORE."),
    ("TOLL_MIDNIGHT", "N:Midnight. Three, and one, from the SHORE. While it rings the night is not over. You have a quarter of an hour. WRITE in the HALL."),
    ("VISION", "N:Three, and one, from under the water.|Inside the ring it is not the town on the hill. It is the lower STREET, and in the old belfry there burns a LIGHT."),
    ("VISION_AGAIN", "N:Three, and one. The LIGHT is still burning."),
    ("RING_WHERE", "N:There is no ROPE here. The BELL is in the BELFRY."),
    ("RING_SPENT", "N:Three times is all your arms have in them tonight."),
    ("RING_NONE", "N:You let go of the ROPE."),
    ("RANG0", "N:The call. They come to the SQUARE and look at each other. All but SABLE, who does not leave her work for a meeting.|They will give it twenty minutes, or until they run out of talk."),
    ("RANG1", "N:Supper. They come to the STOVE and sit down. All but EDDA, who has not eaten with them in years.|They will stay for half an hour or so, while there is soup and talk."),
    ("RANG2", "N:The flood warning. They run up to the YARD and turn round. There is no water. They will not thank you."),
    ("RANG3", "N:From under the water another BELL answers, three, and one. Down at the SHORE the TARN has opened. And somebody is on your stairs."),
    ("RANG3_HERE", "N:From under the water another BELL answers, three, and one. Down at the SHORE the TARN has opened. EDDA has stopped breathing."),
    ("RANG3_ALONE", "N:From under the water another BELL answers, three, and one. Down at the SHORE the TARN has opened."),
    ("RANG4", "N:That is no rule they know. Windows open all over the hill, and close again."),
    ("RANG_TWICE", "N:The flood warning again. Nobody runs twice."),
    ("RANG_ALONE", "N:Nobody comes."),
    ("GOSSIP", "N:Behind you one of them passes your question on to the next, word for word."),
    ("OVERHEARD", "N:Nobody in the room speaks for a while. They have all heard it."),
    ("SNATCH", "N:MAREN reaches up, pulls the wax SEAL off the ROPE and puts it in her pocket."),
    ("BURN", "N:MAREN opens the cabinet, takes out the MINUTES and locks it again. She does not look at you."),
    ("KINDLE", "N:EDDA kneels and lights a CANDLE at the pale STONE."),
    ("LOST", "N:The last save in this cartridge was damaged and could not be read. This is a fresh case book. I am sorry."),
    ("OLDER", "N:The last save in this cartridge was damaged. This is the one before it, a few minutes earlier."),
    // Out of the story. A person must read these before any public release.
    ("CARE", "N:If you are in danger, call your local emergency number. Or tell someone you trust. In the US and Canada, call or text 988. You matter."),
    ("REAL", "N:This is a game on a cartridge. No person reads what you type, and no AI is thinking here. Every word was written before tonight."),
    ("SORRY", "N:No harm done. The town has heard worse, and so has the cartridge."),
    ("THANKS", "N:You are welcome. Thank you for the company."),
    ("LOVE", "N:That is a kind thing to say to a cartridge. Thank you."),
    ("JOKE", "N:A BELL walks into an inn. Everybody gets up and goes to the SQUARE."),
    ("CLOCK", "N:The clock at the top of the page says^"),
    ("QUIET", "N:This is only a story, and it cannot answer that well. If it is heavy, tell someone you trust. If you are not safe, type HELP ME."),
    ("YES", "N:A yes or a no is not much to go on here. LOOK at something, ASK somebody, or RING the BELL."),
    ("SAVED", "N:This night is saved after everything you do. Turn the console off when you like, and CONTINUE from the title."),
    ("BYE", "N:You get a nod back, and a look that says come again soon."),
    ("WHERE", "N:NOTES will say where you saw each of them last, and when."),
    ("GAMEHELP", "N:If it was the game you meant, type HELP, and it will tell you how to play."),
    ("MEAN", "N:Nobody in Venn knows that word. Did you mean this one? A for yes, B for no.^"),
    ("CUT", "N:It is cut, and it will last. In the morning EDDA reads it twice, and lays her hand flat on the STONE."),
    ("MISS_CANDLE", "N:Something you passed by: thirty stubs in the YARD, and no new CANDLE beside them."),
    ("MISS_BACK", "N:Something you passed by: a PICTURE has two sides."),
    ("MISS_STAIRS", "N:Something you passed by: for the right peal, somebody would have climbed your stairs."),
    ("MISS_BOAT", "N:Something you passed by: words cut in a BOAT, and somebody sitting on them."),
    ("MISS_PLUMS", "N:Something you passed by: two women who have not spoken in thirty years, and would like to."),
    ("MISS_LAMP", "N:Something you passed by: there is a LIGHT in the TARN, and it can be seen."),
    ("MISS_ALOUD", "N:Something you passed by: a thing said to one clerk is not yet said to a town."),
    ("FILLED", "N:WHAT SHOULD THE STONE SAY OF HER?"),
    ("END1", "N:The last stroke, and nothing is written. The SIGN still ends in bare board.|Next year it will ring again. It is in no hurry."),
    ("END2", "N:You write NOBODY, in a good clear hand. The SIGN is painted: THE BELL RANG FOR NO ONE.|That night, from the SHORE, one stroke. Only one. Then somebody down there seems to put down the ROPE."),
    ("END3", "N:You write the NAME of someone who is still here to be hated. By spring the house is empty.|The BELL rings all night. Nobody in Venn looks at the water."),
    ("END4", "N:You write BOTH. MAREN Holt says the BELL had stopped. ORIN Pell says it had not.|People come out to the SIGN with lamps, and argue. Then, for the first time in thirty years, they ask EDDA."),
    ("END5", "N:You write ILSA VANE on the scraped line. MAREN has it on the SIGN before it is light.|That night the BELL rings once, above and below together. Then it is quiet."),
    ("END6", "N:You write it all. ILSA VANE. Rang until the last CART was clear. GATE opened at eight, by order, one HOUR early."),
    ("END6A", "N:Before it is light SABLE puts both hands to the wheel, and the TARN goes down."),
    ("END6B", "N:By noon there is a STREET. EDDA walks it in dry shoes, and nobody follows her."),
    ("END6M", "N:By noon there is a STREET. EDDA walks it in dry shoes. MAREN walks a step behind her, and then beside her."),
    ("DID_NAME", "N:ORIN stands on the baker's step. He says her NAME to himself, twice, to be sure of it."),
    ("DID_BACK", "N:In the STOVE the PICTURE hangs with its back to the room, so that people can read it."),
    ("DID_LOG", "N:SABLE has carried her LOG down to the HALL, and anyone may open it."),
    ("DID_CANDLE", "N:Up in the YARD a white CANDLE is still burning at the pale STONE, in broad daylight."),
    ("END6N", "N:In the belfry the first BELL is still hung where it was."),
    ("END6C", "I:You were a long time coming.|Did they all get up the hill?"),
    ("END6R", "N:When it gets dark EDDA holds out the ROPE to you. RING it back to her."),
    ("END6D", "N:Three, and one. She tells her yes. All of them. Every one."),
    ("END6E", "N:It rings over the whole valley. EDDA tells her yes. All of them. Every one."),
];

/// What an ended night can say was missed: the message, and what shows that it
/// was not: a flag, or else the start of a page that was read. Each night
/// starts at another row and takes the first that fits.
pub const MISSED: [(&str, &str); 7] = [
    ("MISS_STAIRS", "RANGHOME"),
    ("MISS_BACK", "N:ORIN is not here to mind, so you"),
    ("MISS_CANDLE", "LITSTONE"),
    ("MISS_BOAT", "N:EDDA is not here to mind. Cut under"),
    ("MISS_LAMP", "LAMP"),
    ("MISS_PLUMS", "MENDED"),
    ("MISS_ALOUD", "ALOUD"),
];

/// What the best ending tells of this night besides, if the sign is there.
pub const DID: [(&str, &str); 4] =
    [("DID_NAME", "O:ILSA. Yes. That was it"), ("DID_BACK", "N:ORIN is not here to mind, so you"), ("DID_LOG", "ORDERED"), ("DID_CANDLE", "LITSTONE")];

/// Endings in order, with the title card each one earns.
pub const ENDINGS: [&str; 6] = ["THE BLANK LINE", "NO LOSS", "THE EASY NAME", "TWO ACCOUNTS", "ILSA VANE", "THE BELL BELOW"];

/// The tool catalog for townsfolk. Order matters: it is the id on the cartridge.
pub const TOOLS: [&str; 7] = ["STAY", "WALK", "TELL", "SNATCH", "HIDE", "KINDLE", "GATHER"];

#[derive(Clone)]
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
    let always = (0, 255);
    vec![
        // The bell first. What it says decides who leaves what empty.
        h("MAREN", "", always, "R_CALL", "", 0, "GATHER", "SQUARE"),
        h("ORIN", "", always, "R_CALL", "", 0, "GATHER", "SQUARE"),
        h("EDDA", "", always, "R_CALL", "", 0, "GATHER", "SQUARE"),
        h("MAREN", "", always, "R_SOUP", "", 0, "GATHER", "STOVE"),
        h("ORIN", "", always, "R_SOUP", "", 0, "GATHER", "STOVE"),
        h("SABLE", "", always, "R_SOUP", "", 0, "GATHER", "STOVE"),
        h("MAREN", "", always, "R_FLOOD", "", 0, "GATHER", "YARD"),
        h("ORIN", "", always, "R_FLOOD", "", 0, "GATHER", "YARD"),
        h("EDDA", "", always, "R_FLOOD", "", 0, "GATHER", "YARD"),
        h("SABLE", "", always, "R_FLOOD", "", 0, "GATHER", "SLUICE"),
        h("EDDA", "", always, "R_HOME", "", 0, "GATHER", "BELFRY"),
        h("ORIN", "", always, "R_HOME", "", 0, "GATHER", "SHORE"),
        h("MAREN", "BELFRY", always, "R_ODD", "SEALGONE", 2, "SNATCH", ""),
        h("MAREN", "", always, "R_ODD", "", 0, "GATHER", "BELFRY"),
        // Then talk: anyone with fresh news and someone to hear it.
        h("MAREN", "", always, "", "", 0, "TELL", ""),
        h("ORIN", "", always, "", "", 0, "TELL", ""),
        h("SABLE", "", always, "", "", 0, "TELL", ""),
        h("EDDA", "", always, "", "", 0, "TELL", ""),
        // Maren: a frightened registrar tidies.
        h("MAREN", "HALL", always, "", "NOMINUTES", 4, "HIDE", ""),
        h("MAREN", "BELFRY", always, "", "SEALGONE", 2, "SNATCH", ""),
        h("MAREN", "", always, "", "SEALGONE", 2, "WALK", "BELFRY"),
        h("MAREN", "", (30, 36), "", "", 0, "WALK", "YARD"),
        h("MAREN", "", always, "", "", 0, "WALK", "HALL"),
        // Orin: walks down to the water once he has the name.
        h("ORIN", "", (26, 255), "TRUENAME", "", 0, "WALK", "SHORE"),
        h("ORIN", "", always, "", "", 0, "WALK", "STOVE"),
        // Sable: soup at nine.
        h("SABLE", "", (13, 21), "", "", 0, "WALK", "STOVE"),
        h("SABLE", "", (38, 255), "EARLY", "", 0, "WALK", "HALL"),
        h("SABLE", "", always, "", "", 0, "WALK", "SLUICE"),
        // Edda: up to the stone at half past nine, and with the candle whenever
        // she has one after that.
        h("EDDA", "YARD", (17, 255), "GAVECANDLE", "LITSTONE", 0, "KINDLE", ""),
        h("EDDA", "", (17, 255), "GAVECANDLE", "LITSTONE", 0, "WALK", "YARD"),
        h("EDDA", "", (17, 23), "", "", 0, "WALK", "YARD"),
        h("EDDA", "", always, "", "", 0, "WALK", "SHORE"),
    ]
}

pub fn place(w: &str) -> u8 {
    PLACES.iter().position(|p| *p == w).unwrap_or_else(|| panic!("place {w}")) as u8
}
