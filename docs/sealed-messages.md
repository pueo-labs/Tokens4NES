**Experimental and unreviewed. Not for real secrets.**

# Sealed messages

Two old machines send each other something private, and plain moves for a game too. This page describes the host side: a Rust reference in `tools/tokens4nes-cli/src/t4/link/`. No native code exists yet, and no security is claimed.

Automated reviews have read this code and found real faults, which were fixed. They do not replace a cryptographer. No cryptographer has looked at it.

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
| KMAC256 | SP 800-185 | Final |
| Keys from a secret | SP 800-108r1, section 4.4, with KMAC256 | Final |
| X25519 | RFC 7748 | Published |
| ChaCha20-Poly1305 | RFC 8439 | Published |
| HPKE | draft-ietf-hpke-hpke-06, 28 October 2026 | **Draft**, approved and waiting for the RFC Editor. Replaces RFC 9180 |
| X-Wing | draft-connolly-cfrg-xwing-kem-11, 23 September 2026 | **Draft** |
| HPKE with X-Wing and SHAKE256 | draft-ietf-hpke-pq-05, 6 July 2026 | **Draft** of a working group |
| Random generator | XDRBG-256 on SHAKE256, by Kelsey, Lucks and Müller, IACR Transactions on Symmetric Cryptology 2024(1), pages 5 to 34 | **A paper, not a standard.** NIST has test vectors for it. Its SP 800-90A Rev. 2 is only a call for comments before a first draft |
| Health tests | SP 800-90B, section 4.4 | Final |

Why this set: X-Wing is one fixed way to join ML-KEM-768 with X25519, and the two drafts that describe it agree byte for byte. HPKE then says how to turn its result into keys, and how to add a secret that both already share. With SHAKE256 and KMAC256 everything hashes with SHA-3, which ML-KEM needs anyway, so SHA-256 and HKDF are not built.

SHAKE256 is a one-stage key function. The draft says itself that the published proofs of HPKE have not been extended to one-stage key functions. They are expected to carry over, but that has not been formally checked.

Drafts can change. Every sealed thing carries a version and a recipe number. Recipe 1 is the table above. If a draft changes, the changed recipe gets number 2, and a machine refuses a recipe it does not know by saying so.

### Three places where we add something

These are ours to defend, and the first things to review.

1. **The secret of an epoch has one job.** It is the key of KMAC256 and nothing else, whether it came by cable or from X-Wing. X-Wing's result goes through HPKE, and HPKE's export function is called once, as it is written, to make that secret.
2. **The salt of a letter** comes from the random generator, with a hash of the text under the same secret mixed in.
3. **An all-zero X25519 result is refused.** The X-Wing draft does not ask for that. No honest key is affected.

## Who can read or change what

| Who | Can | Cannot |
| --- | --- | --- |
| An adapter, a relay or anyone on the way | See who writes to whom (the friendship number), when, how often, how long, and which letter number. Drop, delay and repeat letters. Damage packets | Read a letter or change one. They cannot pass an old one off as new either, as long as the reader's own save has not gone back |
| Someone listening to the cable while friends meet | Read every letter until the next renewal is finished on both sides, and write letters in their name. By holding back the first letter with the new secret, they can keep the friend on the old one | Read letters sealed with the new secret, if they only listened |
| Someone in the middle of a friendship made at a distance | Hold a different secret with each friend | Make the two codes equal. That is why friends compare them |
| Someone who copies a save | Read the letters of the current epoch, write in that name, and play the friend. If a renewal was going on, go along with it and read on after it too, from the save of either friend | Read letters from before the last finished renewal, if both save copies were written since |
| Someone who breaks only ML-KEM, or only X25519 | Nothing by that alone | |
| Someone with a later quantum computer | Nothing known, with recipe 1 | |

An adapter that offers to encrypt for us could read the text. We seal on the machine, so an adapter carries sealed bytes only.

### Not protected

- The fact that a letter was sent, its size, its time and its number.
- Letters inside one epoch, once the secret is out. There is no new key for each letter that would protect older ones. A renewal is the only step that does, once both sides have finished it.
- Anything from a machine whose program was changed, or from a save state someone else holds. An emulator can copy everything.
- The screen, the room, and the friend.
- A friend's name. It is only text for the screen.
- A machine put back exactly to an earlier moment. It can send the same INVITE twice, because the other side has given nothing yet that could be mixed in.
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

Two friends can compare the code on both screens: 20 letters made from the secret, in groups of four. By cable this only finds mistakes. At a distance it is the step that matters.

Whoever sends a GIVE or an INVITE picks the friendship number. The program passes in the numbers it already has, and one of those is refused.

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
| 34 | 1 | Hidden: kind (0 text, 1 hello, which has no text, 2 renewal) |
| 35 | 4 | Hidden: the highest letter number opened from the friend |
| 39 | 0 to 1400 | Hidden: the text |
| | 16 | Tag |

A letter adds 55 bytes to its text. The header is not hidden, and the tag covers it.

Each letter has its own key and nonce. `derive` is the key derivation function of SP 800-108r1, section 4.4, with KMAC256. The 64-byte secret of the epoch is the key-derivation key.

```text
derive(label, context, bytes) = KMAC256(K = secret, X = context, L = 8 * bytes, S = label)

bound       = derive("t4-salt",   header without salt | hidden part, 32)
salt        = random generator, with bound as additional input, 16 bytes
key | nonce = derive("t4-letter", whole header, 44)
code        = derive("t4-code",   friendship | epoch, 13)
psk         = derive("t4-renew",  friendship | epoch, 64)
```

KMAC256 from SP 800-185, written out for the key of a letter. Every block has 136 bytes, filled up with zeros:

```text
block 1: 01 88 | 01 20 "KMAC" | 01 48 "t4-letter"
block 2: 01 88 | 02 02 00 secret(64)
block 3: header(34) | 01 60 02 | 04, and 80 mixed into byte 135
```

`01 88` is the block size. Each length is in bits, with the number of its bytes in front: `01 48` is 72, and `02 02 00` is 512. The length of the output comes last and the other way round: `01 60 02` is 352. It is part of the input, so 32 bytes are not the start of 44. `04` is the end mark of cSHAKE, where SHAKE has `1f`.

**What it costs.** One permutation of 24 rounds for each block:

| Value | Permutations | With a prepared state |
| --- | ---: | ---: |
| Key and nonce of a letter | 3 | 1 |
| Salt input for a text of n bytes | 2, and (n + 27) / 136 rounded up | the same without the 2 |
| Code, or psk | 3 | 1 |

The state after block 1 holds no secret. It can be a constant of 200 bytes in the program, and saves one permutation for no working memory. The state after block 2 is as secret as the secret itself: 200 bytes for each label, made once for each epoch and wiped when the epoch ends. A reader needs only the one for `t4-letter`.

After X-Wing, the secret of the epoch is HPKE's `Export("t4-epoch", 64)`. By cable, it is the 64 bytes in GIVE.

### Small slices

Sealing 1 KB takes a stock C64 1.6 to 4.9 seconds in code published by others, which we have not checked. So both directions can be done 64 bytes at a time while the screen stays alive. The text of an arriving letter stays hidden until the tag over all of it is right. Never show a part earlier.

### Numbers, repeats and a save that goes back

Using one key and nonce for two texts would give both away. Four things stand in the way, and each works alone in most cases:

1. The number is used up in the save, and read back, before the letter is sealed. A power cut wastes a number.
2. The salt is new chance, gathered since power-on. It does not come back with a save.
3. The salt also depends on the text. A machine put back exactly, with its memory and its chance, makes the same letter again for the same text, and another salt, key and nonce for another text.
4. If one of the two save copies cannot be read, the numbers jump ahead by 64.

The reader keeps the highest number, which of the last 32 were opened, and 2 bytes of the tag of each of those 32. That gives plain answers:

| What comes | Answer |
| --- | --- |
| A new number, up to 31 behind | Opened |
| The same letter again | Repeat. The text is not shown twice |
| Another letter with a used number | The friend's save went back. Say so. Once in 65,536 times this looks like a repeat |
| A number 32 or more behind | Refused. It may be old, a repeat, or a new letter from a save that went far back. Nobody can tell, so the screen says both |
| Our own letter | Refused |
| A letter of another friendship | Refused |

When a friend's save went back, their new letter is refused and its text is lost. Write to them once. Their numbers move on, and they can send it again.

Every letter says how far its writer has read. When a friend has read further than our own next number, our save went back, and the numbers move on by themselves.

If the **reader's** save goes back, old letters can be opened again as if they were new. Nothing on one machine can prevent that.

If the save is **lost**, the friendship is gone. The friends meet again. There is no copy anywhere else, and no way in for us.

Write the text of an opened letter first, then the friendship, and only then tell the sender. After a cut between the two, the letter comes again with the same number, and the program drops the copy.

### The save

One friendship is a record of 348 bytes. With a turn number and a checksum it takes 356, and two copies take 712. The older copy is always the one written over, and the checksum is written last. A write that fails is tried again in the same place, so it never touches the good copy. The record holds the secret in the clear: who has the cartridge has the letters.

| Offset | Size | Field |
| ---: | ---: | --- |
| 0 | 1 | Version, 1 |
| 1 | 1 | Flags: 1 taker, 2 a letter has opened, 4 second secret is there, 8 request is there, 16 codes compared, 128 test only. Any other bit is refused |
| 2 | 12 | Name |
| 14 | 8 | Friendship number |
| 22 | 2 | Recipe, and a zero |
| 24 | 146 | The secret in use |
| 170 | 146 | The second secret during a renewal, or zeros |
| 316 | 32 | The private key of our request, or zeros |

Each secret has: epoch (2), our next number (4), highest number opened (4), which of the last 32 were opened (4), newest request answered (4), 32 times 2 bytes of tags (64), and the secret (64).

There are two ways in. One opens what is there. The other **erases** the place and makes a new friendship in it. Writing a new friendship over an old one without erasing would let the old one win after a restart, because its turn number is higher.

If erasing and creating fails, a restart can find the old friend, the new friend or nothing. Open the place again and look before saying anything on screen.

## Key exchange, optional

### Renewal

Old friends change their secret over any path. One side sends an X-Wing public key in a sealed letter. The other answers, and HPKE's PSK mode mixes X-Wing's result with the old secret, so both must be broken.

| Step | Sent | Size |
| --- | --- | ---: |
| 1 | A letter of kind 2 with the public key of 1216 bytes | 1271 |
| 2 | ANSWER: version, kind 2, flags, recipe, friendship (8), epoch (2), ciphertext (1120), tag (16) | 1150 |
| 3 | A hello with the new secret | 55 |

Each side drops the old secret when a letter with the new one has opened, and writes both save copies.

**What a renewal gives.** Once it is finished on both sides, a save stolen later does not open letters from before it, if nobody kept an older copy of a save. Someone who knew the old secret and only listens cannot read what is sealed with the new one.

**What it does not give:**

- It does not shut out someone who copied a save while it was going on. The asker's save holds the private key from step 1 on, and a thief can finish the renewal with it. The answerer's save holds the new secret itself from step 2 on. Either way the thief reads on. The next renewal, asked for after the theft, does shut out a thief who only listens.
- It is not finished when one side has switched. The other side writes with the old secret until step 3 arrives. Whoever holds step 3 back keeps those letters readable with the old secret, for as long as they like.
- It does not say when it ends by itself. So `Friend::renewal` tells how far it is, and every opened letter tells its epoch. Show "renewal not finished" until it says `No`.

While a renewal is not finished, the two sides can be one secret apart. No friend code is shown then.

**Order.** Asking again throws the older private key away. So a request is only answered if its letter number is higher than that of every request answered before in this epoch, and that number is in the save. Without this, a relay that turns two requests around could part two friends for good. If both ask at once, the giver of the meeting goes first. If ANSWER is lost, ask again. If the giver refuses because its own request is open, the giver asks again. If the asker's save went back, its new requests can carry old numbers and be refused a few times. One letter from the friend moves the numbers on, and then asking works.

Two things are lost on the way, and only these:

- Letters that the asker wrote with the old secret, if they arrive after step 3. The asker should wait until they were delivered, or send them again.
- The friendship, if a save goes back to before a renewal that the other side has finished. Then the friends meet again.

### At a distance

| Step | Sent | Size |
| --- | --- | ---: |
| 1 | INVITE: version, kind 7, flags, recipe, friendship (8), name (12), public key (1216) | 1240 |
| 2 | WELCOME: version, kind 8, flags, recipe, friendship (8), name (12), ciphertext (1120), tag (16) | 1160 |
| 3 | Both read the code to each other, in person or by voice | |

Nothing in steps 1 and 2 says who is at the other end. Until the friends say that the codes are equal, only empty hellos can be written or opened. A hello with text in it is refused on both sides. Do not send the code through the same path as the letters.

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

One side asks and the other only answers. The asker sends one request and repeats the same bytes until the answer comes, 12 times, and then pauses. A repeated request gets the same answer and does nothing twice. Four whole parcels can wait for the program. When it does not take them out, the last piece of the next one is not taken, and the other side sends it again.

A request is a repeat only when all its bytes are the same as those of the newest request that was answered. The number alone is not enough, because it comes back after 256 requests and after a reset. The reference keeps that whole request and compares it, so it cannot mix up two requests. A small machine may keep the number and the two checksum bytes at the end of the packet, which is 3 bytes of memory. Another request that happens to have the same number is then taken for the repeat about once in 65,536 times. Do not take a checksum over the packet with its checksum inside. Only 256 results are possible then, so the chance is once in 256.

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

- Only the player's own timing counts, at most 1 bit for each key press. **That 1 bit is unmeasured.** It is a judgement, and could be too high on some machine or for some player.
- Native code must read a fast timer in a free-running loop that waits for the key. Reading key and timer once a frame gives only the number of frames, and someone can guess that. The count does not protect against this. With such a timer and presses 4 to 40 frames apart, about half still counted, and a key came after 787 presses.
- The timer should run at about **250 kHz or faster**, and wrap at 16 bits or more. Slower ones need more presses for a key, because more gaps look alike. These numbers come from simulated players, not from people or machines:

  | Timer | Presses until a key |
  | --- | ---: |
  | 1 MHz | 386 to 394 |
  | 262 kHz | 393 to 430 |
  | 60 kHz | 411 to 595 |
  | 16 kHz, like the Game Boy's divider | 491 to 1,494 |

  On the Game Boy use the timer `TIMA` at its fastest, 262,144 Hz, and count its overflows for the high byte. Do not use the divider `DIV`.
- A press counts only if it comes 3 frames or more after the last one, and its gap is new. New means 16 ticks or more away from each of the 16 gaps before it, and the same for how much the gap changed. That finds autofire, steady drift, and patterns that repeat within 16 presses. It does not find more than that. A fixed pattern of 40 gaps gave a key after 385 presses, and gaps that grow as n squared gave one after 389, if they grow fast enough (8 ticks times n squared does, 1 tick does not). There is no chance in either. Everything else is mixed in and counts for nothing.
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
- On native machines the risks differ. Code that is safe on one chip has to be looked at again on the next. See [Chips](#chips).
- The Rust code is written to be compared, not to be fast.

### Chips

From the makers' manuals and common knowledge. **Nothing here was measured by us, and all of it needs measurement** before secret values go through such code:

| Chip | What takes longer for some values |
| --- | --- |
| 68000 (Amiga) | `MULU` takes 38 cycles and 2 more for each 1 bit in the source operand. Put the public number there, or do not multiply secrets. `MULS` depends on the bit changes in it |
| ARM7TDMI (GBA) | `MUL` and its relatives end early when the top bytes of one operand are all zeros, and for some forms all ones. Small secret numbers are faster |
| 6502 (NES, C64), 65816 (SNES) | An indexed read that crosses a page takes one more cycle, and so does a branch that is taken. So tables that are indexed by a secret must lie inside one page, and no branch may depend on a secret |
| SM83 (Game Boy) | There is no multiply. A shift and add loop must not branch on the bits. Branches that are taken take longer |

Waiting for memory, video and sound access changes times too, and can hide or show such differences.

## Tests

| What | Where from |
| --- | --- |
| SHA-3, SHAKE, ML-KEM, generator | NIST ACVP-Server, commit 3adf0837 |
| KMAC256 | NIST's KMAC samples, and the SP 800-108r1 set of the same ACVP-Server commit |
| X25519 | RFC 7748 |
| ChaCha20-Poly1305 | RFC 8439 |
| X-Wing | The draft, and NIST's demonstration files |
| HPKE with X-Wing and SHAKE256 | The test vectors of draft-ietf-hpke-pq-05 |

A small set is in `tools/tokens4nes-cli/src/t4/link/vectors/`, with origin and license in each file.

Renewal has a search of its own. It tries every order in which a few requests, answers and hellos can arrive, be repeated, be lost or be cut off by a restart. Then it plays long games by chance, with the power cut at any byte of a save. After every event, each friend writes a letter and the other must be able to open it, from memory and from the save. This covers two machines whose saves do not go back. It is a search, not a proof.

Gaps and oddities:

- **No official vector has HPKE's PSK mode with SHAKE256.** Base mode is checked. PSK mode is checked against a byte string built by hand from the text of the draft.
- **Ten X-Wing cases of NIST keep the secret from before a bit was changed.** In those marked "modified", the published secret is that of the unchanged ciphertext. FIPS 203 and the draft both ask for another one. Our test turns the bit back, gets the published secret, and checks that the changed ciphertext does not give it.
- NIST's 25 X-Wing sending cases have zeros where the ML-KEM half of the chance should be. We get that half by opening the ciphertext, send again with it, and get the same ciphertext.
- In NIST's plain KMAC256 file, no case of the form used here has whole bytes throughout. KMAC256 is checked with NIST's samples and with the 50 cases for key derivation, which all do.
- Hash inputs that are not whole bytes, and NIST's chained and very long tests, are left out.

## For native code

`test/link/runs/` holds recorded exchanges with fixed keys and every value on the way, named and in order. Match them from the top. Build in this order:

1. **Every machine: packets.** They need no secret, and two Game Boys can test them today.
2. **Every machine: SHAKE256 and KMAC256, then ChaCha20-Poly1305.** With the save and the key press counter that is all a letter needs.
3. **Amiga and GBA: ML-KEM-768, then X25519**, measured before anything is promised.
