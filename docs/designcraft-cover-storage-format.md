# DesignCraft cover storage format

Status: version 2, design-review candidate. This is the book-local data
contract, not the renderer contract. The workspace design library is specified
in `cover-design-library.md`.

The book owns its pictures, metadata, and cover settings. The design itself
lives in the workspace and is referenced by name.

## Location

The selected book or translation edition owns its cover state under:

```
<book>/.iriebook/covers/
```

The path is always relative to the book root. The format never stores an absolute
path, the DesignCraft executable path, or a temporary merge CSV.

## Files

| Path | Tracked | Purpose |
|---|---|---|
| `.iriebook/covers/config.json` | yes | Versioned settings and design identity; never export receipts |
| `.iriebook/covers/exports/receipts.json` | generated | Local last-export records for wrap and printed edges; ignored |
| `.iriebook/covers/exports/<profile>/wrap.pdf` | generated | Last good paperback wrap for the selected PDF profile |
| `.iriebook/covers/exports/wrap.pdf` | generated | Legacy unscoped wrap; remains accessible |
| `.iriebook/covers/previews/` | generated | Ephemeral PNG previews; may be deleted at any time |
| `.iriebook/covers/stages/` | generated | Book-local transient stages, if an implementation uses them; ignored |
| `.iriebook/covers/.write.lock` | no | Writer lock owned by `cover_store` for config writes |
| `.iriebook/covers/.gitignore` | yes | Local ignore rules for generated artifacts and lock/temporary files |

Generated exports, previews, stages, and local export receipts are book-local
transient artifacts. They are not the ebook cover and are not written to
`cover.jpg` or any legacy PDF profile artwork. The config is the portable,
versioned book data; the design is portable through the workspace. Receipts
describe a generated artifact on this machine and live beside the ignored
exports, so they never dirty the versioned config or travel to another clone.
`cover_store` acquires `.write.lock` for config writes and writes the
local `.gitignore` on the first cover-folder use, covering `exports/`,
`previews/`, `stages/`, the lock, and temporary files. A second cooperating
writer is refused with a retry-later error rather than waiting. The lock and
ignore mechanics are a shared resource-access primitive also used by
translation storage; covers supply only their own transient rules, so no
translation-specific rules leak into cover state.
Current front rendering stages in the operating-system temp directory, never in
book data; any future book-local staging must use `stages/` and remain ignored.
The local last-export receipt remains meaningful if a generated file is later
removed: the missing file makes the export stale rather than silently current.
Output standard and geometry/render-contract versions live only inside the
snapshot; older version-1 records that repeated them on the last-export record
still parse. Older version-2 configs that stored receipts inline remain readable
and migrate to `exports/receipts.json` on the next durable config write; when
both exist, the ignored receipts file is authoritative.

The optional `pdf_profiles` map uses the existing profile IDs `draft_2_digital`
and `bookbite`. Each config entry has its own `print_setup` and
`interior_page_count`; the matching local receipt entry holds that profile's
`last_export` and `last_printed_edges`, using the corresponding shapes below.
The profile supplies the trim. An absent entry means its print setup has not been saved; the panel
shows industry defaults without writing an entry until the operator saves. The
top-level print fields remain for compatibility with unscoped exports; they
are not used by the EPUB crop or by either profile. All outputs share the
single top-level design reference.

## `config.json` version 2

```json
{
  "format": "iriebook-designcraft-cover",
  "version": 2,
  "design": {
    "name": "irie-canonical",
    "sha256": "64 lowercase hex characters"
  },
  "print_setup": {
    "binding": "perfect_bound",
    "printer": "the printer named by the operator; a label, not a preset",
    "interior_paper": "paper stock label",
    "cover_stock": "cover stock label",
    "cover_finish": "finish label",
    "trim_mm": { "width": 152.4, "height": 228.6 },
    "bleed_mm": { "top": 3.175, "right": 3.175, "bottom": 3.175, "left": 3.175 },
    "fold_safety_mm": 3.0,
    "minimum_spine_lettering_mm": 6.35,
    "spine": { "kind": "given", "width_mm": 12.7 },
    "use_front_artwork_on_wrap": false
  },
  "interior_page_count": 320
}
```

`config.json` contains no `last_export`, `last_printed_edges`, `exported_at`, or
other render receipts. Profile entries contain only `print_setup` and
`interior_page_count`.

## `exports/receipts.json`

```json
{
  "last_export": {
    "path": ".iriebook/covers/exports/wrap.pdf",
    "exported_at": "2026-12-01T12:00:00Z",
    "snapshot": {
      "page_count": 320,
      "binding": "perfect_bound",
      "pdf_standard": "pdf_x_1a",
      "geometry_version": 1,
      "render_contract_version": 2,
      "printer": "the printer named by the operator; a label, not a preset",
      "interior_paper": "paper stock label",
      "cover_stock": "cover stock label",
      "cover_finish": "finish label",
      "trim_mm": { "width": 152.4, "height": 228.6 },
      "bleed_mm": { "top": 3.175, "right": 3.175, "bottom": 3.175, "left": 3.175 },
      "fold_safety_mm": 3.0,
      "minimum_spine_lettering_mm": 6.35,
      "spine": { "kind": "given", "width_mm": 12.7 },
      "use_front_artwork_on_wrap": false,
      "design_sha256": "64 lowercase hex characters",
      "front_artwork_sha256": "64 lowercase hex characters, or empty",
      "wrap_artwork_sha256": "64 lowercase hex characters, or empty",
      "metadata": {
        "title": "…",
        "series": "",
        "volume": "CARTEA I",
        "side_volume": "I",
        "author": "…",
        "blurb": "",
        "isbn": "",
        "extras": { "Tagline": "Night" },
        "field_formatting": {
          "Title": {
            "markdown": true,
            "style": { "text_transform": "uppercase" }
          }
        }
      }
    }
  }
}
```

`last_printed_edges` has the same `path`, `exported_at`, and `snapshot` shape,
carrying a `PrintedEdgesSnapshot`. The optional `pdf_profiles` map has one entry
per profile, each with those same `last_export` and `last_printed_edges` keys.
The receipt keys are omitted until recorded. A missing `receipts.json` or
missing key means this machine has no recorded export, not a change to the
versioned book data. An unreadable or invalid receipt file is an actionable
storage error rather than a silent reset. Optional metadata is stored as an
explicit empty string, matching the render contract. `isbn` holds
the validated ISBN-13 display form, or an empty string; the serde default keeps
older snapshots parseable. `extras` is a serde-defaulted map of non-standard
`cover.yaml` values; `side_volume` and `field_formatting` are also
serde-defaulted, so older snapshots without them parse as empty. Both effective
values and formatting deviations participate in snapshot equality: changing an
override, a markdown/style toggle, the blurb, or the ISBN marks an existing
export out of date. Default field values are derived from edition metadata and
`blurb.md`, never persisted in receipts or `cover.yaml`. Printer,
interior paper, cover stock, and finish are free-form operator labels. They may
be omitted from a hand-written config (serde default empty) or present as empty
strings until a preset catalog exists; they are recorded and snapshot-compared
but never passed into geometry. Geometry consumes only the typed numeric rules
(binding, trim, bleed, fold safety, spine source, page count).

### Cover field configuration

The Cover tab writes `cover.yaml` through `resource_access::cover_fields`;
`utilities::cover_field_config` owns the sparse schema, validation, defaults,
and serialization. Standard bindings are `Title`, `Series`, `Volume`,
`SideVolume`, `Author`, and `Blurb`. Their defaults come from edition metadata
and `blurb.md`, so the file stores only overrides, custom variables, and
explicit formatting deviations. A blank standard value reverts to the default;
hiding a field is a template decision.

A file entry may be a legacy scalar value or a sparse mapping with any of
`value`, `markdown`, and `style`:

```yaml
Title:
  value: A custom cover title
  markdown: true
  style:
    text-transform: uppercase
Blurb:
  markdown: false
Tagline:
  value: |
    First line
    Second line
```

Inside `style`, `text-transform` accepts the same `none`, `uppercase`,
`lowercase`, and `capitalize` values as inline cover spans. An active transform
requires markdown, and a mapping that sets `markdown: false` beside a transform
is refused. Effective formatting is the field default plus its sparse
overrides: only `Blurb` enables markdown initially. Rendering parses every
merge field whose effective markdown is on, applies its field-level
`text-transform` to the whole value before inline span overrides, and leaves
markdown-off fields literal. The serializer omits values and flags equal to a
field's default, including for `Blurb` (markdown on by default) and the other
fields (markdown off by default). It then reparses its output before writing. Invalid names,
artwork/barcode reserved names, unknown keys or style properties, malformed
transforms, duplicates, and non-scalar values are refused before any write.
A missing file is an empty configuration; a symlink or non-regular file is
refused. Saving from the UI replaces the file and does not preserve hand-edit
comments. The Cover tab editor lists standard bindings with derived defaults
shown as watermarks followed by custom rows; its pencil popup edits multiline
values plus Markdown and Uppercase toggles. Uppercase writes the exact
`style.text-transform: uppercase` value and enables markdown; turning uppercase
off leaves markdown on, and turning markdown off falls back to literal. Saving
rewrites explicit overrides, custom rows, and formatting choices sparsely while
preserving unrelated style properties, and a blank standard row removes its
override instead of persisting the default.

### Typed spine source

One of:

```json
{ "kind": "given", "width_mm": 12.7 }
{ "kind": "per_page", "page_count": 320, "thickness_per_page_mm": 0.1, "allowance_mm": 2.0 }
{ "kind": "leaf_caliper", "page_count": 320, "leaf_caliper_mm": 0.2, "allowance_mm": 2.0 }
```

`page_count` is the final interior page count including blank pages. The format
never stores GSM or infers thickness from paper weight.

## Rules

- The config version is checked before use. An unknown version is an actionable
  refusal; this draft never guesses. A pre-release version-1 file that still
  names `template` is refused with a "choose a design again" message.
- Design identity is the name plus the SHA-256 of the file it named when the
  front was last previewed or adopted. The digest is a freshness token, never a
  lock: a changed design makes artifacts stale, it is not an error.
- The name must resolve to a regular file in `<workspace>/designs/`. The config
  never stores a path. Canonicalise the workspace designs folder and the design,
  and refuse a symlink or a resolved path outside it. An unknown name is
  `missing_design`; a design that cannot be read or lacks a slot is
  `invalid_design`.
- Config and local-receipt writes hold the book-local writer lock. Design writes
  belong to the workspace library, not to a book. Rendered previews and exported
  PDFs remain transient artifacts and are not serialized by this lock.
- Writes are atomic: write a temporary sibling, sync it, rename, and sync the
  parent folder on Unix. Config, design, and raw-picture writes share
  `resource_access::atomic_write`; book-root containment
  (`ensure_safe_under_book`) is passed as its guard. A failed write never
  replaces a valid config, design, or picture.
- A successful wrap export replaces the last good export only after PDF
  validation and an expected-state check under the writer lock. The expected
  state includes both the durable config and the local receipts; if either
  changed while the render was running, the export is refused before publication
  with `export_conflict`. A failed render, validation, or state write leaves the
  previous export, config, and receipts intact.
- Publication writes `.iriebook/covers/exports/.wrap.pending` with the committed
  combined-state digest and the previous config/receipts before replacing the
  PDF, then removes it after both state files are written. If a process dies in
  that window, the next lock acquisition restores the previous PDF (or removes a
  first-export orphan) and the previous config/receipts unless both state files
  match the committed digest, in which case the new PDF is authoritative. This
  reconciles the PDF, config, and receipts across a crash; a crash between the
  PDF rename and the state write can leave the new PDF with the old state only
  until the next lock acquisition recovers it. A publish/sync failure with no
  previous PDF — including the staged-file and parent syncs inside publication —
  is rolled back by the checked rollback helper, so no orphan is left. The
  trailing best-effort parent sync after the state write is outside that
  rollback promise. `exports/wrap.pdf` is generated and not portable; after a
  clone the local receipts are absent too, so freshness reports `never_exported`
  for that clone. Deleting an exported PDF on a machine that still has its
  receipt reports `missing`.
- Generated exports, previews, stages, local receipts, the writer lock, and
  temporary siblings are ignored through the local `.gitignore`. The portable
  book data is the versioned config; the design is portable through the
  workspace and export receipts stay with the machine that rendered them.
- `interior_page_count` persists the operator's final count for direct spine
  sources too, so changing it alone makes the previous export out of date. It is
  optional in version 1: older configs parse as `null` and fall back to the last
  export's snapshot count. When the profile's generated PDF exists under
  `yard/<profile>/`, the panel reads its page count with `lopdf` and prefers it
  over the stored value in the form. The field is read-only while that count is
  detected; export resolves it itself and returns the updated panel state with
  the effective count and detected marker, and Refresh re-reads it for display. Only a
  detected count makes the field read-only. No print-setup save is required.
  A successful export records the detected count in `interior_page_count` and
  the local snapshot. Export freshness also uses the detected count, so regenerating
  the PDF marks the previous export out of date; without a readable PDF the
  recorded count remains the fallback.
- `use_front_artwork_on_wrap` is false by default. A book with both
  `cover-art.jpg` and `cover-wrap.jpg` therefore prints the full wrap picture
  alone; setting it true also places the front picture in the front panel over
  the wrap. A book without a wrap picture still uses its front picture for that
  panel. The unused front digest is stored empty, so editing it does not stale a
  full-only export. Version 2 of `COVER_RENDER_CONTRACT_VERSION` invalidates
  exports composed before this default existed.
- The print-wrap standard is `pdf_x_1a` (PDF/X-1a, CMYK with a FOGRA39 output
intent). One neutral token owns it: `WrapPdfStandard::CURRENT` supplies the
adapter's CLI token (`x1a`) and this snapshot key (`pdf_x_1a`), and the
adapter refuses an artifact whose reported label is not PDF/X-1a:2003. A legacy
`pdf_x_4` snapshot is valid data but reports the export out of date against the
current renderer. The snapshot compares the entire typed
print setup, PDF standard,
  geometry/render-contract versions, design digest, and merged metadata. The setup
  is flattened into the version-1 JSON shape, so adding a setup field participates
  structurally in freshness without a schema change. Freshness is derived
  snapshot equality, not a hand-written field list. A label change is
  intentionally out of date even when the numeric geometry is unchanged: it
  identifies a different physical product. A design digest difference is
  reported as `design_changed` rather than a generic out-of-date.
- The config never stores the DesignCraft executable path. That is app
  configuration, not book data.
- The config never stores merge CSVs or preview PNG paths. Previews are
  regenerable. `previews/front.json` records the design, front-artwork, and
  `CoverMetadataSnapshot` SHA-256 used for the stored front; a missing metadata
  digest, as in records written before the variable editor, is treated as stale.
- `PrintCoverProfile` no longer exists; it was removed with the per-profile
  artwork cleanup. PDF profiles never become a second print-cover source.
- Generating a wrap never changes the effective ebook cover or any inert legacy
  profile artwork.
- The effective ebook cover is the book-root `cover.jpg` for both EPUB and PDF.
  Per-profile `cover.jpg` / `printcover.jpg` files may exist in older books but
  are inert: nothing reads, writes, or deletes them.

## Freshness

Freshness is computed, not stored as a boolean. A pure policy compares the current
typed inputs with the local receipt's `last_export.snapshot`:

- missing export file → `missing`;
- snapshot equal apart from the design digest → `design_changed`;
- any other difference (design digest included) → `out_of_date`;
- no local receipt or no valid snapshot → `never_exported`;
- all fields equal and the file present → `current`.

The design digest difference is reported only when everything else matches; a
settings change outranks it. The UI displays the computed enum. It does not
compare individual fields.

## Relationship to existing cover files

- `cover-art.jpg` at the book root is the raw front artwork for the EPUB and
  the front panel. The Cover tab’s **Choose…** action decodes the selected file,
  applies EXIF orientation, flattens transparency onto white, and re-encodes it
  as JPEG at quality 92, so the name always matches the bytes.
- `cover.jpg` at the book root is the effective ebook cover, and the raw front
  fallback for books without `cover-art.jpg`. Adoption writes only this file;
  choosing or removing raw artwork never touches it.
- `cover-wrap.jpg` at the book root is the full raw artwork with no spine trace.
  It is installed by the same choose action under the wrap row.
- A PDF profile's `cover.jpg` / `printcover.jpg`, when present from older books,
  are inert legacy artwork. The PDF Profile tab has no cover slots and generated
  PDFs embed the book-root `cover.jpg`.
- `.iriebook/covers/exports/wrap.pdf` is a separate paperback wrap artifact.
- `PrintCoverProfile` was removed and has no role in this format.

The bundled starter is a design source only: its bytes create a workspace
design. The descriptor that registered a matching book-local print setup
retires with the book-local template; a design's authored trim and spine are
read from the file.

## Not yet specified here

- A PDF interior reader behind the interior-facts port.
- Multi-book batch export.
- Printer presets. Printer dimensions are data in this config; the engine invents
  none.
