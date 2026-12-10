# NES music replay

T2 covers all four emitted token IDs and CRCs against the integer reference. The Rust NES emulator records the frame, register and value of every APU write. SHA-256 covers little-endian u32 frame, u16 address and u8 value in order. The trace includes boot.

| Token ID | Emitted frame | Applied bar | Applied frame | Arp step (0-15) | Previous | Accepted |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 407 | 1933 | 17 | 1975 | 15 | 255 | 7 |
| 261 | 2892 | 26 | 2983 | 11 | 6 | 7 |
| 378 | 3867 | 34 | 3879 | 13 | 255 | 9 |
| 432 | 4848 | 43 | 4887 | 9 | 255 | 3 |

The default run used 18053 register writes, SHA-256 `f795dfb3eab2295b9bedc8dc92b9907263d640268ff410e8f45a71d886896835`, and peaked at 1567 NMI cycles. Pinning the harmony preserved all lead, triangle and noise events with identical frame numbers. Cancel and seed restart preserved the bar clock. Undo restored the original harmony.

The rules-only Second Shift take completed sixteen bars with 112 frames per bar. Its final downbeat muted the APU at frame 1975. Pressing A after the ending completed a second take. The first take used 6516 register writes, SHA-256 `52549c2fdbe3fa1671c5f85db9aa45651d0ec5342b90b2df97424287a626ee7e`, and peaked at 1803 NMI cycles.
The space draft scored [353, 353] against the stock full head at T2. A new take started at frame 3659, applied both operations at frame 4555 and finished at 5451. Peak NMI was 1851 cycles. Relative APU hash: `6059e997153bfb85f89ce90581d24fa26feeb761cd003c9a11ef746b14b26095`.
The lift draft scored [269, 353] against the stock full head at T2. A new take started at frame 3662, applied both operations at frame 4558 and finished at 5454. Peak NMI was 1854 cycles. Relative APU hash: `cae93783514da17e8413e7e12b5436ab4e6b88d99bfc7d6987036b789ef253b1`.
The descending hook (10 to 4) with space returned [353, 353] at T2. Its sixteen-bar take began on frame 5894, peaked at 1851 NMI cycles and has APU hash `8a2666376f44480b0dcb825cd9ec7025e861431e74a0575e2f195dfcd132fd92`. The other three voices matched their rules take.
The descending hook (10 to 4) with lift returned [353, 353] at T2. Its sixteen-bar take began on frame 5901, peaked at 1851 NMI cycles and has APU hash `8a2666376f44480b0dcb825cd9ec7025e861431e74a0575e2f195dfcd132fd92`. The other three voices matched their rules take.
The repeated hook (6 to 6) with space returned [353, 353] at T2. Its sixteen-bar take began on frame 5897, peaked at 1851 NMI cycles and has APU hash `3cefd274f45e1d3662d19c77e0ffbf3e6f623952aa03920933eccee865b020b7`. The other three voices matched their rules take.
The repeated hook (6 to 6) with lift returned [269, 353] at T2. Its sixteen-bar take began on frame 5900, peaked at 1854 NMI cycles and has APU hash `4a4b38dfb9ab410ca4434534b3e717cdb6ab9b3dbe0010ad07b3d96bab945953`. The other three voices matched their rules take.
