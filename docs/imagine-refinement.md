# Refining the NES image decoder

The first model often drew the bicycle and the unseen whale as similar bright shapes. This experiment changed training while keeping the on-cart instructions, 132,612 signed coefficients, controller and frozen prompt panel identical.

| | Bicycle | Cat | Whale |
| --- | --- | --- | --- |
| Original model | [![Original bicycle](captures/imagine/bicycle.png)](captures/readme/4x/gallery/imagine/bicycle.png) | [![Original cat](captures/imagine/cat.png)](captures/readme/4x/imagine/cat.png) | [![Original whale](captures/imagine/whale.png)](captures/readme/4x/gallery/imagine/whale.png) |
| Selected experiment | [![Experimental bicycle with bright center](captures/imagine-refinement/bicycle.png)](captures/readme/4x/gallery/imagine-refinement/bicycle.png) | [![Experimental gold cat](captures/imagine-refinement/cat.png)](captures/readme/4x/gallery/imagine-refinement/cat.png) | [![Experimental red whale-like pattern](captures/imagine-refinement/whale.png)](captures/readme/4x/gallery/imagine-refinement/whale.png) |

The experiment assigns training examples with plain noun captions eight or 32 times their usual weight. Two recipes also reduce the target pen intensity to three quarters. The original recipe is a fifth candidate. Each uses the same first 48 drawings of the same 55 training subjects. The next eight per subject are reserved for development. The last eight are reserved for testing. Cactus, tent and whale appear only in the test comparison. The model receives no phone, network or host assistance during play.

For each reserved drawing, rank the candidate noun pictures by silhouette intersection over union. Top one counts a drawing when its matching noun ranks first. Top five also credits ranks two through five. Ties count against the matching noun. The selector maximizes development top one, then top five, subject to retaining 98 percent of the incumbent's mean development overlap. It opens the test comparison after making that choice.

| Recipe | Development top one / 440 | Development top five / 440 | Mean development overlap |
| --- | ---: | ---: | ---: |
| Original | 90 | 187 | 0.332 |
| Noun weight 8 | 90 | 191 | 0.334 |
| Noun weight 32 | 91 | 197 | 0.334 |
| Noun weight 8, fine pen | 90 | 196 | 0.325 |
| Noun weight 32, fine pen | 92 | 195 | 0.325 |

The selected experiment ranked the matching noun first for **82 of 464** test drawings, compared with **70 of 464** for the original. Top five rose from 182 to 185. Mean silhouette overlap fell from 0.322 to 0.315. The bicycle still has no clear pair of wheels, even though the training drawings contain them. The fixed silhouette continues to beat both decoders on average overlap. This measures geometric discrimination across 58 candidate subjects. Reader recognition, broad language understanding and an improvement across all picture styles remain unproven. The original recipe stays the default. [Machine-readable selection and baseline scores](imagine-refinement.json).

To reproduce from the [original build guide](imagine.md#build-play-and-reproduce-the-gallery), keep the same shell, verified drawing directory and CLI function:

```sh
cli imagine refine "$work/drawings" "$work/refined"
cli build --target imagine --image-model "$work/refined" --out-dir build --force
cli console-bench imagine "$work/refined" "$work/refined-gallery"
cli mesen-imagine "$work/refined" --mesen /path/to/Mesen
```

The expanded 43-prompt controller replay checks each tile and palette quadrant against the host decoder. MesenCE independently types CAT and opens the four [story examples](imagine.md#pip-and-dot) and plays through the pond route to a fish with two cat tails. It checks all 256 displayed tiles per case and rejects a wrong tile. [Native results and per-prompt hashes](imagine-refined-pixels.json).
