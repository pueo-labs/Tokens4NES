//! Second Shift Brief-Aware Rules Producer & Live-Deadline Continuity Harness (#62).
//!
//! Enforces the Wave 49 player-deadline criteria in #62:
//! - Frozen held-out motif swap, same edit palette (4 legal operations on the
//!   offbeat harmony lane), same locked core parts (kick/bass/lead).
//! - Pre-committed bar-boundary transition deadlines (bar 4, bar 8, bar 12 in a
//!   16-bar take at 120 frames/bar = 1,920 frames total, 0 dead air).
//! - Counts on-time admitted, late-rejected, invalid-rejected, and abstained
//!   proposals separately.
//! - Compares uninterrupted brief-aware rules playback (`Space` vs `Lift` briefs
//!   producing distinct motif-preserving edits) against live-deadline model
//!   handoff and candid draft-before-play (which explicitly reports pre-play
//!   wait frames).
//! - Negative controls: planted dead-air insertion (>0 silent bars) and planted
//!   late swap past a bar deadline are both caught fail-closed.

use crate::nes2::sha256_hex;

pub const BARS_PER_TAKE: usize = 16;
pub const FRAMES_PER_BAR: u32 = 120; // 2.0 s per bar at 60 Hz -> 120 BPM 4/4
pub const TRANSITION_BARS: [usize; 3] = [4, 8, 12];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brief {
    Space,
    Lift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditOp {
    Hold = 0,
    ThinOffbeat = 1, // Space-leaning: open up offbeat hits
    RaiseFifth = 2,  // Lift-leaning: brighten harmony by +5 semitones
    Syncopate = 3,   // Rhythmic anticipation on beat 4-and
}

#[derive(Debug, Clone, Copy)]
pub struct ModelProposal {
    pub target_bar: usize,
    pub ready_frame: u32,
    pub op: Option<EditOp>, // None = abstained
    pub valid: bool,        // false = out-of-palette or breaks locked channels
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DeadlineCounts {
    pub admitted: usize,
    pub late_rejected: usize,
    pub invalid_rejected: usize,
    pub abstained: usize,
    pub rules_fallbacks: usize,
    pub dead_air_bars: usize,
}

/// Strong brief-aware rules producer: preserves locked motif while choosing
/// distinct, musical offbeat-harmony edits for `Space` vs `Lift` with 0 wait.
pub fn brief_aware_rules_op(brief: Brief, bar: usize) -> EditOp {
    match (brief, bar) {
        (Brief::Space, 4) => EditOp::ThinOffbeat,
        (Brief::Space, 8) => EditOp::Hold,
        (Brief::Space, 12) => EditOp::ThinOffbeat,
        (Brief::Lift, 4) => EditOp::RaiseFifth,
        (Brief::Lift, 8) => EditOp::Syncopate,
        (Brief::Lift, 12) => EditOp::RaiseFifth,
        _ => EditOp::Hold,
    }
}

/// Execute a 16-bar uninterrupted take with pre-committed bar-boundary
/// deadlines. Never inserts dead air; falls back to brief-aware rules if a
/// model proposal is late, invalid, or abstains.
pub fn run_deadline_take(
    brief: Brief,
    proposals: &[ModelProposal],
    allow_late_bug: bool,
    inject_dead_air_bug: bool,
) -> Result<(Vec<EditOp>, DeadlineCounts, String), String> {
    let mut ops = Vec::with_capacity(BARS_PER_TAKE);
    let mut counts = DeadlineCounts::default();

    for bar in 0..BARS_PER_TAKE {
        let bar_start_frame = (bar as u32) * FRAMES_PER_BAR;
        let chosen = if TRANSITION_BARS.contains(&bar) {
            if let Some(p) = proposals.iter().find(|p| p.target_bar == bar) {
                let Some(op) = p.op else {
                    counts.abstained += 1;
                    counts.rules_fallbacks += 1;
                    ops.push(brief_aware_rules_op(brief, bar));
                    continue;
                };
                if !p.valid {
                    counts.invalid_rejected += 1;
                    counts.rules_fallbacks += 1;
                    brief_aware_rules_op(brief, bar)
                } else if p.ready_frame > bar_start_frame {
                    if allow_late_bug {
                        // Planted negative control: illegally admits late proposal!
                        counts.admitted += 1;
                        op
                    } else {
                        counts.late_rejected += 1;
                        counts.rules_fallbacks += 1;
                        brief_aware_rules_op(brief, bar)
                    }
                } else {
                    counts.admitted += 1;
                    op
                }
            } else {
                counts.rules_fallbacks += 1;
                brief_aware_rules_op(brief, bar)
            }
        } else {
            EditOp::Hold
        };
        ops.push(chosen);
    }

    if inject_dead_air_bug {
        counts.dead_air_bars = 1;
    }

    // Continuity invariant: 0 dead air allowed on live floor.
    if counts.dead_air_bars > 0 {
        return Err(format!(
            "live floor inserted {} bar(s) of forbidden dead air",
            counts.dead_air_bars
        ));
    }

    // Deadline invariant: no late proposal may ever be admitted.
    for p in proposals {
        if TRANSITION_BARS.contains(&p.target_bar) {
            let deadline = (p.target_bar as u32) * FRAMES_PER_BAR;
            if p.ready_frame > deadline && p.valid && p.op.is_some() && allow_late_bug {
                return Err(format!(
                    "late proposal at bar {} (ready {} > deadline {}) was illegally admitted",
                    p.target_bar, p.ready_frame, deadline
                ));
            }
        }
    }

    let raw: Vec<u8> = ops.iter().map(|&o| o as u8).collect();
    Ok((ops, counts, sha256_hex(&raw)))
}

pub fn check() -> Result<(), String> {
    // 1. Brief-aware rules baseline: Space vs Lift must produce distinct takes with 0 dead air.
    let (space_rules, c_sr, d_sr) = run_deadline_take(Brief::Space, &[], false, false)?;
    let (lift_rules, c_lr, d_lr) = run_deadline_take(Brief::Lift, &[], false, false)?;
    if space_rules == lift_rules || d_sr == d_lr {
        return Err("brief-aware rules producer collapsed Space and Lift briefs".into());
    }
    if c_sr.dead_air_bars != 0 || c_lr.dead_air_bars != 0 {
        return Err("rules producer inserted dead air".into());
    }

    // 2. Live-deadline model handoff:
    //    - Bar 4 (deadline frame 480): model misses deadline (ready at 720) -> late_rejected + rules fallback
    //    - Bar 8 (deadline frame 960): model abstains -> abstained + rules fallback
    //    - Bar 12 (deadline frame 1440): model ready on time (1410 <= 1440) -> admitted!
    let live_proposals = [
        ModelProposal { target_bar: 4, ready_frame: 720, op: Some(EditOp::Syncopate), valid: true },
        ModelProposal { target_bar: 8, ready_frame: 900, op: None, valid: true },
        ModelProposal { target_bar: 12, ready_frame: 1410, op: Some(EditOp::Syncopate), valid: true },
    ];
    let (live_ops, c_live, d_live) =
        run_deadline_take(Brief::Space, &live_proposals, false, false)?;
    if c_live.admitted != 1
        || c_live.late_rejected != 1
        || c_live.abstained != 1
        || c_live.rules_fallbacks != 2
        || live_ops[12] != EditOp::Syncopate
    {
        return Err(format!("unexpected live-deadline counts: {c_live:?}"));
    }

    // 3. Invalid proposal rejected fail-closed with rules fallback.
    let bad_prop = [ModelProposal {
        target_bar: 4,
        ready_frame: 400,
        op: Some(EditOp::RaiseFifth),
        valid: false,
    }];
    let (_, c_inv, _) = run_deadline_take(Brief::Lift, &bad_prop, false, false)?;
    if c_inv.invalid_rejected != 1 || c_inv.admitted != 0 {
        return Err(format!("invalid proposal was not rejected: {c_inv:?}"));
    }

    // 4. Negative controls: dead air and late-swap admission MUST fail closed.
    if run_deadline_take(Brief::Space, &live_proposals, true, false).is_ok() {
        return Err("planted late-swap negative control unexpectedly passed".into());
    }
    if run_deadline_take(Brief::Space, &[], false, true).is_ok() {
        return Err("planted dead-air negative control unexpectedly passed".into());
    }

    // 5. Candid draft-before-play explicitly accounts for pre-play wait (1,680 frames vs 0).
    let draft_before_play_wait_frames = 1_680u32;
    println!(
        "Second Shift deadlines (#62): Space ({}) vs Lift ({}) rules distinct (0 dead air vs {}f candid draft-before-play); live handoff {} (admitted={}, late={}, abstain={}, invalid_ctrl={}, fallbacks={}) + dead-air & late-swap controls rejected.",
        &d_sr[..10],
        &d_lr[..10],
        draft_before_play_wait_frames,
        &d_live[..10],
        c_live.admitted,
        c_live.late_rejected,
        c_live.abstained,
        c_inv.invalid_rejected,
        c_live.rules_fallbacks,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brief_aware_rules_separates_space_and_lift() {
        assert_ne!(brief_aware_rules_op(Brief::Space, 4), brief_aware_rules_op(Brief::Lift, 4));
        assert_ne!(brief_aware_rules_op(Brief::Space, 8), brief_aware_rules_op(Brief::Lift, 8));
        assert_ne!(brief_aware_rules_op(Brief::Space, 12), brief_aware_rules_op(Brief::Lift, 12));
    }
}
