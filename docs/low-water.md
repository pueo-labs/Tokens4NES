# Low Water Village: Night Run

Kit counts shoes in pairs. Tonight three children are stranded across the bay. Nell can still put in a winter crop if the tide stays out of her seed beds. Ivo has one storm lamp and a gate that can only send the water one way.

[Watch a complete quiet run with sound](captures/night-run.mp4) or play `low_water_sxrom.nes` or `low_water_mmc5.nes` from the [kit](playtest-guide.md#build-the-full-set).

| One lamp | Drifting skiff | Back at the dock |
| --- | --- | --- |
| [![Ivo offers the ferry lamp](captures/readme/night-choice.png)](captures/readme/4x/night-choice.png) | [![A skiff drifts from its post](captures/readme/night-skiff.png)](captures/readme/4x/night-skiff.png) | [![Three children home, half a row planted](captures/readme/night-home.png)](captures/readme/4x/night-home.png) |

## First crossing

1. Press Select for quiet gossip. Walk with Left and Right. Talk with A at the dock and the beds before you reach the gate.
2. At the gate choose A for the ferry or B for the seed beds. Watch the channel change and follow the gate hand.
3. Press Up to help the other shore. A lends the lamp and skips the first hazard. B keeps it with the original crew and sends you the long way.
4. When something buckles, **Brace** with A. **Relay** with Right to pass something along. **Anchor** with B to tie something down. The skiff marks your position. Read at your own pace. A miss lets you try again at the same spot. Down leaves without changing the saved village.
5. Walk back and listen to both sides. Try the other crossing with Up, or go to the inn for a rumor. Two consecutive Start presses erase the village.

The crossing uses no inference. Gossip is optional. This is a short encounter within the village. The longer chapter, player observations and the optional look-back model in [#128](https://github.com/pueo-labs/Tokens4NES/issues/128) remain open.

## What persists

The gate redirects the water. The second choice decides who works in the dark. The lamp moves only after the last hazard. The two choices produce four maps and four ending chimes. The existing staged LW01 record at `$6F80` uses bit 2 of byte 6 to mark a completed run. It requires a valid lamp and gate. Older saves start outside the encounter. Setting a gate or placing the lamp manually clears the completed run. Earlier conversations still count.

The Rust emulator checks both boards with `cargo t4n memory-check`. The tests cover all four deliveries, an incorrect input, retreat with untouched battery memory, the ending after power-on and a later lamp placement. The [controller script](../test/emu/night-run.txt) records the ferry route and an intentional mistake. The video uses every fourth frame of that SXROM run at NTSC pace with nearest-neighbor enlargement and the cartridge's register stream rendered by [apu-render](apu-synth.md). ROM SHA-256 is `1057e34b6bb6767af96bd9fccdba473040b8ce4139a6624a667e828e2f6b3cb8`.
