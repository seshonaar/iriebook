# Book style options

The book-detail toolbar has a **Style** tab beside Metadata, Cover and PDF
Profile. It holds reader-facing book-level choices that are not metadata facts
and not PDF-profile settings. The choices live in the book's `metadata.yaml` so
translation editions inherit them.

## Controls and storage

| Control | `metadata.yaml` key | Default | Effect |
| --- | --- | --- | --- |
| Series star character | `title-page-series-star` | `✦` | Repeated once per series position above the title on the generated title page, in both EPUB and PDF. |
| Default scene break | `scene-break` | `❦` | Ornament rendered where a scene break has no custom text: `\#` markers and automatic blank-line breaks. |
| Show previous books in series | `previous-books-enabled` | `true` | When off, no auto-generated previous-books page is produced. The stored key is `false` only when disabled. |
| Previous books heading | `previous-books-heading` | Publication-language heading (for example `Cărțile anterioare` for `ro`, `Previous books` for `en`) | Overrides the heading used by the generated previous-books template. The field is hidden while the previous-books switch is off. |

The Style tab shows the resolved effective values, not just raw stored keys.
Saving writes an override only when the value differs from the effective
default; a value equal to the default clears the stored key. Values are trimmed
and must be single-line text without control characters.

## Rendering rules

- **Title-page star** — EPUB title-page injection puts the configured star
  between `titlepage-top-stars` paragraph tags with XML escaping. The PDF title
  page repeats it with LaTeX escaping for the series counter. The series name
  and title-page style remain unchanged.
- **Default scene break** — The configured ornament applies when a scene break
  has no explicit content. Explicit custom syntax (`\#content#`) always wins.
  The built-in default keeps the legacy empty scene-break markup and CSS/Lua
  fallback. In PDF output, a scene break stays with the following paragraph: if
  the remaining page space cannot hold the ornament, its spacing and at least
  three lines of the next paragraph, the page breaks before the scene break so
  the ornament and those opening lines begin on the next page.
- **Previous books** — Disabling the section skips page generation even when
  earlier books exist. Leaving it on preserves the existing trigger and ordering
  (`copyright -> previous books -> PDF-only copyright block -> manuscript`).
  Earlier original books without a translation source manifest still count as
  originals; a translated edition compares only earlier registered editions in
  the same target language.
- **Previous books heading** — When set, the heading overrides both the singular
  and plural localized headings in the generated default template. It also
  allows the default template to render for a language that has no tested
  previous-books labels. A user-edited `previous-books-template.md` still owns
  its layout; placeholders inside it receive the override heading.
- **Generic languages** — Without a heading override or tested language labels,
  the existing `SkippedNoLabels` behaviour remains.

## Translation Metadata chapter

When `previous-books-heading` is present in `metadata.yaml`, the translation
edition's **Metadata** chapter includes a `Previous books heading` field. Its
accepted translation writes `previous-books-heading` back to `metadata.yaml`
under the same guarded acceptance and conflict rules as the other metadata
fields. The other style keys are preserved untouched by metadata-chapter
acceptance. If the field is absent from the source, the chapter omits it and
the target publication language selects its own default heading.

## Surfaces and ownership

- `BookStyleTab` is presentation only: it loads the resolved options, renders
  the four controls, hides the heading field while the section is disabled, and
  saves explicit operator choices through the thin Tauri commands
  `get_book_style_options` / `save_book_style_options`.
- Core utilities own the defaults, language-default heading lookup, validation,
  normalization and metadata mapping. The shared UI-common layer reads/writes
  the book metadata; it does not decide defaults.
- Publication orchestration passes the resolved facts to the markdown engine,
  previous-books renderer and Pandoc adapters. The style tab adds no policy
  switches to those engines.
