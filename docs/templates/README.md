# DesignCraft cover starter

> **Planned change (2026-12-02).** The book-local template copy is being replaced
> by a workspace design library: designs live in `<workspace>/designs/` and a
> book associates one by name, supplying raw `cover-art.jpg` (or `cover.jpg` as
> the fallback) and `cover-wrap.jpg`. Adoption writes `cover.jpg`.
> The steps below describe the current development build until that lands. See
> `../cover-design-library.md`.

The Cover panel starts on **EPUB cover**. Create a book-local copy of the
bundled starter (or choose a DesignCraft file), then preview and adopt the
front. EPUB uses the design’s authored trim and does not ask for print setup.

To make a paperback wrap, select **Draft2Digital** or **Bookbite** under
**Cover output**. The selected profile supplies the trim. Save its printer
settings and enter the final page count from that profile’s interior PDF,
then preview and export its separate PDF/X-4 wrap. Switching profiles keeps
each profile’s settings and export. Any wrap saved before profiles were
introduced remains available under **Previously exported print wrap**.

Print adapts the book’s same design to the selected trim. It centers the
composition with proportional scaling. The starter’s **Replace this picture**
frame crops to fill the front and bleed; review the crop and spine in the
wrap preview before exporting.

IrieBook ships with a DesignCraft starter. The template contains Title, Series,
VolumeDisplay, Author, and Blurb; IrieBook fills them from the selected edition
and the book's `cover.yaml`:

- **Title**, **Series**, and **Volume** come from the edition metadata.
- **Author** comes from the edition metadata.
- **Blurb** comes from `blurb.md` beside the manuscript.
- **VolumeDisplay** is the volume line the starter shows. It falls back to the
  raw **Volume** when no override is present.

**Series** sits at the top of the front; **VolumeDisplay** sits above the title.
**Blurb** fills the back panel. Missing optional values merge as empty; the
template leaves their space blank rather than inventing text.

### Extra cover fields

Add a `cover.yaml` beside `metadata.yaml` for any additional cover values. Keys
are the exact DesignCraft merge-field names, and IrieBook passes every pair
through unchanged:

```yaml
VolumeDisplay: Cartea I
Tagline: A novel of the night
Imprint: Editura Exemplu
```

Then add `<<Tagline>>` or `<<Imprint>>` to your template wherever you want
them. Values must be scalars (strings, numbers, or booleans); nested values are
refused. `Title`, `Series`, `Volume`, `Author`, and `Blurb` are reserved for
edition metadata and cannot be set in `cover.yaml`.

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

The volume line uses **VolumeDisplay**: set it in `cover.yaml` (for example
`VolumeDisplay: Cartea I`) or let it fall back to the raw **Volume**. Use mixed
case so Cinzel's small caps give the line its larger initial letter.

1. Select the book in IrieBook and open **Cover → Create cover template**.
   The button appears only when the book has no DesignCraft template. IrieBook
   creates `.iriebook/covers/template.designcraft` inside the book and saves
   the matching geometry automatically. An existing `cover.jpg` is unaffected.
2. Click **Open template**. In DesignCraft's **Layers** panel, expand the `front`
   group and select **Replace this picture**. Choose **File → Place…** and pick
   your image. Keep the existing frame so the artwork stays in the right place.
   The lower title band covers part of the picture, so keep its focal point in
   the upper portion of the front. If you need to reset the fit, use the frame's
   fitting options to fill it proportionally.
3. Embed the new picture using **Embed Link** in the **Links** panel, then
   save the book-local template in DesignCraft.
4. Back in IrieBook, click **Use saved template edits**, then **Preview ebook
   front**. IrieBook needs `designcraft-cli` 0.22.0 or newer to render it.
5. Once it looks right, click **Use as ebook cover** and regenerate the EPUB
   to include the new `cover.jpg`.

The starter produces a **864 × 1296 px** portrait cover (2:3). Its 6 × 9 in
front panel is a DesignCraft layout dimension; the ebook uses the pixel
dimensions. The preview crops out the back, spine, and bleed, and it follows
the template's own bleed, so changing printer settings later cannot shift the
ebook cover.

Each book or edition has one active template. For paperback, customize the
back in that same template and use **Print setup** to specify the printer's
spine and other requirements. The same template adapts the spine width and the
wrap's bleed; the trim must match what the template was drawn for. This starter
is laid out for 6 × 9 in trim, so use a template designed for your trim if the
paperback is a different size.

The template is a source for both outputs, but each output is optional:

- **EPUB:** **Use as ebook cover** adopts the front only. Use **Change cover**
  to keep different artwork for the ebook.
- **PDF profiles** (such as Bookbite): retain their own profile artwork,
  separate from the ebook cover and from the printer wrap.
- **Printer wrap:** **Export wrap** writes a separate PDF/X‑4 with the back,
  spine, and front on one wide page. Give this file to the printer alongside
  the interior PDF. Exporting it leaves ebook and profile artwork unchanged.
