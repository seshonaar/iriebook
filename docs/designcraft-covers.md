# DesignCraft covers

## Direction change: workspace design library (2026-12-02)

The book-local template flow below is superseded before release. A cover design
is a workspace resource associated by name; the book owns only its raw pictures
(`cover.jpg`, `cover-wrap.jpg`). Editing a shared design intentionally reaches
every book that names it. DesignCraft image merge fields supply the artwork:
`FrontArtwork` and `WrapArtwork`, both bound in the design. The wrap sends the
front only when `use_front_artwork_on_wrap` is set; a full wrap prints alone by
default.

Contract and volatility placement: `cover-design-library.md`. The output-first
ordering, the two PDF profiles, per-profile freshness, and the wrap geometry
from the closed slice remain valid.

Implemented (`5de4049`…`d6f09cc`): workspace design storage and lifecycle,
association by name, usage discovery, thumbnail cache, the two image slots with
the engine placement rule, staged raw artwork (`cover-art.jpg` / `cover.jpg`
fallback / `cover-wrap.jpg`) with snapshot and preview digests, design import,
version-2 config with a pre-release refusal, and the Cover designs tab.
Decomposition approved at `1c74ce8`.

Acceptance: A/F committed at `e823303` (15/15); the slot and artwork rows pass
25/25 with the real CLI at the integrated revision, the panel suite 21/21, the
React widget suite 322/322, and core/ui-common 1126/201. The maintainer sealed
with the committed evidence plus these integrated runs; a fresh E2E statement
was waived because that session kept replaying stale revisions.

### Raw-picture browsing follow-on (2026-12-03)

The Cover tab now owns both raw pictures. **Front artwork** and **Wrap artwork**
rows offer Choose/Replace/Remove; a chosen file is decoded, EXIF-oriented,
flattened onto white, re-encoded as JPEG quality 92, and installed atomically as
`cover-art.jpg` or `cover-wrap.jpg`. Adoption still writes only `cover.jpg`, and
removing a raw picture never deletes it. The resolver returns
`ArtworkRef { path, origin: Raw | EffectiveFallback }`, so the panel maps the
origin instead of re-deriving fallback from a filename.

Commits: `5ffa619` core install/clear, `0f4c618` panel and commands, `de91194`
docs, `db76ca4` in-app design-name dialogs, `0a54470` shared atomic writer and
artwork origin, `1646dc0` asset-protocol preview fix. E2E accepted the flow at
`de91194` plus test-only `30db13b` (`cover_artwork_acceptance` 8/8, panel 21/21,
design 25/25), then re-pinned the scoped seal at `0a54470` and verified it at
`6366152` (docs-only delta): 8/8, 25/25, 21/21. The decomposition reviewer
closed both findings and granted unconditional scoped approval for
`de91194..0a54470`; review record:
`../devlogs/2026-12-03-designcraft-covers-artwork-install-review.md`.

The native preview fix corrected Tauri's Unix asset scope, which refused the
dot-directory `.iriebook` and left a broken-image placeholder. E2E re-pinned the
scoped acceptance at `1646dc0`: 8/8, 25/25, 21/21, config test 1/1, accepting
the running-dev-app screenshot as supplementary native evidence (replay stays
waived). Verification at `0a54470`: core 1137, ui-common 207, frontend 328,
workspace tests and Clippy green. Both scoped seals cover the refactor; no push
or merge.

The generated front preview opens the shared zoom/pan viewer (`304b462`,
presentation-only). E2E verified it at `304b462`: CoverPanel 13/13 including the
zoom row, full frontend 329/329. No new acceptance row or contract re-pin; the
picture-flow acceptance stays anchored at `1646dc0`.

Print setup now starts from industry values (`bebdeaf`): profile trim and
printer label, Draft2Digital 3.175 mm or Bookbite 3 mm bleed, 2.5 mm fold
safety and 6 mm minimum spine lettering. Bookbite's spine starts at a
0.1334 mm leaf caliper with a 1 mm allowance, fitted to the publisher's
343-page (23.9 mm) and 447-page (30.8 mm) cover PDFs; Draft2Digital keeps
0.1/0.5 until its own sample exists. E2E aligned the per-profile values at
`8c702a3`: panel 21/21, `print_defaults` 6/6, design 25/25, artwork 8/8. An
unconfigured profile therefore shows a usable form instead of
blanks. Paper, cover stock, and finish are not asked: they are provenance-only
strings and do not drive geometry. The final page count is
read from the profile's generated interior PDF under `yard/<profile>/` with a
best-effort `lopdf` read; a detected count overrides the stored form value,
shows read-only, and is re-read before every wrap preview/export and from the
**Refresh** action. A detected count needs no print-setup save; a successful
export records it in the snapshot. The operator-editable defaults live in `utilities/print_defaults.rs`; the
profile owns its trim and bleed (`PdfPageProfile::default_bleed_mm`). The PDF
probe is `resource_access/pdf_pages.rs`, and the panel projection is
`cover_panel.rs`.

Real-book probe on `Example Book - Example Book` (Bookbite,
409-page profile PDF): the panel auto-filled 409 pages and the industry setup,
the full cover was installed through the app's artwork path, and the exported
wrap validated as PDF/X-4 at 915.449 × 612.283 pt with a 20.95 mm spine. The
supplied full image was installed via `cover_artwork::install`; its original
small JPEG profile is stripped by that path, which also avoids a DesignCraft
X-4 rejection. Probe artifacts are outside the repository.

A pure spine-width change moves the front by the delta, moves the spine by half
the delta, and moves the spine fold guide; `fit_spine_frames` applies the same
shift before its fit, in renderer order, so the safety check inspects the
rectangles the renderer produces. A trim change scales the back, front, and
spine groups by the same uniform trim scale and centres them on `fold_guides`;
the spine group is centred inside the requested spine width rather than
stretched across it, so rotated spine lettering keeps its natural proportions
and centreline. The default fold safety is 2.5 mm because
the starter's frames already carry their own margins. Re-probe of the 300-page
Romanian edition: 15.5 mm spine, PDF/X-4 900 × 612.283 pt (317.5 × 216 mm),
valid; the same setup at 5 mm fold safety is refused with the frame overflow
shown in the error. E2E accepted the 2.5 mm default at `39cefde`: panel 21/21,
design 25/25, artwork 8/8, and the acceptance was rechecked at `1353344`
(comment-only delta). Evidence:
`../devlogs/2026-12-04-narrow-spine-acceptance.md`. Decomposition approved
`9ab0685..1353344` with no open findings; the transform-order note closed when
`WrapTransformPlan` documented the application order as part of the neutral
contract and `fit_spine_frames` pointed at it. No push or merge.

### CMYK print wraps (2026-12-04)

The publisher's cover PDFs are DeviceCMYK, PDF 1.4, A5 with 3 mm bleed. Print
wrap export now asks DesignCraft for `standard: x1a`: it flattens transparency
at 300 ppi and converts to CMYK with a FOGRA39 output intent, and validation
calls `--standard x1a`. `WrapPdfStandard` is the one token supplier for the
adapter's CLI argument and the snapshot key (`pdf_x_1a`), and a validation
label other than PDF/X-1a:2003 is refused. Older `pdf_x_4` exports correctly
report out of date. The ebook front is unchanged. Probe of
the 300-page Bookbite edition: PDF/X-1a:2003, DeviceN 4/CMYK images, valid,
900 × 612.283 pt, about 23 MB. E2E accepted the CMYK contract at `63fb144`,
re-pinned the token refactor at `8caa393`, then re-pinned the label tightening
at `7b7e4ef`: panel 21/21, design 25/25, artwork 8/8. Decomposition approved
`cb48bbb..7b7e4ef` with no open findings; the X-1a-only predicate closed the
factual note. Evidence:
`../devlogs/2026-12-04-cmyk-x1a-acceptance.md`.

E2E aligned the unconfigured-profile row at `209b745` (test-only): the per-
profile `setup` is now asserted to carry the industry defaults and `None` page
count when no profile PDF exists. At `a6789c8` + `209b745`: panel acceptance
21/21, design 25/25, artwork 8/8. Evidence:
`../devlogs/2026-12-04-print-defaults-acceptance.md`. E2E re-pinned the scoped
acceptance at `d9ae19c` and verified it at `3f2de66` (docs-only delta): panel
21/21 and `print_defaults` 5/5; native replay was not needed for the
behavior-preserving move. Decomposition approved unconditionally for
`bebdeaf..d9ae19c`; the reviewer's bleed note closed when
`PdfPageProfile::default_bleed_mm` took the per-profile facts and
`print_defaults` kept only operator-editable values. No push or merge.

## Output-first cover flow (post-milestone slice)

- The Cover panel opens on EPUB: create or import a book-local template,
  preview the authored front, and adopt it without entering printer settings.
- The same template feeds the existing Draft2Digital and Bookbite PDF
  profiles. Selecting a profile reveals its print setup. The profile fixes
  the target trim; the operator supplies the page count of that profile’s
  interior. Each profile saves its own proof, last good PDF/X-1a (CMYK) and
  freshness.
- For a different print trim, the engine fits each panel proportionally and
  centers it; the starter's marked front artwork fills the panel and bleed.
  The adapter applies the plan and checks merged stories after transformation.
  EPUB retains the authored crop. The legacy unscoped wrap stays readable.
- Production revision: `ce36596`. Build and Clippy passed for the workspace;
  317 React tests and the frontend build passed; real DesignCraft CLI
  renders validated PDF/X-4 at both trims. Workspace-wide tests hit existing
  translation checkpoint clone failures outside the cover flow. Implementation
  evidence: `../devlogs/2026-12-01-cover-output-flow-verification.md`.
- Scoped acceptance at `ce36596` / tests `a49378b`: 29 real-CLI seam checks
  passed, including independent PDF/X-4 artifacts and freshness. React
  covered the output selector. Native scripts were updated but not replayed.
  Evidence: `../devlogs/2026-12-01-cover-output-flow-acceptance.md`.
- Decomposition review of `ce36596` requested two corrections. Production
  `8d55c25` makes the profile dimensions numeric and moves the crop-to-fill
  frame name and fact into the neutral template vocabulary. It also moves
  authored trim derivation into the geometry engine, used by production and
  the real renderer test. Review:
  `../devlogs/2026-12-01-designcraft-covers-output-first-review.md`.
  The decomposition reviewer confirmed both conditions and scoped approval
  at `8d55c25`. The acceptance reviewer reran the full real-CLI suite at
  `8d55c25` / tests `a49378b` (29 passed, 0 failed), plus three
  profile-dimension tests, and confirmed scoped acceptance. Both scoped
  approvals are recorded; this closes the output-first cover flow slice.

## First milestone: one book, two outputs

An optional DesignCraft template belongs to the selected book or translation edition.
Existing ebook cover images and existing PDF profile artwork continue to work in books
with or without a template.

- **Ebook:** preview just the front, cropped to trim. This requires only a template
  and that edition's metadata. **Use as ebook cover** explicitly adopts the preview
  through the existing cover replacement workflow. Losing a render or declining
  adoption must leave the existing cover intact. Preserve observed behavior:
  book-root `cover.jpg` is the only embedded ebook cover for both EPUB and PDF;
  PDF profiles carry no artwork and no profile override exists. Print-only overset
  or spine safety must not block an otherwise valid ebook front.
- **Paperback:** select a print setup, preview the wrap, and explicitly export one
  front–spine–back PDF. Generating the wrap never changes the ebook cover. Its trim
  size must agree with the interior; use the final interior page count, including
  blank pages. The first UI can take the page count explicitly from the final PDF.
  Show the inputs used for the last export and mark the export out of date when
  relevant saved inputs change. Do not promise to detect changes to an untracked
  interior PDF.

## Template contract

Start with one non-facing wrap page, laid out back–spine–front. Give movable
objects explicit names or top-level groups: back (stationary), front (moves by
the spine-width delta), spine (moves by half that delta), and full-bleed
background (resizes to the new bleed bounds). Any later artwork needs a declared
anchoring or fitting rule; changing page dimensions must not stretch arbitrary
front or back artwork. The first contract supports a fixed front/back trim size;
a different trim size calls for a template designed for it.

Use native data-merge fields `Title`, `Series`, `Volume`, `SideVolume`, `Author`, and `Blurb`. `Volume` and `SideVolume` have metadata defaults (raw volume and Romanised volume respectively) and may be overridden independently in the book's `cover.yaml`; any other key in `cover.yaml` is a custom merge field passed through verbatim.
Bind the same standard fields on the front and spine; the starter binds `Volume` on the front and `SideVolume` on the spine. Template-owned paragraph
styles, type, composition, and artwork remain editable. Missing optional fields
merge as empty; title and author are taken from the selected edition. A missing
or unreadable template, required metadata, or DesignCraft executable should produce
an actionable error, leaving saved outputs alone. Use a staged copy and pass merge
data directly; rendering must never modify the master. Templates should embed
their artwork or carry their required linked assets. Artwork density is a
template authoring fact: place images at their intended effective resolution
(for example 300 ppi at final trim). The adapter does not infer or rewrite
image density, and a 72 ppi placement can clip even when the same pixels look
correct at 300 ppi. Check real templates with linked artwork for this. Do not store a temporary
merge CSV or machine-specific renderer path as book data.

Merged blurb text never breaks at a word-internal hyphen. DesignCraft offers a
line break after every hard hyphen whatever the paragraph's hyphenation setting
says, so the adapter applies a local No Break override to those hyphens after
the merge. Romanian binds such as `să-l` stay whole; the override is character
formatting, and the merged text itself is unchanged. The rule serves the blurb
only, a deliberate product decision rather than an incomplete rollout: title,
author, series and spine typography stay with the template. It covers hard
hyphens, so it does not turn off dictionary hyphenation; a user design that
enables hyphenation can still hyphenate the blurb, which is a known boundary
rather than an oversight. A template that places the same treated field twice
in one story is refused, because post-merge byte offsets are unresolved and
formatting would land on the wrong characters.

A template that has only placeholders and no data source returns no fields from
`data.fields`; authoring should select a schema-only embedded source (display
name plus base64 CSV) so Title/Author uses remain inspectable without a linked
CSV. Removing the source preserves placeholders but clears that inspection view;
inline rows still supply the actual values at render.

Intentionally empty optional frames may produce warning-only `emptyText` results
after merge. Those warnings are non-blocking. Only errors, overset, or resource
faults can block a finished export.

### Geometry authority and layering

There are two distinct geometry facts:

- **Authored baseline declaration:** the template's page dimensions, panel
  dimensions, and ordered design/fold guides. The adapter reports these. The
  engine validates them for internal consistency against the fixed trim contract:
  page height equals trim height, back and front panels equal the trim width, and
  the two guides are ordered and inside the page. This is the template's declared
  starting composition, not the printer target.
- **Engine-owned target geometry:** the printable wrap derived from the selected
  printer's trim, final page count, spine width, bleed, and fold safety. The
  template never supplies or overrides these numbers. The engine emits target
  rectangles per role; a template whose authored baseline does not match the
  target contract is a typed refusal, not a silent re-baseline.

Template owns composition. IrieBook owns print geometry. Fold guides are evidence
to compare, never the source of truth for the wrap.

Neutral value types live in `utilities`, not in the DesignCraft adapter:
rectangles, panel roles, fold guides, bleed bounds, and the typed spine source
(`Given` or `Calculated`). The adapter translates tool facts into those types;
the engine emits target rectangles per role. The engine never emits DesignCraft
object names or transform commands. Inspection reports declared roles and guides
before any render exists, so the manager never has to render merely to discover
geometry. The flow is:

`adapter -> neutral facts -> engine -> target rects per role -> adapter applies transforms`

A role represented by a group is moved once through that group; its descendants
are never moved a second time. If no group exists, the named frames are the move
targets. The adapter translates the tool's kind string into neutral
`TemplatePanelFact.is_group`; the engine's free `role_move_targets(panels, role)`
enforces the one-level selection. Object ids are optional neutral facts, and an
id-less transform request is refused.

### Existing cover concepts

The only embedded ebook cover is the book-root `cover.jpg`. Pandoc's explicit
EPUB cover and the generated PDF cover both resolve to that file; PDF profiles
own page geometry, identifier display, and title-page typography, never artwork.
There is no profile override policy, no `CoverProfile`, no `PrintCoverProfile`,
and no `file::resolve_pdf_cover_path`.

Per-profile `cover.jpg` / `printcover.jpg` files may still exist in older book
folders. They are inert legacy files: nothing reads, writes, or migrates them,
and they never override the book-root cover. The PDF Profile tab no longer
offers cover slots or replacement commands.

A read-only effective-cover projection still decides what is effective: the
book-root cover for both outputs. React consumes only the projection's effective
path to enable adoption; the former effective-cover label was removed from the
panel on 2026-12-05. The DesignCraft wrap PDF is separate from both cover paths.

### Ports and workflow preconditions

The DesignCraft boundary is split by capability, not one broad interface:
template inspection, front render/merge, print preflight, and wrap
merge/transform/render. The concrete adapter may implement several capabilities,
but each manager is injected only with what it uses. The ebook-front path must
not receive print-only operations.

There are two workflows with separate preconditions:

- Ebook front preview: template + edition metadata.
- Paperback wrap export: template + print setup + interior facts.

`InteriorFacts { trim, page_count }` is a port. Its first implementation asks
the operator for the final PDF page count; a PDF reader can replace it later
without touching orchestration. The UI passes typed facts through that adapter;
React must not convert units, infer trim, or apply printer policy. `PdfPageProfile`
remains a page-size preset, not the truth about a generated interior.

Metadata-to-merge-field mapping (`Title`, `Series`, `Volume`, `SideVolume`,
`Author`, `Blurb`, edition source, custom `cover.yaml` entries) is a pure
`utilities` policy. The adapter receives already-resolved values and field
formatting settings.

### Adoption and storage

The core cover manager renders and stages; explicit ebook adoption calls
`file::replace_cover_image`. Desktop adoption passes a book-scoped SHA-256
content identity; UI-common resolves the canonical `previews/front.png`, refuses
changed bytes, and never trusts an arbitrary frontend path. (The path-based
helper remains only for internal acceptance probes.) The resource-access write
already backs up the old cover to `irie/cover.jpg.bak`, removes the on-disk
thumbnail, and writes the new `cover.jpg` atomically. Declining adoption or closing the panel simply does not
call that write; no second staging or rollback layer is needed for decline.
The UI-common layer only refreshes its in-memory thumbnail after the core
operation succeeds; it is not the adoption owner and must not duplicate the
replacement.

Book config stores versioned, book-relative cover settings and a book-relative
template reference. The DesignCraft executable path is app configuration and
never book data. The versioned storage contract is
`docs/designcraft-cover-storage-format.md`.

Freshness is a pure policy over a persisted typed input snapshot: page count,
trim, spine source, bleed, fold safety, template content hash, and the metadata
values actually merged. The UI displays the computed state and does not compare
fields. Template identity is a content hash, never a filesystem path.

Staging and publishing are invariants: render from a staged self-contained copy,
never save the master, publish exports atomically, and keep the last good export
when a render or validation fails.


## Paperback setup

Keep the printer, binding, interior paper, and cover stock/finish distinct. The
first milestone supports paperback wraps. Binding with hinges, turn-ins, or flaps
requires separate geometry. Do not infer thickness from paper weight in GSM. For
a calculated setup use the printer's thickness per page, or explicitly divide
leaf caliper by two before multiplying by page count, plus any allowance the
printer specifies. Support a direct spine-width override from a printer's guide.
Both modes use the selected printer's trim, bleed, fold safety, and any minimum
spine-lettering rule. Accept custom dimensions so use is not tied to one printer.
Do not silently invent manufacturer presets or mixing rules.

Print rendering has two independent checks: the merged render reports overset
text and resource/font problems; IrieBook checks that the template's spine
frames stay inside the calculated safe area. The preflight on the staged,
unmerged template supplies font/link/resource faults, but its overset findings
are ignored because they describe merge placeholders rather than the final
text. Give the spine group a name; unnamed text-frame
children inherit that role and are retained for per-frame safety checks with an
ID-based diagnostic name. Root transform targets still follow the naming
convention: a named group, or named frames when no group exists. A wrap that
fails either check cannot be exported as finished. Keep the last good export on failure. Use the proofed
PDF/X-1a path for this milestone and report validation failures. Don't imply every
printer accepts PDF/X-1a.

## Reasons for change

| What changes | Owner |
|---|---|
| Stock/caliper calculations, fold and safe-area geometry | Pure print-cover engine |
| Neutral cover value types (rect, roles, folds, spine source) | Utilities |
| DesignCraft CLI protocol, document inspection, merge, transforms, render, PDF validation | DesignCraft resource adapter behind capability-specific ports |
| Generated preview/export folders, front crop, atomic artifact publish | Cover artifact resource access (`cover_artifacts`) |
| Book-local configuration and durable writes; existing cover replacement | File resource access |
| Effective-cover projection (observed precedence) | Pure utilities projection |
| Interior facts (trim, page count) | Typed `InteriorFacts` through the wrap workflow; operator page count now, reader later |
| Metadata-to-merge-field mapping and export freshness | Pure utilities policy |
| Loading edition data, coordinating validation and staging, preview, adoption and export | Cover workflow manager |
| Desktop state and commands | UI-common view adapters, thin Tauri commands and React Cover panel |

PDF interior profile configuration and the ebook publication manager do not need
to know how DesignCraft renders a wrap. Use the existing cover path for adoption
and keep print wrap export separate.

## First UI readiness contract

Implemented. These names are the handoff contract; a change requires updating
the acceptance plan. The panel is opened from the selected book or translation
edition. The panel is opened from the selected book/edition.

| Purpose | Stable locator |
|---|---|
| Open the Cover panel | `cover-panel-open` (button, accessible name “Cover”) |
| Choose the book-local template | `cover-template-picker` |
| Ebook front preview | `cover-ebook-preview` |
| Explicit ebook adoption | `cover-use-as-ebook` (button, accessible name “Use as ebook cover”) |
| Print setup region | `cover-print-setup` |
| Printer | `cover-printer` |
| Binding | `cover-binding` |
| Interior paper | `cover-interior-paper` |
| Cover stock | `cover-cover-stock` |
| Cover finish | `cover-cover-finish` |
| Trim width / height | `cover-trim-width`, `cover-trim-height` |
| Bleed | `cover-bleed` |
| Fold safety | `cover-fold-safety` |
| Minimum spine lettering | `cover-min-spine-lettering` |
| Spine source mode | `cover-spine-mode` |
| Direct spine width | `cover-spine-width` |
| Thickness per page | `cover-thickness-per-page` |
| Leaf caliper | `cover-leaf-caliper` |
| Allowance | `cover-spine-allowance` |
| Interior page count | `cover-page-count` |
| Wrap preview | `cover-wrap-preview` |
| Export wrap | `cover-wrap-export` |
| Last export inputs | `cover-export-facts` |
| Adoption state | `cover-adoption-state` (`preview`, `adopted`) |
| Export out-of-date fact | `cover-export-state` (`never_exported`, `current`, `out_of_date`, `missing`) |
| Error surface | `cover-error` with `data-error-code` |

The former `cover-effective-cover` and `cover-legacy-profile-artwork` labels
were removed on 2026-12-05; they were informational projections, and
`cover-adoption-state` remains the actionable adoption locator.

Distinct `data-error-code` values: `missing_template`, `unreadable_template`,
`missing_executable`, `missing_metadata`, `invalid_setup`, `invalid_config`,
`overset`, `resource_failure`, `spine_safety`, `render_failed`,
`export_conflict`, `export_failed`.

Rust seam entry points: `iriebook_ui_common::cover_composition::production_workflow()`
builds the real DesignCraft adapter set (explicit application-config path via
`workflow_with_executable`), and `cover_panel` exposes `save_setup`,
`preview_front`, `preview_wrap`, `export_wrap`, `adopt_front`, and `panel_state`
for a book path. Acceptance can drive that seam against its own fixture without
duplicating adapter wiring; a standalone caller against the public
`DesignCraftInspector` / `DesignCraftPreflightAccess` /
`DesignCraftFrontRenderer` traits is also valid.

Fixture seeding is supported through the documented
`docs/designcraft-cover-storage-format.md` config and template paths; acceptance
may create those files without driving the UI. The final interior page count is
an explicit operator input behind the InteriorFacts port.

Deterministic legacy cover acceptance uses real JPEG bytes at book-root
`cover.jpg`; adoption is compared on decoded pixels with a stated JPEG tolerance,
not byte equality. A separate `printcover.jpg` sentinel proves inert legacy
PDF-profile artwork is untouched.

### Readiness handoff gate

A scoped native readiness handoff is issued only when all of these are true:

- the contract/seam has scoped decomposition approval (granted; re-review is
  required when the workflow manager and UI land);
- the cover workflow manager and the locatable controls above exist;
- the path/schema contract and CLI protocol are current;
- deterministic fixture seeding works without driving the UI.

Native acceptance additionally needs an E2E-owned synthetic generator for:
Template A (contract-compliant back–spine–front, named groups, embedded
artwork, native fields), Template B (narrow spine, overlong text), and a
spine-frames-outside-safe-area variant. The scratch development fixture is not a
substitute for those acceptance fixtures.

The handoff will name the revision, the runnable capabilities, the controls,
the fixture-seeding path, the known limits, and the acceptance evidence still
owed. No native run starts before that handoff.



## Progress and sign-off

- Standalone feasibility proved: native merge with Romanian metadata and full
  blurb, overset reporting, embedded fonts, PDF/X-4 validation, trim and bleed
  boxes, moving the front and spine across two widths, and identical ebook-front
  crops at those widths. A too-narrow spine showed why a separate geometry check
  is needed even when preflight passes. These are exploratory proofs.
- Native bleed-inclusive PNG export also produced pixel-identical front crops
  across both widths with anchored embedded artwork; no PDF rasterizer was needed.
  An unlinked template also accepted inline data merge after save and reopen.
  See `../devlogs/2026-12-01-designcraft-cover-geometry-verification.md`.
- First implementation handoff: print geometry with tests, then DesignCraft
  adapter and resource tests. Follow with the book-local workflow and UI
  integration; send a native readiness handoff once controls work.
- First implementation slice landed in `f36822b`: pure paperback geometry and the
  injected DesignCraft inspection/resource checks, with 15 geometry tests and 12
  adapter tests. See `../devlogs/2026-12-01-designcraft-covers-first-slice.md`.
  The exploratory proof template was not contract-compliant; a scratch contract
  fixture later cleared that development blocker (see below).
- Ebook front render slice landed in `be81669`: staged self-contained copy,
  `data.source.remove` to drop the authoring CSV link, `file.saveACopy` with
  `embedLinks`, inline merge rows with explicit empty optional keys, native
  bleed-inclusive PNG export, and the pure front-trim crop rectangle. A real CLI
  run produced 1836 × 1332 px and the expected crop at x 954, y 18,
  864 × 1296 px.
  See `../devlogs/2026-12-01-designcraft-covers-front-render.md`.
- Contract-compliant scratch fixture received at
  `/tmp/opencode/oracol-designcraft.KHJncx/oracol-contract-fixture.designcraft`
  for development only; E2E retains ownership of its own fixtures and nothing
  from it is committed. Adapter inspection reports Title/Author uses=2, all
  named regions, 432/468 pt guides, and clean preflight; front render produced
  1836 × 1332. The grouped-item seam was fixed: CLI group children arrive under
  `children`, and the adapter now walks that field as well as `items`. The
  schema-only embedded source caveat and warning-only `emptyText` policy are
  recorded in the contract and CLI protocol.
- Coordinator independently re-ran the split inspector and preflight against the
  scratch fixture: 900 × 648 pt, guides 432/468, no blocking inspection issues,
  and zero preflight errors/warnings. Current HEAD reports neutral facts and lets
  the engine own conformance; the earlier `missing_regions` surface was removed in
  the R1 correction. The named-region development blocker is cleared.
- Cleared: the workflow manager, runnable front preview/adoption beside legacy
  covers, export failure/last-good state, and freshness rendering are implemented.
  Durable storage now owns writer serialization and local ignore rules, and the
  pinned Cover panel controls exist. A scoped native journey passed on an
  overlapping revision (handoff `36724c5`, test-only `b31a56a`), but it has no
  pinned SHA and was not a seal. Later pinned native evidence supersedes it.
- Coordinator clarification integrated: observed EPUB and PDF precedence is the
  book-root `cover.jpg`; PDF profiles carry no artwork and no profile override
  exists. Legacy per-profile files are inert and are not migrated. The contract
  now distinguishes the authored template baseline declaration from the
  engine-owned target printer geometry, and InteriorFacts carries typed facts
  through its adapter rather than React policy.
- The independent acceptance plan is recorded at
  `../devlogs/2026-12-01-designcraft-covers-acceptance-plan.md`. It uses
  deterministic real JPEG bytes at book-root `cover.jpg`, a JPEG-aware decoded
  pixel comparison for adoption, and an untouched `printcover.jpg` sentinel. It
  confirms `/usr/bin/designcraft-cli` 0.22.0 and never invokes the GUI binary.
- Adoption seam confirmed and hardened: `file::replace_cover_image` already
  writes the backup and removes the on-disk thumbnail; UI-common only refreshes
  memory. `BookUIManager` now keys cover engines by the cover path (not the
  manuscript path), preventing the stray/stale engine hazard the reviewer
  flagged. Declining adoption is simply not calling the write; the existing
  `irie/cover.jpg.bak` is the rollback net, not a second staging layer.
- Bounded re-review corrections landed: template conformance moved out of the
  adapter into `engines::print_cover::check_template_conformance`;
  `PanelRole`, `TemplateFacts`, `TemplateField`, and
  `CoverMergeFields` now live in utilities; the engine owns crop/shift
  arithmetic as free functions and no longer glob-re-exports utilities; the
  readiness enum is split into effective ebook cover plus legacy-profile label;
  the export state uses `never_exported`; and storage now records
  printer/interior/cover labels, binding, PDF standard, geometry version, and
  render-contract version in the snapshot.
- E2E headless acceptance at `c44ff69` passed with no native run and no integrated seal; the coordinator independently confirmed the same evidence. The run covered real CLI-authored A36/A54/B fixtures, ordered guides, named groups, inline base64 source with zero CSV files, merge uses, preflight separation (including emptyText vs overset), unchanged master hash, and front crops `864 × 1296` pixel-identical across A36/A54. The overset case proved only that the CLI renders/exports a PNG with overset: B's long title also overflowed the front, so it does not demonstrate print-only overset and A4 remains unproven. The corrected plan requires B to keep a short front title with forced overset confined to the back blurb or a separately constrained spine, and A4 asserts the front rendered from a print-only-overset wrap is pixel-identical to the clean A front. Evidence: `../devlogs/2026-12-01-designcraft-covers-headless-acceptance.md`. Actionable finding: artwork density must be declared; the same PNG at 72 ppi clipped while 300 ppi was stable. The contract now records this authoring fact and print acceptance preserves effective PPI reporting. That run predates the manager/UI slice; current-HEAD seam acceptance is requested.
- Manager tests now pin the separation the headless run flagged: an ebook front with `oversetStories = 2` still crops to a decodable `864 × 1296` image, while the same print-only overset blocks wrap export with `overset`. A PNG emitted for an overset document is not treated as proof that the printed front is valid.
- Compiled seam cleared: `cover_panel::production_workflow()` exposes the real adapter composition used by AppState, so acceptance can run the Rust manager against a real fixture instead of staying command-level.
- Desktop path probe passed against the development scratch fixture: save setup → front preview (864 × 1296) → gated wrap preview → PDF/X-4 export with 936 × 666 pt media/bleed and 918 × 648 pt trim → adoption (book-root `cover.jpg`) → reloaded freshness `current`. The source template hash was unchanged. The probe used 1.0 mm fold safety because the fixture spine frame is nearly full-spine; the 5 mm rule correctly refuses it. Evidence: `../devlogs/2026-12-01-designcraft-covers-desktop-probe.md`.
- Independent production seam baseline PASS 2/2 at `9199fa3` (E2E test-only `b831f46`): setup/preview/adoption/wrap export/PDF-X-4/freshness pass case plus SAFE spine-safety refusal. Evidence: `../devlogs/2026-12-01-designcraft-covers-seam-acceptance.md`. This is a baseline only; it does not close the integrated findings. Production is now at `b63b650`.
- The initial native pass overlapped production edits (`36724c5` handoff,
  test-only `b31a56a`) and served as baseline only. Its page-count and adoption
  findings were fixed, and `invalid_config` now renders an error-only panel.
  Baseline evidence: `../devlogs/2026-12-01-designcraft-covers-native-acceptance.md`.
  The settled native run is recorded under the independent acceptance seal below.
- Final integration hardening: the wrap transform plan now carries front/spine target IDs plus the background ID and its authored-to-target bounds, so the adapter applies the plan without selecting any target itself. Transform selection is authored-only, so unnamed spine safety facts are checked but never moved. Export commit verifies the on-disk config still equals the config the render began with, then publishes the PDF and last-export snapshot under one writer lock, restoring the previous PDF if the config write fails. A conflict surfaces the distinct `export_conflict` code; a pending marker recovers an interrupted first export on the next commit. Desktop adoption uses the approved preview SHA-256 content identity and refuses changed bytes. E2E's real-CLI acceptance passes 13/13 at this revision.
- Unnamed grouped spine text retained: the adapter keeps unnamed text-frame children under a named spine group with an `unnamed text frame #<id>` diagnostic name, while transform selection still moves only the named group. Regression builds a named spine group with an unnamed wide child and asserts the engine safe-area check reports it.
- Group-seam hardening landed: `TemplatePanelFact` carries `is_group` and an optional object id; the adapter translates the exact wire kind, and `engines::print_cover::role_move_targets`/`transform_move_ids` own the one-level group/frame policy and the id requirement beside transform planning. A selected object without an id fails the transform clearly instead of targeting id zero or being skipped. This closes the last transform-path reference back to the DesignCraft inspection type.
- Integrated review corrections landed in `c16d8d5`: the manager no longer performs artifact I/O (`cover_artifacts` owns preview/export directories, front crop, atomic publish and temp discard); the adapter reports warning classes plus merged `story.get` overset and the manager owns the finished-export gate; `InteriorFactsSource` is injected (`OperatorInteriorFacts` first, PDF reader later); composition moved to `cover_composition` with an explicit executable path; adoption uses the approved preview path (latest preview only as a compatibility fallback); the operator page count is persisted in config so a changed count makes an export stale; setup validation is centralized and reports `invalid_setup`; and `CoverExportResult` no longer carries a hardcoded freshness string. A real CLI `OVERSET` probe with a seeded `blurb.md` now returns `overset` and leaves the last good export untouched; E2E's OVERSET journey must seed that blurb file.
- Storage follow-up landed in `ecb9405` (shared lock primitive extracted for translation and cover state; cover supplies only exports/previews/stages rules): `cover_store` owns a `.write.lock` with immediate busy refusal, writes local `.gitignore` rules on first folder use, syncs the parent after atomic rename, and composes the export snapshot's print setup via serde flatten so every setup field participates in freshness while the version-1 JSON stays flat, and keeps output-standard/geometry/render-contract versions only in the snapshot. A real-git check proves config/template remain trackable while exports/previews/stages/lock are ignored. The optional snapshot composition follow-up is therefore taken without a schema change.
- Cover desktop slice landed: `iriebook-ui-common::cover_panel` resolves settings, observed precedence, last-export facts and freshness for the panel; thin Tauri commands (`coverPanelState`, `coverSaveSetup`, `coverPreviewFront`, `coverAdoptFront`, `coverPreviewWrap`, `coverExportWrap`) delegate to it; adoption refreshes the in-memory thumbnail only after the core write succeeds; and the React Cover panel renders the pinned locators, observed state facts, and typed `data-error-code` surface. Wrap orchestration now consumes typed `InteriorFacts` and refuses an interior trim that disagrees with the saved cover trim.
- Cover manager hardening landed: typed workflow error codes (`missing_template`, `unreadable_template`, `missing_executable`, `overset`, `spine_safety`, `resource_failure`, `render_failed`, `export_failed`), an engine-owned spine-frame safe-area check on the wrap path, a gated wrap preview that never records an export, and adapter-classified wrap warnings so warning-only `emptyText` notices do not block a finished export.
- Cover workflow manager landed: ebook front preview crops the native bleed PNG, explicit adoption calls `file::replace_cover_image`, and wrap export gates preflight/overset/PDF validation, keeps the last good export, and saves the typed freshness snapshot.
- Real wrap render landed in `eb86c60`: neutral page/role/guide transform plan, page setup, role shifts, background resize, guide move, PDF/X-4 export, and CLI validation. The contract fixture produced a valid PDF; the export reported one overset warning for the manager gate, so no finished-export claim is made yet.
- Book-local cover storage landed: versioned `config.json`, atomic writes,
  book-relative template copy with SHA-256 identity, verified template loading
  that requires a regular file and refuses symlinks or escapes, and the pure
  `never_exported | current | out_of_date | missing` freshness policy. Freshness
  uses derived equality over the composed snapshot: page count, flattened print
  setup, output standard, geometry/render revisions, template hash, and metadata. A
  new field participates structurally; there is no hand-written comparator. The
  storage keeps generated exports separate from the ebook and print-profile
  artwork.
- E2E readiness matrix updated at `cf81fb8`; later work closed its gaps: controls
  and commands implemented, storage/manager wired, `InteriorFacts` typed, and
  state facts/error codes rendered. Real-CLI headless acceptance is no longer
  "on request". Round 1 at `c44ff69` covered fixture inspection, preflight,
  grouped items, merge uses and front crops, but left print-only overset
  isolation unproven and storage outside its scope. Round 2 at `04abda6`
  (fixture fixes in test-only `868903b`: image placement must use x/y/width,
  B's collapsed spine was corrected, and A's spine frames were brought inside
  fold safety) confined overset to the back, proved byte-identical front crops
  under print-only overset on art-covered fronts, and showed nested named spine
  bounds reaching the engine safe-area check. Finding recorded in the contract:
  a named spine group is enough; unnamed text-frame children are now retained
  with an ID-based diagnostic name so the per-frame safety check cannot hide
  them. Root transform selection still uses named groups or named frames. Round 3 at `868903b` passed for
  config/template persistence and containment, all four freshness states, the
  real grouped front render, and engine spine safety, re-run at `73010c1`. Its
  scope excluded an actual exported PDF, adoption/manager/UI, writer locking and
  ignore rules, and the unnamed-spine-child fix. Those were added later (`1afc5c6`
  / `ecb9405` lock and ignore, `c16d8d5` manager/UI, `9348888` unnamed children),
  with final coverage recorded in the acceptance seal below. Evidence:
  `../devlogs/2026-12-01-designcraft-covers-headless-acceptance.md`,
  `../devlogs/2026-12-01-designcraft-covers-headless-round2.md`, and
  `../devlogs/2026-12-01-designcraft-covers-headless-round3.md`.
- Grouped CLI items under `children` are parsed alongside `items`, with a
  regression test for inherited spine roles. Move-target selection returns one
  level only: the role group when present, otherwise the named frames, so
  descendants are never moved twice.
- E2E fixture recipe pinned in the acceptance plan: inline schema source, named
  roles, placeholder insertion, group checks, story overset evidence, and final
  inline merge. No open CLI questions remain. Headless rounds 1-3 are recorded
  above; pinned native evidence is recorded in the final acceptance below.
- Fixture gate cleared by the E2E-owned generator at `12c50ab` (test-only): A/B/SAFE
  cover named roles, exactly two ordered vertical fold guides, the five merge
  fields with uses 2/2/1/1/1, embedded art with no refused link, and a short
  front title with overset confined to the back blurb; SAFE exercises a spine
  frame wider than its spine. Template bytes are not reproducible across runs,
  so acceptance regenerates them into a temp directory and the per-run manifest
  carries hashes. The coordinator requested one bounded real-adapter headless
  follow-up for post-merge print-only overset/front equality and grouped SAFE
  geometry instead of re-running the duplicate fake suite. No native run or seal.
- Scoped decomposition approval has two recorded steps: seam clearance at
  `a00f93e`/`c44ff69` for R1–R4 and N1–N3, then the seven-item decision at
  `04abda6` (reconfirmed at `4c8248b`) covering R1–R4 and N1–N4, including the
  snapshot comparison and grouped-children parsing. This is **not** the milestone
  seal. Later refinements (`4b60380`/`8b3b257` grouped children, `acf8e3b`
  snapshot/symlink hardening, `4c8248b` PrintCoverError conformance) are within
  the approved architecture. The workflow manager and UI landed at
  `c16d8d5`/`5345ce1`; the coordinator records their scoped decomposition
  approval there, reconfirmed in the `9348888` review.
- **Decomposition seal: complete for production `4db873c`.** Approval chain:
  seam clearance at `c44ff69`; seven-item decision at `04abda6`/`4c8248b`;
  manager/UI at `c16d8d5`/`5345ce1` (reconfirmed `9348888`); transform plan and
  export commit at `23efc32`; adoption identity and export path at `00d73bf`,
  hardened at `4db873c`. The transform/export storage close-out is
  `../devlogs/2026-12-01-designcraft-covers-transform-storage-closeout.md`; the
  final seam record is `../devlogs/2026-12-01-designcraft-covers-final-seams.md`.
  The preview cache-buster cleanup was applied in `90d14dd`: the panel now
  reuses `cover_artifacts::preview_revision`; SHA-256 remains the approval
  identity.
- **Independent acceptance seal: approved for production `4db873c`, cleanup
  revision `90d14dd` (= `4db873c` + the pre-approved mtime-helper cleanup), with
  the acceptance test at `1380209`.** The final real-CLI workflow suite passed
  16/16, and the independent cover-store recovery run passed 17/17. The new
  adoption row replaces the preview after verification and confirms that the
  approved image is adopted and legacy profile artwork is untouched. Recovery
  checks exercised orphan cleanup, marker retention on failed rollback, and
  both committed and uncommitted interrupted exports. The pinned native
  journeys at `b63b650` cover the unchanged Cover panel controls and state
  (`../devlogs/2026-12-01-designcraft-covers-corrections-acceptance.md`).
- Independent acceptance was **reaffirmed at cleanup revision `90d14dd`** after
  all 17 real-CLI workflow checks passed. The native evidence was carried
  forward without replay.
- **Milestone complete on `feat/designcraft-covers`.** The integrated
  decomposition seal covers `4db873c`; independent acceptance also covers the
  non-blocking cleanup at `90d14dd`. No push or merge was performed.
- **Bundled cover starter (post-milestone slice, seals pending).** The starter
  is a compiled resource (`iriebook/resources/cover-starter.designcraft`), not
  book data. The Cover panel offers **Create cover template** only when the book
  has neither a cover config nor a template file. The store copies the bytes
  with `persist_noclobber` under the writer lock, registers their SHA-256, and
  writes the matching 6 × 9 in setup (152.4 × 228.6 mm trim, 3.175 mm bleed,
  19.05 mm spine). Nothing is written when a config or template already exists;
  a failure after the copy but before the config removes only a copy that still
  matches the bundled bytes. Existing `cover.jpg` and profile artwork are never
  touched. **Open template**, **Use saved template edits**, and the existing
  preview/adoption/export actions bound the new controls. Refresh only updates
  the registered content hash and keeps the saved setup. The front follows the
  reference composition: full-bleed art, gold Noto Serif Display caps, a
  tracked title, and a `Volume` line above it; the back carries the ivory
  Noto Serif blurb.
- **Geometry ownership tightened for the starter.** Spine width already moved
  the front/spine groups and the fold guide. The wrap's staged document now
  takes the printer bleed in `layout.documentSetup {width, height, bleed}`, so
  the PDF/X-4 bleed matches the print setup instead of the template's authored
  bleed. The ebook front crop instead derives the bleed actually rendered by the
  template (`rendered_bleed_mm`), so a later printer-bleed change cannot shift
  or clip the ebook cover.
- **Starter restyled to the reference composition (`269af48`).** Full-bleed
  front, Cinzel gold caps, a Playfair Display SC author, a tracked title, a
  `Volume` line with raw-volume fallback, and an ivory Noto Serif back
  blurb. The reference's literal `CARTEA` label is not inferred; the guide
  explains how to add it. The reference wrap template supplied the colors; the
  Canva PDF supplied the exact fonts and type scale. The
  fixture generator already binds Series/Volume once each, so the updated
  field-use assertion matches the contract. Independent acceptance was
  reaffirmed at production `269af48` (HEAD `41b901b`, test-only comment fix):
  the four starter rows and conformance pass, and the visual comparison was
  checked. Production-owner review also confirmed the restyled asset and
  generator at the same revision; no production code changed. No native replay.
- **Starter fonts matched to the Canva proof (`f982323`).** The Canva PDF (1200 × 1920)
  names Cinzel Regular/Bold and Playfair Display SC; both are OFL. The starter
  uses Cinzel for the series, volume, and title and Playfair Display SC for the
  author, with Noto Serif for the blurb. Sizes and positions were scaled from
  the PDF page to the 432 × 648 front; the Canva title's inner-line/gradient
  effect is approximated with a thin ink stroke. The fonts are bundled under
  `iriebook/resources/fonts/` with their OFL licenses. The Arch and macOS
  dependency installers copy them to the user font folder; the README has the
  generic command. Verification: core 1090/4 ignored, ui-common 362, Tauri 5,
  conformance, and all eight acceptance rows; the Arch installer dry run
  installs the bundled fonts. Scoped E2E acceptance was issued at production
  `f982323` / test `bc0a84d`: the starter asserts Cinzel Regular/Bold, Playfair
  Display SC Regular, and Noto Serif Regular all resolve; preview remains
  864 × 1296. Production-owner review confirmed at `f982323`; the macOS
  installer now copies the fonts directly into `~/Library/Fonts` at `a45e7c9`,
  removing the subfolder dependency (script-only follow-up, no Rust change).
  The front title's approach to the trim's right edge is recorded as a
  non-blocking design note.
  The AppImage build does not yet install these fonts; until it does, an
  AppImage user must copy the bundled `*.ttf` files to their user font folder.
  This is a distribution follow-up, not a rendering-contract change.
- **Starter look matched to the Canva proof (`b8a4f19`).** The title and series are
  stroke-only gold, as in the PDF (`fill: [None]`). The title uses 2.6 pt of
  `#ffcc53`, tracking 0, raised above the earlier position; the series uses
  17.5 pt Cinzel, 0.9 pt of `#ffcc53`, and mixed-case small caps so
  `Cartea I` renders with a larger initial **C**. `CARTEA I` has a centered dark
  stroke copy; the author has no stroke, just a 50% `#eeba2b` copy offset 0.96 pt
  down-right. The CMYK swatches were corrected against measured renders:
  series and title `0/20/76/0` → 255,207,80; volume/author
  `0/24/87/9` → 236,185,42, matching the PDF's `#ffcc53` and `#eeba2b` within a
  few RGB points. The shadow layers add one merge-field use each
  (`Volume` 2, `Author` 3); both contract tests were updated. Verification:
  core starter conformance and the UI-common starter acceptance row pass.
  Decomposition scope-check at `b8a4f19` found no concern: the shadow layers are
  composition (the front group carries both), role detection ignores the
  `* Shadow` names, and the field-use updates are data. The reviewer noted the
  exact-use assertions now encode cosmetic detail, a non-blocking test-owner
  observation. Production-owner review confirmed and E2E scoped acceptance
  issued at `b8a4f19`; the visual proof, exact fonts, and field-use assertions
  are recorded. This is asset-only scope, not a broader seal.
- **Cover field configuration (`cover.yaml`).** A sparse, user-owned
  `cover.yaml` beside `metadata.yaml` stores only standard overrides, custom
  variables, and explicit formatting deviations; metadata and blurb defaults are
  derived and never duplicated into the file. `utilities::cover_field_config`
  owns the schema, validation, serialization, standard catalog, and defaults;
  `resource_access::cover_fields` owns atomic read and replacement. Standard
  bindings (`Title`, `Series`, `Volume`, `SideVolume`, `Author`, `Blurb`) may be
  overridden; cleared or blank standard values revert to defaults, and hiding a
  field is a template decision. Artwork/barcode names stay reserved. Multi-line
  values and sparse `value`/`markdown`/`style.text-transform` entries are
  accepted; an active transform requires markdown, and the serializer omits
  values and flags equal to field defaults before reparsing. `CoverMetadataSnapshot`
  carries effective values plus `field_formatting` deviations, so overrides and
  toggles stale previews and exports. The merge payload inserts custom extras
  before standard fields, so a colliding extra cannot replace a standard value.
- **Export freshness covers the full merge (`57a1fcc`).**
  `CoverMetadataSnapshot` now carries serde-defaulted `extras`; the panel's
  current snapshot loads metadata + blurb + `cover.yaml`, the same inputs as the
  render. Regression `export_freshness_tracks_cover_yaml_and_blurb` exports,
  edits `Volume`, re-exports, edits the blurb, re-exports, then deletes
  `cover.yaml`; each change flips `out_of_date`. Verification: core lib 1090
  passed / 4 ignored, ui-common 362, Tauri 5, conformance, and all eight
  field-bag/starter acceptance rows (four cover.yaml including freshness, four
  starter). E2E scoped acceptance and production-owner review were both
  reaffirmed at `57a1fcc`; the old blocker is closed. The reviewer's
  `current_merge` note was applied at `49e40dc`: preview and freshness share
  one metadata + blurb + cover.yaml builder, `merge_fields` adds validation,
  and `export_state` projects the same merge. The refactor is behavior-neutral
  for readable metadata; the only edge is that a metadata load failure now
  propagates through `export_state` instead of being swallowed into the default,
  while absence still yields the empty snapshot. The reviewer confirmed the
  `57a1fcc` approval carries through `49e40dc`; production-owner review
  confirmed it, and E2E re-pinned there.
- Verification for the starter slice: core lib 1084 passed / 4 ignored;
  ui-common 359 passed; Tauri lib 5 passed; frontend 317 passed. The ignored
  real-CLI resource test `bundled_cover_starter_is_a_conformant_template`
  inspected the shipped template (four roles, all five merge fields with
  `Title` 2, `Series` 1, `Volume` 2, `Author` 3, and `Blurb` 1, embedded
  links, six-by-nine conformance). The independent acceptance run at `a0697eb` passed
  4/4 headless, including a 5 mm printer bleed: the ebook front stayed
  864 × 1296 and the wrap validated PDF/X-4 at 946.35 × 676.35 pt
  ((2 × 152.4 + 19.05) + 2 × 5 mm). A separate 25.4 mm-spine smoke run produced
  964.35 × 676.35 pt, confirming the width follows the spine. The wrap contract
  is printer-bleed-only: the authored template bleed is replaced, never added.
  The pre-existing
  `translation_drafts::pending_branch_and_refresh_evidence_survive_real_git_clone`
  failure reproduces at `05f5e7a` in a clean worktree and is unrelated.
- Scoped decomposition approval for `a0697eb` (production `9a771c2`/`2191739`)
  is recorded in
  `../devlogs/2026-12-01-designcraft-covers-starter-bleed-review.md`. Its two
  notes were applied in `b8bd402`: `can_create_starter` is now the single
  store-owned rule (the adapter no longer repeats the config check), and the
  starter bytes plus their matching setup live together in
  `utilities/cover_starter.rs`, pinned by the conformance test reading the same
  trim. The panel now applies refreshed state through one path. Production
  changed after the independent acceptance at `a0697eb`: the asset field update
  in `4eac14a` and the production refactor in `b8bd402` (behavior-preserving:
  store-owned `can_create_starter`, single-sourced starter config/bytes, one
  panel application path). E2E's scoped acceptance was reaffirmed at `167c964`: all
  four starter rows passed (create with five-field uses, refuse-if-exists,
  refresh, printer-bleed 946.35 × 676.35 pt with the ebook front 864 × 1296)
  and the bundled conformance test passed. No native replay.
- Non-blocking review notes recorded: the inspection keeps flat fields beside
  `facts()` for now; conformance returns the problem list and the wrap path may
  re-read the baseline; label changes intentionally invalidate an export because
  they identify a different physical product.
- Storage contract: `docs/designcraft-cover-storage-format.md` is the versioned
  book-local format for template identity, print settings, export freshness, and
  the generated wrap/preview artifacts.

## Full-wrap composition and readier wrap links (2026-12-04)

A book with both `cover-art.jpg` and `cover-wrap.jpg` used to send both pictures
to every wrap render, so the front printed on top of the full wrap. That dual
composition is now opt-in. `CoverPrintSetup::use_front_artwork_on_wrap` defaults
to false, and `cover_artwork::wrap_pictures` is the one rule both the workflow
and freshness use: the full wrap prints alone; the front joins it only when the
flag is set, or when no wrap picture exists. The unused front digest is recorded
empty, so changing it does not mark a full-only export out of date.
`COVER_RENDER_CONTRACT_VERSION` moves to 2, so exports composed with both
pictures report out of date.

The Cover tab exposes the choice in print setup as **Also place the front cover
on the full wrap**, with the full-wrap-only default saved through the existing
setup path. The wrap preview link and the exported-wrap link now use the same
lighter `text-sky-300` treatment as the EPUB/book output links instead of the
darker primary link color. The React widget suite pins the checkbox transport
and the link class.

E2E accepted the behavior at `e6e64f6` + `9538077` with real-CLI renders. The
default wrap showed the wrap picture's own green front region and no magenta
front overlay; saving `use_front_artwork_on_wrap: true` and re-rendering put
the magenta front over it. Panel 21/21, design 25/25, artwork 8/8. Evidence:
`../devlogs/2026-12-04-full-only-wrap-acceptance.md`. Decomposition approved
`e6e64f6` with no findings: `wrap_pictures` is the one composition owner,
`wrap_digests` shares it for freshness, the flag is flattened into the export
snapshot, and render contract 2 marks every older dual-composed snapshot. The
link class is presentation-only. Review:
`../devlogs/2026-12-04-designcraft-covers-wrap-composition-review.md`.

## Environment page count refresh (2026-12-04)

The profile page count used to be read only when the panel loaded. A regenerated
interior PDF under `yard/<profile>/` left an already-open Cover tab showing the
old count, and preview/export sent that stale form value; saving the print setup
was the only thing that visibly re-read it. The count is now treated as an
environment input:

- `CoverPanelState.detected_page_count` exposes the current PDF count and marks
  the form field read-only while it is detected.
- `read_profile_page_count` is the UI-common read path, surfaced by the thin
  `coverProfilePageCount` command.
- The preview/export commands resolve the PDF count themselves. Preview returns
  the effective count and the detected marker with the result, so the field can
  display the count and only lock when it came from the PDF; export returns the
  updated panel state. **Refresh** re-reads for display without rendering.
  The detected value updates the form without marking the setup dirty or saving.
- `preview_wrap_for` and `export_profile_wrap` prefer the detected count over the
  request value, so a stale UI cannot render the wrong spine. Without a readable
  PDF the operator's typed count remains the fallback.
- Export freshness builds its current snapshot from the detected count when
  present. Regenerating the profile PDF therefore reports `out_of_date` without
  a setup save; removing the PDF falls back to the recorded count.
- A successful export already records the count in `interior_page_count` and the
  snapshot; no separate print-setup save is required for a new page count.

The panel continues to show the detected count read-only. `Refresh` explains the
manual fallback when no generated PDF exists.

Commits `3c6d1f3`/`2be0e03` added the environment read and freshness. `ff3951f`
makes the preview report the effective count plus the detected marker, `f7826ca`
pins the no-PDF fallback as unmarked, and `9ec6ddb` asserts the effective 23 /
detected 23 pair for a stale request. E2E re-pinned at `ff3951f` (test commit
`9ec6ddb`): panel 24/24, design 25/25, artwork 8/8. Decomposition approval
extends to `3c6d1f3..9ec6ddb` with no findings; review:
`../devlogs/2026-12-04-designcraft-covers-page-count-review.md`.

## Volume line follows the title (2026-12-04)

The live EPUB preview showed the volume number apparently inside the outline
title's `I`. The number was not part of the font: the front title frame was
bottom-justified, so a two-word title wrapped to two lines and grew upward into
the fixed volume frame behind it. The hollow `I` let the volume's gold body and
dark counter show through.

The starter's front title story now carries the volume line above the title:
two `Volume` paragraphs (`Volume Shadow` then `Volume`) followed by the
`Title` paragraph. The `Volume` paragraph's leading is 0 so the shadow and gold
line share a baseline; the title frame expands 50 pt **upward**, keeping its
bottom at the original title baseline. A wrapped title therefore pushes the
volume line up automatically without moving the title or the author frame; the
author gap is unchanged. The line stays above the title for one or two lines.
The separate front volume frames and their stories are removed. Field-use counts
are unchanged: `Volume` 2, `Title` 2, `Series` 1, `Author` 3, `Blurb` 1,
plus the two artwork fields.

Regeneration must preserve that story. The 2026-12-06 feathered-support asset
regeneration dropped the hand-patched story because the generator still authored
separate volume and title frames, so the bundled starter overlapped them again.
The generator now authors the three-paragraph `Volume` / `Volume` /
`Title` story itself, and
`the_bundled_starter_stacks_the_volume_line_above_the_title_in_one_story` pins
it. An existing workspace design created from the regressed asset picks up the
fix through **Reset to Default** in the Cover designs tab.

E2E accepted the fix at `96472ac` with test commit `35e92a1`. One-line and
two-line titles keep at least 17 pt between the volume band and the first title
line; the extra title line moves the volume up about 50 pt while the last title
baseline and author gap stay unchanged. The volume stays vector/extractable. A
design installed from the regressed `244d404` starter overlaps, and Reset to
Default writes the fixed starter byte-for-byte and restores the stack. The fix
is design-owned — starter artifact, generator tooling, and the archive guard,
with no Rust layer or dependency change — so it opens no new decomposition
scope. This is scoped acceptance, not a milestone seal.

Commit `7892104` updated the bundled starter; the active workspace design was
updated the same way for the live preview. The first asset commit expanded the
wrong edge and let the title touch the author; `a1e1e45` corrects the frame to
grow upward only. Verification: the starter conformance test passed with the
unchanged field counts, the starter rendered both PDF profile trims, the cover
design library tests passed (7/7), the live design rendered with a clear author
gap, and the workspace Rust suite stayed green with the usual `real_git_clone`
skip.

## Stored front and wrap previews on panel open (2026-12-04)

The Cover tab used to show a front preview only after clicking **Preview ebook
front**. The preview is already persisted under the book's `.iriebook/covers/`
previews, so the panel now restores it when it opens. `CoverPanelState` carries
the preview path and revision plus the stored PNG's SHA-256; React builds the
same preview state used by the Preview action, and the image uses the same
asset URL.

A current stored preview is directly adoptable. If the design, front artwork,
or merge details have changed since it was rendered, the preview is shown with
the existing stale warning and **Use as ebook cover** stays disabled until a
fresh preview is rendered. Adopting still verifies the SHA-256, so the bytes the operator sees
are the bytes written.

The wrap section restores the last preview for the selected profile from
`previews/<profile>/wrap-preview.pdf`; the open link is available without
rerendering. The profile directory is the identity, so switching to a profile
with no stored preview hides the link again. The legacy no-profile
`previews/wrap-preview.pdf` remains available in the legacy export section.

Tests: a ui-common case asserts the stored preview's content identity, a
profile case keeps the wrap preview under its own profile, and the CoverPanel
widget suite loads the stored image without calling the preview command, keeps
a stale stored front visible but not adoptable, and opens the stored wrap link.
The workspace Rust suite, frontend suite, Clippy, and the starter checks are
green.

## Custom variables editor (2026-12-04)

The Cover tab now edits the book's `cover.yaml` field bag directly. Each row has
a single-line **Variable name** and a multiline **Value**; **Add variable**
appends a row, **Save variables** replaces the file, and blank rows are ignored
so an unused row does not block a save. Each row's remove action is a trash icon
floating at the top-right of the **Value** field; it appears on hover or keyboard
focus and is always visible on small screens. While hidden it is pointer-inert,
so a stray click over the field cannot remove a row. The section is
profile-independent because the same merge values feed the ebook and print
paths.

Storage and policy are split:

- `utilities::cover_field_config` owns the standard binding catalog, name
  validation, sparse schema, defaults, and YAML parser/serializer.
  `format_cover_fields` omits defaults and reparses before returning, so a value
  the editor can save is always one the render path can read.
- `resource_access::cover_fields` owns loading and atomically replacing
  `cover.yaml`. A missing file is an empty configuration, a symlink is refused,
  and a failed save never truncates the existing file.
- `cover_panel` validates custom rows at the command boundary: duplicate names,
  standard binding names entered as custom rows, and reserved/invalid names fail
  with `invalid_cover_fields` before any write while preserving existing
  standard overrides and formatting. Saving returns the refreshed panel, and
  the export freshness snapshot marks a wrap out of date.
- An unreadable file no longer hides the panel. `CoverPanelState` carries
  `custom_variables_error` and `custom_variables_path`; the editor disables
  editing and offers **Open cover.yaml** and **Reload** so the operator can
  repair the file without hunting for it.

Editing a merge value also stales the stored front preview. The preview record
now carries a SHA-256 of `CoverMetadataSnapshot` (title, series, volume, author,
blurb, and extras), and the panel compares it with the current merge before
allowing **Use as ebook cover**. Records written before this field existed are
treated as stale, so an old preview cannot be adopted with new variables. The
stale banner describes a preview older than the design, artwork, or details.

Tests: core cases cover YAML round-tripping with multiline and scalar-looking
values, invalid and symlinked files; ui-common cases cover panel loading,
duplicate/reserved refusals with no write, multiline saving, and preview
staleness; the CoverPanel widget suite covers rendering existing rows, adding
and saving a multiline value, dirty state, and the invalid-file escape hatch.
The workspace Rust suite, frontend suite, Clippy, and the starter checks are
green.

Review (2026-12-05): the decomposition reviewer approved `8ea603d` as a clean
presentation change with row removal still owned by the parent callback.
Follow-up `e80fc73` added the pointer-events guard for the stray-click
observation; the hidden action is now inert until revealed. The reviewer
confirmed `e80fc73` stays inside the same scope, so no new approval is needed.
E2E accepted the pair with test commits `182414c` + `91544d3`: one trash button
per row, the hover/focus/mobile visibility contract, the inert hidden state, row
removal and dirty marking, and busy disabling. The extended row also exercises
hover reveal -> remove, trash focus -> remove, and the pointer-events guard class
contract. jsdom cannot evaluate Tailwind `:hover`/`pointer-events`, so the
pixel-level invisible-click proof is not simulated; native replay was waived for
this DOM/CSS-only delta. Fresh counts at `8ea603d` + `e80fc73`: section + hook
acceptance 5/5, full frontend 364/364. This is a scoped acceptance, not a
milestone seal; the milestone decomposition seal remains `4db873c`.

## Preview progress and responsive rendering (2026-12-04)

Front and wrap previews invoke `designcraft-cli` and image processing, so the
renderer can take several seconds. The Tauri preview commands are now async and
run the blocking work through `tauri::async_runtime::spawn_blocking`; the webview
keeps painting instead of freezing the window while the renderer runs.

The **Preview ebook front** and **Preview wrap** buttons show a spinning
`LoaderCircle` and their label changes to “Rendering cover preview…” or
“Rendering wrap preview…”. An `aria-live` status line below the controls says
the renderer can take a moment, and both buttons expose `aria-busy` while the
command is pending. Reduced-motion users get the same status without the spin.

**Export wrap** also renders and writes the wrap PDF plus its measurement
sidecar, so its Tauri command runs on the same blocking worker rather than the
main thread. While it runs, the button shows a spinner, changes to “Exporting
wrap…”, exposes `aria-busy`, and the status line below the controls remains
visible.

Tests use a deferred preview promise so the loading state is observed, then
assert the spinner, `aria-busy`, and status text disappear when the render
resolves. The async transport adds no TypeScript binding change.

## Back-panel frame border (2026-12-04)

The faint rectangle on the back cover was not a blurb frame or a renderer guide.
It was the **Back panel** role frame's own 1 pt `[Black]` stroke. New DesignCraft
documents default an unassigned frame to a black stroke, and the starter created
the back panel without clearing it. The wrap transform scaled that frame to the
trim, so the border appeared just inside the trim edge around the whole back
panel; at small crops it can look like a box around the blurb.

The bundled starter and the starter generator now set the background, back
panel, wrap-artwork, and front-artwork frames to `[None]` stroke explicitly. A
regression test reads `resources/cover-starter.designcraft` and asserts the
Back panel stroke is `[None]`. Designs created before this fix still carry the
old stroke; select the **Back panel** frame in DesignCraft and clear its stroke
(or run `object.stroke` with `swatch: "[None]"` on its item id) before
re-previewing.

## Rich cover-field formatting

Every cover merge field accepts a deliberately small rich-text dialect when
its effective field formatting enables markdown. `utilities::cover_field_config`
owns the per-field default and sparse `cover.yaml` deviations: only **Blurb**
starts with markdown on; all other standard and custom fields start literal.
Enabling markdown on a field applies the dialect to its metadata default, cover
override, or custom value alike, and disabling it keeps the raw value literal
even when it contains markup characters.

Every newline starts a paragraph. A paragraph may begin with one of these
alignment markers:

- `[left]`
- `[center]`
- `[right]`
- `[justify]`

The marker is stripped before the merge. A paragraph without a marker follows
the design's paragraph style. `[justify]` maps to DesignCraft's
`leftJustified`: every line except the last is stretched, and the last line
stays natural. A one-line paragraph therefore cannot show visible justification.

Inside a paragraph, `**bold**`, `*italic*`, and `***bold italic***` are
supported. Inline HTML spans set colour, point size, and letter case using the
inline-HTML form that Markdown accepts:
`<span style="color: #fbc83c; font-size: 18pt; text-transform: uppercase">text</span>`.
Colour accepts `#rgb`, `#rrggbb`, or a common CSS colour name; `font-size` uses
`pt` from 0.1 to 1296; `text-transform` accepts `none`, `uppercase`, `lowercase`,
or `capitalize`. Spans nest and inherit, and combine with bold and italic. A
literal marker can be escaped: `\[right]`, `\*`, and `\<span` stay text. An
unknown line-start marker, an unmatched emphasis marker, or an unsupported,
malformed, unclosed, or unmatched span fails the render with a paragraph number
instead of silently producing the wrong cover.

A field-level `style.text-transform` applies the same transform to the whole
effective field. Paragraph markers are parsed first and are never transformed;
an inline `<span style="text-transform: ...">` overrides the field-level
transform for its run and restores it when the span closes. Field and inline
styles share the `utilities::cover_style::TextTransform` vocabulary.

The merge receives plain text with inline and field-level `text-transform`
already resolved into the merged characters, so wrap and reflow cannot change
case differently from the displayed style. The adapter parses every
markdown-enabled standard or custom field, keeping markdown-off fields literal,
and reports invalid markup with the field name and paragraph number. After
`data.merge`, it uses DesignCraft's own `text.select` with UTF-8 byte offsets,
then `type.align`, `type.bold`, and `type.italic`. A span colour creates one
transient `swatch.create` in the staged render (never in the master design) and
a span size or colour uses `type.char`; the design still owns fonts, leading,
margins, and spacing, while the text owns alignment, emphasis, case, and
explicit colour or size overrides. The same commands run for the front PNG and
the wrap PDF, so preview and export cannot diverge. Because
`CoverMetadataSnapshot` carries effective values and field formatting
deviations, changing a field's markdown or style setting stales a stored
preview just like changing the words or a marker.

The parser tests cover all four alignments, per-paragraph defaults, bold,
italic, bold-italic, escapes, Romanian diacritics and byte offsets, CRLF input,
blank paragraphs, field-level base transforms with inline override/restore,
text-transform inheritance and errors, and malformed marker errors. The adapter
tests cover per-field markdown for standard, custom, and metadata-default
values, literal markdown-off fields, field transforms combined with emphasis
and inline colour, invalid-markup propagation with the field name, command
offsets against a non-zero placeholder anchor, duplicate placeholder targets,
and the front render command order.

## Cover fields editor

The Cover tab lists standard cover bindings first in catalog order — `Title`,
`Series`, `Volume`, `SideVolume`, `Author`, `Blurb` — followed by the book's
custom variables in name order. Standard names are read-only; custom names stay
editable. Only custom rows have a remove action. Standard rows never offer a
reset button because clearing the override restores the default.

Every row shows its saved override or custom text in a read-only, single-line
value box that ellipsizes overflow. Newlines are flattened to spaces in this
one-line preview. Standard rows with no override show the metadata or
`blurb.md` default as a muted watermark; the popup editor shows the same default
as its placeholder. A pencil button beside each row opens a multiline popup
bound to that field's value and its formatting toggles. Edits remain in the
editor's draft until **Save cover fields** writes `cover.yaml`.

The popup exposes **Markdown** and **Uppercase** switches for every standard
and custom field. Only `Blurb` defaults to Markdown on; all other fields start
literal. Toggling applies to metadata and `blurb.md` defaults alike: enabling a
toggle on a field with no override writes a formatting deviation without
copying the default into `cover.yaml`. Uppercase is a full-field style stored
as the exact CSS/Markdown `style.text-transform: uppercase`, never a boolean,
so future style properties can join `CoverFieldStyle`. Enabling Uppercase also
enables Markdown. Uppercase stays active only while Markdown stays on, so
turning Markdown off leaves the field literal; turning Uppercase off leaves
Markdown on. The editor's closed formatting choices prevent contradictory
combinations from being constructed, and the core owns toggle transitions and
sparse storage. Hand-edited `lowercase` or `capitalize` transforms remain
representable in storage and render normally until changed in the editor.

A blank standard value tells the save operation to revert that binding to its
derived default and omit the override. Default values and default formatting
are never written to `cover.yaml`. A blank custom row is ignored, a custom row
with a name stays even when its value is empty, and omitted custom rows are
removed. Custom names must not be blank, duplicated, reserved, invalid, or
shadow a standard binding. Invalid rows fail `invalid_cover_fields` before any
write, leaving `cover.yaml` intact.

## Default blurb style (2026-12-04)

The bundled starter's **Back Blurb** paragraph style now defaults to
`leftJustified` and leaves 8 pt after each paragraph. A blurb with no alignment
marker therefore reads as justified prose with a visible gap between
paragraphs; `[left]`, `[center]`, or `[right]` still override the default, and
`[justify]` remains available for an explicit choice. Blurb text is filled with
**Bright Gold**, the same swatch as the **Title** stroke; bold and italic runs
keep that colour. The starter generator and the bundled artifact were both
updated, and the archive test asserts the style's alignment, spacing, and gold
fill.

Designs created before this change keep their old style. Set their **Back
Blurb** paragraph style to justified with 8 pt space after, or create a new
design from the starter.

## Feathered blurb support (2026-12-05)

The starter now places a **Back Blurb Support** panel behind the blurb: a
`[Black]` rectangle at **40% opacity** with a **44 pt feather** and no stroke.
The panel is authored with the same **44 pt gap** around the **Back Blurb**
text frame and both objects sit inside the `back` group. The design owns the
panel's fill, opacity, feather, and gap; IrieBook does not carry those values in
Rust.

When the design has this pair, the print renderer fits the merged blurb to its
height (`autoSize heightOnly`, top-left reference), reads the fitted text frame
from the merged document, and resizes only the support panel to the authored
gap. A trim change scales the gap with the back group before the panel is
refitted. Designs without a support panel keep the previous plain-blurb
behaviour.

The support is a soft effect, so DesignCraft flattens it into the 300 ppi
background image while the blurb stays vector text. The Bright Gold fill,
bold/italic runs, alignment, and 8 pt paragraph spacing are therefore still
extractable. The archive test pins the panel name, fill, opacity, feather, gap,
grouping, and the blurb's unchanged style.

E2E accepted the net `244d404 + e6651ee` with test commit `459e49b`. The
support is visible as a feathered region behind the blurb, follows short and
long blurbs, and leaves the text extractable with its bold and italic fonts.
Counts: rich-blurb 9/9 (external proof included), panel 24/24, design library
25/25, artwork 8/8, archive 1/1, both PDF profile trims 1/1. Evidence is in
`/tmp/opencode/cover-rich-blurb-evidence/support-{short,long}-{on,off}.pdf` and
`../devlogs/2026-12-05-blurb-support-panel-acceptance.md`. Decomposition closed
both findings and approved the net `244d404..e6651ee`: `support_bounds_for` moved
to `utilities`, keeping resource access off the engine, and the fit stage is
documented. This is scoped E2E acceptance, not a milestone seal; the milestone
decomposition seal remains `4db873c`.

### Review and seal status (2026-12-04)

The volatility-based decomposition reviewer approved `9a9bb78` at HEAD
`9a9bb78` with a clean tree. The seal is scoped to this slice, not a milestone
seal; the milestone decomposition seal remains `4db873c`. The reviewer also
confirmed that `24f66c5` made no layer change, and that `639dbe4` and `940e6ab`
stay inside the same scope (starter asset + generator + test/docs) with no new
seal. For `940e6ab`, the only document change was the Back Blurb fill from
`Ivory` to `Bright Gold`; colour remains design-owned because the adapter emits
no colour command.

Non-blocking observations recorded for later:

- The rich-field enablement list and its currently unused predicate live in the
  grammar module. If a second consumer appears, move the policy to cover-field
  metadata and keep the parser field-blind.
- The parser stays in `utilities` while it is one small pure dialect. If it
  grows another algorithm family or a second renderer, move it to
  `engines/text_processing`.
- `prepare_merge` currently reports malformed authoring input as
  `DesignCraftMerge`. If the UI needs a distinct input error, parse in the
  manager or add a dedicated variant.

The previously noted reproducibility gap is closed for the combined
`Volume` / `Title` story: the generator now authors that story and the
archive test pins it, so regenerating the starter cannot silently separate the
volume line from the title again.

### E2E acceptance (2026-12-04)

The E2E session accepted the rich blurb and fixed starter border at production
revisions `9a9bb78` + `24f66c5`, with test commit `d57a6b4`. Its ignored real
CLI suite `iriebook-ui-common/tests/cover_rich_blurb_acceptance.rs` passed 4/4:
mixed paragraph alignment and emphasis, long justified wrapping and preview
staleness with an unchanged front crop, malformed-marker failures that publish
no wrap, and a fresh starter wrap with no back-cover hairline. Fresh counts were
rich 4/4, panel 24/24, design 25/25, artwork 8/8. Evidence:
`../devlogs/2026-12-04-cover-rich-blurb-native-acceptance.md`.

This is a scoped acceptance, not a milestone seal. The live designs
`default`/`default3` still carry the old back-panel stroke; their **blurb
style** was patched separately for the new default. The active Romanian design
`design4` was left untouched.

A later test-only revision, `1f441f3`, fixed baseline ordering in the
acceptance grouping (JUSTSTART at y=161.00001 versus the bold run at
y=161.00000). The renderer was correct; the test now clusters words within 2 pt
of a baseline before ordering by x. Fresh runs were 6/6 with the external proof
artifact, including the previously reported mixed-alignment PDF.

The default-blurb-style delta `639dbe4` is covered by test commit `708658a`,
which renders a fresh temp copy of the bundled starter: three unmarked
paragraphs justify with 16 pt leading and a 24 pt paragraph gap, and explicit
`[left]`/`[center]`/`[right]` markers override the default on the same design.
Fresh runs at `639dbe4` + `708658a`: rich 7/7 (including the external proof
PDF), panel 24/24, design 25/25, artwork 8/8. The live Romanian book and
`design4` remain untouched.

The gold blurb delta `940e6ab` is covered by test commit `89cacee`. The new row
`the_blurb_wears_the_title_gold_in_regular_bold_and_italic_runs` renders a fresh
starter copy and probes the PDF font specs: `LEFTSTART`, `RIGHTSTART`,
`JUSTSTART`, `boldcurrent`, and `italiccurrent` all report `#fbc83c` Bright
Gold, none reports the old Ivory `#ded4bb`, and the emphasis runs keep their
bold/italic tags. Markers stay stripped and the justified paragraph still
reaches the right edge with a short last line. The row pins the Bright Gold
swatch value because the outlined Title renders through its own colour-managed
outline (`#f7c437`). Fresh counts at `940e6ab` + `89cacee`: rich
`--include-ignored` 8/8, panel 24/24, design 25/25, artwork 8/8. Evidence:
`../devlogs/2026-12-04-cover-rich-blurb-native-acceptance.md` and
`/tmp/opencode/cover-rich-blurb-evidence/`. This is a scoped acceptance, not a
milestone seal; the milestone decomposition seal remains `4db873c`.

### Cover source toggle review (2026-12-04)

The volatility-based decomposition reviewer gave a scoped approval for
`c13b89e`, the Cover tab's **Design here** / **I already have one** split. It is
a thin presentation change: `BookCoverTab` owns the toggle and composes the two
views, while `ExistingCover` only renders the current image and routes the
replace action to the existing `BookViewer` callback. The multi-step replace
flow keeps its owner; no backend, command, manager, or DesignCraft code moved.

Non-blocking observations:

- The default **Design here** is a product constant today. If it should ever
  depend on book state, compute it in the ui-common panel projection and pass
  it in rather than adding a rule to the component.
- `ExistingCover`'s in-flight flag and `BookViewer`'s loading toast are two
  presentation busy signals on one flow. Align them only if they can disagree
  about completion.
- The mode is not persisted. If persistence is wanted later, it belongs in
  ui-common/session state, not the component.

This is a slice approval, not a milestone seal; E2E acceptance is recorded
below.

E2E accepted `c13b89e` with test commit `7a1271a`. The new
`BookCoverTab.acceptance.test.tsx` rows cover the mounted lifecycle and the
remount reset: the tab starts on **Design here**, keeps the chosen source while
mounted, and returns to **Design here** when the Cover tab remounts. The
existing Cover panel suite stayed green, both replace affordances still route to
the unchanged `BookViewer` callback, and the header duplicate is gone. Fresh
counts: 3 targeted files 6/6, full frontend 346/346 across 62 files. Native
replay was not required because the delta is presentation-only and the backend
path is unchanged. Evidence: `../devlogs/2026-12-04-cover-source-toggle-acceptance.md`.
This is a scoped acceptance, not a milestone seal; the milestone decomposition
seal remains `4db873c`.

### Secondary detail cleanup (2026-12-05)

The book viewer no longer mounts the **Publication readiness** details box for
translation books (`2385d29`), and the Cover panel's EPUB section no longer
prints the effective-cover label (`Book-root cover.jpg` / `No effective ebook
cover`) or the legacy PDF-profile artwork state (`5d59ea7`). The adoption state
(`Preview only` / `Adopted as ebook cover`) remains. The four now-unused
`cover.state` strings were removed. `CoverPanelState.effective_cover` remains in
the serialized state as a documented diagnostic: the effective path drives
adoption. `.legacy_profile_artwork` was later removed with the per-profile
artwork cleanup (see below). `PublicationPanel` remains in the tree but dormant;
its owner, re-mount condition, and active tests are recorded in
`publication-readiness.md`. Decomposition approved
both commits as clean presentation removals with no layer or ownership change;
review: `../devlogs/2026-12-05-secondary-cover-detail-hides-decomposition-review.md`.

E2E accepted the pair with test commit `c11fc91`. `BookViewer.acceptance.test.tsx`
renders a translation book and asserts the readiness box and title are absent;
the Cover panel test pins both removed labels absent, while the adoption state
and preview/adopt journeys stay green. Fresh counts: new row 1/1, CoverPanel
24/24, full frontend 347/347 across 63 files. Native replay was not required
because the delta is DOM-only and the backend/publication workflow is unchanged.
Evidence: `../devlogs/2026-12-05-secondary-cover-detail-hides-acceptance.md`.
This is a scoped acceptance, not a milestone seal; the milestone decomposition
seal remains `4db873c`.

### PDF profile artwork removal (2026-12-05)

PDF profiles no longer own covers. The PDF Profile tab dropped the **PDF
embedded cover** and **Print cover** slots and their replacement command;
`PdfProfileState` now carries only profile selection, dimensions, identifier
display, and the `profile.json` path. The generated PDF still embeds the
book-root `cover.jpg`, and Pandoc resolves it directly.

The dead profile-cover storage surface was removed with the UI: `CoverProfile`,
`PrintCoverProfile`, `ProfileCoverSource`, `PdfProfileImageKind`,
`file::resolve_pdf_cover_path`, `get_pdf_profile_image_file`,
`replace_pdf_profile_image`, and the `replace_book_pdf_profile_image` command.
The effective-cover projection no longer reports `LegacyProfileArtwork`; the
book-root cover is the single precedence fact.

Existing per-profile `cover.jpg` / `printcover.jpg` files are inert legacy data.
They are not read, written, or deleted by this cleanup. A guard test seeds both
the root cover and a profile cover and asserts Pandoc resolves the root.

E2E accepted the cleanup with test commits `d07fccb` + `fc8ff7f`. The PDF Profile
tab's note is intentionally absent and the acceptance pins `pdf-cover-note`
absent. Counts: new Rust acceptance 2/2, cover panel 24/24, design library 25/25,
cover artwork 8/8, frontend 388/388, `tsc`/build green. The full workspace passes
with three pre-existing real-git-clone checkpoint tests excluded; they fail
identically at `7cc06d2`. Scoped acceptance, not a milestone seal; the milestone
decomposition seal remains `4db873c`.

### Spine content and front-matched treatments (2026-12-06)

The bundled starter's spine now reads **author → volume → title** when the
spine is turned upright. The volume uses `SideVolume`, a short value
separate from the front's `Volume`: an explicit `cover.yaml` value wins,
otherwise the trailing Roman numeral of `Volume` is used
(`CARTEA XVII` → `XVII`), otherwise the raw numeric volume is Romanised
(`17` → `XVII`). This keeps a long front label such as `CARTEA I` out of the
narrow spine frame. Each value carries its front-cover treatment: Playfair Display SC
`Signature Gold` with the 50% shadow copy for the author; `Cinzel Bold` at
27 pt with the dark stroke copy for the volume, one step above the front's
23 pt; and `Cinzel Regular` at 24 pt, tracking 0, `Bright Gold` 2.6 pt stroke
with no fill for the title.

All three spine text frames use centered vertical justification so the runs
share one optical centreline. The author frame is 28 pt thick and the volume
and title frames are 30 pt, centred on the spine so a 15.5 mm spine with 2.5 mm
fold safety stays within the 0.25 mm tolerance. The front's stacked
volume/title story is unchanged. Field uses become `Title` 2, `Series` 1,
`Volume` 2, `SideVolume` 2, `Author` 4, `Blurb` 1, and the two
image slots 1 each.

The wrap preflight runs on the staged template before merge, so its overset
finding described the `<<SideVolume>>` placeholder itself rather than
the merged value. The workflow now ignores preflight overset and keeps its
font/link/resource gate; the merged `story.get` check remains the authoritative
overset gate.

Verification: the bundled archive test pins the spine story set, styles, and
author-shadow opacity; the real-CLI starter conformance and both PDF-profile
trim renders pass; the narrow-spine safety test passes at 15.5 mm with 2.5 mm
fold safety; `cover_starter_volume_title_acceptance` passes with
`Volume: CARTEA I`, and the rich-blurb starter rows pass apart from the
external proof-PDF row that needs `COVER_RICH_BLURB_PROOF_PDF`. Scope is the
starter generator, the bundled resource, the cover merge field mapping, and the
workflow preflight gate. A very long spine title can still overset the 340 pt
title frame, so spine titles remain display text.

The first ship bound the spine to `Volume` and gated the wrap on the
unmerged preflight, so the documented `Volume: CARTEA I` overflowed both
as a long value and as a placeholder. The dedicated side field and the merged
overset gate replaced that behavior before release.

### ISBN barcode on the back cover (2026-12-07)

Books with a valid ISBN now get an EAN-13 barcode on the paperback wrap. The
wrap belongs to a printed edition, so the selected print profile's
`copyright.isbn` is the first source: it wins when the profile uses a
bibliographic record such as the Biblioteca Națională block. `metadata.yaml`
identifier entries whose scheme names an ISBN are the fallback, so a profile
without its own ISBN (or the generic wrap path, which uses the active profile)
still works. `utilities/cover_metadata.rs` validates the chosen value as
ISBN-10 or ISBN-13 and always encodes ISBN-13 using the 978 Bookland prefix. A
valid ISBN-13 keeps its hyphenated display form; a hyphenated ISBN-10 is
converted to the matching 978 display. A missing or invalid ISBN produces no
barcode and does not block the wrap, and an invalid profile ISBN falls back to
metadata silently. Reading a profile for its ISBN is read-only and never
materialises a profile as a side effect.

The tile follows the approved lab: 920 × 480 px at 576 dpi (40.57 × 21.17 mm),
EAN-13 bars at 60% of nominal height (42 X-dims), `ISBN 978-…` above the bars,
and standard human-readable digits below. The starter binds the optional
`ISBNBarcode` image field in a 115 × 60 pt frame at the back trim's bottom-left
corner. The frame sits outside the back group as the top-most page item, above
the blurb. A trim change fits the back group, then a separate barcode stage
places this frame absolutely at 15 mm from the left trim and 5 mm above the
bottom trim, so the printed tile keeps the same millimetres on every profile.
The blurb frame and its top-aligned behaviour are unchanged; this is deliberate,
so the white barcode tile wins if long text ever reaches the corner.

The merge omits `ISBNBarcode` entirely when no barcode exists. An empty image
path would be reported by DesignCraft as a missing image and would block the
wrap, whereas an omitted optional key leaves the frame blank.

Decomposition: `utilities/isbn.rs` owns ISBN identity and normalisation;
`utilities/barcode.rs` holds the neutral module/caption plan; `engines/barcode.rs`
owns EAN-13 encoding and caption/grouping; `resource_access/barcode.rs` owns the
volatile font, pixel geometry, and PNG boundary using an embedded Liberation
Sans face; `engines/print_cover.rs` owns the absolute barcode fit after the
panel fit; `managers/cover_workflow.rs` only orchestrates the tempfile, plan and
merge input. Verification: ISBN and EAN-13 unit tests, renderer pixel tests,
absolute-fit tests for a changed trim, merge-field presence/absence tests,
workflow ISBN/no-ISBN and invalid-ISBN tests, the starter barcode-slot archive
test, and a real-CLI test that checks the white tile appears only when the
barcode is supplied. The real Draft2Digital and Bookbite wrap PDFs were
rasterised and both `zbarimg` runs decoded `9780306406157`; the measured tile
stays 40.57 × 21.17 mm at 15 mm/5 mm on both profiles. A failing barcode
renderer is tested to fail the export and keep the previous good wrap
byte-identical. Field uses become `Title` 2, `Series` 1, `Volume` 2,
`SideVolume` 2, `Author` 4, `Blurb` 1, `FrontArtwork` 1, `WrapArtwork` 1,
`ISBNBarcode` 1.

Seals: the decomposition reviewer issued the scoped decomposition seal at
`3547a30`; the E2E session sealed acceptance at `3547a30` plus its test-only
commit `9228492`. The milestone seal is unchanged at `4db873c`. The reviewed
production chain is `bdbe4ad` → `def79c3` → `a07193e` → `be14a53` → `3547a30`;
nothing was pushed or merged. E2E evidence lives in
`../devlogs/2026-12-07-isbn-barcode-acceptance.md`.

Scope is the ISBN value object, EAN-13 engine, PNG renderer, cover merge
mapping, workflow orchestration, starter generator/template, and user help.
The ebook front stays barcode-free. The barcode height is intentionally below
the GS1 nominal bar height; if a distributor rejects it, the geometry constant
can move to 80% or 100% without changing the slot width or X-dimension.

### Follow-up: print-profile ISBN source (2026-12-08)

The first ship read only `metadata.yaml` identifiers, so books whose ISBN lives
in the print profile's bibliographic record (Example Book, Example Sequel, Third Book)
never received a barcode. `c8868dc` makes the rendered profile's
`copyright.isbn` the first source and keeps metadata identifiers as the
fallback; an invalid profile ISBN is silent and falls back. Reading a profile
for this is read-only and never materialises one. The export snapshot carries
the profile ISBN, so editing it flips that profile's wrap to `out_of_date`.

Verification for this revision: core mapping tests
(`a_print_profile_isbn_wins_over_edition_metadata`,
`an_invalid_print_profile_isbn_is_silent_and_keeps_the_metadata_isbn`), the
read-only profile test
(`read_pdf_profile_document_is_read_only_and_returns_none_when_absent`),
ui-common fallback and freshness tests
(`a_print_profile_isbn_wins_for_its_own_wrap_and_others_fall_back`,
`editing_the_print_profile_isbn_makes_its_wrap_export_out_of_date`), and the
full `iriebook` and `iriebook-ui-common` suites plus clippy with no new
warnings.
