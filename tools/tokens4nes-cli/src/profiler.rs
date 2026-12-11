//! Routine-level cycle profiler for the Rust NES emulator (`tokens4nes-cli profile`).
//!
//! Every executed instruction's cycles are attributed to the routine that holds the
//! program counter: the nearest preceding global label from an ld65 `-Ln` label file.
//! Calls are tracked through JSR/RTS (and JMP tail calls into another routine), so each
//! routine also gets inclusive cycles and a call count. Interrupt (NMI) time is kept in
//! separate counters. Selected routines record one sample per call with the zero-page
//! arguments the kernels read (rows, columns, vector length) and the number of nonzero
//! input columns (the count of JSRs into RAM-resident inner loops during the call).
//! Host tooling only: nothing here is linked into a cartridge.

use std::collections::BTreeMap;
use std::sync::Arc;

/// Zero-page addresses read at call time (see src/zp_defs.inc).
const ZP_NOUT: usize = 0x10;
const ZP_NIN: usize = 0x11;
const ZP_LEN: usize = 0x2D;
const ZP_POS: usize = 0x42;
const ZP_LAYER: usize = 0x43;
const ZP_PHASE: usize = 0x44;

/// Cost categories used for the per-token breakdown. Cycles go to the innermost
/// open call whose routine has a category, else to the routine holding the PC.
pub const CAT_NONE: u8 = 0;
pub const CAT_MATVEC_ACCUM: u8 = 1;
pub const CAT_MATVEC_ROW: u8 = 2;
pub const CAT_BANK: u8 = 3;
pub const CAT_NORM: u8 = 4;
pub const CAT_SOFTMAX: u8 = 5;
pub const CAT_ROPE: u8 = 6;
pub const CAT_SILU: u8 = 7;
pub const CAT_QUANT: u8 = 8;
pub const CAT_SAMPLING: u8 = 9;
pub const N_CATS: usize = 10;

/// Parse an ld65 `-Ln` (VICE) label file: lines of the form `al 00C123 .name`.
/// Cheap local labels (`@name`) are dropped; scope prefixes are already removed by ld65.
/// Returns (address, name) pairs sorted by address then name, without duplicates.
pub fn parse_label_file(text: &str) -> Result<Vec<(u16, String)>, String> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(kind), Some(addr), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!("label file line {}: expected `al <hex> .<name>`", i + 1));
        };
        if kind != "al" {
            continue;
        }
        let addr = u32::from_str_radix(addr, 16)
            .map_err(|e| format!("label file line {}: bad address {}: {}", i + 1, addr, e))?;
        let name = name.strip_prefix('.').unwrap_or(name);
        if name.is_empty() || name.starts_with('@') || addr > 0xFFFF {
            continue;
        }
        out.push((addr as u16, name.to_string()));
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Parse simple `NAME = $HEX` equates (used to name RAM-resident code entry points).
pub fn parse_equates(text: &str, filter: impl Fn(&str) -> bool) -> Vec<(u16, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let code = line.split(';').next().unwrap_or("");
        let Some((lhs, rhs)) = code.split_once('=') else { continue };
        let name = lhs.trim();
        let Some(hex) = rhs.trim().strip_prefix('$') else { continue };
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || !filter(name) {
            continue;
        }
        if let Ok(v) = u16::from_str_radix(hex.trim(), 16) {
            out.push((v, name.to_string()));
        }
    }
    out.sort();
    out.dedup();
    out
}

#[derive(Debug)]
pub struct ProfileMap {
    pub names: Vec<String>,
    pub cats: Vec<u8>,
    pub sampled: Vec<bool>,
    fixed: Vec<u16>,
    ram: Vec<u16>,
    entry: Vec<bool>,
    banked: u16,
    pub nmi_entry: u16,
    pub oam_dma: u16,
}

impl ProfileMap {
    /// `labels` cover the fixed bank ($C000-$FFFF); `ram_entries` name RAM-resident code.
    pub fn new(
        labels: &[(u16, String)],
        ram_entries: &[(u16, String)],
        category: impl Fn(&str) -> u8,
        sampled: impl Fn(&str) -> bool,
    ) -> Self {
        let mut names: Vec<String> = Vec::new();
        let mut index: BTreeMap<String, u16> = BTreeMap::new();
        let mut id_of = |n: &str, names: &mut Vec<String>| -> u16 {
            *index.entry(n.to_string()).or_insert_with(|| {
                names.push(n.to_string());
                (names.len() - 1) as u16
            })
        };
        let unlabeled_fixed = id_of("(fixed bank, unlabeled)", &mut names);
        let unlabeled_ram = id_of("(ram, unlabeled)", &mut names);
        let banked = id_of("(banked $6000-$BFFF)", &mut names);
        let nmi_entry = id_of("(nmi entry)", &mut names);
        let oam_dma = id_of("(oam dma)", &mut names);
        let mut fixed = vec![unlabeled_fixed; 0x4000];
        let mut ram = vec![unlabeled_ram; 0x800];
        let mut entry = vec![false; 0x10000];
        // Labels are sorted by (address, name); the first name at an address wins.
        let mut fill = |list: &[(u16, String)], lo: u16, hi: u32, table: &mut Vec<u16>, names: &mut Vec<String>| {
            let mut last_addr = None;
            for (addr, name) in list.iter().filter(|(a, _)| *a >= lo && u32::from(*a) <= hi) {
                if last_addr == Some(*addr) {
                    continue;
                }
                last_addr = Some(*addr);
                let id = id_of(name, names);
                entry[*addr as usize] = true;
                for slot in table[(addr - lo) as usize..].iter_mut() {
                    *slot = id;
                }
            }
        };
        fill(labels, 0xC000, 0xFFFF, &mut fixed, &mut names);
        fill(ram_entries, 0x0000, 0x07FF, &mut ram, &mut names);
        let cats = names.iter().map(|n| category(n)).collect();
        let sampled = names.iter().map(|n| sampled(n)).collect();
        Self { names, cats, sampled, fixed, ram, entry, banked, nmi_entry, oam_dma }
    }

    #[inline]
    pub fn lookup(&self, pc: u16) -> u16 {
        if pc >= 0xC000 {
            self.fixed[(pc - 0xC000) as usize]
        } else if pc < 0x2000 {
            self.ram[(pc & 0x7FF) as usize]
        } else {
            self.banked
        }
    }

    #[cfg(test)]
    pub fn id(&self, name: &str) -> Option<u16> {
        self.names.iter().position(|n| n == name).map(|i| i as u16)
    }
}

#[derive(Clone, Debug)]
pub struct CallSample {
    pub routine: u16,
    pub token: usize,
    pub pos: u8,
    pub phase: u8,
    pub layer: u8,
    pub rows: u8,
    pub cols: u8,
    pub len: u8,
    pub nz: u32,
    /// Direct child calls (JSRs made by this routine itself).
    pub children: u32,
    pub cycles: u64,
}

#[derive(Clone, Debug, Default)]
pub struct TokenProfile {
    pub pos: usize,
    pub total: u64,
    pub nmi: u64,
    pub phase: [u64; 32],
    pub cats: [u64; N_CATS],
    /// Uncategorized cycles spent in attention phases (3 + 4 * layer).
    pub att_glue: u64,
    pub excl: Vec<u64>,
}

#[derive(Clone, Debug)]
struct Frame {
    routine: u16,
    sp_before: u8,
    start: u64,
    nmi_start: u64,
    nz: u32,
    children: u32,
    rows: u8,
    cols: u8,
    len: u8,
    pos: u8,
    phase: u8,
    layer: u8,
    cat: u8,
}

#[derive(Clone, Debug)]
pub struct Profiler {
    pub map: Arc<ProfileMap>,
    pub excl: Vec<u64>,
    pub incl: Vec<u64>,
    pub calls: Vec<u64>,
    pub nmi_excl: Vec<u64>,
    pub samples: Vec<CallSample>,
    pub tokens: Vec<TokenProfile>,
    clock: u64,
    nmi_clock: u64,
    stack: Vec<Frame>,
    cur: TokenProfile,
    top_cat: u8,
}

impl Profiler {
    pub fn new(map: Arc<ProfileMap>) -> Self {
        let n = map.names.len();
        Self {
            excl: vec![0; n],
            incl: vec![0; n],
            calls: vec![0; n],
            nmi_excl: vec![0; n],
            samples: Vec::new(),
            tokens: Vec::new(),
            clock: 0,
            nmi_clock: 0,
            stack: Vec::new(),
            cur: TokenProfile { excl: vec![0; n], ..Default::default() },
            top_cat: CAT_NONE,
            map,
        }
    }

    /// Discard everything counted so far (called when generation starts).
    pub fn reset(&mut self) {
        let n = self.map.names.len();
        for v in [&mut self.excl, &mut self.incl, &mut self.calls, &mut self.nmi_excl] {
            v.iter_mut().for_each(|x| *x = 0);
        }
        self.samples.clear();
        self.tokens.clear();
        self.cur = TokenProfile { excl: vec![0; n], ..Default::default() };
    }

    /// Close the current token (called before the emitting instruction's cycles are added).
    pub fn end_token(&mut self, pos: usize) {
        let n = self.map.names.len();
        let mut done = std::mem::replace(&mut self.cur, TokenProfile { excl: vec![0; n], ..Default::default() });
        done.pos = pos;
        self.tokens.push(done);
    }

    fn add_nmi(&mut self, id: u16, cyc: u64) {
        self.clock += cyc;
        self.nmi_clock += cyc;
        self.cur.total += cyc;
        self.cur.nmi += cyc;
        self.nmi_excl[id as usize] += cyc;
    }

    pub fn on_nmi_entry(&mut self, cyc: u64) {
        let id = self.map.nmi_entry;
        self.add_nmi(id, cyc);
    }

    pub fn on_dma(&mut self, cyc: u64, in_nmi: bool, phase: u8) {
        let id = self.map.oam_dma;
        if in_nmi {
            self.add_nmi(id, cyc);
        } else {
            self.add_main(id, cyc, phase);
        }
    }

    fn add_main(&mut self, id: u16, cyc: u64, phase: u8) {
        self.clock += cyc;
        self.cur.total += cyc;
        self.excl[id as usize] += cyc;
        self.cur.excl[id as usize] += cyc;
        self.cur.phase[(phase & 31) as usize] += cyc;
        let cat = if self.top_cat != CAT_NONE { self.top_cat } else { self.map.cats[id as usize] };
        if cat == CAT_NONE && (3..=19).contains(&phase) && (phase - 3) % 4 == 0 {
            self.cur.att_glue += cyc;
        }
        self.cur.cats[cat as usize] += cyc;
    }

    fn recompute_top_cat(&mut self) {
        self.top_cat = self.stack.iter().rev().map(|f| f.cat).find(|&c| c != CAT_NONE).unwrap_or(CAT_NONE);
    }

    fn push_frame(&mut self, routine: u16, sp_before: u8, start: u64, ram: &[u8; 2048]) {
        self.stack.push(Frame {
            routine,
            sp_before,
            start,
            nmi_start: self.nmi_clock,
            nz: 0,
            children: 0,
            rows: ram[ZP_NOUT],
            cols: ram[ZP_NIN],
            len: ram[ZP_LEN],
            pos: ram[ZP_POS],
            phase: ram[ZP_PHASE],
            layer: ram[ZP_LAYER],
            cat: self.map.cats[routine as usize],
        });
        self.recompute_top_cat();
    }

    fn close_frame(&mut self, f: Frame) {
        let cycles = (self.clock - f.start) - (self.nmi_clock - f.nmi_start);
        self.incl[f.routine as usize] += cycles;
        if self.map.sampled[f.routine as usize] {
            self.samples.push(CallSample {
                routine: f.routine,
                token: self.tokens.len(),
                pos: f.pos,
                phase: f.phase,
                layer: f.layer,
                rows: f.rows,
                cols: f.cols,
                len: f.len,
                nz: f.nz,
                children: f.children,
                cycles,
            });
        }
    }

    /// Account one executed instruction. `pc0` is its address, `cyc` its cycle cost,
    /// `in_nmi` whether it ran inside the NMI handler, and `pc_after`/`sp_after` the
    /// CPU state after it executed.
    #[allow(clippy::too_many_arguments)]
    pub fn on_instr(&mut self, pc0: u16, op: u8, cyc: u64, in_nmi: bool, pc_after: u16, sp_after: u8, ram: &[u8; 2048]) {
        let id = self.map.lookup(pc0);
        if in_nmi {
            self.add_nmi(id, cyc);
            return;
        }
        let start = self.clock;
        self.add_main(id, cyc, ram[ZP_PHASE]);
        match op {
            0x20 => {
                let target = self.map.lookup(pc_after);
                if let Some(f) = self.stack.last_mut() {
                    f.children += 1;
                }
                self.calls[target as usize] += 1;
                if pc_after < 0x2000 {
                    for f in self.stack.iter_mut() {
                        f.nz += 1;
                    }
                }
                // The JSR itself counts toward the callee's inclusive cost.
                self.push_frame(target, sp_after.wrapping_add(2), start, ram);
            }
            0x4C => {
                // Tail call: a JMP to the first byte of a different labeled routine.
                let target = self.map.lookup(pc_after);
                if target != id && self.map.entry[pc_after as usize] {
                    if let Some(sp) = self.stack.last().map(|f| f.sp_before) {
                        self.calls[target as usize] += 1;
                        self.push_frame(target, sp, start, ram);
                    }
                }
            }
            0x60 => {
                let mut popped = false;
                while self.stack.last().is_some_and(|f| f.sp_before <= sp_after) {
                    let f = self.stack.pop().unwrap();
                    self.close_frame(f);
                    popped = true;
                }
                if popped {
                    self.recompute_top_cat();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ld65_label_file() {
        let text = "al 00C006 .bar\nal 00C002 .@loc\nal 00C000 .foo\n\nal 00C000 .foo\nal 0790 .stub\n";
        let labels = parse_label_file(text).unwrap();
        assert_eq!(
            labels,
            vec![(0x0790, "stub".to_string()), (0xC000, "foo".to_string()), (0xC006, "bar".to_string())]
        );
        assert!(parse_label_file("al C000").is_err());
        assert!(parse_label_file("al ZZZZ .x").is_err());
    }

    #[test]
    fn parses_equates_with_filter() {
        let text = "RAM_MATVEC_STUB = $0790 ; inner loop\nZP_NOUT      = $10  ; rows\nbad line\nX = 3\n";
        let eq = parse_equates(text, |n| n.contains("STUB"));
        assert_eq!(eq, vec![(0x0790, "RAM_MATVEC_STUB".to_string())]);
    }

    #[test]
    fn nearest_preceding_label_and_call_accounting() {
        let labels = vec![(0xC000, "main".to_string()), (0xC010, "leaf".to_string())];
        let ram = vec![(0x0790, "STUB".to_string())];
        let map = Arc::new(ProfileMap::new(&labels, &ram, |n| u8::from(n == "leaf"), |n| n == "leaf"));
        assert_eq!(map.names[map.lookup(0xC00F) as usize], "main");
        assert_eq!(map.names[map.lookup(0xC011) as usize], "leaf");
        assert_eq!(map.names[map.lookup(0x0795) as usize], "STUB");
        assert_eq!(map.names[map.lookup(0x8000) as usize], "(banked $6000-$BFFF)");
        let mut p = Profiler::new(map.clone());
        let mut ram_img = [0u8; 2048];
        ram_img[ZP_NOUT] = 64;
        // main: JSR leaf (6), leaf: JSR STUB (6), STUB: RTS (6), leaf: RTS (6), main: NOP (2)
        p.on_instr(0xC000, 0x20, 6, false, 0xC010, 0xFB, &ram_img);
        p.on_instr(0xC010, 0x20, 6, false, 0x0790, 0xF9, &ram_img);
        p.on_nmi_entry(7);
        p.on_instr(0x0790, 0x60, 6, false, 0xC013, 0xFB, &ram_img);
        p.on_instr(0xC013, 0x60, 6, false, 0xC003, 0xFD, &ram_img);
        p.on_instr(0xC003, 0xEA, 2, false, 0xC004, 0xFD, &ram_img);
        p.end_token(0);
        let leaf = map.id("leaf").unwrap() as usize;
        assert_eq!(p.calls[leaf], 1);
        assert_eq!(p.incl[leaf], 24);
        assert_eq!(p.excl[leaf], 12);
        assert_eq!(p.samples.len(), 1);
        assert_eq!((p.samples[0].rows, p.samples[0].nz, p.samples[0].cycles), (64, 1, 24));
        assert_eq!(p.tokens[0].total, 33);
        assert_eq!(p.tokens[0].nmi, 7);
        // Category time starts after the JSR, which is charged to the caller.
        assert_eq!(p.tokens[0].cats[1], 18);
    }
}
