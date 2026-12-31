# PDF paragraph line breaking

Body text in generated PDFs uses normal TeX paragraph line breaking.

- The PDF header does not override `\pretolerance`. TeX performs its normal
  first-pass line breaking and can reject poor breaks instead of accepting
  them unconditionally.
- Hyphenation stays disabled with `\hyphenpenalty=10000` and
  `\exhyphenpenalty=10000`.
- `\tolerance=2000` and `\emergencystretch=2em` remain fallback stretch after
  the normal pass, not a licence to accept pathological breaks in the first
  pass.

This prevents isolated single-word first lines and extreme word spacing in
justified body text. Profiles with justification disabled keep the
`\raggedright` path unchanged.

## PDF page breaking

The PDF header also applies TeX's standard two-line keep rule:

- `\clubpenalty=10000` keeps a paragraph's first line from standing alone at
  the bottom of a page.
- `\widowpenalty=10000` keeps a paragraph's last line from standing alone at
  the top of a page.
- `\displaywidowpenalty=10000` applies the same keep to the last line before
  display math.
- `\raggedbottom` lets TeX shorten a page by a line to satisfy the keep rule
  instead of stretching body text to the bottom margin.

A page may use one emergency line to avoid stranding a short paragraph tail.
Before placing a paragraph, the PDF header measures whether it overflows the
remaining page space by at most one line and whether the whole paragraph can
fit while staying clear of the page number; if so, the page is extended within
that remaining safe room so the paragraph fits. The extension is limited to one
per page, and an already-full page receives it only for the last paragraph
before a chapter, scene break, content-image page clear, or the end of the
document. The limit uses the actual vertical space already occupied on the page,
so chapter titles, subtitles, scene break ornaments, and other preceding page
content reduce or prevent the emergency line when they leave too little room
above the page number. When the emergency line is unavailable for a final
one-line paragraph, TeX keeps it with preceding text instead of stranding it
alone on the next page.
