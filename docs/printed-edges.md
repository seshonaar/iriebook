# Printed edge artwork

Status: implemented 2026-12-13 (`17f28dc` + `4f668b5` + `c13bfff` + `a691552` +
`9073927`; test-only `fa8193d` + `15c6a41`). The later commits inject the
capability through a port, give the edge snapshot its own render contract
version, read the selected profile's edge record, and remove the duplicated
edge-to-file table; none changes the artifact. The scoped decomposition seal
covers the full chain. The scoped E2E/acceptance seal covers production
`9073927` with the implementation's test-only `fa8193d` + `15c6a41` and the
acceptance test-only `1738b1f` + `65d097c`. Nothing is pushed.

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
| 2 | side / fore-edge | `H × S` | `(H + 2B) × (S + 2B)` |
| 3 | bottom / tail | `W × S` | `(W + 2B) × (S + 2B)` |

The artwork covers the bleed; the trim is `B` inside the media. Page order is
fixed: **top, side, bottom**.

Orientation is the operator's responsibility in this contract. Each edge is a
landscape strip of its exposed length by the block thickness, the supplied
picture is placed square and cropped to fill (`fillProportionally`), and the
pipeline does not rotate it. A printer that wants the fore-edge rotated supplies
the artwork rotated or asks for a later per-edge rotation setting.

Bleed is uniform. DesignCraft takes one bleed value for the whole document, so a
non-uniform `Bleed` is refused for edges with a clear message rather than
silently using one side.

## Artifact

One PDF with three pages, exported as `PDF/X-1a:2003` and validated with the
same `validate-pdf --standard x1a` gate as the wrap. Each page carries:

- `MediaBox` and `BleedBox`: the page size above
- `TrimBox`: the edge face, inset by `B`

Destinations:

- default setup: `.iriebook/covers/exports/printed_edges.pdf`
- PDF profile: `.iriebook/covers/exports/<profile>/printed_edges.pdf`

The file is published atomically like `wrap.pdf`; a failed render never replaces
the previous good file.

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

Edges are generated only by a wrap **export** (never a preview), only when a full
wrap picture exists, and only when all three edge pictures are present. A
partial set does not generate a partial PDF.

The feature is best-effort about the wrap:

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
  not delete an existing file.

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
  edge exporter after the wrap render; no geometry is recomputed.
- ui-common: the three artwork slots, their panel view and the edge export state.
- Tauri: the existing artwork set/clear commands gain three slot values; no new
  command is needed for rendering.
- React: three rows in the Cover tab's artwork section. Presentation only.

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

## Tests

- Engine: page sizes, bleed, order and invalid geometry from the wrap facts
  (`engines::printed_edges`).
- Adapter: command sequence and the final export result, plus an ignored
  headless probe (`the_real_cli_writes_three_pages_with_the_planned_sizes`)
  that writes a real PDF and checks each MediaBox with lopdf.
- Manager: gating (full wrap + all three), best-effort failure keeps the wrap,
  the isolated snapshot, and the edge errors (`managers::cover_workflow`).
- Edge artwork: complete-set staging and digests
  (`resource_access::edge_artwork`).
- ui-common: install/clear for the three slots, the panel view, the
  never-exported edge state, and the profile edge record reading current then
  out of date after one picture changes.
- React: the three edge rows, the top-edge install path, and the warning when a
  wrap exported but the edges failed.

Checks at `15c6a41`:

- `cargo test -p iriebook --lib` — 1190 passed, 9 ignored.
- `cargo test -p iriebook-ui-common --lib` — 236 passed.
- `cargo test -p iriebook -p iriebook-ui-common` — every suite green.
- `cargo test -p iriebook --lib the_real_cli_writes_three_pages -- --ignored`
  — passed against `designcraft-cli 0.22.0`.
- React 88 files / 441 tests, `tsc --noEmit` clean.
- `cargo check --workspace` clean; clippy has no new warning from this slice.

## Sign-off status

### Decomposition

Scoped decomposition seal issued for `17f28dc` (parent `ed427b0`), contract
`5f0ba69` -> `docs/printed-edges.md`; carry confirmed to `4f668b5`
("Extension 4f668b5") and to `c13bfff + a691552 + 9073927`
("Extension a691552 + 9073927") in
`../devlogs/2026-12-13-printed-edges-decomposition-review.md`. Coverage is
`17f28dc + 4f668b5 + c13bfff + a691552 + 9073927`. It covers the stable/volatile split, reasons for change,
dependency direction, the engine/adapter boundary, orchestration placement,
capability injection and the presentation-only UI. It does not cover
correctness or E2E acceptance and is not a milestone seal.

The later commits answer the review's observations without changing the
reviewed boundary: `a691552` copies the selected profile's edge record
(observation 1) and `9073927` derives the edge file name from `ArtworkSlot`
(observation 5). Both carry confirmations are recorded. Test-only `fa8193d`
pins the profile freshness read path, and `15c6a41` asserts the exact
`out_of_date` state for a record that is read but no longer matches.

Seven non-blocking observations and their disposition:

1. The profile read path rebuilt the per-profile view from a hand-written field
   list and dropped `last_printed_edges`. Fixed in `a691552`: the field is
   copied with the rest; test-only `fa8193d` pins the profile record reading
   current and then out of date, and `15c6a41` pins the exact non-current
   state. Carry confirmed.
2. The "requested" predicate is split between the caller's gate and the
   exporter's `Incomplete` guard. Kept: the caller owns the full-wrap decision,
   and the exporter's guard covers a picture that disappears after the gate.
3. `CoverWorkflow` imported the concrete exporter. Resolved in `4f668b5` with
   the `PrintedEdgesExport` capability and a `PrintedEdgesRequest` value; the
   dependency stays single and leaf-ward.
4. The neutral page boxes carry the adapter's origin and PDF boxes. Accepted as
   the same precedent as `print_cover::bleed_bounds_points`.
5. The edge-to-file table was duplicated. Fixed in `9073927`: `edge_artwork`
   derives the name from `ArtworkSlot`.
6. `PrintedEdgesPlan::page` uses an invariant `expect`. Kept: the plan is built
   only by the engine with all three edges; the pre-existing profile-setup
   expect was not part of this slice.
7. `cover_panel.rs` and `CoverPanel.tsx` crossed 1000 lines. Deferred to a
   follow-up (split the view projections and extract the artwork rows); this
   slice keeps the reviewed presentation shape.

### E2E/acceptance

Sealed 2026-12-13 for production `9073927` with test-only `1738b1f test(e2e):
accept printed edge artwork` and `65d097c test(e2e): keep the profile and global
edge views independent`; the implementation's test-only `fa8193d` and `15c6a41`
pin the profile read path. The docs tree is `e6f00b8`. The journey is
`iriebook-tauri-ui/scripts/e2e-printed-edges-test.js`, run from a clean detached
worktree at `9073927` with the real binary, the real `designcraft-cli`, and the
bundled starter design. Two consecutive strict extended runs passed:

- `../devlogs/2026-12-13-printed-edges-9073927-ext-run1.log`
- `../devlogs/2026-12-13-printed-edges-9073927-ext-run2.log`

The earlier `...-run1`/`...-run2` logs are the same production tree before the
global/profile independence check was added.

Covered:

- A profile wrap with a full wrap picture and all three edge pictures writes
  exactly three pages, `PDF/X-1:2003`, validated with `validate-pdf --standard
  x1a`. Page 1 is the head, page 2 the fore-edge and page 3 the tail: media and
  trim boxes match trim + configured bleed and the resolved block thickness,
  and rendered pixel samples at both bleed corners and the centre classify as
  the supplied top/side/bottom pictures.
- `draft_2_digital` at 320 pages resolves a 32 mm block (0.1 mm/page);
  `bookbite` at 320 pages resolves 38.4 mm (0.12 mm/page) with its own 148 × 210
  mm trim and its own file; raising draft to 480 pages resolves 48 mm on the
  next export without touching the bookbite file.
- A corrupt side picture after a good export leaves the wrap current, sets the
  edge failure warning, keeps the previous `printed_edges.pdf` byte-identical
  and its snapshot identical, and reads the edges out of date.
- Two edge pictures produce no edge PDF, no record and no warning; a front-only
  book with all three pictures does the same.
- The Cover tab shows the three edge rows with choose/remove controls, the
  current/out-of-date state and the open path, and the edge warning after a
  successful wrap. Removing the top picture deletes the book picture, keeps the
  existing edge PDF, makes the next export skip edges and reads out of date.
- After the draft export and again after the bookbite export, the real
  `cover_panel_state` is read for draft, bookbite and the global setup. Each
  profile reads its own current record and its own `printed_edges.pdf` path; the
  global view stays `never_exported` with no path; switching the UI back to
  draft shows the draft record, not bookbite's. This pins the profile read path
  and proves the views do not borrow across records.

The profile state/path assertions are the regression proof for the
`a691552` fix: before it, the artifact and snapshot were correct while the
profile view read `never_exported` and offered no path. The journey fails on
that state at `17f28dc` and passes at `9073927`.

Explicit gaps: the native file-picker selection behind Choose is not automated
(the React test covers the `selectFile` seam); the default no-profile
destination and the non-uniform-bleed / missing-renderer refusals remain
manager/engine coverage; the UI has no print-profile export that omits the
profile. No E2E claim is made for those paths.

The wrap and edge verdicts are separate: a decomposition approval does not
accept the rendered artifact, and an acceptance run does not approve the
boundary. Milestone decomposition remains `4db873c`.
