# Workspace cover designs

Status: proposed, awaiting decomposition review. Supersedes the book-local
template flow in `designcraft-covers.md`; no production change is in place yet.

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
| Book | `cover.jpg` (front artwork), `cover-wrap.jpg` (full artwork), metadata, `cover.yaml` |
| Book | `.iriebook/covers/config.json` (design name, print setup, snapshots) |
| Book | rendered artifacts (`cover.jpg` adoption, profile `wrap.pdf` files) |

No migration tooling: the book-local template feature has not shipped. Existing
development workbooks keep their files but nothing reads them.

## Workspace layout

```
<workspace>/
├── designs/
│   ├── irie-canonical.designcraft
│   └── irie-noir.designcraft
├── book-a/
│   ├── cover.jpg
│   ├── cover-wrap.jpg
│   └── .iriebook/covers/config.json
└── book-b/…
```

A lone book opened on its own has `designs/` beside it; the workspace is that
book's folder.

The design name is the file stem. Names are unique in the workspace; the
library refuses to create or rename onto an existing name.

## Template contract

Two reserved image merge fields, beside the existing text fields:

- `FrontArtwork` — bound to a frame inside the front panel.
- `WrapArtwork` — bound to a frame covering the whole page box.

Both names are reserved in `cover.yaml` like the metadata fields, so a book
cannot supply a picture path through `extras`.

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
archive, keeps entries whose `role` is `image` and whose `anchor.kind` is
`item`, and requires one entry for each field. `data.fields` cannot be used: it
returns nothing when no data source is attached. `id` and `sourceId` are not
part of the contract.

Authoring needs a data source to declare the fields; the placeholder then
survives `data.source.remove` and a save, so a design carries no CSV dependency.

## Rendering

- `FrontArtwork` receives an absolute path to `cover.jpg` when it exists.
- `WrapArtwork` receives an absolute path to `cover-wrap.jpg` when it exists.
- Both keys are always sent; an absent picture is the empty string, which
  blanks the slot. An omitted key is not equivalent: DesignCraft leaves the
  design-time placeholder in place, and unknown keys are ignored silently.
- No precedence rules between the two pictures: what the book has is what shows.
  A front covers the front panel; a full picture shows through behind it.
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
| `missing_artwork` | neither `cover.jpg` nor `cover-wrap.jpg` exists; refused before DesignCraft runs |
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
preview_stale: bool
```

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
- A changed digest makes the ebook preview and both profile wraps stale; a
  re-render refreshes them.

## Library lifecycle

- **Create from starter** copies the bundled starter into `designs/`.
- **Duplicate** copies a design under a new name; variants are made here, never
  per book.
- **Rename** and **delete** are refused while any book in the workspace names
  the design. Usage is found by scanning the workspace's books.
- **Open** hands the file to DesignCraft. The library never edits a design.
- Writes are atomic (temp file, then rename); renders stage a copy, so an edit
  in flight cannot produce a half-written render input.
- A book naming a missing design fails loudly with a repair action; it never
  falls back to the starter or to another design.

## UI

A **Cover designs** tab sits between the main book list and Translations. It
lists the workspace designs with a thumbnail, usage count, and the lifecycle
actions above.

The per-book Cover panel keeps choosing the design and the output: EPUB front
by default, Draft2Digital or Bookbite for print setup and wrap export. It
offers the library's names and a stale marker when the design changed since the
preview or export.

## Volatility placement

| Volatility | Layer | Component | Reason for change |
| --- | --- | --- | --- |
| High | Client | `CoverDesignsTab.tsx`, `CoverPanel.tsx`, thin Tauri commands | layout, wording, panel flows |
| Medium | Manager | `managers/cover_design_library.rs` (new) | library lifecycle rules and guards |
| Medium | Manager | `managers/cover_workflow.rs` | which design and pictures an output uses |
| Medium | Resource Access | `resource_access/designcraft.rs` | DesignCraft CLI/format changes, slot facts, merge rows |
| Low | Resource Access | `resource_access/design_library.rs` (new) | workspace folder layout, naming, atomic writes, digests, usage scan |
| Low | Resource Access | `resource_access/cover_store.rs` | book config, artifacts, commit recovery |
| Very low | Engine | `engines/print_cover.rs` | print geometry, spine safety, crop targets |
| Very low | Utility | `utilities/cover_template.rs` | neutral roles, reserved fields, slot facts |
| Low | Utility | `utilities/cover_storage.rs` | config schema and snapshots |
| Low | Utility | `utilities/cover_metadata.rs` | merge-field vocabulary |

Dependency direction is unchanged: UI adapters → ui-common → managers → engine
and resource access → utilities. DesignCraft remains behind the existing
inspector/renderer traits. The library manager depends on the library resource,
the template validator, and the bundled starter; the workflow manager depends on
design resolution, the adapter, and the engine. No manager reads another
manager's storage.

## Retired

- Book-local template creation, import, copy, and refresh.
- Template hash as a refusal (`verified_template`); the digest becomes a
  freshness token.
- Template path resolution under the book root.
- The starter's fixed front picture, replaced by the `FrontArtwork` slot.

`cover.yaml`, the merge fields, the two PDF profiles, EPUB-first ordering, and
the per-profile wrap freshness all stay as they are.

## Non-goals

- Version pinning or per-book design snapshots.
- Per-book design forks or overlays.
- A machine-wide design store.
- Carrying forward the book-local template.

## Test seams

- Core: library naming/atomicity/usage, config and snapshot schema, slot facts.
- ui-common seam with real `designcraft-cli`: both slots substitute; a blank
  slot stays blank; a missing picture is refused; editing a design stales
  preview and wraps; a design without slots is refused at association.
- React widget: the tab lists designs and guards actions; the Cover panel
  chooses a design and shows staleness.
