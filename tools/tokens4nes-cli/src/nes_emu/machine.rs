//! Frame-stepped machine handle for the speedrun toolset: one controller mask per
//! frame, observation of RAM, PRG-RAM, nametables and pixels, lag detection from
//! `$4016` reads, and exact save and restore through [`Snapshot`].
//!
//! Frame `f` is the span in which the emulator's frame counter equals `f`. The
//! mask given to [`Machine::step`] is held on Controller 1 for that whole span,
//! the same timing as a `RunConfig::pad_events` entry `(f, mask)`, so a movie and
//! an event list that describe the same presses produce the same run.

use super::snapshot::Snapshot;
use super::{NesState, RunConfig};
use crate::nes2::sha256_hex;

/// Identifies the emulation behaviour that movies and route reports depend on.
/// Bump it in the same change as anything that alters CPU, PPU, mapper or
/// controller results, so old movies report a core mismatch instead of a
/// confusing hash failure.
pub const EMU_CORE: &str = "t4n-core-2";

pub struct Machine {
    s: NesState,
    rom_sha256: String,
}

impl Machine {
    /// Power on `rom` (an iNES or NES 2.0 image). `battery` preloads PRG-RAM.
    pub fn open(rom: &[u8], battery: Option<&[u8]>) -> Result<Self, String> {
        let cfg = RunConfig { sram_in: battery.map(<[u8]>::to_vec), ..Default::default() };
        Ok(Self { s: NesState::from_bytes(rom, cfg)?, rom_sha256: sha256_hex(rom) })
    }

    /// Power on for play by the maker tools: `fill` gives what every kind of
    /// memory holds before the game has written it, and every sound register
    /// write is kept. An image that says it is for PAL consoles runs as PAL.
    pub fn open_for_play(rom: &[u8], fill: &dyn Fn(usize) -> Vec<u8>) -> Result<Self, String> {
        let pal = rom.len() >= 16 && rom[7] & 0x0c == 8 && rom[12] & 3 == 1;
        let cfg = RunConfig { record_apu: true, pal, ..Default::default() };
        let mut s = NesState::from_bytes(rom, cfg)?;
        let noise = fill(2048 + 256 + 1024 + 2048 + 32 + 8192 + s.prg_ram.len());
        let mut rest = noise.as_slice();
        let mut take = |to: &mut [u8]| {
            let (now, later) = rest.split_at(to.len());
            to.copy_from_slice(now);
            rest = later;
        };
        take(&mut s.ram);
        take(&mut s.oam);
        take(&mut s.exram);
        take(&mut s.nametable);
        take(&mut s.palette);
        s.palette.iter_mut().for_each(|color| *color &= 0x3f);
        if !s.chr_is_rom {
            take(&mut s.chr_mem);
        }
        // A new cartridge has noise in its battery memory as well.
        take(&mut s.prg_ram);
        Ok(Self { s, rom_sha256: sha256_hex(rom) })
    }

    /// Everything the picture is made from, to see cheaply that nothing moved.
    pub fn screen_state(&self) -> Vec<u8> {
        let s = &self.s;
        let registers = [s.ppuctrl, s.ppumask, s.mmc5_exram_mode];
        let parts: [&[u8]; 6] = [&registers, &s.palette, &s.oam, &s.nametable, &s.exram, &s.chr_mem];
        parts.concat()
    }

    /// Sprite memory and whether sprites are 16 lines tall, or `None` while
    /// sprites are switched off.
    pub fn sprites(&self) -> Option<(&[u8; 256], bool)> {
        (self.s.ppumask & 0x10 != 0).then_some((&self.s.oam, self.s.ppuctrl & 0x20 != 0))
    }

    pub fn display_on(&self) -> bool {
        self.s.ppumask & 0x18 != 0
    }

    /// Whether a picture ever started anywhere but in a corner, which
    /// [`Machine::pixels`] does not draw.
    pub fn scrolled(&self) -> bool {
        self.s.scrolled
    }

    /// Whether the game ever changed the picture part of the way down, which
    /// [`Machine::pixels`] does not draw either.
    pub fn split(&self) -> bool {
        self.s.split
    }

    /// Whether the board ever showed another screen or picture bank than
    /// [`Machine::pixels`] draws.
    pub fn unseen(&self) -> bool {
        self.s.unseen.shown
    }

    pub fn is_pal(&self) -> bool {
        self.s.pal
    }

    /// Sound register writes since power on, the CPU cycles that have passed,
    /// and what the processor sees from $8000 up, where samples live.
    pub fn sound_log(&mut self) -> (Vec<(u64, u16, u8)>, u64, Vec<u8>) {
        let high = (0x8000..=0xFFFFu16).map(|at| self.s.cpu_read(at)).collect();
        self.s.instr_bus = 0;
        (self.s.apu_timed.clone(), self.s.cycles, high)
    }

    /// [`Machine::save`] for a machine that also keeps a sound log. The log
    /// itself is not part of the snapshot.
    pub fn save_playing(&self) -> Snapshot {
        self.s.snapshot_without_sound_log().expect("open_for_play keeps no other log")
    }

    pub fn rom_sha256(&self) -> &str {
        &self.rom_sha256
    }

    pub fn mapper(&self) -> u8 {
        self.s.mapper
    }

    pub fn frame(&self) -> u32 {
        self.s.frame_count
    }

    /// Run one frame with `mask` held. Returns whether the game read the
    /// controller during the frame (`false` marks a lag frame).
    pub fn step(&mut self, mask: u8) -> Result<bool, String> {
        let (frame, polls) = (self.s.frame_count, self.s.pad_polls);
        self.s.pad_state = mask;
        while self.s.frame_count == frame {
            self.s.step_cpu();
            if let Some(reason) = &self.s.fail_msg {
                return Err(format!("frame {frame}: {reason}"));
            }
        }
        Ok(self.s.pad_polls != polls)
    }

    pub fn ram(&self) -> &[u8; 2048] {
        &self.s.ram
    }

    /// CPU RAM addresses written by the instruction that was running when the
    /// last frame ended. MesenCE ends a frame inside that instruction, so only
    /// these bytes may legitimately differ from its frame-end view.
    pub fn in_flight_writes(&self) -> &[u16] {
        &self.s.instr_writes
    }

    pub fn prg_ram(&self) -> &[u8] {
        &self.s.prg_ram
    }

    #[cfg(test)]
    pub fn nametable(&self) -> &[u8; 2048] {
        &self.s.nametable
    }

    /// The first nametable's 960 tile bytes read as text. The repository's
    /// cartridges place ASCII-coded font tiles, so this is the visible text.
    pub fn screen_text(&self) -> String {
        self.s.nametable[..960].iter().map(|&b| if (0x20..0x7F).contains(&b) { b as char } else { ' ' }).collect()
    }

    /// 256x240 RGB24 frame as the emulator renders it.
    pub fn pixels(&self) -> Vec<u8> {
        self.s.render_rgb24()
    }

    /// Model tokens the cartridge has emitted since power-on.
    pub fn tokens_emitted(&self) -> usize {
        self.s.tokens.len()
    }

    /// Whether the kit runtime ($A0) has entered its cancelled state after a job
    /// started since power-on.
    pub fn saw_cancel(&self) -> bool {
        self.s.saw_cancel
    }

    /// Worst NMI handler length in CPU cycles since power-on.
    pub fn max_nmi_cycles(&self) -> u64 {
        self.s.max_nmi_cyc
    }

    /// MMC5 1 KiB internal ExRAM ($5C00-$5FFF).
    pub fn exram(&self) -> &[u8] {
        &self.s.exram
    }

    /// Active MMC5 ExRAM mode register ($5104 bits 1..0).
    pub fn mmc5_exram_mode(&self) -> u8 {
        self.s.mmc5_exram_mode
    }

    /// Latest CPU cycle offset into VBlank of a PPU write while rendering was on.
    pub fn vblank_write_peak(&self) -> u64 {
        self.s.vblank_write_peak
    }

    /// Count of PPU writes that landed outside VBlank while rendering was on.
    pub fn late_ppu_writes(&self) -> u32 {
        self.s.late_ppu_writes
    }

    #[cfg(test)]
    pub fn pad_polls(&self) -> u64 {
        self.s.pad_polls
    }

    pub fn save(&self) -> Snapshot {
        self.s.snapshot().expect("Machine runs without telemetry logs")
    }

    pub fn load(&mut self, snap: &Snapshot) -> Result<(), String> {
        self.s.restore(snap)
    }

    /// SHA-256 of the encoded snapshot: equal hashes mean equal machines.
    pub fn state_sha256(&self) -> String {
        sha256_hex(&self.save().encode())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A 32 KiB MMC1 test cartridge with CHR-RAM, hand-assembled here. Its NMI
    /// reads the controller, keeps a frame counter and a running sum, writes
    /// the sum to PRG-RAM, nametable and CHR-RAM, runs OAM DMA and switches the
    /// MMC1 PRG-RAM bank from the pressed buttons. The main loop spins on a
    /// counter, so the NMI lands at varying instruction boundaries.
    pub(crate) fn mmc1_probe_rom() -> Vec<u8> {
        let code: &[u8] = &[
            0x78, 0xA2, 0xFF, 0x9A, 0xA9, 0x80, 0x8D, 0x00, 0x20, 0xA9, 0x1E, 0x8D, 0x01, 0x20,
            0xE6, 0x20, 0x4C, 0x0E, 0xC0, // C00E: INC $20; JMP $C00E
            // C013: NMI
            0xA9, 0x01, 0x8D, 0x16, 0x40, 0xA9, 0x00, 0x8D, 0x16, 0x40, 0xA2, 0x08,
            0xAD, 0x16, 0x40, 0x4A, 0x26, 0x10, 0xCA, 0xD0, 0xF7, // read 8 buttons into $10
            0xE6, 0x11, 0xA5, 0x12, 0x18, 0x65, 0x10, 0x85, 0x12, // $11++, $12 += $10
            0xA6, 0x11, 0x9D, 0x00, 0x60, // STA $6000,X
            0xA9, 0x20, 0x8D, 0x06, 0x20, 0x8E, 0x06, 0x20, 0xA5, 0x12, 0x8D, 0x07, 0x20, // NT $20xx
            0xA9, 0x00, 0x8D, 0x06, 0x20, 0x8E, 0x06, 0x20, 0xA5, 0x10, 0x8D, 0x07, 0x20, // CHR $00xx
            0x8D, 0x00, 0x02, 0xA9, 0x02, 0x8D, 0x14, 0x40, // OAM DMA from page 2
            0xA5, 0x10, 0x29, 0x0C, 0xA0, 0x05, 0x8D, 0x00, 0xA0, 0x4A, 0x88, 0xD0, 0xF9, // MMC1 $A000
            0x40,
        ];
        let mut rom = vec![0u8; 16 + 32768];
        rom[..8].copy_from_slice(b"NES\x1a\x02\x00\x12\x08");
        let bank1 = 16 + 16384;
        rom[bank1..bank1 + code.len()].copy_from_slice(code);
        let vectors = 16 + 32768 - 6;
        rom[vectors..vectors + 6].copy_from_slice(&[0x13, 0xC0, 0x00, 0xC0, 0x00, 0xC0]);
        rom
    }

    pub(crate) fn input(frame: u32, seed: u64) -> u8 {
        let mut x = (u64::from(frame) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed;
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (x >> 56) as u8
    }

    /// Per-frame digest of everything observable: RAM, PRG-RAM, nametables, pixels.
    fn digest(m: &Machine) -> String {
        let mut all = Vec::new();
        all.extend_from_slice(m.ram());
        all.extend_from_slice(m.prg_ram());
        all.extend_from_slice(m.nametable());
        all.extend_from_slice(&m.pixels());
        sha256_hex(&all)
    }

    #[test]
    fn restore_and_replay_is_bit_identical_to_a_straight_run() {
        let rom = mmc1_probe_rom();
        let total = 300;
        let mut straight = Machine::open(&rom, None).unwrap();
        let mut reference = Vec::new();
        for f in 0..total {
            straight.step(input(f, 1)).unwrap();
            reference.push(digest(&straight));
        }

        let mut m = Machine::open(&rom, None).unwrap();
        for f in 0..120 {
            m.step(input(f, 1)).unwrap();
        }
        let snap = m.save();
        let encoded = snap.encode();
        // Diverge on purpose: other inputs for 90 frames change RAM, banks and CHR.
        for f in 120..210 {
            m.step(input(f, 99)).unwrap();
        }
        assert_ne!(digest(&m), reference[209], "the detour must actually diverge");
        m.load(&snap).unwrap();
        assert_eq!(m.frame(), 120);
        assert_eq!(m.save(), snap, "restore must reproduce the snapshot field for field");
        for f in 120..total {
            m.step(input(f, 1)).unwrap();
            assert_eq!(digest(&m), reference[f as usize], "frame {f} differs after restore");
        }
        assert_eq!(m.state_sha256(), straight.state_sha256());

        // A decoded byte image restores into a freshly powered machine just as well.
        let mut fresh = Machine::open(&rom, None).unwrap();
        fresh.load(&Snapshot::decode(&encoded).unwrap()).unwrap();
        for f in 120..total {
            fresh.step(input(f, 1)).unwrap();
        }
        assert_eq!(fresh.state_sha256(), straight.state_sha256());
    }

    #[test]
    fn snapshot_bytes_round_trip_and_reject_damage() {
        let rom = mmc1_probe_rom();
        let mut m = Machine::open(&rom, None).unwrap();
        for f in 0..77 {
            m.step(input(f, 5)).unwrap();
        }
        let snap = m.save();
        let bytes = snap.encode();
        assert_eq!(Snapshot::decode(&bytes).unwrap(), snap);
        assert!(Snapshot::decode(&bytes[..bytes.len() - 1]).is_err());
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(Snapshot::decode(&longer).is_err());
        let mut wrong_version = bytes;
        wrong_version[4] ^= 0xFF;
        assert!(Snapshot::decode(&wrong_version).is_err());
    }

    #[test]
    fn snapshot_refuses_a_different_cartridge() {
        let rom = mmc1_probe_rom();
        let snap = Machine::open(&rom, None).unwrap().save();
        let mut bigger = rom.clone();
        bigger[4] = 4;
        bigger.extend(vec![0u8; 32768]);
        let mut other = Machine::open(&bigger, None).unwrap();
        assert!(other.load(&snap).is_err());
    }

    #[test]
    fn lag_frames_are_frames_without_a_controller_read() {
        let rom = mmc1_probe_rom();
        let mut m = Machine::open(&rom, None).unwrap();
        // The first frame ends at scanline 240, before the first VBlank, so it
        // lags (as in MesenCE); the probe reads the pad in every NMI after that.
        assert!(!m.step(0).unwrap());
        assert!((1..10).all(|_| m.step(0).unwrap()));
        assert_eq!(m.pad_polls(), 9 * 8);
        // The NROM probe never enables NMI or reads $4016: every frame lags.
        let mut idle = Machine::open(&nrom_rom(false), None).unwrap();
        assert!((0..10).all(|_| !idle.step(0x80).unwrap()));
    }

    #[test]
    fn battery_contents_preload_prg_ram() {
        let rom = mmc1_probe_rom();
        let battery = vec![0x5Au8; 32768];
        let m = Machine::open(&rom, Some(&battery)).unwrap();
        assert!(m.prg_ram().iter().all(|&b| b == 0x5A));
    }

    /// NROM-128: 16 KiB PRG mirrored at $C000, 8 KiB CHR-ROM, header mirroring.
    fn nrom_rom(vertical: bool) -> Vec<u8> {
        let code: &[u8] = &[
            // $8000: write $41 to $2400 and $42 to $2800, then read $C00x mirror.
            0xA9, 0x24, 0x8D, 0x06, 0x20, 0xA9, 0x00, 0x8D, 0x06, 0x20, 0xA9, 0x41, 0x8D, 0x07, 0x20,
            0xA9, 0x28, 0x8D, 0x06, 0x20, 0xA9, 0x00, 0x8D, 0x06, 0x20, 0xA9, 0x42, 0x8D, 0x07, 0x20,
            0xAD, 0x00, 0xC0, 0x85, 0x30, // LDA $C000 (mirror of $8000 = $A9); STA $30
            0xA9, 0x00, 0x8D, 0x00, 0x80, // write to ROM space must be ignored
            0xAD, 0x00, 0x80, 0x85, 0x31, // LDA $8000; STA $31
            0x4C, 0x2D, 0x80, // spin
        ];
        let mut rom = vec![0u8; 16 + 16384 + 8192];
        rom[..8].copy_from_slice(b"NES\x1a\x01\x01\x00\x08");
        rom[6] = u8::from(vertical);
        rom[16..16 + code.len()].copy_from_slice(code);
        rom[16 + 0x3FFC..16 + 0x3FFE].copy_from_slice(&[0x00, 0x80]);
        rom[16 + 16384] = 0x99; // CHR-ROM byte 0
        rom
    }

    #[test]
    fn nrom_mirrors_prg_and_follows_header_mirroring() {
        for vertical in [false, true] {
            let mut m = Machine::open(&nrom_rom(vertical), None).unwrap();
            assert_eq!(m.mapper(), 0);
            m.step(0).unwrap();
            assert_eq!(m.ram()[0x30], 0xA9, "$C000 mirrors $8000 on NROM-128");
            assert_eq!(m.ram()[0x31], 0xA9, "ROM writes are ignored");
            let nt = m.nametable();
            if vertical {
                // $2400 and $2800 land in different tables; $2800 aliases $2000.
                assert_eq!((nt[0x400], nt[0]), (0x41, 0x42));
            } else {
                // $2400 aliases $2000, $2800 is the second table.
                assert_eq!((nt[0], nt[0x400]), (0x41, 0x42));
            }
            assert_eq!(m.s.chr_mem[0], 0x99);
            m.s.ppu_vram_write(0, 0x11);
            assert_eq!(m.s.chr_mem[0], 0x99, "CHR-ROM is read-only");
        }
    }

    #[test]
    fn uxrom_bank_switch_and_snapshot_roundtrip() {
        // 64 KiB UxROM (Mapper 2, 4 x 16 KiB PRG banks, 8 KiB CHR-RAM).
        // Fixed bank 3 ($C000) reads $8000 after writing bank 0..3 to $8000,
        // storing the signature bytes into ZP $40..$43, then spins in NMI.
        let mut rom = vec![0u8; 16 + 4 * 16384];
        rom[..8].copy_from_slice(b"NES\x1a\x04\x00\x20\x08"); // 4 PRG banks, 0 CHR, mapper 2
        for b in 0u8..4 {
            rom[16 + usize::from(b) * 16384] = 0xB0 + b;
        }
        let code: &[u8] = &[
            0x78, 0xA2, 0xFF, 0x9A, // SEI; LDX #$FF; TXS
            0xA2, 0x00, // LDX #0
            // C006: loop X = 0..3
            0x8E, 0x00, 0x80, // STX $8000 (switch UxROM PRG bank)
            0xAD, 0x00, 0x80, // LDA $8000 (read signature from bank X)
            0x95, 0x40, // STA $40,X
            0xE8, // INX
            0xE0, 0x04, // CPX #4
            0xD0, 0xF3, // BNE C006
            0xA9, 0x02, 0x8D, 0x00, 0x80, // LDA #2; STA $8000 (leave bank 2 active)
            0xA9, 0x80, 0x8D, 0x00, 0x20, // enable NMI
            0x4C, 0x1D, 0xC0, // C01D: JMP $C01D
            // C020: NMI -> read current $8000 into $44 and RTI
            0xAD, 0x00, 0x80, 0x85, 0x44, 0x40,
        ];
        let bank3 = 16 + 3 * 16384;
        rom[bank3..bank3 + code.len()].copy_from_slice(code);
        let vecs = 16 + 4 * 16384 - 6;
        rom[vecs..vecs + 6].copy_from_slice(&[0x20, 0xC0, 0x00, 0xC0, 0x00, 0xC0]);

        let mut m = Machine::open(&rom, None).unwrap();
        assert_eq!(m.mapper(), 2);
        m.step(0).unwrap();
        m.step(0).unwrap();
        assert_eq!(
            &m.ram()[0x40..0x44],
            &[0xB0, 0xB1, 0xB2, 0x78],
            "banks 0..2 return signatures and bank 3 mirrors fixed $C000 SEI ($78)"
        );
        assert_eq!(m.ram()[0x44], 0xB2, "UxROM bank 2 stayed active in NMI");

        let snap = Snapshot::decode(&m.save().encode()).unwrap();
        // Switch away to bank 0, then restore snapshot and confirm bank 2 is back!
        m.s.uxrom_bank = 0;
        m.load(&snap).unwrap();
        m.step(0).unwrap();
        assert_eq!(m.ram()[0x44], 0xB2, "Snapshot preserved UxROM bank register");
    }

    #[test]
    fn cnrom_chr_bank_switch_and_snapshot_roundtrip() {
        // 16 KiB PRG + 32 KiB CHR-ROM (4 x 8 KiB banks) CNROM (Mapper 3).
        let mut rom = vec![0u8; 16 + 16384 + 4 * 8192];
        rom[..8].copy_from_slice(b"NES\x1a\x01\x04\x30\x08"); // 1 PRG, 4 CHR, mapper 3
        for b in 0u8..4 {
            rom[16 + 16384 + usize::from(b) * 8192] = 0xC0 + b;
        }
        let code: &[u8] = &[
            0x78, 0xA2, 0xFF, 0x9A, // SEI; LDX #$FF; TXS
            0xA9, 0x03, 0x8D, 0x00, 0x80, // LDA #3; STA $8000 (select CHR bank 3)
            0xA9, 0x80, 0x8D, 0x00, 0x20, // enable NMI
            0x4C, 0x0E, 0x80, // 800E: JMP $800E
            0x40, // 8011: RTI
        ];
        rom[16..16 + code.len()].copy_from_slice(code);
        rom[16 + 0x3FFA..16 + 0x4000].copy_from_slice(&[0x11, 0x80, 0x00, 0x80, 0x11, 0x80]);

        let mut m = Machine::open(&rom, None).unwrap();
        assert_eq!(m.mapper(), 3);
        m.step(0).unwrap();
        assert_eq!(m.s.chr_mem[0], 0xC3, "CNROM switched to CHR bank 3");
        let snap = Snapshot::decode(&m.save().encode()).unwrap();
        m.s.chr_mem[0] = 0x00;
        m.s.cnrom_bank = 0;
        m.load(&snap).unwrap();
        assert_eq!(m.s.chr_mem[0], 0xC3, "Snapshot preserved CNROM CHR bank");
        assert_eq!(m.s.cnrom_bank, 3);
    }
}
