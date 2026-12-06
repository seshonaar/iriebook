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
| Back-cover blurb | `blurb.md` |
| Copyright page | `copyright.txt` |
| Cover text: `<name>` | `cover.yaml` field `<name>` |

Only fields with a non-empty source value are rendered. `cover.yaml` custom
variables use their exact name because that name is also the DesignCraft merge
field. ISBNs, identifiers, the cover-image path, language and the numeric
series position stay factual and are never offered for translation. Author is
included because an intentional localized spelling is a valid translation
decision; leaving it unchanged is equally valid.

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

## Cover text: VolumeDisplay

BOOK I
```

The parser ignores the H1 and the instructions, and treats every `## ` line as
a field identity. Unknown, duplicated, missing or reordered headings are
refused. A value may not contain a line starting with `## `. This is strict on
purpose: a typo cannot silently write a value to a different file.

The blurb keeps the cover rich-text dialect. `[left]`, `[center]`, `[right]`
and `[justify]` must appear exactly as in the source, `**bold**` and `*italic*`
may move with the translated words, and the accepted value is parsed with the
same parser the cover renderer uses. The square-bracket sequence is compared
against the source, so translating or dropping a marker fails with the field
name and the expected markers.

`parse_translation` also refuses to empty a field that had a source value.
Deleting a translation is not the same as translating it.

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
5. The applied projection is durable evidence. The next acceptance refuses to
   overwrite a file whose value no longer matches it, because that value changed
   outside the editor. Refreshing and translating the new value is the repair.
   Re-applying the same bundle is idempotent, so a retry after an interrupted
   publication is safe.

Metadata acceptance never changes the manuscript, chapter order, source
partition, coverage, or readiness counts.

## Deliberate limits

- Existing translations gain the chapter on their first clean open. A dirty
  checkpoint from an older build is resumed first; the chapter appears after
  that work is settled and the edition is opened cleanly.
- AI auto-translation currently targets manuscript chapters only. The metadata
  chapter hides the draft, assessment, knowledge and source tools; its prose is
  translated in the chapter editor.
- Changing the source book's metadata or companions after edition creation is
  not part of the source-update reconciliation yet. The captured source
  projection remains the translation baseline.
- The PDF profile copyright block (`author_heading`, `title`, `title_suffix`,
  `isbn`, catalog number) is a publication-setting value, not a book file, and
  remains outside the bundle.

## One translation path

The earlier **Book setup** panel and its companion title/blurb proposal flow
have been removed. The Metadata chapter is the only place title, blurb and the
other reader-facing values are translated.
