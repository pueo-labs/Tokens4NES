# Speech in a game cartridge

In Harbor Signal, A or Start transmits a radio call from a fishing boat. The pier keeper lights the coastal beacon when the final phone finishes. Select changes the call and B cuts a transmission. The letters in each call go through the same learned English pronunciation model as Pip's Radio Booth. Each game draws its own scene and decides when to speak. [Harbor Signal source](../examples/game_speech/caller.inc) · [Pip's Radio Booth](voice-booth.md)

## Build and replay

Follow the Voice Booth build guide to obtain the pinned CMUdict file. From the repository root, with ca65 and ld65 on the path, run the following commands. Replace the dictionary path with its local location. The build trains the spelling model on the host and writes the finished SXROM cartridge to `build/game_speech_sxrom.nes`. The bench uses the same dictionary, replays the controls, compares both calls with host pronunciation, checks audible dispatch and mute, and exports frames of the delivered calls. [Dictionary and trainer instructions](voice-booth.md#build-and-reproduce) · [Dictionary license](../test/voice/CMUdict-LICENSE)

```sh
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- build \
  --target game-speech --voice-dictionary /path/to/cmudict.dict --out-dir build
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- console-bench \
  game-speech /path/to/cmudict.dict build/harbor-frames
```

## Connect a game's text

Include the reader macros once per assembly translation unit. Set the following symbols in the scope that contains the fixed-bank reader. These addresses are Harbor Signal's allocation. Games can substitute their own. [Reader implementation](../src/game/speech_context.inc) · [Cartridge layout](../examples/game_speech/rom.s)

```asm
.include "src/game/speech_context.inc"

speech_length = $40
speech_pos    = $41
speech_phase  = $42
speech_tmp    = $43
speech_ptr    = $44        ; two consecutive zero-page bytes
speech_text   = $0380      ; contiguous input buffer
speech_model  = $8000      ; page-aligned mapped CPU address
; In fixed PRG code, outside ordinary fallthrough:
speech_reader
```

Copy a complete word or sequence of words into the buffer, set the byte length (0 through 255) and clear both position and phase. Call `jsr speech_next` for each event. Carry clear returns the event in A. IDs 1 through 39 are phones, and 0 is a pause. Carry set signals end of the chunk and remains set on subsequent calls until the caller starts another chunk. A, X, Y and arithmetic flags are scratch. The reader leaves the input bytes untouched. It needs six state and scratch bytes including the two-byte pointer.

Use uppercase ASCII A through Z for letters. Every other byte produces a pause, including spaces, lowercase letters, digits and individual punctuation marks. Normalize game text before submitting it if those characters need words spoken aloud. A letter can yield zero, one or two phones. Silent letters consume input internally. Neighboring letters affect pronunciation, so keep complete words together when splitting long dialogue. Include the space in one chunk when a pause between chunks is wanted. Ending a chunk emits no implicit pause.

Harbor streams eight chunks for `SHIP THE BLUE LANTERN TO THE NORTH PIER`. The first chunk is `SHIP ` including its space. The next is `THE `. This preserves the boundary between the words and produces 30 phones and pauses across the call. The second call, `FOG-HORN?!`, produces ten events including two consecutive final pauses. The example recorder stores up to 255 events per transmission. Games that consume events directly can continue through additional chunks.

The reference model occupies 13,312 bytes beginning at a page boundary. Each half has 26 pages of 256 neighboring-letter contexts. The second half supplies an optional continuation phone. Keep the entire model mapped for each call. Harbor places it at CPU $8000 through $B3FF and runs its reader from fixed PRG. The reader issues no mapper writes. The example's boot trace resets MMC1 at $8000 and writes five zero bits at $E000 to select bank zero.

## Play the phones

The reader has no APU or PPU dependency. A game can use its output for animation, hand it to its own audio scheduler or include the original 2A03 voice. Emit the player and its three 40-byte timbre tables in fixed PRG, as below. Dispatch only validated model phone IDs 1 through 39 to this routine, in X. [Optional APU player](../src/game/speech_apu.inc)

```asm
.include "src/game/speech_apu.inc"
hold = $4C
play_phone:
    speech_apu_player hold
    speech_apu_tables
```

The player uses noise for consonant bursts and both pulse channels for voiced sounds. It writes the channel enable register $4015 with 8 or 3, which also disables other APU channels. Reserve the APU during a line when using this player. The caller decrements the hold byte once per frame and dispatches the following event on the next free frame. Harbor spaces noise and pulse attacks by three and five frames respectively. A boundary mutes all channels and waits four frames. Completion, cancellation and changing calls mute immediately. Pronunciation comes from learned table entries. The electronic timbre and timing come from the game's synthesizer. Dictionary coverage and held-out pronunciation results are documented separately. [Voice coverage](voice-coverage.md)

## Inspect a replay

| RAM | Meaning |
| --- | --- |
| $46 | 0 ready, 1 sending, 2 delivered, 3 cut, 4 tape full |
| $47 | Valid tape entries from the latest transmission |
| $48 | Selected call, 0 supply or 1 fog |
| $4B / $4C | Current event and frame hold |
| $0500 onward | Event bytes in transmission order, valid up to the count |

The status begins at nametable $20C5. The foreground recorder displays the last event and tape length in hexadecimal. The lighthouse beam on the horizon is the in-world acknowledgment.
