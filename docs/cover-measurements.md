# Cover wrap measurements export

Every successful paperback wrap export writes a plain-text measurement report
beside `wrap.pdf`:

- profile export: `.iriebook/covers/exports/<profile>/wrap-measurements.txt`
- legacy export: `.iriebook/covers/exports/wrap-measurements.txt`

The file is UTF-8 text with a trailing newline. It is generated from the same
resolved print setup, interior facts, wrap geometry, template baseline, and
design metadata used to render that `wrap.pdf`, so it cannot disagree with the
exported PDF.

## Trigger and lifecycle

- **Export wrap** publishes `wrap.pdf`, `wrap-measurements.txt`, and the export
  receipt as one durable step. If any of the three fails, the previous PDF,
  sidecar, and receipt are restored together.
- An interrupted commit recovers the PDF and sidecar together: either both stay
  on the new export or both roll back to the previous export.
- **Generate wrap** previews only. It never writes or changes the measurement
  file.
- A failed preview or export leaves any existing measurement file untouched.
- The sidecar is not a separate receipt input. Old measurements stay beside the
  previous PDF and become out of date with it when the setup changes; the next
  successful export replaces both.

## Content

### Numbered wrap schematic

The report opens with an ASCII schematic of the unfolded back-spine-front wrap,
drawn with the media box (bleed included) around the trim-wrap box. Numbered
callouts point to these values, repeated in a key immediately below the
schematic:

1. Media width with bleed
2. Bleed top, right, bottom, and left
3. Wrap page (trim) width without bleed
4. Media height with bleed
5. Wrap page height / trim height without bleed
6. Back panel width
7. Spine width
8. Front panel width
9. Back/spine fold-guide x position
10. Spine/front fold-guide x position
11. Spine safe area and fold safety

### Measurements and job facts

After the schematic the report prints:

- **Job**: title, author, series, volume, ISBN, selected PDF profile or legacy
  mode, PDF standard label and snapshot key, binding, printer, interior paper,
  cover stock, cover finish, final interior page count, design name, design
  SHA-256, front-on-wrap choice, artwork SHA-256 values, export timestamp,
  `wrap.pdf` path, and measurement-file path. Empty optional text is printed as
  `(not set)` and unused artwork hashes as `(not used)`.
- **Print setup**: trim, four bleed sides, whether bleed is uniform, fold safety,
  minimum spine lettering, and whether spine lettering is allowed.
- **Resolved spine**: the source (`Printer-given width`, `Thickness per page`,
  or `Leaf caliper`), its inputs, the formula, and the resolved spine width.
- **Template baseline**: authored trim, page size without bleed, authored spine
  width, authored fold-guide positions, and target spine delta.
- **Wrap geometry**: trim, spine, wrap page size without bleed, media size with
  bleed, fold-guide x positions, back/spine/front panel rectangles, bleed bounds,
  spine safe area, and derived MediaBox/BleedBox and TrimBox page boxes.
- **Printed edges** (only when configured): printed edges require a full wrap
  picture and all three edge pictures. The section lists page order, uniform
  bleed, and for each edge the face/trim size, page size with bleed, and derived
  MediaBox/BleedBox and TrimBox. If the edge geometry is unavailable, the report
  states the refusal instead of omitting the section silently.

Millimetre values are printed with three decimals and are accompanied by PDF
point values, also with three decimals. Rectangles print left, top, right,
bottom, width, and height.

## UI link

When the selected profile's last export exists and its measurement file is on
disk, the Cover panel shows **Open measurements** beside **Open exported wrap**.
Missing files are not linked. The link opens the text file with the platform
viewer.

## Ownership

- `iriebook::engines::cover_measurements` owns the pure report format.
- `CoverWorkflow` supplies the resolved export facts and sequences the sidecar
  publication with the wrap export.
- `cover_store` publishes and recovers `wrap.pdf` and the sidecar atomically.
- `cover_panel` and the desktop UI only expose the sidecar path and open action.
