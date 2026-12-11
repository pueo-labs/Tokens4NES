# NES music replay

T2 covers all four emitted token IDs and CRCs against the integer reference. The Rust NES emulator records the frame, register and value of every APU write. SHA-256 covers little-endian u32 frame, u16 address and u8 value in order. The trace includes boot.

| Token ID | Emitted frame | Applied bar | Applied frame | Arp step (0-15) | Previous | Accepted |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 407 | 1834 | 17 | 1875 | 15 | 255 | 7 |
| 261 | 2795 | 26 | 2883 | 11 | 6 | 7 |
| 378 | 3771 | 34 | 3779 | 13 | 255 | 9 |
| 432 | 4753 | 43 | 4787 | 9 | 255 | 3 |

The default run used 18377 register writes, SHA-256 `e5420be99ea0be7bab6086455538fcda0e37782e939af81a9886effc6d596f31`, and peaked at 1600 NMI cycles. Pinning the harmony preserved all lead, triangle and noise events with identical frame numbers. Cancel and seed restart preserved the bar clock. Undo restored the original harmony.

The rules-only Second Shift take completed sixteen bars with 112 frames per bar. Its final downbeat muted the APU at frame 1876. Pressing A after the ending completed a second take. The first take used 6516 register writes, SHA-256 `8618e76e7abbec7690811f4477ef4c22e1d287d34422615dbe92089a0891df04`, and peaked at 1803 NMI cycles.
The space draft scored [353, 353] against the stock full head at T2. A new take started at frame 3672, applied both operations at frame 4568 and finished at 5464. Peak NMI was 1870 cycles. Relative APU hash: `6059e997153bfb85f89ce90581d24fa26feeb761cd003c9a11ef746b14b26095`.
The lift draft scored [269, 353] against the stock full head at T2. A new take started at frame 3675, applied both operations at frame 4571 and finished at 5467. Peak NMI was 1873 cycles. Relative APU hash: `cae93783514da17e8413e7e12b5436ab4e6b88d99bfc7d6987036b789ef253b1`.
The descending hook (10 to 4) with space returned [353, 353] at T2. Its sixteen-bar take began on frame 5906, peaked at 1870 NMI cycles and has APU hash `8a2666376f44480b0dcb825cd9ec7025e861431e74a0575e2f195dfcd132fd92`. The other three voices matched their rules take.
The descending hook (10 to 4) with lift returned [353, 353] at T2. Its sixteen-bar take began on frame 5914, peaked at 1870 NMI cycles and has APU hash `8a2666376f44480b0dcb825cd9ec7025e861431e74a0575e2f195dfcd132fd92`. The other three voices matched their rules take.
The repeated hook (6 to 6) with space returned [353, 353] at T2. Its sixteen-bar take began on frame 5909, peaked at 1870 NMI cycles and has APU hash `3cefd274f45e1d3662d19c77e0ffbf3e6f623952aa03920933eccee865b020b7`. The other three voices matched their rules take.
The repeated hook (6 to 6) with lift returned [269, 353] at T2. Its sixteen-bar take began on frame 5912, peaked at 1873 NMI cycles and has APU hash `4a4b38dfb9ab410ca4434534b3e717cdb6ab9b3dbe0010ad07b3d96bab945953`. The other three voices matched their rules take.
For descending space, the continuous rules take began on frame 2451. The first possible handoff was frame 4243. The second verified model decision arrived on frame 5869. The sequencer admitted the pair on frame 6035 and finished on frame 6931. All downbeats stayed 112 frames apart and peak NMI was 1979 cycles (T2 pass).
For descending lift, the continuous rules take began on frame 2451. The first possible handoff was frame 4243. The second verified model decision arrived on frame 5876. The sequencer admitted the pair on frame 6035 and finished on frame 6931. All downbeats stayed 112 frames apart and peak NMI was 1999 cycles (T2 pass).
For repeated space, the continuous rules take began on frame 2451. The first possible handoff was frame 4243. The second verified model decision arrived on frame 5872. The sequencer admitted the pair on frame 6035 and finished on frame 6931. All downbeats stayed 112 frames apart and peak NMI was 1979 cycles (T2 pass).
For repeated lift, the continuous rules take began on frame 2451. The first possible handoff was frame 4243. The second verified model decision arrived on frame 5875. The sequencer admitted the pair on frame 6035 and finished on frame 6931. All downbeats stayed 112 frames apart and peak NMI was 2002 cycles (T2 pass).
