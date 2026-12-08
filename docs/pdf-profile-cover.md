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

## Status (2026-12-05)

The cleanup landed as `875a596` (reviewed as `5b69f98`; a rustfmt-only amend
produced the final SHA), with `5e7178e` dropping the transient note and
`d6f7ad9` restoring the EOF newline. The PDF Profile tab intentionally has no
note; E2E pins `pdf-cover-note` absent.

E2E accepted with test commits `638cf02` and `0c3ace3`: `PdfProfileState` has no
cover paths, the replacement command and `PdfProfileImageKind` are absent from
the bindings, the tab has no cover slots, generated PDFs still resolve the root
cover when a profile cover exists, and legacy profile artwork stays byte-identical
across state reads and profile switches. Counts: new Rust acceptance 2/2, cover
panel 24/24, design library 25/25, cover artwork 8/8, frontend 388/388, `tsc`
and build green. Native scripts were syntax-checked, not replayed through
tauri-driver. The full workspace passes with three pre-existing real-git-clone
"Editor checkpoints are missing" tests excluded; they fail identically at
`51ef487`. The decomposition reviewer approved the net `875a596 + 5e7178e`
chain with no placement change; removing the transient note needed no new seal.
E2E gave its explicit scoped sign-off for the same chain. This is a scoped
acceptance, not a milestone seal; the milestone decomposition seal remains
`0aca2a5`.
