//! What all sprites of a game share: one table of 256 tiles, four palettes and
//! one height. Two pictures that each fit alone can still be loaded over each
//! other, and then the game shows the wrong one without any error.

use super::super::run::game::{FILE, advice};
use super::super::shelf::report::{Evidence, Finding, Fix};
use super::color::codes_text;
use super::fit::{Set, plain, set_of};
use super::plan::{Kind, Plan, TABLE};
use super::sprite::Sprites;

type Palettes = [Option<[u8; 3]>; 4];

/// What one sprite picture takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    name: String,
    /// Pictures that are never loaded at the same time as this one.
    apart: Vec<String>,
    tall: bool,
    table: usize,
    first: usize,
    count: usize,
    /// The palettes its sprites name, and what they need of each.
    palettes: Palettes,
    needs: [Set; 4],
}

impl Share {
    pub fn of(plan: &Plan, fitted: &Sprites) -> Self {
        Self {
            name: plan.name.clone(),
            apart: plan.apart.clone(),
            tall: fitted.tall,
            table: if fitted.tall { plan.table } else { 0 },
            first: fitted.base,
            count: fitted.tiles.len(),
            palettes: std::array::from_fn(|i| fitted.used[i].then_some(fitted.palettes[i])),
            needs: fitted.needs,
        }
    }

    fn meets(&self, other: &Self) -> bool {
        !self.apart.contains(&other.name) && !other.apart.contains(&self.name)
    }

    fn end(&self) -> usize {
        self.first + self.count
    }

    fn same_tiles(&self, other: &Self) -> bool {
        self.table == other.table && self.first < other.end() && other.first < self.end()
    }

    /// Palettes both use with different colours.
    fn same_palettes(&self, other: &Self) -> Vec<usize> {
        let differ = |i: &usize| match (self.palettes[*i], other.palettes[*i]) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        };
        (0..4).filter(differ).collect()
    }
}

/// The pictures that come first when two want the same place: those that say
/// where they belong, then the order of the project file.
pub fn order(plans: &mut [Plan]) {
    plans.sort_by_key(|plan| plan.reserve == 0 && plan.palettes.iter().all(Option::is_none));
}

/// The palettes that pictures placed before this one use.
pub fn taken(placed: &[Share], plan: &Plan) -> Palettes {
    let meets =
        |share: &&Share| !share.apart.contains(&plan.name) && !plan.apart.contains(&share.name);
    std::array::from_fn(|i| {
        placed
            .iter()
            .filter(meets)
            .find_map(|share| share.palettes[i])
    })
}

/// Whether `new` can be loaded together with everything placed before it. If
/// not, say so, with the lines that give it room, and where it would then be.
pub fn check(placed: &[Share], plan: &Plan, new: &Share) -> Option<(Finding, Share)> {
    let others: Vec<&Share> = placed.iter().filter(|other| new.meets(other)).collect();
    let apart = |other: &Share| {
        advice(format!(
            "If the two are never on the screen together and the game loads one at a time, write under that line instead: apart {}",
            other.name
        ))
    };
    let base = |title: String| Finding {
        rule: "nes.sprites-together".into(),
        title,
        file: Some(FILE.into()),
        line: plan.line,
        area: Some(format!("art {}", new.name)),
        evidence: Some(Evidence::Calculated),
        ..Finding::default()
    };
    if let Some(other) = others.iter().find(|other| other.tall != new.tall) {
        let high = |share: &Share| if share.tall { "8 by 16" } else { "8 by 8" };
        let mut finding = base(format!(
            "{} uses sprites of {}, and {} of {}",
            new.name,
            high(new),
            other.name,
            high(other)
        ));
        finding.limit = Some("one height for all sprites".into());
        finding.why = Some("The console draws every sprite at the height $2000 asks for.".into());
        let Kind::Sprite { width, height, .. } = plan.kind else {
            return None;
        };
        let tall = if other.tall { " tall" } else { "" };
        finding.fixes = vec![
            advice(format!(
                "End the line of {} in {FILE} with: as sprite {width}x{height}{tall}",
                new.name
            )),
            apart(other),
        ];
        return Some((finding, new.clone()));
    }
    let clash = others
        .iter()
        .find(|other| new.same_tiles(other) || !new.same_palettes(other).is_empty())?;
    let mut both = Vec::new();
    if new.same_tiles(clash) {
        let (first, last) = (new.first.max(clash.first), new.end().min(clash.end()) - 1);
        both.push(if first == last {
            format!("tile {first}")
        } else {
            format!("tiles {first} to {last}")
        });
    }
    both.extend(
        new.same_palettes(clash)
            .iter()
            .map(|i| format!("palette {i}")),
    );

    let mut finding = base(format!("{} would be loaded over {}", new.name, clash.name));
    finding.found = Some(format!("both use {}", both.join(" and ")));
    finding.limit = Some(format!(
        "{TABLE} tiles and 4 palettes for all sprites together"
    ));
    finding.why = Some(
        "The one loaded last replaces the other, and the game shows wrong tiles or colours.".into(),
    );
    let mut moved = new.clone();
    let first = others
        .iter()
        .any(|other| new.same_tiles(other))
        .then(|| free_tiles(&others, new));
    let recolor = others
        .iter()
        .any(|other| !new.same_palettes(other).is_empty());
    let palettes = recolor.then(|| free_palettes(&others, new));
    let mut lines = Vec::new();
    match first {
        Some(None) => finding.fixes.push(advice(format!(
            "There is no room for {} tiles more. Use fewer frames, or cut the sheet in two and load one at a time.",
            new.count
        ))),
        Some(Some(first)) => {
            lines.push(format!("  reserve {first}"));
            moved.first = first;
        }
        None => {}
    }
    match palettes {
        Some(None) => {
            let known: Vec<String> = taken(placed, plan)
                .iter()
                .enumerate()
                .filter_map(|(i, palette)| Some(format!("{i}: {}", codes_text(&(*palette)?))))
                .collect();
            finding.fixes.push(advice(format!(
                "All 4 palettes are taken. Paint {} with the colours of one of them: {}",
                new.name,
                known.join("   ")
            )));
        }
        Some(Some(palettes)) => {
            for (i, codes) in palettes.iter().enumerate() {
                if let Some(codes) = codes {
                    lines.push(format!("  palette {i} {}", codes_text(codes)));
                }
            }
            moved.palettes = palettes;
        }
        None => {}
    }
    if !lines.is_empty() {
        let old = if plan.reserve > 0 || plan.palettes.iter().any(Option::is_some) {
            ", in place of its reserve and palette lines"
        } else {
            ""
        };
        finding.fixes.insert(
            0,
            Fix {
                text: format!(
                    "Put this under the line art {} in {FILE}{old}:\n          {}\n          Then convert again.",
                    new.name,
                    lines.join("\n          ")
                ),
                evidence: Some(Evidence::Calculated),
            },
        );
    }
    finding.fixes.push(apart(clash));
    Some((finding, moved))
}

/// The first place in the table where `new` touches nothing.
fn free_tiles(others: &[&Share], new: &Share) -> Option<usize> {
    let step = if new.tall { 2 } else { 1 };
    let last = TABLE.checked_sub(new.count)?;
    (0..=last).step_by(step).find(|&first| {
        let tried = Share {
            first,
            ..new.clone()
        };
        others.iter().all(|other| !tried.same_tiles(other))
    })
}

/// Numbers for the palettes of `new`: its own where nobody else has them, one
/// of the others where that holds all it needs, and else an empty one.
fn free_palettes(others: &[&Share], new: &Share) -> Option<Palettes> {
    let taken: Palettes =
        std::array::from_fn(|i| others.iter().find_map(|other| other.palettes[i]));
    let mut out: Palettes = [None; 4];
    for (i, own) in new.palettes.iter().enumerate() {
        let Some(own) = own else { continue };
        let needs = new.needs[i];
        let holds = |palette: &[u8; 3]| set_of(&palette.map(plain)) & needs == needs;
        let free = |j: &usize| taken[*j].is_none() && out[*j].is_none();
        if let Some(j) = (0..4).find(|&j| taken[j].as_ref().is_some_and(holds)) {
            out[j] = taken[j];
        } else {
            let j = std::iter::once(i).chain(0..4).find(free)?;
            out[j] = Some(*own);
        }
    }
    Some(out)
}
