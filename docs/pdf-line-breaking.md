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

The PDF header also applies TeX's standard two-line keep rule and its
single-line paragraph counterpart:

- `\clubpenalty=10000` keeps a paragraph's first line from standing alone at
  the bottom of a page.
- `\widowpenalty=10000` keeps a paragraph's last line from standing alone at
  the top of a page.
- `\displaywidowpenalty=10000` applies the same keep to the last line before
  display math.
- A paragraph whose text fits on one line is kept with the preceding text: when
  it would otherwise start a page by itself, TeX breaks earlier and carries
  preceding lines with it instead.
- `\raggedbottom` lets TeX shorten a page by a line to satisfy the keep rule
  instead of stretching body text to the bottom margin.
