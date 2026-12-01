# DesignCraft covers

## First milestone: one book, two outputs

An optional DesignCraft template belongs to the selected book or translation edition.
Existing ebook cover images and existing PDF profile artwork continue to work in books
with or without a template.

- **Ebook:** preview just the front, cropped to trim. This requires only a template
  and that edition's metadata. **Use as ebook cover** explicitly adopts the preview
  through the existing cover replacement workflow. Losing a render or declining
  adoption must leave the existing cover intact. Respect the existing metadata and
  PDF-profile cover precedence: make the effective ebook cover clear and don't claim
  a root cover replacement changed a profile override. Print-only overset or
  spine safety must not block an otherwise valid ebook front.
- **Paperback:** select a print setup, preview the wrap, and explicitly export one
  front–spine–back PDF. Generating the wrap never changes the ebook cover. Its trim
  size must agree with the interior; use the final interior page count, including
  blank pages. The first UI can take the page count explicitly from the final PDF.
  Show the inputs used for the last export and mark the export out of date when
  relevant saved inputs change. Do not promise to detect changes to an untracked
  interior PDF.

## Template contract

Start with one non-facing wrap page, laid out back–spine–front. Its ordered fold
guides define the baseline panel boundaries. Give movable objects explicit names
or top-level groups: back (stationary), front (moves by the spine-width delta), spine
(moves by half that delta), and full-bleed background (resizes to the new bleed
bounds). Any later artwork needs a declared anchoring or fitting rule; changing
page dimensions must not stretch arbitrary front or back artwork. The first
contract supports a fixed front/back trim size; a different trim size calls for
a template designed for it.

Use native data-merge fields `Title`, `Series`, `Volume`, `Author`, and `Blurb`.
Bind the same title/author fields on the front and spine. Template-owned paragraph
styles, type, composition, and artwork remain editable. Missing optional fields
merge as empty; title and author are taken from the selected edition. A missing
or unreadable template, required metadata, or DesignCraft executable should produce
an actionable error, leaving saved outputs alone. Use a staged copy and pass merge
data directly; rendering must never modify the master. Templates should embed
their artwork or carry their required linked assets. Do not store a temporary
merge CSV or machine-specific renderer path as book data.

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

Print rendering has two independent checks: DesignCraft reports overset text
and resource/font problems; IrieBook checks that the template's spine frames stay
inside the calculated safe area. A wrap that fails either check cannot be
exported as finished. Keep the last good export on failure. Use the proofed
PDF/X-4 path for this milestone and report validation failures. Don't imply every
printer accepts PDF/X-4.

## Reasons for change

| What changes | Owner |
|---|---|
| Stock/caliper calculations, fold and safe-area geometry | Pure print-cover engine |
| DesignCraft CLI protocol, document inspection, merge, transforms, render, PDF validation | DesignCraft resource adapter behind an injected port |
| Book-local configuration and durable writes; existing cover replacement | File resource access |
| Loading edition data, coordinating validation and staging, preview, adoption and export | Cover workflow manager |
| Desktop state and commands | UI-common view adapters, thin Tauri commands and React Cover panel |

PDF interior profile configuration and the ebook publication manager do not need
to know how DesignCraft renders a wrap. Use the existing cover path for adoption
and keep print wrap export separate.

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
- First implementation slice landed in `499ee67`: pure paperback geometry and the
  injected DesignCraft inspection/resource checks, with 15 geometry tests and 12
  adapter tests. See `../devlogs/2026-12-01-designcraft-covers-first-slice.md`.
  The exploratory proof template still needs contract-compliant named regions
  before merge/transform/render work.
- Ebook front render slice landed in `e274e7a`: staged self-contained copy,
  `data.source.remove` to drop the authoring CSV link, `file.saveACopy` with
  `embedLinks`, inline merge rows with explicit empty optional keys, native
  bleed-inclusive PNG export, and the pure front-trim crop rectangle. A real CLI
  run produced 1836 × 1332 px and the expected 954,18 864 × 1296 front crop.
  See `../devlogs/2026-12-01-designcraft-covers-front-render.md`.
- Outstanding before integrated acceptance: define and exercise durable
  template/settings storage, front preview and explicit adoption alongside
  legacy covers, export failure preservation, and export freshness.
- Decomposition seal: pending, no integrated revision assigned.
- E2E/acceptance seal: pending, no integrated revision assigned. Independent
  acceptance should inspect disk state (unchanged legacy cover until adoption,
  reopen of saved setup, and PDF output independent of cover replacement).
