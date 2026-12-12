# Signal Voice coverage

The cartridge normalizes ASCII letters to uppercase. Each letter selects one sound. All 676 letter pairs compose their two sounds in order. Spaces, punctuation and unsupported bytes use a four-frame silent interval. Captions retain the original text.

| Letter | Sound | Pulse timer | Triangle low | Noise period | Frames |
| --- | --- | --- | --- | --- | ---: |
| A | Voiced | 090 | A0 | | 6 |
| B | Noise | | | 0C | 4 |
| C | Noise | | | 04 | 4 |
| D | Noise | | | 0B | 4 |
| E | Voiced | 054 | 82 | | 6 |
| F | Noise | | | 05 | 4 |
| G | Noise | | | 0D | 4 |
| H | Noise | | | 07 | 4 |
| I | Voiced | 03C | 70 | | 6 |
| J | Noise | | | 09 | 4 |
| K | Noise | | | 0A | 4 |
| L | Voiced | 0B8 | B0 | | 6 |
| M | Voiced | 0D4 | C4 | | 6 |
| N | Voiced | 0C8 | BE | | 6 |
| O | Voiced | 0E0 | D0 | | 6 |
| P | Noise | | | 08 | 4 |
| Q | Noise | | | 0A | 4 |
| R | Voiced | 0A8 | A8 | | 6 |
| S | Noise | | | 02 | 4 |
| T | Noise | | | 06 | 4 |
| U | Voiced | 0F8 | E2 | | 6 |
| V | Voiced | 0C0 | B8 | | 6 |
| W | Voiced | 0EC | DC | | 6 |
| X | Noise | | | 03 | 4 |
| Y | Voiced | 048 | 78 | | 6 |
| Z | Noise | | | 04 | 4 |

All speech writes from the frame of the last token through silence are serialized as relative frame (u32 LE), register address (u16 LE) and value. The reference uses all three selectable caption prompts.

| Caption | APU writes | SHA-256 |
| --- | ---: | --- |
| She was a little gir | 125 | `f46d8badf4ac5f95bcf9bc0fba097745270569135f6a1cbf1f2eb040a14801ad` |
| He lived in a | 86 | `de4e71540b2d7de3222e5244697c3c1f579bb5df11058c40f76a3df8375aa027` |
| Once upon a time, | 110 | `fcdb82d1d29621c27c9662710e418654d1df8cb429a75cdd88f0f9c988537b81` |

[Voice Booth](voice-booth.md) adds a separate learned word-context cartridge and synchronized portrait. The measurements above describe Signal Voice.
