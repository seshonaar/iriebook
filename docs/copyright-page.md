# Copyright page

A `copyright.txt` file next to the book manuscript supplies the copyright
disclaimer. Its contents are rendered as Markdown in both EPUB and PDF; they
are not normalized as manuscript lines.

- A blank line separates paragraphs. Wrapped source lines inside one paragraph
  join normally instead of becoming separate paragraphs.
- Standard Markdown works in the disclaimer: inline emphasis and links, lists,
  and other paragraph-level content. List items stay tight rather than gaining
  paragraph spacing from the manuscript transformer.
- Raw HTML is not portable across formats. For example, `<br>` renders in EPUB
  but is dropped by the PDF writer; use separate paragraphs or Markdown line
  breaks instead.
- The PDF copyright disclaimer gives paragraphs a visible gap (`\parskip`
  0.5em at the disclaimer font size), matching the paragraph spacing in EPUB.
- Generated lines around the disclaimer — owner, rights notice, identifier,
  revision, and any PDF-only bibliographic block — keep their existing order
  and styling.
