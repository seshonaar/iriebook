# Printed edge artwork

Status: implemented 2026-12-13. The first slice (`17f28dc + 4f668b5 + c13bfff +
a691552 + 9073927`; test-only `fa8193d + 15c6a41`) was sealed by both scoped
reviewers at production `9073927`. Revision `b19471f + 97213be` changes the
contract: the fore-edge page is portrait, "Generate wrap" writes a disposable
edge proof beside the wrap, the edge state moved into the wrap export card, and
artwork tiles carry a revision. Both scoped seals now cover this revision: the
scoped decomposition seal (docs `9faeb2d`) and the native E2E/acceptance seal
(`d1881b0 + d149b4f` test-only, recorded below). The earlier `9073927` seals
are superseded for this revision. Nothing is pushed.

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
- A failed edge proof during generate leaves the wrap preview valid, reports the
  failure in the panel, and records nothing.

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

## Tests

- Engine: page sizes (including the portrait fore-edge), bleed, order and
  invalid geometry from the wrap facts (`engines::printed_edges`).
- Adapter: command sequence and the final export result, plus an ignored
  headless probe (`the_real_cli_writes_three_pages_with_the_planned_sizes`)
  that writes a real PDF and checks each MediaBox with lopdf.
- Manager: gating (full wrap + all three), best-effort failure keeps the wrap,
  the isolated snapshot, the edge errors, the disposable proof, and the proof
  being dropped when the set becomes incomplete (`managers::cover_workflow`).
- Edge artwork: complete-set staging and digests
  (`resource_access::edge_artwork`).
- ui-common: install/clear for the three slots, the thumbnail revision changing
  on replacement, the proof path in the panel view, the never-exported edge
  state, and the profile edge record reading current then out of date after one
  picture changes.
- React: the three edge rows, the revision-suffixed tile URL, the top-edge
  install path, "Generate wrap" showing the wrap and edge-proof links together,
  the proof warning, and the warning when a wrap exported but the edges failed.

Checks at `97213be`:

- `cargo test -p iriebook --lib` — 1193 passed, 9 ignored.
- `cargo test -p iriebook-ui-common --lib` — 239 passed.
- `cargo test -p iriebook --lib the_real_cli_writes_three_pages -- --ignored`
  — passed against `designcraft-cli 0.22.0`.
- React 88 files / 443 tests, `tsc --noEmit` clean.
- `cargo check --workspace` clean.

## Sign-off status

### Decomposition — revision `b19471f + 97213be` (issued)

Scoped decomposition seal issued for `b19471f + 97213be`, reviewed at HEAD
`9faeb2d`; evidence in
`../devlogs/2026-12-13-printed-edges-decomposition-review.md` ("Revision
`b19471f + 97213be` - new scoped seal"). It covers the three reasons for
change: the fore-edge page orientation (wrap geometry, so
`engines::printed_edges` is the right owner), the capability's render/publish
split (`render()` is the shared invariant; publish+record versus
place-at-caller-path is policy, both behind the port, so preview cannot reach
the record path), the shared gating helpers, and the presentation-only panel
change. It is not a correctness, E2E or milestone seal.

Six non-blocking observations, dispositioned for the next slice:

1. Preview filenames have two owners (`managers::printed_edges` and
   `cover_panel::panel_state_for`, likewise `wrap-preview.pdf`). Accepted: add a
   pure preview-path function in `utilities::cover_storage` beside
   `cover_edges_path`; the manager keeps the directory creation.
2. `CoverWrapPreviewView.printed_edges_path` and
   `CoverPanelState.printed_edges_path` name two different artifacts. Accepted:
   rename the proof field to `printed_edges_preview_path` (React's local
   `edgesPath` is the smell).
3. `preview` returns `PrintedEdgesArtifact`, the recorded artifact's type.
   Accepted with 2: a distinct `PrintedEdgesProof` newtype makes "not the
   export" structural.
4. A failed proof regeneration leaves the previous proof on disk, so the panel
   offers it again after the failure was reported. Closed as accepted: the
   native run asserts retention (previous proof byte-identical, link offered
   again after reopening, wrap preview and warning intact) and matches "never
   replace the previous good file". No production change; a future
   discard-on-failure change would reopen acceptance.
5. `export_printed_edges` and `preview_printed_edges` duplicate the request
   vocabulary. Accepted: one `edge_request` builder retires one
   `allow(too_many_arguments)`.
6. `cover_panel.rs`, `CoverPanel.tsx` and `cover_workflow.rs` are near or past
   1000 lines. The deferred split is due; scheduled as its own gardener slice
   after the seals, not inside this revision.

### E2E — revision `b19471f + 97213be` (issued)

Sealed 2026-12-13 for production `b19471f + 97213be` with test-only
`d1881b0 test(e2e): accept the portrait fore-edge and generated edge proof`
and `d149b4f test(e2e): keep the last good edge proof when regeneration
fails`. Two consecutive strict extended runs from a clean detached worktree at
`97213be` with the real binary, the real `designcraft-cli` and the bundled
starter design:

- `../devlogs/2026-12-13-printed-edges-97213be-proof-run1.log`
- `../devlogs/2026-12-13-printed-edges-97213be-proof-run2.log`

The earlier `...-run1`/`...-run2` logs are the same production tree before the
failed-proof row was added.

The release delta covered by the run, on top of the matrix recorded below:

- Page 2 is the portrait fore-edge, block thickness × trim height: draft 320 →
  32.0 × 215.9 mm (media 38.35 × 222.25 mm), bookbite 320 → 38.4 × 210.0 mm
  (media 44.4 × 216.0 mm), draft 480 → 48.0 × 215.9 mm. Pages 1 and 3 stay
  trim width × thickness. The mixed-orientation document still validates
  PDF/X-1a.
- "Generate wrap" (label changed; the `cover-wrap-preview` test id is
  unchanged) writes `previews/draft_2_digital/printed-edges-preview.pdf` and
  offers both `cover-open-wrap-preview` and `cover-open-printed-edges-preview`.
  The proof is a 3-page PDF/X-1a document with the same portrait page 2; the
  exported `exports/draft_2_digital/printed_edges.pdf` stays absent,
  `last_printed_edges` stays absent and the panel reads `never_exported`.
- `cover-printed-edges-state` remains inside `cover-export-state`, still
  carrying `data-state` and the Open printed edges link when a path exists.
- Artwork tile URLs carry `?v=<revision>`, so replacing a picture at the same
  name refreshes the bitmap instead of a cached one.
- A proof from the complete set is discarded by the next generate once the top
  picture is removed: the edge-proof link disappears and the file is gone,
  while the exported edge PDF and snapshot stay and the state reads
  `out_of_date`.
- A failed proof regeneration keeps the wrap preview file and its link, shows
  the printed edges warning, keeps the previous proof byte-identical, and
  offers that proof again after re-opening the profile. No `printed_edges.pdf`
  and no `last_printed_edges` record appears, and the edge state stays
  `never_exported`. This is the accepted behaviour for this revision (the
  decomposition review left retention and discard both open; this run chooses
  retention, matching the "never replace the previous good file" rule). The
  journey deliberately does not assert that a failure removes the proof. A
  later slice that discards the proof on failure, or hides a stale proof,
  reopens acceptance and needs a fresh run.

The rest of the matrix (three-page order and bleed coverage, profile
independence, best-effort failure, partial/front-only gates, removal) is
unchanged and green in both runs. The `9073927` acceptance record below is
superseded for this revision.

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

### E2E/acceptance — `9073927` (superseded)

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
