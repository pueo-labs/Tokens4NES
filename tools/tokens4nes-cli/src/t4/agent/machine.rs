//! The one local file of the kit: this repository's machine, memory names and assembler syntax.

use super::compile::Program;
use super::layout::{CODES, SHAPES};
use super::machines::{Machine, NES};
use std::fmt::Write;

/// The top of this repository, for tests.
pub const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
/// The eight lifecycle cases every policy must pass.
pub const LIFECYCLE: &str = "test/abi/lifecycle-v1.txt";
pub const HERE: &Machine = &NES;
/// Where the generated sizes and offsets live, from the repository root.
pub const INCLUDE: &str = "src/agent/layout.inc";
/// Where recorded runs live, from the repository root.
pub const RUNS: &str = "test/agent/runs";
/// Where the shared files of the kit live, from the repository root.
pub const KIT: &str = "tools/tokens4nes-cli/src/t4/agent";

/// ca65 constants for every record, code and limit.
pub fn include() -> String {
    let mut out = String::from(
        "; Sizes, offsets and codes of the agent kit. Written by `cargo t4n agent-kit layout --write`.\n\
         ; Do not edit. The layout is docs/agent-kit.md, section 3. Two-byte fields are low byte first.\n",
    );
    let mut constant = |name: String, value: usize, note: &str| {
        let _ = writeln!(
            out,
            "{}",
            format!("{:<28} = {value:<5}{note}", name.to_uppercase()).trim_end()
        );
    };
    for shape in SHAPES {
        constant(
            format!("AK_{}_SIZE", shape.name),
            shape.size,
            "; ---- bytes",
        );
        for (field, at, width) in shape.fields {
            let note = if *width == 1 {
                String::new()
            } else {
                format!("; {width} bytes")
            };
            constant(format!("AK_{}_{field}", shape.name), *at, &note);
        }
    }
    for group in CODES {
        for (name, value) in group.all {
            constant(format!("AKC_{}_{name}", group.name), (*value).into(), "");
        }
    }
    for (name, value) in [
        ("slots", HERE.slots),
        ("card", HERE.card),
        ("agents", HERE.agents),
        ("posts", HERE.posts),
        ("plan_lines", HERE.plan),
        ("hand", HERE.hand),
        ("text", HERE.text),
        ("events", HERE.events),
        ("steps", HERE.steps.into()),
        ("rows_per_tick", HERE.rows_per_tick.into()),
        ("observe_ticks", HERE.observe_ticks.into()),
    ] {
        constant(format!("AKM_{name}"), value, "");
    }
    out
}

/// A compiled program as ca65 tables, with the three routine addresses of each tool.
pub fn tables(program: &Program) -> String {
    let mut out =
        String::from("; Agent tables. Written by `cargo t4n agent-kit build`. Do not edit.\n");
    let _ = writeln!(out, "AK_SET_CHECKSUM = ${:04X}", program.checksum());
    for table in program.tables() {
        let _ = writeln!(out, "ak_{}:", table.name);
        for row in table.bytes.chunks(table.row) {
            let bytes: Vec<String> = row.iter().map(|byte| format!("${byte:02X}")).collect();
            let _ = writeln!(out, "    .byte {}", bytes.join(", "));
        }
    }
    let _ = writeln!(out, "ak_routines:");
    for tool in &program.tools {
        let name = &tool.routine;
        let _ = writeln!(out, "    .addr {name}_check, {name}_step, {name}_cancel");
    }
    out
}
