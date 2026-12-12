# Text to console audio on the NES: a research brief

> **Status:** brief written before Waves 76 and 80, kept as the plan of record. Current cycle and fidelity figures are in the [cycle cost model](../cost-model.md), [harness and evals](../harness-and-evals.md) and [math.md](../math.md); results so far are listed in the [briefs index](README.md).

Scope: text in, 2A03 APU control out, on an unmodified NTSC NES running 6502 assembly. Host tools are Rust. Every cycle and byte figure here is labeled as a measurement from a cited source, my arithmetic from cited constants, or an estimate. No figure in this brief has been measured on a linked ROM. Under the repository's parity rule, each one stays a design budget until a cartridge build measures it.

## 1. Thesis in plain language

The NES should not try to play back a waveform. It should play a score. Pip should drive the APU as a formant instrument, one sound-chip frame at a time:

- the two pulse channels follow the first two resonances of the voice;
- the noise channel carries hiss and bursts;
- the triangle carries voicing or pitch;
- optionally, a few short 1-bit DMC clips supply the consonants that square waves cannot make.

There is good evidence that this can be intelligible:

- Sine-wave speech replaces each formant with a single whistle and can still carry the sentence, with no traditional speech cues present ([Remez et al. 1981, as described by Davis, MRC CBU](https://www.mrc-cbu.cam.ac.uk/people/matt.davis/sine-wave-speech)).
- The Votrax SC-01 class of chips reached 73% correct on the closed Modified Rhyme Test, with only a cascade formant synthesizer driven by stored phoneme targets ([Klatt 1987, Table VII](https://sail.usc.edu/~lgoldste/Ling582/Week%2013/Klatt1987.pdf)).

The control stream is tiny: tens of register writes per frame, about 1% of the CPU (estimate, Section 4). That leaves the game running, which the $4011 PCM approach historically did not.

The work that needs research has three parts:

1. Learn the score from real speech, by analysis-by-synthesis through an exact Rust model of the APU and its mixer.
2. Make the learned units phonetically discriminative rather than only spectrally close.
3. Prove intelligibility with blind listeners and two independent machine judges, against fair controls.

Pronunciation has large headroom. Published CMUdict systems sit near 5.5% phone error, against Pip's 21.02%, although the splits are not comparable. A 16 KiB decision-graph G2P plus a frequent-word exception list is the cheapest big win.

## 2. Literature review by theme

### 2.1 Classic low-resource synthesis and how it was scored

**Formant synthesis (Klatt).** Klatt's cascade/parallel synthesizer specifies its input as control parameters over time:

- As many as 20 control parameters vary over time, updated every 5 ms. Output is 10,000 samples per second at 12 bits.
- Sonorants can use cascade or parallel resonators. Frication must use parallel resonators.

Source: OCR of the original paper, [Klatt 1980, JASA 67(3)](https://www.fon.hum.uva.nl/david/ba_shs/2009/klatt-1980.pdf).

The 5 ms update interval is the reference point for this brief. NES frame-rate updates are 16.7 ms, 3.3 times coarser. Sub-frame updates at 240 Hz (4.2 ms) would match Klatt.

**Klatt's 1987 review** gives the most useful benchmark numbers for this project ([Klatt 1987, JASA 82(3) 737 to 793](https://sail.usc.edu/~lgoldste/Ling582/Week%2013/Klatt1987.pdf)).

Closed-response MRT, Table VII (after Logan et al. 1986 and Cooper et al. 1984):

| System | Error rate |
|---|---:|
| Votrax Type-n-Talk (SC-01) | 27% |
| Infovox | 12% |
| MITalk-79 | 7% |
| Prose-2000 3.0 | 6% |
| DECtalk 1.8 | 3% |
| Natural speech | 1% |

Open-response error was "typically 3 to 4 times" the closed-response error, with the same ranking.

Word intelligibility in sentences, Table IX:

| System | Harvard sentences correct | Haskins anomalous sentences correct |
|---|---:|---:|
| DECtalk | 95% | 87% |
| MITalk-79 | 93% | 79% |
| Prose-2000 | 84% | 65% |
| Natural speech | 99% | 98% |

SPIN in noise, Table X (after Chial 1985):

| System | Words correct |
|---|---:|
| Echo-II | 18% |
| Votrax Type-n-Talk | 40% |
| Votrax Personal Speech System | 65% |
| Natural speech | 91% |

These tables are the realistic ladder for a 2A03 voice. Type-n-Talk is the first rung, MITalk/Prose-class the aspirational one.

**Logan, Greene and Pisoni (1989).** The JASA paper tested ten rule-based systems with the MRT. Scores "formed a continuum," and DECtalk Paul equaled natural speech only for syllable-initial consonants ([Europe PMC record, DOI 10.1121/1.398236](https://www.ebi.ac.uk/europepmc/webservices/rest/search?query=PMCID:PMC3507386&format=json&resultType=core); I read only the abstract because the full text was blocked).

**LPC (Speak & Spell, TMS5220).** The TMS5220 data sheet ([scan](https://www.shot.org/mirrors/misc/mindcandydvd.com/pub/drivers/tms5220.pdf), OCR) gives:

- an 8 kHz sample rate and 40 Hz frames (25 ms);
- 12 coded parameters per frame: energy 4 bits, pitch 6 bits, K1 to K10 at 5, 5, 4, 4, 4, 4, 4, 3, 3, 3 bits;
- a full frame of 49 bits plus 1 repeat bit, 50 bits in total.

My arithmetic: the full-frame ceiling is 50 x 40 = 2,000 bit/s. Klatt reports that the Speak & Spell stored words at "about 1000 bits/s" ([Klatt 1987](https://sail.usc.edu/~lgoldste/Ling582/Week%2013/Klatt1987.pdf)).

These figures are a useful yardstick for a learned APU stream. Four bytes per 60 Hz frame is 1,920 bit/s, the same order of magnitude.

**Votrax SC-01.** The SC-01 (1980) has 64 phonemes ([Wikipedia: Votrax](https://en.wikipedia.org/wiki/Votrax)). Klatt describes it as a cascade formant synthesizer, with low-pass smoothing that turns stepwise phoneme targets into continuous control tracks, paired with the Elovitz et al. letter-to-sound rules ([Klatt 1987](https://sail.usc.edu/~lgoldste/Ling582/Week%2013/Klatt1987.pdf)). The smoothing is the lesson for Pip. Targets plus interpolation, not raw steps, made a 64-unit inventory usable.

**SAM (1982)** ran on 6502 machines and drove a 4-bit volume DAC on the C64.

- Mark Barton wrote it, and it shipped for the Apple II, Atari 8-bit and C64 ([Wikipedia](https://en.wikipedia.org/wiki/Software_Automatic_Mouth)).
- On the C64, speech blanks the screen, and Atari output distorts with display DMA on.
- The reverse-engineered C port shows the synthesis model: two sines plus one rectangle at three formant frequencies, A1 sin(f1 t) + A2 sin(f2 t) + A3 rect(f3 t), sharing one periodicity.
- The mixer is a roughly 26-instruction 6502 routine that uses a multiplication table.
- Some fricatives such as /s/ come from a table of random values ([s-macke/SAM](https://www.github.com/s-macke/SAM)).

This matters because SAM's model is already "three formant tones plus noise," which maps directly onto pulse, pulse, triangle and noise.

**Diphones.** Klatt counts about 40 x 40 = 1,600 possible diphones. Systems may need up to 8,000 with stress and allophone variants. The diphone approach "has had considerable success" since Dixon and Maxey (1968) ([Klatt 1987](https://sail.usc.edu/~lgoldste/Ling582/Week%2013/Klatt1987.pdf)). Section 4 shows that an APU-control diphone inventory fits in one 16 KiB bank. A PCM diphone inventory does not.

### 2.2 NES-specific facts and prior practice

The APU constants, all from nesdev:

- **Pulse:** f = fCPU / (16 (t + 1)) with an 11-bit t. The channel is silenced for t < 8. Writing $4003/$4007 resets the phase and restarts the envelope ([APU](https://www.nesdev.org/wiki/APU)).
- **Triangle:** one octave below a pulse with the same timer value.
- **Frame counter:** clocks envelopes at about 240 Hz and length and sweep at about 120 Hz.
- **Noise:** 16 NTSC periods from 4 to 4,068 CPU cycles. Mode 1 gives a 93-step or 31-step sequence ([APU Noise](https://www.nesdev.org/wiki/APU_Noise)).
- **Mixer:** nonlinear. pulse_out = 95.88 / (8128 / (p1 + p2) + 100), and the DMC level sits inside the tnd_out denominator ([APU Mixer](https://www.nesdev.org/wiki/APU_Mixer)). A $4011 level therefore changes triangle and noise loudness, so a learned score must be fitted through this exact mixer, not a linear sum.
- **DMC:** 16 NTSC rates from 4,181.71 Hz (428 cycles) to 33,143.9 Hz (54 cycles).
  - Samples start at $C000 + 64A. The maximum length is 16L + 1 = 4,081 bytes, which is my arithmetic.
  - Each bit moves the 7-bit level by plus or minus 2.
  - DMA halts the CPU 1 to 4 cycles per fetched byte and can corrupt controller reads on the 2A03 ([APU DMC](https://www.nesdev.org/wiki/APU_DMC)).
- **DMC IRQ as a timer:** the IRQ can serve as a coarse timer if the code measures its 8-clock phase ([nesdev mirror, APU DMC](https://nesdev-wiki.nes.science/wikipages/APU_DMC.xhtml)).

Prior practice in commercial games:

- $4011 PCM is "intensive use of the CPU," and games "usually halt all other gameplay" ([PSG](https://www.nesdev.org/wiki/PSG)).
- A nesdev forum census of raw-PCM games found the following ([thread](https://nesdev.nes.science/f6/t16117.xhtml)):
  - Bayou Billy writes $4011 roughly every 86 cycles, about 20.8 kHz by my arithmetic.
  - Gauntlet II plays about 5.2 kHz PCM without stopping play.
  - Battletoads and Robodemons pause.
  - Big Bird's Hide and Speak splits samples around its mouth animation updates.

No source I found shows open-vocabulary TTS on the NES using frame-rate register control. That is the gap.

### 2.3 Modern tiny TTS and neural codecs as teachers

| System | What the source says | What transfers |
|---|---|---|
| [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) | 82M parameters, StyleTTS 2 plus ISTFTNet, misaki G2P, a few hundred hours of data, Apache-2.0 | Clean single-speaker teacher with internal durations. Its G2P is a Python package, so feed it phones directly. |
| [Pocket TTS](https://huggingface.co/kyutai/pocket-tts) | About 100M parameters, CPU-only, about 6x real time on an M4 MacBook Air using 2 cores; the model card links the paper "Continuous Audio Language Models" | Second teacher voice, for diversity. I did not check its license. |
| [Piper](https://github.com/rhasspy/piper) | "Fast, local neural text to speech." Archived 6 Oct 2025, with development moved to OHF-Voice/piper1-gpl | ONNX teacher. Voice licenses vary by dataset. |
| [EnCodec](https://arxiv.org/abs/2210.13438) (Défossez et al. 2022) | Quantized latent space, multiscale spectrogram adversary, loss balancer | Training recipe for a quantizer. |
| [WavTokenizer](https://arxiv.org/abs/2408.16532) (Ji et al., ICLR 2025) | One quantizer, 40 or 75 tokens per second at 24 kHz | A single codebook can work at low token rates. |
| [SNAC](https://arxiv.org/html/2410.14411) (Siuzdak et al. 2024) | Speech model with 12, 23 and 47 Hz codebook levels, 0.984 kbps | Coarse slow units plus fine fast units. This maps to diphone-level units plus per-frame residuals. |
| [Mimi](https://huggingface.co/kyutai/mimi) (Moshi) | 12.5 Hz, 1.1 kbps. Its first level is reported as semantically distilled from WavLM, with a split RVQ (secondary sources via search; not confirmed from the paper itself) | Add a phonetic distillation loss so units separate phones, not just spectra. |
| [LPCNet](https://arxiv.org/abs/1810.11846) (Valin and Skoglund, ICASSP 2019) | Linear prediction plus an RNN, under 3 GFLOPS | Put a cheap fixed DSP model in the loop and learn only the residual. |

Lessons that transfer to an APU codebook:

- **The decoder is fixed.** The decoder is the APU itself, so only the encoder and the unit inventory are learned. This is a codec with a frozen, non-differentiable, discrete decoder.
- **Few units suffice.** Low token rates with one codebook (WavTokenizer) support small inventories, but only with a strong decoder. The APU is weak, so expect to need diphone-scale inventories, not 64 units.
- **Losses.** Use multi-resolution spectral losses ([Parallel WaveGAN, Yamamoto et al., ICASSP 2020](https://arxiv.org/abs/1910.11480)) and DDSP-style matching ([Engel et al. 2020](https://arxiv.org/abs/2001.04643)). Add a phonetic distillation term, as Mimi does.
- **Teachers.** A teacher model supplies unlimited aligned audio with known phone durations, which replaces a Python forced aligner.
- **Rust only.** Running teachers through an ONNX runtime from Rust keeps the repository free of Python. This needs a stated dependency.

### 2.4 Grapheme to phoneme at tiny scale

[Yao and Zweig (Interspeech 2015)](https://arxiv.org/abs/1506.00196) used CMUdict with 107,877 training words, 5,401 validation words and 12,753 test words. Their Table 2 and Table 3:

| Model | PER | WER |
|---|---:|---:|
| Joint-sequence model (Bisani and Ney, Speech Communication 2008) | 5.88% | 24.53% |
| Bidirectional LSTM, 3 layers | 5.45% | 23.55% |
| Encoder-decoder LSTM | 7.53% | 29.21% |

I took the Bisani and Ney numbers from Yao's table; I did not open the 2008 paper.

[Black, Lenzo and Pagel (ESCA SSW 1998)](https://www.cstr.ed.ac.uk/downloads/publications/1998/Black_1998_a.pdf) trained per-letter CART trees on a three-letter context on each side. On CMUdict they reached 91.99% letters correct and 57.80% words correct. Short words were removed, and the scoring includes stress. In flite, CART trees compile to minimized FSTs:

- tree nodes shrink from 24,900 to 13,126 states;
- the rule set is "a little over 79 kilobytes" at 6 bytes per state ([flite paper](https://www.cs.cmu.edu/~awb/papers/ISCA01/flite/node7.html));
- the lexicon drops entries that the rules already get right.

[Pagel et al. 1998](https://arxiv.org/abs/cmp-lg/9808010) report lexicon size reductions of more than 1/20 with this approach.

[Yolchuyeva et al. (Interspeech 2019)](https://arxiv.org/abs/2004.06338) claim a transformer G2P that is smaller than prior models and beats them in WER. The abstract gives no numbers.

Klatt gives two further data points ([1987](https://sail.usc.edu/~lgoldste/Ling582/Week%2013/Klatt1987.pdf)):

- NETtalk had about 25,000 weights and was about 90% phoneme-correct on its own training set, which is weaker than good rules.
- A 2,000-word dictionary matches over 70% of the words in running text.

**Pip in context.** Pip's 21.02% PER (from [docs/voice-booth.md](../voice-booth.md)) is not comparable with the 5.45% figure:

- stress is stripped;
- the deterministic split differs;
- Pip uses one pronunciation per word and short words are kept.

The gap is still large enough to call G2P the cheapest quality lever. Two cheap additions stand out:

- **Exception list.** A frequency-ranked exception list improves token accuracy on real game text more than type-level PER suggests.
- **Decision graph.** A pruned decision graph is a natural 6502 structure: one byte question, two byte branches, walked in tens of cycles per letter (estimate).

### 2.5 Prosody and duration at tiny scale

**Klatt's duration rules.** Klatt's duration model is DUR = MINDUR + (INHDUR - MINDUR) x PRCNT / 100. His Table II rules include:

- pause insertion;
- clause-final and phrase-final lengthening;
- non-word-final shortening;
- polysyllabic shortening.

He also cites the observation that over 90% of bisyllabic nouns, but only about 15% of bisyllabic verbs, carry first-syllable stress ([Klatt 1987](https://sail.usc.edu/~lgoldste/Ling582/Week%2013/Klatt1987.pdf)).

On a 6502, this costs two bytes per phone (INHDUR, MINDUR), a handful of percentage rules, and one 8 x 8 multiply per phone. That is negligible.

**Learned alternative.** [FastSpeech 2 (Ren et al., ICLR 2021)](https://arxiv.org/abs/2006.04558) conditions on duration, pitch and energy extracted from speech and predicts them at inference. At NES scale, the equivalent is a small table of durations by phone and context class, fitted to teacher durations, with Klatt's rules as the control.

**Pitch.** Pitch in this design is either the triangle frequency or the phase-reset rate (Section 4). A declination line with a final fall, or a rise for "?", is a few bytes of rules.

### 2.6 Fitting APU control to speech

**Prior work on APU data and synth matching:**

- [NES-MDB (Donahue, Mao and McAuley, ISMIR 2018)](https://arxiv.org/abs/1806.04278) is the precedent for learning on NES audio data. It contains thousands of four-voice songs with expressive attributes, plus a renderer that emulates the audio processor.
- General synthesizer matching uses one of two routes. One is differentiable DSP ([DDSP](https://arxiv.org/abs/2001.04643)). The other is search, because square waves and discrete choices break automatic differentiation.
- [Yang, Jin, Barnes and Finkelstein (2023)](https://pixl.cs.princeton.edu/pubs/Yang_2023_WBS/yang-white-box-2023.pdf) show that typical AD libraries "provide incorrect gradients" at such discontinuities. They differentiate the synthesizer as a white-box program instead.

**Why search fits the APU.** The APU control space is small and fully discrete:

- 11-bit periods;
- 4-bit volumes;
- 2-bit duties;
- 16 noise periods.

The channels also carry phase and LFSR state across frames. So exact search is the natural primary method: beam search or Viterbi over frames through a bit-exact Rust renderer, with the continuous relaxation used only for initialization.

## 3. What intelligibility evaluation must look like

**Tests.**

- The MRT uses six-alternative closed sets of words that differ in an initial or final consonant (House et al. 1965, as described in [Klatt 1987](https://sail.usc.edu/~lgoldste/Ling582/Week%2013/Klatt1987.pdf)).
- The DRT scores voicing, nasality, sustention, sibilation, graveness and compactness separately ([Voiers, MIST 1999](https://www.isca-archive.org/mist_1999/voiers99_mist.html)).
- Harvard sentences and Haskins anomalous sentences separate segmental from contextual intelligibility (Klatt Table IX). The anomalous set matters here, because predictable sentences let listeners and ASR language models fill gaps.

**Quality standards.** Naturalness uses MUSHRA, [ITU-R BS.1534-3 (2015)](https://www.itu.int/rec/R-REC-BS.1534), with a hidden reference and anchors, or ACR MOS from [ITU-T P.800 (1996)](https://www.itu.int/rec/T-REC-P.800). [UTMOS](https://arxiv.org/abs/2204.02152) predicts MOS but was trained on Blizzard and VCC speech. On chiptune timbre it is out of domain and should be a diagnostic only.

**ASR-as-judge failure modes,** each with a mitigation:

1. **Hallucination.** [Koenecke et al. (2024)](https://arxiv.org/abs/2402.08021) found that roughly 1% of Whisper transcriptions contained entire invented phrases, concentrated where speech had long non-vocal stretches. Pauses in synthetic speech invite this. Mitigation: trim silence, log insertions separately, and cap the hypothesis length.
2. **Recognizer floor.** [Borodin et al. (2026)](https://arxiv.org/abs/2610.31470) show that the evaluation recognizer misses 33 to 67% of very rare words even in human recordings. Part of an apparent TTS error is ASR error. Mitigation: run the same recognizers on natural recordings of the same text and report the difference. Use at least two recognizer families.
3. **Language-model prior.** [Whisper](https://arxiv.org/abs/2212.04356) is trained on 680,000 hours of weakly supervised data, so it will reconstruct predictable sentences from fragments. Mitigation: add a phone-level judge with weaker lexical priors, such as a wav2vec 2.0 phoneme recognizer ([Xu, Baevski and Auli 2021](https://arxiv.org/abs/2109.11680)), and score anomalous sentences.
4. **Optimizing the judge.** If a unit inventory is trained with a recognizer-feature loss, that recognizer can no longer judge it. Hold out a different family, and treat humans as final.
5. **Listener learning and priming.** Sine-wave speech goes from whistles to fully intelligible once listeners hear the clear version, and listeners improve with exposure ([Davis](https://www.mrc-cbu.cam.ac.uk/people/matt.davis/sine-wave-speech)). Mitigation: no captions, one presentation per item, counterbalanced condition order, and naive listeners per condition. Report a first-exposure score separately.

Machine metrics also tend not to map linearly onto human scores ([Alharthi et al. 2023](https://arxiv.org/abs/2310.00706) propose an alternative ASR-trained-on-synthetic metric). Every reported ASR number should therefore be paired with at least a small human MRT panel before a claim is made.

## 4. Candidate synthesis paths with budgets

Constants: fCPU = 1,789,773 Hz. 1,789,773 / 60.1 = 29,780 cycles per frame.

**Path A: frame-rate formant score (60 Hz).** Each frame writes:

- pulse 1 and pulse 2 periods and volume/duty;
- noise period and volume;
- triangle period or enable.

Cost:

- **Writes:** about 10 register writes at about 8 cycles each (LDA abs,Y; STA) is about 80 cycles. This is an estimate.
- **Decode:** unit lookup, interpolation toward the target (SC-01 style smoothing) and the duration counter are estimated at 300 to 600 cycles.
- **Total:** under 700 cycles per frame, or 2.4% of the frame (estimate).
- **Range:** the pulse frequency floor is 1,789,773 / (16 x 2,048) = 54.6 Hz, which covers F1 and F2.
- **Resolution at 2 kHz:** t = 54.9, so one period step is about 36 Hz.
- **Triangle at 300 Hz:** t = 185.

Risks:

- 16.7 ms updates blur stops and fast transitions; Klatt used 5 ms.
- The noise channel is unfiltered, so /s/, /sh/ and /f/ differ only by noise period and volume.

**Path A+: sub-frame score (240 Hz).** Four updates per frame cost about 4 x 700 = 2,800 cycles, or 9.4% (estimate), plus IRQ entry and exit. Timer source by mapper:

- **MMC5:** the scanline IRQ, which only runs during rendering.
- **MMC1:** the DMC IRQ timer. It has coarse, phase-dependent granularity, and DMA can corrupt controller reads.

This matches Klatt's 5 ms control rate.

**Path B: pitch-synchronous phase reset (hypothesis).** A $4003 write resets pulse phase. Resetting a pulse tuned to a formant at the F0 rate, about 120 Hz or 14,915 cycles per period, gives a formant-wave (FOF-like) buzz with true pitch. The CPU cost is small: about 2 resets per frame per channel. The problems are timing:

- it needs a timer with low jitter, because jitter becomes roughness;
- DMC IRQ periods are (16L + 1) x 8 x rate cycles, which leaves a gap between 3,424 and 7,344 cycles that a single IRQ cannot reach (my arithmetic), so several IRQs must be chained.

I found no source that documents this exact use. Treat it as an experiment.

**Path C: hybrid DMC consonants.** Store short 1-bit DMC clips for /s/, /sh/, /f/, /th/, /ch/ and the release bursts. Budget at rate $C (16,885 Hz, 2,111 bytes/s):

- a 100 ms /s/ costs about 211 bytes (my arithmetic);
- 8 clips of about 200 bytes cost about 1.6 KB (estimate).

Constraints:

- **CPU:** DMA steals at most 4 cycles per byte, about 141 cycles per frame at this rate (my arithmetic).
- **Placement:** clips must live at $C000 to $FFFF, which on SXROM is the fixed bank, so they compete with code for space.

**Path D: SAM-class software synthesis through $4011.** At 8 kHz there are 223.7 cycles per sample (my arithmetic). SAM's roughly 26-instruction mixer costs an estimated 80 to 100 cycles. That is about 40% of the CPU in total, but in cycle-timed form it leaves little usable time for the game. Historical games paused ([PSG](https://www.nesdev.org/wiki/PSG), [forum census](https://nesdev.nes.science/f6/t16117.xhtml)).

**Path E: LPC decode on the 6502.** A 10-pole lattice at 8 kHz needs about 20 multiplies per sample, which is 160,000 multiplies per second. At an estimated 30 to 60 cycles per table multiply, that is 4.8 to 9.6 million cycles per second. This exceeds the 1.79 MHz CPU, so it is infeasible in real time.

**Path F: raw sample playback (control).**

| Format | Data rate | Notes |
|---|---|---|
| DMC at rate $8 (9,419.86 Hz) | 1,177 bytes/s | |
| DMC at rate $0 | 523 bytes/s | |
| 4-bit packed $4011 at 8 kHz | 4,000 bytes/s | All CPU |

At equal bytes to the first design below (about 11.7 KB), DMC at rate $8 holds 9.9 s of canned audio. Spread across 1,521 diphones, it gives about 7.7 bytes each, or 6.6 ms. Raw samples can therefore win on a fixed script but cannot do open vocabulary at this byte count. The controls must test both cases.

## 5. Ranked experiments

All experiments use the same frozen Harvard and anomalous-sentence lists, an MRT and DRT word set, a fixed scoring receipt, and these four controls:

- **C1:** the current authored Pip voice.
- **C2:** the letter-only G2P control (42.53% PER) feeding the best renderer.
- **C3:** raw DMC playback at equal ROM bytes, both canned and as DMC diphones.
- **C4:** natural speech at the same loudness.

Machine judges are Whisper and a wav2vec 2.0 phoneme recognizer, each also run on C4. The thresholds below are proposed, not derived.

**E1. Oracle ceiling of the control space (first, it gates everything).** For 50 natural utterances:

1. Search per-frame APU parameters with beam search through the exact Rust APU and mixer at 60, 120 and 240 Hz.
2. Run the same search with and without Path C clips.
3. Score with both judges on held-out utterances, plus a 20-listener MRT.

Kill criteria:

- If the 240 Hz oracle with DMC clips does not beat Type-n-Talk-class closed MRT accuracy (73%), the APU-native approach cannot reach the target. Pivot to Path D or E variants.
- If the 60 Hz oracle is within 3 points of the 240 Hz oracle, drop sub-frame timing.

**E2. Channel role ablation.** On oracle fits, compare these mappings:

- (P1 = F1, P2 = F2, triangle = F0 voice bar);
- (triangle = F1, P1 = F2, P2 = F3);
- Path B phase reset.

Also compare duty settings, and report DRT feature scores. Kill a mapping that loses more than 5 DRT points on voicing or nasality to the best mapping.

**E3. Unit inventory rate-distortion.** With oracle phones and durations, compare:

- (a) the planned 64 units x 4 frames x 4 bytes, 1,088 bytes;
- (b) a 256-entry frame VQ with per-diphone index sequences, about 11.7 KB;
- (c) full per-diphone frame vectors, about 24 KB;
- (d) C3 DMC diphones at equal bytes.

Plot intelligibility against ROM bytes. Train units with a multi-resolution spectral loss plus a phone-posterior loss, judged by a held-out recognizer family. Kill (a) if it trails (b) by more than 10 MRT points.

**E4. G2P within 16 KiB.** Variants:

- CART or decision graph pruned to 13 to 16 KiB;
- Pip table plus a frequency-ranked exception list in the remaining 3,072 bytes;
- a stress bit added.

Report on the same split:

- PER;
- word accuracy;
- token-weighted word accuracy on a game-text corpus.

Kill a variant whose gain over Pip's 21.02% PER is under 2 points at equal bytes.

**E5. Durations and prosody.** Compare a fixed duration, Klatt's rule formula, and a learned table by phone and context class. Score duration error against teacher durations, then MRT, anomalous-sentence accuracy and MUSHRA. Keep rules if the learned table does not improve anomalous-sentence accuracy by at least 3 points.

**E6. End-to-end blind listening study.** Full pipeline against C1 to C4 and the earlier $4011 SAM-class experiment:

- MRT open and closed;
- Harvard and anomalous sentences;
- MUSHRA with a hidden reference and low anchor;
- first-exposure scores reported separately.

Claim success only if the new voice beats C1 on closed MRT with a non-overlapping 95% confidence interval. The interval is computed by bootstrapping over items and over listeners.

**E7. Speech with music.** Play the speech on P1, P2 and noise while game music keeps the triangle, and DMC if Path C is unused. Measure the MRT drop against solo speech. Kill a music arrangement that costs more than 5 points. Also measure the worst-frame cycle count with the busiest animation, as a measured number.

## 6. A concrete first design

The design has five stages:

1. **Text to phones:** Pip's current table, plus an exception list of up to 3,072 bytes in the same bank, plus a stress bit.
2. **Phones to diphone index sequences.**
3. **Frame codebook:** a 256-entry table of APU frame targets.
4. **Klatt-rule durations:** the middle frame of each unit stretches.
5. **Renderer:** a 60 Hz renderer that smooths toward targets, SC-01 style.

Frame vector, 4 bytes:

| Byte | Contents |
|---|---|
| 0 | Pulse 1 log-period |
| 1 | Pulse 2 log-period |
| 2 | Pulse 1 volume (4 bits) and pulse 2 volume (4 bits) |
| 3 | Noise volume (4 bits) and noise period (4 bits) |

Duty and triangle come from per-phone defaults.

ROM and RAM budget, all estimates:

| Item | Size |
|---|---|
| Frame codebook (256 x 4 B) | 1,024 B |
| Diphone offset table (1,521 x 2 B) | 3,042 B |
| Index sequences (about 5 B average) | 7,605 B |
| Duration table (39 phones x 2 B) | 78 B |
| Total, one 16 KiB bank | about 11.7 KB |
| RAM | under 48 B (queue, per-channel targets, interpolation state, duration counter) |

CPU: under 700 cycles per frame (estimate).

Training on the host, in Rust:

- **Corpus:** teacher audio from Kokoro or Piper, with known phone durations.
- **Fit:** beam-search APU fits, as in E1.
- **Codebook:** k-means or VQ over fitted frames.
- **Diphones:** a medoid sequence per diphone.
- **Fine-tuning:** fine-tune the codebook entries on rendered audio with the spectral plus phone-posterior loss.

Upgrade path, only if the experiments justify it: Path A+ and Path C if E1 shows they pay. The fallback is the 64-unit codebook (1,088 bytes) for games short on ROM.

## 7. Risks

- **Ceiling risk.** Square-wave formant tracks may cap intelligibility below the SC-01 class, because odd harmonics land on false formants and the noise channel is unfiltered. E1 measures this first.
- **Timing risk on MMC1.** The DMC IRQ timer is coarse, and DMC DMA corrupts controller reads, so sub-frame and Path C work need a read workaround and separate evidence for each mapper.
- **Judge risk.** ASR hallucination, rare-word floors and language-model priors can inflate or deflate scores, and training against a recognizer can game it. Two judge families, natural-speech baselines and human panels are required.
- **Teacher and licensing risk.**
  - Teacher voices and datasets carry licenses: Kokoro is Apache-2.0, Piper voices vary, and I did not check Pocket TTS.
  - CMUdict terms already apply.
  - Running teachers from Rust needs an ONNX runtime dependency with a stated need.
- **Listener risk.** Learning and caption priming inflate scores. Report first-exposure results without captions.
- **Comparability risk.** Pip's PER is not comparable with published CMUdict figures until it is rescored on a standard split, with and without stress.
- **Music risk.** Speech takes over three channels and shares the nonlinear DACs, so music arrangement becomes part of the speech design.
