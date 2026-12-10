# NES music replay

T2 covers all four emitted token IDs and CRCs against the integer reference. The Rust NES emulator records the frame, register and value of every APU write. SHA-256 covers little-endian u32 frame, u16 address and u8 value in order. The trace includes boot.

| Token ID | Emitted frame | Applied bar | Applied frame | Arp step (0-15) | Previous | Accepted |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 407 | 1933 | 17 | 1975 | 15 | 255 | 7 |
| 261 | 2892 | 26 | 2983 | 11 | 6 | 7 |
| 378 | 3867 | 34 | 3879 | 13 | 255 | 9 |
| 432 | 4848 | 43 | 4887 | 9 | 255 | 3 |

The default run used 18053 register writes, SHA-256 `f795dfb3eab2295b9bedc8dc92b9907263d640268ff410e8f45a71d886896835`, and peaked at 1567 NMI cycles. Pinning the harmony preserved all lead, triangle and noise events with identical frame numbers. Cancel and seed restart preserved the bar clock. Undo restored the original harmony.

The rules-only Second Shift take completed sixteen bars with 112 frames per bar. Its final downbeat muted the APU at frame 1975. Pressing A after the ending completed a second take. The first take used 6516 register writes, SHA-256 `52549c2fdbe3fa1671c5f85db9aa45651d0ec5342b90b2df97424287a626ee7e`, and peaked at 1701 NMI cycles.
