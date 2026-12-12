//! Idea Forge design blocks. Original text written for this repository; the
//! cartridge tables are generated from these arrays, so the cart and the host
//! reference retrieve exactly the same blocks.

/// Setting tags.
pub const WATER: u8 = 1;
pub const HIGH: u8 = 2;
pub const DARK: u8 = 4;
pub const COLD: u8 = 8;
pub const INDOOR: u8 = 16;
pub const CROWD: u8 = 32;
pub const WILD: u8 = 64;
pub const MACHINE: u8 = 128;

pub const BOARD_SXROM: u8 = 0;
pub const BOARD_MMC5: u8 = 1;

/// Button users on a card. The D-pad always moves; START always pauses.
pub const BTN_NONE: u8 = 0;
pub const BTN_B: u8 = 1;
pub const BTN_SELECT: u8 = 2;

pub struct Genre {
    pub name: &'static str,
    /// D-pad verb.
    pub pad: &'static str,
    /// B button action owned by the genre, if any.
    pub b: Option<&'static str>,
    pub safe_verb: u8,
    pub safe_ai: u8,
}

pub const GENRES: [Genre; 12] = [
    Genre { name: "ACTION", pad: "WALK", b: None, safe_verb: 11, safe_ai: 2 },
    Genre { name: "PUZZLE", pad: "MOVE", b: None, safe_verb: 9, safe_ai: 4 },
    Genre { name: "PLATFORM", pad: "RUN", b: Some("JUMP"), safe_verb: 14, safe_ai: 5 },
    Genre { name: "RACING", pad: "STEER", b: None, safe_verb: 8, safe_ai: 2 },
    Genre { name: "RHYTHM", pad: "STEP", b: None, safe_verb: 13, safe_ai: 5 },
    Genre { name: "ADVENTURE", pad: "WALK", b: None, safe_verb: 14, safe_ai: 0 },
    Genre { name: "STRATEGY", pad: "POINT", b: None, safe_verb: 14, safe_ai: 4 },
    Genre { name: "LIFE SIM", pad: "WALK", b: None, safe_verb: 0, safe_ai: 0 },
    Genre { name: "SHOOTER", pad: "AIM", b: None, safe_verb: 11, safe_ai: 2 },
    Genre { name: "SPORTS", pad: "RUN", b: None, safe_verb: 11, safe_ai: 2 },
    Genre { name: "STEALTH", pad: "CREEP", b: Some("DUCK"), safe_verb: 14, safe_ai: 4 },
    Genre { name: "ARCADE", pad: "MOVE", b: None, safe_verb: 9, safe_ai: 5 },
];

pub struct Verb {
    /// Prompt keyword for the title model.
    pub kw: &'static str,
    pub phrase: &'static str,
    pub lp: &'static str,
    pub a: &'static str,
    pub b: Option<&'static str>,
    pub win: &'static str,
    /// Bit g set when genre g suits the verb.
    pub genres: u16,
    /// The setting needs one of these tags (0 = any setting).
    pub need: u8,
    /// Template title head (index into W2).
    pub tw: &'static str,
}

const fn g(list: &[usize]) -> u16 {
    let mut m = 0u16;
    let mut i = 0;
    while i < list.len() {
        m |= 1 << list[i];
        i += 1;
    }
    m
}

// Genre indices for the masks below.
const ACT: usize = 0;
const PUZ: usize = 1;
const PLA: usize = 2;
const RAC: usize = 3;
const RHY: usize = 4;
const ADV: usize = 5;
const STR: usize = 6;
const SIM: usize = 7;
const SHO: usize = 8;
const SPO: usize = 9;
const STE: usize = 10;
const ARC: usize = 11;

pub const VERBS: [Verb; 16] = [
    Verb { kw: "post", phrase: "DELIVERS PARCELS", lp: "GRAB, ROUTE, DROP OFF", a: "GRAB", b: Some("DROP"), win: "DELIVER 20 PARCELS", genres: g(&[ACT, PUZ, ADV, SIM, RAC]), need: 0, tw: "post" },
    Verb { kw: "dig", phrase: "DIGS FOR LOST THINGS", lp: "DIG, SIFT, HAUL UP", a: "DIG", b: None, win: "UNEARTH 6 RELICS", genres: g(&[ACT, PUZ, ADV, PLA]), need: WILD | DARK, tw: "dig" },
    Verb { kw: "fix", phrase: "FIXES BROKEN MACHINES", lp: "FIND, FIX, TEST", a: "FIX", b: None, win: "RESTART EVERY MACHINE", genres: g(&[PUZ, SIM, ACT, SHO]), need: MACHINE | CROWD, tw: "mend" },
    Verb { kw: "fly", phrase: "FLIES DAWN PATROLS", lp: "SOAR, DIVE, LAND", a: "FLAP", b: Some("DIVE"), win: "VISIT ALL 8 BEACONS", genres: g(&[ACT, RAC, SHO, ARC]), need: HIGH | WILD, tw: "soar" },
    Verb { kw: "hide", phrase: "SNEAKS PAST GUARDS", lp: "WATCH, WAIT, DASH", a: "HIDE", b: None, win: "REACH THE EXIT UNSEEN", genres: g(&[STE, PUZ, ADV]), need: DARK | CROWD | INDOOR, tw: "hide" },
    Verb { kw: "sort", phrase: "SORTS A HUGE MESS", lp: "GRAB, MATCH, SHELVE", a: "GRAB", b: Some("SWAP"), win: "CLEAR 5 FULL ROOMS", genres: g(&[PUZ, SIM, ARC]), need: INDOOR | CROWD | MACHINE, tw: "sort" },
    Verb { kw: "grow", phrase: "GROWS AN ODD GARDEN", lp: "PLANT, WATER, PICK", a: "PLANT", b: None, win: "FILL EVERY PLOT", genres: g(&[SIM, STR, PUZ]), need: WILD, tw: "seed" },
    Verb { kw: "fish", phrase: "FISHES FOR RARE CATCH", lp: "CAST, WAIT, REEL IN", a: "CAST", b: Some("REEL"), win: "LAND 10 RARE FISH", genres: g(&[SPO, SIM, ADV]), need: WATER, tw: "hook" },
    Verb { kw: "race", phrase: "RACES RIVAL CREWS", lp: "BOOST, DRIFT, PASS", a: "BOOST", b: Some("DRIFT"), win: "WIN ALL 6 HEATS", genres: g(&[RAC, SPO, ACT]), need: 0, tw: "rally" },
    Verb { kw: "stack", phrase: "STACKS FALLING CARGO", lp: "CATCH, TURN, STACK", a: "TURN", b: None, win: "BUILD 50 ROWS HIGH", genres: g(&[PUZ, ARC, ACT]), need: 0, tw: "pile" },
    Verb { kw: "help", phrase: "GUIDES LOST VISITORS", lp: "FIND, LEAD, WAVE ON", a: "WAVE", b: None, win: "BRING 12 GUESTS HOME", genres: g(&[ADV, SIM, STR]), need: CROWD | WILD, tw: "way" },
    Verb { kw: "catch", phrase: "CATCHES RUNAWAY PETS", lp: "CHASE, NET, RETURN", a: "NET", b: Some("DASH"), win: "RETURN ALL 15 PETS", genres: g(&[ACT, SPO, ARC, PLA, SHO]), need: 0, tw: "net" },
    Verb { kw: "bake", phrase: "COOKS FOR A CROWD", lp: "MIX, BAKE, SERVE", a: "MIX", b: Some("SERVE"), win: "SERVE 30 HAPPY GUESTS", genres: g(&[SIM, RHY, PUZ]), need: INDOOR | CROWD, tw: "oven" },
    Verb { kw: "spin", phrase: "DANCES THE LIGHTS ON", lp: "STEP, SPIN, HOLD BEAT", a: "STEP", b: Some("SPIN"), win: "LIGHT 4 FLOORS", genres: g(&[RHY, ARC, ACT]), need: 0, tw: "beat" },
    Verb { kw: "map", phrase: "MAPS UNKNOWN ROOMS", lp: "WALK, SKETCH, MARK", a: "MARK", b: None, win: "MAP EVERY ROOM", genres: g(&[ADV, STR, PLA, STE]), need: 0, tw: "map" },
    Verb { kw: "trade", phrase: "TRADES ODD GOODS", lp: "BUY, HAUL, SELL HIGH", a: "BUY", b: None, win: "EARN 999 COINS", genres: g(&[STR, SIM]), need: CROWD | WATER, tw: "stall" },
];

pub struct Setting {
    pub kw: &'static str,
    pub phrase: &'static str,
    pub tags: u8,
    /// Template title modifier (index into W1).
    pub tw: &'static str,
}

pub const SETTINGS: [Setting; 16] = [
    Setting { kw: "sea", phrase: "ON A WINDY SEA COAST", tags: WATER | WILD, tw: "salt" },
    Setting { kw: "pier", phrase: "AROUND A FOGGY HARBOR", tags: WATER | CROWD, tw: "dock" },
    Setting { kw: "cave", phrase: "IN DRIPPING CAVES", tags: DARK | WILD, tw: "echo" },
    Setting { kw: "mine", phrase: "DOWN AN OLD MINE", tags: DARK | MACHINE, tw: "ore" },
    Setting { kw: "farm", phrase: "ACROSS A HILL FARM", tags: WILD, tw: "hay" },
    Setting { kw: "city", phrase: "OVER CITY ROOFTOPS", tags: HIGH | CROWD, tw: "roof" },
    Setting { kw: "moon", phrase: "ON A QUIET MOON BASE", tags: COLD | DARK | MACHINE, tw: "lunar" },
    Setting { kw: "ice", phrase: "ON A CRACKING GLACIER", tags: COLD | WILD | HIGH, tw: "snow" },
    Setting { kw: "lab", phrase: "INSIDE A BUSY LAB", tags: INDOOR | MACHINE, tw: "atom" },
    Setting { kw: "camp", phrase: "AROUND A FOREST CAMP", tags: WILD | DARK, tw: "tent" },
    Setting { kw: "park", phrase: "IN A BUSY CITY PARK", tags: WILD | CROWD, tw: "kite" },
    Setting { kw: "mill", phrase: "INSIDE A WINDMILL", tags: INDOOR | MACHINE | HIGH, tw: "wind" },
    Setting { kw: "lake", phrase: "ON A STILL LAKE", tags: WATER | WILD, tw: "reed" },
    Setting { kw: "tower", phrase: "UP A CLOCK TOWER", tags: HIGH | INDOOR | MACHINE, tw: "tick" },
    Setting { kw: "town", phrase: "IN A MARKET TOWN", tags: CROWD, tw: "fair" },
    Setting { kw: "sky", phrase: "AMONG FLOATING ISLES", tags: HIGH | WILD, tw: "isle" },
];

pub struct Hero {
    pub name: &'static str,
    /// Alternative template modifier (index into W1).
    pub tw: &'static str,
}

pub const HEROES: [Hero; 16] = [
    Hero { name: "CAT", tw: "sun" },
    Hero { name: "OTTER", tw: "bay" },
    Hero { name: "ROBOT", tw: "gear" },
    Hero { name: "GHOST", tw: "mist" },
    Hero { name: "BEE", tw: "lily" },
    Hero { name: "MOLE", tw: "mud" },
    Hero { name: "CHEF", tw: "fire" },
    Hero { name: "PILOT", tw: "jet" },
    Hero { name: "GARDENER", tw: "pine" },
    Hero { name: "FOX", tw: "red" },
    Hero { name: "SNAIL", tw: "drip" },
    Hero { name: "CRAB", tw: "tide" },
    Hero { name: "OWL", tw: "bell" },
    Hero { name: "KNIGHT", tw: "tin" },
    Hero { name: "COURIER", tw: "rail" },
    Hero { name: "WITCH", tw: "glow" },
];

pub const ADJECTIVES: [&str; 8] = ["SLEEPY", "BRAVE", "TINY", "CLUMSY", "CURIOUS", "GRUMPY", "NERVOUS", "CHEERY"];

pub struct Twist {
    pub lines: [&'static str; 2],
    pub need: u8,
    pub forbid: u8,
}

pub const TWISTS: [Twist; 16] = [
    Twist { lines: ["EACH LEVEL FITS ON", "ONE SINGLE SCREEN"], need: 0, forbid: 0 },
    Twist { lines: ["THE WATER RISES", "A LITTLE EACH MINUTE"], need: WATER, forbid: 0 },
    Twist { lines: ["THE LIGHTS GO OUT", "EVERY 30 SECONDS"], need: DARK | INDOOR | MACHINE, forbid: 0 },
    Twist { lines: ["GRAVITY FLIPS WHEN", "THE BELL RINGS"], need: HIGH | MACHINE, forbid: 0 },
    Twist { lines: ["YOUR SHADOW REPEATS", "YOUR LAST MOVE"], need: 0, forbid: 0 },
    Twist { lines: ["FRESH SNOW HIDES", "EVERY TRACK"], need: COLD, forbid: INDOOR },
    Twist { lines: ["THE MAP REDRAWS", "ITSELF AT SUNSET"], need: 0, forbid: INDOOR },
    Twist { lines: ["THE CROWD GRADES", "YOU OUT LOUD"], need: CROWD, forbid: 0 },
    Twist { lines: ["STRONG WIND PUSHES", "YOU SIDEWAYS"], need: HIGH | WATER | WILD, forbid: INDOOR },
    Twist { lines: ["TOOLS BREAK AFTER", "THREE USES"], need: 0, forbid: 0 },
    Twist { lines: ["A RIVAL COPIES YOUR", "ROUTE ONE DAY LATER"], need: 0, forbid: 0 },
    Twist { lines: ["ECHOES REVEAL", "HIDDEN DOORS"], need: DARK, forbid: 0 },
    Twist { lines: ["EVERY CRATE YOU MOVE", "STAYS MOVED FOREVER"], need: 0, forbid: 0 },
    Twist { lines: ["THE WORLD SHRINKS", "A ROW EACH NIGHT"], need: 0, forbid: INDOOR },
    Twist { lines: ["MACHINES OBEY ONLY", "YOUR WHISTLE"], need: MACHINE, forbid: 0 },
    Twist { lines: ["BIRDS STEAL", "ANYTHING SHINY"], need: WILD, forbid: INDOOR },
];

/// A capability the kit really ships. Bank counts are what the kit's own
/// cartridges link: the stories260K runtime fills PRG banks 0-14 and 16-20,
/// Imagine's decoder takes nine banks, the speech and partner tables one.
pub struct Ai {
    pub name: &'static str,
    pub lines: [&'static str; 2],
    pub genres: u16,
    pub boards: u8,
    pub pref_board: u8,
    pub button: u8,
    pub action: &'static str,
    pub banks: u8,
    pub kit: &'static str,
}

pub const AIS: [Ai; 6] = [
    Ai { name: "LINES", lines: ["THE MODEL WRITES NPC", "LINES FROM YOUR DEEDS"], genres: g(&[ADV, STE, SIM, STR, PUZ]), boards: 3, pref_board: BOARD_MMC5, button: BTN_SELECT, action: "ASK", banks: 20, kit: "RUNTIME, NIB" },
    Ai { name: "PICTURES", lines: ["TYPED WORDS BECOME", "A PICTURE ON SCREEN"], genres: g(&[PUZ, ADV, SIM, STR]), boards: 1, pref_board: BOARD_SXROM, button: BTN_SELECT, action: "TYPE", banks: 9, kit: "IMAGINE, SAVE" },
    Ai { name: "SPEECH", lines: ["THE APU SPEAKS ANY", "LINE YOU TYPE"], genres: g(&[ACT, ADV, SPO, RHY, RAC, SHO]), boards: 1, pref_board: BOARD_SXROM, button: BTN_SELECT, action: "TALK", banks: 1, kit: "VOICE TABLE" },
    Ai { name: "PARTNER", lines: ["A LEARNED PARTNER", "PICKS ITS OWN MOVES"], genres: g(&[SPO, ACT, SHO, RAC, PLA, ARC]), boards: 1, pref_board: BOARD_SXROM, button: BTN_B, action: "CALL", banks: 1, kit: "POLICY TABLE" },
    Ai { name: "CHOICE", lines: ["THE MODEL PICKS ONE", "OF THREE LEGAL MOVES"], genres: g(&[STR, PUZ, STE, ADV, SIM]), boards: 1, pref_board: BOARD_SXROM, button: BTN_SELECT, action: "ASK", banks: 20, kit: "RUNTIME, HEAD" },
    Ai { name: "MUSIC", lines: ["THE MODEL EDITS THE", "HARMONY AS YOU PLAY"], genres: g(&[RHY, ARC, PLA, ACT]), boards: 1, pref_board: BOARD_SXROM, button: BTN_NONE, action: "", banks: 20, kit: "RUNTIME, APU" },
];

pub const BOARD_NAMES: [&str; 2] = ["MMC1 SXROM", "MMC5 EWROM"];
/// PRG banks for game code and art on every card, beside the AI's banks.
pub const GAME_BANKS: u8 = 2;
pub const BOARD_BANKS: u8 = 32;

/// Typed keyword -> (kind, value). Kind 0 setting, 1 verb, 2 hero, 3 genre.
/// A word matches when it starts with the key (keys are 3 or 4 letters).
pub const KEYWORDS: &[(&str, u8, u8)] = &[
    ("SEA", 0, 0), ("COAS", 0, 0), ("LIGH", 0, 0), ("BEAC", 0, 0), ("RAIN", 0, 0), ("STOR", 0, 0),
    ("HARB", 0, 1), ("PIER", 0, 1), ("DOCK", 0, 1), ("PORT", 0, 1), ("BOAT", 0, 1),
    ("CAVE", 0, 2), ("MINE", 0, 3), ("GOLD", 0, 3), ("FARM", 0, 4), ("BARN", 0, 4),
    ("CITY", 0, 5), ("ROOF", 0, 5), ("MOON", 0, 6), ("SPAC", 0, 6), ("STAR", 0, 6),
    ("ICE", 0, 7), ("SNOW", 0, 7), ("LAB", 0, 8), ("CAMP", 0, 9), ("FORE", 0, 9), ("WOOD", 0, 9),
    ("PARK", 0, 10), ("MILL", 0, 11), ("LAKE", 0, 12), ("POND", 0, 12), ("TOWE", 0, 13), ("CLOC", 0, 13),
    ("TOWN", 0, 14), ("MARK", 0, 14), ("SHOP", 0, 14), ("SKY", 0, 15), ("CLOU", 0, 15),
    ("MAIL", 1, 0), ("POST", 1, 0), ("DELI", 1, 0), ("LETT", 1, 0), ("DIG", 1, 1), ("FIX", 1, 2), ("REPA", 1, 2),
    ("FLY", 1, 3), ("FLIE", 1, 3), ("HIDE", 1, 4), ("SNEA", 1, 4), ("SORT", 1, 5), ("GROW", 1, 6), ("GARD", 1, 6),
    ("FISH", 1, 7), ("RACE", 1, 8), ("STAC", 1, 9), ("HELP", 1, 10), ("GUID", 1, 10), ("CATC", 1, 11),
    ("BAKE", 1, 12), ("COOK", 1, 12), ("DANC", 1, 13), ("MAP", 1, 14), ("EXPL", 1, 14), ("TRAD", 1, 15), ("SELL", 1, 15),
    ("CAT", 2, 0), ("KITT", 2, 0), ("OTTE", 2, 1), ("ROBO", 2, 2), ("GHOS", 2, 3), ("BEE", 2, 4), ("MOLE", 2, 5),
    ("CHEF", 2, 6), ("PILO", 2, 7), ("FOX", 2, 9), ("SNAI", 2, 10), ("CRAB", 2, 11), ("OWL", 2, 12),
    ("KNIG", 2, 13), ("COUR", 2, 14), ("WITC", 2, 15),
    ("PUZZ", 3, 1), ("JUMP", 3, 2), ("PLAT", 3, 2), ("RHYT", 3, 4), ("MUSI", 3, 4), ("QUES", 3, 5),
    ("WAR", 3, 6), ("SHOO", 3, 8), ("SPOR", 3, 9), ("BALL", 3, 9), ("SPY", 3, 10),
];

/// Title modifiers and heads. Every word is two or three tok512 tokens; each
/// list is prefix-free at token level (checked when the tables are built).
pub const W1: &[&str] = &[
    "salt", "tide", "foam", "gull", "cove", "wave", "bay", "dock", "fog", "echo", "drip", "bat", "glow",
    "ore", "rust", "rail", "lamp", "hay", "barn", "corn", "roof", "neon", "brick", "dust", "lunar",
    "moon", "berg", "snow", "ice", "cold", "atom", "gear", "cog", "tent", "log", "fire", "pine", "pond",
    "kite", "bench", "swing", "wind", "sail", "mill", "reed", "mist", "lily", "tick", "bell", "high",
    "coin", "stall", "fair", "sky", "isle", "sun", "jet", "red", "tin", "mud", "gold",
];

pub const W2: &[&str] = &[
    "run", "post", "mail", "route", "dig", "hole", "find", "fix", "mend", "patch", "soar", "wing",
    "hop", "hide", "den", "sort", "pile", "shelf", "seed", "root", "line", "hook", "bait", "lap", "race",
    "rally", "stack", "way", "help", "net", "catch", "pie", "bake", "oven", "jam", "spin", "beat",
    "step", "jig", "map", "path", "coin", "fair", "stall", "star",
];
