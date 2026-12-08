/*
 * ricohlm Headless Cycle-Accurate NES 2.0 Verification Harness (Tooling Only)
 *
 * Executes compiled ricohlm_sxrom.nes (Mapper 1, SXROM) and ricohlm_mmc5.nes
 * (Mapper 5, EWROM) directly on a cycle-accurate Ricoh 2A03 6502 core (no BCD),
 * authentic MMC1 SXROM (including A18 mirroring on $C000-$FFFF) and MMC5 EWROM
 * (including $5205/$5206 8x8 multiplier, $5102/$5103 RAM protect, $5C00-$5FFF ExRAM),
 * NTSC PPU VBlank/NMI timing (29,781 cycles/frame + 513-cycle OAM DMA stall).
 *
 * Captures T1 per-layer residual dumps ($6F00-$6F7F on writes 1..5 to $004F)
 * and T2 emitted token IDs, running CRC-16, saturation counts, and exact CPU
 * cycles per token (on write $80 to $004F).
 *
 * Build:
 *   Linux/macOS: gcc -O3 -std=c99 test/emu/nes_harness.c -o build/nes_harness
 *   Windows:     cl /O2 /Fe:build\nes_harness.exe test\emu\nes_harness.c
 */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define NTSC_CLOCK_HZ   1789773.0
#define CYCLES_PER_FRAME 29781ULL
#define VBLANK_START     27508ULL

typedef struct {
    /* 6502 registers */
    uint8_t  A, X, Y, SP, P;
    uint16_t PC;
    uint64_t cycles;

    /* Console RAM */
    uint8_t  ram[2048];
    uint8_t  oam[256];

    /* Cartridge memory */
    uint8_t *prg_rom;
    uint32_t prg_size;
    uint8_t  prg_ram[32768]; /* 32 KiB battery-backed PRG-RAM */
    uint8_t  exram[1024];    /* MMC5 1 KiB ExRAM ($5C00-$5FFF) */

    /* Mapper state */
    int      mapper;
    /* MMC1 SXROM */
    uint8_t  mmc1_sr;
    uint8_t  mmc1_ctrl;
    uint8_t  mmc1_chr0;
    uint8_t  mmc1_chr1;
    uint8_t  mmc1_prg;
    /* MMC5 EWROM */
    uint8_t  mmc5_prg_mode;
    uint8_t  mmc5_ram_pro1;
    uint8_t  mmc5_ram_pro2;
    uint8_t  mmc5_exram_mode;
    uint8_t  mmc5_ram_bank;
    uint8_t  mmc5_prg_8000;
    uint8_t  mmc5_prg_c000;
    uint8_t  mmc5_mul_a;
    uint8_t  mmc5_mul_b;

    /* PPU minimal timing state */
    uint8_t  ppuctrl;
    uint8_t  ppumask;
    uint8_t  ppustatus;
    uint8_t  ppu_latch;
    uint64_t frame_cycle;
    int      nmi_pending;
    int      vblank_fired;

    /* Verification harness telemetry */
    int      target_preset;
    int      max_gen_tokens;
    int      emitted_tokens;
    int      done;
    int      preset_injected;
    uint64_t prev_token_cycles;
    FILE    *t1_dump;
} NesState;

/* Status flag bits */
#define F_C 0x01
#define F_Z 0x02
#define F_I 0x04
#define F_D 0x08
#define F_B 0x10
#define F_U 0x20
#define F_V 0x40
#define F_N 0x80

static inline void set_zn(NesState *s, uint8_t v) {
    s->P = (uint8_t)((s->P & ~(F_Z | F_N)) | (v == 0 ? F_Z : 0) | (v & F_N));
}

static uint32_t sxrom_prg_addr(const NesState *s, uint16_t addr) {
    uint32_t outer = (s->mmc1_chr0 & 0x10) ? 16U : 0U; /* PRG A18 on ALL PRG reads! */
    uint32_t mode = (s->mmc1_ctrl >> 2) & 0x03;
    uint32_t bank16 = 0;
    if (mode == 3) {
        if (addr < 0xC000) bank16 = outer + (s->mmc1_prg & 0x0F);
        else               bank16 = outer + 15U;
    } else if (mode == 2) {
        if (addr < 0xC000) bank16 = outer + 0U;
        else               bank16 = outer + (s->mmc1_prg & 0x0F);
    } else {
        uint32_t b32 = (s->mmc1_prg & 0x0E);
        bank16 = outer + b32 + ((addr >= 0xC000) ? 1U : 0U);
    }
    return ((bank16 * 16384U) + (addr & 0x3FFFU)) % s->prg_size;
}

static uint32_t mmc5_prg_addr(const NesState *s, uint16_t addr) {
    /* PRG mode 1: $8000-$BFFF = 16K via $5115, $C000-$FFFF = 16K via $5117 */
    uint8_t reg = (addr < 0xC000) ? s->mmc5_prg_8000 : s->mmc5_prg_c000;
    uint32_t bank16 = (reg & 0x7E) >> 1;
    return ((bank16 * 16384U) + (addr & 0x3FFFU)) % s->prg_size;
}

static uint8_t cpu_read(NesState *s, uint16_t addr) {
    if (addr < 0x2000) {
        return s->ram[addr & 0x07FF];
    }
    if (addr < 0x4000) {
        uint16_t r = addr & 0x07;
        if (r == 2) {
            uint8_t v = s->ppustatus;
            s->ppustatus &= (uint8_t)~0x80;
            s->ppu_latch = 0;
            return v;
        }
        return 0;
    }
    if (addr < 0x4020) {
        return 0; /* APU / Controller */
    }
    if (s->mapper == 5) {
        if (addr == 0x5205) {
            uint16_t prod = (uint16_t)s->mmc5_mul_a * (uint16_t)s->mmc5_mul_b;
            return (uint8_t)(prod & 0xFF);
        }
        if (addr == 0x5206) {
            uint16_t prod = (uint16_t)s->mmc5_mul_a * (uint16_t)s->mmc5_mul_b;
            return (uint8_t)((prod >> 8) & 0xFF);
        }
        if (addr >= 0x5C00 && addr < 0x6000) {
            return s->exram[addr - 0x5C00];
        }
    }
    if (addr >= 0x6000 && addr < 0x8000) {
        uint32_t rbank = (s->mapper == 1) ? ((s->mmc1_chr0 >> 2) & 0x03U)
                                          : (s->mmc5_ram_bank & 0x03U);
        return s->prg_ram[(rbank * 8192U) + (addr - 0x6000U)];
    }
    if (addr >= 0x8000) {
        uint32_t off = (s->mapper == 1) ? sxrom_prg_addr(s, addr) : mmc5_prg_addr(s, addr);
        return s->prg_rom[off];
    }
    return 0;
}

static void on_diag_signal(NesState *s, uint8_t sig) {
    if (sig >= 1 && sig <= 5) {
        /* T1 Layer Dump: 128 bytes at PRG-RAM Bank 0 $6F00-$6F7F */
        if (s->t1_dump) {
            uint8_t hdr[2] = { s->ram[0x42], sig }; /* pos, layer(1..5) */
            fwrite(hdr, 1, 2, s->t1_dump);
            fwrite(&s->prg_ram[0x0F00], 1, 128, s->t1_dump);
        }
    } else if (sig == 0x80) {
        /* T2 Emitted Token */
        uint16_t tok = (uint16_t)s->ram[0x4E] | ((uint16_t)s->ram[0x50] << 8);
        uint16_t crc = (uint16_t)s->ram[0x35] | ((uint16_t)s->ram[0x36] << 8);
        uint16_t sat = (uint16_t)s->ram[0x39] | ((uint16_t)s->ram[0x3A] << 8);
        uint16_t osat = (uint16_t)s->ram[0x3B] | ((uint16_t)s->ram[0x3C] << 8);
        uint8_t pos = s->ram[0x42];
        uint64_t dt = s->cycles - s->prev_token_cycles;
        s->prev_token_cycles = s->cycles;
        s->emitted_tokens++;
        printf("TOK pos=%u id=%u crc=0x%04X sat=%u osat=%u cycles=%llu sec=%.3f selftest=%u\n",
               (unsigned)pos, (unsigned)tok, (unsigned)crc, (unsigned)sat, (unsigned)osat,
               (unsigned long long)dt, (double)dt / NTSC_CLOCK_HZ, (unsigned)s->ram[0x51]);
        fflush(stdout);
        if (s->max_gen_tokens > 0 && s->emitted_tokens >= s->max_gen_tokens) {
            s->done = 1;
        }
    } else if (sig == 0xFF) {
        s->done = 1;
    }
}

static void cpu_write(NesState *s, uint16_t addr, uint8_t val) {
    if (addr < 0x2000) {
        uint16_t zp = addr & 0x07FF;
        s->ram[zp] = val;
        if (zp == 0x004F) {
            on_diag_signal(s, val);
        } else if (zp == 0x004B && val == 1 && !s->preset_injected && s->target_preset >= 0) {
            /* Inject target preset cleanly at start_story entry */
            s->ram[0x91] = (uint8_t)s->target_preset;
            s->preset_injected = 1;
            s->prev_token_cycles = s->cycles;
        }
        return;
    }
    if (addr < 0x4000) {
        uint16_t r = addr & 0x07;
        if (r == 0) s->ppuctrl = val;
        else if (r == 1) s->ppumask = val;
        return;
    }
    if (addr == 0x4014) {
        /* Authentic 513-cycle OAM DMA stall */
        s->cycles += 513;
        s->frame_cycle += 513;
        return;
    }
    if (addr < 0x4020) {
        return;
    }
    if (s->mapper == 5) {
        switch (addr) {
            case 0x5100: s->mmc5_prg_mode = val & 0x03; return;
            case 0x5102: s->mmc5_ram_pro1 = val & 0x03; return;
            case 0x5103: s->mmc5_ram_pro2 = val & 0x03; return;
            case 0x5104: s->mmc5_exram_mode = val & 0x03; return;
            case 0x5113: s->mmc5_ram_bank = val & 0x07; return;
            case 0x5115: s->mmc5_prg_8000 = val; return;
            case 0x5117: s->mmc5_prg_c000 = val; return;
            case 0x5205: s->mmc5_mul_a = val; return;
            case 0x5206: s->mmc5_mul_b = val; return;
            default: break;
        }
        if (addr >= 0x5C00 && addr < 0x6000) {
            if (s->mmc5_exram_mode == 2) {
                s->exram[addr - 0x5C00] = val;
            }
            return;
        }
    }
    if (addr >= 0x6000 && addr < 0x8000) {
        if (s->mapper == 5 && (s->mmc5_ram_pro1 != 0x02 || s->mmc5_ram_pro2 != 0x01)) {
            return; /* Hardware-honest MMC5 write protect enforcement */
        }
        uint32_t rbank = (s->mapper == 1) ? ((s->mmc1_chr0 >> 2) & 0x03U)
                                          : (s->mmc5_ram_bank & 0x03U);
        s->prg_ram[(rbank * 8192U) + (addr - 0x6000U)] = val;
        return;
    }
    if (addr >= 0x8000 && s->mapper == 1) {
        /* MMC1 5-write serial shift register */
        if (val & 0x80) {
            s->mmc1_sr = 0x10;
            s->mmc1_ctrl |= 0x0C;
        } else {
            int complete = (s->mmc1_sr & 0x01) != 0;
            s->mmc1_sr = (uint8_t)((s->mmc1_sr >> 1) | ((val & 0x01) << 4));
            if (complete) {
                uint8_t regval = s->mmc1_sr & 0x1F;
                if (addr < 0xA000)      s->mmc1_ctrl = regval;
                else if (addr < 0xC000) s->mmc1_chr0 = regval;
                else if (addr < 0xE000) s->mmc1_chr1 = regval;
                else                    s->mmc1_prg  = regval;
                s->mmc1_sr = 0x10;
            }
        }
    }
}

static inline uint16_t read16(NesState *s, uint16_t addr) {
    return (uint16_t)cpu_read(s, addr) | ((uint16_t)cpu_read(s, (uint16_t)(addr + 1)) << 8);
}

static inline uint16_t read16_zp(NesState *s, uint8_t zp) {
    return (uint16_t)s->ram[zp] | ((uint16_t)s->ram[(uint8_t)(zp + 1)] << 8);
}

static inline void push(NesState *s, uint8_t v) {
    s->ram[0x0100 + s->SP--] = v;
}

static inline uint8_t pop(NesState *s) {
    return s->ram[0x0100 + (++s->SP)];
}

static inline void do_adc(NesState *s, uint8_t v) {
    /* Ricoh 2A03 has NO decimal mode */
    uint16_t sum = (uint16_t)s->A + (uint16_t)v + (uint16_t)(s->P & F_C);
    uint8_t res = (uint8_t)sum;
    uint8_t ov = (~(s->A ^ v) & (s->A ^ res) & 0x80) ? F_V : 0;
    s->P = (uint8_t)((s->P & ~(F_C | F_V)) | (sum > 0xFF ? F_C : 0) | ov);
    s->A = res;
    set_zn(s, s->A);
}

static inline void do_cmp(NesState *s, uint8_t reg, uint8_t v) {
    uint16_t diff = (uint16_t)reg - (uint16_t)v;
    s->P = (uint8_t)((s->P & ~F_C) | (reg >= v ? F_C : 0));
    set_zn(s, (uint8_t)diff);
}

static inline uint32_t do_branch(NesState *s, int cond) {
    int8_t rel = (int8_t)cpu_read(s, s->PC++);
    if (!cond) return 2;
    uint16_t old_pc = s->PC;
    s->PC = (uint16_t)(s->PC + rel);
    return ((old_pc & 0xFF00) != (s->PC & 0xFF00)) ? 4 : 3;
}

/* Addressing mode helpers */
static inline uint16_t am_zp(NesState *s)   { return cpu_read(s, s->PC++); }
static inline uint16_t am_zpx(NesState *s)  { return (uint8_t)(cpu_read(s, s->PC++) + s->X); }
static inline uint16_t am_zpy(NesState *s)  { return (uint8_t)(cpu_read(s, s->PC++) + s->Y); }
static inline uint16_t am_abs(NesState *s)  { uint16_t a = read16(s, s->PC); s->PC += 2; return a; }
static inline uint16_t am_abx(NesState *s, int *px) {
    uint16_t base = read16(s, s->PC); s->PC += 2;
    uint16_t eff = (uint16_t)(base + s->X);
    if (px) *px = ((base & 0xFF00) != (eff & 0xFF00));
    return eff;
}
static inline uint16_t am_aby(NesState *s, int *px) {
    uint16_t base = read16(s, s->PC); s->PC += 2;
    uint16_t eff = (uint16_t)(base + s->Y);
    if (px) *px = ((base & 0xFF00) != (eff & 0xFF00));
    return eff;
}
static inline uint16_t am_izx(NesState *s) {
    uint8_t zp = (uint8_t)(cpu_read(s, s->PC++) + s->X);
    return read16_zp(s, zp);
}
static inline uint16_t am_izy(NesState *s, int *px) {
    uint8_t zp = cpu_read(s, s->PC++);
    uint16_t base = read16_zp(s, zp);
    uint16_t eff = (uint16_t)(base + s->Y);
    if (px) *px = ((base & 0xFF00) != (eff & 0xFF00));
    return eff;
}

static void step_cpu(NesState *s) {
    if (s->nmi_pending) {
        s->nmi_pending = 0;
        push(s, (uint8_t)(s->PC >> 8));
        push(s, (uint8_t)(s->PC & 0xFF));
        push(s, (uint8_t)((s->P & ~F_B) | F_U));
        s->P |= F_I;
        s->PC = read16(s, 0xFFFA);
        s->cycles += 7;
        s->frame_cycle += 7;
        return;
    }

    uint8_t op = cpu_read(s, s->PC++);
    uint32_t cyc = 2;
    int px = 0;
    uint16_t addr = 0;
    uint8_t v = 0;

    switch (op) {
        /* LDA */
        case 0xA9: s->A = cpu_read(s, s->PC++); set_zn(s, s->A); cyc = 2; break;
        case 0xA5: s->A = cpu_read(s, am_zp(s)); set_zn(s, s->A); cyc = 3; break;
        case 0xB5: s->A = cpu_read(s, am_zpx(s)); set_zn(s, s->A); cyc = 4; break;
        case 0xAD: s->A = cpu_read(s, am_abs(s)); set_zn(s, s->A); cyc = 4; break;
        case 0xBD: s->A = cpu_read(s, am_abx(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0xB9: s->A = cpu_read(s, am_aby(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0xA1: s->A = cpu_read(s, am_izx(s)); set_zn(s, s->A); cyc = 6; break;
        case 0xB1: s->A = cpu_read(s, am_izy(s, &px)); set_zn(s, s->A); cyc = 5 + px; break;

        /* LDX */
        case 0xA2: s->X = cpu_read(s, s->PC++); set_zn(s, s->X); cyc = 2; break;
        case 0xA6: s->X = cpu_read(s, am_zp(s)); set_zn(s, s->X); cyc = 3; break;
        case 0xB6: s->X = cpu_read(s, am_zpy(s)); set_zn(s, s->X); cyc = 4; break;
        case 0xAE: s->X = cpu_read(s, am_abs(s)); set_zn(s, s->X); cyc = 4; break;
        case 0xBE: s->X = cpu_read(s, am_aby(s, &px)); set_zn(s, s->X); cyc = 4 + px; break;

        /* LDY */
        case 0xA0: s->Y = cpu_read(s, s->PC++); set_zn(s, s->Y); cyc = 2; break;
        case 0xA4: s->Y = cpu_read(s, am_zp(s)); set_zn(s, s->Y); cyc = 3; break;
        case 0xB4: s->Y = cpu_read(s, am_zpx(s)); set_zn(s, s->Y); cyc = 4; break;
        case 0xAC: s->Y = cpu_read(s, am_abs(s)); set_zn(s, s->Y); cyc = 4; break;
        case 0xBC: s->Y = cpu_read(s, am_abx(s, &px)); set_zn(s, s->Y); cyc = 4 + px; break;

        /* STA / STX / STY */
        case 0x85: cpu_write(s, am_zp(s), s->A); cyc = 3; break;
        case 0x95: cpu_write(s, am_zpx(s), s->A); cyc = 4; break;
        case 0x8D: cpu_write(s, am_abs(s), s->A); cyc = 4; break;
        case 0x9D: cpu_write(s, am_abx(s, NULL), s->A); cyc = 5; break;
        case 0x99: cpu_write(s, am_aby(s, NULL), s->A); cyc = 5; break;
        case 0x81: cpu_write(s, am_izx(s), s->A); cyc = 6; break;
        case 0x91: cpu_write(s, am_izy(s, NULL), s->A); cyc = 6; break;

        case 0x86: cpu_write(s, am_zp(s), s->X); cyc = 3; break;
        case 0x96: cpu_write(s, am_zpy(s), s->X); cyc = 4; break;
        case 0x8E: cpu_write(s, am_abs(s), s->X); cyc = 4; break;

        case 0x84: cpu_write(s, am_zp(s), s->Y); cyc = 3; break;
        case 0x94: cpu_write(s, am_zpx(s), s->Y); cyc = 4; break;
        case 0x8C: cpu_write(s, am_abs(s), s->Y); cyc = 4; break;

        /* Transfers */
        case 0xAA: s->X = s->A; set_zn(s, s->X); cyc = 2; break;
        case 0x8A: s->A = s->X; set_zn(s, s->A); cyc = 2; break;
        case 0xA8: s->Y = s->A; set_zn(s, s->Y); cyc = 2; break;
        case 0x98: s->A = s->Y; set_zn(s, s->A); cyc = 2; break;
        case 0xBA: s->X = s->SP; set_zn(s, s->X); cyc = 2; break;
        case 0x9A: s->SP = s->X; cyc = 2; break;

        /* Stack */
        case 0x48: push(s, s->A); cyc = 3; break;
        case 0x68: s->A = pop(s); set_zn(s, s->A); cyc = 4; break;
        case 0x08: push(s, (uint8_t)(s->P | F_B | F_U)); cyc = 3; break;
        case 0x28: s->P = (uint8_t)((pop(s) & ~F_B) | F_U); cyc = 4; break;

        /* Logic: AND, ORA, EOR, BIT */
        case 0x29: s->A &= cpu_read(s, s->PC++); set_zn(s, s->A); cyc = 2; break;
        case 0x25: s->A &= cpu_read(s, am_zp(s)); set_zn(s, s->A); cyc = 3; break;
        case 0x35: s->A &= cpu_read(s, am_zpx(s)); set_zn(s, s->A); cyc = 4; break;
        case 0x2D: s->A &= cpu_read(s, am_abs(s)); set_zn(s, s->A); cyc = 4; break;
        case 0x3D: s->A &= cpu_read(s, am_abx(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0x39: s->A &= cpu_read(s, am_aby(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0x21: s->A &= cpu_read(s, am_izx(s)); set_zn(s, s->A); cyc = 6; break;
        case 0x31: s->A &= cpu_read(s, am_izy(s, &px)); set_zn(s, s->A); cyc = 5 + px; break;

        case 0x09: s->A |= cpu_read(s, s->PC++); set_zn(s, s->A); cyc = 2; break;
        case 0x05: s->A |= cpu_read(s, am_zp(s)); set_zn(s, s->A); cyc = 3; break;
        case 0x15: s->A |= cpu_read(s, am_zpx(s)); set_zn(s, s->A); cyc = 4; break;
        case 0x0D: s->A |= cpu_read(s, am_abs(s)); set_zn(s, s->A); cyc = 4; break;
        case 0x1D: s->A |= cpu_read(s, am_abx(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0x19: s->A |= cpu_read(s, am_aby(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0x01: s->A |= cpu_read(s, am_izx(s)); set_zn(s, s->A); cyc = 6; break;
        case 0x11: s->A |= cpu_read(s, am_izy(s, &px)); set_zn(s, s->A); cyc = 5 + px; break;

        case 0x49: s->A ^= cpu_read(s, s->PC++); set_zn(s, s->A); cyc = 2; break;
        case 0x45: s->A ^= cpu_read(s, am_zp(s)); set_zn(s, s->A); cyc = 3; break;
        case 0x55: s->A ^= cpu_read(s, am_zpx(s)); set_zn(s, s->A); cyc = 4; break;
        case 0x4D: s->A ^= cpu_read(s, am_abs(s)); set_zn(s, s->A); cyc = 4; break;
        case 0x5D: s->A ^= cpu_read(s, am_abx(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0x59: s->A ^= cpu_read(s, am_aby(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0x41: s->A ^= cpu_read(s, am_izx(s)); set_zn(s, s->A); cyc = 6; break;
        case 0x51: s->A ^= cpu_read(s, am_izy(s, &px)); set_zn(s, s->A); cyc = 5 + px; break;

        case 0x24: v = cpu_read(s, am_zp(s)); s->P = (uint8_t)((s->P & ~(F_Z|F_V|F_N)) | ((s->A & v)==0 ? F_Z : 0) | (v & (F_V|F_N))); cyc = 3; break;
        case 0x2C: v = cpu_read(s, am_abs(s)); s->P = (uint8_t)((s->P & ~(F_Z|F_V|F_N)) | ((s->A & v)==0 ? F_Z : 0) | (v & (F_V|F_N))); cyc = 4; break;

        /* ADC */
        case 0x69: do_adc(s, cpu_read(s, s->PC++)); cyc = 2; break;
        case 0x65: do_adc(s, cpu_read(s, am_zp(s))); cyc = 3; break;
        case 0x75: do_adc(s, cpu_read(s, am_zpx(s))); cyc = 4; break;
        case 0x6D: do_adc(s, cpu_read(s, am_abs(s))); cyc = 4; break;
        case 0x7D: do_adc(s, cpu_read(s, am_abx(s, &px))); cyc = 4 + px; break;
        case 0x79: do_adc(s, cpu_read(s, am_aby(s, &px))); cyc = 4 + px; break;
        case 0x61: do_adc(s, cpu_read(s, am_izx(s))); cyc = 6; break;
        case 0x71: do_adc(s, cpu_read(s, am_izy(s, &px))); cyc = 5 + px; break;

        /* SBC */
        case 0xE9: do_adc(s, (uint8_t)~cpu_read(s, s->PC++)); cyc = 2; break;
        case 0xE5: do_adc(s, (uint8_t)~cpu_read(s, am_zp(s))); cyc = 3; break;
        case 0xF5: do_adc(s, (uint8_t)~cpu_read(s, am_zpx(s))); cyc = 4; break;
        case 0xED: do_adc(s, (uint8_t)~cpu_read(s, am_abs(s))); cyc = 4; break;
        case 0xFD: do_adc(s, (uint8_t)~cpu_read(s, am_abx(s, &px))); cyc = 4 + px; break;
        case 0xF9: do_adc(s, (uint8_t)~cpu_read(s, am_aby(s, &px))); cyc = 4 + px; break;
        case 0xE1: do_adc(s, (uint8_t)~cpu_read(s, am_izx(s))); cyc = 6; break;
        case 0xF1: do_adc(s, (uint8_t)~cpu_read(s, am_izy(s, &px))); cyc = 5 + px; break;

        /* CMP / CPX / CPY */
        case 0xC9: do_cmp(s, s->A, cpu_read(s, s->PC++)); cyc = 2; break;
        case 0xC5: do_cmp(s, s->A, cpu_read(s, am_zp(s))); cyc = 3; break;
        case 0xD5: do_cmp(s, s->A, cpu_read(s, am_zpx(s))); cyc = 4; break;
        case 0xCD: do_cmp(s, s->A, cpu_read(s, am_abs(s))); cyc = 4; break;
        case 0xDD: do_cmp(s, s->A, cpu_read(s, am_abx(s, &px))); cyc = 4 + px; break;
        case 0xD9: do_cmp(s, s->A, cpu_read(s, am_aby(s, &px))); cyc = 4 + px; break;
        case 0xC1: do_cmp(s, s->A, cpu_read(s, am_izx(s))); cyc = 6; break;
        case 0xD1: do_cmp(s, s->A, cpu_read(s, am_izy(s, &px))); cyc = 5 + px; break;

        case 0xE0: do_cmp(s, s->X, cpu_read(s, s->PC++)); cyc = 2; break;
        case 0xE4: do_cmp(s, s->X, cpu_read(s, am_zp(s))); cyc = 3; break;
        case 0xEC: do_cmp(s, s->X, cpu_read(s, am_abs(s))); cyc = 4; break;

        case 0xC0: do_cmp(s, s->Y, cpu_read(s, s->PC++)); cyc = 2; break;
        case 0xC4: do_cmp(s, s->Y, cpu_read(s, am_zp(s))); cyc = 3; break;
        case 0xCC: do_cmp(s, s->Y, cpu_read(s, am_abs(s))); cyc = 4; break;

        /* INC / DEC / INX / DEX / INY / DEY */
        case 0xE6: addr = am_zp(s); v = (uint8_t)(cpu_read(s, addr) + 1); cpu_write(s, addr, v); set_zn(s, v); cyc = 5; break;
        case 0xF6: addr = am_zpx(s); v = (uint8_t)(cpu_read(s, addr) + 1); cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break;
        case 0xEE: addr = am_abs(s); v = (uint8_t)(cpu_read(s, addr) + 1); cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break;
        case 0xFE: addr = am_abx(s, NULL); v = (uint8_t)(cpu_read(s, addr) + 1); cpu_write(s, addr, v); set_zn(s, v); cyc = 7; break;

        case 0xC6: addr = am_zp(s); v = (uint8_t)(cpu_read(s, addr) - 1); cpu_write(s, addr, v); set_zn(s, v); cyc = 5; break;
        case 0xD6: addr = am_zpx(s); v = (uint8_t)(cpu_read(s, addr) - 1); cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break;
        case 0xCE: addr = am_abs(s); v = (uint8_t)(cpu_read(s, addr) - 1); cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break;
        case 0xDE: addr = am_abx(s, NULL); v = (uint8_t)(cpu_read(s, addr) - 1); cpu_write(s, addr, v); set_zn(s, v); cyc = 7; break;

        case 0xE8: s->X++; set_zn(s, s->X); cyc = 2; break;
        case 0xCA: s->X--; set_zn(s, s->X); cyc = 2; break;
        case 0xC8: s->Y++; set_zn(s, s->Y); cyc = 2; break;
        case 0x88: s->Y--; set_zn(s, s->Y); cyc = 2; break;

        /* Shifts & Rotates: ASL, LSR, ROL, ROR */
        case 0x0A: s->P = (uint8_t)((s->P & ~F_C) | ((s->A >> 7) & 1)); s->A <<= 1; set_zn(s, s->A); cyc = 2; break;
        case 0x06: addr = am_zp(s); v = cpu_read(s, addr); s->P = (uint8_t)((s->P & ~F_C) | (v >> 7)); v <<= 1; cpu_write(s, addr, v); set_zn(s, v); cyc = 5; break;
        case 0x16: addr = am_zpx(s); v = cpu_read(s, addr); s->P = (uint8_t)((s->P & ~F_C) | (v >> 7)); v <<= 1; cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break;
        case 0x0E: addr = am_abs(s); v = cpu_read(s, addr); s->P = (uint8_t)((s->P & ~F_C) | (v >> 7)); v <<= 1; cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break;
        case 0x1E: addr = am_abx(s, NULL); v = cpu_read(s, addr); s->P = (uint8_t)((s->P & ~F_C) | (v >> 7)); v <<= 1; cpu_write(s, addr, v); set_zn(s, v); cyc = 7; break;

        case 0x4A: s->P = (uint8_t)((s->P & ~F_C) | (s->A & 1)); s->A >>= 1; set_zn(s, s->A); cyc = 2; break;
        case 0x46: addr = am_zp(s); v = cpu_read(s, addr); s->P = (uint8_t)((s->P & ~F_C) | (v & 1)); v >>= 1; cpu_write(s, addr, v); set_zn(s, v); cyc = 5; break;
        case 0x56: addr = am_zpx(s); v = cpu_read(s, addr); s->P = (uint8_t)((s->P & ~F_C) | (v & 1)); v >>= 1; cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break;
        case 0x4E: addr = am_abs(s); v = cpu_read(s, addr); s->P = (uint8_t)((s->P & ~F_C) | (v & 1)); v >>= 1; cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break;
        case 0x5E: addr = am_abx(s, NULL); v = cpu_read(s, addr); s->P = (uint8_t)((s->P & ~F_C) | (v & 1)); v >>= 1; cpu_write(s, addr, v); set_zn(s, v); cyc = 7; break;

        case 0x2A: { uint8_t c = s->P & F_C; s->P = (uint8_t)((s->P & ~F_C) | (s->A >> 7)); s->A = (uint8_t)((s->A << 1) | c); set_zn(s, s->A); cyc = 2; break; }
        case 0x26: { addr = am_zp(s); v = cpu_read(s, addr); uint8_t c = s->P & F_C; s->P = (uint8_t)((s->P & ~F_C) | (v >> 7)); v = (uint8_t)((v << 1) | c); cpu_write(s, addr, v); set_zn(s, v); cyc = 5; break; }
        case 0x36: { addr = am_zpx(s); v = cpu_read(s, addr); uint8_t c = s->P & F_C; s->P = (uint8_t)((s->P & ~F_C) | (v >> 7)); v = (uint8_t)((v << 1) | c); cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break; }
        case 0x2E: { addr = am_abs(s); v = cpu_read(s, addr); uint8_t c = s->P & F_C; s->P = (uint8_t)((s->P & ~F_C) | (v >> 7)); v = (uint8_t)((v << 1) | c); cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break; }
        case 0x3E: { addr = am_abx(s, NULL); v = cpu_read(s, addr); uint8_t c = s->P & F_C; s->P = (uint8_t)((s->P & ~F_C) | (v >> 7)); v = (uint8_t)((v << 1) | c); cpu_write(s, addr, v); set_zn(s, v); cyc = 7; break; }

        case 0x6A: { uint8_t c = (s->P & F_C) << 7; s->P = (uint8_t)((s->P & ~F_C) | (s->A & 1)); s->A = (uint8_t)((s->A >> 1) | c); set_zn(s, s->A); cyc = 2; break; }
        case 0x66: { addr = am_zp(s); v = cpu_read(s, addr); uint8_t c = (s->P & F_C) << 7; s->P = (uint8_t)((s->P & ~F_C) | (v & 1)); v = (uint8_t)((v >> 1) | c); cpu_write(s, addr, v); set_zn(s, v); cyc = 5; break; }
        case 0x76: { addr = am_zpx(s); v = cpu_read(s, addr); uint8_t c = (s->P & F_C) << 7; s->P = (uint8_t)((s->P & ~F_C) | (v & 1)); v = (uint8_t)((v >> 1) | c); cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break; }
        case 0x6E: { addr = am_abs(s); v = cpu_read(s, addr); uint8_t c = (s->P & F_C) << 7; s->P = (uint8_t)((s->P & ~F_C) | (v & 1)); v = (uint8_t)((v >> 1) | c); cpu_write(s, addr, v); set_zn(s, v); cyc = 6; break; }
        case 0x7E: { addr = am_abx(s, NULL); v = cpu_read(s, addr); uint8_t c = (s->P & F_C) << 7; s->P = (uint8_t)((s->P & ~F_C) | (v & 1)); v = (uint8_t)((v >> 1) | c); cpu_write(s, addr, v); set_zn(s, v); cyc = 7; break; }

        /* Branches */
        case 0x10: cyc = do_branch(s, (s->P & F_N) == 0); break;
        case 0x30: cyc = do_branch(s, (s->P & F_N) != 0); break;
        case 0x50: cyc = do_branch(s, (s->P & F_V) == 0); break;
        case 0x70: cyc = do_branch(s, (s->P & F_V) != 0); break;
        case 0x90: cyc = do_branch(s, (s->P & F_C) == 0); break;
        case 0xB0: cyc = do_branch(s, (s->P & F_C) != 0); break;
        case 0xD0: cyc = do_branch(s, (s->P & F_Z) == 0); break;
        case 0xF0: cyc = do_branch(s, (s->P & F_Z) != 0); break;

        /* Jumps & Calls */
        case 0x4C: s->PC = am_abs(s); cyc = 3; break;
        case 0x6C: {
            uint16_t ptr = am_abs(s);
            uint8_t lo = cpu_read(s, ptr);
            uint8_t hi = cpu_read(s, (uint16_t)((ptr & 0xFF00) | ((ptr + 1) & 0x00FF)));
            s->PC = (uint16_t)lo | ((uint16_t)hi << 8);
            cyc = 5;
            break;
        }
        case 0x20: {
            uint16_t tgt = am_abs(s);
            uint16_t ret = (uint16_t)(s->PC - 1);
            push(s, (uint8_t)(ret >> 8));
            push(s, (uint8_t)(ret & 0xFF));
            s->PC = tgt;
            cyc = 6;
            break;
        }
        case 0x60: {
            uint8_t lo = pop(s);
            uint8_t hi = pop(s);
            s->PC = (uint16_t)(((uint16_t)lo | ((uint16_t)hi << 8)) + 1);
            cyc = 6;
            break;
        }
        case 0x40: {
            s->P = (uint8_t)((pop(s) & ~F_B) | F_U);
            uint8_t lo = pop(s);
            uint8_t hi = pop(s);
            s->PC = (uint16_t)lo | ((uint16_t)hi << 8);
            cyc = 6;
            break;
        }

        /* Flags & Control */
        case 0x18: s->P &= (uint8_t)~F_C; cyc = 2; break;
        case 0x38: s->P |= F_C; cyc = 2; break;
        case 0x58: s->P &= (uint8_t)~F_I; cyc = 2; break;
        case 0x78: s->P |= F_I; cyc = 2; break;
        case 0xB8: s->P &= (uint8_t)~F_V; cyc = 2; break;
        case 0xD8: s->P &= (uint8_t)~F_D; cyc = 2; break;
        case 0xF8: s->P |= F_D; cyc = 2; break;
        case 0xEA: cyc = 2; break; /* NOP */
        case 0x00: /* BRK */
            s->PC++;
            push(s, (uint8_t)(s->PC >> 8));
            push(s, (uint8_t)(s->PC & 0xFF));
            push(s, (uint8_t)(s->P | F_B | F_U));
            s->P |= F_I;
            s->PC = read16(s, 0xFFFE);
            cyc = 7;
            break;

        default:
            fprintf(stderr, "FATAL: Illegal/unhandled opcode $%02X at PC=$%04X\n",
                    op, (unsigned)(s->PC - 1));
            exit(2);
    }

    s->cycles += cyc;
    s->frame_cycle += cyc;
    if (!s->vblank_fired && s->frame_cycle >= VBLANK_START) {
        s->vblank_fired = 1;
        s->ppustatus |= 0x80;
        if (s->ppuctrl & 0x80) {
            s->nmi_pending = 1;
        }
    }
    if (s->frame_cycle >= CYCLES_PER_FRAME) {
        s->frame_cycle -= CYCLES_PER_FRAME;
        s->vblank_fired = 0;
        s->ppustatus &= (uint8_t)~0x80;
    }
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: nes_harness <rom.nes> [--preset N] [--max-tokens N] [--dump-t1 file]\n");
        return 1;
    }
    const char *rom_path = argv[1];
    int preset = 0;
    int max_tokens = 12;
    const char *t1_path = NULL;
    uint64_t cycle_limit = 4000000000ULL;

    for (int i = 2; i < argc; i++) {
        if (strcmp(argv[i], "--preset") == 0 && i + 1 < argc) preset = atoi(argv[++i]);
        else if (strcmp(argv[i], "--max-tokens") == 0 && i + 1 < argc) max_tokens = atoi(argv[++i]);
        else if (strcmp(argv[i], "--dump-t1") == 0 && i + 1 < argc) t1_path = argv[++i];
        else if (strcmp(argv[i], "--max-cycles") == 0 && i + 1 < argc) cycle_limit = strtoull(argv[++i], NULL, 10);
    }

    FILE *f = fopen(rom_path, "rb");
    if (!f) { perror("open rom"); return 1; }
    uint8_t hdr[16];
    if (fread(hdr, 1, 16, f) != 16 || memcmp(hdr, "NES\x1a", 4) != 0) {
        fprintf(stderr, "Invalid NES header\n");
        fclose(f);
        return 1;
    }
    uint32_t prg_banks = hdr[4] | ((uint32_t)(hdr[9] & 0x0F) << 8);
    int mapper = ((hdr[6] >> 4) & 0x0F) | (hdr[7] & 0xF0);
    if (mapper != 1 && mapper != 5) {
        fprintf(stderr, "Unsupported mapper %d\n", mapper);
        fclose(f);
        return 1;
    }
    if (prg_banks == 0 || prg_banks > 256) {
        fprintf(stderr, "Invalid PRG bank count %u\n", prg_banks);
        fclose(f);
        return 1;
    }
    if (preset < 0 || preset >= 5) {
        fprintf(stderr, "Invalid preset %d (must be 0..4)\n", preset);
        fclose(f);
        return 1;
    }

    NesState s;
    memset(&s, 0, sizeof(s));
    s.mapper = mapper;
    s.prg_size = prg_banks * 16384U;
    s.prg_rom = (uint8_t *)malloc(s.prg_size);
    if (!s.prg_rom || fread(s.prg_rom, 1, s.prg_size, f) != s.prg_size) {
        fprintf(stderr, "Failed to read PRG-ROM\n");
        fclose(f);
        return 1;
    }
    fclose(f);

    if (t1_path) {
        s.t1_dump = fopen(t1_path, "wb");
        if (!s.t1_dump) { perror("open t1 dump"); return 1; }
    }

    /* Power-on state matching real hardware */
    s.mmc1_sr = 0x10;
    s.mmc1_ctrl = 0x0C;
    s.mmc5_prg_mode = 1;
    s.mmc5_prg_c000 = 0xFF;
    s.mmc5_prg_8000 = 0x80;
    s.SP = 0xFD;
    s.P = F_I | F_U;
    s.PC = read16(&s, 0xFFFC);
    s.target_preset = preset;
    s.max_gen_tokens = max_tokens;

    while (!s.done && s.cycles < cycle_limit) {
        step_cpu(&s);
    }

    if (s.t1_dump) fclose(s.t1_dump);
    free(s.prg_rom);

    if (!s.done) {
        fprintf(stderr, "TIMEOUT after %llu cycles (emitted %d tokens)\n",
                (unsigned long long)s.cycles, s.emitted_tokens);
        return 3;
    }
    printf("SUMMARY mapper=%d preset=%d emitted=%d total_cycles=%llu selftest=%u\n",
           s.mapper, preset, s.emitted_tokens, (unsigned long long)s.cycles, (unsigned)s.ram[0x51]);
    return 0;
}
