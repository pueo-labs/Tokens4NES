//! Cycle-driven NTSC 2A03 APU synthesizer with MMC5 expansion audio, written from the public
//! nesdev wiki hardware pages (APU, APU Pulse, APU Sweep, APU Envelope, APU Length Counter,
//! APU Triangle, APU Noise, APU DMC, APU Frame Counter, APU Mixer, MMC5 audio). See
//! docs/apu-synth.md for the model, references, validation and limitations.
//!
//! The renderer consumes the emulator's timed register stream (CPU cycle, address, value),
//! steps the APU once per CPU cycle, mixes with the nonlinear 2A03 formulas, applies the
//! console's first-order 14 kHz low-pass at the CPU rate, band-limits to 44.1 kHz with a
//! box integrator plus a 4:1 windowed-sinc decimator, and finishes with the console's 90 Hz
//! and 440 Hz first-order high-passes.

use std::f64::consts::PI;
use std::path::Path;

pub const CPU_HZ: f64 = crate::nes_emu::NTSC_CLOCK_HZ;
pub const SAMPLE_RATE: u32 = 44_100;

const LENGTH_TABLE: [u8; 32] = [
    10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14, 12, 16, 24, 18, 48, 20, 96, 22,
    192, 24, 72, 26, 16, 28, 32, 30,
];
const DUTY: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 0, 0, 0, 0, 0],
    [0, 1, 1, 1, 1, 0, 0, 0],
    [1, 0, 0, 1, 1, 1, 1, 1],
];
/// NTSC noise periods in CPU cycles.
const NOISE_PERIOD: [u16; 16] = [4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068];
/// NTSC DMC rates in CPU cycles per output bit.
const DMC_RATE: [u16; 16] = [428, 380, 340, 320, 286, 254, 226, 214, 190, 160, 142, 128, 106, 84, 72, 54];
/// Frame sequencer step times in CPU cycles after a reset (nesdev APU Frame Counter, NTSC:
/// APU cycles 3728.5, 7456.5, 11185.5, 14914.5 and 18640.5).
const FC_STEPS: [u32; 4] = [7457, 14913, 22371, 29829];
const FC_5STEP_LAST: u32 = 37281;
/// MMC5 has no frame sequencer; its envelope and length units run from a fixed ~240 Hz
/// divider. The nesdev MMC5 audio page estimates 241.08 Hz (unconfirmed); 7457 CPU cycles
/// (240.0 Hz) is used here.
const MMC5_FRAME_CYCLES: u32 = 7457;

#[derive(Clone, Default)]
struct Envelope {
    start: bool,
    looping: bool,
    constant: bool,
    period: u8,
    divider: u8,
    decay: u8,
}

impl Envelope {
    fn write(&mut self, v: u8) {
        self.looping = v & 0x20 != 0;
        self.constant = v & 0x10 != 0;
        self.period = v & 0x0F;
    }
    fn clock(&mut self) {
        if self.start {
            self.start = false;
            self.decay = 15;
            self.divider = self.period;
        } else if self.divider == 0 {
            self.divider = self.period;
            if self.decay > 0 {
                self.decay -= 1;
            } else if self.looping {
                self.decay = 15;
            }
        } else {
            self.divider -= 1;
        }
    }
    fn volume(&self) -> u8 {
        if self.constant { self.period } else { self.decay }
    }
}

#[derive(Clone, Default)]
struct Pulse {
    /// Pulse 1 negates with ones' complement (subtracts one more than pulse 2).
    ones_complement: bool,
    /// MMC5 pulse: no sweep unit and no period < 8 mute.
    mmc5: bool,
    enabled: bool,
    duty: u8,
    step: u8,
    period: u16,
    timer: u16,
    length: u8,
    env: Envelope,
    sweep_enabled: bool,
    sweep_period: u8,
    sweep_negate: bool,
    sweep_shift: u8,
    sweep_reload: bool,
    sweep_divider: u8,
}

impl Pulse {
    fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => {
                self.duty = v >> 6;
                self.env.write(v);
            }
            1 => {
                if !self.mmc5 {
                    self.sweep_enabled = v & 0x80 != 0;
                    self.sweep_period = (v >> 4) & 7;
                    self.sweep_negate = v & 0x08 != 0;
                    self.sweep_shift = v & 7;
                    self.sweep_reload = true;
                }
            }
            2 => self.period = (self.period & 0x700) | v as u16,
            _ => {
                self.period = (self.period & 0xFF) | (((v & 7) as u16) << 8);
                if self.enabled {
                    self.length = LENGTH_TABLE[(v >> 3) as usize];
                }
                self.step = 0;
                self.env.start = true;
            }
        }
    }
    fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.length = 0;
        }
    }
    /// Called once per APU cycle (every second CPU cycle).
    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = self.period;
            self.step = (self.step + 1) & 7;
        } else {
            self.timer -= 1;
        }
    }
    fn target(&self) -> i32 {
        let p = self.period as i32;
        let change = p >> self.sweep_shift;
        if self.sweep_negate {
            (p - change - i32::from(self.ones_complement)).max(0)
        } else {
            p + change
        }
    }
    fn muted(&self) -> bool {
        !self.mmc5 && (self.period < 8 || self.target() > 0x7FF)
    }
    fn clock_length(&mut self) {
        if !self.env.looping && self.length > 0 {
            self.length -= 1;
        }
    }
    fn clock_sweep(&mut self) {
        if self.mmc5 {
            return;
        }
        if self.sweep_divider == 0 && self.sweep_enabled && self.sweep_shift > 0 && !self.muted() {
            self.period = self.target() as u16;
        }
        if self.sweep_divider == 0 || self.sweep_reload {
            self.sweep_divider = self.sweep_period;
            self.sweep_reload = false;
        } else {
            self.sweep_divider -= 1;
        }
    }
    fn output(&self) -> u8 {
        if self.length == 0 || self.muted() || DUTY[self.duty as usize][self.step as usize] == 0 {
            0
        } else {
            self.env.volume()
        }
    }
}

#[derive(Clone, Default)]
struct Triangle {
    enabled: bool,
    control: bool,
    reload_value: u8,
    linear: u8,
    reload: bool,
    period: u16,
    timer: u16,
    step: u8,
    length: u8,
}

impl Triangle {
    fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => {
                self.control = v & 0x80 != 0;
                self.reload_value = v & 0x7F;
            }
            1 => {}
            2 => self.period = (self.period & 0x700) | v as u16,
            _ => {
                self.period = (self.period & 0xFF) | (((v & 7) as u16) << 8);
                if self.enabled {
                    self.length = LENGTH_TABLE[(v >> 3) as usize];
                }
                self.reload = true;
            }
        }
    }
    fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.length = 0;
        }
    }
    /// Called every CPU cycle.
    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = self.period;
            if self.linear > 0 && self.length > 0 {
                self.step = (self.step + 1) & 31;
            }
        } else {
            self.timer -= 1;
        }
    }
    fn clock_linear(&mut self) {
        if self.reload {
            self.linear = self.reload_value;
        } else if self.linear > 0 {
            self.linear -= 1;
        }
        if !self.control {
            self.reload = false;
        }
    }
    fn clock_length(&mut self) {
        if !self.control && self.length > 0 {
            self.length -= 1;
        }
    }
    /// The 32-step sequence 15..0, 0..15. The sequencer holds its last value when halted, so
    /// the output never drops to zero by itself (no click), matching the nesdev Triangle page.
    fn output(&self) -> u8 {
        if self.step < 16 { 15 - self.step } else { self.step - 16 }
    }
}

#[derive(Clone)]
struct Noise {
    enabled: bool,
    mode: bool,
    period: u16,
    timer: u16,
    lfsr: u16,
    length: u8,
    env: Envelope,
}

impl Default for Noise {
    fn default() -> Self {
        Self { enabled: false, mode: false, period: NOISE_PERIOD[0], timer: 0, lfsr: 1, length: 0, env: Envelope::default() }
    }
}

impl Noise {
    fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => self.env.write(v),
            1 => {}
            2 => {
                self.mode = v & 0x80 != 0;
                self.period = NOISE_PERIOD[(v & 0x0F) as usize];
            }
            _ => {
                if self.enabled {
                    self.length = LENGTH_TABLE[(v >> 3) as usize];
                }
                self.env.start = true;
            }
        }
    }
    fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.length = 0;
        }
    }
    /// Called every CPU cycle; the table is in CPU cycles.
    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = self.period - 1;
            let tap = if self.mode { 6 } else { 1 };
            let fb = (self.lfsr ^ (self.lfsr >> tap)) & 1;
            self.lfsr = (self.lfsr >> 1) | (fb << 14);
        } else {
            self.timer -= 1;
        }
    }
    fn clock_length(&mut self) {
        if !self.env.looping && self.length > 0 {
            self.length -= 1;
        }
    }
    fn output(&self) -> u8 {
        if self.length == 0 || self.lfsr & 1 != 0 { 0 } else { self.env.volume() }
    }
}

#[derive(Clone)]
struct Dmc {
    irq_enabled: bool,
    looping: bool,
    rate: u16,
    timer: u16,
    level: u8,
    sample_addr: u16,
    sample_len: u16,
    addr: u16,
    remaining: u16,
    buffer: Option<u8>,
    shifter: u8,
    bits: u8,
    silence: bool,
}

impl Default for Dmc {
    fn default() -> Self {
        Self {
            irq_enabled: false,
            looping: false,
            rate: DMC_RATE[0],
            timer: 0,
            level: 0,
            sample_addr: 0xC000,
            sample_len: 1,
            addr: 0xC000,
            remaining: 0,
            buffer: None,
            shifter: 0,
            bits: 8,
            silence: true,
        }
    }
}

impl Dmc {
    fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => {
                self.irq_enabled = v & 0x80 != 0;
                self.looping = v & 0x40 != 0;
                self.rate = DMC_RATE[(v & 0x0F) as usize];
            }
            1 => self.level = v & 0x7F,
            2 => self.sample_addr = 0xC000 | ((v as u16) << 6),
            _ => self.sample_len = ((v as u16) << 4) | 1,
        }
    }
    fn set_enabled(&mut self, on: bool) {
        if !on {
            self.remaining = 0;
        } else if self.remaining == 0 {
            self.addr = self.sample_addr;
            self.remaining = self.sample_len;
        }
    }
    /// Memory reader: fills the one-byte buffer. DMC IRQ is not modelled (render only); the
    /// CPU stall the fetch causes on hardware is not reflected in the emulator either.
    fn fetch(&mut self, mem: &dyn Fn(u16) -> u8) {
        if self.buffer.is_none() && self.remaining > 0 {
            self.buffer = Some(mem(self.addr));
            self.addr = if self.addr == 0xFFFF { 0x8000 } else { self.addr + 1 };
            self.remaining -= 1;
            if self.remaining == 0 && self.looping {
                self.addr = self.sample_addr;
                self.remaining = self.sample_len;
            }
        }
    }
    /// Called every CPU cycle; the rate table is in CPU cycles.
    fn clock_timer(&mut self, mem: &dyn Fn(u16) -> u8) {
        self.fetch(mem);
        if self.timer > 0 {
            self.timer -= 1;
            return;
        }
        self.timer = self.rate - 1;
        if !self.silence {
            if self.shifter & 1 != 0 {
                if self.level <= 125 {
                    self.level += 2;
                }
            } else if self.level >= 2 {
                self.level -= 2;
            }
        }
        self.shifter >>= 1;
        self.bits -= 1;
        if self.bits == 0 {
            self.bits = 8;
            match self.buffer.take() {
                Some(b) => {
                    self.silence = false;
                    self.shifter = b;
                }
                None => self.silence = true,
            }
            self.fetch(mem);
        }
    }
}

/// The NTSC 2A03 APU plus the MMC5 expansion audio block.
#[derive(Clone)]
pub struct Apu {
    pulse: [Pulse; 2],
    triangle: Triangle,
    noise: Noise,
    dmc: Dmc,
    mmc5_pulse: [Pulse; 2],
    mmc5_pcm: u8,
    mmc5_timer: u32,
    five_step: bool,
    fc_cycle: u32,
    fc_pending: Option<(u32, u8)>,
    cycle: u64,
}

impl Default for Apu {
    fn default() -> Self {
        let mut a = Self {
            pulse: [Pulse::default(), Pulse::default()],
            triangle: Triangle::default(),
            noise: Noise::default(),
            dmc: Dmc::default(),
            mmc5_pulse: [Pulse::default(), Pulse::default()],
            mmc5_pcm: 0,
            mmc5_timer: 0,
            five_step: false,
            fc_cycle: 0,
            fc_pending: None,
            cycle: 0,
        };
        a.pulse[0].ones_complement = true;
        a.mmc5_pulse[0].mmc5 = true;
        a.mmc5_pulse[1].mmc5 = true;
        a
    }
}

/// Raw channel levels at one CPU cycle, before mixing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Levels {
    pub pulse1: u8,
    pub pulse2: u8,
    pub triangle: u8,
    pub noise: u8,
    pub dmc: u8,
    pub mmc5_pulse1: u8,
    pub mmc5_pulse2: u8,
    pub mmc5_pcm: u8,
}

impl Apu {
    pub fn write(&mut self, addr: u16, v: u8) {
        match addr {
            0x4000..=0x4003 => self.pulse[0].write(addr, v),
            0x4004..=0x4007 => self.pulse[1].write(addr, v),
            0x4008..=0x400B => self.triangle.write(addr, v),
            0x400C..=0x400F => self.noise.write(addr, v),
            0x4010..=0x4013 => self.dmc.write(addr, v),
            0x4015 => {
                self.pulse[0].set_enabled(v & 1 != 0);
                self.pulse[1].set_enabled(v & 2 != 0);
                self.triangle.set_enabled(v & 4 != 0);
                self.noise.set_enabled(v & 8 != 0);
                self.dmc.set_enabled(v & 16 != 0);
            }
            0x4017 => {
                // Reset takes effect 3 or 4 CPU cycles later depending on APU cycle phase.
                let delay = if self.cycle & 1 == 0 { 3 } else { 4 };
                self.fc_pending = Some((delay, v));
            }
            0x5000..=0x5003 => self.mmc5_pulse[0].write(addr, v),
            0x5004..=0x5007 => self.mmc5_pulse[1].write(addr, v),
            0x5011 => {
                // Write mode only; a $00 write keeps the level and would raise the PCM IRQ.
                if v != 0 {
                    self.mmc5_pcm = v;
                }
            }
            0x5015 => {
                self.mmc5_pulse[0].set_enabled(v & 1 != 0);
                self.mmc5_pulse[1].set_enabled(v & 2 != 0);
            }
            _ => {}
        }
    }

    fn quarter(&mut self) {
        self.pulse[0].env.clock();
        self.pulse[1].env.clock();
        self.noise.env.clock();
        self.triangle.clock_linear();
    }

    fn half(&mut self) {
        for p in &mut self.pulse {
            p.clock_length();
            p.clock_sweep();
        }
        self.triangle.clock_length();
        self.noise.clock_length();
    }

    /// Advance one CPU cycle.
    pub fn step(&mut self, mem: &dyn Fn(u16) -> u8) {
        if let Some((d, v)) = self.fc_pending {
            if d <= 1 {
                self.fc_pending = None;
                self.five_step = v & 0x80 != 0;
                self.fc_cycle = 0;
                if self.five_step {
                    self.quarter();
                    self.half();
                }
            } else {
                self.fc_pending = Some((d - 1, v));
            }
        }
        self.fc_cycle += 1;
        let c = self.fc_cycle;
        if c == FC_STEPS[0] || c == FC_STEPS[2] {
            self.quarter();
        } else if c == FC_STEPS[1] || (!self.five_step && c == FC_STEPS[3]) {
            self.quarter();
            self.half();
        } else if !self.five_step && c == FC_STEPS[3] + 1 {
            self.fc_cycle = 0;
        } else if self.five_step && c == FC_5STEP_LAST {
            self.quarter();
            self.half();
        } else if self.five_step && c == FC_5STEP_LAST + 1 {
            self.fc_cycle = 0;
        }
        self.mmc5_timer += 1;
        if self.mmc5_timer >= MMC5_FRAME_CYCLES {
            self.mmc5_timer = 0;
            for p in &mut self.mmc5_pulse {
                p.env.clock();
                p.clock_length();
            }
        }
        if self.cycle & 1 == 1 {
            self.pulse[0].clock_timer();
            self.pulse[1].clock_timer();
            self.mmc5_pulse[0].clock_timer();
            self.mmc5_pulse[1].clock_timer();
        }
        self.triangle.clock_timer();
        self.noise.clock_timer();
        self.dmc.clock_timer(mem);
        self.cycle += 1;
    }

    pub fn levels(&self) -> Levels {
        Levels {
            pulse1: self.pulse[0].output(),
            pulse2: self.pulse[1].output(),
            triangle: self.triangle.output(),
            noise: self.noise.output(),
            dmc: self.dmc.level,
            mmc5_pulse1: self.mmc5_pulse[0].output(),
            mmc5_pulse2: self.mmc5_pulse[1].output(),
            mmc5_pcm: self.mmc5_pcm,
        }
    }
}

fn pulse_mix(sum: f64) -> f64 {
    if sum == 0.0 { 0.0 } else { 95.88 / (8128.0 / sum + 100.0) }
}

/// The nesdev APU Mixer nonlinear formulas. MMC5 audio adds at APU pulse and DMC volume with
/// inverted polarity (nesdev MMC5 audio page); the PCM level uses the DMC term with its 8-bit
/// value, so it can be up to twice as loud as $4011.
pub fn mix(l: Levels) -> f64 {
    let pulse = pulse_mix(l.pulse1 as f64 + l.pulse2 as f64);
    let t = l.triangle as f64 / 8227.0 + l.noise as f64 / 12241.0 + l.dmc as f64 / 22638.0;
    let tnd = if t == 0.0 { 0.0 } else { 159.79 / (1.0 / t + 100.0) };
    let m5p = pulse_mix(l.mmc5_pulse1 as f64 + l.mmc5_pulse2 as f64);
    let pcm = l.mmc5_pcm as f64 / 22638.0;
    let m5pcm = if pcm == 0.0 { 0.0 } else { 159.79 / (1.0 / pcm + 100.0) };
    pulse + tnd - m5p - m5pcm
}

/// Output filter profile after band limiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// The NES-001 chain from the nesdev APU Mixer page: first-order high-passes at 90 Hz and
    /// 440 Hz and a first-order low-pass at 14 kHz.
    Nes,
    /// The 14 kHz low-pass with only a 5 Hz DC blocker, for comparing against emulators that
    /// do not model the console high-passes (MesenCE by default).
    Flat,
}

/// Band-limited 44.1 kHz output stage.
struct Resampler {
    lp_alpha: f64,
    lp: f64,
    step: f64,
    phase: f64,
    acc: f64,
    fir: Vec<f64>,
    hist: Vec<f64>,
    hist_pos: usize,
    count: u32,
    hp: Vec<(f64, f64, f64)>,
    out: Vec<f64>,
}

const OVERSAMPLE: u32 = 4;
const FIR_TAPS: usize = 127;

impl Resampler {
    fn new(filter: Filter) -> Self {
        let dt = 1.0 / CPU_HZ;
        let rc = 1.0 / (2.0 * PI * 14_000.0);
        let mid_rate = (SAMPLE_RATE * OVERSAMPLE) as f64;
        // Blackman-windowed sinc, cutoff 20 kHz at 176.4 kHz.
        let fc = 20_000.0 / mid_rate;
        let m = (FIR_TAPS - 1) as f64;
        let mut fir: Vec<f64> = (0..FIR_TAPS)
            .map(|i| {
                let x = i as f64 - m / 2.0;
                let sinc = if x == 0.0 { 2.0 * fc } else { (2.0 * PI * fc * x).sin() / (PI * x) };
                let w = 0.42 - 0.5 * (2.0 * PI * i as f64 / m).cos() + 0.08 * (4.0 * PI * i as f64 / m).cos();
                sinc * w
            })
            .collect();
        let sum: f64 = fir.iter().sum();
        fir.iter_mut().for_each(|c| *c /= sum);
        let hp = |f: f64| {
            let rc = 1.0 / (2.0 * PI * f);
            let dt = 1.0 / SAMPLE_RATE as f64;
            (rc / (rc + dt), 0.0, 0.0)
        };
        Self {
            lp_alpha: dt / (rc + dt),
            lp: 0.0,
            step: mid_rate / CPU_HZ,
            phase: 0.0,
            acc: 0.0,
            fir,
            hist: vec![0.0; FIR_TAPS],
            hist_pos: 0,
            count: 0,
            hp: match filter {
                Filter::Nes => vec![hp(90.0), hp(440.0)],
                Filter::Flat => vec![hp(5.0)],
            },
            out: Vec::new(),
        }
    }

    /// Feed one CPU-cycle sample; `emit` false advances filters without keeping output.
    fn push(&mut self, x: f64, emit: bool) {
        self.lp += (x - self.lp) * self.lp_alpha;
        let v = self.lp;
        let next = self.phase + self.step;
        if next < 1.0 {
            self.acc += v * self.step;
            self.phase = next;
            return;
        }
        let first = 1.0 - self.phase;
        let mid = self.acc + v * first;
        self.acc = v * (next - 1.0);
        self.phase = next - 1.0;
        self.hist[self.hist_pos] = mid;
        self.hist_pos = (self.hist_pos + 1) % FIR_TAPS;
        self.count += 1;
        if self.count < OVERSAMPLE {
            return;
        }
        self.count = 0;
        let mut y = 0.0;
        for (k, c) in self.fir.iter().enumerate() {
            y += c * self.hist[(self.hist_pos + k) % FIR_TAPS];
        }
        for (a, px, py) in &mut self.hp {
            let o = *a * (*py + y - *px);
            *px = y;
            *py = o;
            y = o;
        }
        if emit {
            self.out.push(y);
        }
    }
}

/// Render with the NES-001 filter profile (tests use this default).
#[cfg(test)]
pub fn render(events: &[(u64, u16, u8)], start: u64, end: u64, mem: &dyn Fn(u16) -> u8) -> Vec<f64> {
    render_with(events, start, end, mem, Filter::Nes)
}

/// Render a timed register stream to 44.1 kHz samples in [-1, 1] (before gain).
/// `events` must be sorted by cycle. Output covers CPU cycles `start..end`; the APU and the
/// filters run from cycle 0 so the state at `start` is exact.
pub fn render_with(events: &[(u64, u16, u8)], start: u64, end: u64, mem: &dyn Fn(u16) -> u8, filter: Filter) -> Vec<f64> {
    let mut apu = Apu::default();
    let mut rs = Resampler::new(filter);
    let mut idx = 0;
    let mut last = Levels::default();
    let mut value = 0.0;
    for cyc in 0..end {
        while idx < events.len() && events[idx].0 <= cyc {
            apu.write(events[idx].1, events[idx].2);
            idx += 1;
        }
        apu.step(mem);
        let l = apu.levels();
        if l != last {
            last = l;
            value = mix(l);
        }
        rs.push(value, cyc >= start);
    }
    rs.out
}

/// Convert to 16-bit PCM with the given gain; returns samples and the number clipped.
pub fn to_pcm16(samples: &[f64], gain: f64) -> (Vec<i16>, usize) {
    let mut clipped = 0;
    let pcm = samples
        .iter()
        .map(|&s| {
            let v = (s * gain * 32767.0).round();
            if !(-32768.0..=32767.0).contains(&v) {
                clipped += 1;
            }
            v.clamp(-32768.0, 32767.0) as i16
        })
        .collect();
    (pcm, clipped)
}

/// RIFF WAVE, PCM format 1, 16-bit mono.
pub fn wav_bytes(pcm: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend(b"RIFF");
    b.extend((36 + data_len).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data_len.to_le_bytes());
    for s in pcm {
        b.extend(s.to_le_bytes());
    }
    b
}

/// Parse a mono or stereo 16-bit PCM WAV (stereo is averaged). Returns (rate, samples).
pub fn read_wav(bytes: &[u8]) -> Result<(u32, Vec<f64>), String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF WAVE file".into());
    }
    let mut pos = 12;
    let (mut rate, mut channels, mut bits) = (0u32, 0u16, 0u16);
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = &bytes[pos + 8..(pos + 8 + len).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            channels = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            if bits != 16 || channels == 0 {
                return Err(format!("unsupported WAV: {bits}-bit, {channels} channels"));
            }
            let frame = 2 * channels as usize;
            let s = body
                .chunks_exact(frame)
                .map(|f| {
                    let sum: f64 = f.as_chunks::<2>().0.iter().map(|&c| i16::from_le_bytes(c) as f64).sum();
                    sum / channels as f64 / 32768.0
                })
                .collect();
            return Ok((rate, s));
        }
        pos += 8 + len + (len & 1);
    }
    Err("WAV has no data chunk".into())
}

fn parse_pad(spec: &str) -> Result<Vec<(u32, u8)>, String> {
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|item| {
            let (f, m) = item.split_once(':').ok_or_else(|| format!("pad event '{item}' is not FRAME:MASK"))?;
            let frame = f.parse::<u32>().map_err(|e| format!("pad frame '{f}': {e}"))?;
            let mask = if let Some(h) = m.strip_prefix("0x") {
                u8::from_str_radix(h, 16)
            } else {
                m.parse::<u8>()
            }
            .map_err(|e| format!("pad mask '{m}': {e}"))?;
            Ok((frame, mask))
        })
        .collect()
}

/// `apu-render <rom> --frames N [--from F] [--pad F:MASK,...] [--gain G] --out file.wav`
pub fn cmd_apu_render(args: &[String]) -> Result<(), String> {
    let usage = "apu-render <rom.nes> --frames N [--from FRAME] [--pad FRAME:MASK,...] [--gain G] [--filter nes|flat] --out <file.wav>";
    let mut rom = None;
    let mut frames = 0u32;
    let mut from = 0u32;
    let mut pad = Vec::new();
    let mut gain = 1.0f64;
    let mut filter = Filter::Nes;
    let mut out = None;
    let mut i = 0;
    while i < args.len() {
        let value = args.get(i + 1).ok_or_else(|| format!("missing value for {}; usage: {usage}", args[i]));
        let next = || value.clone();
        match args[i].as_str() {
            "--frames" => { frames = next()?.parse().map_err(|e| format!("--frames: {e}"))?; i += 1; }
            "--from" => { from = next()?.parse().map_err(|e| format!("--from: {e}"))?; i += 1; }
            "--pad" => { pad = parse_pad(next()?)?; i += 1; }
            "--gain" => { gain = next()?.parse().map_err(|e| format!("--gain: {e}"))?; i += 1; }
            "--filter" => {
                filter = match next()?.as_str() {
                    "nes" => Filter::Nes,
                    "flat" => Filter::Flat,
                    f => return Err(format!("unknown --filter {f}; use nes or flat")),
                };
                i += 1;
            }
            "--out" => { out = Some(next()?.clone()); i += 1; }
            a if !a.starts_with("--") && rom.is_none() => rom = Some(a.to_string()),
            other => return Err(format!("unknown argument '{other}'; usage: {usage}")),
        }
        i += 1;
    }
    let rom = rom.ok_or(usage)?;
    let out = out.ok_or(usage)?;
    if frames == 0 || from >= frames {
        return Err(format!("need --frames > --from; usage: {usage}"));
    }
    let cfg = crate::nes_emu::RunConfig { max_frames: frames, record_apu: true, pad_events: pad, ..Default::default() };
    let r = crate::nes_emu::run_nes_rom(Path::new(&rom), cfg)?;
    let start = if from == 0 { 0 } else { r.frame_starts[from as usize - 1] };
    let hi = r.cpu_hi;
    let mem = move |a: u16| if a >= 0x8000 { hi[(a - 0x8000) as usize] } else { 0 };
    let samples = render_with(&r.apu_timed, start, r.total_cycles, &mem, filter);
    let (pcm, clipped) = to_pcm16(&samples, gain);
    std::fs::write(&out, wav_bytes(&pcm, SAMPLE_RATE)).map_err(|e| format!("write {out}: {e}"))?;
    let peak = pcm.iter().map(|s| (*s as i32).abs()).max().unwrap_or(0);
    let digest = crate::nes2::sha256_hex(&wav_bytes(&pcm, SAMPLE_RATE));
    println!(
        "apu-render: {} timed register writes, frames {}..{}, {} samples ({:.2} s) at {} Hz, peak {}, clipped {}, WAV SHA-256 {}",
        r.apu_timed.len(),
        from,
        r.frames,
        pcm.len(),
        pcm.len() as f64 / SAMPLE_RATE as f64,
        SAMPLE_RATE,
        peak,
        clipped,
        digest
    );
    println!("wrote {out}");
    Ok(())
}

/// In-place radix-2 complex FFT (length must be a power of two).
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = (ang * k as f64).sin_cos();
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

const FFT_SIZE: usize = 8192;
/// Analysis window: 92.9 ms (4096 samples at 44.1 kHz) at either rate, zero-padded to 8192.
const WINDOW_SEC: f64 = 4096.0 / 44_100.0;
const HOP_SEC: f64 = 0.010;

/// Power spectrum of the window starting at `t` seconds; bin k is k * rate / FFT_SIZE Hz.
fn power_at(s: &[f64], rate: u32, t: f64) -> Vec<f64> {
    let len = (WINDOW_SEC * rate as f64).round() as usize;
    let start = (t * rate as f64).round() as usize;
    let mut re = vec![0.0; FFT_SIZE];
    let mut im = vec![0.0; FFT_SIZE];
    for (i, slot) in re.iter_mut().enumerate().take(len.min(FFT_SIZE)) {
        let w = 0.5 - 0.5 * (2.0 * PI * i as f64 / (len - 1) as f64).cos();
        *slot = s.get(start + i).copied().unwrap_or(0.0) * w;
    }
    fft(&mut re, &mut im);
    (0..FFT_SIZE / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect()
}

/// RMS over 10 ms windows at a 1 ms hop.
fn envelope_1ms(s: &[f64], rate: u32) -> Vec<f64> {
    let hop = rate as f64 / 1000.0;
    let win = (rate as f64 / 100.0) as usize;
    let n = (s.len() as f64 / hop) as usize;
    (0..n)
        .map(|i| {
            let a = (i as f64 * hop) as usize;
            let b = (a + win).min(s.len());
            if b <= a { 0.0 } else { (s[a..b].iter().map(|x| x * x).sum::<f64>() / (b - a) as f64).sqrt() }
        })
        .collect()
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len()) as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        sab += (x - ma) * (y - mb);
        saa += (x - ma) * (x - ma);
        sbb += (y - mb) * (y - mb);
    }
    sab / (saa * sbb).sqrt()
}

/// Peak frequency in 60 Hz..5 kHz with parabolic interpolation on log power.
fn peak_hz(p: &[f64], rate: u32) -> f64 {
    let bin = rate as f64 / FFT_SIZE as f64;
    let (lo, hi) = ((60.0 / bin) as usize, (5000.0 / bin) as usize);
    let k = (lo..hi).max_by(|&a, &b| p[a].total_cmp(&p[b])).unwrap();
    let (a, b, c) = (p[k - 1].max(1e-30).ln(), p[k].max(1e-30).ln(), p[k + 1].max(1e-30).ln());
    let d = 0.5 * (a - c) / (a - 2.0 * b + c);
    (k as f64 + if d.is_finite() { d } else { 0.0 }) * bin
}

/// Third-octave band powers from 50 Hz to 16 kHz.
fn bands(p: &[f64], rate: u32) -> Vec<f64> {
    let bin = rate as f64 / FFT_SIZE as f64;
    let mut out = Vec::new();
    let mut f = 50.0f64;
    while f < 16_000.0 {
        let (lo, hi) = (f / 2f64.powf(1.0 / 6.0), f * 2f64.powf(1.0 / 6.0));
        let (a, b) = ((lo / bin).ceil() as usize, ((hi / bin).floor() as usize).max((lo / bin).ceil() as usize));
        out.push(p[a..=b.min(p.len() - 1)].iter().sum::<f64>());
        f *= 2f64.powf(1.0 / 3.0);
    }
    out
}

/// Comparison of a rendered passage against a reference recording of the same passage.
#[derive(Debug)]
pub struct Comparison {
    pub lag_ms: i64,
    pub voiced_frames: usize,
    pub pitch_within_50_cents: f64,
    pub median_cents: f64,
    pub envelope_r: f64,
    pub lsd_db: f64,
    /// Mean level of ours minus the reference per third-octave band from 50 Hz, after level matching.
    pub band_offsets_db: Vec<f64>,
}

/// Tolerances fixed before the first MesenCE comparison was run.
pub const PITCH_MIN: f64 = 0.95;
pub const ENVELOPE_R_MIN: f64 = 0.95;
pub const LSD_MAX_DB: f64 = 6.0;

pub fn compare(ours: &[f64], our_rate: u32, reference: &[f64], ref_rate: u32) -> Comparison {
    let ea = envelope_1ms(ours, our_rate);
    let eb = envelope_1ms(reference, ref_rate);
    // Lag of the reference relative to ours, searched over +-3 s.
    let mut best = (f64::MIN, 0i64);
    for lag in -3000i64..=3000 {
        let mut acc = 0.0;
        for (i, x) in ea.iter().enumerate() {
            let j = i as i64 + lag;
            if j >= 0 && (j as usize) < eb.len() {
                acc += x * eb[j as usize];
            }
        }
        if acc > best.0 {
            best = (acc, lag);
        }
    }
    let lag = best.1;
    let pairs: Vec<(f64, f64)> = ea
        .iter()
        .enumerate()
        .filter_map(|(i, &x)| {
            let j = i as i64 + lag;
            (j >= 0 && (j as usize) < eb.len()).then(|| (x, eb[j as usize]))
        })
        .collect();
    let (a10, b10): (Vec<f64>, Vec<f64>) = pairs.iter().step_by(10).copied().unzip();
    let envelope_r = pearson(&a10, &b10);
    let gain = (a10.iter().map(|x| x * x).sum::<f64>() / b10.iter().map(|x| x * x).sum::<f64>()).sqrt();
    let loud = a10.iter().cloned().fold(0.0, f64::max);
    let dur_a = ours.len() as f64 / our_rate as f64;
    let dur_b = reference.len() as f64 / ref_rate as f64;
    let shift = lag as f64 / 1000.0;
    let (mut voiced, mut agree, mut cents, mut lsd) = (0usize, 0usize, Vec::new(), 0.0);
    let mut band_acc: Vec<f64> = Vec::new();
    let mut t = (-shift).max(0.0);
    while t + WINDOW_SEC < dur_a && t + shift + WINDOW_SEC < dur_b {
        let i = (t * 100.0) as usize;
        if i < a10.len() && a10[i] > loud * 0.03 && b10[i] * gain > loud * 0.03 {
            let pa = power_at(ours, our_rate, t);
            let pb = power_at(reference, ref_rate, t + shift);
            let c = 1200.0 * (peak_hz(&pa, our_rate) / peak_hz(&pb, ref_rate)).log2();
            voiced += 1;
            if c.abs() <= 50.0 {
                agree += 1;
            }
            cents.push(c.abs());
            let (ba, bb) = (bands(&pa, our_rate), bands(&pb, ref_rate));
            // Parseval: window energy scales with its sample count, so divide by the rate;
            // the reference also takes the broadband level-matching gain.
            let (na, nb) = (our_rate as f64, ref_rate as f64 / (gain * gain));
            let floor = 1e-10 * loud * loud;
            let d: f64 = ba
                .iter()
                .zip(&bb)
                .map(|(x, y)| {
                    let v = 10.0 * ((x / na).max(floor) / (y / nb).max(floor)).log10();
                    v * v
                })
                .sum::<f64>()
                / ba.len() as f64;
            lsd += d.sqrt();
            band_acc.resize(ba.len(), 0.0);
            for (k, (x, y)) in ba.iter().zip(&bb).enumerate() {
                band_acc[k] += 10.0 * ((x / na).max(floor) / (y / nb).max(floor)).log10();
            }
        }
        t += HOP_SEC;
    }
    cents.sort_by(f64::total_cmp);
    Comparison {
        lag_ms: lag,
        voiced_frames: voiced,
        pitch_within_50_cents: agree as f64 / voiced.max(1) as f64,
        median_cents: cents.get(cents.len() / 2).copied().unwrap_or(0.0),
        envelope_r,
        lsd_db: lsd / voiced.max(1) as f64,
        band_offsets_db: band_acc.iter().map(|v| v / voiced.max(1) as f64).collect(),
    }
}

/// `apu-compare <ours.wav> <reference.wav>`: pitch, envelope and log-spectral agreement.
pub fn cmd_apu_compare(args: &[String]) -> Result<(), String> {
    let [ours, reference] = args else {
        return Err("apu-compare <ours.wav> <reference.wav>".into());
    };
    let read = |p: &String| std::fs::read(p).map_err(|e| format!("read {p}: {e}")).and_then(|b| read_wav(&b));
    let (ra, a) = read(ours)?;
    let (rb, b) = read(reference)?;
    let c = compare(&a, ra, &b, rb);
    println!(
        "apu-compare: lag {} ms, {} voiced frames, pitch within 50 cents {:.1}% (min {:.0}%), median |cents| {:.2}, envelope r {:.4} (min {}), log-spectral distance {:.2} dB (max {})",
        c.lag_ms,
        c.voiced_frames,
        100.0 * c.pitch_within_50_cents,
        100.0 * PITCH_MIN,
        c.median_cents,
        c.envelope_r,
        ENVELOPE_R_MIN,
        c.lsd_db,
        LSD_MAX_DB
    );
    let offsets: Vec<String> = c.band_offsets_db.iter().map(|v| format!("{v:+.1}")).collect();
    println!("apu-compare: third-octave offsets from 50 Hz (dB, ours minus reference): {}", offsets.join(" "));
    if c.pitch_within_50_cents >= PITCH_MIN && c.envelope_r >= ENVELOPE_R_MIN && c.lsd_db <= LSD_MAX_DB {
        println!("apu-compare: PASS");
        Ok(())
    } else {
        Err("apu-compare: outside tolerance".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: u16) -> u8 {
        0
    }

    fn run_levels(apu: &mut Apu, cycles: u64, f: impl Fn(&Levels) -> u8) -> Vec<u8> {
        (0..cycles)
            .map(|_| {
                apu.step(&none);
                f(&apu.levels())
            })
            .collect()
    }

    /// Frequency from rising zero crossings with linear interpolation.
    /// Frequency from rising crossings with hysteresis (the console high-passes leave a square
    /// wave hovering near zero between edges, so a plain zero test counts ripple).
    fn zero_cross_hz(s: &[f64]) -> f64 {
        let th = 0.25 * s.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let mut armed = false;
        let mut xs = Vec::new();
        for i in 1..s.len() {
            if s[i] < -th {
                armed = true;
            } else if armed && s[i - 1] < th && s[i] >= th {
                armed = false;
                xs.push(i as f64 - 1.0 + (th - s[i - 1]) / (s[i] - s[i - 1]));
            }
        }
        (xs.len() - 1) as f64 * SAMPLE_RATE as f64 / (xs[xs.len() - 1] - xs[0])
    }

    fn goertzel(s: &[f64], hz: f64) -> f64 {
        let w = 2.0 * PI * hz / SAMPLE_RATE as f64;
        let c = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0, 0.0);
        for &x in s {
            let s0 = x + c * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - c * s1 * s2
    }

    fn spectral_peak(s: &[f64], lo: f64, hi: f64) -> f64 {
        let mut best = (0.0, lo);
        let mut f = lo;
        while f <= hi {
            let p = goertzel(s, f);
            if p > best.0 {
                best = (p, f);
            }
            f += 0.25;
        }
        best.1
    }

    fn pulse_events(duty: u8, period: u16) -> Vec<(u64, u16, u8)> {
        vec![
            (0, 0x4015, 0x01),
            (0, 0x4000, (duty << 6) | 0x30 | 0x0F),
            (0, 0x4001, 0x00),
            (0, 0x4002, (period & 0xFF) as u8),
            (0, 0x4003, (period >> 8) as u8),
        ]
    }

    #[test]
    fn pulse_frequency_by_zero_crossing_and_spectral_peak() {
        let period = 253u16;
        let expect = CPU_HZ / (16.0 * (period as f64 + 1.0));
        let s = render(&pulse_events(2, period), 1_789_773 / 4, 1_789_773, &none);
        let zc = zero_cross_hz(&s);
        let pk = spectral_peak(&s[4096..], expect - 20.0, expect + 20.0);
        assert!((zc - expect).abs() / expect < 0.001, "zero crossing {zc} vs {expect}");
        assert!((pk - expect).abs() < 1.0, "spectral peak {pk} vs {expect}");
        // Third harmonic of a 50% square is strong, the second is near zero.
        let h1 = goertzel(&s, expect);
        let h2 = goertzel(&s, 2.0 * expect);
        let h3 = goertzel(&s, 3.0 * expect);
        assert!(h2 < h1 * 1e-3 && h3 > h1 * 0.05, "harmonics {h1} {h2} {h3}");
    }

    #[test]
    fn pulse_duty_cycles() {
        for (duty, want) in [(0u8, 0.125), (1, 0.25), (2, 0.5), (3, 0.75)] {
            let mut apu = Apu::default();
            for &(_, a, v) in &pulse_events(duty, 100) {
                apu.write(a, v);
            }
            let lv = run_levels(&mut apu, 202 * 16 * 20, |l| l.pulse1);
            let high = lv.iter().filter(|&&v| v == 15).count() as f64 / lv.len() as f64;
            assert!((high - want).abs() < 0.005, "duty {duty}: {high}");
        }
    }

    #[test]
    fn triangle_32_step_shape_and_frequency() {
        let mut apu = Apu::default();
        for (a, v) in [(0x4015, 0x04), (0x4008, 0xFF), (0x400A, 9), (0x400B, 0xF8)] {
            apu.write(a, v);
        }
        // Wait for the first quarter frame to load the linear counter.
        let lv = run_levels(&mut apu, 7457 + 64 * 10 * 2, |l| l.triangle);
        let mut seq: Vec<u8> = Vec::new();
        for w in lv[7457..].windows(2) {
            if w[1] != w[0] {
                seq.push(w[1]);
            }
        }
        // Each step lasts period + 1 = 10 CPU cycles; values walk 15..0, 0..15.
        let full: Vec<u8> = (0..16).rev().chain(0..16).collect();
        let start = seq.iter().position(|&v| v == 15).unwrap();
        let run: Vec<u8> = seq[start..start + 30].to_vec();
        let mut want = Vec::new();
        for &v in &full[..32] {
            if want.last() != Some(&v) {
                want.push(v);
            }
        }
        assert_eq!(run, want[..30].to_vec());
        let s = render(&[(0, 0x4015, 4), (0, 0x4008, 0xFF), (0, 0x400A, 200), (0, 0x400B, 0)], 400_000, 1_789_773, &none);
        let expect = CPU_HZ / (32.0 * 201.0);
        let zc = zero_cross_hz(&s);
        assert!((zc - expect).abs() / expect < 0.002, "triangle {zc} vs {expect}");
    }

    #[test]
    fn noise_periods_and_lfsr_lengths() {
        let mut n = Noise { period: NOISE_PERIOD[3], ..Default::default() };
        let mut shifts = 0i32;
        let mut last = n.lfsr;
        for _ in 0..32 * 1000 {
            n.clock_timer();
            if n.lfsr != last {
                shifts += 1;
                last = n.lfsr;
            }
        }
        assert!((shifts - 1000).abs() <= 1, "shifts {shifts}");
        for (mode, want) in [(false, 32767usize), (true, 93)] {
            let mut n = Noise { mode, period: 4, ..Default::default() };
            let mut seen = 0;
            loop {
                for _ in 0..4 {
                    n.clock_timer();
                }
                seen += 1;
                if n.lfsr == 1 {
                    break;
                }
            }
            assert_eq!(seen, want, "mode {mode}");
        }
    }

    #[test]
    fn length_counter_silences_after_table_count() {
        let mut apu = Apu::default();
        // Length index 0 -> 10 half frames; 4-step mode has 2 half frames per 29830 cycles.
        for (a, v) in [(0x4015, 1), (0x4000, 0x9F), (0x4002, 100), (0x4003, 0x00)] {
            apu.write(a, v);
        }
        let mut silent_at = None;
        for c in 0..29830u64 * 8 {
            apu.step(&none);
            if apu.pulse[0].length == 0 {
                silent_at = Some(c + 1);
                break;
            }
        }
        assert_eq!(silent_at, Some(29830 * 4 + 29829));
        assert!(run_levels(&mut apu, 5000, |l| l.pulse1).iter().all(|&v| v == 0));
        // Halt keeps it sounding; $4015 clear zeroes it at once.
        let mut apu = Apu::default();
        for (a, v) in [(0x4015, 1), (0x4000, 0xBF), (0x4002, 100), (0x4003, 0x00)] {
            apu.write(a, v);
        }
        run_levels(&mut apu, 29830 * 8, |l| l.pulse1);
        assert_eq!(apu.pulse[0].length, 10);
        apu.write(0x4015, 0);
        assert_eq!(apu.pulse[0].length, 0);
        // Writes while disabled do not load the counter.
        apu.write(0x4003, 0x08);
        assert_eq!(apu.pulse[0].length, 0);
    }

    #[test]
    fn sweep_mute_rules_and_pulse1_negate_difference() {
        let mut p = Pulse { ones_complement: true, length: 1, ..Default::default() };
        p.env.write(0x3F);
        p.period = 7;
        assert!(p.muted(), "period below 8 mutes");
        p.period = 0x600;
        p.sweep_shift = 1;
        assert!(p.muted(), "target above $7FF mutes even with sweep disabled");
        p.sweep_negate = true;
        assert!(!p.muted());
        p.period = 0x100;
        assert_eq!(p.target(), 0x7F, "pulse 1 ones' complement");
        let mut q = Pulse { period: 0x100, sweep_shift: 1, sweep_negate: true, ..Default::default() };
        assert_eq!(q.target(), 0x80, "pulse 2 twos' complement");
        // Sweep updates the period on half frames when enabled.
        q.sweep_enabled = true;
        q.clock_sweep();
        assert_eq!(q.period, 0x80);
        // MMC5 pulses ignore both mute rules.
        let m = Pulse { mmc5: true, period: 3, length: 1, ..Default::default() };
        assert!(!m.muted());
    }

    #[test]
    fn envelope_decays_once_per_quarter_frame() {
        let mut apu = Apu::default();
        for (a, v) in [(0x4015, 1), (0x4000, 0x80), (0x4002, 100), (0x4003, 0x08)] {
            apu.write(a, v);
        }
        let mut seen = Vec::new();
        for _ in 0..17 * 7457 {
            apu.step(&none);
            let d = apu.pulse[0].env.decay;
            if seen.last() != Some(&d) {
                seen.push(d);
            }
        }
        let want: Vec<u8> = std::iter::once(0).chain((0..=15).rev()).collect();
        assert_eq!(seen, want);
    }

    #[test]
    fn five_step_write_clocks_immediately_and_has_no_fourth_step() {
        let mut apu = Apu::default();
        for (a, v) in [(0x4015, 1), (0x4000, 0x80), (0x4003, 0x08)] {
            apu.write(a, v);
        }
        apu.write(0x4017, 0x80);
        for _ in 0..4 {
            apu.step(&none);
        }
        assert_eq!(apu.pulse[0].env.decay, 15, "start flag consumed by the immediate clock");
        assert_eq!(apu.pulse[0].length, LENGTH_TABLE[1] - 1);
        // In 5-step mode the next half frames land at 14913 and 37281.
        let before = apu.pulse[0].length;
        for _ in 0..30_000 {
            apu.step(&none);
        }
        assert_eq!(apu.pulse[0].length, before - 1);
    }

    #[test]
    fn dmc_plays_sample_bytes_at_table_rate() {
        let mut apu = Apu::default();
        let mem = |_a: u16| 0xFFu8;
        for (a, v) in [(0x4010, 0x0F), (0x4011, 0), (0x4012, 0), (0x4013, 1), (0x4015, 0x10)] {
            apu.write(a, v);
        }
        let mut changes = Vec::new();
        let mut last = 0;
        for c in 0..54 * 40 {
            apu.step(&mem);
            if apu.dmc.level != last {
                last = apu.dmc.level;
                changes.push(c);
            }
        }
        // Eight silent bits, then 32 bits of $FF each raise the level by 2.
        assert_eq!(apu.dmc.level, 32 * 2);
        assert!(changes.windows(2).all(|w| w[1] - w[0] == 54));
        // Direct $4011 load, then the rest of the $FF sample saturates at 127.
        apu.write(0x4011, 125);
        for _ in 0..54 * 300 {
            apu.step(&mem);
        }
        assert_eq!(apu.dmc.level, 127, "level saturates and holds after the sample ends");
    }

    #[test]
    fn mixer_matches_reference_points() {
        let one = |p1| Levels { pulse1: p1, ..Default::default() };
        assert_eq!(mix(Levels::default()), 0.0);
        assert!((mix(one(15)) - 95.88 / (8128.0 / 15.0 + 100.0)).abs() < 1e-12);
        let full = Levels { pulse1: 15, pulse2: 15, triangle: 15, noise: 15, dmc: 127, ..Default::default() };
        assert!((mix(full) - 1.0).abs() < 0.02, "full scale {}", mix(full));
    }

    #[test]
    fn mmc5_pulse_plays_with_inverted_polarity() {
        let ev = vec![(0, 0x5015, 1), (0, 0x5000, 0xBF), (0, 0x5002, 253), (0, 0x5003, 0)];
        let s = render(&ev, 400_000, 1_789_773, &none);
        let expect = CPU_HZ / (16.0 * 254.0);
        assert!((zero_cross_hz(&s) - expect).abs() / expect < 0.001);
        let mut apu = Apu::default();
        for &(_, a, v) in &ev {
            apu.write(a, v);
        }
        let lv = run_levels(&mut apu, 20000, |l| l.mmc5_pulse1);
        assert!(lv.contains(&15));
        assert!(mix(Levels { mmc5_pulse1: 15, ..Default::default() }) < 0.0);
    }

    #[test]
    fn wav_round_trip() {
        let pcm: Vec<i16> = (0..100).map(|i| (i * 300 - 15000) as i16).collect();
        let b = wav_bytes(&pcm, SAMPLE_RATE);
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize, b.len() - 8);
        assert_eq!(b.len(), 44 + 200);
        let (rate, s) = read_wav(&b).unwrap();
        assert_eq!(rate, SAMPLE_RATE);
        assert_eq!(s.len(), 100);
        assert_eq!((s[3] * 32768.0).round() as i16, pcm[3]);
    }

    #[test]
    fn silence_renders_silence_and_band_limit_holds() {
        // The idle triangle sequencer sits at 15 from power-on, a DC step the high-passes remove.
        let s = render(&[], 0, 200_000, &none);
        assert!(s[s.len() / 2..].iter().all(|&x| x.abs() < 1e-6), "idle output did not settle");
        // A 27.96 kHz pulse (period 3 is muted on the 2A03, so use MMC5) must alias down
        // strongly attenuated.
        let ev = vec![(0, 0x5015, 1), (0, 0x5000, 0xBF), (0, 0x5002, 3), (0, 0x5003, 0)];
        let s = render(&ev, 400_000, 1_789_773, &none);
        let rms = (s.iter().map(|x| x * x).sum::<f64>() / s.len() as f64).sqrt();
        let audible = render(&pulse_events(2, 253), 400_000, 1_789_773, &none);
        let rms_a = (audible.iter().map(|x| x * x).sum::<f64>() / audible.len() as f64).sqrt();
        assert!(rms < rms_a * 0.01, "ultrasonic leak {rms} vs {rms_a}");
    }
}

#[cfg(test)]
mod emulator_stream_tests {
    use crate::nes_emu::{RunConfig, run_nes_image};

    /// A 32 KiB SXROM image whose reset code writes $4017, $4015 and a pulse note, then
    /// rewrites $4000 in a loop forever.
    fn rom() -> Vec<u8> {
        let mut prg = vec![0xEAu8; 32768];
        let code = [
            0xA9, 0x40, 0x8D, 0x17, 0x40, // LDA #$40, STA $4017
            0xA9, 0x01, 0x8D, 0x15, 0x40, // LDA #$01, STA $4015
            0xA9, 0xBF, 0x8D, 0x00, 0x40, // LDA #$BF, STA $4000
            0xA9, 0xFD, 0x8D, 0x02, 0x40, // LDA #$FD, STA $4002
            0xA9, 0x00, 0x8D, 0x03, 0x40, // LDA #$00, STA $4003
            0xA2, 0x00, // loop: LDX #0
            0xE8, 0xD0, 0xFD, // inner: INX, BNE inner
            0x8D, 0x00, 0x40, // STA $4000
            0x4C, 0x19, 0x80, // JMP loop
        ];
        prg[..code.len()].copy_from_slice(&code);
        prg[0x7FFC] = 0x00;
        prg[0x7FFD] = 0x80;
        let mut rom = b"NES\x1a\x02\x00\x10\x08".to_vec();
        rom.resize(16, 0);
        rom.extend(prg);
        rom
    }

    #[test]
    fn timed_stream_matches_frame_stream_and_adds_4017() {
        let r = run_nes_image(&rom(), RunConfig { max_frames: 6, record_apu: true, ..Default::default() }).unwrap();
        let without_4017: Vec<_> = r.apu_timed.iter().filter(|e| e.1 != 0x4017).map(|&(_, a, v)| (a, v)).collect();
        let framed: Vec<_> = r.apu_writes.iter().map(|&(_, a, v)| (a, v)).collect();
        assert_eq!(without_4017, framed);
        assert_eq!(r.apu_timed[0].1, 0x4017);
        assert!(r.apu_timed.len() > 20);
        assert!(r.apu_timed.windows(2).all(|w| w[0].0 < w[1].0), "cycles strictly increase");
        let timed: Vec<_> = r.apu_timed.iter().filter(|e| e.1 != 0x4017).collect();
        for (t, f) in timed.iter().zip(&r.apu_writes) {
            let frame = r.frame_starts.iter().filter(|&&s| s <= t.0).count();
            assert_eq!(f.0 as usize, frame, "frame stamp agrees with cycle stamp");
        }
        assert_eq!(r.cpu_hi.len(), 32768);
        assert_eq!(r.cpu_hi[0], 0xA9);
        // Recording is opt-in: the default run carries neither stream.
        let quiet = run_nes_image(&rom(), RunConfig { max_frames: 2, ..Default::default() }).unwrap();
        assert!(quiet.apu_timed.is_empty() && quiet.cpu_hi.is_empty());
    }
}
