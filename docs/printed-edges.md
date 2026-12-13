# Printed edge artwork

Status: implemented 2026-12-13. Current contract revision, scoped seals and
open follow-ups are recorded in [Status](#status).

Printed edge artwork is the picture printed on the three cut edges of the text
block (head, fore-edge, tail). It is a physical-book artifact like the wrap: it
uses the same printer setup and the same resolved block thickness. This contract
adds it to the wrap export rather than creating a separate print job.

## Why

A paperback with printed edges needs three artworks sized from the finished
book, not from a generic page. The wrap step already resolves the trim, the
bleed and the spine width from the printer setup and the final page count. The
edge pages are the only remaining print surface that can be derived from those
same facts.

## Inputs

Three book-root pictures, installed through the existing artwork seam and
normalised to JPEG like `cover-art.jpg` and `cover-wrap.jpg`:

- `cover-edge-top.jpg` — head edge
- `cover-edge-side.jpg` — fore-edge (opposite the spine)
- `cover-edge-bottom.jpg` — tail edge

A **full wrap picture** (`cover-wrap.jpg`) must also exist. Edges are part of a
full-wrap export, never of a front-only cover or a wrap preview.

The selected print setup supplies the trim, the bleed and the spine width (given,
per page, or leaf caliper) exactly as it does for the wrap. The interior page
count is the same value the wrap export receives.

## Geometry

Let `W × H` be the trim, `S` the resolved block thickness (the wrap spine width)
and `B` the configured bleed.

| Page | Edge | Artwork | Page (with bleed) |
|---|---|---|---|
| 1 | top / head | `W × S` | `(W + 2B) × (S + 2B)` |
| 2 | side / fore-edge | `S × H` | `(S + 2B) × (H + 2B)` |
| 3 | bottom / tail | `W × S` | `(W + 2B) × (S + 2B)` |

The artwork covers the bleed; the trim is `B` inside the media. Page order is
fixed: **top, side, bottom**.

The two trim-width strips are landscape and the fore-edge strip is portrait, so
one document deliberately mixes page orientations. That is the fore-edge's
natural orientation: a designer supplies the side picture portrait (the block
thickness across, the trim height along) and the pipeline does not rotate
anything. Top and bottom are supplied landscape. Each picture is placed square
and cropped to fill (`fillProportionally`), so the long side of the strip is
complete and the block-thickness side decides the crop. A printer that wants a
different orientation supplies rotated artwork or asks for a later per-edge
rotation setting.

Bleed is uniform. DesignCraft takes one bleed value for the whole document, so a
non-uniform `Bleed` is refused for edges with a clear message rather than
silently using one side.

## Artifact

One PDF with three pages, exported as `PDF/X-1a:2003` and validated with the
same `validate-pdf --standard x1a` gate as the wrap. Each page carries:

- `MediaBox` and `BleedBox`: the page size above
- `TrimBox`: the edge face, inset by `B`

Destinations:

- exported artifact: `.iriebook/covers/exports/[<profile>/]printed_edges.pdf`
- disposable proof from "Generate wrap":
  `.iriebook/covers/previews/[<profile>/]printed-edges-preview.pdf`

The exported file is published atomically like `wrap.pdf`; a failed render never
replaces the previous good file. The proof is never recorded and never confused
with the export: it reuses the same render path but writes only to the previews
folder, so generating a proof leaves the book's edge state untouched.

## Rendering

One transient DesignCraft document is created on the fly; no template is stored.

1. `file.new` with three pages, print intent, the first edge's page size and the
   uniform bleed.
2. `layout.pageSize` for each page, giving the three sizes above.
3. `frame.create` for each page over its bleed rectangle, then `file.place` of
   the staged edge picture into the selected frame, then `object.fit`
   `fillProportionally`.
4. `file.exportPdf { pages: [1,2,3], bleed: true, standard: "x1a" }`.
5. `validate-pdf` on the written file.

The adapter reads only the final export result; commands that emit no JSON do
not shift the result the adapter depends on. The document is never saved.

## Trigger and failure

"Generate wrap" renders the wrap preview and, when the book has a full wrap
picture and all three edge pictures, a disposable edge proof beside it; both
links appear together and nothing is recorded. "Export wrap" publishes
`wrap.pdf` and then `printed_edges.pdf`. Edges are never part of a front-only
cover, and a partial edge set does not generate a partial PDF.

The export feature is best-effort about the wrap:

- The wrap is committed first.
- Edges are then rendered, validated and published. A failure is returned in the
  export outcome as a reportable message; the wrap stays exported.
- A failed render or validation leaves the previous `printed_edges.pdf` and its
  snapshot untouched. If publication succeeds but recording the snapshot fails,
  the new file reads as out of date; the wrap is unaffected either way. The
  panel never presents a file without a matching snapshot as current.
- The old artifact's state follows its inputs, not the failed attempt. A failure
  caused by a changed edge picture leaves the old snapshot differing from the
  current digests, so the panel reads out of date. A renderer-only failure with
  unchanged inputs leaves the previous artifact current and reports the failure
  separately, because that artifact still matches the book.
- Removing an edge picture stops the next export from generating edges; it does
  not delete an existing exported file. A proof left from a complete set is
  discarded on the next generate, so the panel never offers edges the book no
  longer has.
- A failed edge proof during generate leaves the wrap preview valid and reports
  the failure in the panel. A failed proof regeneration keeps the previous proof
  unchanged, so the panel offers it again; nothing is recorded.

## Freshness

Edges have their own export record (`last_printed_edges`) instead of sharing the
wrap record. The snapshot covers:

- page count and the resolved print setup
- PDF standard, geometry version and render contract version
- the wrap design digest and the metadata digest
- the three edge picture digests

Changing an edge picture marks the edges out of date without claiming the wrap
itself changed. The wrap record stays the single source for `wrap.pdf`.

## Surfaces

- core: `engines/printed_edges` computes the three page sizes from
  `PaperbackWrapGeometry`; `utilities/printed_edges` owns the neutral plan.
- resource access: the DesignCraft edge renderer and the edge picture staging.
- manager: `CoverWorkflow` passes the already-computed wrap geometry to the
  edge capability after the wrap render; no geometry is recomputed. The
  `PrintedEdgesExport` capability exposes `export` (publish + record) and
  `preview` (a disposable proof at a caller-chosen path).
- ui-common: the three artwork slots, their panel view, the edge export state,
  and the preview proof path.
- Tauri: the existing artwork set/clear commands gain three slot values; no new
  command is needed for rendering or for the proof.
- React: three rows in the Cover tab's artwork section. Presentation only. The
  action is "Generate wrap" ("Generate cover" for the ebook front); the wrap and
  edge-proof links sit together, and the edge state is a line inside the wrap
  export card rather than a separate section.

Each artwork tile carries a modification stamp in its URL (`?v=`), so replacing
a picture at the same path refreshes the tile instead of a cached bitmap.

## Edges

- No wrap picture: no edges even when all three pictures exist.
- One or two edge pictures: no edges; the panel says all three are needed.
- Non-uniform bleed: wrap succeeds, edges report the refusal.
- DesignCraft missing or too old: wrap succeeds, edges report the renderer error.
- Corrupt edge picture: wrap succeeds, edges report the failure.
- Profile switch: each profile owns its own edge file and record, using that
  profile's print setup.
- Page-count change: the next export resolves the new spine width and
  regenerates the edges.
- Edge picture replaced: edges read as out of date until the next export.

## Status

Printed-edge contract revision `b19471f + 97213be`. Decomposition seal at
`7435bf5`; E2E/acceptance seal at `d1881b0` + `d149b4f`, scoped to `97213be`.
The `9073927` seals are superseded for that revision. Current production tip is
`491219e`; the printed-edge seal does not extend across the later wrap-renderer
command change. Per-round notes and run evidence live outside the repository in
`../devlogs/`.

Open follow-ups (decomposition observations 1, 2, 3, 5, 6): a pure preview-path
function in `utilities::cover_storage`, the proof DTO rename, a
`PrintedEdgesProof` newtype, one `edge_request` builder, and the `cover_panel` /
`CoverPanel` split. None blocks the printed-edge revision. Nothing is pushed.
