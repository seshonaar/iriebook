# DesignCraft cover starter

The book’s Cover tab offers two sources, chosen with the **Design here** /
**I already have one** toggle. **Design here** composes a cover from a
workspace design: choose a **cover design**, preview the authored front, and
adopt it. EPUB uses the design’s authored trim and does not ask for print
setup. **I already have one** is the legacy path for a finished image you
supply: it shows the current ebook cover and a **Change cover** button that
replaces `cover.jpg`. Print and design tools stay under **Design here**.

Designs live once per workspace under `<workspace>/designs/`. The **Cover
designs** tab, between Books and Translations, creates a design from the bundled
starter, imports a DesignCraft file, duplicates, renames, and deletes. Editing a
design in DesignCraft reaches every book that names it; a book never keeps its
own copy. A lone book’s workspace is its own folder, so `designs/` sits beside
the manuscript there.

The book owns only its pictures:

- `cover-art.jpg` — raw front artwork. `cover.jpg` is used when it is absent.
- `cover-wrap.jpg` — raw full artwork with no spine trace.
- `cover.jpg` — the finished ebook cover. **Use as ebook cover** writes it and
  never overwrites the raw front.

To make a paperback wrap, select **Draft2Digital** or **Bookbite** under
**Cover output**. The selected profile supplies the trim. Save its printer
settings and enter the final page count from that profile’s interior PDF,
then generate its separate PDF/X-1a (CMYK) wrap. Switching profiles keeps
each profile’s settings and export. Any wrap saved before profiles were
introduced remains available under **Previously exported print wrap**.

Print adapts the book’s same design to the selected trim. It centers the
composition with proportional scaling. The starter’s **Replace this picture**
frame crops to fill the front and bleed; open the generated wrap to review the
crop and spine.

IrieBook ships with a DesignCraft starter. The template contains `Title`,
`Series`, `Volume`, `SideVolume`, `Author`, and `Blurb`. These are the standard
cover bindings: IrieBook derives their defaults from the selected edition and
`blurb.md`, and a book-local `cover.yaml` may override any of them without
copying the defaults into the file:

- **Title**, **Series**, **Volume**, and **Author** come from the edition metadata.
- **SideVolume** is the short spine volume line. Its default is the Romanised
  metadata volume (`group-position`); it is independent of a **Volume** override.
- **Blurb** comes from `blurb.md` beside the manuscript. The starter's blurb
  style is justified by default, leaves 8 pt after each paragraph, and paints
  the text in the same **Bright Gold** as the title stroke, so no marker is
  needed for ordinary prose. The blurb has rich-text markup enabled by default:
  start a paragraph with `[left]`, `[center]`, `[right]`, or `[justify]` to
  override the default, and use `**bold**` or `*italic*` inside it. Inline
  `<span style="color: #fbc83c; font-size: 16pt; text-transform: uppercase">text</span>`
  sets a colour, point size, and letter case; colour accepts `#rgb`/`#rrggbb` or
  a common CSS colour name, `font-size` uses `pt`, and `text-transform` accepts
  `none`, `uppercase`, `lowercase`, or `capitalize`. Spans nest and inherit.
  Pressing Enter starts a new paragraph, which is also the alignment unit; let a
  justified paragraph wrap naturally instead of inserting hard line breaks.
  Escape literal markers as `\[right]`, `\*`, or `\<span`. Other standard
  and custom fields default to literal text; `cover.yaml` may enable the same
  markdown per field and add a field-level `style.text-transform` that applies
  to the whole value (metadata defaults included), with inline spans overriding
  and restoring that base style.
- **ISBNBarcode** is an optional image field. IrieBook generates it for the
  paperback wrap from the ISBN of the profile being rendered: the selected
  print profile's `copyright.isbn` (for example the Biblioteca Națională
  record) wins, then `metadata.yaml` identifier entries whose scheme names an
  ISBN act as the fallback. Valid ISBN-10s are converted to their 978 ISBN-13
  form. Missing or invalid ISBNs omit the field, so the frame stays blank. It
  is never supplied to the ebook front and cannot be set from `cover.yaml`.

The blurb sits on a **Back Blurb Support** panel: a black, feathered,
40%-opacity rectangle authored with a 44 pt gap around the text. IrieBook fits
the merged blurb and resizes only the panel, so the design keeps ownership of
the fill, opacity, feather, and gap. Blurb text remains vector in the print
PDF; DesignCraft flattens the soft panel into the background image.

The **ISBN Barcode** frame is 115 × 60 pt at the back cover's bottom-left
corner (15 mm from the left trim, 5 mm above the bottom trim). It sits outside
the back group as the top-most page item, above the blurb group, so the panel
fit cannot scale it; the print plan places it absolutely against the final
target trim. IrieBook does not resize the blurb frame or reserve space in it.
The generated tile is 920 × 480 px, 40.57 × 21.17 mm, with 60%-height EAN-13
bars, the ISBN caption above, and the standard human-readable digits below. The
tile carries its own embedded Liberation Sans face; it is not one of the design
fonts and does not need to be installed.

**Series** sits at the top of the front; **Volume** sits above the title, and
the title is spaced evenly between the volume line and the author.
On the spine, **SideVolume** runs between the author and the title.
The front volume line is part of the title story, so a title that wraps to two lines
pushes it up automatically instead of overlapping it. If an older workspace
design predates the current starter layout, **Reset to Default** in Cover
designs restores the current starter story. **Blurb** fills the back
panel. Missing optional values merge as empty; the template leaves their space
blank rather than inventing text.

### Cover overrides and extra cover fields

Standard bindings are overridden in `cover.yaml` beside `metadata.yaml`. Values
may span lines; the file stores only overrides and custom fields, never the
metadata defaults. A cleared or blank standard override reverts to the default,
and hiding a field is the template's job — if the design omits the placeholder,
nothing is shown:

```yaml
Volume: Cartea I
SideVolume: I
Title: A custom cover title
Tagline: A novel of the night
Imprint: Editura Exemplu
```

The book's Cover tab lists all standard bindings first with their metadata,
`blurb.md`, or Romanised-volume defaults shown as watermarks, then the book's
custom variables. Values are read-only single-line previews; the pencil beside
a row opens a multiline popup with **Markdown** and **Uppercase** switches.
Leaving a standard value blank restores its default, and standard rows have no
remove action. Only `Blurb` defaults to Markdown on. Enabling Uppercase enables
Markdown and stores the full-field `style.text-transform: uppercase` value;
turning Uppercase off leaves Markdown on, while turning Markdown off makes the
field literal. Toggles apply to metadata and `blurb.md` defaults without
copying those defaults into `cover.yaml`.

Use custom rows in the same **Cover fields** section for values that are not
standard bindings. Keys are the exact DesignCraft merge-field names and
IrieBook passes every custom pair through unchanged; add `<<Tagline>>` or
`<<Imprint>>` to your template wherever you want them. Custom names are edited
on the row and removed with its trash action. Names must start with a letter and
may use letters, digits, `_` and `-`; the artwork/barcode names (`FrontArtwork`,
`WrapArtwork`, `ISBNBarcode`) remain reserved. A standard name in `cover.yaml`
is always a standard override, never a custom row. Saving the editor rewrites
values and formatting choices sparsely.

Values are saved as text, so a number-looking tagline stays text. Hand-edited
scalar numbers and booleans are accepted and coerced. An entry may also be a
sparse mapping with `value`, `markdown`, and `style` (`text-transform`)
deviations; defaults are omitted. Markdown enablement and field-level base style
apply to metadata and `blurb.md` defaults too; the editor replaces the file on
save and does not preserve comments.

The starter uses **Cinzel** for the series, volume, and title and **Playfair
Display SC** for the author; the back blurb uses **Noto Serif**. The title and
series are gold outlines rather than filled letters, matching the reference
cover. Cinzel's lowercase letters are small caps, so write the series and the
volume line in normal mixed case: `Cartea I` renders as `CARTEA I` with a larger
initial **C**. Writing `CARTEA I` in all caps loses that larger first letter.
The Arch and macOS dependency installers copy the bundled OFL fonts to your user
font folder. The AppImage does not install them yet; install them from the bundled
folder if you use that package. On other systems:

```bash
install -Dm644 iriebook/resources/fonts/*.ttf ~/.local/share/fonts/iriebook/
fc-cache -f
```

The front volume line uses **Volume**: set it in `cover.yaml` (for example
`Volume: Cartea I`) or let it take the raw metadata volume. The spine uses
**SideVolume**, which defaults to the Romanised metadata volume so the long
label stays on the front; override `SideVolume` independently when the spine
needs another short value. Use mixed case so Cinzel's small caps give the line
its larger initial letter.

1. With **Design here** selected in the book’s Cover tab, use **Choose…** under
   **Front artwork** to pick the front picture; use **Choose…** under **Wrap
   artwork** for a paperback wrap.
   IrieBook copies each choice into the book as `cover-art.jpg` and
   `cover-wrap.jpg`; the design crops both to fill its slots. **Remove** clears
   a raw picture without touching the adopted `cover.jpg`. A full wrap prints
   alone by default; tick **Also place the front cover on the full wrap** in
   print setup to place the front picture over it.
2. In the **Cover designs** tab, create a design from the starter or import one,
   then select it in the book’s Cover panel. **Open design** edits the shared
   file in DesignCraft; save there and the next preview uses the change.
3. Click **Preview ebook front**. A spinner and status line show while the
   renderer works. IrieBook needs `designcraft-cli` 0.22.0 or newer. The last front preview is restored when the Cover tab opens, so an
   earlier preview can be viewed again without rendering it; a preview older
   than the design, artwork, or custom variables is marked stale and cannot be
   adopted until it is previewed again. When it looks right, click **Use as ebook cover** and regenerate the
   EPUB to include the new `cover.jpg`.
4. For paperback, select **Draft2Digital** or **Bookbite**. The print setup
   starts from industry-standard values (profile trim, profile bleed, 2.5 mm
   fold safety), and the final page count is read from that profile’s generated
   PDF when one exists. The count is an environment value: it refreshes from
   the PDF before generating the wrap and via **Refresh**, so a new count needs no
   print-setup save. Adjust anything the printer specifies, save, then click
   **Generate wrap** to produce the profile’s own PDF/X-1a (CMYK) wrap. The
   generated wrap, its measurements, and the printed edges appear in the export
   card for the selected profile.

If a faint rectangle appears just inside the back cover trim, the design's
**Back panel** frame has a stroke. The bundled starter clears it; older
designs need that frame's stroke cleared in DesignCraft and re-previewed.

The starter produces a **864 × 1296 px** portrait cover (2:3). Its 6 × 9 in
front panel is a DesignCraft layout dimension; the ebook uses the pixel
dimensions. The preview crops out the back, spine, and bleed, and it follows
the template's own bleed, so changing printer settings later cannot shift the
ebook cover.

Each book associates one design by name. For paperback, the design adapts the
spine width and the wrap’s bleed. A design’s authored trim is read from the
file; the two built-in profiles fix the target trim by their printer.

The template is a source for both outputs, but each output is optional:

- **EPUB:** **Use as ebook cover** adopts the front only. To keep different
  artwork for the ebook, switch the Cover tab to **I already have one** and use
  **Change cover**.
- **PDF profiles** (such as Bookbite): retain their own profile artwork,
  separate from the ebook cover and from the printer wrap.
- **Printer wrap:** **Generate wrap** writes a separate PDF/X‑4 with the back,
  spine, and front on one wide page. Give this file to the printer alongside
  the interior PDF. Generating it leaves ebook and profile artwork unchanged.
