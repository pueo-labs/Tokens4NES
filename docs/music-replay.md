# NES music replay

T2 covers all four emitted token IDs and CRCs against the integer reference. The Rust NES emulator records the frame, register and value of every APU write. SHA-256 covers little-endian u32 frame, u16 address and u8 value in order. The trace includes boot.

| Token ID | Emitted frame | Applied bar | Applied frame | Arp step (0-15) | Previous | Accepted |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 407 | 1936 | 17 | 1975 | 15 | 255 | 7 |
| 261 | 2898 | 26 | 2983 | 11 | 6 | 7 |
| 378 | 3875 | 34 | 3879 | 13 | 255 | 9 |
| 432 | 4859 | 43 | 4887 | 9 | 255 | 3 |

The default run used 18053 register writes, SHA-256 `f795dfb3eab2295b9bedc8dc92b9907263d640268ff410e8f45a71d886896835`, and peaked at 1569 NMI cycles. Pinning the harmony preserved all lead, triangle and noise events with identical frame numbers. Cancel and seed restart preserved the bar clock. Undo restored the original harmony.

The rules-only Second Shift take completed sixteen bars with 112 frames per bar. Its final downbeat muted the APU at frame 1976. Pressing A after the ending completed a second take. The first take used 6516 register writes, SHA-256 `7d57eb32fb6a83b64d834488ee9c9900f80e0671de2a89b294a111a59491d621`, and peaked at 1687 NMI cycles.
