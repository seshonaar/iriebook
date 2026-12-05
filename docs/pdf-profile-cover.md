# PDF profile covers

A PDF page profile owns output geometry, identifier display, and title-page
typography. It does not own artwork.

## Embedded cover

Generated PDFs embed the book-root `cover.jpg` when cover embedding is enabled.
Pandoc resolves that file directly; there is no profile-specific cover lookup
and no fallback to per-profile artwork. EPUB uses the same root file.

## PDF Profile tab

The PDF Profile tab shows the profile selector, its dimensions, and **Edit
profile.json**. It has no **PDF embedded cover** or **Print cover** slots and no
image replacement action. A one-line note states that generated PDFs embed the
book's cover image.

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

## Status (2026-12-05)

Implementation and main-owned tests are in place. A Pandoc guard test seeds both
the root cover and a profile cover and asserts the root resolves. Rust unit
suites and the full frontend are green; the E2E-owned acceptance file and docs
evidence are being updated in parallel. This is a scoped cleanup, not a
milestone seal; the milestone decomposition seal remains `0aca2a5`.
