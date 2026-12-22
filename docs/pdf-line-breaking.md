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
