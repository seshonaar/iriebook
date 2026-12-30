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
- The PDF copyright page gives paragraphs a visible gap (`\parskip`
  0.75em at the disclaimer font size). The generated owner, rights notice,
  identifier, and revision lines share that paragraph style.
- Generated lines around the disclaimer — owner, rights notice, identifier,
  revision, and any PDF-only bibliographic block — keep their existing order
  and typography.
- In the PDF-only bibliographic record block, the catalog number line follows
  the ISBN line directly at the same indent, with no extra blank space
  between them.
