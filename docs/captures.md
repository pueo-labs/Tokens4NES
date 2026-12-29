# NES cartridge capture gallery

## README frames

The [project README](../README.md) highlights Midnight Signal and Imagine. All nine featured cartridge frames live in [captures/readme](captures/readme) and the Imagine galleries below. `cargo t4n captures readme` renders them from the `build-all` ROMs with fixed controller scripts, and [their manifest](captures/readme/manifest.json) records each script, frame, PNG digest and ROM SHA-256. The `specialty` CI stage regenerates both the [original cat](captures/imagine/cat.png) and the [layered cat](captures/studio/cat.png). `cargo t4n ci readme-captures` fails if any committed frame or ROM digest no longer matches.

| Midnight Signal | Nib on Midnight Desk | Imagine |
| :---: | :---: | :---: |
| [![Midnight Signal title: a gold lighthouse beam over a blue coastline](captures/readme/midnight-signal.png)](captures/readme/4x/midnight-signal.png) | [![Nib sketching under Midnight Desk while the model thinks, layer 1 of 5](captures/readme/nib-midnight-desk.png)](captures/readme/4x/nib-midnight-desk.png) | [![Imagine's drawing for the typed prompt CAT](captures/studio/cat.png)](captures/readme/4x/studio/cat.png) |
| **Pulse Deck** | **Second Shift** | **Tin Roof Rally** |
| [![Pulse Deck, a 2A03 dance groovebox with save and load chords](captures/readme/pulse-deck.png)](captures/readme/4x/pulse-deck.png) | [![Second Shift's dance floor and sequencer](captures/readme/second-shift.png)](captures/readme/4x/second-shift.png) | [![Doubles rally on a rooftop court at sunset](captures/readme/tin-roof-rally.png)](captures/readme/4x/tin-roof-rally.png) |
| **TURTLE** | **Low Water Village** | **Idea Forge** |
| [![Moonlit pond where the turtle ponders while the narrator thinks](captures/readme/turtle.png)](captures/readme/4x/turtle.png) | [![Waterfront homes and a ferry landing](captures/readme/low-water.png)](captures/readme/4x/low-water.png) | [![Idea card FAIR RALLY, a race through an old mine, while Nib drafts the next title](captures/readme/idea-forge.png)](captures/readme/4x/idea-forge.png) |

### How the NES draws the cat

The model turns controller text into a sketch. The NES finds the silhouette, adds fill, scales the subject and packs the result into background tiles. Try STRIPED CAT or FROG OVER CAR in [Imagine Studio](studio.md). Unfamiliar subjects still give mixed results.

| Original decoder | Layered decoder |
| --- | --- |
| [![Original CAT with an uneven outline](captures/imagine/cat.png)](captures/readme/4x/imagine/cat.png) | [![Layered CAT with two ears and long whiskers](captures/studio/cat.png)](captures/readme/4x/studio/cat.png) |

## New cartridge galleries

[Pip’s Radio Booth](voice-booth.md) includes six mouth states, a captioned native session, an audio-only track and the exact model and cartridge identity.

[Tin Roof Rally](tin-roof-rally.md) shows the title, doubles court and match result. [Imagine Studio](studio.md) compares the layered cartridge with the original on controller-entered prompts, including unfamiliar subjects. Each gallery identifies its assembled ROM and replay.


Screenshots come from the assembled NES ROMs in independent MesenCE or the Rust NES emulator. Native resolution is 256x240. Click a screenshot for a crisp 1024x960 view. Each original pixel fills a 4x4 square. Later sections include controller recordings with audio, a blind listening panel and the ROM hashes. Physical NTSC evidence is tracked in [issue 3](https://github.com/pueo-labs/Tokens4NES/issues/3).

[Harbor Signal and Dusk Field Notes](game-components.md) show the harbor beacon after both radio calls and the two developed field prints. The [native tile study](native-tile-study.md) pairs original game backgrounds with their best 192-entry reconstructions.

## Cartridge color gallery

These native 256x240 frames come from ordinary controller sessions in the Rust NES emulator. Run `tokens4nes-cli scene-check` after building the ROMs to recreate the PNGs under `build/game-art/`. The local filename identifies the cartridge. Each SHA-256 identifies the complete ROM, including its weights. Earlier recordings below retain the palettes and timing of their named builds.

[Watch the moonlit pond, firefly call and Reed Hop at normal speed with NES audio](captures/moonlit-pond-41e76be55f425ef73f2c3d3a16b9f6f278884447002ba941706bc2509cf6c731.mp4).

| Game | Frame | Visible colors¹ | Cartridge SHA-256 |
| --- | ---: | ---: | --- |
| [midnight_signal_sxrom](captures/readme/4x/gallery/game-art/midnight_signal_sxrom.png) | 210 | 10 | `1039435f1d71cdf908b33527b8cfcf73ee3794e162f87dc26d3f6fc77bdbd942` |
| [midnight_signal_ja_sxrom](captures/readme/4x/gallery/game-art/midnight_signal_ja_sxrom.png) | 210 | 6 | `08599e8bc6641f7a6651f1eb472801f4ad783f3ff13937cb2304f5197517780d` |
| [turtle_sxrom](captures/readme/4x/gallery/game-art/turtle_sxrom.png) | 650 | 11 | `f71397282b8cfa3312bed970dddc2a31f0bfeca73a6f3eac8a90bbe6f5151637` |
| [low_water_sxrom](captures/readme/4x/gallery/game-art/low_water_sxrom.png) | 260 | 11 | `23e55515f4d362135f01b932b023022c507c04b7192dd1b31bead984136cdddb` |
| [notice_board_sxrom](captures/readme/4x/gallery/game-art/notice_board_sxrom.png) | 148 | 11 | `29a4272b16e9c369ed9501ff41e7f59feeb8e95ac0ba63ab787d5d3d79df6b4c` |
| [comet_dispatch_sxrom](captures/readme/4x/gallery/game-art/comet_dispatch_sxrom.png) | 293 | 7 | `9575f2cfa02989b5d4a091a661f442064dda5753fa8069975142763764c5060a` |
| [museum_sxrom](captures/readme/4x/gallery/game-art/museum_sxrom.png) | 248 | 4 | `adde1dcb56ad65c04469c91e8fec2d2d31169905f383bbcebaa62623be55d789` |
| [signal_chat_sxrom](captures/readme/4x/gallery/game-art/signal_chat_sxrom.png) | 290 | 4 | `962f120d70152c59b6ace7981789f80710eb4ce637414377f24b640015658f01` |
| [prompt_painter_sxrom](captures/readme/4x/gallery/game-art/prompt_painter_sxrom.png) | 480 | 7 | `6701ca76657e7ee64695f11c0b117cafde10a5dc826f21dbad8c1a5b09475ab6` |
| [signal_voice_sxrom](captures/readme/4x/gallery/game-art/signal_voice_sxrom.png) | 290 | 4 | `8c20a28dc29b780dad4ecb18e2fc7ac24a55a6b30d2210ceab0162dc2d1cc785` |
| [intermission_club_sxrom](captures/readme/4x/gallery/game-art/intermission_club_sxrom.png) | 360 | 4 | `33cc07c6790f62dc79944815563e4f906c33d79e3bebc01ebd044eef6c924a80` |
| [nowhere_am_sxrom](captures/readme/4x/gallery/game-art/nowhere_am_sxrom.png) | 290 | 4 | `99b23f26728e492a91a3cc2ede025591ac8ccb6135e812b5bb85f72f0bcba381` |
| [pulse_deck_sxrom](captures/readme/4x/gallery/game-art/pulse_deck_sxrom.png) | 190 | 4 | `f30d980c1c5da2d4023ba80db633e76cb52c03e2c49fd8d135466067a86d6ebb` |
| [second_shift_sxrom](captures/readme/4x/gallery/game-art/second_shift_sxrom.png) | 190 | 4 | `71a64fdd1b01aaaecf18337a7a6b9ea7a59f4b041e73fc9f2c3d8d863c28336e` |

¹ Colors occupying at least eight pixels in this frame. This counts the actual picture, including its backdrop.

## 1. Independent MesenCE 2.2.1 Captures (Stock Terminals & Midnight Signal)

Captured directly from official headless **MesenCE 2.2.1** via `tokens4nes-cli mesen-verify` (Issue `#5`) and `tokens4nes-cli mesen-midnight` (Issue `#19`), both running the generic driver `test/emu/mesen_driver.lua`:

| MesenCE 2.2.1 Midnight Signal Title (2bpp Lighthouse) | MesenCE 2.2.1 Ending 1 (Correction Filed) | MesenCE 2.2.1 Ending 2 (Raw Entry Kept) |
| :---: | :---: | :---: |
| [![MesenCE Midnight Signal Title](captures/mesen_ms_e1_title.png)](captures/readme/4x/gallery/mesen_ms_e1_title.png) | [![MesenCE Midnight Signal Ending 1](captures/mesen_ms_e1_ending.png)](captures/readme/4x/gallery/mesen_ms_e1_ending.png) | [![MesenCE Midnight Signal Ending 2](captures/mesen_ms_e2_ending.png)](captures/readme/4x/gallery/mesen_ms_e2_ending.png) |

| MesenCE 2.2.1 SXROM Terminal (Amber) | MesenCE 2.2.1 SXROM Inspector (Top-4 Q9) | MesenCE 2.2.1 MMC5 Terminal (Amber) | MesenCE 2.2.1 MMC5 Inspector (Top-4 Q9) |
| :---: | :---: | :---: | :---: |
| [![MesenCE SXROM Terminal](captures/mesen_sxrom_terminal.png)](captures/readme/4x/gallery/mesen_sxrom_terminal.png) | [![MesenCE SXROM Inspector](captures/mesen_sxrom_inspector.png)](captures/readme/4x/gallery/mesen_sxrom_inspector.png) | [![MesenCE MMC5 Terminal](captures/mesen_mmc5_terminal.png)](captures/readme/4x/gallery/mesen_mmc5_terminal.png) | [![MesenCE MMC5 Inspector](captures/mesen_mmc5_inspector.png)](captures/readme/4x/gallery/mesen_mmc5_inspector.png) |

## 2. Flagship Adventure & Cozy Slow-LLM Cartridges (Internal Rust Emulator)

In [the ferry investigation](player-notes.md) you can compare the clues before making the call. The earlier playthrough movies below preserve the versions named by their ROM digests.

[![The recording date and test code together on the radio log](captures/readme/ferry.png)](captures/readme/4x/ferry.png)

| Midnight Signal EN (SXROM Title) | Midnight Signal EN (Live 4-Tok Burst) | Midnight Signal EN (Model Inspector) | Midnight Signal JA (Kana-First UI) |
| :---: | :---: | :---: | :---: |
| [![Midnight Signal Title EN](captures/midnight_signal_title_en.png)](captures/readme/4x/gallery/midnight_signal_title_en.png) | [![Midnight Signal Live Burst EN](captures/midnight_signal_live_burst_en.png)](captures/readme/4x/gallery/midnight_signal_live_burst_en.png) | [![Midnight Signal Inspector EN](captures/midnight_signal_inspector_en.png)](captures/readme/4x/gallery/midnight_signal_inspector_en.png) | [![Midnight Signal JA Act 1](captures/midnight_signal_act1_ja.png)](captures/readme/4x/gallery/midnight_signal_act1_ja.png) |

| TURTLE: A Very Slow Journey (`TR01` Multi-Day Pond) | Low Water Village (`LW01` Memory RPG, `#28`) | Nowhere AM (`NA01` + `$4011` DAC Speech, `#31`) | Intermission Club (2-Room Comedy, `#27`) |
| :---: | :---: | :---: | :---: |
| [![TURTLE Slow Journey](captures/turtle_sxrom.png)](captures/readme/4x/gallery/turtle_sxrom.png) | [![Low Water Village](captures/low_water_sxrom.png)](captures/readme/4x/gallery/low_water_sxrom.png) | [![Nowhere AM Radio](captures/nowhere_am_sxrom.png)](captures/readme/4x/gallery/nowhere_am_sxrom.png) | [![Intermission Club](captures/intermission_club_sxrom.png)](captures/readme/4x/gallery/intermission_club_sxrom.png) |

## 3. Reusable Kit Examples & Research Cartridges (Internal Rust Emulator)

| Midnight Desk (`signal-chat`, `#10`/`#26`) | Prompt Painter (Lighthouse / Storm, `#6`) | Prompt Painter (Harbor / Clear, `#6`) | Signal Voice (2A03 Phoneme Synth, `#7`) |
| :---: | :---: | :---: | :---: |
| [![Signal Chat](captures/signal_chat_sxrom.png)](captures/readme/4x/gallery/signal_chat_sxrom.png) | [![Prompt Painter Lighthouse Storm](captures/prompt_painter_lighthouse.png)](captures/readme/4x/gallery/prompt_painter_lighthouse.png) | [![Prompt Painter Harbor Clear](captures/prompt_painter_harbor.png)](captures/readme/4x/gallery/prompt_painter_harbor.png) | [![Signal Voice](captures/signal_voice_sxrom.png)](captures/readme/4x/gallery/signal_voice_sxrom.png) |

| Village Notice Board (`notice-board`) | Museum of Missing Things (`museum`) | Comet Dispatch (60 Hz Action, `comet-dispatch`) | PULSE DECK (Endless 2A03 EDM Synth, `pulse-deck`) |
| :---: | :---: | :---: | :---: |
| [![Village Notice Board](captures/notice_board_sxrom.png)](captures/readme/4x/gallery/notice_board_sxrom.png) | [![Museum of Missing Things](captures/museum_sxrom.png)](captures/readme/4x/gallery/museum_sxrom.png) | [![Comet Dispatch](captures/comet_dispatch_sxrom.png)](captures/readme/4x/gallery/comet_dispatch_sxrom.png) | [![PULSE DECK 2A03 EDM Synth](captures/pulse_deck_sxrom.png)](captures/readme/4x/gallery/pulse_deck_sxrom.png) |

## 4. 6502 Agent Studio: Keyboard, Live Thinking HUD, `$4011` Voice & Benchmark (`pi-harness`)

| 6502 Agent Studio `[CHAT]` (On-Cart Keyboard + `tok512` + Tool) | 6502 Agent Studio `[BENCH]` (Live 60 Hz TTFT, 4-TOK, CRC & SAT) |
| :---: | :---: |
| [![6502 Agent Studio Chat & Keyboard](captures/pi_harness_chat.png)](captures/readme/4x/gallery/pi_harness_chat.png) | [![6502 Agent Studio Live 6502 Benchmark](captures/pi_harness_bench.png)](captures/readme/4x/gallery/pi_harness_bench.png) |

## Controller recordings at original NTSC pace

These silent 256 by 240 recordings sample every fourth MesenCE 2.2.1 frame at 15.0247 samples per second. They include the wait for inference. Audio quality and single-frame timing need separate measurements. The filenames include the complete SXROM image SHA-256. [NTSC frame timing](https://www.nesdev.org/wiki/Cycle_reference_chart)

| Route | Observable result |
| --- | --- |
| [Midnight Signal, English](captures/midnight_signal_sxrom-890fd862bc64e816a7d3e057cc976e9686bd7c4227f6292df8c2dd197b402601.mp4) | Answer the carrier, receive four matching tokens, file the correction. |
| [Midnight Signal, Japanese](captures/midnight_signal_ja_sxrom-7ce674cb64ff9f750ebc87edf2f0ce79d60a135d9a036deb7deb1e0dea3bda1f.mp4) | The same four matching English model tokens accompany the localized story. The ending uses the kana pattern table. |
| [Village Notice Board](captures/notice_board_sxrom-0de3778668b6a49784ee0ef8ce246f68841882867ec8a09fc2781bd8b4ed63df.mp4) | Ask the mill opening time and the pier contact, leave during a pending lookup, then read the archive. |
| [Museum of Missing Things](captures/museum-8e90d59b1dfb72a4684be910dfe3c6cd554509ef5a4b10939ab14a3baba84cb8.mp4) | Inspect three stands, compare marks, make a wrong accusation and solve six cases. |
| [Comet Dispatch](captures/comet_dispatch-e56d409976dc8f59a849edfb0e744a2d37f4f596eaa579b0288a01b9f3f418fd.mp4) | Catch three comets and read the sign-off for a clean shift. |
| [Midnight Desk](captures/signal_chat-af85a5b7d57081717f96b36bafba8dc137683e819d91bab7f0074c9997892eb7.mp4) | Choose WREN and the boat motif, receive four tokens and request another reply with the persona prefix resident. |
| [Prompt Painter](captures/prompt_painter-bb3098f464c0e1e9f73cd560511cc4b35617bd37b79c08758370e50eded064d6.mp4) | Paint a lighthouse, switch between final, changed and before views, then save and recall the postcard. |


### Cartridge recordings with NES audio

These controller runs include the complete wait and the audio rendered by Nestopia. Video samples every fourth NTSC frame. Audio uses the emulator's 48 kHz stereo output. Each filename includes the SHA-256 of the SXROM image. The capture host uses the emulator's video, audio and input callbacks. [Libretro callback specification](https://docs.libretro.com/development/cores/developing-cores/)

| Cartridge | Recorded controller interaction |
| --- | --- |
| [Signal Voice](captures/signal_voice-6696b5936b81b18469312c66b0c73b3697766bbb2b5433632f7611ffafa22c64.mp4) | Speak the first line, then press Right to hear the completed line again. |
| [Intermission Club](captures/intermission_club-37ba39f186a9724c0d690ac78d383a6413463123ba0d2298cbc8aab51ebd85a9.mp4) | Perform in the family room, change rooms, try the authored set and return. |
| [Low Water](captures/low_water-98e10b594828554e009b43dda73234f92d2f294d7d2ec5257747eff353dc3efe.mp4) | Open the ferry gate, take the lamp to the beds, then hear the inn rumor. |
| [Nowhere AM](captures/nowhere_am-945ab437552729527e172c20ecafb4bc4cdad720dc8e6ff1d4602d74ceddd4a9.mp4) | Enter R22 from the fixed edition and play the live broadcast with experimental speech. |
| [TURTLE](captures/turtle-c454b6f05de6bc163bdb2b19cde721fc5d730a6b209e3a10d11148cf4b807dc8.mp4) | Walk, nibble and tuck while four journal tokens are being generated. |

### Music at native tempo

All four videos contain Nestopia audio and play at the original NTSC pace. The three Pulse Deck performances use the same ROM, cold seed, House preset, gain and 6,250-frame window. Integrated loudness before encoding was -16.9 LUFS live, -16.9 LUFS rules and -17.0 LUFS pinned. The difference is audible in the harmony lane. The live and pinned controls have identical lead, bass and noise register events in the Rust replay.

- [Pulse Deck, four live edits](captures/pulse-live-256e5c68d762523d2f5976bb313f23fbf2768abaabb0566bc3f25346421e0ea2.mp4)
- [Pulse Deck, rules arranger](captures/pulse-rules-256e5c68d762523d2f5976bb313f23fbf2768abaabb0566bc3f25346421e0ea2.mp4)
- [Pulse Deck, written harmony pinned](captures/pulse-pinned-256e5c68d762523d2f5976bb313f23fbf2768abaabb0566bc3f25346421e0ea2.mp4)
- [Second Shift, complete 16-bar rules take](captures/second-shift-rules-28f7d8b3e113bb2619818d5f8b4ea5fea745a9c6be1405cb4e8930b5e267b110.mp4)

The [score and register receipts](music-replay.md) give the token, editable step and downbeat for every live change. Blind listener preference is unmeasured.

### Second Shift producer comparison

These four Nestopia captures use the same SXROM build, stock checkpoint, synthetic NES voices, starting motif, tempo and gain. The full wait is included. Each filename ends in the cartridge SHA-256.

- [Written rules arrangement](captures/second-shift-rules-00d3e96dc836b944a9dd502e3c1b21330da229e8088e94af0a8b256cecce254f.mp4)
- [Left requests space](captures/second-shift-space-00d3e96dc836b944a9dd502e3c1b21330da229e8088e94af0a8b256cecce254f.mp4)
- [Right requests lift](captures/second-shift-lift-00d3e96dc836b944a9dd502e3c1b21330da229e8088e94af0a8b256cecce254f.mp4)
- [Right requests lift, then B restores the written answer](captures/second-shift-revert-00d3e96dc836b944a9dd502e3c1b21330da229e8088e94af0a8b256cecce254f.mp4)

The written take starts near 3 seconds. The model-directed takes start near 61 seconds and change the answer at bar nine, near 76 seconds. Across matched 29.7-second performance windows each measured -15.5 LUFS integrated. Compare the second pulse against the returning lead. The event trace and pitch checks are in the [music replay](music-replay.md).

### Stock postcards and Studio lookup

- [Sky postcard on SXROM](captures/sky-postcard-eebf5639fc31d10b1c7c13259449e3675345f24f2ce0377775da6f0956662fae.mp4). The bird flies. At about 4:42 the generated phrase finishes. The player opens the postcard, keeps the line and resumes.
- [Sea postcard on MMC5](captures/sea-postcard-cb56c1a79af03658031a7bec019e191c964ae591990e5a0bb2b5bd2c73695bfc.mp4). The fish swims. At about 3:21 the phrase finishes. The player keeps the actual repeated fish wording.
- [Harbor lookup on Agent Studio](captures/studio-guide-82c8260fdda03308640934cadf695c2aafba7a7653bec366f5cebdc3b2df8ec1.mp4). The player edits the draft, checks an empty log, files a bell time, corrects it and reads the new time. B cancels the subsequent model turn.

Recordings use Nestopia at normal NTSC tempo with the original APU audio. The filename records the exact ROM SHA-256.

### Three games that remember

- [Midnight Signal in English](captures/signal-log-en-b3de927d0d67d4a1eb28b999ef13fe654e81eb3f3e0cdaba3e377f7904c75915.mp4). File a timestamp, listen again, follow the other bearing and reach the other ending.
- [Midnight Signal in Japanese](captures/signal-log-ja-3afdaa097bd99ef5c9da67cf837ebe2c97cda8051ca00eff5bc178582ce9004f.mp4). File the cadence first. The prior call appears in kana while the current clue stays readable.
- [Midnight Desk](captures/desk-place-ac6e63f7a9d194a30a58594b32bf7e069324b04dd175113526c6f69e25c0c89d.mp4). Set a quay, ask Mara, correct it to a hill, ask again and change the listener. The star marks the current listener’s saved choice.
- [Low Water Village](captures/low-water-return-377deeed6a87b82cae637bf59372d6d3d94d6eed0e3394144662d26aa79cb4ce.mp4). Speak to the ferryman, open his channel, bring the lamp and return to both villagers.

Each uncut Nestopia recording includes boot, ordinary controller input and the native APU at NTSC tempo. Both Midnight Signal routes play the authored game with the model off.

### Edited postcards and dispatch shifts

- [Harbor notices](captures/harbor-board-789f343f2e48780237e8b492fda90eb73ffdda850b4715f2f036533400bddbb6.mp4). Ask the crier, cancel, read the written harbor posting, consult its source and walk back to the mill.
- [Breakwater postcard](captures/paint-breakwater-9e713a7634a606585007c9a8cec7474dc4d0c566b6609975aa49088aed9e0de7.mp4). Paint a harbor, preview and keep a lower horizon, inspect the marked and original views, then hide the pier. The player saves and recalls the card after changing the draft.
- [Early final catch](captures/comet-safe-b8a7ffb52964f535b5db89dd7fed9499a6a43299348cb900a83fc42196e21f50.mp4). The three comets arrive home. The model completes the shift with "Once upon a time,".
- [Last-column rescue](captures/comet-rescue-b8a7ffb52964f535b5db89dd7fed9499a6a43299348cb900a83fc42196e21f50.mp4). The same three comets arrive home. The cart records the close save and the model completes "Tim and Lily were".

The two Comet recordings preserve the whole wait after the action. All four use the stock SXROM images at normal NTSC tempo in Nestopia.

### Five live performances

- [Intermission Club](captures/club-clock-62ddd3657a93c0b9e69caab1cabccf1abef97d685fe48b8f200138a0147bae0b.mp4). Hold Up and press A to play the short set. The written closer arrives on the clock.
- [Nowhere AM](captures/radio-slot-f6495bdcf7be71d2de6f06e2cfe4f49598509d0596c3b41bfb39fafb7075150e.mp4). Hold Start and press A for the short slot. The broadcast falls back to a bulletin for the current topic.
- [TURTLE](captures/turtle-evening-6022a464082082efc0158744f7d2526cff72473a3749586d60c14a6a394e484b.mp4). Move while the narrator works, then stop and hear the pond answer on the second pulse channel.
- [Second Shift](captures/shift-descending-fc0a3a69d278bd0057cdcc7685651e2a0135b2dc3cbb792e06e436ff3bc81990.mp4). After the first set, choose the falling hook and ask the producer for a new take. The sequencer carries the same hook into the return.
- [Signal Voice](captures/voice-three-ffb16724ce3df271843636281ba191ff8ed45f6bc5da8e2c9c51eb81dcdaaaeb.mp4). Hear all three generated captions, then compare silent and audible replay.

Each recording includes the original cartridge audio and ordinary controller input at NTSC tempo in Nestopia. The filename identifies the ROM by SHA-256.

## Station witness and continuous dance floor

Watch Mira respond to the paired station clues in [English](captures/witness-en-e71d0ecf2091b847b1ec93064ee6dec829947a66ef0721337e2b6978da4e8a1a.mp4) or [Japanese](captures/witness-ja-f54eb5d49ffb18480b1c047c7a45d68a2211e55cabe6bdcf5b4d1d0de601c561.mp4). The [uncut Second Shift session](captures/floor-live-31f2d26dc21a1a65751dc9f380d6aa36338553c7e0e73f0a2916140d5a5b025d.mp4) includes the time spent waiting for the model while the written arrangement plays. These are emulator recordings of the assembled cartridges.

The following ten audio takes come from the SXROM build with SHA-256 `31f2d26dc21a1a65751dc9f380d6aa36338553c7e0e73f0a2916140d5a5b025d`. Each contains sixteen bars at the native tempo, captured through Nestopia and level matched to -18 LUFS using constant gain. Compare the five takes within each hook. Before opening the key, record which take best preserves the hook, which creates space, which lifts the return, and where you heard the change. Ties are valid. The audio omits drafting time. The session video above includes it.

Descending hook: [A](captures/listen-a.flac), [B](captures/listen-b.flac), [C](captures/listen-c.flac), [D](captures/listen-d.flac), [E](captures/listen-e.flac).

Repeated hook: [F](captures/listen-f.flac), [G](captures/listen-g.flac), [H](captures/listen-h.flac), [I](captures/listen-i.flac), [J](captures/listen-j.flac).

<details>
<summary>Listening key</summary>

| Hook | Written baseline | Written Space | Written Lift | Model Space | Model Lift |
| --- | --- | --- | --- | --- | --- |
| Descending | C | E | A | B | D |
| Repeated | I | G | J | F | H |

</details>

## A game while the narrator thinks

The pond can be left running with its fireflies and two-note idle motif. During a live journal entry press Start to enter Reed Hop. Press A just before the reed reaches the turtle. Clearing it adds one to the streak. A missed hop makes a ripple and gives you another crossing. Start returns to the pond and B cancels the narration. The minigame ends when the journal is ready. [Watch the 36-second controller session with NES audio](captures/reed-hop-5e10dc7e2a63384fbeb32d9222556650fb0205d87588cea97bf9728edf18af8b.mp4).

### Grounded pond memories in TURTLE

TURTLE (`turtle_sxrom.nes` and `turtle_mmc5.nes`) conditions Moss's four-token live thought strictly on the three saved `TR01` journal facts (day, clovers nibbled, and steps taken) and displays the verified `MEM: DAY xx  ST xx  CL xx` line directly beneath the thought on Row 20. Volatile state (shell tuck and Reed Hop streak) never enters the prompt. Across all 8 saved-fact combinations, both SXROM and MMC5 match the host integer reference at T2 (`8/8` SXROM and `8/8` MMC5 exact, peak NMI `1,934` cycles), and all `12/12` single-fact minimal pairs produce distinct thoughts (matching a 12/12 authored fact-table control).

### Call the pond firefly

A small firefly crosses the open water as the pond runs. During a live journal entry tap Select. Listen for its answering note, then watch it approach the turtle, hover and drift away. The wing poses and flight use the NES background tiles. Both work with Reed Hop on or off. [Watch the normal-speed visit](captures/pond-firefly-ccb980b9c67456a7b3dd13c02fc0a16eda303f410de8e48b84243eefb18da760.mp4).
