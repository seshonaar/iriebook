# PDF profile covers

A PDF page profile owns output geometry, identifier display, and title-page
typography. It does not own artwork.

## Embedded cover

Generated PDFs embed the book-root `cover.jpg` when cover embedding is enabled.
Pandoc resolves that file directly; there is no profile-specific cover lookup
and no fallback to per-profile artwork. EPUB uses the same root file.

## Printed ISBN

A profile that carries a bibliographic copyright record (for example
`biblioteca_nationala_romaniei`) prints that record's `isbn` on its copyright
page. The paperback wrap for that profile uses the same ISBN for the back-cover
barcode, falling back to `metadata.yaml` ISBN identifiers when the profile has
none. Reading the profile for this is read-only: it never materialises or
rewrites `profile.json`. The ebook front never carries the barcode.

## PDF Profile tab

The PDF Profile tab shows the profile selector, its dimensions, and **Edit
profile.json**. It has no **PDF embedded cover** or **Print cover** slots and no
image replacement action.

## Legacy data

Older books may contain `profiles/pdf/<profile>/cover.jpg` or `printcover.jpg`.
Those files are inert legacy data: nothing reads, writes, or deletes them, and
they never override the book-root cover. This cleanup deliberately does not
migrate or remove them.

## Removed surface

- `CoverProfile`, `PrintCoverProfile`, `ProfileCoverSource`, and
  `PdfProfileImageKind`.
- `PdfProfileState.cover_path` / `print_cover_path`.
- `file::resolve_pdf_cover_path`, `get_pdf_profile_image_file`, and
  `replace_pdf_profile_image`.
- The `replace_book_pdf_profile_image` command and its React handler.
- `LegacyProfileArtwork` and `legacy_profile_artwork` in the effective-cover
  projection; the book-root cover is the only precedence fact.
