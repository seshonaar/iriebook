# Ducesa art pipeline

Ducesa is drawn and animated with [AniCraft](https://getartcraft.com/apps/anicraft)
(`anicraft-cli` 0.3.0). This folder holds the generator that turns her poses into
AniCraft documents and exports the sprite sheets used by the Tauri UI.

## Contents

- `generate.py` — parametric vector drawing of Ducesa, pose functions for every
  clip, AniCraft script generation, sprite-sheet export and the generated
  TypeScript atlas.
- `../iriebook-tauri-ui/src/cat/assets/ducesa-*.png` — exported sprite sheets
  (4 columns, transparent background, 240 px cells from the 160-unit stage at
  1.5×).
- `../iriebook-tauri-ui/src/cat/atlas.generated.ts` — generated clip metadata
  imported by `CatSprite`.

## Clips

| Clip | Frames | FPS | Loop | Use |
|---|---:|---:|---|---|
| `idle` | 12 | 6 | yes | sitting, breathing, blinking, tail sway |
| `sleep` | 12 | 4 | yes | curled loaf with tucked paws, slow breathing and an ear twitch |
| `walk` | 10 | 10 | yes | side-on four-legged walk along a perch |
| `hop` | 8 | 12 | no | side-on crouch-and-leap for perches and happy hops |
| `meow` | 6 | 10 | no | silent meow bubble |
| `stretch` | 10 | 8 | no | side-on play-bow waking stretch |
| `purr` | 8 | 6 | yes | petting/purring |
| `swat` | 8 | 10 | no | side-on front-paw swat |

## Regenerating

Requires Python 3 and `anicraft-cli` on `PATH` (AniCraft 0.3.0 or newer).

```sh
python3 art/ducesa/generate.py            # all clips
python3 art/ducesa/generate.py idle hop   # selected clips (atlas stays complete)
```

The script writes:

- AniCraft source documents to `art/ducesa/source/ducesa-<clip>.anicraft` — open
  these in the AniCraft app to inspect or hand-tune the frames.
- AniCraft frame maps and command scripts to `art/ducesa/export/`.
- Final sprite sheets to `iriebook-tauri-ui/src/cat/assets/` and the metadata to
  `iriebook-tauri-ui/src/cat/atlas.generated.ts`.

Both `source/` and `export/` are local working output and are ignored by git; the
generator and the exported sprite sheets are the tracked artifacts.

The runtime renders the sheets as CSS background sprites at a 96 px display cell
with the paw line anchored at 148/160 of the cell height.
