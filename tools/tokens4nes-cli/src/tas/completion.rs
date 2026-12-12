//! What "complete" means for each cartridge in this repository.
//!
//! A completion is the cartridge's own finished state, read from RAM and PRG-RAM
//! flags named in its source, plus rules that rule out skipping the content
//! (`never(...)`) or cancelling a model job (`nocancel`). Ending text alone is
//! never a completion. A movie whose `category` names one of these is verified
//! against exactly this goal, and the first broken rule is reported.
//!
//! `challenge` marks carts where the player can fail or lose; only those are
//! in the headline. Narrative carts whose only path to the end is a short series
//! of menu decisions (Midnight Signal, Low Water Village) have no definition here.

pub struct Completion {
    /// The movie `category` value.
    pub category: &'static str,
    pub title: &'static str,
    /// ROM file names this definition reads (`rom_name` in the movie).
    pub roms: &'static [&'static str],
    pub goal: &'static str,
    pub challenge: bool,
    /// Plain description with the source addresses, for docs and reports.
    pub rule: &'static str,
    /// Emulated frames a cold-start search may play from power-on.
    pub horizon: u32,
}

/// Comet Dispatch: `ZP_CD_*` and `CD_*` in examples/comet_dispatch/comet_dispatch.inc;
/// the CD01 receipt lives in battery PRG-RAM at `$6F80` (flat offset 0xF80).
/// Museum: `ZP_MM_*`, `MM_INSPECTED` in examples/museum/museum.inc; `mm_save_solved`
/// ORs each solved case's bit into `$6F84` under the MM01 header.
/// Tin Roof: `mode`, `home`, `away` in examples/tin_roof/rally.inc.
pub const COMPLETIONS: &[Completion] = &[
    Completion {
        category: "comet-dispatch-complete",
        title: "Comet Dispatch: a perfect 30/30 shift",
        roms: &["comet_dispatch_sxrom.nes"],
        goal: "prgtext:0xF80=CD01&prg:0xF84>=30&ram:0xB5>=30&never(ram:0x2C3!=0)&nocancel&nmi<=2273",
        challenge: true,
        rule: "The battery receipt at $6F80 reads CD01, its shift score $6F84 is 30 and the live score $B5 is 30, the maximum: the comet of each of the three waves was caught. Rule: no comet is ever missed (CD_MISSED $02C3 stays 0), so the shift that signs off is a perfect one. No model job was cancelled.",
        horizon: 600,
    },
    Completion {
        category: "museum-complete",
        title: "Museum of Missing Things: all six cases solved after inspecting every exhibit",
        roms: &["museum_sxrom.nes"],
        goal: "prgtext:0xF80=MM01&prg:0xF84==63&never(ram:0xB3==1,ram:0x200!=7)&nocancel&nmi<=2273",
        challenge: true,
        rule: "The battery record at $6F80 reads MM01 and its solved-case mask $6F84 is $3F: all six cases. Rule: on no frame is a case solved ($B3 = 1) while its evidence mask $0200 lacks any of the three exhibits, so every accusation follows inspecting all three. Wrong accusations are allowed, as in the game. No curator job was cancelled.",
        horizon: 4000,
    },
    Completion {
        category: "tin-roof-complete",
        title: "Tin Roof Rally: win the match to five",
        roms: &["tin_roof_sxrom.nes"],
        goal: "ram:0x10==2&ram:0x1A>=5&nmi<=2273",
        challenge: true,
        rule: "The match is over ($10 = 2) with the home side, the player's team, on five points ($1A >= 5; the match stops at five). Tin Roof has no model job to cancel.",
        horizon: 6000,
    },
];

pub fn find(category: &str) -> Option<&'static Completion> {
    COMPLETIONS.iter().find(|c| c.category == category)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tas::goal::Goal;

    #[test]
    fn every_completion_parses_and_is_named_once() {
        for (i, c) in COMPLETIONS.iter().enumerate() {
            let g = Goal::parse(c.goal).unwrap();
            assert_eq!(Goal::parse(&g.spec()).unwrap(), g, "{}", c.category);
            assert!(COMPLETIONS[..i].iter().all(|o| o.category != c.category));
            assert!(find(c.category).is_some());
            // No completion is ending text alone.
            assert!(!c.goal.contains("text:") || c.goal.contains("prgtext:"), "{}", c.category);
        }
        assert!(find("menu-skip").is_none());
    }
}
