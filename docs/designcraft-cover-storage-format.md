# DesignCraft cover storage format

Status: version 1 draft, design-review candidate. This is the book-local data
contract, not the renderer contract.

## Location

The selected book or translation edition owns its cover state under:

```
<book>/.iriebook/cover/
```

The path is always relative to the book root. The format never stores an absolute
path, the DesignCraft executable path, or a temporary merge CSV.

## Files

| Path | Tracked | Purpose |
|---|---|---|
| `.iriebook/cover/config.json` | yes | Versioned settings, template identity, last-export snapshot |
| `.iriebook/cover/template.designcraft` | yes | Book-local template copy |
| `.iriebook/cover/exports/wrap.pdf` | generated | Last good paperback wrap export |
| `.iriebook/cover/previews/` | generated | Ephemeral PNG previews; may be deleted at any time |
| `.iriebook/cover/.write.lock` | no | Writer lock for durable cover writes |

Generated exports and previews are book-local artifacts. They are not the ebook
cover and are not written to `cover.jpg` or the PDF profile's `printcover.jpg`.
The last-export record remains meaningful if a generated file is later removed:
the missing file makes the export stale rather than silently current.

## `config.json` version 1

```json
{
  "format": "iriebook-designcraft-cover",
  "version": 1,
  "template": {
    "path": ".iriebook/cover/template.designcraft",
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
  "last_export": {
    "path": ".iriebook/cover/exports/wrap.pdf",
    "exported_at": "2026-12-01T12:00:00Z",
    "pdf_standard": "pdf_x_4",
    "geometry_version": 1,
    "render_contract_version": 1,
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
        "blurb": ""
      }
    }
  }
}
```

`last_export` is `null` before the first successful export. Optional metadata is
stored as an explicit empty string, matching the render contract. Printer,
interior paper, cover stock, and finish are recorded setup labels, not geometry
inputs or invented presets.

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
  absolute path is refused. Canonicalise the book root and template path before
  reading; a symlink that resolves outside the canonical book root is refused.
- Writes are atomic: write a temporary sibling, then rename. A failed write never
  replaces a valid config or export.
- A successful wrap export replaces the last good export only after PDF
  validation. A failed render or validation leaves the previous export and its
  snapshot intact.
- The snapshot compares binding, PDF standard, geometry version, render-contract
  version, printer/interior/cover labels, trim, bleed, fold safety, spine source,
  template hash, and merged metadata. A change in any compared field makes the
  export out of date.
- The config never stores the DesignCraft executable path. That is app
  configuration, not book data.
- The config never stores merge CSVs or preview PNG paths. Previews are
  regenerable.
- `PrintCoverProfile` is deprecated with no milestone role and is removed in a
  separate cleanup; it never becomes a second print-cover source here.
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
- `.iriebook/cover/exports/wrap.pdf` is a separate paperback wrap artifact.
- `PrintCoverProfile` is deprecated and has no role in this format.

## Not yet specified here

- A PDF interior reader behind the interior-facts port.
- Multi-book batch export.
- Printer presets. Printer dimensions are data in this config; the engine invents
  none.
