//! Diagnose the storage cost of real background maps and the interrupt budget of their routes.
use crate::nes_emu::{NTSC_VBLANK_BUDGET, RunConfig, run_nes_rom};
use crate::nes2::sha256_hex;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn pack(map: &[u8]) -> Result<(usize, usize), String> {
    let mut ids = Vec::new();
    let mut dictionary = Vec::new();
    let mut index = BTreeMap::new();
    for y in (0..30).step_by(2) {
        for x in (0..32).step_by(2) {
            let i = y * 32 + x;
            let quad = [map[i], map[i + 1], map[i + 32], map[i + 33]];
            ids.push(*index.entry(quad).or_insert_with(|| {
                dictionary.push(quad);
                (dictionary.len() - 1) as u8
            }));
        }
    }
    let mut decoded = [0u8; 1024];
    for (slot, &id) in ids.iter().enumerate() {
        let i = (slot / 16) * 64 + (slot % 16) * 2;
        let tile = dictionary[usize::from(id)];
        decoded[i..i + 2].copy_from_slice(&tile[..2]);
        decoded[i + 32..i + 34].copy_from_slice(&tile[2..]);
    }
    decoded[960..].copy_from_slice(&map[960..1024]);
    if decoded != map[..1024] {
        return Err("metatile round trip changed tile or attribute bytes".into());
    }
    Ok((dictionary.len(), ids.len() + dictionary.len() * 4 + 64))
}

/// Compare legal page-local writes. Each invocation owns one row and one published state.
fn row_cost(dirty: &[usize], setup: u64, cell: u64) -> [u64; 4] {
    if dirty.is_empty() {
        return [0; 4];
    }
    let mut best = vec![0; dirty.len() + 1];
    for i in (0..dirty.len()).rev() {
        best[i] = (i..dirty.len())
            .map(|j| setup + (dirty[j] - dirty[i] + 1) as u64 * cell + best[j + 1])
            .min()
            .unwrap();
    }
    let singles = dirty.len() as u64 * (setup + cell);
    let greedy = dirty.windows(2).fold(setup + cell, |cost, pair| {
        cost + cell + setup.min((pair[1] - pair[0] - 1) as u64 * cell)
    });
    [singles, greedy, best[0], setup + 32 * cell]
}

/// Model a single VBlank publication. Each group is an indivisible set of
/// legal spans. Higher priorities consume budget first. A screen change
/// invalidates work captured for its predecessor.
fn admit_groups(revision: u32, cycles: u64, groups: &[(u32, u8, u64)]) -> Vec<usize> {
    let mut order: Vec<_> = (0..groups.len()).collect();
    order.sort_by_key(|&i| groups[i].1);
    let mut available = cycles;
    let mut accepted = Vec::new();
    for i in order {
        let (owner, _, cost) = groups[i];
        if owner != revision {
            continue;
        }
        // Leave the budget for the first deferred priority. A lower
        // priority must never publish ahead of an incomplete menu.
        if cost > available {
            break;
        }
        available -= cost;
        accepted.push(i);
    }
    accepted
}

fn check_pressure(setup: u64, cell: u64) -> Result<(), String> {
    // Focus and label in two rows, an earned clue, and the two beam rows.
    let focus = row_cost(&[2, 3, 4], setup, cell)[2] + row_cost(&[2], setup, cell)[2];
    let clue = row_cost(&[5, 6, 7, 8], setup, cell)[2];
    let beam = row_cost(&[7, 8, 9], setup, cell)[2] + row_cost(&[7, 8], setup, cell)[2];
    let jobs = [(1, 0, focus), (2, 2, beam), (2, 1, clue), (2, 0, focus)];
    for (available, expected) in [
        (focus - 1, vec![]),
        (focus, vec![3]),
        (focus + clue - 1, vec![3]),
        (focus + clue + beam - 1, vec![3, 2]),
        (focus + clue + beam, vec![3, 2, 1]),
    ] {
        let got = admit_groups(2, available, &jobs);
        if got != expected {
            return Err(format!(
                "partial or stale publication with {available} cycles: {got:?}"
            ));
        }
    }
    println!(
        "atomic publication costs from the measured writer: focus {focus}, clue {clue}, beam {beam} cycles"
    );
    Ok(())
}

/// Render player-sized samples directly from the final PPU output.
fn game_gallery(root: &Path, write: bool) -> Result<(), String> {
    use crate::nes_emu::PadSession;
    let output = root.join("build/game-art");
    let mut gallery_rows = Vec::new();
    fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    for (cart, end, taps) in [
        ("midnight_signal_sxrom", 210, &[][..]),
        ("midnight_signal_ja_sxrom", 210, &[][..]),
        ("turtle_sxrom", 650, &[(120, 128), (360, 32)][..]),
        ("low_water_sxrom", 260, &[(220, 1)][..]),
        (
            "notice_board_sxrom",
            148,
            &[(100, 4), (112, 32), (124, 128), (136, 1)][..],
        ),
        ("comet_dispatch_sxrom", 293, &[(131, 128), (143, 4), (181, 128), (193, 4), (231, 128)][..]),
        ("museum_sxrom", 248, &[(220, 4)][..]),
        ("signal_chat_sxrom", 290, &[(220, 4)][..]),
        ("prompt_painter_sxrom", 480, &[(220, 2), (230, 128)][..]),
        ("signal_voice_sxrom", 290, &[(220, 4)][..]),
        ("intermission_club_sxrom", 360, &[(230, 128)][..]),
        ("nowhere_am_sxrom", 290, &[(220, 4)][..]),
        ("pulse_deck_sxrom", 190, &[(120, 1)][..]),
        ("second_shift_sxrom", 190, &[][..]),
    ] {
        let rom =
            fs::read(root.join("build").join(format!("{cart}.nes"))).map_err(|e| e.to_string())?;
        let mut pad = PadSession::open(&rom)?;
        for &(frame, mask) in taps {
            pad.advance(0, frame - pad.frame())?;
            pad.advance(mask, 2)?;
        }
        pad.advance(0, end - pad.frame())?;
        let screen = pad.screen()?;
        let pixels = pad.pixels();
        let mut histogram = BTreeMap::new();
        for rgb in pixels.as_chunks::<3>().0 {
            *histogram.entry([rgb[0], rgb[1], rgb[2]]).or_insert(0usize) += 1;
        }
        let used = histogram.values().filter(|&&count| count >= 8).count();
        if used < 3 {
            return Err(format!("{cart} only rendered {used} substantial colors"));
        }
        println!(
            "game-art {cart} frame {end}: {used} colors, screen {}, ROM {}",
            sha256_hex(&screen),
            sha256_hex(&rom)
        );
        let name = format!("{cart}.png");
        gallery_rows.push(format!("| [{cart}](captures/readme/4x/gallery/game-art/{name}) | {end} | {used} | `{}` |",sha256_hex(&rom)));
        fs::write(output.join(&name), &screen).map_err(|e| e.to_string())?;
        let published_path = root.join("docs/captures/game-art").join(&name);
        if write {
            if let Some(parent) = published_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&published_path, &screen).map_err(|e| e.to_string())?;
            println!("wrote: docs/captures/game-art/{name}");
        } else {
            let published = fs::read(&published_path)
                .map_err(|e| format!("cannot read published {name}: {e}"))?;
            if screen != published {
                return Err(format!(
                    "{cart} differs from its published frame; inspect build/game-art/{name}\ncontent changed: frame pixels differ\nto regenerate and review: cargo t4n scene-check --write"
                ));
            }
        }
    }
    let captures_md = root.join("docs/captures.md");
    let gallery = fs::read_to_string(&captures_md).map_err(|e| e.to_string())?;
    let rows: Vec<_> = gallery.lines().filter(|l| is_game_art_row(l)).collect();
    if rows != gallery_rows {
        if write {
            let updated = replace_game_art_rows(&gallery, &gallery_rows)?;
            fs::write(&captures_md, updated).map_err(|e| e.to_string())?;
            println!("wrote: docs/captures.md (game-art provenance rows)");
        } else {
            let summary = classify_game_art_rows(&rows, &gallery_rows);
            return Err(format!(
                "game art provenance differs from the measured gallery ({summary}):\n{}\nto regenerate and review: cargo t4n scene-check --write",
                gallery_rows.join("\n")
            ));
        }
    }
    Ok(())
}

fn is_game_art_row(line: &str) -> bool {
    line.starts_with("| [") && line.contains("](captures/readme/4x/gallery/game-art/")
}

fn row_prefix_without_digest(row: &str) -> Option<&str> {
    let cols: Vec<&str> = row.split('|').collect();
    if cols.len() >= 5 {
        let end = row.rfind('|')?;
        let prev = row[..end].rfind('|')?;
        Some(row[..prev].trim())
    } else {
        None
    }
}

fn classify_game_art_rows(committed: &[&str], measured: &[String]) -> String {
    if committed.len() != measured.len() {
        return format!(
            "content changed: row count differs ({} committed vs {} measured)",
            committed.len(),
            measured.len()
        );
    }
    let mut digest_only = 0usize;
    let mut content_changed = 0usize;
    for (&old, new) in committed.iter().zip(measured) {
        if old == new {
            continue;
        }
        if row_prefix_without_digest(old) == row_prefix_without_digest(new) {
            digest_only += 1;
        } else {
            content_changed += 1;
        }
    }
    if content_changed == 0 && digest_only > 0 {
        format!(
            "provenance only: all {} frames match; only rom_sha256 changed in {digest_only} row(s)",
            measured.len()
        )
    } else {
        format!("content changed in {content_changed} row(s), rom_sha256 changed in {digest_only} row(s)")
    }
}

fn replace_game_art_rows(doc: &str, measured: &[String]) -> Result<String, String> {
    let mut out = String::with_capacity(doc.len() + 256);
    let mut replaced = false;
    let mut in_block = false;
    for line in doc.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\r', '\n']);
        let eol = &line[bare.len()..];
        if is_game_art_row(bare) {
            if !replaced {
                let line_ending = if eol.is_empty() { "\n" } else { eol };
                for row in measured {
                    out.push_str(row);
                    out.push_str(line_ending);
                }
                replaced = true;
            }
            in_block = true;
        } else {
            if in_block {
                in_block = false;
            }
            out.push_str(line);
        }
    }
    if !replaced {
        return Err("docs/captures.md has no game-art provenance rows to update".into());
    }
    Ok(out)
}

pub fn run(root: &Path, write: bool) -> Result<(), String> {
    if write && std::env::var_os("GITHUB_ACTIONS").is_some() {
        return Err("scene-check --write is not allowed in CI (GITHUB_ACTIONS is set)".into());
    }
    game_gallery(root, write)?;
    let (setup, cell) = crate::t0::span_costs(root)?;
    check_pressure(setup, cell)?;
    println!("sim65 page-local span setup {setup} cycles, {cell} cycles per cell");
    // `boot` is the frames the cart reaches its title sooner since the byte-wise boot CRC,
    // so each snapshot samples the same moment of the scene as before.
    for (name, pad, title_patterns, boot) in [
        (
            "midnight_signal_sxrom",
            vec![(220, 128), (222, 0), (240, 128), (242, 0)],
            119,
            0,
        ),
        (
            "midnight_signal_mmc5",
            vec![(220, 128), (222, 0), (240, 128), (242, 0)],
            119,
            0,
        ),
        ("notice_board_sxrom", vec![(120, 128), (122, 0)], 80, 100),
        ("pulse_deck_sxrom", vec![(120, 1), (122, 0)], 112, 100), // 105 + the gallery hint on row 21
    ] {
        let rom = root.join("build").join(format!("{name}.nes"));
        if name.starts_with("midnight_signal_") {
            let output = root.join("build").join(name);
            fs::create_dir_all(&output).map_err(|e| e.to_string())?;
            crate::nes_emu::beam::compare(&rom, &output)?;
        }
        let sha = sha256_hex(&fs::read(&rom).map_err(|e| e.to_string())?);
        let mut previous: Option<Vec<u8>> = None;
        for mark in [210, 700, 6000] {
            let end = mark - boot;
            let r = run_nes_rom(
                &rom,
                RunConfig {
                    max_frames: end,
                    profile_render: true,
                    pad_events: pad.clone(),
                    ..Default::default()
                },
            )?;
            if mark == 6000 {
                let worst = r.render_work.iter().find(|w| w.frame == r.max_nmi_frame && w.cycles == r.max_nmi_cyc)
                    .ok_or("missing measured peak interrupt")?;
                let crowded = r.render_work.iter().max_by_key(|w|w.sprite_peak).ok_or("missing sprite sample")?;
                let over = r.render_work.iter().filter(|w|w.sprite_peak>8).count();
                println!("{name} sprite demand after NMI: maximum {} on one scanline at frame {}, {} interrupts above eight",crowded.sprite_peak,crowded.frame,over);
                let writes = |w: &crate::nes_emu::RenderWork| w.pattern + w.tile + w.attribute + w.palette;
                let busiest = r.render_work.iter().max_by_key(|w| writes(w)).ok_or("missing rendering interrupts")?;
                if writes(busiest) == 0 || !r.render_work.iter().any(|w| w.address_pairs > 0) {
                    return Err(format!("{name} did not observe native PPU traffic"));
                }
                for (label, work) in [("longest interrupt", worst), ("most PPUDATA writes", busiest)] {
                    println!("{name} {label} on frame {}: {} cycles, {} address pairs, {} pattern / {} tile / {} attribute / {} palette writes, {} OAM DMAs",
                        work.frame, work.cycles, work.address_pairs, work.pattern, work.tile, work.attribute, work.palette, work.dma);
                }
            }
            let offset = usize::from(r.nt_index / 2) * 1024;
            let map = &r.nametable[offset..offset + 1024];
            if let Some(old) = &previous {
                let mut sum = [0u64; 4];
                for (a, b) in old.as_chunks::<32>().0.iter().zip(map[..960].as_chunks::<32>().0) {
                    let dirty: Vec<_> = (0..32).filter(|&i| a[i] != b[i]).collect();
                    let costs = row_cost(&dirty, setup, cell);
                    if costs[1] != costs[2] || costs[2] > costs[3] {
                        return Err("row planner disagrees with optimal legal spans".into());
                    }
                    for (total, cost) in sum.iter_mut().zip(costs) {
                        *total += cost;
                    }
                }
                println!(
                    "snapshot differences to frame {end}, simulated page-local write costs (single/greedy/optimal/full dirty row): {sum:?}"
                );
            }
            previous = Some(map[..960].to_vec());
            if mark == 700
                && (r.phase_cycles[2..22].iter().sum::<u64>() == 0 || !r.tokens.is_empty())
            {
                return Err(format!("{name} missed the pre-token inference interval"));
            }
            // The first phrase must finish as the four positions after its prompt, in order
            // (Midnight Signal's first route prompts BOS + " She was", the others BOS + one
            // word). Auto jam may begin the next phrase before the snapshot on a faster cart;
            // any later tokens must restart at the same position and count up, so they can
            // only be the next phrase.
            let first = if name.starts_with("midnight_signal_") { crate::verify::MIDNIGHT_PROMPT_T0.len() - 1 } else { 1 };
            let route: Vec<_> = r.tokens.iter().take(4).map(|t| t.pos).collect();
            let next_ok = r.tokens.iter().skip(4).enumerate().all(|(i, t)| t.pos == first + i);
            if mark == 6000 && (route != (first..first + 4).collect::<Vec<_>>() || !next_ok) {
                return Err(format!(
                    "{name} failed to complete the four-token route (positions {route:?}, {} tokens by frame {end})",
                    r.tokens.len()
                ));
            }
            let (patterns, bytes) = pack(map)?;
            let tiles: BTreeSet<_> = map[..960].iter().copied().collect();
            let distinct: BTreeSet<_> = tiles
                .iter()
                .map(|&id| &r.bg_patterns[usize::from(id) * 16..usize::from(id) * 16 + 16])
                .collect();
            if (mark == 210 && patterns != title_patterns) || r.max_nmi_cyc > NTSC_VBLANK_BUDGET {
                return Err(format!(
                    "scene or NMI budget mismatch on {name} at frame {end} ({patterns} patterns, {} cycles)",
                    r.max_nmi_cyc
                ));
            }
            println!(
                "{name} {sha} frame {end}: {patterns} metatiles, {bytes} bytes with attributes; {} referenced CHR tiles, {} distinct 2bpp patterns, {} sprites on busiest current scanline; peak NMI {} cycles at frame {}, {} emitted tokens",
                tiles.len(),
                distinct.len(),
                r.visible_sprite_peak,
                r.max_nmi_cyc,
                r.max_nmi_frame,
                r.tokens.len()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_art_row_diff_separates_provenance_from_content() {
        let old = [
            "| [low_water_sxrom](captures/readme/4x/gallery/game-art/low_water_sxrom.png) | 260 | 10 | `aaaa` |",
            "| [museum_sxrom](captures/readme/4x/gallery/game-art/museum_sxrom.png) | 248 | 8 | `bbbb` |",
        ];
        let digest_change = vec![
            "| [low_water_sxrom](captures/readme/4x/gallery/game-art/low_water_sxrom.png) | 260 | 10 | `cccc` |".into(),
            old[1].into(),
        ];
        let summary = classify_game_art_rows(&old, &digest_change);
        assert!(
            summary.contains("provenance only") && summary.contains("1 row(s)"),
            "{summary}"
        );

        let content_change = vec![
            "| [low_water_sxrom](captures/readme/4x/gallery/game-art/low_water_sxrom.png) | 260 | 11 | `cccc` |".into(),
            old[1].into(),
        ];
        let summary2 = classify_game_art_rows(&old, &content_change);
        assert!(summary2.contains("content changed in 1 row(s)"), "{summary2}");
    }

    #[test]
    fn replace_game_art_rows_updates_only_provenance_lines() {
        let doc = "# Captures\n\n| Build | Frame | Colors | ROM |\n| --- | --- | --- | --- |\n| [low_water_sxrom](captures/readme/4x/gallery/game-art/low_water_sxrom.png) | 260 | 10 | `old1` |\n| [museum_sxrom](captures/readme/4x/gallery/game-art/museum_sxrom.png) | 248 | 8 | `old2` |\n\nFooter.\n";
        let fresh = vec![
            "| [low_water_sxrom](captures/readme/4x/gallery/game-art/low_water_sxrom.png) | 260 | 10 | `new1` |".into(),
            "| [museum_sxrom](captures/readme/4x/gallery/game-art/museum_sxrom.png) | 248 | 8 | `new2` |".into(),
        ];
        let updated = replace_game_art_rows(doc, &fresh).unwrap();
        assert!(updated.contains("`new1`") && updated.contains("`new2`"));
        assert!(!updated.contains("`old1`") && updated.ends_with("\n\nFooter.\n"));
        assert!(replace_game_art_rows("# Empty\n", &fresh).is_err());
    }
}
