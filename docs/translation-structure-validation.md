# Translation structure validation

## Slice status

The translation workspace has one book-level **Validate structure** action. It currently runs
the shared publication quote rules over the **saved** chapter texts. The provider is named
`quote`; images, generated front matter and other publication checks are not part of this
slice.

The action is advisory in the editor and does not block accepting a chapter or starting an
auto run. Publication itself uses the same quote validator, so an unpaired double quote now
fails the existing publish preflight before any output is written.

## Input contract

- The surface supplies saved chapters in publication order: `id` plus `text`.
- Pending editor input is not accepted. The action is disabled while input is pending, and a
  result is dropped when the saved revision changes.
- Chapters are joined with blank lines, scanned once, and every issue is mapped back to its
  chapter and UTF-16 range.
- The target language selects the single-quote policy, matching publication:
  `BalanceSingleDialogue` for the tested language profiles, `Preserve` otherwise.
- Double quotes are always checked, including generic languages.

## Quote rules

The shared diagnostic lives in `engines::validation::quote_diagnostics`.

- Straight double quotes are classified by local context (opening before content, closing
  after content) and paired in a stack.
- Directional curly double quotes are paired directly: `“…”`, `„…“`, `«…»`.
- Single-quoted dialogue uses the existing neutral scanner, so contractions and possessives
  remain apostrophes and are not reported.
- Every unpaired mark is returned with one-based line/column context and a byte range;
  the ui-common seam converts the range to UTF-16 for the editor.
- Publication requests one error from the same scan; the editor shows all of them.

## Editor behaviour

The trigger is a compact book-level action in the translation workspace header, beside the
active-book controls and edition creation. It costs no permanent editor row. Results open in a
floating, non-modal panel so the manuscript remains editable.

1. `Validate structure` validates the saved chapters and shows the issue count and position.
2. The first issue is selected after validation. Previous/Next wrap through all issues and
   switch chapters when needed.
3. Selecting an issue sets the existing manuscript target, so the exact quote is highlighted
   and scrolled into view.
4. Quote overlays are also projected by `translation_overlays` for double-quote issues in the
   current chapter. They share the existing overlay selector and previous/next issue controls.
5. When the issue has an unambiguous paragraph-edge insertion, the panel offers a suggested
   correction. Applying it goes through the shared editorial session and ordinary save path;
   the returned workspace is adopted like an assessment correction.
6. No correction is written automatically. Stale text, a changed revision, a retired chapter,
   or an invalid UTF-16 range is refused.

## Correction shape

The validator supplies an insertion, not a replacement of the highlighted mark:

- an unpaired closing quote suggests inserting the matching opening mark at the start of the
  paragraph;
- an unpaired opening quote suggests inserting the matching closing mark at the trimmed end of
  the paragraph;
- straight marks stay straight so the publication quote fixer still owns final typography;
- curly marks use the target language's opening/closing pair.

## Verification

- Core library: **994 passed, 0 failed, 3 ignored**.
- ui-common library: **183 passed, 0 failed**; its integration journeys are green.
- Tauri layer: **5 passed, 0 failed**.
- Frontend: **305 passed across 56 files**; `tsc --noEmit` exit 0.
- The active English edition reports **3 unpaired curly closing quotes**; the active Romanian
  edition reports **0** under its low-open/high-close pairs.
- `cargo test --workspace` has one unrelated pre-existing failure in
  `translation_drafts::pending_branch_and_refresh_evidence_survive_real_git_clone`
  (`Editor checkpoints are missing`), reproduced unchanged on the base commit.

## Named limits

- This slice validates quotes only; it is not yet the full publication structure preflight.
- It does not auto-fix without a click, and it does not gate acceptance or auto-run.
- The quote overlay projection highlights double quotes only; the book-level panel applies the
  language policy to single-quote dialogue.
- It does not validate images, metadata, generated front matter, Pandoc/Calibre availability or
  final artifact production.
