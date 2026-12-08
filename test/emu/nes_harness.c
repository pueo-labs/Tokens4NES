/*
 * ricohlm Headless Cycle-Accurate NES 2.0 Verification Harness (Tooling Only)
 *
 * Authentic hardware fidelity:
 * - Ricoh 2A03 6502 core (no BCD) with cycle-accurate timing + 513-cycle OAM DMA.
 * - MMC1 SXROM (5-write serial SR, PRG A18 mirrored on $C000-$FFFF, 32 KiB PRG-RAM).
 * - MMC5 EWROM (real power-on PRG Mode 3 $5100=$03 / $5117=$FF matching MesenCE 2.2.1,
 *   full PRG modes 0..3, $5102/$5103 RAM protect, $5C00-$5FFF ExRAM, $5205/$5206 mul).
 * - PPU VRAM (8 KiB CHR-RAM/ROM, 2 KiB nametables w/ H-mirror, 32 B palette, OAM),
 *   NTSC VBlank/NMI timing (29,781 cyc/frame, VBlank at 27,508), and exact NMI cycle
 *   high-water measurement (against 2,273-cycle NTSC VBlank budget).
 * - Real NES Controller 1 ($4016 strobe + 8-bit shift register) scripted by frame.
 * - Optional 256x240 RGB24 PPM framebuffer capture, SRAM power-cycle persistence,
 *   T1 per-layer dump, and fail-closed expected (pos, id, crc) tuple enforcement.
 */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define NTSC_CLOCK_HZ    1789773.0
#define CYCLES_PER_FRAME 29781ULL
#define VBLANK_START     27508ULL
#define MAX_EVENTS       256
#define MAX_EXPECT       256

typedef struct {
    uint32_t frame;
    uint8_t  mask;
} PadEvent;

typedef struct {
    uint32_t frame;
    char     path[256];
    int      done;
} CapEvent;

typedef struct {
    int      pos;
    int      id;
    uint16_t crc;
} ExpectTuple;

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
    uint8_t  chr_mem[8192];  /* 8 KiB CHR-RAM (SXROM) or CHR-ROM (EWROM) */
    int      chr_is_rom;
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
    uint8_t  mmc5_prg_reg[4]; /* $5114, $5115, $5116, $5117 */
    uint8_t  mmc5_mul_a;
    uint8_t  mmc5_mul_b;

    /* PPU state & VRAM */
    uint8_t  ppuctrl;
    uint8_t  ppumask;
    uint8_t  ppustatus;
    uint8_t  oamaddr;
    uint8_t  ppu_latch;
    uint16_t ppu_addr;
    uint8_t  ppu_buf;
    uint8_t  nametable[2048]; /* 2 KiB internal CIRAM (H-mirror: $2000/$2400 -> 0..1023, $2800/$2C00 -> 1024..2047) */
    uint8_t  palette[32];
    uint64_t frame_cycle;
    uint32_t frame_count;
    int      nmi_pending;
    int      vblank_fired;

    /* NMI cycle budget profiler */
    int      in_nmi;
    uint64_t nmi_start_cyc;
    uint64_t max_nmi_cyc;
    uint32_t nmi_count;

    /* Controller 1 ($4016) */
    uint8_t  pad_state;
    uint8_t  pad_shift;
    uint8_t  pad_strobe;
    PadEvent pad_events[MAX_EVENTS];
    int      pad_event_cnt;

    /* Framebuffer captures */
    CapEvent cap_events[32];
    int      cap_event_cnt;

    /* Harness control & fail-closed verification */
    int      target_preset;  /* -1 = no RAM injection (pure controller flow!) */
    int      max_gen_tokens;
    int      emitted_tokens;
    int      done;
    int      failed;
    int      preset_injected;
    uint64_t prev_token_cycles;
    uint32_t max_frames;
    FILE    *t1_dump;

    ExpectTuple expects[MAX_EXPECT];
    int         expect_cnt;
    int         expect_idx;
} NesState;

#define F_C 0x01
#define F_Z 0x02
#define F_I 0x04
#define F_D 0x08
#define F_B 0x10
#define F_U 0x20
#define F_V 0x40
#define F_N 0x80

/* Authentic 2C02 NTSC palette RGB table (standard nesdev values) */
static const uint8_t NES_PAL_RGB[64][3] = {
    { 84, 84, 84},{  0, 30,116},{  8, 16,144},{ 48,  0,136},
    { 68,  0,100},{ 92,  0, 48},{ 84,  4,  0},{ 60, 24,  0},
    { 32, 42,  0},{  8, 58,  0},{  0, 64,  0},{  0, 60,  0},
    {  0, 50, 60},{  0,  0,  0},{  0,  0,  0},{  0,  0,  0},
    {152,150,152},{  8, 76,196},{ 48, 50,236},{ 92, 30,228},
    {136, 20,176},{160, 20,100},{152, 34, 32},{120, 60,  0},
    { 84, 90,  0},{ 40,114,  0},{  8,124,  0},{  0,118, 40},
    {  0,102,120},{  0,  0,  0},{  0,  0,  0},{  0,  0,  0},
    {236,238,236},{ 76,154,236},{120,124,236},{176, 98,236},
    {228, 84,236},{236, 88,180},{236,106,100},{212,136, 32},
    {160,170,  0},{116,196,  0},{ 76,208, 32},{ 56,204,108},
    { 56,180,204},{ 60, 60, 60},{  0,  0,  0},{  0,  0,  0},
    {236,238,236},{168,204,236},{188,188,236},{212,178,236},
    {236,174,236},{236,174,212},{236,180,176},{228,196,144},
    {204,210,120},{180,222,120},{168,226,144},{152,226,180},
    {160,214,228},{160,162,160},{  0,  0,  0},{  0,  0,  0},
};

static inline void set_zn(NesState *s, uint8_t v) {
    s->P = (uint8_t)((s->P & ~(F_Z | F_N)) | (v == 0 ? F_Z : 0) | (v & F_N));
}

static uint16_t nt_mirror_offset(uint16_t addr) {
    /* Horizontal mirroring: $2000/$2400 -> 0..1023, $2800/$2C00 -> 1024..2047 */
    uint16_t a = addr & 0x0FFF;
    if (a < 0x0800) return a & 0x03FF;
    return 0x0400 | (a & 0x03FF);
}

static uint8_t ppu_vram_read(const NesState *s, uint16_t addr) {
    addr &= 0x3FFF;
    if (addr < 0x2000) return s->chr_mem[addr];
    if (addr < 0x3F00) return s->nametable[nt_mirror_offset(addr)];
    uint8_t pidx = (uint8_t)(addr & 0x1F);
    if ((pidx & 0x13) == 0x10) pidx &= 0x0F;
    return s->palette[pidx];
}

static void ppu_vram_write(NesState *s, uint16_t addr, uint8_t val) {
    addr &= 0x3FFF;
    if (addr < 0x2000) {
        if (!s->chr_is_rom) s->chr_mem[addr] = val;
        return;
    }
    if (addr < 0x3F00) {
        s->nametable[nt_mirror_offset(addr)] = val;
        return;
    }
    uint8_t pidx = (uint8_t)(addr & 0x1F);
    if ((pidx & 0x13) == 0x10) pidx &= 0x0F;
    s->palette[pidx] = val & 0x3F;
}

static void render_ppm(const NesState *s, const char *path) {
    uint8_t *fb = (uint8_t *)calloc(256 * 240 * 3, 1);
    if (!fb) return;

    uint16_t nt_base = (s->ppuctrl & 0x02) ? 0x0400 : 0x0000; /* H-mirror NT0 vs NT2 */
    uint16_t bg_chr_base = (s->ppuctrl & 0x10) ? 0x1000 : 0x0000;
    uint16_t sp_chr_base = (s->ppuctrl & 0x08) ? 0x1000 : 0x0000;
    uint8_t bg_pal_idx = s->palette[0] & 0x3F;

    /* Fill universal backdrop */
    for (int i = 0; i < 256 * 240; i++) {
        fb[i * 3 + 0] = NES_PAL_RGB[bg_pal_idx][0];
        fb[i * 3 + 1] = NES_PAL_RGB[bg_pal_idx][1];
        fb[i * 3 + 2] = NES_PAL_RGB[bg_pal_idx][2];
    }

    /* Render 32x30 background tiles */
    if (s->ppumask & 0x08) {
        for (int ty = 0; ty < 30; ty++) {
            for (int tx = 0; tx < 32; tx++) {
                uint8_t tile = s->nametable[nt_base + ty * 32 + tx];
                uint8_t attr = s->nametable[nt_base + 960 + (ty / 4) * 8 + (tx / 4)];
                int shift = ((ty & 2) ? 4 : 0) + ((tx & 2) ? 2 : 0);
                uint8_t pal = (attr >> shift) & 0x03;
                uint16_t chr_off = bg_chr_base + (uint16_t)tile * 16U;
                for (int py = 0; py < 8; py++) {
                    uint8_t p0 = s->chr_mem[(chr_off + py) & 0x1FFF];
                    uint8_t p1 = s->chr_mem[(chr_off + py + 8) & 0x1FFF];
                    for (int px = 0; px < 8; px++) {
                        int bit = 7 - px;
                        uint8_t ci = ((p0 >> bit) & 1) | (((p1 >> bit) & 1) << 1);
                        if (ci == 0) continue;
                        uint8_t c = s->palette[pal * 4 + ci] & 0x3F;
                        int off = ((ty * 8 + py) * 256 + (tx * 8 + px)) * 3;
                        fb[off + 0] = NES_PAL_RGB[c][0];
                        fb[off + 1] = NES_PAL_RGB[c][1];
                        fb[off + 2] = NES_PAL_RGB[c][2];
                    }
                }
            }
        }
    }

    /* Render 8x8 OAM sprites */
    if (s->ppumask & 0x10) {
        for (int sp = 63; sp >= 0; sp--) {
            uint8_t sy = s->oam[sp * 4 + 0];
            if (sy >= 239) continue;
            uint8_t tile = s->oam[sp * 4 + 1];
            uint8_t attr = s->oam[sp * 4 + 2];
            uint8_t sx = s->oam[sp * 4 + 3];
            uint8_t pal = attr & 0x03;
            uint16_t chr_off = sp_chr_base + (uint16_t)tile * 16U;
            for (int py = 0; py < 8; py++) {
                int y = (int)sy + 1 + py;
                if (y < 0 || y >= 240) continue;
                uint8_t p0 = s->chr_mem[(chr_off + py) & 0x1FFF];
                uint8_t p1 = s->chr_mem[(chr_off + py + 8) & 0x1FFF];
                for (int px = 0; px < 8; px++) {
                    int x = (int)sx + px;
                    if (x < 0 || x >= 256) continue;
                    int bit = 7 - px;
                    uint8_t ci = ((p0 >> bit) & 1) | (((p1 >> bit) & 1) << 1);
                    if (ci == 0) continue;
                    uint8_t c = s->palette[16 + pal * 4 + ci] & 0x3F;
                    int off = (y * 256 + x) * 3;
                    fb[off + 0] = NES_PAL_RGB[c][0];
                    fb[off + 1] = NES_PAL_RGB[c][1];
                    fb[off + 2] = NES_PAL_RGB[c][2];
                }
            }
        }
    }

    FILE *f = fopen(path, "wb");
    if (f) {
        fprintf(f, "P6\n256 240\n255\n");
        fwrite(fb, 1, 256 * 240 * 3, f);
        fclose(f);
        printf("CAPTURE frame=%u file=%s nt=%u pal0=0x%02X,0x%02X,0x%02X,0x%02X\n",
               s->frame_count, path, (unsigned)((s->ppuctrl & 0x02) ? 2 : 0),
               s->palette[0], s->palette[1], s->palette[2], s->palette[3]);
    }
    free(fb);
}

static uint32_t sxrom_prg_addr(const NesState *s, uint16_t addr) {
    uint32_t outer = (s->mmc1_chr0 & 0x10) ? 16U : 0U;
    uint32_t mode = (s->mmc1_ctrl >> 2) & 0x03;
    uint32_t bank16 = 0;
    if (mode == 3) {
        bank16 = (addr < 0xC000) ? (outer + (s->mmc1_prg & 0x0F)) : (outer + 15U);
    } else if (mode == 2) {
        bank16 = (addr < 0xC000) ? outer : (outer + (s->mmc1_prg & 0x0F));
    } else {
        uint32_t b32 = (s->mmc1_prg & 0x0E);
        bank16 = outer + b32 + ((addr >= 0xC000) ? 1U : 0U);
    }
    return ((bank16 * 16384U) + (addr & 0x3FFFU)) % s->prg_size;
}

/* Authentic MMC5 Modes 0..3 matching MesenCE 2.2.1 MMC5.h */
static uint8_t mmc5_read_8000(const NesState *s, uint16_t addr) {
    uint8_t reg = 0;
    uint32_t page8k = 0;
    int is_ram = 0;
    uint8_t mode = s->mmc5_prg_mode;

    if (mode == 0) {
        reg = s->mmc5_prg_reg[3]; /* $5117 */
        page8k = (uint32_t)(reg & 0x7C) + ((addr - 0x8000U) >> 13);
    } else if (mode == 1) {
        if (addr < 0xC000) {
            reg = s->mmc5_prg_reg[1]; /* $5115 */
            is_ram = ((reg & 0x80) == 0);
            page8k = (uint32_t)(reg & 0x7E) + ((addr - 0x8000U) >> 13);
        } else {
            reg = s->mmc5_prg_reg[3]; /* $5117 */
            page8k = (uint32_t)(reg & 0x7E) + ((addr - 0xC000U) >> 13);
        }
    } else if (mode == 2) {
        if (addr < 0xC000) {
            reg = s->mmc5_prg_reg[1]; /* $5115 */
            is_ram = ((reg & 0x80) == 0);
            page8k = (uint32_t)(reg & 0x7E) + ((addr - 0x8000U) >> 13);
        } else if (addr < 0xE000) {
            reg = s->mmc5_prg_reg[2]; /* $5116 */
            is_ram = ((reg & 0x80) == 0);
            page8k = (uint32_t)(reg & 0x7F);
        } else {
            reg = s->mmc5_prg_reg[3]; /* $5117 */
            page8k = (uint32_t)(reg & 0x7F);
        }
    } else {
        /* Mode 3 (hardware power-on default!): four 8 KiB banks via $5114..$5117 */
        int slot = (addr - 0x8000U) >> 13;
        reg = s->mmc5_prg_reg[slot];
        is_ram = (slot < 3) && ((reg & 0x80) == 0);
        page8k = (uint32_t)(reg & 0x7F);
    }

    if (is_ram) {
        uint32_t rbank = page8k & 0x07U;
        if (rbank >= 4) return 0; /* open bus on 32 KiB EWROM */
        return s->prg_ram[(rbank * 8192U) + (addr & 0x1FFFU)];
    }
    return s->prg_rom[((page8k * 8192U) + (addr & 0x1FFFU)) % s->prg_size];
}

static uint8_t cpu_read(NesState *s, uint16_t addr) {
    if (addr < 0x2000) return s->ram[addr & 0x07FF];
    if (addr < 0x4000) {
        uint16_t r = addr & 0x07;
        if (r == 2) {
            uint8_t v = s->ppustatus;
            s->ppustatus &= (uint8_t)~0x80;
            s->ppu_latch = 0;
            return v;
        }
        if (r == 7) {
            uint16_t a = s->ppu_addr & 0x3FFF;
            uint8_t ret;
            if (a >= 0x3F00) {
                ret = ppu_vram_read(s, a);
                s->ppu_buf = ppu_vram_read(s, a - 0x1000);
            } else {
                ret = s->ppu_buf;
                s->ppu_buf = ppu_vram_read(s, a);
            }
            s->ppu_addr = (uint16_t)((s->ppu_addr + ((s->ppuctrl & 0x04) ? 32 : 1)) & 0x3FFF);
            return ret;
        }
        return 0;
    }
    if (addr == 0x4016) {
        if (s->pad_strobe) return (s->pad_state & 0x80) ? 1 : 0;
        uint8_t bit = (s->pad_shift & 0x80) ? 1 : 0;
        s->pad_shift = (uint8_t)((s->pad_shift << 1) | 1);
        return bit;
    }
    if (addr < 0x4020) return 0;
    if (s->mapper == 5) {
        if (addr == 0x5205) return (uint8_t)(((uint16_t)s->mmc5_mul_a * (uint16_t)s->mmc5_mul_b) & 0xFF);
        if (addr == 0x5206) return (uint8_t)(((uint16_t)s->mmc5_mul_a * (uint16_t)s->mmc5_mul_b) >> 8);
        if (addr >= 0x5C00 && addr < 0x6000) return s->exram[addr - 0x5C00];
    }
    if (addr >= 0x6000 && addr < 0x8000) {
        uint32_t rbank = (s->mapper == 1) ? ((s->mmc1_chr0 >> 2) & 0x03U)
                                          : (s->mmc5_ram_bank & 0x07U);
        if (rbank >= 4) return 0;
        return s->prg_ram[(rbank * 8192U) + (addr - 0x6000U)];
    }
    if (addr >= 0x8000) {
        if (s->mapper == 1) return s->prg_rom[sxrom_prg_addr(s, addr)];
        return mmc5_read_8000(s, addr);
    }
    return 0;
}

static void on_diag_signal(NesState *s, uint8_t sig) {
    if (sig >= 1 && sig <= 5) {
        if (s->t1_dump) {
            uint8_t hdr[2] = { s->ram[0x42], sig };
            fwrite(hdr, 1, 2, s->t1_dump);
            fwrite(&s->prg_ram[0x0F00], 1, 128, s->t1_dump);
        }
    } else if (sig == 0x80) {
        uint16_t tok = (uint16_t)s->ram[0x4E] | ((uint16_t)s->ram[0x50] << 8);
        uint16_t crc = (uint16_t)s->ram[0x35] | ((uint16_t)s->ram[0x36] << 8);
        uint16_t sat = (uint16_t)s->ram[0x39] | ((uint16_t)s->ram[0x3A] << 8);
        uint16_t osat = (uint16_t)s->ram[0x3B] | ((uint16_t)s->ram[0x3C] << 8);
        uint8_t pos = s->ram[0x42];
        uint64_t dt = s->cycles - s->prev_token_cycles;
        s->prev_token_cycles = s->cycles;
        s->emitted_tokens++;
        printf("TOK pos=%u id=%u crc=0x%04X sat=%u osat=%u cycles=%llu sec=%.3f frame=%u selftest=%u\n",
               (unsigned)pos, (unsigned)tok, (unsigned)crc, (unsigned)sat, (unsigned)osat,
               (unsigned long long)dt, (double)dt / NTSC_CLOCK_HZ,
               (unsigned)s->frame_count, (unsigned)s->ram[0x51]);
        fflush(stdout);

        if (s->expect_cnt > 0) {
            if (s->ram[0x51] != 1) {
                fprintf(stderr, "FAIL: cold-boot selftest=%u != 1\n", (unsigned)s->ram[0x51]);
                s->failed = 1; s->done = 1; return;
            }
            if (sat != 0) {
                fprintf(stderr, "FAIL: non-zero residual saturation (%u)\n", (unsigned)sat);
                s->failed = 1; s->done = 1; return;
            }
            if (s->expect_idx >= s->expect_cnt) {
                fprintf(stderr, "FAIL: unexpected extra token #%d\n", s->expect_idx + 1);
                s->failed = 1; s->done = 1; return;
            }
            ExpectTuple e = s->expects[s->expect_idx++];
            if (pos != e.pos || tok != e.id || crc != e.crc) {
                fprintf(stderr, "FAIL: tuple mismatch at row %d: got (pos=%u id=%u crc=0x%04X) != exp (pos=%d id=%d crc=0x%04X)\n",
                        s->expect_idx, (unsigned)pos, (unsigned)tok, (unsigned)crc,
                        e.pos, e.id, (unsigned)e.crc);
                s->failed = 1; s->done = 1; return;
            }
            if (s->expect_idx == s->expect_cnt && s->max_gen_tokens <= 0 && s->max_frames == 0) {
                s->done = 1;
            }
        }
        if (s->max_gen_tokens > 0 && s->emitted_tokens >= s->max_gen_tokens) {
            if (s->expect_cnt > 0 && s->expect_idx < s->expect_cnt) {
                fprintf(stderr, "FAIL: stopped after %d/%d expected tuples\n", s->expect_idx, s->expect_cnt);
                s->failed = 1;
            }
            s->done = 1;
        }
    } else if (sig == 0xFF) {
        if (s->expect_cnt > 0 && s->expect_idx < s->expect_cnt) {
            fprintf(stderr, "FAIL: premature end marker ($FF) after %d/%d expected tuples\n",
                    s->expect_idx, s->expect_cnt);
            s->failed = 1;
        }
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
        else if (r == 3) s->oamaddr = val;
        else if (r == 4) s->oam[s->oamaddr++] = val;
        else if (r == 5) { s->ppu_latch ^= 1; }
        else if (r == 6) {
            if (s->ppu_latch == 0) {
                s->ppu_addr = (uint16_t)((s->ppu_addr & 0x00FF) | (((uint16_t)(val & 0x3F)) << 8));
                s->ppu_latch = 1;
            } else {
                s->ppu_addr = (uint16_t)((s->ppu_addr & 0xFF00) | val);
                s->ppu_latch = 0;
            }
        } else if (r == 7) {
            ppu_vram_write(s, s->ppu_addr, val);
            s->ppu_addr = (uint16_t)((s->ppu_addr + ((s->ppuctrl & 0x04) ? 32 : 1)) & 0x3FFF);
        }
        return;
    }
    if (addr == 0x4014) {
        uint16_t base = (uint16_t)val << 8;
        for (int i = 0; i < 256; i++) {
            s->oam[(uint8_t)(s->oamaddr + i)] = cpu_read(s, (uint16_t)(base + i));
        }
        s->cycles += 513;
        s->frame_cycle += 513;
        return;
    }
    if (addr == 0x4016) {
        s->pad_strobe = val & 1;
        if (s->pad_strobe) s->pad_shift = s->pad_state;
        return;
    }
    if (addr < 0x4020) return;
    if (s->mapper == 5) {
        switch (addr) {
            case 0x5100: s->mmc5_prg_mode = val & 0x03; return;
            case 0x5102: s->mmc5_ram_pro1 = val & 0x03; return;
            case 0x5103: s->mmc5_ram_pro2 = val & 0x03; return;
            case 0x5104: s->mmc5_exram_mode = val & 0x03; return;
            case 0x5113: s->mmc5_ram_bank = val & 0x07; return;
            case 0x5114: s->mmc5_prg_reg[0] = val; return;
            case 0x5115: s->mmc5_prg_reg[1] = val; return;
            case 0x5116: s->mmc5_prg_reg[2] = val; return;
            case 0x5117: s->mmc5_prg_reg[3] = val; return;
            case 0x5205: s->mmc5_mul_a = val; return;
            case 0x5206: s->mmc5_mul_b = val; return;
            default: break;
        }
        if (addr >= 0x5C00 && addr < 0x6000) {
            if (s->mmc5_exram_mode == 2) s->exram[addr - 0x5C00] = val;
            return;
        }
    }
    if (addr >= 0x6000 && addr < 0x8000) {
        if (s->mapper == 5 && (s->mmc5_ram_pro1 != 0x02 || s->mmc5_ram_pro2 != 0x01)) return;
        uint32_t rbank = (s->mapper == 1) ? ((s->mmc1_chr0 >> 2) & 0x03U)
                                          : (s->mmc5_ram_bank & 0x07U);
        if (rbank >= 4) return;
        s->prg_ram[(rbank * 8192U) + (addr - 0x6000U)] = val;
        return;
    }
    if (addr >= 0x8000 && s->mapper == 1) {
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

static inline void push(NesState *s, uint8_t v) { s->ram[0x0100 + s->SP--] = v; }
static inline uint8_t pop(NesState *s) { return s->ram[0x0100 + (++s->SP)]; }

static inline void do_adc(NesState *s, uint8_t v) {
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

static void on_frame_boundary(NesState *s) {
    s->frame_count++;
    /* Apply any scripted pad state for this exact frame */
    for (int i = 0; i < s->pad_event_cnt; i++) {
        if (s->pad_events[i].frame == s->frame_count) {
            s->pad_state = s->pad_events[i].mask;
        }
    }
    /* Capture any requested framebuffer PNG/PPM */
    for (int i = 0; i < s->cap_event_cnt; i++) {
        if (!s->cap_events[i].done && s->cap_events[i].frame == s->frame_count) {
            render_ppm(s, s->cap_events[i].path);
            s->cap_events[i].done = 1;
        }
    }
    if (s->max_frames > 0 && s->frame_count >= s->max_frames) {
        if (s->expect_cnt > 0 && s->expect_idx < s->expect_cnt) {
            fprintf(stderr, "FAIL: frame timeout after %u frames (%d/%d expected tuples)\n",
                    s->frame_count, s->expect_idx, s->expect_cnt);
            s->failed = 1;
        }
        s->done = 1;
    }
}

static void step_cpu(NesState *s) {
    if (s->nmi_pending) {
        s->nmi_pending = 0;
        s->in_nmi = 1;
        s->nmi_start_cyc = s->cycles;
        s->nmi_count++;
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
        case 0xA9: s->A = cpu_read(s, s->PC++); set_zn(s, s->A); cyc = 2; break;
        case 0xA5: s->A = cpu_read(s, am_zp(s)); set_zn(s, s->A); cyc = 3; break;
        case 0xB5: s->A = cpu_read(s, am_zpx(s)); set_zn(s, s->A); cyc = 4; break;
        case 0xAD: s->A = cpu_read(s, am_abs(s)); set_zn(s, s->A); cyc = 4; break;
        case 0xBD: s->A = cpu_read(s, am_abx(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0xB9: s->A = cpu_read(s, am_aby(s, &px)); set_zn(s, s->A); cyc = 4 + px; break;
        case 0xA1: s->A = cpu_read(s, am_izx(s)); set_zn(s, s->A); cyc = 6; break;
        case 0xB1: s->A = cpu_read(s, am_izy(s, &px)); set_zn(s, s->A); cyc = 5 + px; break;

        case 0xA2: s->X = cpu_read(s, s->PC++); set_zn(s, s->X); cyc = 2; break;
        case 0xA6: s->X = cpu_read(s, am_zp(s)); set_zn(s, s->X); cyc = 3; break;
        case 0xB6: s->X = cpu_read(s, am_zpy(s)); set_zn(s, s->X); cyc = 4; break;
        case 0xAE: s->X = cpu_read(s, am_abs(s)); set_zn(s, s->X); cyc = 4; break;
        case 0xBE: s->X = cpu_read(s, am_aby(s, &px)); set_zn(s, s->X); cyc = 4 + px; break;

        case 0xA0: s->Y = cpu_read(s, s->PC++); set_zn(s, s->Y); cyc = 2; break;
        case 0xA4: s->Y = cpu_read(s, am_zp(s)); set_zn(s, s->Y); cyc = 3; break;
        case 0xB4: s->Y = cpu_read(s, am_zpx(s)); set_zn(s, s->Y); cyc = 4; break;
        case 0xAC: s->Y = cpu_read(s, am_abs(s)); set_zn(s, s->Y); cyc = 4; break;
        case 0xBC: s->Y = cpu_read(s, am_abx(s, &px)); set_zn(s, s->Y); cyc = 4 + px; break;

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

        case 0xAA: s->X = s->A; set_zn(s, s->X); cyc = 2; break;
        case 0x8A: s->A = s->X; set_zn(s, s->A); cyc = 2; break;
        case 0xA8: s->Y = s->A; set_zn(s, s->Y); cyc = 2; break;
        case 0x98: s->A = s->Y; set_zn(s, s->A); cyc = 2; break;
        case 0xBA: s->X = s->SP; set_zn(s, s->X); cyc = 2; break;
        case 0x9A: s->SP = s->X; cyc = 2; break;

        case 0x48: push(s, s->A); cyc = 3; break;
        case 0x68: s->A = pop(s); set_zn(s, s->A); cyc = 4; break;
        case 0x08: push(s, (uint8_t)(s->P | F_B | F_U)); cyc = 3; break;
        case 0x28: s->P = (uint8_t)((pop(s) & ~F_B) | F_U); cyc = 4; break;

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

        case 0x69: do_adc(s, cpu_read(s, s->PC++)); cyc = 2; break;
        case 0x65: do_adc(s, cpu_read(s, am_zp(s))); cyc = 3; break;
        case 0x75: do_adc(s, cpu_read(s, am_zpx(s))); cyc = 4; break;
        case 0x6D: do_adc(s, cpu_read(s, am_abs(s))); cyc = 4; break;
        case 0x7D: do_adc(s, cpu_read(s, am_abx(s, &px))); cyc = 4 + px; break;
        case 0x79: do_adc(s, cpu_read(s, am_aby(s, &px))); cyc = 4 + px; break;
        case 0x61: do_adc(s, cpu_read(s, am_izx(s))); cyc = 6; break;
        case 0x71: do_adc(s, cpu_read(s, am_izy(s, &px))); cyc = 5 + px; break;

        case 0xE9: do_adc(s, (uint8_t)~cpu_read(s, s->PC++)); cyc = 2; break;
        case 0xE5: do_adc(s, (uint8_t)~cpu_read(s, am_zp(s))); cyc = 3; break;
        case 0xF5: do_adc(s, (uint8_t)~cpu_read(s, am_zpx(s))); cyc = 4; break;
        case 0xED: do_adc(s, (uint8_t)~cpu_read(s, am_abs(s))); cyc = 4; break;
        case 0xFD: do_adc(s, (uint8_t)~cpu_read(s, am_abx(s, &px))); cyc = 4 + px; break;
        case 0xF9: do_adc(s, (uint8_t)~cpu_read(s, am_aby(s, &px))); cyc = 4 + px; break;
        case 0xE1: do_adc(s, (uint8_t)~cpu_read(s, am_izx(s))); cyc = 6; break;
        case 0xF1: do_adc(s, (uint8_t)~cpu_read(s, am_izy(s, &px))); cyc = 5 + px; break;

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

        case 0x10: cyc = do_branch(s, (s->P & F_N) == 0); break;
        case 0x30: cyc = do_branch(s, (s->P & F_N) != 0); break;
        case 0x50: cyc = do_branch(s, (s->P & F_V) == 0); break;
        case 0x70: cyc = do_branch(s, (s->P & F_V) != 0); break;
        case 0x90: cyc = do_branch(s, (s->P & F_C) == 0); break;
        case 0xB0: cyc = do_branch(s, (s->P & F_C) != 0); break;
        case 0xD0: cyc = do_branch(s, (s->P & F_Z) == 0); break;
        case 0xF0: cyc = do_branch(s, (s->P & F_Z) != 0); break;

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
            if (s->in_nmi) {
                uint64_t dur = (s->cycles + cyc) - s->nmi_start_cyc;
                if (dur > s->max_nmi_cyc) s->max_nmi_cyc = dur;
                s->in_nmi = 0;
            }
            break;
        }

        case 0x18: s->P &= (uint8_t)~F_C; cyc = 2; break;
        case 0x38: s->P |= F_C; cyc = 2; break;
        case 0x58: s->P &= (uint8_t)~F_I; cyc = 2; break;
        case 0x78: s->P |= F_I; cyc = 2; break;
        case 0xB8: s->P &= (uint8_t)~F_V; cyc = 2; break;
        case 0xD8: s->P &= (uint8_t)~F_D; cyc = 2; break;
        case 0xF8: s->P |= F_D; cyc = 2; break;
        case 0xEA: cyc = 2; break;
        case 0x00:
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
        if (s->ppuctrl & 0x80) s->nmi_pending = 1;
    }
    if (s->frame_cycle >= CYCLES_PER_FRAME) {
        s->frame_cycle -= CYCLES_PER_FRAME;
        s->vblank_fired = 0;
        s->ppustatus &= (uint8_t)~0x80;
        on_frame_boundary(s);
    }
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: nes_harness <rom.nes> [options]\n");
        return 1;
    }
    const char *rom_path = argv[1];
    int preset = 0;
    int max_tokens = 12;
    uint32_t max_frames = 0;
    const char *t1_path = NULL;
    const char *expect_path = NULL;
    const char *sram_in = NULL;
    const char *sram_out = NULL;
    uint64_t cycle_limit = 4000000000ULL;

    NesState s;
    memset(&s, 0, sizeof(s));

    for (int i = 2; i < argc; i++) {
        if (strcmp(argv[i], "--preset") == 0 && i + 1 < argc) preset = atoi(argv[++i]);
        else if (strcmp(argv[i], "--no-inject") == 0) preset = -1;
        else if (strcmp(argv[i], "--max-tokens") == 0 && i + 1 < argc) max_tokens = atoi(argv[++i]);
        else if (strcmp(argv[i], "--max-frames") == 0 && i + 1 < argc) max_frames = (uint32_t)strtoul(argv[++i], NULL, 10);
        else if (strcmp(argv[i], "--dump-t1") == 0 && i + 1 < argc) t1_path = argv[++i];
        else if (strcmp(argv[i], "--expect") == 0 && i + 1 < argc) expect_path = argv[++i];
        else if (strcmp(argv[i], "--sram-in") == 0 && i + 1 < argc) sram_in = argv[++i];
        else if (strcmp(argv[i], "--sram-out") == 0 && i + 1 < argc) sram_out = argv[++i];
        else if (strcmp(argv[i], "--max-cycles") == 0 && i + 1 < argc) cycle_limit = strtoull(argv[++i], NULL, 10);
        else if (strcmp(argv[i], "--pad") == 0 && i + 1 < argc) {
            /* Format: frame:0xMask */
            unsigned fr = 0, mk = 0;
            if (sscanf(argv[++i], "%u:%x", &fr, &mk) == 2 && s.pad_event_cnt < MAX_EVENTS) {
                s.pad_events[s.pad_event_cnt].frame = fr;
                s.pad_events[s.pad_event_cnt].mask = (uint8_t)mk;
                s.pad_event_cnt++;
            }
        } else if (strcmp(argv[i], "--capture") == 0 && i + 1 < argc) {
            /* Format: frame:path.ppm */
            const char *arg = argv[++i];
            const char *colon = strchr(arg, ':');
            if (colon && s.cap_event_cnt < 32) {
                s.cap_events[s.cap_event_cnt].frame = (uint32_t)strtoul(arg, NULL, 10);
                snprintf(s.cap_events[s.cap_event_cnt].path, 256, "%s", colon + 1);
                s.cap_events[s.cap_event_cnt].done = 0;
                s.cap_event_cnt++;
            }
        }
    }

    if (preset < -1 || preset >= 5) {
        fprintf(stderr, "Invalid preset %d\n", preset);
        return 1;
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
    uint32_t chr_banks = hdr[5] | ((uint32_t)(hdr[9] & 0xF0) << 4);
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

    s.mapper = mapper;
    s.prg_size = prg_banks * 16384U;
    s.prg_rom = (uint8_t *)malloc(s.prg_size);
    if (!s.prg_rom || fread(s.prg_rom, 1, s.prg_size, f) != s.prg_size) {
        fprintf(stderr, "Failed to read PRG-ROM\n");
        fclose(f);
        return 1;
    }
    if (chr_banks > 0) {
        s.chr_is_rom = 1;
        if (fread(s.chr_mem, 1, 8192, f) != 8192) {
            fprintf(stderr, "Failed to read CHR-ROM\n");
            fclose(f);
            free(s.prg_rom);
            return 1;
        }
    }
    fclose(f);

    if (sram_in) {
        FILE *sf = fopen(sram_in, "rb");
        if (sf) {
            size_t n = fread(s.prg_ram, 1, sizeof(s.prg_ram), sf);
            (void)n;
            fclose(sf);
        }
    }

    if (expect_path) {
        FILE *ef = fopen(expect_path, "r");
        if (!ef) { perror("open expect"); free(s.prg_rom); return 1; }
        char line[128];
        while (fgets(line, sizeof(line), ef) && s.expect_cnt < MAX_EXPECT) {
            int p, tid;
            unsigned crc_u;
            if (sscanf(line, "%d %d 0x%x", &p, &tid, &crc_u) == 3) {
                s.expects[s.expect_cnt].pos = p;
                s.expects[s.expect_cnt].id = tid;
                s.expects[s.expect_cnt].crc = (uint16_t)crc_u;
                s.expect_cnt++;
            }
        }
        fclose(ef);
        if (s.expect_cnt == 0) {
            fprintf(stderr, "FAIL: expect file has 0 rows\n");
            free(s.prg_rom);
            return 1;
        }
    }

    if (t1_path) {
        s.t1_dump = fopen(t1_path, "wb");
        if (!s.t1_dump) { perror("open t1 dump"); free(s.prg_rom); return 1; }
    }

    /* Authentic power-on hardware state (MMC5 boots in Mode 3 $5100=$03, $5117=$FF!) */
    s.mmc1_sr = 0x10;
    s.mmc1_ctrl = 0x0C;
    s.mmc5_prg_mode = 3;
    s.mmc5_prg_reg[0] = 0x00;
    s.mmc5_prg_reg[1] = 0x00;
    s.mmc5_prg_reg[2] = 0x00;
    s.mmc5_prg_reg[3] = 0xFF;
    s.SP = 0xFD;
    s.P = F_I | F_U;
    s.PC = read16(&s, 0xFFFC);
    s.target_preset = preset;
    s.max_gen_tokens = max_tokens;
    s.max_frames = max_frames;

    while (!s.done && s.cycles < cycle_limit) {
        step_cpu(&s);
    }

    if (sram_out) {
        FILE *sf = fopen(sram_out, "wb");
        if (sf) {
            fwrite(s.prg_ram, 1, sizeof(s.prg_ram), sf);
            fclose(sf);
        }
    }
    if (s.t1_dump) fclose(s.t1_dump);
    free(s.prg_rom);

    if (s.failed) return 1;
    if (!s.done) {
        fprintf(stderr, "TIMEOUT after %llu cycles (%u frames, emitted %d tokens)\n",
                (unsigned long long)s.cycles, s.frame_count, s.emitted_tokens);
        return 3;
    }
    printf("SUMMARY mapper=%d preset=%d emitted=%d frames=%u total_cycles=%llu max_nmi_cyc=%llu nt=%u pal1=0x%02X selftest=%u\n",
           s.mapper, preset, s.emitted_tokens, s.frame_count,
           (unsigned long long)s.cycles, (unsigned long long)s.max_nmi_cyc,
           (unsigned)((s.ppuctrl & 0x02) ? 2 : 0), (unsigned)s.palette[1], (unsigned)s.ram[0x51]);
    return 0;
}
