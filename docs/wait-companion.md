# Nib, the wait companion

Nib is a traveling Viking scribe. His name comes from the tip of a pen, where an idea first leaves a mark. He carries his book from desk to desk and wears his best helmet even for indoor work.

[![Nib reading, thinking, sketching and celebrating in four Midnight Desk frames](captures/readme/nib.png)](captures/readme/4x/nib.png)

**When you see Nib, the cartridge has a job in progress or a result to show.** In [Midnight Desk](playtest-guide.md#midnight-desk-signal_chat_sxrom-_mmc5) he follows a reply from the first prompt through the last word. In [Imagine Studio](studio.md) he checks a sketch and puts it on the screen. In [Idea Forge](idea-forge.md) he follows the planner and then the title model. Read the label beside him to tell which part is running. A planning animation alone does not mean a model wrote the card.

Use him where a player can pause to watch the work. Keep the same silhouette, gestures and status words across apps, and let the palette suit the room. Mara still hosts the radio show. In a game where a character already carries the scene, like Moss by the pond, let that character lead.

## Drawing a scribe in six sprites

The high tips of the helmet leave a gap on either side of its ridge. The nose guard divides the eyes, the beard splits over a bright belt clasp, and the light hands stand out against the tunic. The helmet is fantasy costume. Its changing glint uses the second head pose. The book, pencil and magnifier each fit in one extra tile.

This follows a useful lesson from [Miyamoto's account of designing for a tiny pixel grid](https://iwataasks.nintendo.com/interviews/wii/nsmb/0/1/). Spend color contrast where the player needs to see movement. Here the hands move around a steady torso. Separate [8 by 8 sprite tiles](https://www.nesdev.org/wiki/Sprite_size) let a glance change without redrawing the boots.

The kit shares [pose and timing code](../src/ui/companion.inc) and [36 tiles of original art](../src/ui/companion_chr.inc). The four poses above are 4x crops of actual SXROM frames. The gallery below shows the complete screens.

## What the player sees

Nib is 16 by 24 pixels, built from six body sprites, plus one prop and one effect sprite. That is never more than four sprites on a scanline. A status line under or beside Nib names the step that is running, with its count, for example `READING   2/4`, `THINKING  L3/5` or `SKETCHING 4/6`. The numbers come from the same state the receipts record: the prompt position, the transformer layer, the committed word count, the picture part and the quantizer page.

| Routine | Shown for | Props and motion |
| --- | --- | --- |
| reading | prefill (`READING`), a job starting | open book, a page turn |
| thinking | a layer pass (`THINKING`), planning | looks up, thought dots, light moves across his helm |
| sketching | picture parts, writing, each committed word | pencil and sheet |
| rummaging | fetching, a new picture part | crouches over a crate |
| magnifier | checking: logits and sampling, quantizing | magnifying glass, two angles |
| erasing | fixing, cancel, a stopped job | eraser on the sheet |
| humming | interludes in any long step | music notes, a step |
| celebrating | a finished job (`DONE!`) | arms up, sparkles, a hop |
| poke | the player pressed A while Nib works | a hop and an exclamation |

<details>
<summary>Open each captured routine at 4x</summary>

| Routine | Midnight Desk on MMC1 | Midnight Desk on MMC5 | Imagine |
| --- | --- | --- | --- |
| Read | [MMC1](captures/readme/4x/gallery/companion/desk/desk-sxrom-read.png) | [MMC5](captures/readme/4x/gallery/companion/desk/desk-mmc5-read.png) | [Imagine](captures/readme/4x/gallery/companion/imagine/imagine-read.png) |
| Think | [MMC1](captures/readme/4x/gallery/companion/desk/desk-sxrom-think.png) | [MMC5](captures/readme/4x/gallery/companion/desk/desk-mmc5-think.png) |  |
| Sketch | [MMC1](captures/readme/4x/gallery/companion/desk/desk-sxrom-sketch.png) | [MMC5](captures/readme/4x/gallery/companion/desk/desk-mmc5-sketch.png) |  |
| Magnify | [MMC1](captures/readme/4x/gallery/companion/desk/desk-sxrom-magnify.png) | [MMC5](captures/readme/4x/gallery/companion/desk/desk-mmc5-magnify.png) | [Imagine](captures/readme/4x/gallery/companion/imagine/imagine-magnify.png) |
| Erase | [MMC1](captures/readme/4x/gallery/companion/desk/desk-sxrom-erase.png) | [MMC5](captures/readme/4x/gallery/companion/desk/desk-mmc5-erase.png) | [Imagine](captures/readme/4x/gallery/companion/imagine/imagine-erase.png) |
| Hum | [MMC1](captures/readme/4x/gallery/companion/desk/desk-sxrom-hum.png) | [MMC5](captures/readme/4x/gallery/companion/desk/desk-mmc5-hum.png) |  |
| Cheer | [MMC1](captures/readme/4x/gallery/companion/desk/desk-sxrom-cheer.png) | [MMC5](captures/readme/4x/gallery/companion/desk/desk-mmc5-cheer.png) | [Imagine](captures/readme/4x/gallery/companion/imagine/imagine-cheer.png) |
| Poke | [MMC1](captures/readme/4x/gallery/companion/desk/desk-sxrom-poke.png) | [MMC5](captures/readme/4x/gallery/companion/desk/desk-mmc5-poke.png) | [Imagine](captures/readme/4x/gallery/companion/imagine/imagine-poke.png) |
| Rummage |  |  | [Imagine](captures/readme/4x/gallery/companion/imagine/imagine-rummage.png) |

</details>

Final steps (`DONE!` and `STOPPED`) stay for 150 frames, then Nib hides.

## Real events, not a timer

The consumer reports the step that is really running with `cp_set` and one-shot model events with `cp_react`. Nothing in the component reads a clock for content; the schedule only picks how to perform the current step.

Midnight Desk (`examples/signal_chat/companion.inc`), on both mappers:
- A live reply starts: the schedule is seeded from the request id and the motif.
- Prefill (`ZP_SKIP_LOGITS`): `READING pos/plen`.
- A layer pass (`ZP_PHASE` below the final norm): `THINKING Lk/5`.
- Logits and sampling: `CHECKING`.
- A word commits (`ZP_RT_GEN_DONE` changes): a sketching jot.
- B cancels: Nib erases at once, then `STOPPED n/m`.
- The job ends: the last word gets its jot, then `DONE! n/m` with a celebration.

Imagine (`examples/imagine/companion.inc`):
- A job starts: Nib reads the caption. The seed comes from the style seed and the caption length.
- Each picture part: Nib rummages for it, then `SKETCHING i/n` as the parts are drawn.
- The quantizer pages: `CHECKING p/4`.
- The picture appears: Nib celebrates beside it.
- B cancels: `STOPPED`, and Nib erases.

## Never the same twice in 30 seconds

A slot lasts 32 beats of 9 frames (4.8 s). Slot k plays performance `perm[(k + seed) & 7]` from one of four seeded permutations of 0 to 7. Performances 0 to 5 are the step's lead routine in three tempos and two facings. Performances 6 and 7 are an interlude in two facings. A performance comes back only 8 slots later, so at least 7 whole slots (2,016 frames, 33.6 s) pass between the end of one showing and the start of the next. The Rust check reads the schedule state every frame and fails if any scheduled performance repeats within 1,800 frames. The receipts record the shortest gap: 2,023 frames on SXROM and 2,032 on MMC5. A unit test keeps the host mirror of the table equal to the cartridge table.

## Poke and cancel

A press of A while Nib is visible calls `cp_poke`. Nib hops and shows an exclamation on the next frame. The checks measure 2 frames from the press to the cue in OAM on all three carts. A still starts a new reply in Midnight Desk only when the desk is idle, as before. B cancels as before. The cancel replays and the kit routes still pass unchanged.

## Budget

The component only writes RAM and its eight OAM entries. It rewrites them only when the pose or facing changes. Midnight Desk copies the OAM page only on those frames, and skips Nib's animation step on frames that print words or the status line. The status line costs one dirty frame of 18 characters.

| Cart | Measure | Off | On | Cost |
| --- | --- | --- | --- | --- |
| `signal_chat_sxrom` | CPU cycles from A to the fourth word | 156,366,232 | 157,491,135 | +0.719% |
| `signal_chat_mmc5` | CPU cycles from A to the fourth word | 114,577,145 | 115,411,478 | +0.728% |
| `imagine_sxrom`, CAT | frames to the picture | 32 | 32 | 0 |
| `imagine_sxrom`, CAT | CPU cycles in the job, without vblank polling | 448,265 | 457,262 | +2.01% |
| `imagine_sxrom`, SUN AND MOON | frames to the picture | 66 | 66 | 0 |
| `imagine_sxrom`, SUN AND MOON | CPU cycles in the job, without vblank polling | 886,856 | 906,240 | +2.19% |

All rows are T2 exact: tokens, cartridge RAM, APU writes, screens and pictures match with Nib on and off. Imagine draws one step per frame and waits for vblank, so Nib's cycles come out of idle polling and the picture arrives on the same frame.

The worst NMI on Midnight Desk is 1,796 cycles on SXROM and 1,794 on MMC5, under the 2,273-cycle NTSC vblank budget. Before this change the worst was 1,777. It is the same with Nib off, because the worst frame prints a word, not Nib. Imagine has no NMI. Its last PPU write ends 1,208 cycles into vblank with Nib on, against 1,088 with Nib off. Nib adds no PPU write outside vblank.

## Parity checks

`tokens4nes-cli console-bench companion-chat [gallery]` and `console-bench companion-imagine <decoder> [gallery]` run each cart twice from power-on with the same controller input. In one run Nib is enabled. In the other, Nib's enable byte is cleared before the job. The checks compare tokens with their CRCs, cartridge RAM, APU writes, the final screen, picture tiles and frame counts. They also check:
- the integer reference tokens and the picture check of the existing Imagine bench;
- NMI peaks and the vblank write peak against the budget;
- sprites per scanline (4 in Midnight Desk, 7 in Imagine with the caption sprites);
- that the poke shows within 4 frames;
- exactly four jots for the four committed words, and none in the cancel replay;
- that the cancel replay emits nothing;
- that the shortest scheduled repeat is at least 1,800 frames;
- that the status line names a real step.

They write [companion-chat.json](companion-chat.json), [companion-imagine.json](companion-imagine.json) and one capture per routine in [captures/companion](captures/companion). CI compares both receipts and both galleries byte for byte. The `kit` stage covers Midnight Desk and the `specialty` stage covers Imagine.

## Add Nib to a cartridge

1. Reserve 24 bytes for `CP_RAM` and eight OAM entries for `CP_OAM` in the page your game copies with OAM DMA. Put the 576 bytes of `companion_chr` in your sprite pattern table and set `CP_TILE` to its first tile. Pick a sprite palette for `CP_ATTR` that reads on your scene.
2. Call `cp_init` at boot. Call `cp_start` with a seed when a job starts. Report each real step with `cp_set` and each one-shot event with `cp_react`.
3. Call `cp_frame` once per frame, from the same thread as the other calls. When `cp_dirty` is set, call `cp_put_status` in vblank at the PPU address of your status line.
4. Copy the OAM page in vblank, every frame or only when bit 7 of `cp_vis` is set (clear it when you copy).
5. Call `cp_poke` on a button the game does not need during a job.

Keep the new page and zero page clear of the runtime. Midnight Desk moved its ring buffer and desk state to zero page the runtime never touches (`$60-$7F`, `$9C-$9D` and `$C0-$FF`), so `$0200` could become its OAM page. `src/zp_defs.inc` declares the runtime ranges (`ZP_KERNEL_END`, `ZP_UI_BASE` to `ZP_UI_END`, `ZP_RT_ABI_BASE` to `ZP_RT_ABI_END`), and each of those bytes is guarded by `ZP_ASSERT_FREE`, so the build fails if the runtime ever claims them. A host unit test checks that every runtime symbol in `zp_defs.inc` stays inside the declared ranges.

## What was left out

- **Agent Studio.** `pi_harness` uses all of `$0200-$02FF` as working RAM, with sprites disabled, and `$0300-$07FF` belongs to the runtime. That leaves no free page for OAM DMA without moving its agent state, so its bench does not have Nib yet.
- **Sound.** No sound was added. Midnight Desk plays word cues on the APU, and the parity check compares every APU write. A companion voice would need its own channel and its own receipts.

To swap the art, redraw the strips in `companion_chr.inc`; each pose record in `companion.inc` names tiles by offset, not by picture.
