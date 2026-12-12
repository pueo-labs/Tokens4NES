//! Pure-Rust T0 6502 Kernel Parity & Cycle Benchmark Suite under sim65.

use crate::ref_model::{IntTransformer, QView, crc16_update_token};
use std::fs;
use std::path::Path;
use std::process::Command;

const SIM65_PV_PREAMBLE: &str = r#"
.setcpu "6502"
PV_OPEN  = $FFF4
PV_CLOSE = $FFF5
PV_READ  = $FFF6
PV_WRITE = $FFF7
PV_EXIT  = $FFF9
PV_SP    = $FE

.include "src/zp_defs.inc"
.include "src/nes_hw.inc"
.include "tables/table_defs.inc"

QSQ_B_LO = LUT_QSQ_BIASED_LO
QSQ_B_HI = LUT_QSQ_BIASED_HI
QSQ_P_LO = LUT_QSQ_PLAIN_LO
QSQ_P_HI = LUT_QSQ_PLAIN_HI

.segment "SIMHDR"
    .byte $73, $69, $6D, $36, $35
    .byte $02
    .byte $00
    .byte PV_SP
    .word $6000
    .word test_start

.segment "BANK19"
    .incbin "tables/bank_19.bin"
"#;

const SIM65_PV_IO: &str = r#"
pv_push_ax:
    pha
    sec
    lda PV_SP
    sbc #2
    sta PV_SP
    bcs :+
    dec PV_SP+1
:
    pla
    ldy #0
    sta (PV_SP),y
    txa
    iny
    sta (PV_SP),y
    rts

write_out_and_exit:
    lda #<out_path
    ldx #>out_path
    jsr pv_push_ax
    lda #$32
    ldx #$00
    jsr pv_push_ax
    ldy #4
    jsr PV_OPEN
    sta ZP_T2
    stx ZP_T3

    lda ZP_T2
    ldx ZP_T3
    jsr pv_push_ax
    lda ZP_A0
    ldx ZP_A1
    jsr pv_push_ax
    lda ZP_B0
    ldx ZP_B1
    jsr PV_WRITE

    lda ZP_T2
    ldx ZP_T3
    jsr PV_CLOSE
    lda #0
    jsr PV_EXIT
"#;

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn range_i32(&mut self, lo: i32, hi_excl: i32) -> i32 {
        let span = (hi_excl - lo) as u64;
        lo + ((self.next_u64() % span) as i32)
    }
}

fn parse_cycles(stdout: &str) -> u64 {
    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        for w in parts.windows(2) {
            if w[1] == "cycles"
                && let Ok(c) = w[0].parse::<u64>()
            {
                return c;
            }
        }
    }
    0
}

fn assemble_and_run(
    repo_root: &Path,
    name: &str,
    asm_src: &str,
    testdata: &[u8],
    expect_out: bool,
) -> Result<(Vec<u8>, u64), String> {
    let build = repo_root.join("build/t0");
    fs::create_dir_all(&build).map_err(|e| format!("mkdir build/t0: {}", e))?;
    let data_bin = build.join(format!("{}_in.bin", name));
    let out_bin = build.join(format!("{}_out.bin", name));
    let s_file = build.join(format!("{}.s", name));
    let o_file = build.join(format!("{}.o", name));
    let sim_file = build.join(format!("{}.sim", name));

    if out_bin.exists() {
        let _ = fs::remove_file(&out_bin);
    }
    fs::write(&data_bin, testdata).map_err(|e| format!("write {}: {}", data_bin.display(), e))?;
    fs::write(&s_file, asm_src).map_err(|e| format!("write {}: {}", s_file.display(), e))?;

    let st = Command::new("ca65")
        .current_dir(repo_root)
        .args(["-t", "none", "-I"])
        .arg(repo_root)
        .arg(&s_file)
        .arg("-o")
        .arg(&o_file)
        .status()
        .map_err(|e| format!("ca65 failed: {}", e))?;
    if !st.success() {
        return Err(format!("ca65 failed on T0 harness {}", name));
    }
    let st = Command::new("ld65")
        .current_dir(repo_root)
        .arg("-C")
        .arg(repo_root.join("cfg/sim65_test.cfg"))
        .arg(&o_file)
        .arg("-o")
        .arg(&sim_file)
        .status()
        .map_err(|e| format!("ld65 failed: {}", e))?;
    if !st.success() {
        return Err(format!("ld65 failed on T0 harness {}", name));
    }
    let res = Command::new("sim65")
        .current_dir(repo_root)
        .args(["-c"])
        .arg(&sim_file)
        .output()
        .map_err(|e| format!("sim65 failed: {}", e))?;
    if !res.status.success() {
        return Err(format!(
            "sim65 failed on {}: {}",
            name,
            String::from_utf8_lossy(&res.stderr)
        ));
    }
    let cyc = parse_cycles(&String::from_utf8_lossy(&res.stdout));
    let out = if expect_out {
        fs::read(&out_bin).map_err(|e| format!("read {}: {}", out_bin.display(), e))?
    } else {
        Vec::new()
    };
    Ok((out, cyc))
}

/// Measure a page-local variation of the Midnight Signal fixed-width text writer.
pub(crate) fn span_costs(root: &Path) -> Result<(u64, u64), String> {
    let mut costs = Vec::new();
    for len in [0, 1, 2, 28] {
        let call = if len == 0 { "" } else { "jsr write_span" };
        let src = format!(r#"{SIM65_PV_PREAMBLE}
.segment "CODE"
test_start:
    lda #0
    sta ZP_PLO
    lda #$60
    sta ZP_PLO+1
    lda #$20
    ldx #0
    {call}
    lda #0
    jmp PV_EXIT
write_span:
    bit PPUSTATUS
    sta PPUADDR
    stx PPUADDR
    ldy #0
@cell:
    lda (ZP_PLO),y
    sta PPUDATA
    iny
    cpy #{len}
    bne @cell
    rts
"#);
        costs.push(assemble_and_run(root, &format!("span_{len}"), &src, &[], false)?.1);
    }
    let cell = costs[2].checked_sub(costs[1]).ok_or("invalid sim65 span timing")?;
    let setup = costs[1].checked_sub(costs[0] + cell).ok_or("invalid span overhead")?;
    if cell == 0 || setup == 0 || costs[3] != costs[0] + setup + cell * 28 {
        return Err("span timing failed the measured 28-cell control".into());
    }
    Ok((setup, cell))
}

fn pack_i16_le(vals: &[i16]) -> Vec<u8> {
    let mut b = Vec::with_capacity(vals.len() * 2);
    for &v in vals {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}

fn unpack_i16_le(raw: &[u8], count: usize) -> Vec<i16> {
    (0..count)
        .map(|i| i16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]))
        .collect()
}

fn test_matvec_qsq(repo_root: &Path, iref: &IntTransformer) -> Result<f64, String> {
    println!("[T0] Testing matvec_qsq + matvec_rescale_rows (pure Rust)...");
    let mut rng = SplitMix64::new(42);
    let (n_in, n_out) = (16usize, 172usize);

    let rand_w = |r: &mut SplitMix64| -> Vec<u8> {
        (0..n_in * n_out)
            .map(|_| r.range_i32(1, 256) as u8)
            .collect()
    };
    let w_z = rand_w(&mut rng);
    let w_s = rand_w(&mut rng);
    let w_r = rand_w(&mut rng);
    let x_r: Vec<i8> = (0..n_in)
        .map(|i| {
            let v = rng.range_i32(-127, 128) as i8;
            if i % 3 == 0 { 0 } else { v }
        })
        .collect();
    let mut x_single = vec![0i8; n_in];
    x_single[3] = -93;

    // Extra rescale cases draw from their own stream so the original fixtures
    // and the cycle benchmark below keep their exact inputs.
    let mut rng2 = SplitMix64::new(4276);
    let x_dense: Vec<i8> = (0..n_in).map(|_| rng2.range_i32(-127, 128) as i8).collect();
    let w_d = rand_w(&mut rng2);
    let w_m = rand_w(&mut rng2);
    let w_n = rand_w(&mut rng2);
    // (name, weights, activations, m_x, e_x, out_q, scale mantissa range, scale exponent range)
    type RescaleCase = (&'static str, Vec<u8>, Vec<i8>, u8, u8, i32, (i32, i32), (i32, i32));
    let cases: Vec<RescaleCase> = vec![
        ("all_127", vec![255u8; n_in * n_out], vec![127i8; n_in], 197, 15, 11, (128, 256), (14, 21)),
        ("all_m127", vec![1u8; n_in * n_out], vec![-127i8; n_in], 197, 15, 11, (128, 256), (14, 21)),
        ("zeros", w_z, vec![0i8; n_in], 197, 15, 11, (128, 256), (14, 21)),
        ("single_nz", w_s, x_single, 197, 15, 11, (128, 256), (14, 21)),
        ("random_sparse", w_r, x_r, 197, 15, 11, (128, 256), (14, 21)),
        // every rounding-shift path: left shifts, s' = 1..8 at each byte offset,
        // shifts past 32, clamps on both signs, zero row mantissas, Q6.9 output
        ("shift_sweep", w_d, x_dense.clone(), 255, 9, 11, (0, 256), (4, 49)),
        ("shift_sweep_q9", w_m, x_dense, 128, 12, 9, (0, 256), (0, 45)),
        ("mx_zero", w_n, vec![77i8; n_in], 0, 15, 11, (128, 256), (14, 21)),
    ];

    for (ci, (cname, w_col, x_q, m_x, e_x, out_q, sm_rng, se_rng)) in cases.into_iter().enumerate() {
        let r = if ci < 5 { &mut rng } else { &mut rng2 };
        let sm: Vec<u8> = (0..n_out).map(|_| r.range_i32(sm_rng.0, sm_rng.1) as u8).collect();
        let se: Vec<u8> = (0..n_out).map(|_| r.range_i32(se_rng.0, se_rng.1) as u8).collect();

        let mut blob = Vec::new();
        for &v in &x_q {
            blob.push(v as u8);
        }
        blob.extend_from_slice(&w_col);
        blob.extend_from_slice(&sm);
        blob.extend_from_slice(&se);

        let exp_acc = iref.matvec_qsq_kernel(&w_col, n_in, n_out, &x_q);
        let mut sat = 0usize;
        let exp_out = iref.matvec_rescale_raw(QView { w_col: &w_col, sm: &sm, se: &se, n_in, n_out }, &x_q, m_x, e_x, out_q, &mut sat);

        let off_w = 0x6000 + n_in;
        let off_sm = off_w + n_in * n_out;
        let off_se = off_sm + n_out;
        let off_res = 0x7400usize;
        let asm = format!(
            r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/qsq_{cname}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/matvec_qsq.inc"
.include "src/kernels/rescale.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    jsr matvec_qsq_init_stub
    lda #{n_out}
    sta ZP_NOUT
    jsr matvec_zero_acc
    lda #<{off_w}
    sta ZP_WPTR
    lda #>{off_w}
    sta ZP_WPTR+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #{n_in}
    sta ZP_NIN
    jsr matvec_qsq_accum_pass
    jsr matvec_qsq_finish_bias
    ldx #0
@cp_acc:
    lda RAM_ACC0,x
    sta $7600,x
    lda RAM_ACC1,x
    sta $7700,x
    lda RAM_ACC2,x
    sta $7800,x
    inx
    cpx #{n_out}
    bne @cp_acc
    lda #{m_x}
    sta ZP_MX
    lda #{e_x}
    sta ZP_EX
    lda #{out_q}
    sta ZP_OUTQ
    lda #<{off_sm}
    sta ZP_MPTR
    lda #>{off_sm}
    sta ZP_MPTR+1
    lda #<{off_se}
    sta ZP_PLO
    lda #>{off_se}
    sta ZP_PLO+1
    lda #<{off_res}
    sta ZP_YPTR
    lda #>{off_res}
    sta ZP_YPTR+1
    jsr matvec_rescale_rows
    lda #$00
    sta ZP_A0
    lda #$74
    sta ZP_A1
    lda #<1280
    sta ZP_B0
    lda #>1280
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/qsq_{cname}_out.bin"
"#
        );

        let (raw, _) = assemble_and_run(repo_root, &format!("qsq_{}", cname), &asm, &blob, true)?;
        let got_out = unpack_i16_le(&raw, n_out);
        let mut got_acc = Vec::with_capacity(n_out);
        for i in 0..n_out {
            let mut v = (raw[0x200 + i] as i32)
                | ((raw[0x300 + i] as i32) << 8)
                | ((raw[0x400 + i] as i32) << 16);
            if v >= 0x80_0000 {
                v -= 0x100_0000;
            }
            got_acc.push(v);
        }
        if got_acc != exp_acc {
            return Err(format!("matvec_qsq acc mismatch on {}", cname));
        }
        if got_out != exp_out {
            return Err(format!("matvec_rescale mismatch on {}", cname));
        }
        println!("  [PASS] matvec_qsq + rescale ({}): 172/172 exact, {} clamped", cname, sat);
    }

    let mut run_bench = |cols: usize| -> Result<u64, String> {
        let mut blob = Vec::with_capacity(cols + cols * 172);
        for i in 0..cols {
            blob.push((((i * 17) % 120) + 1) as u8);
        }
        for _ in 0..cols * 172 {
            blob.push(rng.range_i32(1, 256) as u8);
        }
        let off_w = 0x6000 + cols;
        let asm = format!(
            r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/qsq_bench_{cols}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/matvec_qsq.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    jsr matvec_qsq_init_stub
    lda #172
    sta ZP_NOUT
    jsr matvec_zero_acc
    lda #<{off_w}
    sta ZP_WPTR
    lda #>{off_w}
    sta ZP_WPTR+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #{cols}
    sta ZP_NIN
    jsr matvec_qsq_accum_pass
    jsr matvec_qsq_finish_bias
    lda #0
    jsr PV_EXIT
.segment "RODATA"
out_path: .asciiz "build/t0/qsq_bench_{cols}_out.bin"
"#
        );
        let (_, cyc) =
            assemble_and_run(repo_root, &format!("qsq_bench_{}", cols), &asm, &blob, false)?;
        Ok(cyc)
    };
    let c1 = run_bench(1)?;
    let c17 = run_bench(17)?;
    let cyc_per_mac = ((c17 - c1) as f64) / (16.0 * 172.0);
    println!(
        "  [MEASURED] matvec_qsq steady-state: {:.2} cycles/MAC (baseline spike was 103.8)",
        cyc_per_mac
    );
    Ok(cyc_per_mac)
}

fn test_rmsnorm(repo_root: &Path, iref: &mut IntTransformer) -> Result<(), String> {
    println!("[T0] Testing rmsnorm_quant + quantize_vec_i16...");
    let mut rng = SplitMix64::new(101);
    let gain = iref.layers[0].rms_att;
    let rand_v: Vec<i16> = (0..64).map(|_| rng.range_i32(-12000, 12000) as i16).collect();
    let small_v: Vec<i16> = (0..64).map(|_| rng.range_i32(-40, 40) as i16).collect();
    let mut single_v = vec![0i16; 64];
    single_v[17] = 5120;
    let max_v: Vec<i16> = (0..64).map(|i| if i % 2 == 0 { 16384 } else { -16384 }).collect();

    let impulse = |value| {
        let mut x = vec![0; 64];
        x[17] = value;
        x
    };
    for (cname, xv, gain) in [
        ("random", rand_v, gain),
        ("small", small_v, gain),
        ("all_zero", vec![0i16; 64], gain),
        ("single_nz", single_v, gain),
        ("max_edge", max_v, gain),
        ("positive_ulp", impulse(1), [2048; 64]),
        ("negative_ulp", impulse(-1), [2048; 64]),
        ("min_gain", impulse(i16::MIN), [i16::MIN; 64]),
        ("max_gain", impulse(i16::MAX), [i16::MAX; 64]),
    ] {
        let (exp_q, exp_m, exp_e) = iref.rmsnorm_quant(&xv, &gain);
        let mut blob = pack_i16_le(&xv);
        blob.extend_from_slice(&pack_i16_le(&gain));
        let asm = format!(
            r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/rms_{cname}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/rmsnorm.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #$80
    sta ZP_MPTR
    lda #$60
    sta ZP_MPTR+1
    lda #$00
    sta ZP_YPTR
    lda #$62
    sta ZP_YPTR+1
    jsr rmsnorm_quant
    ldx #0
@cp:
    lda RAM_XQ,x
    sta $6400,x
    inx
    cpx #64
    bne @cp
    lda ZP_MX
    sta $6440
    lda ZP_EX
    sta $6441
    lda #$00
    sta ZP_A0
    lda #$64
    sta ZP_A1
    lda #66
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/rms_{cname}_out.bin"
"#
        );
        let (raw, _) = assemble_and_run(repo_root, &format!("rms_{}", cname), &asm, &blob, true)?;
        let got_q: Vec<i8> = raw[0..64].iter().map(|&b| b as i8).collect();
        let (got_m, got_e) = (raw[64], raw[65]);
        if got_q != exp_q || got_m != exp_m || got_e != exp_e {
            return Err(format!("rmsnorm_quant mismatch on {}", cname));
        }
        println!("  [PASS] rmsnorm_quant ({}): 64/64 + scale exact", cname);
    }
    Ok(())
}

fn test_rope(repo_root: &Path, iref: &mut IntTransformer) -> Result<(), String> {
    println!("[T0] Testing rope_inplace...");
    let mut rng = SplitMix64::new(202);
    // Check every packed pair against direct products with signed endpoints.
    let edges = [i16::MIN, -32767, -8192, -1, 0, 1, 8192, 32766, i16::MAX];
    for (&c, &s) in iref.rope_cos.iter().zip(&iref.rope_sin) {
        let (c, s) = (i64::from(c), i64::from(s));
        if (c+s).abs().max((c-s).abs()) > 23171 { return Err("packed RoPE coefficient bound exceeded".into()); }
        for &a in &edges { for &b in &edges {
            let (a,b) = (i64::from(a),i64::from(b));
            let (reduced, signed_c, ysign) = if (a^b) < 0 { (a+b, -c, 1) } else { (a-b, c, -1) };
            let t = c*reduced;
            if i16::try_from(reduced).is_err() || (t+(signed_c-s)*b,(s+signed_c)*a+ysign*t) != (c*a-s*b,s*a+c*b) {
                return Err("raw RoPE factorization mismatch".into());
            }
        }}
    }
    for pos in [0usize, 1, 17, 83, 127] {
        let mut vec: Vec<i16> = (0..64).map(|_| rng.range_i32(-16000, 16000) as i16).collect();
        if pos == 127 {
            for (i, v) in vec.iter_mut().enumerate() { *v = edges[(i / 2 + (i%2)*4) % edges.len()]; }
        }
        let before = iref.other_sat;
        let mut exp = vec.clone();
        iref.rope_inplace(&mut exp, 8, pos);
        let saturated = (iref.other_sat - before) as u16;
        let blob = pack_i16_le(&vec);
        let asm = format!(
            r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/rope_{pos}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/rope.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #8
    sta ZP_LEN
    lda #{pos}
    sta ZP_POS
    lda #0
    sta ZP_OSAT_LO
    sta ZP_OSAT_HI
    jsr rope_inplace
    lda ZP_OSAT_LO
    sta $6080
    lda ZP_OSAT_HI
    sta $6081
    lda #$00
    sta ZP_A0
    lda #$60
    sta ZP_A1
    lda #130
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/rope_{pos}_out.bin"
"#
        );
        let (raw, _) = assemble_and_run(repo_root, &format!("rope_{}", pos), &asm, &blob, true)?;
        let got = unpack_i16_le(&raw, 64);
        if got != exp || raw.get(128..) != Some(saturated.to_le_bytes().as_slice()) {
            return Err(format!("rope mismatch at pos={}", pos));
        }
        println!("  [PASS] rope_inplace (pos={}): 64/64 exact", pos);
    }
    Ok(())
}

fn test_guide_selection(root: &Path) -> Result<(), String> {
    let mut cases = Vec::new();
    let mut expected = Vec::new();
    for abstain in [i16::MIN, -1, 0, 256, i16::MAX] {
        for time in [i16::MIN, -1, 0, 256, i16::MAX] {
            for person in [i16::MIN, -1, 0, 256, i16::MAX] {
                cases.extend(pack_i16_le(&[abstain, time, person]));
                let (action, id): (u8, u16) = if abstain >= time && abstain >= person {
                    (0, 450)
                } else if time >= person { (1, 378) } else { (2, 374) };
                expected.extend([action, id as u8, (id >> 8) as u8]);
            }
        }
    }
    let asm = format!(r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
records: .incbin "build/t0/guide_choice_in.bin"
.segment "CODE"
NB_SELECTED = $0208
NB_SCORE_LO = $0203
NB_SCORE_HI = $0204
NB_ABSTAIN_ID = 450
NB_TIME_ID = 378
NB_PERSON_ID = 374
.include "examples/notice_board/guide_choice.inc"
{SIM65_PV_IO}
test_start:
    lda #0
    sta PV_SP
    lda #$ee
    sta PV_SP+1
    .repeat 125, n
        .repeat 2, b
            lda records+n*6+b
            sta PRG_LOGITS+450*2+b
            lda records+n*6+2+b
            sta PRG_LOGITS+378*2+b
            lda records+n*6+4+b
            sta PRG_LOGITS+374*2+b
        .endrepeat
        jsr nb_select_action
        lda NB_SELECTED
        sta $7000+n*3
        lda ZP_BEST_ID_L
        sta $7001+n*3
        lda ZP_BEST_ID_H
        sta $7002+n*3
    .endrepeat
    lda #0
    sta ZP_A0
    lda #$70
    sta ZP_A1
    lda #<375
    sta ZP_B0
    lda #>375
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/guide_choice_out.bin"
"#);
    let (actual, _) = assemble_and_run(root, "guide_choice", &asm, &cases, true)?;
    if actual != expected { return Err("Bounded guide action and emitted ID disagree".into()); }
    println!("  [PASS] 125 signed guide choices, ties and all-minimum included");
    Ok(())
}

fn test_dry(root: &Path) -> Result<(), String> {
    let mut rng = SplitMix64::new(421);
    for case in 0..24 {
        let len = match case { 0 => 0, 1 => 3, 2..=8 => 84, _ => rng.range_i32(4, 85) as usize };
        let history: Vec<usize> = (0..len).map(|index| match case {
            2 => 511,
            3 => [0, 256, 511][index % 3],
            _ => [3, 14, 255, 256, 511][rng.range_i32(0, 5) as usize],
        }).collect();
        let mut logits: Vec<i16> = (0..512).map(|_| rng.next_u64() as i16).collect();
        logits[511] = i16::MIN + 1;
        // TESTDATA starts at $6000, matching the normal cartridge bank-zero layout.
        let mut blob = vec![0; 0x0c00];
        for (j, &id) in history.iter().enumerate() {
            blob[0x520 + j] = id as u8;
            blob[0x520 + 84 + j] = (id >> 8) as u8;
        }
        blob[0x800..].copy_from_slice(&pack_i16_le(&logits));
        IntTransformer::apply_dry(&mut logits, &history, 420, 2);
        let asm = format!(r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/dry_{case}_in.bin"
.segment "CODE"
.include "src/kernels/dry.inc"
{SIM65_PV_IO}
test_start:
    lda #0
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    lda #{len}
    sta ZP_LEN
    jsr dry_penalize
    lda #0
    sta ZP_A0
    sta ZP_B0
    lda #$68
    sta ZP_A1
    lda #4
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/dry_{case}_out.bin"
"#);
        let (actual, cycles) = assemble_and_run(root, &format!("dry_{case}"), &asm, &blob, true)?;
        if actual != pack_i16_le(&logits) { return Err(format!("DRY logit mismatch in history {case} (length {len})")); }
        println!("  [PASS] DRY history {case}, {len} IDs, 512/512 logits exact, {cycles} fixture cycles");
    }
    Ok(())
}

fn test_probability_division(root: &Path) -> Result<(), String> {
    let mut rng = SplitMix64::new(2026);
    let mut records = vec![(0u32,1u32), (1,1), (1,509), (1,510), (1,511),
                           (65535,84*65535), (65535,65535), (32896,65536)];
    while records.len() < 512 {
        let z = rng.range_i32(1, 84*65535 + 1) as u32;
        let w = match records.len() % 4 {
            0 => (z/510).saturating_sub(1),
            1 => z.div_ceil(510),
            2 => z.min(65535),
            _ => rng.range_i32(0, z.min(65535) as i32 + 1) as u32,
        };
        records.push((w, z));
    }
    let mut bytes = Vec::new();
    let mut expected = Vec::new();
    for (w,z) in records {
        bytes.extend((w as u16).to_le_bytes());
        bytes.extend_from_slice(&z.to_le_bytes()[..3]);
        expected.push(((255*w + z/2) / z) as u8);
    }
    let asm = format!(r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/quotient_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
{SIM65_PV_IO}
test_start:
    lda #0
    sta PV_SP
    sta ZP_XPTR
    sta ZP_YPTR
    lda #$ee
    sta PV_SP+1
    lda #$60
    sta ZP_XPTR+1
    lda #$70
    sta ZP_YPTR+1
@row:
    ldy #0
    lda (ZP_XPTR),y
    sta ZP_A0
    iny
    lda (ZP_XPTR),y
    sta ZP_A1
    iny
    lda (ZP_XPTR),y
    sta ZP_B0
    iny
    lda (ZP_XPTR),y
    sta ZP_B1
    iny
    lda (ZP_XPTR),y
    sta ZP_B2
    jsr div24_prob_u8
    ldy #0
    sta (ZP_YPTR),y
    clc
    lda ZP_XPTR
    adc #5
    sta ZP_XPTR
    bcc :+
    inc ZP_XPTR+1
:
    inc ZP_YPTR
    bne @row
    inc ZP_YPTR+1
    lda ZP_YPTR+1
    cmp #$72
    bne @row
    lda #0
    sta ZP_A0
    sta ZP_B0
    lda #$70
    sta ZP_A1
    lda #2
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/quotient_out.bin"
"#);
    let (actual, cycles) = assemble_and_run(root, "quotient", &asm, &bytes, true)?;
    if actual != expected { return Err("6502 quotient mismatch against unsigned division".into()); }
    println!("[T0] 512/512 probability quotients exact, {cycles} fixture cycles");
    Ok(())
}

fn test_softmax(repo_root: &Path, iref: &IntTransformer) -> Result<(), String> {
    println!("[T0] Testing softmax_u8...");
    let mut rng = SplitMix64::new(303);
    let rand84: Vec<i16> = (0..84).map(|_| rng.range_i32(-400, 400) as i16).collect();
    for (cname, scores) in [
        ("len1", vec![123i16]),
        ("half_tie", vec![0, 0]),
        ("uniform84", vec![0; 84]),
        ("sparse_cutoff", vec![0, -767, -768, i16::MIN]),
        ("uniform", vec![-50i16; 16]),
        ("extreme_spread", vec![1000, -2000, 990, 500, 0, -500, 1000, 950]),
        ("len84_random", rand84),
    ] {
        let exp = iref.softmax_u8(&scores);
        let golden = match cname {
            "half_tie" => Some(vec![128; 2]),
            "uniform84" => Some(vec![3; 84]),
            "sparse_cutoff" => Some(vec![255, 0, 0, 0]),
            _ => None,
        };
        if golden.is_some_and(|bytes| bytes != exp) {
            return Err(format!("host softmax disagrees with analytical control {cname}"));
        }
        let n = scores.len();
        let blob = pack_i16_le(&scores);
        let asm = format!(
            r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/sm_{cname}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/softmax.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #$00
    sta ZP_YPTR
    lda #$62
    sta ZP_YPTR+1
    lda #{n}
    sta ZP_LEN
    jsr softmax_u8
    lda #$00
    sta ZP_A0
    lda #$62
    sta ZP_A1
    lda #{n}
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/sm_{cname}_out.bin"
"#
        );
        let (raw, _) = assemble_and_run(repo_root, &format!("sm_{}", cname), &asm, &blob, true)?;
        if raw != exp {
            return Err(format!("softmax_u8 mismatch on {}", cname));
        }
        println!("  [PASS] softmax_u8 ({}, n={}): {}/{} exact", cname, n, n, n);
    }
    Ok(())
}

fn test_swiglu(repo_root: &Path, iref: &mut IntTransformer) -> Result<(), String> {
    println!("[T0] Testing swiglu_q11...");
    let mut rng = SplitMix64::new(404);
    let mut mk_vec = |lo: i32, hi: i32| -> Vec<i16> {
        (0..172).map(|_| rng.range_i32(lo, hi) as i16).collect()
    };
    let cases = [
        ("typical", mk_vec(-6000, 6000), mk_vec(-6000, 6000)),
        ("large", mk_vec(-28000, 28000), mk_vec(-4000, 4000)),
        ("zeros", vec![0i16; 172], mk_vec(-5000, 5000)),
    ];
    for (cname, hb, hb2) in cases {
        let exp = iref.swiglu_q11(&hb, &hb2);
        let mut blob = pack_i16_le(&hb);
        blob.extend_from_slice(&pack_i16_le(&hb2));
        let off_hb2 = 0x6000 + 344;
        let asm = format!(
            r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/sw_{cname}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/rmsnorm.inc"
.include "src/kernels/silu.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #<{off_hb2}
    sta ZP_YPTR
    lda #>{off_hb2}
    sta ZP_YPTR+1
    lda #172
    sta ZP_LEN
    jsr swiglu_q11
    lda #$00
    sta ZP_A0
    lda #$60
    sta ZP_A1
    lda #<344
    sta ZP_B0
    lda #>344
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/sw_{cname}_out.bin"
"#
        );
        let (raw, _) = assemble_and_run(repo_root, &format!("sw_{}", cname), &asm, &blob, true)?;
        let got = unpack_i16_le(&raw, 172);
        if got != exp {
            return Err(format!("swiglu_q11 mismatch on {}", cname));
        }
        println!("  [PASS] swiglu_q11 ({}): 172/172 exact", cname);
    }
    Ok(())
}

fn test_crc16_blocks(repo_root: &Path) -> Result<(), String> {
    println!("[T0] Testing crc16_update_byte and crc16_pages over 1 KiB...");
    let mut rng = SplitMix64::new(1021);
    let mut blob: Vec<u8> = (0..1024).map(|_| rng.range_i32(0, 255) as u8).collect();
    blob[0] = 0x00;
    blob[1] = 0xFF;
    blob[2] = 0x80;
    blob[3] = 0x01;
    let exp_pages = crate::convert::crc16_ccitt(&blob, 0xFFFF);
    let exp_bytes = crate::convert::crc16_ccitt(&blob[..300], 0xFFFF);
    let asm = format!(
        r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/crcb_in.bin"
.segment "CODE"
.include "src/kernels/crc16.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    jsr crc16_init
    lda #$00
    sta ZP_PLO
    lda #$60
    sta ZP_PLO+1
    ldx #4
    jsr crc16_pages
    lda ZP_CRC_LO
    sta $6500
    lda ZP_CRC_HI
    sta $6501
    lda ZP_PLO+1
    sta $6502
    jsr crc16_init
    lda #$A5
    sta ZP_T0
    ldy #0
@b1:
    lda $6000,y
    jsr crc16_update_byte
    iny
    bne @b1
@b2:
    lda $6100,y
    jsr crc16_update_byte
    iny
    cpy #44
    bne @b2
    lda ZP_CRC_LO
    sta $6503
    lda ZP_CRC_HI
    sta $6504
    lda ZP_T0
    sta $6505
    lda #$00
    sta ZP_A0
    lda #$65
    sta ZP_A1
    lda #6
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/crcb_out.bin"
"#
    );
    let (raw, _) = assemble_and_run(repo_root, "crcb", &asm, &blob, true)?;
    let got_pages = u16::from_le_bytes([raw[0], raw[1]]);
    let got_bytes = u16::from_le_bytes([raw[3], raw[4]]);
    if got_pages != exp_pages || raw[2] != 0x64 {
        return Err(format!("crc16_pages mismatch: 0x{got_pages:04X} != 0x{exp_pages:04X} (end page {:02X})", raw[2]));
    }
    if got_bytes != exp_bytes || raw[5] != 0xA5 {
        return Err(format!("crc16_update_byte mismatch: 0x{got_bytes:04X} != 0x{exp_bytes:04X} or ZP_T0 clobbered"));
    }
    println!("  [PASS] crc16_pages (0x{got_pages:04X}) and crc16_update_byte (0x{got_bytes:04X}): exact");
    Ok(())
}

fn test_sampler_crc_reppen(repo_root: &Path, iref: &IntTransformer) -> Result<(), String> {
    println!("[T0] Testing argmax_512, sample_top4_temp, crc16, and apply_rep_penalty...");
    let mut rng = SplitMix64::new(505);
    let mut logits: Vec<i16> = (0..512).map(|_| rng.range_i32(-12000, 12000) as i16).collect();
    logits[42] = 12500;
    logits[300] = 12500;
    let (exp_greedy, _) = iref.sample_next(&logits, 1, 16, 0x1337, &[], false);
    let (exp_sampled, exp_lfsr) = iref.sample_next(&logits, 4, 16, 0x1337, &[], false);
    let mut exp_crc = 0xFFFFu16;
    for tid in [1u16, 278, 511, 0, exp_greedy as u16, exp_sampled as u16] {
        exp_crc = crc16_update_token(exp_crc, tid);
    }
    let blob = pack_i16_le(&logits);
    let asm = format!(
        r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/samp_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/sampler.inc"
.include "src/kernels/crc16.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    jsr argmax_512
    lda ZP_BEST_ID_L
    sta $6500
    lda ZP_BEST_ID_H
    sta $6501
    lda #$37
    sta ZP_LFSR_LO
    lda #$13
    sta ZP_LFSR_HI
    lda #16
    sta ZP_INV_TEMP
    jsr sample_top4_temp
    lda ZP_BEST_ID_L
    sta $6502
    lda ZP_BEST_ID_H
    sta $6503
    lda ZP_LFSR_LO
    sta $6504
    lda ZP_LFSR_HI
    sta $6505
    jsr crc16_init
    lda #<1
    ldy #>1
    jsr crc16_update_token
    lda #<278
    ldy #>278
    jsr crc16_update_token
    lda #<511
    ldy #>511
    jsr crc16_update_token
    lda #<0
    ldy #>0
    jsr crc16_update_token
    lda $6500
    ldy $6501
    jsr crc16_update_token
    lda $6502
    ldy $6503
    jsr crc16_update_token
    lda ZP_CRC_LO
    sta $6506
    lda ZP_CRC_HI
    sta $6507
    lda #$00
    sta ZP_A0
    lda #$65
    sta ZP_A1
    lda #8
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/samp_out.bin"
"#
    );
    let (raw, _) = assemble_and_run(repo_root, "samp", &asm, &blob, true)?;
    let got_greedy = u16::from_le_bytes([raw[0], raw[1]]) as usize;
    let got_sampled = u16::from_le_bytes([raw[2], raw[3]]) as usize;
    let got_lfsr = u16::from_le_bytes([raw[4], raw[5]]);
    let got_crc = u16::from_le_bytes([raw[6], raw[7]]);
    if got_greedy != exp_greedy || got_greedy != 42 {
        return Err(format!("argmax mismatch: {} != {}", got_greedy, exp_greedy));
    }
    if got_sampled != exp_sampled || got_lfsr != exp_lfsr || got_crc != exp_crc {
        return Err("sample_top4_temp or crc16 mismatch".to_string());
    }
    println!(
        "  [PASS] argmax_512 (tie->42), sample_top4_temp ({}, LFSR=0x{:04X}), crc16 (0x{:04X}): exact",
        got_sampled, got_lfsr, got_crc
    );

    // apply_rep_penalty
    let mut lg2: Vec<i16> = (0..512).map(|_| rng.range_i32(-10000, 10000) as i16).collect();
    lg2[10] = 4096;
    lg2[300] = -4096;
    lg2[511] = 2000;
    let history = [10usize, 300, 10, 511, 300, 1, 261];
    let mut exp2 = lg2.clone();
    let mut seen = [false; 512];
    for &tid in &history {
        if !seen[tid] {
            seen[tid] = true;
            let v = exp2[tid] as i32;
            if v > 0 {
                exp2[tid] = ((v * 213) >> 8) as i16;
            } else if v < 0 {
                exp2[tid] = -((((-v) * 307) >> 8) as i16);
            }
        }
    }
    let mut pad = vec![0u8; 0x0C00];
    for (idx, &tid) in history.iter().enumerate() {
        pad[0x0700 + idx] = (tid & 0xFF) as u8;
        pad[0x0760 + idx] = ((tid >> 8) & 0xFF) as u8;
    }
    let lg2_bytes = pack_i16_le(&lg2);
    pad[0x0800..0x0C00].copy_from_slice(&lg2_bytes);
    let asm2 = format!(
        r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/reppen_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/sampler.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    lda #1
    sta ZP_REP_PEN
    lda #{}
    sta ZP_GEN_CNT
    jsr apply_rep_penalty
    lda #<PRG_LOGITS
    sta ZP_A0
    lda #>PRG_LOGITS
    sta ZP_A1
    lda #<1024
    sta ZP_B0
    lda #>1024
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/reppen_out.bin"
"#,
        history.len()
    );
    let (raw2, _) = assemble_and_run(repo_root, "reppen", &asm2, &pad, true)?;
    let got2 = unpack_i16_le(&raw2, 512);
    if got2 != exp2 {
        return Err("apply_rep_penalty mismatch".to_string());
    }
    println!("  [PASS] apply_rep_penalty (512 logits, pos/neg/dups/ID>255): 512/512 exact");
    Ok(())
}

fn check_lifecycle_trace(fixture: &str, trace: &[u8]) -> Result<(), String> {
    let mut rows = fixture.lines().map(str::trim).filter(|s| !s.is_empty() && !s.starts_with('#'));
    if rows.next() != Some("lifecycle 1 8") {
        return Err("unsupported kit lifecycle version or case count".into());
    }
    let cases = [
        ("not-ready", 3), ("bad-argument", 3), ("context-full", 3), ("admit", 2),
        ("busy-preserved", 5), ("read-once", 3), ("cancel", 1), ("epoch-wrap", 2),
    ];
    let mut offset = 0;
    for (name, width) in cases {
        let mut fields = rows.next().ok_or_else(|| format!("missing lifecycle case {name}"))?.split_whitespace();
        if fields.next() != Some(name) {
            return Err(format!("expected lifecycle case {name}"));
        }
        let expected = fields.map(|hex| u8::from_str_radix(hex, 16))
            .collect::<Result<Vec<_>, _>>().map_err(|e| format!("{name}: {e}"))?;
        let actual = trace.get(offset..offset + width);
        if expected.len() != width || actual != Some(expected.as_slice()) {
            return Err(format!("lifecycle {name}: expected {expected:02X?}, got {actual:02X?}"));
        }
        offset += width;
    }
    if rows.next().is_some() || trace.len() != offset {
        return Err("extra lifecycle case or observation".into());
    }
    Ok(())
}

fn test_rt_abi_lifecycle(repo_root: &Path) -> Result<(), String> {
    println!("[T0] Testing 6502 Kit Runtime ABI lifecycle (#22: busy/badarg/read-once/260-wrap)...");
    let asm = format!(
        r#"{SIM65_PV_PREAMBLE}
.segment "CODE"
.include "src/kernels/crc16.inc"
; Minimal stubs so tokens4nes_rt.inc compiles standalone without linking a full ROM
mapper_init:
mapper_set_prg_bank:
mapper_set_ram_bank:
matvec_qsq_init_stub:
forward_pass:
apply_rep_penalty:
argmax_512:
sample_top4_temp:
tok_decode_to_buf:
    clc
    rts
.include "src/runtime/tokens4nes_rt.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1

    ; Zero ZP $A0..$AF and out buffer $0600..$061F
    lda #0
    ldx #$1F
@clr:
    sta $0600,x
    dex
    bpl @clr
    ldx #$0F
@clr_zp:
    sta $A0,x
    dex
    bpl @clr_zp

    ; Case 0: Refusal before rt_init -> Carry=1, A=RT_ERR_NOT_READY (1), state still RT_NOT_INIT (0)
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    rol $0600                       ; bit 0 = Carry (expect 1)
    sta $0601                       ; expect RT_ERR_NOT_READY (1)
    lda ZP_RT_STATE
    sta $0602                       ; expect RT_NOT_INIT (0)

    ; Simulate healthy rt_init (selftest=1, state=RT_READY)
    lda #1
    sta ZP_SELFTEST
    lda #RT_READY
    sta ZP_RT_STATE

    ; Case 1: Invalid prompt_len=0 -> Carry=1, RT_ERR_BADARG (3), state preserved RT_READY (1)
    lda #0
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    rol $0603                       ; expect 1
    sta $0604                       ; expect RT_ERR_BADARG (3)
    lda ZP_RT_STATE
    sta $0605                       ; expect RT_READY (1)

    ; Case 2: Over-budget 80+5=85 -> Carry=1, RT_ERR_CTX_FULL (4), state preserved RT_READY (1)
    lda #80
    sta ZP_RT_PROMPT_LEN
    lda #5
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    rol $0606                       ; expect 1
    sta $0607                       ; expect RT_ERR_CTX_FULL (4)
    lda ZP_RT_STATE
    sta $0608                       ; expect RT_READY (1)

    ; Case 3: Valid admission (ptr=$1234, plen=2, mgen=4) -> Carry=0, req_id=1, RT_BUSY (2)
    lda #$34
    sta ZP_RT_PROMPT_PTR
    lda #$12
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    rol $0609                       ; expect 0
    sta $060A                       ; expect req_id=1

    ; Case 4: Busy refusal while RT_BUSY (caller scribbles ZP_RT_PROMPT_PTR=$9999, plen=9)
    ; Must return Carry=1, RT_ERR_BUSY (2), AND preserve ZP_RT_ACT_PTR=$1234, ACT_PLEN=2, STATE=RT_BUSY!
    lda #$99
    sta ZP_RT_PROMPT_PTR
    sta ZP_RT_PROMPT_PTR+1
    lda #9
    sta ZP_RT_PROMPT_LEN
    jsr rt_begin_job
    rol $060B                       ; expect 1
    sta $060C                       ; expect RT_ERR_BUSY (2)
    lda ZP_RT_ACT_PTR
    sta $060D                       ; expect $34 (uncorrupted!)
    lda ZP_RT_ACT_PLEN
    sta $060E                       ; expect 2 (uncorrupted!)
    lda ZP_RT_STATE
    sta $060F                       ; expect RT_BUSY (2)

    ; Case 5: Read-once fragment delivery (simulate RT_FRAG with len=5)
    lda #RT_FRAG
    sta ZP_RT_STATE
    lda #5
    sta ZP_RT_FRAG_LEN
    ; Wrong req_id (2 != 1) must return 0 and NOT consume fragment!
    lda #2
    jsr rt_get_fragment
    sta $0610                       ; expect 0
    ; Matching req_id (1) returns 5 and consumes ZP_RT_FRAG_LEN -> 0!
    lda #1
    jsr rt_get_fragment
    sta $0611                       ; expect 5
    ; Second read of same fragment must return 0 (read-once guarantee!)
    lda #1
    jsr rt_get_fragment
    sta $0612                       ; expect 0

    ; Case 6: Cancel invalidates any pending fragment & allows next job
    lda #7
    sta ZP_RT_FRAG_LEN
    jsr rt_cancel
    lda #1
    jsr rt_get_fragment
    sta $0613                       ; expect 0

    ; Case 7: >260 sequential admit/cancel cycles wrap 255 -> 1 (never 0!)
    ; Currently req_id=1. Run 256 more admissions -> 1 + 256 -> wraps 255->1->2!
    lda #$FF
    sta ZP_T2
    lda #0
    sta ZP_T3                       ; loop counter 0..255 (256 iterations)
@wrap_lp:
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @wrap_fail
    cmp ZP_T2
    bcs :+
    sta ZP_T2                       ; track minimum req_id (must be >= 1!)
:
    jsr rt_cancel
    inc ZP_T3
    bne @wrap_lp
    lda ZP_T2
    sta $0614                       ; expect 1 (never 0!)
    lda ZP_RT_REQ_ID
    sta $0615                       ; expect 2 (1 + 256 mod 255 -> 2!)
    jmp @done_abi
@wrap_fail:
    lda #$EE
    sta $0614
@done_abi:
    lda #$00
    sta ZP_A0
    lda #$06
    sta ZP_A1
    lda #22
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/abi_out.bin"
"#
    );
    let (raw, _) = assemble_and_run(repo_root, "abi", &asm, &[], true)?;
    let fixture = std::fs::read_to_string(repo_root.join("test/abi/lifecycle-v1.txt"))
        .map_err(|e| format!("read lifecycle fixture: {e}"))?;
    check_lifecycle_trace(&fixture, &raw)?;
    println!("  [PASS] 6502 Kit ABI lifecycle: not-ready, badarg, ctx-full, busy-preserve, read-once, cancel, 256-wrap exact");
    Ok(())
}

/// Model of the cartridge contract for `rshift32_round_u_to_i16`: magnitude `x`
/// (32-bit, wrapping on left shifts), sign flag and signed 8-bit shift count.
/// Returns (int16 bits, clamped).
fn rshift_u_contract(x: u32, neg: bool, shift: i8) -> (u16, bool) {
    let v: u32 = if shift == 0 {
        x
    } else if shift > 0 {
        let s = shift as u32;
        let floor = if s >= 32 { 0 } else { x >> s };
        let round = if s > 32 { 0 } else { (x >> (s - 1)) & 1 };
        floor + round
    } else {
        let t = (-(shift as i32)) as u32;
        if t >= 32 { 0 } else { x << t }
    };
    if !neg {
        if v > 32767 { (0x7FFF, true) } else { (v as u16, false) }
    } else if v > 32768 {
        (0x8000, true)
    } else {
        ((v as u16).wrapping_neg(), false)
    }
}

/// Run `n` fixed-stride records through one primitive under `sim65 -c`.
/// `body` reads one record at (ZP_XPTR),y and writes one at (ZP_YPTR),y.
fn run_primitive_batch(
    root: &Path,
    name: &str,
    body: &str,
    input: &[u8],
    in_stride: usize,
    out_stride: usize,
) -> Result<(Vec<u8>, u64), String> {
    let n = input.len() / in_stride;
    if n == 0 || n * in_stride != input.len() || input.len() > 0x1000 || n * out_stride > 0x1000 {
        return Err(format!("bad primitive batch shape for {name}"));
    }
    let out_len = n * out_stride;
    let asm = format!(
        r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/{name}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
{SIM65_PV_IO}
test_start:
    lda #0
    sta PV_SP
    sta ZP_XPTR
    sta ZP_YPTR
    lda #$ee
    sta PV_SP+1
    lda #$60
    sta ZP_XPTR+1
    lda #$70
    sta ZP_YPTR+1
    lda #<{n}
    sta ZP_CNT
    lda #>{n}
    sta ZP_CNT2
@rec:
{body}
    clc
    lda ZP_XPTR
    adc #{in_stride}
    sta ZP_XPTR
    bcc :+
    inc ZP_XPTR+1
:
    clc
    lda ZP_YPTR
    adc #{out_stride}
    sta ZP_YPTR
    bcc :+
    inc ZP_YPTR+1
:
    lda ZP_CNT
    bne :+
    dec ZP_CNT2
:
    dec ZP_CNT
    lda ZP_CNT
    ora ZP_CNT2
    beq :+
    jmp @rec
:
    lda #$00
    sta ZP_A0
    lda #$70
    sta ZP_A1
    lda #<{out_len}
    sta ZP_B0
    lda #>{out_len}
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/{name}_out.bin"
"#
    );
    let (out, cyc) = assemble_and_run(root, name, &asm, input, true)?;
    if out.len() != out_len {
        return Err(format!("{name}: expected {out_len} output bytes, got {}", out.len()));
    }
    Ok((out, cyc))
}

/// Records for the rounding shift: every signed shift count, rounding ties,
/// saturation boundaries on both signs, wrapping left shifts and random words.
fn rshift_records() -> Vec<(u32, u8, i8)> {
    let mut rng = SplitMix64::new(76);
    let mut recs: Vec<(u32, u8, i8)> = Vec::new();
    let push = |x: u32, shift: i8, recs: &mut Vec<(u32, u8, i8)>| {
        for mode in [0x00u8, 0x80, 0x01] {
            recs.push((x, mode, shift));
        }
    };
    for sh in i8::MIN..=i8::MAX {
        for x in [0u32, 1, 2, 3, 0xFFFF_FFFF, 0x8000_0000, 0x7FFF_FFFF, 0x00FF_FFFF, 0x0100_0000] {
            push(x, sh, &mut recs);
        }
        for _ in 0..3 {
            let r = rng.next_u64();
            push(r as u32, sh, &mut recs);
            push((r >> 32) as u32 & 0x00FF_FFFF, sh, &mut recs);
            push((r >> 40) as u32 & 0xFFFF, sh, &mut recs);
        }
    }
    for s in 1i32..=33 {
        let half: u64 = 1u64 << (s - 1);
        for base in [0u64, 1, 2, 0x7FFE, 0x7FFF, 0x8000, 0x8001, 0xFFFF, 0x1_0000, 0x1_0001, 0xFF_FFFF] {
            let c = base << s;
            for v in [c, c + half, c + half - 1, c + half + 1, c.wrapping_sub(1), c + 1, c.wrapping_sub(half), c.wrapping_sub(half + 1)] {
                if v <= 0xFFFF_FFFF {
                    push(v as u32, s as i8, &mut recs);
                }
            }
        }
    }
    for t in 1i32..=33 {
        for x in [0x7FFFu32 >> t.min(31), (0x8000u32 >> t.min(31)) + 1, 0x8000_0000u32 >> t.min(31), 0xFFFF_FFFF, 0x0001_0001] {
            push(x, (-t) as i8, &mut recs);
        }
    }
    recs
}

fn test_math_primitives(root: &Path) -> Result<(), String> {
    println!("[T0] Testing shared math primitives (rounding shift, multiplies)...");
    // 1. Rounding shift: both entry points, every shift count, Y and ZP_SHIFT preserved.
    let recs = rshift_records();
    let rshift_body = r#"    ldy #0
    lda (ZP_XPTR),y
    sta ZP_R0
    iny
    lda (ZP_XPTR),y
    sta ZP_R1
    iny
    lda (ZP_XPTR),y
    sta ZP_R2
    iny
    lda (ZP_XPTR),y
    sta ZP_R3
    iny
    lda (ZP_XPTR),y
    sta ZP_SIGN
    sta ZP_T3
    iny
    lda (ZP_XPTR),y
    sta ZP_SHIFT
    lda ZP_T3
    and #1
    bne @s_entry
    ldy #$A5
    jsr rshift32_round_u_to_i16
    jmp @shifted
@s_entry:
    ldy #$A5
    jsr rshift32_round_s_to_i16
@shifted:
    php
    sty ZP_T2
    ldy #0
    lda ZP_R0
    sta (ZP_YPTR),y
    iny
    lda ZP_R1
    sta (ZP_YPTR),y
    pla
    and #1
    sta ZP_T3
    ldy #5
    lda (ZP_XPTR),y
    cmp ZP_SHIFT
    beq @shift_kept
    lda ZP_T3
    ora #2
    sta ZP_T3
@shift_kept:
    ldy #2
    lda ZP_T3
    sta (ZP_YPTR),y
    iny
    lda ZP_T2
    sta (ZP_YPTR),y"#;
    let mut checked = 0usize;
    let mut cycles = 0u64;
    for (bi, chunk) in recs.chunks(512).enumerate() {
        let mut input = Vec::with_capacity(chunk.len() * 6);
        let mut expected = Vec::with_capacity(chunk.len() * 4);
        for &(x, mode, sh) in chunk {
            input.extend_from_slice(&x.to_le_bytes());
            input.push(mode);
            input.push(sh as u8);
            let (r, c) = if mode & 1 == 1 {
                let xs = x as i32;
                rshift_u_contract(xs.unsigned_abs(), xs < 0, sh)
            } else {
                rshift_u_contract(x, mode & 0x80 != 0, sh)
            };
            expected.extend_from_slice(&r.to_le_bytes());
            expected.push(c as u8);
            expected.push(0xA5);
        }
        let (out, cyc) = run_primitive_batch(root, &format!("prim_rshift_{bi}"), rshift_body, &input, 6, 4)?;
        cycles += cyc;
        for (i, (got, want)) in out.chunks(4).zip(expected.chunks(4)).enumerate() {
            if got != want {
                let (x, mode, sh) = chunk[i];
                return Err(format!(
                    "rshift32 mismatch x={x:#010x} mode={mode:#04x} shift={sh}: got {got:02x?} want {want:02x?} (bytes r0 r1 flags y)"
                ));
            }
        }
        checked += chunk.len();
    }
    println!("[T0] {checked}/{checked} rounding shifts exact (all 256 shift counts, ties, clamps), {cycles} fixture cycles");

    // 2. mul8x8_u: exhaustive 65,536 products against a running sum, Y preserved.
    let mul8_body = r#"    lda #0
    sta ZP_IDX
    sta ZP_BEST_ID_L
    sta ZP_BEST_ID_H
@a_lp:
    lda #0
    sta ZP_BEST_LO
    sta ZP_BEST_HI
    sta ZP_LEN
@b_lp:
    ldy ZP_LEN
    lda ZP_IDX
    jsr mul8x8_u
    cpy ZP_LEN
    bne @bad
    lda ZP_R0
    cmp ZP_BEST_LO
    bne @bad
    lda ZP_R1
    cmp ZP_BEST_HI
    beq @ok
@bad:
    inc ZP_BEST_ID_L
    bne @ok
    inc ZP_BEST_ID_H
@ok:
    clc
    lda ZP_BEST_LO
    adc ZP_IDX
    sta ZP_BEST_LO
    bcc :+
    inc ZP_BEST_HI
:
    inc ZP_LEN
    bne @b_lp
    inc ZP_IDX
    bne @a_lp
    ldy #0
    lda ZP_BEST_ID_L
    sta (ZP_YPTR),y
    iny
    lda ZP_BEST_ID_H
    sta (ZP_YPTR),y"#;
    let (out, cyc) = run_primitive_batch(root, "prim_mul8", mul8_body, &[0u8], 1, 2)?;
    if out != [0, 0] {
        return Err(format!("mul8x8_u: {} of 65536 products wrong or Y not preserved", u16::from_le_bytes([out[0], out[1]])));
    }
    println!("[T0] 65536/65536 mul8x8_u products exact, {cyc} fixture cycles");

    // 3. mul24x8_u: every multiplier against edge and random 24-bit operands.
    let mut rng = SplitMix64::new(7624);
    let mut m24: Vec<(u32, u8)> = Vec::new();
    for m in 0..=255u8 {
        for a in [0u32, 1, 0xFF, 0x100, 0xFFFF, 0x1_0000, 0x7F_FFFF, 0x80_0000, 0xFF_FFFF, 0xFF_00FF, 0x00_FF00] {
            m24.push((a, m));
        }
        for _ in 0..5 {
            m24.push(((rng.next_u64() >> 8) as u32 & 0xFF_FFFF, m));
        }
    }
    let mul24_body = r#"    ldy #0
    lda (ZP_XPTR),y
    sta ZP_A0
    iny
    lda (ZP_XPTR),y
    sta ZP_A1
    iny
    lda (ZP_XPTR),y
    sta ZP_A2
    iny
    lda (ZP_XPTR),y
    jsr mul24x8_u
    ldy #0
    lda ZP_R0
    sta (ZP_YPTR),y
    iny
    lda ZP_R1
    sta (ZP_YPTR),y
    iny
    lda ZP_R2
    sta (ZP_YPTR),y
    iny
    lda ZP_R3
    sta (ZP_YPTR),y
    iny
    lda ZP_A0
    sta (ZP_YPTR),y
    iny
    lda ZP_A1
    sta (ZP_YPTR),y
    iny
    lda ZP_A2
    sta (ZP_YPTR),y"#;
    let mut n24 = 0usize;
    for (bi, chunk) in m24.chunks(512).enumerate() {
        let mut input = Vec::new();
        let mut expected = Vec::new();
        for &(a, m) in chunk {
            input.extend_from_slice(&a.to_le_bytes()[..3]);
            input.push(m);
            expected.extend_from_slice(&(a * m as u32).to_le_bytes());
            expected.extend_from_slice(&a.to_le_bytes()[..3]);
        }
        let (out, _) = run_primitive_batch(root, &format!("prim_mul24_{bi}"), mul24_body, &input, 4, 7)?;
        if out != expected {
            let i = out.chunks(7).zip(expected.chunks(7)).position(|(g, w)| g != w).unwrap_or(0);
            return Err(format!("mul24x8_u mismatch for a={:#08x} m={}", chunk[i].0, chunk[i].1));
        }
        n24 += chunk.len();
    }
    println!("[T0] {n24}/{n24} mul24x8_u products exact (all 256 multipliers)");

    // 4. mul16x16_u and mul16x16_s: edge and random operands, Y preserved.
    let mut p16: Vec<(u16, u16)> = Vec::new();
    let edges = [0u16, 1, 2, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000, 0x8001, 0xFF00, 0xFFFE, 0xFFFF];
    for &a in &edges {
        for &b in &edges {
            p16.push((a, b));
        }
    }
    while p16.len() < 2048 {
        let r = rng.next_u64();
        p16.push((r as u16, (r >> 16) as u16));
    }
    for signed in [false, true] {
        let entry = if signed { "mul16x16_s" } else { "mul16x16_u" };
        let body = format!(
            r#"    ldy #0
    lda (ZP_XPTR),y
    sta ZP_A0
    iny
    lda (ZP_XPTR),y
    sta ZP_A1
    iny
    lda (ZP_XPTR),y
    sta ZP_B0
    iny
    lda (ZP_XPTR),y
    sta ZP_B1
    ldy #$A5
    jsr {entry}
    sty ZP_T2
    ldy #0
    lda ZP_R0
    sta (ZP_YPTR),y
    iny
    lda ZP_R1
    sta (ZP_YPTR),y
    iny
    lda ZP_R2
    sta (ZP_YPTR),y
    iny
    lda ZP_R3
    sta (ZP_YPTR),y
    iny
    lda ZP_A0
    sta (ZP_YPTR),y
    iny
    lda ZP_A1
    sta (ZP_YPTR),y
    iny
    lda ZP_B0
    sta (ZP_YPTR),y
    iny
    lda ZP_B1
    sta (ZP_YPTR),y
    iny
    lda ZP_T2
    sta (ZP_YPTR),y"#
        );
        for (bi, chunk) in p16.chunks(448).enumerate() {
            let mut input = Vec::new();
            let mut expected = Vec::new();
            for &(a, b) in chunk {
                input.extend_from_slice(&a.to_le_bytes());
                input.extend_from_slice(&b.to_le_bytes());
                let (p, a_after, b_after) = if signed {
                    let p = (a as i16 as i32).wrapping_mul(b as i16 as i32) as u32;
                    (p, (a as i16).unsigned_abs(), (b as i16).unsigned_abs())
                } else {
                    (a as u32 * b as u32, a, b)
                };
                expected.extend_from_slice(&p.to_le_bytes());
                expected.extend_from_slice(&a_after.to_le_bytes());
                expected.extend_from_slice(&b_after.to_le_bytes());
                expected.push(0xA5);
            }
            let (out, _) = run_primitive_batch(root, &format!("prim_{entry}_{bi}"), &body, &input, 4, 9)?;
            if out != expected {
                let i = out.chunks(9).zip(expected.chunks(9)).position(|(g, w)| g != w).unwrap_or(0);
                return Err(format!("{entry} mismatch for a={:#06x} b={:#06x}", chunk[i].0, chunk[i].1));
            }
        }
        println!("[T0] {}/{} {entry} products exact", p16.len(), p16.len());
    }
    Ok(())
}

/// docs/math.md 2.2 from the emitted scale alone: q = clamp(round(v / t), -127, 127) with
/// t = m * 2^-e real units and v in Q(q_bits), ties away from zero, in exact integers.
/// Independent of the reference quantizer, so T0 checks the rule and not only the old code.
fn exact_quant_rule(v: i16, m: u8, e: u8, q_bits: i32) -> i8 {
    if m == 0 {
        return 0;
    }
    let d = i32::from(e) - q_bits;
    let a = i128::from(v).abs();
    let (num, den) = if d >= 0 { (a << d, i128::from(m)) } else { (a, i128::from(m) << -d) };
    let q = ((2 * num + den) / (2 * den)).min(127) as i8;
    if v < 0 { -q } else { q }
}

/// Assemble and run the cart quantizer on one vector; returns (q, m_x, e_x).
fn run_cart_quantize(root: &Path, name: &str, v: &[i16], q_bits: i32) -> Result<(Vec<i8>, u8, u8), String> {
    let len = v.len();
    let asm = format!(
        r#"{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/{name}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/rmsnorm.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    sta ZP_XPTR
    sta ZP_YPTR
    lda #$EE
    sta PV_SP+1
    lda #$60
    sta ZP_XPTR+1
    lda #$70
    sta ZP_YPTR+1
    lda #{len}
    sta ZP_LEN
    lda #{q_bits}
    sta ZP_OUTQ
    jsr quantize_vec_i16
    lda ZP_MX
    sta $70B0
    lda ZP_EX
    sta $70B1
    lda #$00
    sta ZP_A0
    lda #$70
    sta ZP_A1
    lda #$B2
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/{name}_out.bin"
"#
    );
    let (raw, _) = assemble_and_run(root, name, &asm, &pack_i16_le(v), true)?;
    Ok((raw[..len].iter().map(|&b| b as i8).collect(), raw[0xB0], raw[0xB1]))
}

fn block_shift(max_abs: i32) -> (i32, i32) {
    let (mut nm, mut sh) = (max_abs, 0);
    while nm >= 256 { nm >>= 1; sh += 1; }
    while nm < 128 { nm <<= 1; sh -= 1; }
    (nm, sh)
}

/// quantize_vec_i16 against the reference and against an exact rounding of v / t: random
/// vectors over every block shift (-7..8), then, for every shift and several mantissas, every
/// rounding boundary of every output level (the magnitude just below and at it, so each
/// exact tie), the clamp boundary, both signs, and the int16 extremes, in both Q formats.
fn test_quantize_vec(root: &Path, iref: &IntTransformer) -> Result<(), String> {
    println!("[T0] Testing quantize_vec_i16 (one rounding) across all block shifts...");
    let mut vectors: Vec<(Vec<i16>, i32)> = Vec::new();
    let mut rng = SplitMix64::new(7677);
    let maxima: [i32; 20] = [1, 2, 3, 100, 127, 128, 129, 255, 256, 257, 511, 1000, 4095, 8191, 16383, 16384, 20000, 32767, 32768, 24577];
    for (ci, &m) in maxima.iter().enumerate() {
        let len = if ci % 3 == 0 { 172 } else { 64 + ci };
        let q_bits = if ci % 2 == 0 { 11 } else { 9 };
        let mut v: Vec<i16> = Vec::with_capacity(len);
        let peak = if m == 32768 { i16::MIN } else if ci % 4 == 1 { -(m as i16) } else { m as i16 };
        v.push(peak);
        while v.len() < len {
            v.push(rng.range_i32(-m, m + 1).clamp(-32768, 32767) as i16);
        }
        vectors.push((v, q_bits));
    }
    // Boundary sweeps: for each shift sh, maxima at the bottom, middle and top of its range.
    let table_scale = |max_abs: i32| iref.quantize_vec_i16(&[max_abs.min(32767) as i16], 11).1;
    for sh in -7..=8i32 {
        let (lo, hi) = if sh >= 0 { (128 << sh, ((256 << sh) - 1).min(32768)) } else { (128 >> -sh, (256 >> -sh) - 1) };
        let lo = lo.min(32768);
        let mut picks = vec![lo, hi, (lo + hi) / 2];
        // a maximum whose mantissa is even, so exact ties exist below it
        if let Some(even) = (lo..=hi).rev().find(|&x| x <= 32767 && table_scale(x) % 2 == 0) {
            picks.push(even);
        }
        picks.sort_unstable();
        picks.dedup();
        for (pi, &max_abs) in picks.iter().enumerate() {
            let q_bits = if (sh + pi as i32) % 2 == 0 { 11 } else { 9 };
            let probe: Vec<i16> = vec![if max_abs == 32768 { i16::MIN } else { max_abs as i16 }];
            let (_, m, _) = iref.quantize_vec_i16(&probe, q_bits);
            let k = 8 - sh;
            let m = i32::from(m);
            // magnitudes a with (a << k) crossing m * (2q - 1), i.e. round(v / t) stepping to q
            let mut mags: Vec<i32> = vec![0, 1, max_abs, max_abs - 1];
            for q in 1..=128i32 {
                let b = (m * (2 * q - 1) + (1 << k) - 1) >> k;
                mags.extend([b - 1, b, b + 1]);
            }
            mags.retain(|&a| (0..=max_abs).contains(&a));
            mags.sort_unstable();
            mags.dedup();
            let mut all: Vec<i16> = Vec::new();
            for (i, &a) in mags.iter().enumerate() {
                let pos = a.min(32767) as i16;
                let neg = (-a) as i16;
                if i % 2 == 0 { all.extend([pos, neg]); } else { all.extend([neg, pos]); }
            }
            for chunk in all.chunks(171) {
                let mut v = vec![if max_abs == 32768 { i16::MIN } else if pi % 2 == 0 { max_abs as i16 } else { -(max_abs as i16) }];
                v.extend_from_slice(chunk);
                vectors.push((v, q_bits));
            }
        }
    }
    let (mut elems, mut ties, mut clamps, mut negs) = (0usize, 0usize, 0usize, 0usize);
    let mut shifts = std::collections::BTreeSet::new();
    for (ci, (v, q_bits)) in vectors.iter().enumerate() {
        let max_abs = v.iter().map(|&x| i32::from(x).abs()).max().unwrap_or(0);
        let (_, sh) = block_shift(max_abs.max(1));
        shifts.insert(sh);
        let (exp_q, exp_m, exp_e) = iref.quantize_vec_i16(v, *q_bits);
        let (got, m, e) = run_cart_quantize(root, &format!("qv_{ci}"), v, *q_bits)?;
        if got != exp_q || m != exp_m || e != exp_e {
            return Err(format!("quantize_vec_i16 differs from the reference for max {max_abs} (shift {sh}, Q{q_bits})"));
        }
        for (&x, &q) in v.iter().zip(&got) {
            let rule = exact_quant_rule(x, m, e, *q_bits);
            if q != rule {
                return Err(format!("quantize_vec_i16 gave {q} for {x}, exact rounding of v / t is {rule} (m {m}, e {e}, Q{q_bits})"));
            }
            let d = i32::from(e) - q_bits;
            let a = i128::from(x).abs();
            let (num, den) = if d >= 0 { (a << d, i128::from(m)) } else { (a, i128::from(m) << -d) };
            ties += usize::from(den > 0 && (2 * num) % (2 * den) == den);
            clamps += usize::from(den > 0 && 2 * num >= 255 * den);
            negs += usize::from(x < 0);
            elems += 1;
        }
    }
    if shifts.len() != 16 || ties == 0 || clamps == 0 {
        return Err(format!("quantize_vec_i16 sweep too narrow: {} shifts, {ties} ties, {clamps} clamps", shifts.len()));
    }
    println!(
        "  [PASS] quantize_vec_i16: {}/{} vectors, {elems} elements exact vs reference and exact round(v / t) \
         (shifts -7..8, {ties} ties, {clamps} clamps, {negs} negative)",
        vectors.len(),
        vectors.len()
    );
    Ok(())
}

pub fn run_t0_suite(repo_root: &Path, tables_dir: &Path) -> Result<(), String> {
    let mut iref = IntTransformer::load(tables_dir)?;
    test_math_primitives(repo_root)?;
    let cyc = test_matvec_qsq(repo_root, &iref)?;
    test_rmsnorm(repo_root, &mut iref)?;
    test_quantize_vec(repo_root, &iref)?;
    test_rope(repo_root, &mut iref)?;
    test_softmax(repo_root, &iref)?;
    test_guide_selection(repo_root)?;
    test_dry(repo_root)?;
    test_probability_division(repo_root)?;
    test_swiglu(repo_root, &mut iref)?;
    test_sampler_crc_reppen(repo_root, &iref)?;
    test_crc16_blocks(repo_root)?;
    test_rt_abi_lifecycle(repo_root)?;
    println!(
        "\nALL T0 6502 KERNEL PARITY TESTS PASSED (pure Rust)! (matvec_qsq = {:.2} cycles/MAC)",
        cyc
    );
    Ok(())
}

#[cfg(test)]
mod lifecycle_tests {
    use super::check_lifecycle_trace;

    #[test]
    fn rejects_missing_cases_and_wrong_observations() {
        let cases = include_str!("../../../test/abi/lifecycle-v1.txt");
        let trace = [1, 1, 0, 1, 3, 1, 1, 4, 1, 0, 1, 1, 2, 0x34, 2, 2, 0, 5, 0, 0, 1, 2];
        assert!(check_lifecycle_trace(cases, &trace).is_ok());
        assert!(check_lifecycle_trace(&cases.replace("01 04 01", "01 04 00"), &trace).is_err());
        assert!(check_lifecycle_trace(&cases.replace("cancel            00", ""), &trace).is_err());
    }
}
