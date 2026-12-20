# EPUB import internal links and anchors

EPUB source documents often carry endnote backlinks, same-document references and
cross-file chapter links expressed as fragment hrefs. Import must keep those targets
alive in the imported manuscript and every later publication artifact.

## What import preserves

- Block-level source element ids that Pandoc's EPUB reader would discard before AST
  normalization (notably `<p id>` endnote targets and other non-attribute-slot
  elements) are moved into inline `<span id>` anchors in a temporary EPUB before
  Pandoc runs. The source archive is never modified.
- Inline anchors (`Span` identifiers, including identifiers inside `Link` content and
  styled spans) keep their id while CSS-only classes and key/value attributes are
  removed. Bold/italic style semantics still become `Strong`/`Emph`, wrapped in an id
  span when the source span had an anchor id.
- Header identifiers are kept while heading CSS classes are cleared.
- Div identifiers are preserved as an anchor at the start of the flattened div content
  instead of disappearing with the wrapper.
- Pandoc spine document markers are kept as anchors at the start of their chapter
  content, so cross-file links that target a source spine document still resolve after
  chapters are normalized.
- Link attributes keep their identifier and href target while CSS classes are removed;
  inline rewriting recurses into link, image and note content and nested block
  containers so anchors inside them are not skipped.
- Internal fragment links are checked against the identifiers that survive in the
  imported blocks. A link whose target no longer exists (for example a dropped cover,
  title page or table of contents) is emitted as its visible text with a warning rather
  than as a dead fragment href. External links are untouched.

## Non-goals and recovery

- This transform only repairs EPUB source import. Already-imported books keep the
  manuscript they were saved with; re-import the source EPUB to obtain preserved links.
- Image extraction and rewriting are unchanged.
- The acceptance check is that every internal fragment link in the imported manuscript
  and in the EPUB published from it has a matching target id.

## Status

Earlier link-preservation slice sealed at `899c7f4` (`9a3f486`, test-only `3aad9ed`);
superseded after real-source paragraph anchors exposed the pre-Pandoc loss.
Current production covered: `f0865f2` (preserve block-level anchor ids before Pandoc
and clear linked-image CSS classes during import).
Scoped decomposition seal: issued for `f0865f2` (docs `5d95ffe`); evidence in
`../devlogs/2026-12-20-epub-import-p-ids-decomposition-review.md`.
Scoped E2E/acceptance seal: issued for `f0865f2` with test-only `bb37931`; evidence in
`../devlogs/2026-12-20-epub-import-p-ids-acceptance.md`.
Milestone `4db873c`; nothing pushed or merged.
