//! Exact machine snapshots for the headless emulator.
//!
//! A [`Snapshot`] holds every piece of state that can change while the console
//! runs: 6502 registers and cycle counter, 2 KiB work RAM, OAM, CHR-RAM, all
//! 32 KiB of PRG-RAM, MMC5 ExRAM, every MMC1 and MMC5 register, every PPU
//! register and latch, nametables, palette, the frame and VBlank timing
//! counters, NMI bookkeeping, the controller shift register and poll counter,
//! and the harness flags that a run's verdict reads (emitted tokens, worst NMI,
//! busy and cancel markers). It leaves out only what never changes after power
//! on (PRG-ROM, CHR-ROM flag, mapper number, mirroring, run configuration) and
//! the optional telemetry logs (`record_t1`, `record_apu`, `watch_ram`,
//! `profile_render`, nametable watches, PNG capture, the cycle profiler).
//! [`NesState::snapshot`] refuses while any of those logs is enabled, so a
//! restore can never leave a log out of step with the machine.
//!
//! The emulator models no APU channel state: sound register writes are only
//! logged and `$4015` reads return 0, so there is no APU state to save. When
//! APU emulation lands, its state must be added here; the exhaustive
//! destructuring in `snapshot` and `restore` makes that a compile error until
//! it is.
//!
//! [`Snapshot::encode`] gives a versioned, fixed-order byte image used for
//! savestate files and state hashes. [`Snapshot::decode`] reverses it exactly.

use super::{EmittedToken, NesState, RenderWork};

/// Bumped whenever the byte layout of [`Snapshot::encode`] changes.
pub const SNAPSHOT_VERSION: u8 = 3;
const MAGIC: &[u8; 4] = b"T4NS";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    // Identity of the cartridge the snapshot belongs to.
    pub(crate) mapper: u8,
    pub(crate) prg_len: u32,
    // CPU
    pub(crate) a: u8,
    pub(crate) x: u8,
    pub(crate) y: u8,
    pub(crate) sp: u8,
    pub(crate) p: u8,
    pub(crate) pc: u16,
    pub(crate) cycles: u64,
    // Memory
    pub(crate) ram: [u8; 2048],
    pub(crate) oam: [u8; 256],
    pub(crate) chr_mem: [u8; 8192],
    pub(crate) prg_ram: Vec<u8>,
    pub(crate) exram: [u8; 1024],
    // Mappers
    pub(crate) mmc1: [u8; 5],
    pub(crate) mmc5: [u8; 5],
    pub(crate) mmc5_prg_reg: [u8; 4],
    pub(crate) mmc5_mul: [u8; 2],
    pub(crate) uxrom_bank: u8,
    pub(crate) cnrom_bank: u8,
    // PPU
    pub(crate) ppu: [u8; 5],
    pub(crate) ppu_addr: u16,
    pub(crate) ppu_buf: u8,
    pub(crate) nametable: [u8; 2048],
    pub(crate) palette: [u8; 32],
    // Timing and interrupts
    pub(crate) frame_dot: u64,
    pub(crate) dot_clock: u64,
    pub(crate) frame_count: u32,
    pub(crate) nmi_pending: bool,
    pub(crate) nmi_delayed: bool,
    pub(crate) frame_len: u64,
    pub(crate) in_nmi: bool,
    pub(crate) nmi_start_cyc: u64,
    pub(crate) max_nmi_cyc: u64,
    pub(crate) max_nmi_frame: u32,
    pub(crate) nmi_cycles: u64,
    pub(crate) poll_prev: bool,
    pub(crate) poll_cycles: u64,
    pub(crate) vblank_write_peak: u64,
    pub(crate) late_ppu_writes: u32,
    pub(crate) phase_cycles: [u64; 32],
    // Controller
    pub(crate) pad_state: u8,
    pub(crate) pad_shift: u8,
    pub(crate) pad_strobe: u8,
    pub(crate) pad_polls: u64,
    // Harness flags that verdicts read
    pub(crate) saw_busy: bool,
    pub(crate) saw_cancel: bool,
    pub(crate) tokens: Vec<EmittedToken>,
    pub(crate) expect_idx: usize,
    pub(crate) done: bool,
    pub(crate) fail_msg: Option<String>,
    pub(crate) preset_injected: bool,
    pub(crate) prev_token_cycles: u64,
    pub(crate) current_render: RenderWork,
}

impl NesState {
    /// Capture the whole mutable machine. Fails while a telemetry log is enabled.
    pub(crate) fn snapshot(&self) -> Result<Snapshot, String> {
        if self.cfg.record_apu {
            return Err("snapshots need a run without a sound log".into());
        }
        self.snapshot_without_sound_log()
    }

    /// [`NesState::snapshot`] where the caller keeps the sound log itself.
    pub(crate) fn snapshot_without_sound_log(&self) -> Result<Snapshot, String> {
        // No `..`: adding a field to NesState fails to compile until it is
        // either saved here or listed as constant or telemetry.
        let NesState {
            a, x, y, sp, p, pc, cycles, saw_busy, saw_cancel, ram, oam,
            prg_rom, chr_rom: _, chr_mem, chr_is_rom: _, prg_ram, exram, mapper, nt_vertical: _,
            mmc1_sr, mmc1_ctrl, mmc1_chr0, mmc1_chr1, mmc1_prg,
            mmc5_prg_mode, mmc5_ram_pro1, mmc5_ram_pro2, mmc5_exram_mode, mmc5_ram_bank,
            mmc5_prg_reg, mmc5_mul_a, mmc5_mul_b, uxrom_bank, cnrom_bank,
            ppuctrl, ppumask, ppustatus, oamaddr, ppu_latch, ppu_addr, ppu_buf,
            nametable, palette, frame_dot, dot_clock, frame_count, nmi_pending, nmi_delayed, frame_len,
            in_nmi, nmi_start_cyc, max_nmi_cyc, max_nmi_frame,
            // Per-instruction PPU catch-up state: always zero or false between instructions.
            instr_bus: _, instr_dots: _, vbl_suppressed: _, nmi_edge_dot: _,
            // Diagnostic only: the RAM bytes of the instruction in flight at the last frame end.
            instr_writes: _,
            // A remark about the whole run, never read by the machine.
            ppu_start: _,
            ppu_fine_x: _,
            scrolled: _,
            split: _,
            unseen: _,
            pad_state, pad_shift, pad_strobe, pad_polls,
            cfg, tokens, expect_idx, done, fail_msg, preset_injected, prev_token_cycles,
            t1_layers: _, ram_writes: _, render_work: _, current_render, tile_writes: _,
            apu_writes: _, apu_timed: _, frame_starts: _, captured_fb: _, phase_cycles, nmi_cycles, prof,
            // `polled` only carries a $2002 read to the end of its instruction.
            polled: _, poll_prev, poll_cycles, vblank_write_peak, late_ppu_writes,
            pal: _, pal_dot_rem: _, max_oam_dma_vblank_cyc: _,
        } = self;
        if cfg.record_t1
            || cfg.watch_ram.is_some()
            || cfg.profile_render
            || !cfg.watch_nametable.is_empty()
            || !cfg.capture_pngs.is_empty()
            || cfg.capture_frame_at.is_some()
            || prof.is_some()
        {
            return Err("snapshots need a run without telemetry logs, captures or profiling".into());
        }
        Ok(Snapshot {
            mapper: *mapper,
            prg_len: prg_rom.len() as u32,
            a: *a,
            x: *x,
            y: *y,
            sp: *sp,
            p: *p,
            pc: *pc,
            cycles: *cycles,
            ram: *ram,
            oam: *oam,
            chr_mem: *chr_mem,
            prg_ram: prg_ram.clone(),
            exram: *exram,
            mmc1: [*mmc1_sr, *mmc1_ctrl, *mmc1_chr0, *mmc1_chr1, *mmc1_prg],
            mmc5: [*mmc5_prg_mode, *mmc5_ram_pro1, *mmc5_ram_pro2, *mmc5_exram_mode, *mmc5_ram_bank],
            mmc5_prg_reg: *mmc5_prg_reg,
            mmc5_mul: [*mmc5_mul_a, *mmc5_mul_b],
            uxrom_bank: *uxrom_bank,
            cnrom_bank: *cnrom_bank,
            ppu: [*ppuctrl, *ppumask, *ppustatus, *oamaddr, *ppu_latch],
            ppu_addr: *ppu_addr,
            ppu_buf: *ppu_buf,
            nametable: *nametable,
            palette: *palette,
            frame_dot: *frame_dot,
            dot_clock: *dot_clock,
            frame_count: *frame_count,
            nmi_pending: *nmi_pending,
            nmi_delayed: *nmi_delayed,
            frame_len: *frame_len,
            in_nmi: *in_nmi,
            nmi_start_cyc: *nmi_start_cyc,
            max_nmi_cyc: *max_nmi_cyc,
            max_nmi_frame: *max_nmi_frame,
            nmi_cycles: *nmi_cycles,
            poll_prev: *poll_prev,
            poll_cycles: *poll_cycles,
            vblank_write_peak: *vblank_write_peak,
            late_ppu_writes: *late_ppu_writes,
            phase_cycles: *phase_cycles,
            pad_state: *pad_state,
            pad_shift: *pad_shift,
            pad_strobe: *pad_strobe,
            pad_polls: *pad_polls,
            saw_busy: *saw_busy,
            saw_cancel: *saw_cancel,
            tokens: tokens.clone(),
            expect_idx: *expect_idx,
            done: *done,
            fail_msg: fail_msg.clone(),
            preset_injected: *preset_injected,
            prev_token_cycles: *prev_token_cycles,
            current_render: *current_render,
        })
    }

    /// Put the machine back exactly as `snap` captured it. The cartridge must match.
    pub(crate) fn restore(&mut self, snap: &Snapshot) -> Result<(), String> {
        if snap.mapper != self.mapper || snap.prg_len as usize != self.prg_rom.len() {
            return Err(format!(
                "snapshot is for mapper {} with {} PRG bytes, cartridge is mapper {} with {}",
                snap.mapper,
                snap.prg_len,
                self.mapper,
                self.prg_rom.len()
            ));
        }
        if snap.prg_ram.len() != self.prg_ram.len() {
            return Err("snapshot PRG-RAM size differs from the cartridge".into());
        }
        let Snapshot {
            mapper: _, prg_len: _, a, x, y, sp, p, pc, cycles, ram, oam, chr_mem, prg_ram, exram,
            mmc1, mmc5, mmc5_prg_reg, mmc5_mul, uxrom_bank, cnrom_bank, ppu, ppu_addr, ppu_buf, nametable, palette,
            frame_dot, dot_clock, frame_count, nmi_pending, nmi_delayed, frame_len, in_nmi, nmi_start_cyc,
            max_nmi_cyc, max_nmi_frame, nmi_cycles, phase_cycles, poll_prev, poll_cycles, vblank_write_peak, late_ppu_writes,
            pad_state, pad_shift, pad_strobe, pad_polls,
            saw_busy, saw_cancel, tokens, expect_idx, done, fail_msg, preset_injected,
            prev_token_cycles, current_render,
        } = snap;
        (self.a, self.x, self.y, self.sp, self.p, self.pc, self.cycles) = (*a, *x, *y, *sp, *p, *pc, *cycles);
        self.ram = *ram;
        self.oam = *oam;
        self.chr_mem = *chr_mem;
        self.prg_ram.copy_from_slice(prg_ram);
        self.exram = *exram;
        [self.mmc1_sr, self.mmc1_ctrl, self.mmc1_chr0, self.mmc1_chr1, self.mmc1_prg] = *mmc1;
        [self.mmc5_prg_mode, self.mmc5_ram_pro1, self.mmc5_ram_pro2, self.mmc5_exram_mode, self.mmc5_ram_bank] = *mmc5;
        self.mmc5_prg_reg = *mmc5_prg_reg;
        [self.mmc5_mul_a, self.mmc5_mul_b] = *mmc5_mul;
        self.uxrom_bank = *uxrom_bank;
        self.cnrom_bank = *cnrom_bank;
        [self.ppuctrl, self.ppumask, self.ppustatus, self.oamaddr, self.ppu_latch] = *ppu;
        self.ppu_addr = *ppu_addr;
        self.ppu_buf = *ppu_buf;
        self.nametable = *nametable;
        self.palette = *palette;
        self.frame_dot = *frame_dot;
        self.dot_clock = *dot_clock;
        self.frame_count = *frame_count;
        self.nmi_pending = *nmi_pending;
        self.nmi_delayed = *nmi_delayed;
        self.frame_len = *frame_len;
        self.in_nmi = *in_nmi;
        self.nmi_start_cyc = *nmi_start_cyc;
        self.max_nmi_cyc = *max_nmi_cyc;
        self.max_nmi_frame = *max_nmi_frame;
        self.nmi_cycles = *nmi_cycles;
        self.poll_prev = *poll_prev;
        self.poll_cycles = *poll_cycles;
        self.vblank_write_peak = *vblank_write_peak;
        self.late_ppu_writes = *late_ppu_writes;
        self.phase_cycles = *phase_cycles;
        self.pad_state = *pad_state;
        self.pad_shift = *pad_shift;
        self.pad_strobe = *pad_strobe;
        self.pad_polls = *pad_polls;
        self.saw_busy = *saw_busy;
        self.saw_cancel = *saw_cancel;
        self.tokens.clone_from(tokens);
        self.expect_idx = *expect_idx;
        self.done = *done;
        self.fail_msg.clone_from(fail_msg);
        self.preset_injected = *preset_injected;
        self.prev_token_cycles = *prev_token_cycles;
        self.current_render = *current_render;
        Ok(())
    }
}

struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn bool(&mut self, v: bool) {
        self.0.push(u8::from(v));
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn bytes(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        if self.0.len() < n {
            return Err("truncated snapshot".into());
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N], String> {
        Ok(self.take(N)?.try_into().expect("length checked"))
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn bool(&mut self) -> Result<bool, String> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            v => Err(format!("bad boolean byte {v} in snapshot")),
        }
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.arr()?))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.arr()?))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.arr()?))
    }
}

impl Snapshot {
    /// Versioned little-endian byte image in a fixed field order.
    pub fn encode(&self) -> Vec<u8> {
        let Snapshot {
            mapper, prg_len, a, x, y, sp, p, pc, cycles, ram, oam, chr_mem, prg_ram, exram,
            mmc1, mmc5, mmc5_prg_reg, mmc5_mul, uxrom_bank, cnrom_bank, ppu, ppu_addr, ppu_buf, nametable, palette,
            frame_dot, dot_clock, frame_count, nmi_pending, nmi_delayed, frame_len, in_nmi, nmi_start_cyc,
            max_nmi_cyc, max_nmi_frame, nmi_cycles, phase_cycles, poll_prev, poll_cycles, vblank_write_peak, late_ppu_writes,
            pad_state, pad_shift, pad_strobe, pad_polls,
            saw_busy, saw_cancel, tokens, expect_idx, done, fail_msg, preset_injected,
            prev_token_cycles, current_render,
        } = self;
        let mut w = Writer(Vec::with_capacity(48 * 1024));
        w.bytes(MAGIC);
        w.u8(SNAPSHOT_VERSION);
        w.u8(*mapper);
        w.u32(*prg_len);
        for v in [*a, *x, *y, *sp, *p] {
            w.u8(v);
        }
        w.u16(*pc);
        w.u64(*cycles);
        w.bytes(ram);
        w.bytes(oam);
        w.bytes(chr_mem);
        w.u32(prg_ram.len() as u32);
        w.bytes(prg_ram);
        w.bytes(exram);
        w.bytes(mmc1);
        w.bytes(mmc5);
        w.bytes(mmc5_prg_reg);
        w.bytes(mmc5_mul);
        w.u8(*uxrom_bank);
        w.u8(*cnrom_bank);
        w.bytes(ppu);
        w.u16(*ppu_addr);
        w.u8(*ppu_buf);
        w.bytes(nametable);
        w.bytes(palette);
        w.u64(*frame_dot);
        w.u64(*frame_len);
        w.u64(*dot_clock);
        w.u32(*frame_count);
        for v in [*nmi_pending, *nmi_delayed, *in_nmi] {
            w.bool(v);
        }
        w.u64(*nmi_start_cyc);
        w.u64(*max_nmi_cyc);
        w.u32(*max_nmi_frame);
        w.u64(*nmi_cycles);
        w.bool(*poll_prev);
        w.u64(*poll_cycles);
        w.u64(*vblank_write_peak);
        w.u32(*late_ppu_writes);
        for v in phase_cycles {
            w.u64(*v);
        }
        for v in [*pad_state, *pad_shift, *pad_strobe] {
            w.u8(v);
        }
        w.u64(*pad_polls);
        for v in [*saw_busy, *saw_cancel] {
            w.bool(v);
        }
        w.u32(tokens.len() as u32);
        for t in tokens {
            for h in t.head_scratch {
                w.u16(h as u16);
            }
            w.u64(t.pos as u64);
            for v in [t.id, t.crc, t.sat, t.osat] {
                w.u16(v);
            }
            w.u64(t.cycles);
            w.u32(t.frame);
            w.u8(t.selftest);
        }
        w.u64(*expect_idx as u64);
        w.bool(*done);
        match fail_msg {
            None => w.u8(0),
            Some(m) => {
                w.u8(1);
                w.u32(m.len() as u32);
                w.bytes(m.as_bytes());
            }
        }
        w.bool(*preset_injected);
        w.u64(*prev_token_cycles);
        let r = current_render;
        w.u32(r.frame);
        w.u64(r.cycles);
        w.u8(r.sprite_peak);
        for v in [r.address_pairs, r.pattern, r.tile, r.attribute, r.palette, r.dma] {
            w.u32(v);
        }
        w.0
    }

    /// Exact inverse of [`Snapshot::encode`]. Rejects other versions and trailing bytes.
    pub fn decode(bytes: &[u8]) -> Result<Snapshot, String> {
        let mut r = Reader(bytes);
        if r.take(4)? != MAGIC {
            return Err("not a Tokens4NES snapshot".into());
        }
        let version = r.u8()?;
        if version != SNAPSHOT_VERSION {
            return Err(format!("snapshot version {version}, this build reads {SNAPSHOT_VERSION}"));
        }
        let mapper = r.u8()?;
        let prg_len = r.u32()?;
        let [a, x, y, sp, p] = r.arr()?;
        let pc = r.u16()?;
        let cycles = r.u64()?;
        let ram = r.arr()?;
        let oam = r.arr()?;
        let chr_mem = r.arr()?;
        let n = r.u32()? as usize;
        if n > 1 << 20 {
            return Err("snapshot PRG-RAM length out of range".into());
        }
        let prg_ram = r.take(n)?.to_vec();
        let exram = r.arr()?;
        let mmc1 = r.arr()?;
        let mmc5 = r.arr()?;
        let mmc5_prg_reg = r.arr()?;
        let mmc5_mul = r.arr()?;
        let uxrom_bank = r.u8()?;
        let cnrom_bank = r.u8()?;
        let ppu = r.arr()?;
        let ppu_addr = r.u16()?;
        let ppu_buf = r.u8()?;
        let nametable = r.arr()?;
        let palette = r.arr()?;
        let frame_dot = r.u64()?;
        let frame_len = r.u64()?;
        let dot_clock = r.u64()?;
        let frame_count = r.u32()?;
        let (nmi_pending, nmi_delayed, in_nmi) = (r.bool()?, r.bool()?, r.bool()?);
        let nmi_start_cyc = r.u64()?;
        let max_nmi_cyc = r.u64()?;
        let max_nmi_frame = r.u32()?;
        let nmi_cycles = r.u64()?;
        let poll_prev = r.bool()?;
        let poll_cycles = r.u64()?;
        let vblank_write_peak = r.u64()?;
        let late_ppu_writes = r.u32()?;
        let mut phase_cycles = [0u64; 32];
        for v in &mut phase_cycles {
            *v = r.u64()?;
        }
        let [pad_state, pad_shift, pad_strobe] = r.arr()?;
        let pad_polls = r.u64()?;
        let (saw_busy, saw_cancel) = (r.bool()?, r.bool()?);
        let count = r.u32()? as usize;
        if count > 1 << 20 {
            return Err("snapshot token count out of range".into());
        }
        let mut tokens = Vec::with_capacity(count);
        for _ in 0..count {
            let mut head_scratch = [0i16; 4];
            for h in &mut head_scratch {
                *h = r.u16()? as i16;
            }
            let pos = r.u64()? as usize;
            let (id, crc, sat, osat) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?);
            let cycles = r.u64()?;
            let frame = r.u32()?;
            let selftest = r.u8()?;
            tokens.push(EmittedToken { head_scratch, pos, id, crc, sat, osat, cycles, frame, selftest });
        }
        let expect_idx = r.u64()? as usize;
        let done = r.bool()?;
        let fail_msg = match r.u8()? {
            0 => None,
            1 => {
                let n = r.u32()? as usize;
                Some(String::from_utf8(r.take(n)?.to_vec()).map_err(|_| "snapshot message is not UTF-8")?)
            }
            v => return Err(format!("bad message tag {v} in snapshot")),
        };
        let preset_injected = r.bool()?;
        let prev_token_cycles = r.u64()?;
        let current_render = RenderWork {
            frame: r.u32()?,
            cycles: r.u64()?,
            sprite_peak: r.u8()?,
            address_pairs: r.u32()?,
            pattern: r.u32()?,
            tile: r.u32()?,
            attribute: r.u32()?,
            palette: r.u32()?,
            dma: r.u32()?,
        };
        if !r.0.is_empty() {
            return Err(format!("{} trailing bytes after snapshot", r.0.len()));
        }
        Ok(Snapshot {
            mapper, prg_len, a, x, y, sp, p, pc, cycles, ram, oam, chr_mem, prg_ram, exram,
            mmc1, mmc5, mmc5_prg_reg, mmc5_mul, uxrom_bank, cnrom_bank, ppu, ppu_addr, ppu_buf, nametable, palette,
            frame_dot, dot_clock, frame_count, nmi_pending, nmi_delayed, frame_len, in_nmi, nmi_start_cyc,
            max_nmi_cyc, max_nmi_frame, nmi_cycles, phase_cycles, poll_prev, poll_cycles, vblank_write_peak, late_ppu_writes,
            pad_state, pad_shift, pad_strobe, pad_polls,
            saw_busy, saw_cancel, tokens, expect_idx, done, fail_msg, preset_injected,
            prev_token_cycles, current_render,
        })
    }
}
