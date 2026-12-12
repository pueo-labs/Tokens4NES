# NES music replay

T2 covers all four emitted token IDs and CRCs against the integer reference. The Rust NES emulator records the frame, register and value of every APU write. SHA-256 covers little-endian u32 frame, u16 address and u8 value in order. The trace includes boot.

| Token ID | Emitted frame | Applied bar | Applied frame | Arp step (0-15) | Previous | Accepted |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 407 | 1516 | 14 | 1540 | 15 | 255 | 7 |
| 261 | 2299 | 21 | 2324 | 11 | 6 | 7 |
| 378 | 3092 | 28 | 3108 | 13 | 255 | 9 |
| 432 | 3889 | 35 | 3892 | 9 | 255 | 3 |

The default run used 14621 register writes, SHA-256 `eab15986535c134e62b6a620f1c268adc6362a33c97ddedefef45af1f35dedeb`, and peaked at 1592 NMI cycles. Pinning the harmony preserved all lead, triangle and noise events with identical frame numbers. Cancel and seed restart preserved the bar clock. Undo restored the original harmony.

The rules-only Second Shift take completed sixteen bars with 112 frames per bar. Its final downbeat muted the APU at frame 1877. Pressing A after the ending completed a second take. The first take used 6516 register writes, SHA-256 `79bf2a3dcd302d3f0b450740b301578d633d7edd00ec6e2277c9edce89df0690`, and peaked at 1803 NMI cycles.
The space draft scored [353, 353] against the stock full head at T2. A new take started at frame 3015, applied both operations at frame 3911 and finished at 4807. Peak NMI was 1870 cycles. Relative APU hash: `6059e997153bfb85f89ce90581d24fa26feeb761cd003c9a11ef746b14b26095`.
The lift draft scored [269, 353] against the stock full head at T2. A new take started at frame 3022, applied both operations at frame 3918 and finished at 4814. Peak NMI was 1873 cycles. Relative APU hash: `cae93783514da17e8413e7e12b5436ab4e6b88d99bfc7d6987036b789ef253b1`.
The descending hook (10 to 4) with space returned [353, 353] at T2. Its sixteen-bar take began on frame 5255, peaked at 1870 NMI cycles and has APU hash `8a2666376f44480b0dcb825cd9ec7025e861431e74a0575e2f195dfcd132fd92`. The other three voices matched their rules take.
The descending hook (10 to 4) with lift returned [353, 353] at T2. Its sixteen-bar take began on frame 5261, peaked at 1870 NMI cycles and has APU hash `8a2666376f44480b0dcb825cd9ec7025e861431e74a0575e2f195dfcd132fd92`. The other three voices matched their rules take.
The repeated hook (6 to 6) with space returned [353, 353] at T2. Its sixteen-bar take began on frame 5252, peaked at 1870 NMI cycles and has APU hash `3cefd274f45e1d3662d19c77e0ffbf3e6f623952aa03920933eccee865b020b7`. The other three voices matched their rules take.
The repeated hook (6 to 6) with lift returned [269, 353] at T2. Its sixteen-bar take began on frame 5259, peaked at 1873 NMI cycles and has APU hash `4a4b38dfb9ab410ca4434534b3e717cdb6ab9b3dbe0010ad07b3d96bab945953`. The other three voices matched their rules take.
For descending space, the continuous rules take began on frame 2451. The first possible handoff was frame 4243. The second verified model decision arrived on frame 5223. The sequencer admitted the pair on frame 5587 and finished on frame 6483. All downbeats stayed 112 frames apart and peak NMI was 1979 cycles (T2 pass).
For descending lift, the continuous rules take began on frame 2451. The first possible handoff was frame 4243. The second verified model decision arrived on frame 5230. The sequencer admitted the pair on frame 5587 and finished on frame 6483. All downbeats stayed 112 frames apart and peak NMI was 1999 cycles (T2 pass).
For repeated space, the continuous rules take began on frame 2451. The first possible handoff was frame 4243. The second verified model decision arrived on frame 5221. The sequencer admitted the pair on frame 5587 and finished on frame 6483. All downbeats stayed 112 frames apart and peak NMI was 1979 cycles (T2 pass).
For repeated lift, the continuous rules take began on frame 2451. The first possible handoff was frame 4243. The second verified model decision arrived on frame 5228. The sequencer admitted the pair on frame 5587 and finished on frame 6483. All downbeats stayed 112 frames apart and peak NMI was 2002 cycles (T2 pass).
