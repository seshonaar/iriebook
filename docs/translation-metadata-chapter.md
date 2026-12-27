# The translation metadata chapter

Every translation edition presents one extra chapter at the top of the editor
list: **Metadata**. It is not part of the manuscript and never appears in the
published book. It collects everything a reader can see outside the manuscript,
in one place the translator can edit and accept with the same workflow as a
chapter.

## What it contains

| Section | Written back to |
| --- | --- |
| Title | `metadata.yaml` `title` |
| Author | `metadata.yaml` `author` |
| Series | `metadata.yaml` `belongs-to-collection` |
| Rights notice | `metadata.yaml` `rights` |
| Previous books heading | `metadata.yaml` `previous-books-heading` |
| Back-cover blurb | `blurb.md` |
| Copyright page | `copyright.txt` |
| Cover text: `<name>` | `cover.yaml` field `<name>` |

Only fields with a non-empty source value are rendered. `cover.yaml` fields use
their exact name because that name is also the DesignCraft merge field. Standard
bindings (`Title`, `Series`, `Volume`, `SideVolume`, `Author`, `Blurb`) and
custom variables are offered as `Cover text: <name>` only when an explicit text
override or custom value is present; a formatting-only entry has no text field
and is preserved when acceptance writes values back. ISBNs, identifiers, the
cover-image path, language and the numeric series position stay factual and are
never offered for translation. Author is included because an intentional
localized spelling is a valid translation decision; leaving it unchanged is
equally valid.

`Previous books heading` appears only when the book's style options store a
`previous-books-heading` override. Accepting its translation updates that key
while preserving the book's other style keys such as the series star, default
scene break and previous-books enable switch.

## The document

```markdown
# Book metadata

Translate the text under each heading. Keep the heading lines unchanged.
Keep anything in [square brackets] exactly as written.

## Title

The Rider's Rebellion

## Series

Chronicles of the North

## Back-cover blurb

[justify] When the king disappears, **one rider** knows why.

## Cover text: Volume

BOOK I
```

The parser ignores the H1 and the instructions, and treats every `## ` line as
a field identity. Unknown, duplicated, missing or reordered headings are
refused. A value may not contain a line starting with `## `. This is strict on
purpose: a typo cannot silently write a value to a different file.

Fields whose effective cover formatting enables markdown — **Blurb** by default,
or any standard or custom name configured in `cover.yaml` — keep the cover
rich-text dialect during validation. For each such field, `[left]`, `[center]`,
`[right]` and `[justify]` must appear exactly as in the source, `**bold**`,
`*italic*`, and inline `<span style="color: ...; font-size: ...; text-transform: ...">`
spans may move with the translated words, and the accepted value is parsed with
the same parser and field-level base style the cover renderer uses. The
square-bracket sequence is compared against the source, so translating or
dropping a marker fails with the field name and the expected markers; malformed
colour, size, or text-transform spans fail with the paragraph number. Fields
with markdown off — including Blurb when disabled in `cover.yaml` — are literal:
brackets and markup-like characters are ordinary text and are not parsed.

Editorial-state validation, metadata acceptance, and metadata refresh all use
the edition's effective `cover.yaml` formatting. Validation also refuses to
empty a field that had a source value. Deleting a translation is not the same
as translating it.

## Lifecycle

1. Edition creation copies `blurb.md`, `copyright.txt` and `cover.yaml` beside
   the regenerated `metadata.yaml`, with regular-file and symlink checks.
2. Initializing a new edition renders the source projection and stores it as
   both the metadata source and initial working snapshot. It starts
   unaccepted. Opening an existing translation that predates the chapter adds
   it automatically on the first clean open, as a normal unaccepted editorial
   transition. Missing `blurb.md`, `copyright.txt` and `cover.yaml` are
   backfilled from the original book first; existing files are never
   overwritten, and no translated value is accepted implicitly.
3. Editing and saving the chapter only moves the draft snapshot. Publication
   files are untouched.
4. **Accept chapter** validates the typed projection against the source,
   writes `metadata.yaml`, `blurb.md`, `copyright.txt` and `cover.yaml`, then
   publishes the acceptance record and the applied projection. Editing after
   acceptance leaves the files on the last accepted values until the next
   accept.
5. The applied projection is the conflict baseline: the source projection that
   edition creation wrote, retained through an original-book refresh, then the
   last accepted translation. The next acceptance refuses to overwrite a file
   whose parsed value no longer matches it, because that value changed outside
   the editor. Line-ending differences alone are not a change: comparisons are
   parsed and normalized. Refreshing and translating the new value is the
   repair. Re-applying the same bundle is idempotent, so a retry after an
   interrupted publication is safe.

Metadata acceptance never changes the manuscript, chapter order, source
partition, coverage, or readiness counts.

## Refreshing after the original book changed

The chapter has one explicit upstream action: **Refresh from original book** in
the chapter's overflow menu. While the Metadata chapter is active, the
manuscript Refresh and Set before actions are hidden; the metadata refresh is
the only refresh shown. It re-reads `metadata.yaml`, `blurb.md`,
`copyright.txt` and `cover.yaml` from the original book and shows a field diff
before anything changes:

- **Added** fields start with the new source value, untranslated.
- **Removed** fields disappear from the chapter.
- **Changed** fields keep the existing translation when it is still valid for
  the new source. If a markdown-enabled field's square-bracket markers changed
  or its translation no longer parses under the effective formatting, the old
  translation cannot be valid, so the new source value is taken and the dialog
  says so.
- A field that was never translated (working text still equals the old source)
  simply follows the new source.

Nothing is written to the edition's publication files by the refresh itself.
The chapter becomes edited since acceptance and must be accepted again; the
acceptance history and the applied projection stay intact. If the original
changes again between preview and apply, the apply re-reads the files and uses
the latest values.

## Deliberate limits

- Existing translations gain the chapter on their first clean open. A dirty
  checkpoint from an older build is resumed first; the chapter appears after
  that work is settled and the edition is opened cleanly.
- The metadata chapter supports **Draft with AI** and is included in book-wide
  auto-translation. A generated metadata draft is always saved for review and
  is never auto-accepted, because acceptance writes `metadata.yaml`,
  `blurb.md`, `copyright.txt` and `cover.yaml`; the editor still accepts it
  explicitly. Assessment, instructions and source tools remain manuscript-only.
- Metadata refresh is an explicit chapter action. The manuscript Refresh and the
  source-update panel do not silently rebase metadata.
- The PDF profile copyright block (`author_heading`, `title`, `title_suffix`,
  `isbn`, catalog number) is a publication-setting value, not a book file, and
  remains outside the bundle.

## One translation path

The earlier **Book setup** panel and its companion title/blurb proposal flow
have been removed. The Metadata chapter is the only place title, blurb and the
other reader-facing values are translated.

## Implementation status (2026-12-06)

Production `a263c32` adds **Draft with AI** for the Metadata chapter and includes
it in book-wide auto-translation. Generation resolves the metadata source, and
a generated metadata draft is saved without acceptance; the chapter still needs
an explicit **Accept chapter** because acceptance publishes the metadata files.

The refactor `75d7ce4` closed the three scoped decomposition findings: one
neutral preview target list and loop, an `ApplyOutcome` that carries
`accepted`/`message` so the run maps once, and one normalized
`metadata_is_untranslated` predicate. E2E accepted the net at `75d7ce4` with
test commit `b07e35e` (5/5 Rust acceptance, 1/1 React acceptance), and the
decomposition reviewer approved `a263c32..75d7ce4` unconditionally. This is
scoped acceptance and a scoped decomposition approval, not a milestone seal;
the milestone decomposition seal remains `4db873c`.

## Conflict check fix (2026-12-06)

Production `1927c69` normalizes parsed projections before the conflict check, so
CRLF/LF differences alone are not an external edit. It also seeds the applied
baseline at creation and migrates older chapters whose files still match their
source; `27f2a44` moved that baseline rule into one shared helper. E2E accepted
the net with test commit `cd18702` (4/4 conflict rows: real CRLF edition,
line-ending-only change, real external refusal, first acceptance after refresh),
and the decomposition reviewer approved `1927c69..27f2a44` unconditionally. This
is scoped acceptance and a scoped decomposition approval, not a milestone seal;
the milestone decomposition seal remains `4db873c`.
