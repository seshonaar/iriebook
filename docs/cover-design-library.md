# Workspace cover designs

Status: implemented. Decomposition approved at `1c74ce8`; the storage,
association, slot, artwork, import, and tab slices are committed. The
raw-picture browsing follow-on is approved unconditionally for
`de91194..0a54470`; E2E accepted at `0a54470` and re-pinned at `1646dc0`
(the asset-protocol preview fix). Supersedes
the book-local template flow in `designcraft-covers.md`.

## Why

A cover design is a house style: it changes when the imprint or series look
changes, and every book using it should follow. The book owns what is actually
its own — the raw cover pictures and the metadata. Cloning the design into each
book copies the stable thing and bloats the book repository with embedded
artwork (a real book template is 1.3 MB; the starter is 52 KB).

The design library lives at the workspace root, so it travels with the books it
serves and its edits are reviewed in the workspace's own history.

## Ownership

| Owner | Artifact |
| --- | --- |
| Workspace | `designs/<name>.designcraft` |
| Book | `cover-art.jpg` (raw front), `cover-wrap.jpg` (raw full artwork), metadata, `cover.yaml` |
| Book | `cover.jpg` (effective ebook cover, and raw-front fallback when `cover-art.jpg` is absent) |
| Book | `.iriebook/covers/config.json` (design name, print setup; local export receipts stay in ignored `exports/receipts.json`) |
| Book | rendered artifacts (`cover.jpg` adoption, profile `wrap.pdf` files) |

No migration tooling: the book-local template feature has not shipped. Existing
development workbooks keep their files but nothing reads them.

## Choosing the pictures

The Cover tab owns both raw pictures. Each row shows a thumbnail, the canonical
file name, its pixel size and byte size, with **Choose…**/**Replace…** and
**Remove**. Choosing opens a file dialog, copies the selected picture into the
book, and leaves the original where it was.

- The picture is decoded and re-encoded as JPEG (quality 92) and written
  atomically to the canonical name. A PNG or WebP therefore cannot land as
  mislabeled `.jpg` bytes; EXIF orientation is applied first, and transparency
  is flattened onto white.
- **Front artwork** writes `cover-art.jpg`. When that file is absent, the panel
  shows `cover.jpg` with a fallback note and no Remove action, because
  `cover.jpg` is the adopted ebook cover, not a raw input.
- **Wrap artwork** writes `cover-wrap.jpg` and has its own Remove.
- Removing a raw picture never deletes `cover.jpg`, never deletes the design, and
  never touches another book.
- Replacing a picture marks an existing front preview stale through the artwork
  digest; the next preview re-stages the new bytes.

## Workspace layout

```
<workspace>/
├── designs/
│   ├── irie-canonical.designcraft
│   └── irie-noir.designcraft
├── book-a/
│   ├── cover-art.jpg
│   ├── cover-wrap.jpg
│   ├── cover.jpg
│   └── .iriebook/covers/config.json
└── book-b/…
```

The workspace root is always supplied by the caller: the desktop app passes the
folder it scanned, and a CLI run passes the folder it was given. Core code never
derives the workspace from a book path and never walks ancestors. A lone book's
workspace is its own folder, so `designs/` sits beside the manuscript. A book
nested deeper in a workspace is reached through that workspace, which the app
already knows; without it the design is reported missing rather than guessed.

The design name is the file stem. Names are unique in the workspace; the
library refuses to create or rename onto an existing name.

## Template contract

Two reserved image merge fields, beside the existing text fields:

- `FrontArtwork` — bound to a frame inside the front panel.
- `WrapArtwork` — bound to a frame covering the whole page box.

Artwork names remain reserved in `cover.yaml`, so a book cannot supply a
picture path through cover fields; standard text bindings are overridable
standard variables instead.

Both slots are required. A design is accepted only when its
`dataMerge.placeholders` contain one image placeholder for each field, with the
anchors above. The check runs on association and on every inspection, so a
design edited into an invalid state is refused instead of silently rendering
its sample picture.

The neutral names, roles, and slot facts live in `utilities/cover_template.rs`.
Reading them from the DesignCraft archive belongs to the DesignCraft adapter.

A binding is stored in the design as:

```json
{"anchor": {"id": 13, "kind": "item"}, "field": "FrontArtwork",
 "role": "image", "id": 42, "sourceId": 7}
```

Verification reads `dataMerge.placeholders` from `document.json` inside the
archive and keeps entries whose `anchor.kind` is `item`. `data.fields` lists
the attached source's fields, not the placeholders: its `kind` is the source
column type (`text` for the picture path), so it cannot prove a slot. `id` and
`sourceId` are not part of the contract.

The adapter exposes placeholders as neutral facts carrying field, role, anchor
(story range or item id), and — for an item anchor — the item's bounds. The
bounds travel in the fact so the engine never reads the DesignCraft archive.
`TemplateField` keeps the source `kind` for completeness. Placement is one
engine rule used by association and every inspection: `FrontArtwork` bound
exactly once to a frame inside the front panel, `WrapArtwork` bound exactly once
to a frame over the page box. The bundled starter binds both slots.

The spine group is optional. Background, back, front, and the two folds define
the wrap; a design without a spine group simply has no spine text or lines, and
no spine safety check.

The `back` role's panel frame must not carry a stroke. A stroked panel is a
1 pt border at the trim edge around the whole back cover; it is not a blurb
frame line. The bundled starter clears the stroke on its panel and artwork
frames.

Authoring needs a data source to declare the fields; the placeholder then
survives `data.source.remove` and a save, so a design carries no CSV dependency.
The shipped starter declares all fields in its source, including the two
picture fields.

`FrontArtwork`, `WrapArtwork`, and `ISBNBarcode` are reserved in `cover.yaml`.
The reserved set has one owner: `cover_field_config` refuses them, taking the
names from `cover_template`, so a designation cannot drift between the file
reader and the template vocabulary.

## Rendering

- `FrontArtwork` receives an absolute path to the raw front: `cover-art.jpg`
  when it exists, else `cover.jpg` (the effective cover and the fallback for
  books that never had a separate raw front).
- `WrapArtwork` receives an absolute path to `cover-wrap.jpg` when it exists.
- Adoption writes `cover.jpg` only. It never overwrites `cover-art.jpg`, so a
  later render cannot print the title over the title already burned into the
  adopted cover.
- Both keys are always sent; an absent picture is the empty string, which
  blanks the slot. An omitted key is not equivalent: DesignCraft leaves the
  design-time placeholder in place, and unknown keys are ignored silently.
- A full wrap picture prints alone by default. Set a profile's
  `use_front_artwork_on_wrap` to also place the front picture in the front panel
  over the wrap. Without a wrap picture, the front picture still fills its panel.
  The unused front's digest is not recorded, so editing it does not stale a
  full-only wrap.
- No picture at all is refused before DesignCraft runs.
- Paths are absolute; the merge does not need `linkImages`, and absolute paths
  containing spaces work. `missingImages` reports entries as
  `{ field, path, record }`; an empty path is the intentional blank, not a
  failure.
- The full picture carries no spine trace. The design owns the spine strip, the
  spine text, and the folds — or leaves them out.
- `cover-wrap.jpg` is artwork, not a finished wrap; a finished wrap remains a
  separate import. Artwork only makes sense at the trim it was drawn for, so a
  book that also has a front picture keeps a trim-independent EPUB front.
- A spine-width change at the authored trim moves the front by the delta, moves
  the spine by half the delta, and moves the spine fold guide. A trim change scales
  the back, front, and spine groups by the same uniform trim scale. The spine group
  is centred in the requested spine width rather than stretched across it, so
  rotated spine lettering keeps its natural proportions and centreline. The spine
  safety check applies the same transform before checking the frames.

EPUB still renders the page and crops the authored front; a wrap-only book
therefore yields the front region of its full picture. The print plan treats
the wrap slot as a crop-to-fill target, like the front artwork today.

### EPUB front crop

The preview renders the whole page at scale 2, including the design's bleed.
The crop is the authored front trim, not the bleed:

```
x = (rendered_bleed + front_panel_left) × pt_per_mm × scale
y = rendered_bleed × pt_per_mm × scale
w = authored_trim_width × pt_per_mm × scale
h = authored_trim_height × pt_per_mm × scale
```

`rendered_bleed` is measured from the rendered width, so it follows the design,
not the printer profile. The shipped starter page is 918 × 648 pt with 9 pt
bleed and a 432 × 648 pt front, so the preview is 864 × 1296 px (bleed cropped
out). A wrap-only book uses the same crop over the merged full picture.

## Failure codes

Stable codes consumed by the desktop surface:

| Code | Meaning |
| --- | --- |
| `no_design` | the book has not chosen a design |
| `missing_design` | the chosen name is absent from the workspace library |
| `invalid_design` | unreadable archive, failed conformance, or a missing or misplaced image slot |
| `design_exists` | create, duplicate, or rename target already exists |
| `design_in_use` | rename or delete while a workspace book names the design |
| `missing_artwork` | none of `cover-art.jpg`, `cover.jpg`, or `cover-wrap.jpg` exists; refused before DesignCraft runs |
| `invalid_artwork` | a chosen picture cannot be decoded or converted to JPEG; the previous picture, if any, survives |
| `missing_executable` | DesignCraft is unavailable, for association or rendering |

`invalid_design` replaces `unreadable_template`; `no_design` replaces
`missing_template`. `overset`, `spine_safety`, `render_failed`,
`export_failed`, `export_conflict`, and `resource_failure` are unchanged.

Association always inspects the design and does not persist a failed
association. A missing executable is reported separately from an invalid
design.

## Panel state

`CoverPanelState.template` becomes `design`:

```text
design: { name, sha256, current_sha256, stale, present, problem }
artwork: { front: { path, file_name, width_px, height_px, byte_size, fallback } | null,
           wrap:  { path, file_name, width_px, height_px, byte_size, fallback } | null }
preview_stale: bool
```

`fallback` is true only for a front served by `cover.jpg`. Zero dimensions mean
the file exists but its header could not be read.

`stale` means the associated design's digest differs from the digest recorded
in the book. `preview_stale` is the same comparison applied to the stored front
preview. `export_state` gains `design_changed` for a wrap whose snapshot was
made with another digest. The view fields `template_sha256` become
`design_sha256`.

## Freshness

The design digest is a freshness token, not a lock. Editing a design is
intended to reach every book that names it; the books that have not re-rendered
say so.

- `CoverDesignRef { name, sha256 }` records the design used for the current
  front preview/adoption.
- Each wrap snapshot records the design digest beside its settings and page
  count; the per-profile freshness rules already compare snapshots.
- Each wrap snapshot also records `front_artwork_sha256` and
  `wrap_artwork_sha256`; the preview record carries the front digest. Editing a
  picture stales the preview and both wraps.
- A changed digest makes the ebook preview and both profile wraps stale; a
  re-render refreshes them.
- A render stages the design once and hashes the staged bytes; the renderer
  reads that same staged copy. The digest is never taken from an earlier read
  of the original path, so an edit in flight cannot pair one version's digest
  with another version's pixels.
- Missing, invalid, and changed stay distinct: absence is `missing_design`,
  a broken or unbound design is `invalid_design`, and only a digest difference
  is freshness.

## Library lifecycle

- **Create from starter** copies the bundled starter into `designs/`.
- **Import** validates a DesignCraft file through the workflow and writes it
  into `designs/`; the lifecycle manager stays renderer-free.
- **Duplicate** copies a design under a new name; variants are made here, never
  per book.
- **Reset to Default** replaces a design's bytes with the bundled starter under
  the same name, after confirmation. It is an edit, so it is allowed while books
  use the design; their next preview or export sees the new digest and the changed
  design. Missing designs report `missing_design`, and a symlinked design is never
  written through.
- **Rename** and **delete** are refused while any book in the workspace names
  the design.
- **Open** hands the file to DesignCraft; opening is not an edit. **Reset to
  Default** is the only in-app in-place edit and goes through the lifecycle
  manager. Writes are atomic (temp file, then rename); renders stage a copy, so
  an edit in flight cannot produce a half-written render input.
- A book naming a missing design fails loudly with a repair action; it never
  falls back to the starter or to another design.

The lifecycle manager owns policy only and has no DesignCraft dependency: the
starter is known-good and a duplicate is a copy. Association validates through
the workflow, which owns inspection; the lifecycle manager never imports the
adapter.

Usage is a separate discovery, not part of design storage: a
`workspace_walk`-based provider reports which books name a design, and the
lifecycle manager composes the guard from it. Design storage keeps names,
files, digests, and atomic writes, and knows nothing about book configs.

## UI

A **Cover designs** tab sits between the main book list and Translations. It
lists the workspace designs with a thumbnail, usage count, and a per-design
actions menu containing the lifecycle actions above (open, duplicate, rename,
reset, delete).

The view is built in `iriebook-ui-common/src/cover_designs_panel.rs`, beside
`cover_panel.rs`; the Tauri commands stay thin. Thumbnails belong to
`managers/cover_design_thumbnails.rs`: a small manager that depends on the
library resource, the adapter's thumbnail capability, and the workspace cache.
It is not part of the lifecycle manager, which must stay free of the renderer.
The cache is `<workspace>/.iriebook/design-thumbnails/<name>-<digest>.png`,
keyed by the design digest, generated and gitignored. `workspace_walk` already
skips `.iriebook`, so the cache never looks like a book.

The per-book Cover panel keeps choosing the design and the output: EPUB front
by default, Draft2Digital or Bookbite for print setup and wrap export. It
offers the library's names and a stale marker when the design changed since the
preview or export. The generated front preview opens in the same zoom/pan
viewer as the book cover.

Selecting a print profile starts from industry values: the profile supplies the
trim, printer label, and its own bleed (Draft2Digital 3.175 mm, Bookbite 3 mm);
fold safety is 2.5 mm and minimum spine lettering is 6 mm. Bookbite's spine
starts at a 0.1334 mm leaf caliper with a 1 mm allowance, fitted to the
publisher's 343-page (23.9 mm) and 447-page (30.8 mm) cover PDFs;
Draft2Digital keeps 0.1/0.5 until its own sample exists. The fold safety is deliberately small
because the starter's spine frames already carry their own margins and a fixed
5 mm guard made narrow spines fail. Paper, cover stock, and finish are
provenance-only strings; they do not affect the wrap, so the form no longer
asks for them. Every field the form asks for stays editable. The page count is read from the
profile's generated PDF under `yard/<profile>/` when it exists, using a
best-effort `lopdf` read; the detected count wins in the form until the operator
saves a new setup.

Previews and design thumbnails live under `.iriebook`. The asset protocol scope
must set `requireLiteralLeadingDot: false`: Tauri defaults it to true on Unix,
which makes `**` refuse every dot-directory and leaves the webview with a
broken-image placeholder. A config test pins the object-form scope and the
`["**"]` allow list.

## Volatility placement

| Volatility | Layer | Component | Reason for change |
| --- | --- | --- | --- |
| High | Client | `CoverDesignsTab.tsx`, `CoverPanel.tsx`, `CoverVariablesSection.tsx`, `hooks/useCoverVariables.ts`, thin Tauri commands | layout, wording, panel flows |
| Medium | Manager | `managers/cover_design_library.rs` (new) | library lifecycle rules and guards; no renderer |
| Low | Manager | `managers/cover_design_thumbnails.rs` (new) | thumbnail policy and workspace cache; renderer only here |
| Medium | Manager | `managers/cover_workflow.rs` | which design and pictures an output uses; association |
| Medium | Resource Access | `resource_access/designcraft.rs` | DesignCraft CLI/format changes, placeholder facts, merge rows |
| Low | Resource Access | `resource_access/design_library.rs` (new) | workspace folder layout, naming, atomic writes, digests; no book schema |
| Low | Resource Access | `resource_access/cover_design_usage.rs` (new) | which books name a design; uses `workspace_walk` and `cover_store` |
| Low | Resource Access | `resource_access/cover_fields.rs` (new) | `cover.yaml` read/write, validation boundary, atomic replacement; no merge policy |
| Low | Resource Access | `resource_access/cover_store.rs` | book config, artifacts, commit recovery |
| Very low | Engine | `engines/print_cover.rs` | print geometry, spine safety, crop targets, slot placement |
| Very low | Utility | `utilities/cover_template.rs` | neutral roles, reserved fields, placeholder and slot facts |
| Low | Utility | `utilities/cover_storage.rs` | config schema and snapshots |
| Low | Utility | `utilities/cover_field_config.rs` | standard cover bindings, sparse `cover.yaml` schema, defaults, reserved names |
| Low | Utility | `utilities/cover_metadata.rs` | metadata-to-merge mapping and effective cover fields |

Dependency direction is unchanged: UI adapters → ui-common → managers → engine
and resource access → utilities. DesignCraft remains behind the existing
inspector/renderer traits. The lifecycle manager depends on design storage, the
usage provider, and the bundled starter; the thumbnail manager depends on design
storage, the adapter's thumbnail capability, and the workspace cache; association
and rendering live in the workflow manager, which depends on design staging, the
adapter, and the engine. No manager reads another manager's storage.

The workspace root is a resource-access input, not a derived property: the
client passes it explicitly, so no core type consults a client's selection.

## Retired

- Book-local template creation, import, copy, and refresh.
- Template hash as a refusal (`verified_template`); the digest becomes a
  freshness token. No code path treats a digest mismatch as an error.
- Template path resolution under the book root. `template.designcraft` is never
  read; a test keeps a stale file beside a book and renders the associated
  design.
- The starter's fixed front picture, replaced by the `FrontArtwork` slot.

`cover.yaml`, the merge fields, the two PDF profiles, EPUB-first ordering, and
the per-profile wrap freshness all stay as they are.

## Non-goals

- Version pinning or per-book design snapshots.
- Per-book design forks or overlays.
- A machine-wide design store.
- Carrying forward the book-local template.

## Test seam (ui-common)

The acceptance suite drives these functions directly; the Tauri commands only
forward to them.

```rust
// iriebook/src/managers/cover_workflow.rs
impl CoverWorkflow {
    pub fn new(
        inspector: Arc<dyn DesignCraftInspector>,
        preflight: Arc<dyn DesignCraftPreflightAccess>,
        front: Arc<dyn DesignCraftFrontRenderer>,
        wrap: Arc<dyn DesignCraftWrapRenderer>,
        interior_facts: Arc<dyn InteriorFactsSource>,
        workspace: PathBuf,
    ) -> Self;
}

// iriebook-ui-common/src/cover_panel.rs
pub fn panel_state(book_path: &Path, workspace: &Path)
    -> Result<CoverPanelState, CoverPanelFailure>;
pub fn profile_panel_state(book_path: &Path, workspace: &Path, profile: PdfPageProfile)
    -> Result<CoverPanelState, CoverPanelFailure>;
pub fn associate_design(workflow: &CoverWorkflow, book_path: &Path, name: &str)
    -> Result<CoverPanelState, CoverPanelFailure>;
pub fn save_setup(book_path: &Path, workspace: &Path, input: &CoverSetupInput)
    -> Result<CoverPanelState, CoverPanelFailure>;
pub fn save_profile_setup(
    book_path: &Path, workspace: &Path, profile: PdfPageProfile, input: &CoverSetupInput,
) -> Result<CoverPanelState, CoverPanelFailure>;
pub fn preview_front(workflow: &CoverWorkflow, book_path: &Path)
    -> Result<CoverPreviewView, CoverPanelFailure>;
pub fn adopt_approved_front(
    workflow: &CoverWorkflow, book_ui_manager: &Arc<Mutex<BookUIManager>>,
    book_path: &Path, workspace: &Path, content_sha256: &str,
) -> Result<CoverPanelState, CoverPanelFailure>;
pub fn adopt_front(
    workflow: &CoverWorkflow, book_ui_manager: &Arc<Mutex<BookUIManager>>,
    book_path: &Path, workspace: &Path, preview_path: &Path,
) -> Result<CoverPanelState, CoverPanelFailure>;
pub fn preview_wrap(workflow: &CoverWorkflow, book_path: &Path, page_count: u32)
    -> Result<CoverWrapPreviewView, CoverPanelFailure>;
pub fn preview_wrap_for(
    workflow: &CoverWorkflow, book_path: &Path, page_count: u32, profile: Option<PdfPageProfile>,
) -> Result<CoverWrapPreviewView, CoverPanelFailure>;
pub fn export_wrap(workflow: &CoverWorkflow, book_path: &Path, page_count: u32)
    -> Result<CoverPanelState, CoverPanelFailure>;
pub fn export_profile_wrap(
    workflow: &CoverWorkflow, book_path: &Path, profile: PdfPageProfile, page_count: u32,
) -> Result<CoverPanelState, CoverPanelFailure>;

// iriebook-ui-common/src/cover_designs_panel.rs
pub struct CoverDesignRow {
    pub name: String,
    pub sha256: String,
    pub thumbnail_path: Option<String>,
    pub used_by: Vec<String>,
    pub problem: Option<String>,
}
pub struct CoverDesignsState { pub designs: Vec<CoverDesignRow> }

pub fn designs_state(workspace: &Path)
    -> Result<CoverDesignsState, CoverPanelFailure>;
pub fn create_design(workspace: &Path, name: &str)
    -> Result<CoverDesignsState, CoverPanelFailure>;
pub fn duplicate_design(workspace: &Path, from: &str, to: &str)
    -> Result<CoverDesignsState, CoverPanelFailure>;
pub fn rename_design(workspace: &Path, from: &str, to: &str)
    -> Result<CoverDesignsState, CoverPanelFailure>;
pub fn delete_design(workspace: &Path, name: &str)
    -> Result<CoverDesignsState, CoverPanelFailure>;
pub fn open_design_path(workspace: &Path, name: &str)
    -> Result<PathBuf, CoverPanelFailure>;
```

Panel types:

```rust
pub struct CoverDesignView {
    pub name: String,
    /// Digest recorded when the front preview or adoption was made; empty
    /// when none was.
    pub sha256: String,
    /// Digest of the design file now; empty when the file is missing.
    pub current_sha256: String,
    pub stale: bool,
    pub present: bool,
    pub problem: Option<String>,
}

pub struct CoverPanelState {
    pub design: Option<CoverDesignView>,
    pub setup: Option<CoverSetupView>,
    pub export_state: String,
    pub last_export: Option<CoverLastExportView>,
    pub effective_cover: EffectiveEbookCover,
    pub effective_cover_path: Option<String>,
    pub preview_path: Option<String>,
    pub preview_revision: Option<String>,
    pub preview_stale: bool,
}
```

`CoverPreviewView` and `CoverLastExportView` rename `template_sha256` to
`design_sha256`. `CoverSetupInput.template_source` is removed. The
`create_template`, `refresh_template`, and `import_template` functions are
removed; `can_create_starter` leaves the panel state.

PDF profiles carry no artwork. The projection exposes only the effective
book-root cover; legacy per-profile `cover.jpg` / `printcover.jpg` files are
inert and are not represented in `CoverPanelState`.

## Merge wire for image slots

A rendered merge reports every unresolved picture as
`missing_images: [{ field, path, record }]`. The workflow treats an entry with
an empty `path` as the intentional blank and fails only on a non-empty path.
The merge warning that accompanies the blank is informational; acceptance must
not require an empty `warnings` list when a slot is intentionally blank.

`CoverDesignRow.used_by` lists workspace-relative book folders. Thumbnail
failure is per-row (`problem`), not a state failure.

## Coverage

- Core: library naming and atomicity, staged digest equals the rendered bytes,
  config and snapshot schema, placeholder facts, slot placement, the usage
  provider over `workspace_walk`, and a stale `template.designcraft` that is
  never read.
- ui-common seam with real `designcraft-cli`: both slots substitute; a blank
  slot stays blank; a missing picture is refused; editing a design stales
  preview and wraps; a design without slots is refused at association.
- React widget: the tab lists designs, guards actions, and resets a design
  through its actions menu after confirmation; the Cover panel chooses a design
  and shows staleness.

Reset-to-default acceptance at `6f9ca9a` (comment-only follow-up `1467255`,
test commit `130a685`): the actions menu and confirmation call one command;
the reset file is byte-for-byte the bundled starter with its digest; the
digest-keyed thumbnail refreshes; an in-use reset keeps the book association
and stales the panel preview; missing and symlinked designs are refused. The
decomposition reviewer closed its one boundary-doc finding in `1467255` and
approved the net `6f9ca9a..1467255` unconditionally: storage replaces bytes, the
lifecycle manager owns the starter policy, and the panel re-projects, with no
renderer or dependency-direction change. This is scoped acceptance and a scoped
decomposition approval, not a milestone seal; the milestone seal remains
`4db873c`.
