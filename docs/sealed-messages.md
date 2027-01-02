**Experimental and unreviewed. Not for real secrets.**

# Sealed messages

Two old machines send each other something private, and plain moves for a game too. This page describes the host side: a Rust reference in `tools/tokens4nes-cli/src/t4/link/`. No native code exists yet. Nobody outside this project has looked at it, and no security is claimed.

Three layers, each usable without the next:

| Layer | What it gives | Needs a secret? |
| --- | --- | --- |
| Packets | Any bytes across a slow, bad wire, whole and once | No |
| Letters | Text that only a friend you met can read | Yes, handed over by cable |
| Key exchange | A new secret for old friends, or a friend you never met | Optional, slow on small machines |

Letters are complete without the key exchange. A machine that never builds ML-KEM or X25519 loses nothing but the last row.

```bash
cargo t4n link show               # two test friends write over a bad wire
cargo t4n link vectors            # the official test vectors kept here
cargo t4n link vectors FOLDER     # the full official files
cargo t4n link runs               # the recorded exchanges for native code
```

## What is used, and how finished it is

Checked at the source on 2027-01-01. Every part is a published one. The code is ours and uses the standard library only.

| Part | Document | Status |
| --- | --- | --- |
| SHA-3, SHAKE | FIPS 202 | Final |
| ML-KEM-512, ML-KEM-768 | FIPS 203 | Final, August 2024. The list of corrections changes wording only |
| X25519 | RFC 7748 | Published |
| ChaCha20-Poly1305 | RFC 8439 | Published |
| HPKE | draft-ietf-hpke-hpke-06, 28 October 2026 | **Draft**, approved and waiting for the RFC Editor. Replaces RFC 9180 |
| X-Wing | draft-connolly-cfrg-xwing-kem-11, 23 September 2026 | **Draft** |
| HPKE with X-Wing and SHAKE256 | draft-ietf-hpke-pq-05, 6 July 2026 | **Draft** of a working group |
| Random generator | SP 800-90A Rev. 2, first public draft (XDRBG) | **Draft** |
| Health tests | SP 800-90B, section 4.4 | Final |

Why this set: X-Wing is one fixed way to join ML-KEM-768 with X25519, and the two drafts that describe it agree byte for byte. HPKE then says how to turn its result into keys, and how to add a secret that both already share. With SHAKE256 as the key function everything hashes with SHA-3, which ML-KEM needs anyway, so SHA-256 and HKDF are not built.

Drafts can change. Every sealed thing carries a version and a recipe number. Recipe 1 is the table above. If a draft changes, the changed recipe gets number 2, and a machine refuses a recipe it does not know by saying so.

### Three places where we add something

These are ours to defend, and the first things to review.

1. **Letters between friends who met by cable** use HPKE's export function with a secret that no HPKE exchange made. The suite name has KEM number 0, which HPKE reserves. HPKE does not define this use.
2. **The salt of a letter** comes from the random generator, with a hash of the text and the secret mixed in.
3. **An all-zero X25519 result is refused.** The X-Wing draft does not ask for that. No honest key is affected.

## Who can read or change what

| Who | Can | Cannot |
| --- | --- | --- |
| An adapter, a relay or anyone on the way | See who writes to whom (the friendship number), when, how often, how long, and which letter number. Drop, delay and repeat letters. Damage packets | Read a letter, change one, or pass an old one off as new |
| Someone listening to the cable while friends meet | Read every letter until the next renewal, and write letters in their name | Read what comes after a renewal they did not take part in |
| Someone in the middle of a friendship made at a distance | Hold a different secret with each friend | Make the two codes equal. That is why friends compare them |
| Someone who copies a save | Read the letters of the current epoch, write in that name, and play the friend | Read letters from before the last renewal, if both save copies were written since |
| Someone who breaks only ML-KEM, or only X25519 | Nothing by that alone | |
| Someone with a later quantum computer | Nothing known, with recipe 1 | |

An adapter that offers to encrypt for us could read the text. We seal on the machine, so an adapter carries sealed bytes only.

### Not protected

- The fact that a letter was sent, its size, its time and its number.
- Letters inside one epoch, once the secret is out. There is no new key for each letter that would protect older ones. A renewal is the only step that does.
- Anything from a machine whose program was changed, or from a save state someone else holds. An emulator can copy everything.
- The screen, the room, and the friend.
- A friend's name. It is only text for the screen.
- Delivery. A relay can drop everything.
- Time and power use on real hardware. See [Limits](#limits).

## Letters

### Meeting

One machine is the taker and one is the giver. Both must be joined by a cable that the friends can see from end to end. The caller says what the path is, and the giver refuses anything but a cable.

| ASK | Size | | GIVE | Size |
| --- | ---: | --- | --- | ---: |
| Version 1, kind 3, flags, recipe | 4 | | Version 1, kind 4, flags, recipe | 4 |
| Chance from the taker | 16 | | Friendship number | 8 |
| Name | 12 | | Secret | 64 |
| | | | Name | 12 |
| **Total** | **32** | | **Total** | **88** |

GIVE is not hidden. The taker's chance is mixed into the secret, so a giver whose machine was put back does not give two friends the same one. After that each side writes an empty letter, a hello. When it opens, both hold the same secret.

Two friends can compare the code on both screens: 20 letters from a secret of their own, in groups of four. By cable this only finds mistakes. At a distance it is the step that matters.

### One letter

All numbers are low byte first.

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | Version, 1 |
| 1 | 1 | Kind of parcel, 1 |
| 2 | 1 | Flags: 1 written by the taker, 128 test only |
| 3 | 1 | Recipe, 1 |
| 4 | 8 | Friendship number |
| 12 | 2 | Epoch: how many times the secret was renewed |
| 14 | 4 | Letter number, from 1, counted for each direction and epoch |
| 18 | 16 | Salt |
| 34 | 1 | Hidden: kind (0 text, 1 hello, 2 renewal) |
| 35 | 4 | Hidden: the highest letter number opened from the friend |
| 39 | 0 to 1400 | Hidden: the text |
| | 16 | Tag |

A letter adds 55 bytes to its text. The header is not hidden, and the tag covers it.

Each letter has its own key and nonce. `export(context, length)` is HPKE's export function with the 64-byte secret of the epoch:

```text
input = secret | "HPKE-v1" | "HPKE" kem(2) kdf(2) aead(2) | 0 3 "sec" | length(2) | context
out   = SHAKE256(input), length bytes

bound = export("t4-salt" | header without salt | hidden part, 32)
salt  = random generator, with bound as additional input, 16 bytes
key | nonce = export("t4-letter" | whole header, 44)
```

The two-byte numbers in `input` are high byte first, as HPKE wants. kem is 0 for epoch 0 and 0x647a later. kdf is 0x0011 and aead is 0x0003. The last line is a single round of SHA-3's state, and opening a letter needs no other hash.

### Small slices

Sealing 1 KB takes a stock C64 1.6 to 4.9 seconds in code published by others, which we have not checked. So both directions can be done 64 bytes at a time while the screen stays alive. The text of an arriving letter stays hidden until the tag over all of it is right. Never show a part earlier.

### Numbers, repeats and a save that goes back

Using one key and nonce for two texts would give both away. Four things stand in the way, and each works alone in most cases:

1. The number is used up in the save, and read back, before the letter is sealed. A power cut wastes a number.
2. The salt is new chance, gathered since power-on. It does not come back with a save.
3. The salt also depends on the text. A machine put back exactly, with its memory and its chance, makes the same letter again for the same text, and another salt, key and nonce for another text.
4. If one of the two save copies cannot be read, the numbers jump ahead by 64.

The reader keeps the highest number, which of the last 32 were opened, and 4 bytes of the last 8 tags. That gives plain answers:

| What comes | Answer |
| --- | --- |
| A new number, up to 31 behind | Opened |
| The same letter again | Repeat. Nothing happens |
| Another letter with a used number | The friend's save went back. Say so |
| A number 32 or more behind | Too old. Refused |
| Our own letter | Refused |
| A letter of another friendship | Refused |

Every letter says how far its writer has read. When a friend has read further than our own next number, our save went back, and the numbers move on by themselves.

If the **reader's** save goes back, old letters can be opened again as if they were new. Nothing on one machine can prevent that.

If the save is **lost**, the friendship is gone. The friends meet again. There is no copy anywhere else, and no way in for us.

Write the text of an opened letter first, then the friendship, and only then tell the sender. After a cut between the two, the letter comes again with the same number, and the program drops the copy.

### The save

One friendship is a record of 276 bytes. With a turn number and a checksum it takes 284, and two copies take 568. The older copy is always the one written over, and the checksum is written last. The record holds the secret in the clear: who has the cartridge has the letters.

## Key exchange, optional

### Renewal

Old friends change their secret over any path. One side sends an X-Wing public key in a sealed letter. The other answers, and HPKE's PSK mode mixes X-Wing's result with the old secret, so both must be broken.

| Step | Sent | Size |
| --- | --- | ---: |
| 1 | A letter of kind 2 with the public key of 1216 bytes | 1271 |
| 2 | ANSWER: version, kind 2, flags, recipe, friendship (8), epoch (2), ciphertext (1120), tag (16) | 1150 |
| 3 | A hello with the new secret | 55 |

Each side drops the old secret when a letter with the new one has opened, and writes both save copies. From then on, letters from before the renewal stay closed even if the save is stolen. That holds only if nobody kept an older copy of a save.

If both ask at once, the giver of the meeting goes first. If ANSWER is lost, ask again. If a save goes back to before a renewal, the friends meet again.

### At a distance

| Step | Sent | Size |
| --- | --- | ---: |
| 1 | INVITE: version, kind 7, flags, recipe, friendship (8), name (12), public key (1216) | 1240 |
| 2 | WELCOME: version, kind 8, flags, recipe, friendship (8), name (12), ciphertext (1120), tag (16) | 1160 |
| 3 | Both read the code to each other, in person or by voice | |

Nothing in steps 1 and 2 says who is at the other end. Until the friends say that the codes are equal, only empty letters can be written or opened. Do not send the code through the same path as the letters.

On a stock C64 this is not a good idea. Published figures, which we have not checked, put one X25519 operation at 4.3 to 7.3 minutes and each side needs two. Meet instead.

## Packets

Every packet is at most 124 bytes, so it fits the 127 bytes that every adapter in our survey takes. Nothing here depends on an adapter.

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 2 | `T4` |
| 2 | 1 | Version, 1 |
| 3 | 1 | Kind |
| 4 | 2 | Parcel number, low byte first |
| 6 | 1 | Piece, from 0 |
| 7 | 1 | Pieces |
| 8 | 1 | Bytes of data, 0 to 112 |
| 9 | 1 | Request number, the same in the answer |
| 10 | | Data |
| | 2 | CRC-16 of everything before (CCITT: polynomial 0x1021, start 0xffff), low byte first |

One side asks and the other only answers. The asker sends one request and repeats the same bytes until the answer comes, 12 times, and then pauses. A repeated request gets the same answer and does nothing twice.

- To send, the asker's request is a piece, and the answer is `Have` or `No`.
- To fetch, the request is `Want`, and the answer is a piece or `Nothing`.
- `Have` and `Want` list the pieces that are here, one bit each, after the CRC-32 of the finished parcel.

A parcel is its bytes and their CRC-32, in at most 255 pieces. Its number is the low half of that checksum. After a reset the same parcel has the same number, and only the missing pieces are sent.

The checksums find accidents. They stop nobody who wants to change something. For plain play that is fine. Letters have their tag.

### Plain play

Packets need no secret. A play parcel is a turn number (2) and the move. The turn makes two equal moves two parcels. Anyone on the way can read and change it, so show plain play as plain.

### The simulator

`wire.rs` carries packets between two pretend machines. It loses, repeats, reorders, delays, damages and cuts from a fixed seed. Its speeds are **estimates**: NES 60 bytes a second, C64 240, Game Boy 500, SNES 960, Amiga 1900, GBA 3800. No machine was measured.

## Chance

Good random numbers are the hard part, and nobody has measured ours.

- Only the player's own timing counts, at most 1 bit for each key press. That is a judgement, not a measurement.
- A press counts only if it comes 3 frames or more after the last one, and its gap is not the same as before and does not grow in step. Everything else is mixed in and counts for nothing.
- A secret or a private key needs **384** counted presses, 1.5 times 256. A letter needs **64** since power-on.
- Random bytes from an adapter are mixed in and never counted, since the adapter knows them.
- A seed can be kept in the save. It is replaced, and read back, before it is used. It is never counted.
- Two health tests stop everything when the source looks stuck.
- Until there is enough, making a key is refused with the number of presses still missing.

**Emulators.** A program cannot reliably tell that it runs in one, and a recorded input gives the same keys each time. A maker must say so on screen and use the test pool there.

**Test keys** say so everywhere. Their friendship number begins with `TEST` and bit 7 of the flags is set. A real program refuses a test friendship and a test program refuses a real one, in saves and in everything that arrives.

## Limits

- Rust does not promise constant time. The code has no branch and no table index that depends on a secret, and hides a few values from the compiler. What the compiler makes of it was not inspected.
- Rust cannot promise that a secret is gone. `Secret` wipes itself when dropped, but copies can stay in registers, on the stack, after a move, or in memory the system wrote to disk. Numbers inside ML-KEM and the text handed to the caller are not all wiped.
- On native machines the risks differ. The 68000's multiply takes longer for some numbers, and so does the ARM7's. Code that is safe on one chip has to be looked at again on the next.
- The Rust code is written to be compared, not to be fast.

## Tests

| What | Where from |
| --- | --- |
| SHA-3, SHAKE, ML-KEM, generator | NIST ACVP-Server, commit 3adf0837 |
| X25519 | RFC 7748 |
| ChaCha20-Poly1305 | RFC 8439 |
| X-Wing | The draft, and NIST's demonstration files |
| HPKE with X-Wing and SHAKE256 | The test vectors of draft-ietf-hpke-pq-05 |

A small set is in `tools/tokens4nes-cli/src/t4/link/vectors/`, with origin and license in each file.

Gaps and oddities:

- **No official vector has HPKE's PSK mode with SHAKE256.** Base mode is checked. PSK mode is checked against a byte string built by hand from the text of the draft.
- **Ten X-Wing cases of NIST keep the secret from before a bit was changed.** In those marked "modified", the published secret is that of the unchanged ciphertext. FIPS 203 and the draft both ask for another one. Our test turns the bit back, gets the published secret, and checks that the changed ciphertext does not give it.
- NIST's 25 X-Wing sending cases have zeros where the ML-KEM half of the chance should be. We get that half by opening the ciphertext, send again with it, and get the same ciphertext.
- Hash inputs that are not whole bytes, and NIST's chained and very long tests, are left out.

## For native code

`test/link/runs/` holds recorded exchanges with fixed keys and every value on the way, named and in order. Match them from the top. Build in this order:

1. **Every machine: packets.** They need no secret, and two Game Boys can test them today.
2. **Every machine: SHAKE256, then ChaCha20-Poly1305.** With the save and the key press counter that is all a letter needs.
3. **Amiga and GBA: ML-KEM-768, then X25519**, measured before anything is promised.
