# DesignCraft cover storage format

Status: version 1 draft, design-review candidate. This is the book-local data
contract, not the renderer contract.

> **Superseded in part (2026-12-02).** The book-local template copy is retired
> before release. The design now lives in `<workspace>/designs/` and `config.json`
> records `{ design: name, sha256 }`, where the digest is a freshness token. See
> `cover-design-library.md`. The export, preview, lock, and snapshot rules below
> still apply; the template rows and paths do not.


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
| `.iriebook/covers/config.json` | yes | Versioned settings, template identity, last-export snapshot |
| `.iriebook/covers/template.designcraft` | yes | Book-local copy of the bundled starter; imported templates use a separate registered filename |
| `.iriebook/covers/exports/<profile>/wrap.pdf` | generated | Last good paperback wrap for the selected PDF profile |
| `.iriebook/covers/exports/wrap.pdf` | generated | Legacy unscoped wrap; remains accessible |
| `.iriebook/covers/previews/` | generated | Ephemeral PNG previews; may be deleted at any time |
| `.iriebook/covers/stages/` | generated | Book-local transient stages, if an implementation uses them; ignored |
| `.iriebook/covers/.write.lock` | no | Writer lock owned by `cover_store` for config/template writes |
| `.iriebook/covers/.gitignore` | yes | Local ignore rules for generated artifacts and lock/temporary files |

Generated exports, previews, and stages are book-local transient artifacts. They
are not the ebook cover and are not written to `cover.jpg` or the PDF profile's
`printcover.jpg`. The config and template copy are the portable, versioned pair.
`cover_store` acquires `.write.lock` for config/template writes and writes the
local `.gitignore` on the first cover-folder use, covering `exports/`,
`previews/`, `stages/`, the lock, and temporary files. A second cooperating
writer is refused with a retry-later error rather than waiting. The lock and
ignore mechanics are a shared resource-access primitive also used by
translation storage; covers supply only their own transient rules, so no
translation-specific rules leak into cover state.
Current front rendering stages in the operating-system temp directory, never in
book data; any future book-local staging must use `stages/` and remain ignored.
The last-export record remains meaningful if a generated file is later removed:
the missing file makes the export stale rather than silently current. Output
standard and geometry/render-contract versions live only inside the snapshot;
older version-1 files that repeated them on the last-export record still parse.

The optional `pdf_profiles` map uses the existing profile IDs `draft_2_digital`
and `bookbite`. Each entry has its own `print_setup`, `interior_page_count`,
and `last_export`, using the corresponding shapes below. The profile supplies
the trim. An absent entry means its print setup has not been saved. The
top-level print fields remain for compatibility with unscoped exports; they
are not used by the EPUB crop or by either profile. All outputs share the
single top-level template reference.

## `config.json` version 1

```json
{
  "format": "iriebook-designcraft-cover",
  "version": 1,
  "template": {
    "path": ".iriebook/covers/template.designcraft",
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
    "spine": { "kind": "given", "width_mm": 12.7 }
  },
  "interior_page_count": 320,
  "last_export": {
    "path": ".iriebook/covers/exports/wrap.pdf",
    "exported_at": "2026-12-01T12:00:00Z",
    "snapshot": {
      "page_count": 320,
      "binding": "perfect_bound",
      "pdf_standard": "pdf_x_4",
      "geometry_version": 1,
      "render_contract_version": 1,
      "printer": "the printer named by the operator; a label, not a preset",
      "interior_paper": "paper stock label",
      "cover_stock": "cover stock label",
      "cover_finish": "finish label",
      "trim_mm": { "width": 152.4, "height": 228.6 },
      "bleed_mm": { "top": 3.175, "right": 3.175, "bottom": 3.175, "left": 3.175 },
      "fold_safety_mm": 3.0,
      "minimum_spine_lettering_mm": 6.35,
      "spine": { "kind": "given", "width_mm": 12.7 },
      "template_sha256": "64 lowercase hex characters",
      "metadata": {
        "title": "…",
        "series": "",
        "volume": "",
        "author": "…",
        "blurb": "",
        "extras": { "VolumeDisplay": "CARTEA I" }
      }
    }
  }
}
```

`last_export` is `null` before the first successful export. Optional metadata is
stored as an explicit empty string, matching the render contract. `extras` is a
serde-defaulted map of scalar `cover.yaml` fields; older version-1 snapshots
without it parse as empty. It participates in snapshot equality, so changing
`cover.yaml` or the blurb marks an existing export out of date. Printer,
interior paper, cover stock, and finish are free-form operator labels. They may
be omitted from a hand-written config (serde default empty) or present as empty
strings until a preset catalog exists; they are recorded and snapshot-compared
but never passed into geometry. Geometry consumes only the typed numeric rules
(binding, trim, bleed, fold safety, spine source, page count).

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
  refusal; this draft never guesses.
- Template identity is the SHA-256 of the book-local template copy, not its path.
- `template.path` must remain inside the book root. Loading a template from an
  absolute path is refused. The template copy must be a regular file, not a
  symlink; canonicalise the book root and template path before reading, and
  refuse any symlink or resolved path outside the canonical book root.
- Config/template writes hold the book-local writer lock. A second cooperating
  writer is refused immediately. Generated artifacts remain transient and are
  not serialized by this lock.
- Writes are atomic: write a temporary sibling, sync it, rename, and sync the
  parent folder on Unix. A failed write never replaces a valid config or export.
- A successful wrap export replaces the last good export only after PDF
  validation and an expected-config check under the writer lock. If the config
  changed while the render was running, the export is refused before publication
  with `export_conflict`. A failed render, validation, or config write leaves the
  previous export and its snapshot intact.
- Publication writes `.iriebook/covers/exports/.wrap.pending` before replacing
  the PDF and removes it after the snapshot is written. If a process dies in that
  window, the next commit restores the previous PDF (or removes a first-export
  orphan) before proceeding. This is a recovery guarantee, not two-file
  crash-atomicity: between the PDF rename and the snapshot write, a crash can
  leave the new PDF with the old snapshot until the next commit reconciles from
  `.wrap.pending`. A publish/sync failure with no previous PDF — including the
  staged-file and parent syncs inside publication — is rolled back by the checked
  rollback helper, so no orphan is left. The trailing best-effort parent sync
  after the snapshot write is outside that rollback promise. `exports/wrap.pdf` is
  generated and not portable; after a clone or deletion, the config snapshot
  remains and freshness reports `missing`.
- Generated exports, previews, stages, the writer lock, and temporary siblings
  are ignored through the local `.gitignore`. The portable data is the versioned
  config plus the book-local template copy.
- `interior_page_count` persists the operator's final count for direct spine
  sources too, so changing it alone makes the previous export out of date. It is
  optional in version 1: older configs parse as `null` and fall back to the last
  export's snapshot count.
- The snapshot compares the entire typed print setup, PDF standard,
  geometry/render-contract versions, template hash, and merged metadata. The setup
  is flattened into the version-1 JSON shape, so adding a setup field participates
  structurally in freshness without a schema change. Freshness is derived
  snapshot equality, not a hand-written field list. A label change is
  intentionally out of date even when the numeric geometry is unchanged: it
  identifies a different physical product.
- The config never stores the DesignCraft executable path. That is app
  configuration, not book data.
- The config never stores merge CSVs or preview PNG paths. Previews are
  regenerable.
- `PrintCoverProfile` is deprecated and scheduled for removal in a dedicated
  cleanup; it has no milestone role and never becomes a second print-cover
  source here.
- Generating a wrap never changes the effective ebook cover or
  `printcover.jpg`.
- The effective ebook cover remains the observed book-root `cover.jpg`.
  Per-profile `cover.jpg` / `printcover.jpg` artwork is labelled separately as
  legacy PDF-profile artwork. No new override policy is introduced.

## Freshness

Freshness is computed, not stored as a boolean. A pure policy compares the current
typed inputs with `last_export.snapshot`:

- missing export file → `missing`;
- different template hash, page count, binding, PDF standard, geometry version,
  render-contract version, printer/interior/cover labels, trim, bleed, fold
  safety, spine source, or merged metadata → `out_of_date`;
- no export or no valid snapshot → `never_exported`;
- all fields equal and the file present → `current`.

The UI displays the computed enum. It does not compare individual fields.

## Relationship to existing cover files

- `cover.jpg` at the book root remains the ebook cover.
- A PDF profile's `cover.jpg` / `printcover.jpg` remain that profile's artwork.
- `.iriebook/covers/exports/wrap.pdf` is a separate paperback wrap artifact.
- `PrintCoverProfile` is deprecated, scheduled for removal, and has no role in
  this format.

## Not yet specified here

- A PDF interior reader behind the interior-facts port.
- Multi-book batch export.
- Printer presets. Printer dimensions are data in this config; the engine invents
  none.
