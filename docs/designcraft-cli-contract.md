# DesignCraft CLI invocation contract

Status: implementation contract for the adapter. The desktop `/usr/bin/designcraft`
application is never invoked by IrieBook or acceptance; it opens the GUI and does
not accept `--help`. The scriptable surface is `/usr/bin/designcraft-cli`.

## Version

Require `designcraft-cli 0.22.0` or newer. The adapter reads `--version` and
refuses an older or unparseable executable with `DesignCraftUnavailable`.

The executable path is application configuration. It is never written into book
data.

## General process rules

- Every operation is a separate `designcraft-cli run` process.
- `--in <template>` opens the template by path. The adapter validates the archive
  envelope before launch.
- With multiple `--cmd` arguments, stdout contains compact JSON result lines in
  command order. Commands that emit no JSON produce no line, and a command may emit
  more than one result line (for example `file.saveACopy` and `file.exportPdf` report
  a path result and a wrote result). Commands must therefore be associated by their
  result fields, not by fixed offsets.
- Exit 0 means the command sequence succeeded. A non-zero exit, empty stdout, or
  malformed JSON is an error; stderr is surfaced in the diagnostic.
- The adapter never passes a merge CSV path. Merge rows are inline JSON.
- The master template is never saved. Rendering uses a staged copy.

## Capability: template inspection

```text
designcraft-cli run --in <template> \
  --cmd document.inspect \
  --cmd guide.list \
  --cmd data.fields \
  --cmd font.list \
  --cmd links.list
```

Expected result lines, in order:

1. `document.inspect` — `pageCount`, `settings.facingPages`,
   `settings.pageWidth`, `settings.pageHeight`, `spreads[].items[]` with
   `name`, `kind`, `bounds` (`[left, top, right, bottom]` in points), and nested
   group items where present.
2. `guide.list` — array of `{page, index, orientation, position, spread,
   selected}`. The adapter keeps vertical guides in returned order.
3. `data.fields` — array of `{name, kind, uses}`. A template with placeholders
   but no data source returns an empty array. The authoring contract is a
   schema-only embedded source (`data.source.select` with a display name and
   base64 CSV) so field names and uses remain inspectable without a linked CSV.
   `data.source.remove` preserves placeholders but clears this field view.
4. `font.list` — array of font facts including `family`, `style`, `missing`,
   `styleMissing`, `restrictedLicence`, `bitmapOnly`, `source`, `matchStatus`.
5. `links.list` — array of `{asset, name, path, storage, status, refused}`.

All measurements are points at this boundary. Neutral millimetre geometry types
live in `utilities/print_cover.rs`.

## Fixture authoring

- Native merge placeholders are the field name wrapped in double angle
  brackets: `<<Title>>`, `<<Series>>`, `<<Volume>>`, `<<SideVolume>>`,
  `<<Author>>`, and `<<Blurb>>`. `Volume` and `SideVolume` are always supplied
  with resolved values: edition metadata defaults or sparse `cover.yaml`
  overrides (the `SideVolume` default is the Romanised metadata volume, not a
  derivative of a `Volume` override). Each non-standard `cover.yaml` key is
  passed through verbatim as its own merge field.
- `FrontArtwork` and `WrapArtwork` are always present image fields. The optional
  `ISBNBarcode` image field is present only when a valid ISBN generated a tile;
  omit the key when absent. An empty image path counts as a missing image,
  while an omitted optional key leaves the frame blank.
- `frame.create` creates a text frame and story with
  `{rect, content: "text", text: "<<Title>>"}`; omit `text` for an empty frame.
- Create a background rectangle with `frame.create {rect, content: "unassigned"}`
  and rename it with `object.rename {id, name: "background"}`.
- Group front/spine/back items with `object.group {ids}` and rename the returned
  group id with `object.rename {id, name: "front"}` (or `spine`/`back`).
- `document.inspect` reports group descendants under `children`.
- Author the schema-only source with `data.source.select {name, base64}` over a
  synthetic CSV; the template must not link a filesystem CSV.

## Capability: print preflight

```text
designcraft-cli run --in <template> --cmd preflight.run
```

Expected JSON:

```json
{
  "errors": 1,
  "warnings": 0,
  "issues": [
    {"severity": "error", "kind": "overset", "message": "Overset text: 20 characters", "item": 14, "page": 0}
  ]
}
```

Preflight is a separate port. The ebook-front path does not receive it.
Warning-only `emptyText` results from intentionally empty optional frames are
non-blocking. Resource/font faults are blocking. Preflight runs on the staged
template before merge, so an `overset` finding may describe a merge placeholder;
the manager ignores preflight overset and relies on the merged render's
`story.get` / `oversetStories` check for final text. The manager must not treat
every warning as a failed export.

## Capability: ebook front render

Two processes:

### 1. Stage a self-contained copy

```text
designcraft-cli run --in <master-template> \
  --cmd data.source.remove \
  --cmd 'file.saveACopy={"path":"<staging>/staged.designcraft","embedLinks":true}'
```

- `data.source.remove` clears the authoring CSV link while preserving data-merge
  placeholders and emits no JSON.
- `file.saveACopy` writes the copy and reports its result; the adapter reads `warnings`
  from the final result line. The staged file must exist after the command. A failure
  is reported; the master is never saved.

### 2. Merge and export

```text
designcraft-cli run --in <staging>/staged.designcraft \
  --cmd 'data.merge={"rows":[{"Title":"…","Series":"","Volume":"","SideVolume":"","Author":"…","Blurb":"…","Tagline":"…"}]}' \
  --page 0 --scale <pixels-per-point> --export <output.png>
```

- Optional metadata is passed as explicit empty strings.
- `--page 0` is the first page. `--scale` is pixels per point.
- `--export` writes a bleed-inclusive PNG for the single wrap page.
- Expected merge JSON: `{records, pages, missingImages, oversetStories, warnings}`.
  Non-empty `missingImages` fails the render. Overset is reported to the manager;
  it does not fail the ebook front by itself.
- The PNG is validated by signature/IHDR and its dimensions are returned.

## Capability: paperback wrap export

The wrap uses the same staging and inline-merge contract, applies the engine's
rectangle targets through the template's named roles, and exports a CMYK
PDF/X-1a wrap. Validation calls:

```text
designcraft-cli validate-pdf <file.pdf> --standard x1a
```

The X-1a export flattens transparency at 300 ppi and converts to CMYK with a
FOGRA39 output intent. It replaces the earlier X-4 export, which kept RGB
images and did not match the publisher's CMYK artwork.

`story.get` results are matched to `document.inspect` story ids by the returned
`id`, so preceding transform output and multi-line export results do not shift
the association.
Rich-text formatting on any markdown-enabled cover field may create transient
`swatch.create` commands before `type.char`; the following `type.char.fill`
uses `$N.name` so the created swatch resolves to its actual unique name. Those
swatches exist only in the staged render and are never saved to the master
design. A `text-transform` property — inline span or field-level base style —
is applied to the merged field text before `data.merge`; it emits no DesignCraft
command. Alignment, emphasis, and per-span colour or size for markdown-enabled
fields are applied after merge with `text.select` and `type.*`; fields with
markdown disabled stay literal.

## Error mapping

| Condition | Current error surface |
|---|---|
| missing/unlaunchable executable | `DesignCraftUnavailable` |
| missing/unreadable/wrong-format template | `DesignCraftTemplate` |
| non-zero CLI exit or malformed JSON | `DesignCraftCommand` |
| empty Title/Author or missing merged artwork | `DesignCraftMerge` |
| overset / font / link / other print problem | `DesignCraftPreflight` issues |
| spine frames outside the engine safe area | `SpineFrameProblem` from the pure engine |

The cover workflow manager will project these into the distinct UI error codes
listed in the readiness contract; acceptance must assert the projected code, not
parse prose.

## Capability: printed edges export

The three cut edges are one transient document with three pages of different
sizes. No template is shipped and nothing is saved:

```text
designcraft-cli run \
  --cmd 'file.new={"width":<pt>,"height":<pt>,"pages":3,"bleed":<pt>,"intent":"print","units":"points","facingPages":false}' \
  --cmd 'layout.pageSize={"pages":[1],"width":<pt>,"height":<pt>}' \
  --cmd 'frame.create={"spread":0,"rect":[x0,y0,x1,y1],"content":"graphic"}' \
  --cmd 'file.place={"path":"<edge.jpg>"}' \
  --cmd 'object.fit={"mode":"fillProportionally","ref":4}' \
  ... repeated for pages 2 and 3 ...
  --cmd 'file.exportPdf={"path":"<printed_edges.pdf>","pages":[1,2,3],"bleed":true,"standard":"x1a"}'
```

- `layout.pageSize` gives each page its own size, so one document holds two
  `trim width × block thickness` landscape pages and one `block thickness × trim
  height` portrait page. Page orientation may differ inside one document; the
  export keeps each page's own media box.
- The frame rectangle includes the bleed outside the page. DesignCraft exports
  the media box with that bleed and insets the trim box.
- `file.place` without a frame fills the selected empty graphic frame, which is
  the one `frame.create` just made. The adapter therefore never needs a
  runtime-created id.
- `object.fit` with no ids applies to that placed picture.
- The export is validated with `validate-pdf --standard x1a` like the wrap.

The adapter reads the exported page count from the final `file.exportPdf` result;
commands that emit no JSON do not shift the result it depends on. `file.exportPdf`
may emit more than one result line (a `path` result and a `wrote` result); both
carry `pages`, and the adapter requires only that page count from the final line.
The exported PDF path is the path requested by the adapter.
