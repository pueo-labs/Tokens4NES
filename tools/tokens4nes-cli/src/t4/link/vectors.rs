//! The official test vectors: a small set in `vectors/`, and the full files from a folder.
//!
//! Both become the same [`Case`] and go through the same [`check`]. Every text file says where
//! its values come from. The full files are too large for the repository.

use super::bytes::{Quiet, Refusal, Written, hex, unhex};
use super::mlkem::{self, ML_KEM_512, ML_KEM_768, Size};
use super::{chacha, hpke, keccak, random, x25519, xwing};
use crate::t4::shelf::json::{self, Value};
use std::path::Path;

/// The sets that are kept here, by name.
pub const KEPT: [(&str, &str); 8] = [
    ("SHA-3 and SHAKE", include_str!("vectors/sha3.txt")),
    ("KMAC256", include_str!("vectors/kmac.txt")),
    ("ML-KEM", include_str!("vectors/mlkem.txt")),
    ("X25519", include_str!("vectors/x25519.txt")),
    ("ChaCha20-Poly1305", include_str!("vectors/chacha.txt")),
    ("X-Wing", include_str!("vectors/xwing.txt")),
    ("HPKE", include_str!("vectors/hpke.txt")),
    ("generator", include_str!("vectors/drbg.txt")),
];

/// One official test: a kind, and its values by name.
#[derive(Debug, Default)]
pub struct Case {
    pub kind: String,
    pub fields: Vec<(String, String)>,
}

impl Case {
    fn new<const N: usize>(kind: &str, fields: [(&str, String); N]) -> Self {
        Self {
            kind: kind.into(),
            fields: fields.map(|(name, value)| (name.into(), value)).into(),
        }
    }
    fn find(&self, name: &str) -> Option<&str> {
        let field = self.fields.iter().find(|field| field.0 == name);
        field.map(|field| field.1.as_str())
    }
    /// The million rounds of RFC 7748 take many minutes.
    pub fn is_long(&self) -> bool {
        self.find("rounds") == Some("1000000")
    }
    fn text(&self, name: &str) -> Result<&str, String> {
        self.find(name).ok_or(format!("{name} is missing"))
    }
    pub fn bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        unhex(self.text(name)?).ok_or(format!("{name} is not hex"))
    }
    fn array<const N: usize>(&self, name: &str) -> Result<[u8; N], String> {
        let bytes = self.bytes(name)?;
        bytes
            .try_into()
            .map_err(|_| format!("{name} is not {N} bytes"))
    }
    fn number(&self, name: &str) -> Result<u32, String> {
        self.text(name)?
            .parse()
            .map_err(|_| format!("{name} is not a number"))
    }
    /// Compare with the official value, or with its SHA3-256 when only that is kept.
    fn want(&self, name: &str, found: &[u8]) -> Result<(), String> {
        let (want, found) = match self.find(name) {
            Some(want) => (want, hex(found)),
            None => (
                self.text(&format!("{name}#"))?,
                hex(&keccak::sha3_256(&[found])),
            ),
        };
        let same = want.eq_ignore_ascii_case(&found);
        same.then_some(())
            .ok_or(format!("{name} differs: found {found}"))
    }
    fn all(&self, name: &str) -> impl Iterator<Item = &str> {
        let fields = self.fields.iter().filter(move |field| field.0 == name);
        fields.map(|field| field.1.as_str())
    }
}

/// Read the text form.
pub fn read(text: &str) -> Result<Vec<Case>, String> {
    let mut cases: Vec<Case> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let wrong = || format!("line {}: {line:?}", number + 1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(kind) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            cases.push(Case::new(kind, []));
            continue;
        }
        let (name, value) = line.split_once(" =").ok_or_else(wrong)?;
        let case = cases.last_mut().ok_or_else(wrong)?;
        case.fields.push((name.into(), value.trim().into()));
    }
    Ok(cases)
}

fn words<const N: usize>(text: &str) -> Result<[Vec<u8>; N], String> {
    let parts: Option<Vec<_>> = text
        .split(' ')
        .map(|word| unhex(if word == "-" { "" } else { word }))
        .collect();
    let parts = parts.and_then(|parts| parts.try_into().ok());
    parts.ok_or(format!("{text:?} is not {N} values"))
}

fn say(refusal: Refusal) -> String {
    format!("refused: {refusal:?}")
}

/// Run one official test.
pub fn check(case: &Case) -> Result<(), String> {
    let size = || -> Result<&'static Size, String> {
        let name = case.text("size")?;
        let found = [&ML_KEM_512, &ML_KEM_768]
            .into_iter()
            .find(|size| size.name == name);
        found.ok_or(format!("{name} is not built"))
    };
    match case.kind.as_str() {
        "sha3-256" => case.want("digest", &keccak::sha3_256(&[&case.bytes("message")?])),
        "sha3-512" => {
            let mut out = [0; 64];
            keccak::sha3_512(&[&case.bytes("message")?], &mut out);
            case.want("digest", &out)
        }
        kind @ ("shake128" | "shake256") => {
            let mut sponge = match kind {
                "shake128" => keccak::Sponge::shake128(),
                _ => keccak::Sponge::shake256(),
            };
            sponge.absorb(&case.bytes("message")?);
            let mut out = vec![0; case.bytes("output")?.len()];
            sponge.finish().read(&mut out);
            case.want("output", &out)
        }
        // KMAC256 on its own, and as the key derivation function of SP 800-108r1, section 4.4.
        "kmac256" => {
            let mut kmac = keccak::Kmac::new(&case.bytes("key")?, &case.bytes("label")?);
            kmac.absorb(&case.bytes("context")?);
            let mut out = vec![0; case.bytes("out")?.len()];
            kmac.finish(&mut out);
            case.want("out", &out)
        }
        "x25519" => {
            let out = x25519::x25519(&case.array("key")?, &case.array("point")?, &mut Quiet);
            case.want("out", out.open())
        }
        "x25519-many" => {
            let (mut k, mut u) = (x25519::BASE, x25519::BASE);
            for _ in 0..case.number("rounds")? {
                (k, u) = (*x25519::x25519(&k, &u, &mut Quiet).open(), k);
            }
            case.want("out", &k)
        }
        "chacha20-block" => {
            let (key, nonce) = (case.array("key")?, case.array("nonce")?);
            let out = chacha::block(&key, case.number("counter")?, &nonce, &mut Quiet);
            case.want("stream", &out.open()[..case.bytes("stream")?.len()])
        }
        "chacha20" => {
            let mut text = case.bytes("text")?;
            let (key, nonce) = (case.array("key")?, case.array("nonce")?);
            chacha::stream(&key, case.number("counter")?, &nonce, &mut text);
            case.want("hidden", &text)
        }
        "poly1305" => {
            let mut poly = chacha::Poly1305::new(&case.array("key")?);
            poly.add(&case.bytes("text")?);
            case.want("tag", &poly.finish())
        }
        "aead" => {
            let (key, nonce) = (case.array("key")?, case.array("nonce")?);
            let (aad, text) = (case.bytes("aad")?, case.bytes("text")?);
            let sealed = chacha::Job::seal(&key, &nonce, &aad, text).finish();
            let (hidden, tag) = sealed.map_err(say)?;
            case.want("hidden", &hidden)?;
            case.want("tag", &tag)?;
            let opened = chacha::Job::open(&key, &nonce, &aad, hidden, tag).finish();
            let (text, _) = opened.map_err(say)?;
            case.want("text", &text)
        }
        "mlkem-key" => {
            let (d, z) = (case.array("d")?, case.array("z")?);
            let (public, private) = mlkem::key_pair(size()?, &d, &z, &mut Quiet);
            case.want("public", &public)?;
            case.want("private", &private.0)
        }
        "mlkem-send" => {
            let (public, m) = (case.bytes("public")?, case.array("m")?);
            let (shared, sent) =
                mlkem::encapsulate(size()?, &public, &m, &mut Quiet).map_err(say)?;
            case.want("ciphertext", &sent)?;
            case.want("shared", shared.open())
        }
        "mlkem-open" => {
            let private = match case.find("private") {
                Some(_) => case.bytes("private")?,
                None => {
                    let (d, z) = (case.array("d")?, case.array("z")?);
                    mlkem::key_pair(size()?, &d, &z, &mut Quiet).1.0.clone()
                }
            };
            let sent = case.bytes("ciphertext")?;
            let shared = mlkem::decapsulate(size()?, &private, &sent, &mut Quiet).map_err(say)?;
            case.want("shared", shared.open())
        }
        kind @ ("mlkem-check-public" | "mlkem-check-private") => {
            let found = match kind {
                "mlkem-check-public" => mlkem::check_public_key(size()?, &case.bytes("public")?),
                _ => mlkem::check_private_key(size()?, &case.bytes("private")?),
            };
            let agrees = found.is_ok() == (case.number("good")? == 1);
            agrees
                .then_some(())
                .ok_or(format!("the check said {found:?}"))
        }
        "xwing-key" => {
            let public = xwing::public_key(&case.array("private")?, &mut Quiet);
            case.want("public", &public)
        }
        "xwing-send" => {
            let (public, chance) = (case.bytes("public")?, case.array("chance")?);
            let (shared, sent) = xwing::encapsulate(&public, &chance, &mut Quiet).map_err(say)?;
            case.want("ciphertext", &sent)?;
            case.want("shared", shared.open())
        }
        "xwing-open" => {
            let (private, sent) = (case.array("private")?, case.bytes("ciphertext")?);
            let shared = xwing::decapsulate(&private, &sent, &mut Quiet).map_err(say)?;
            case.want("shared", shared.open())
        }
        // NIST changed the lowest bit of one byte, and kept the secret from before the change.
        // FIPS 203 and the draft both ask for another secret then.
        "xwing-changed" => {
            let (private, mut sent) = (case.array("private")?, case.bytes("ciphertext")?);
            let open = |sent: &[u8]| xwing::decapsulate(&private, sent, &mut Quiet).map_err(say);
            let changed = open(&sent)?;
            if case.want("shared", changed.open()).is_ok() {
                return Err("a changed ciphertext gave the secret of the good one".into());
            }
            let at = case.number("at")? as usize;
            *sent.get_mut(at).ok_or("at is too large")? ^= 1;
            case.want("shared", open(&sent)?.open())
        }
        // NIST wrote zeros for the ML-KEM half of the chance. Opening gives the half that was
        // used, and sending with it has to make the same ciphertext.
        "xwing-send-half" => {
            let (private, sent) = (case.array("private")?, case.bytes("ciphertext")?);
            let mut notes = Written::default();
            let shared = xwing::decapsulate(&private, &sent, &mut notes).map_err(say)?;
            case.want("shared", shared.open())?;
            let m = notes.0.iter().find(|note| note.0 == "m again");
            let mut chance: [u8; 64] = case.array("chance")?;
            chance[..32].copy_from_slice(&m.ok_or("no m")?.1);
            let public = case.bytes("public")?;
            let (shared, sent) = xwing::encapsulate(&public, &chance, &mut Quiet).map_err(say)?;
            case.want("ciphertext", &sent)?;
            case.want("shared", shared.open())
        }
        "hpke" => check_hpke(case),
        "drbg" => {
            let mut steps = Vec::new();
            for (name, value) in &case.fields {
                match name.as_str() {
                    "stir" => {
                        let [seed, extra] = words(value)?;
                        steps.push((Some(seed), extra));
                    }
                    "draw" => {
                        let [extra] = words(value)?;
                        steps.push((None, extra));
                    }
                    _ => {}
                }
            }
            let (seed, personal) = (case.bytes("seed")?, case.bytes("personal")?);
            let length = case.bytes("out")?.len();
            case.want("out", &random::official(&seed, &personal, &steps, length))
        }
        kind => Err(format!("there is no test called {kind:?}")),
    }
}

fn check_hpke(case: &Case) -> Result<(), String> {
    let (private, chance) = (case.array("private")?, case.array("chance")?);
    let info = case.bytes("info")?;
    let public = xwing::public_key(&private, &mut Quiet);
    case.want("public", &public)?;
    let mut notes = Written::default();
    let made = hpke::send(&public, &chance, &info, hpke::NOTHING, &mut notes);
    let (sent, mut sender) = made.map_err(say)?;
    case.want("sent", &sent)?;
    for (name, note) in [
        ("shared", "X-Wing secret"),
        ("key", "HPKE key"),
        ("nonce", "HPKE base nonce"),
        ("exporter", "HPKE exporter secret"),
    ] {
        let found = notes.0.iter().find(|(name, _)| name == note);
        case.want(name, &found.ok_or(format!("no {note}"))?.1)?;
    }
    let taken = hpke::receive(&private, &sent, &info, hpke::NOTHING, &mut Quiet);
    let mut receiver = taken.map_err(say)?;
    for sequence in 0.. {
        let Some(line) = case.find(&format!("seal {sequence}")) else {
            break;
        };
        let [aad, text, want] = words(line)?;
        let sealed = sender.seal(&aad, &text).map_err(say)?;
        if sealed != want || receiver.open(&aad, &sealed).map_err(say)? != text {
            return Err(format!("sealed text {sequence} differs"));
        }
    }
    for line in case.all("export") {
        let [context, want] = words(line)?;
        let mut out = vec![0; want.len()];
        hpke::export(&hpke::HYBRID, &receiver.exporter, &[&context], &mut out);
        if out != want {
            return Err(format!("the export for {} differs", hex(&context)));
        }
    }
    Ok(())
}

/// The official files that the full run wants, and where they come from.
pub const FULL: [(&str, &str); 14] = [
    (NIST, "SHA3-256-2.0"),
    (NIST, "SHA3-512-2.0"),
    (NIST, "SHAKE-128-1.0"),
    (NIST, "SHAKE-256-1.0"),
    (NIST, "SHAKE-128-FIPS202"),
    (NIST, "SHAKE-256-FIPS202"),
    (NIST, "KDF-KMAC-Sp800-108r1"),
    (NIST, "ML-KEM-keyGen-FIPS203"),
    (NIST, "ML-KEM-encapDecap-FIPS203"),
    (NIST, "ML-KEM-encapDecap-FIPS203-tr1"),
    (NIST, "X-WING-keyGen-1.0"),
    (NIST, "X-WING-encapDecap-1.0"),
    (NIST, "xofDRBG-SHAKE-256-SP800-90Ar2"),
    (HPKE, "hpke-pq-test-vectors"),
];
const NIST: &str =
    "github.com/usnistgov/ACVP-Server, gen-val/json-files/NAME/internalProjection.json";
const HPKE: &str = "github.com/hpkewg/hpke-pq, test-vectors.json";

/// What a full file gave: tests that passed, and tests for things that are not built here.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub passed: usize,
    pub left_out: usize,
}

/// Run one official file, saved as `NAME.json`.
pub fn full(folder: &Path, name: &str) -> Result<Count, String> {
    let path = folder.join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let value = json::parse(&text)?;
    let mut count = Count::default();
    for found in cases(name, &value)? {
        match found {
            None => count.left_out += 1,
            Some(case) => {
                let at = || case.find("source").unwrap_or_default().to_string();
                check(&case).map_err(|problem| format!("{name}, test {}: {problem}", at()))?;
                count.passed += 1;
            }
        }
    }
    Ok(count)
}

fn text(value: &Value, name: &str) -> Result<String, String> {
    match value.get(name) {
        Some(Value::Text(text)) => Ok(text.clone()),
        Some(Value::Null) | None => Ok(String::new()),
        Some(other) => Ok(other.to_string()),
    }
}

fn list<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], String> {
    let found = value.get(name).and_then(Value::as_list);
    found.ok_or(format!("there is no list called {name}"))
}

/// Official tests as cases. `None` for what this code does not do: bit lengths that are not
/// whole bytes, ML-KEM-1024, other HPKE suites, and the very long and chained hash tests.
fn cases(name: &str, file: &Value) -> Result<Vec<Option<Case>>, String> {
    if name == "hpke-pq-test-vectors" {
        let all = file.as_list().ok_or("this is not a list")?;
        return all.iter().map(hpke_case).collect();
    }
    let mut out = Vec::new();
    for group in list(file, "testGroups")? {
        for test in list(group, "tests")? {
            let case = nist_case(name, group, test)?.map(|mut case| {
                let id = text(test, "tcId").unwrap_or_default();
                case.fields.push(("source".into(), id));
                case
            });
            out.push(case);
        }
    }
    Ok(out)
}

fn hpke_case(test: &Value) -> Result<Option<Case>, String> {
    if text(test, "suite_id")? != "48504b45647a00110003" || text(test, "mode")? != "0" {
        return Ok(None);
    }
    let mut case = Case::new("hpke", []);
    for (ours, theirs) in [
        ("info", "info"),
        ("chance", "ikmE"),
        ("private", "skRm"),
        ("public", "pkRm"),
        ("sent", "enc"),
        ("shared", "shared_secret"),
        ("key", "key"),
        ("nonce", "base_nonce"),
        ("exporter", "exporter_secret"),
    ] {
        case.fields.push((ours.into(), text(test, theirs)?));
    }
    for (number, line) in list(test, "encryptions")?.iter().enumerate() {
        let value = [text(line, "aad")?, text(line, "pt")?, text(line, "ct")?].join(" ");
        case.fields.push((format!("seal {number}"), value));
    }
    for line in list(test, "exports")? {
        let value = [
            text(line, "exporter_context")?,
            text(line, "exported_value")?,
        ]
        .join(" ");
        case.fields.push(("export".into(), value));
    }
    Ok(Some(case))
}

fn nist_case(name: &str, group: &Value, test: &Value) -> Result<Option<Case>, String> {
    let get = |field: &str| text(test, field);
    let bits = |field: &str| {
        get(field)?
            .parse::<usize>()
            .map_err(|e| format!("{field}: {e}"))
    };
    let size = text(group, "parameterSet")?;
    let good = || {
        Ok::<_, String>(
            if get("testPassed")? == "true" {
                "1"
            } else {
                "0"
            }
            .to_string(),
        )
    };
    let function = text(group, "function")?;
    if size == "ML-KEM-1024" {
        return Ok(None);
    }
    Ok(Some(match (name, function.as_str()) {
        (hash, _) if hash.starts_with("SHA") => {
            let shake = hash.starts_with("SHAKE");
            let whole =
                text(group, "testType")? == "AFT" || (shake && text(group, "testType")? == "VOT");
            if !whole || bits("len")? % 8 != 0 || (shake && bits("outLen")? % 8 != 0) {
                return Ok(None);
            }
            // An empty message is written as one zero byte.
            let message = get("msg")?[..bits("len")? / 4].to_string();
            match hash {
                "SHA3-256-2.0" => {
                    Case::new("sha3-256", [("message", message), ("digest", get("md")?)])
                }
                "SHA3-512-2.0" => {
                    Case::new("sha3-512", [("message", message), ("digest", get("md")?)])
                }
                hash if hash.starts_with("SHAKE-128") => {
                    Case::new("shake128", [("message", message), ("output", get("md")?)])
                }
                _ => Case::new("shake256", [("message", message), ("output", get("md")?)]),
            }
        }
        ("KDF-KMAC-Sp800-108r1", _) => {
            if text(group, "macMode")? != "KMAC-256" || bits("derivedKeyLength")? % 8 != 0 {
                return Ok(None);
            }
            Case::new(
                "kmac256",
                [
                    ("key", get("keyDerivationKey")?),
                    ("context", get("context")?),
                    ("label", get("label")?),
                    ("out", get("derivedKey")?),
                ],
            )
        }
        ("ML-KEM-keyGen-FIPS203", _) => Case::new(
            "mlkem-key",
            [
                ("size", size),
                ("d", get("d")?),
                ("z", get("z")?),
                ("public", get("ek")?),
                ("private", get("dk")?),
            ],
        ),
        (name, "encapsulation") if name.starts_with("ML-KEM") => Case::new(
            "mlkem-send",
            [
                ("size", size),
                ("public", get("ek")?),
                ("m", get("m")?),
                ("ciphertext", get("c")?),
                ("shared", get("k")?),
            ],
        ),
        (name, "decapsulation") if name.starts_with("ML-KEM") => Case::new(
            "mlkem-open",
            [
                ("size", size),
                ("private", get("dk")?),
                ("ciphertext", get("c")?),
                ("shared", get("k")?),
            ],
        ),
        (_, "encapsulationKeyCheck") => Case::new(
            "mlkem-check-public",
            [("size", size), ("public", get("ek")?), ("good", good()?)],
        ),
        (_, "decapsulationKeyCheck") => Case::new(
            "mlkem-check-private",
            [("size", size), ("private", get("dk")?), ("good", good()?)],
        ),
        ("X-WING-keyGen-1.0", _) => Case::new(
            "xwing-key",
            [("private", get("seed")?), ("public", get("pk")?)],
        ),
        ("X-WING-encapDecap-1.0", "encapsulation") => Case::new(
            "xwing-send-half",
            [
                ("private", get("dk")?),
                ("public", get("pk")?),
                ("chance", get("eseed")?),
                ("ciphertext", get("ct")?),
                ("shared", get("ss")?),
            ],
        ),
        ("X-WING-encapDecap-1.0", _) => {
            let (kind, at) = match get("reason")?.as_str() {
                "modified ctM" => ("xwing-changed", "0"),
                "modified ctX" => ("xwing-changed", "1088"),
                _ => ("xwing-open", ""),
            };
            Case::new(
                kind,
                [
                    ("private", get("dk")?),
                    ("ciphertext", get("ct")?),
                    ("shared", get("ss")?),
                    ("at", at.into()),
                ],
            )
        }
        ("xofDRBG-SHAKE-256-SP800-90Ar2", _) => {
            if bits("outputLength")? % 8 != 0 {
                return Ok(None);
            }
            let mut case = Case::new(
                "drbg",
                [
                    ("seed", get("entropyInput")?),
                    ("personal", get("persoString")?),
                    ("out", get("returnedBits")?),
                ],
            );
            for step in list(test, "otherInput")? {
                let extra = text(step, "additionalInput")?;
                let (name, value) = match text(step, "intendedUse")?.as_str() {
                    "reseed" => ("stir", format!("{} {extra}", text(step, "entropyInput")?)),
                    _ => ("draw", extra),
                };
                case.fields.push((name.into(), value));
            }
            case
        }
        _ => return Err(format!("{name} has a test that is not known here")),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kept_vector_passes() {
        for (name, text) in KEPT {
            let cases = read(text).unwrap();
            assert!(!cases.is_empty(), "{name}");
            for case in &cases {
                let source = case.text("source").unwrap();
                // See the test below.
                if case.is_long() {
                    continue;
                }
                check(case).unwrap_or_else(|problem| panic!("{name}, {source}: {problem}"));
            }
        }
    }

    #[test]
    #[ignore = "takes many minutes"]
    fn a_million_rounds_of_x25519() {
        let cases = read(KEPT[3].1).unwrap();
        let long = cases.iter().find(|case| case.is_long());
        check(long.unwrap()).unwrap();
    }

    #[test]
    fn a_wrong_official_value_is_noticed() {
        for (name, text) in KEPT {
            for mut case in read(text).unwrap() {
                let last = case.fields.iter_mut().rfind(|field| field.0 != "good");
                let value = &mut last.unwrap().1;
                let digit = if value.pop() == Some('0') { '1' } else { '0' };
                value.push(digit);
                if case.kind != "x25519-many" && !case.kind.starts_with("mlkem-check") {
                    assert!(check(&case).is_err(), "{name}: {:?}", case.find("source"));
                }
            }
        }
    }
}
