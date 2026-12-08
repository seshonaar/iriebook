# Build results

Status: implemented 2026-12-08; scoped decomposition and E2E seals issued.

## Why

"Failed to sync" described two different events as one. The manuscript could be
downloaded from Google Docs successfully while the follow-up ebook build refused
the text, and the only visible outcome was a failure toast plus a log line. The
build now reports what actually happened, and both the Google Docs sync and the
local **Generate ebook** action show the same result.

## Contract

One build attempt produces one `BuildReportView`:

- `source`: `local` or `google_docs`.
- `requested`: the publication options the build was asked for.
- `produced`: the formats whose files actually exist afterwards.
- `outcome`:
  - `built` — validation passed and the requested output stage ran.
  - `blocked` — validation refused the manuscript; no new output was generated.
    Carries every refused finding.
  - `failed` — the pipeline stopped for another reason; carries the message.
- `message`: human summary for the log and text-only surfaces.
- `word_stats` and `output_path` when available.

A successful Google Docs download is never rewritten as a sync failure. When the
download itself fails, no report exists and the caller shows a download error.
For batch sync the completed event distinguishes `downloaded` (with a report) from
`download_failed`; the final counts are `built_count`, `not_built_count` and
`download_failed_count`.

## Findings

Validation ownership stays in `iriebook::engines::validation`. The same function
that decides whether a build may proceed also returns every refused mark in
manuscript order:

- `kind`: unmatched double or single quote.
- `role`: opening or closing.
- `line` and `column` in the manuscript that was validated.
- `context`: trimmed excerpt around the mark.
- `context_mark_offset`: character offset of the mark inside `context`, so the
  surface can highlight it without guessing.
- `mark`.

The quote policy still decides which families are in scope: single-quote dialogue
is reported only when the language profile balances it.

Line numbers are explicitly manuscript lines. The pipeline validates the text after
its leading title heading is stripped, so the report adds the removed line count
back before presenting a number. The number refers to the manuscript file the user
edits, not to a position in a Google Doc, and the UI does not offer "go to
passage". The user finds the excerpt, fixes the mark in the source, and syncs or
builds again.

## Surfaces

- **Generate ebook** (local publish): a blocked or failed build opens the result
  dialog; a successful build stays a log/toast success.
- **Sync from Google Docs**, single book: a download error is a download error; a
  built result is a success toast; a blocked or failed build opens the dialog with
  the "Manuscript downloaded" step confirmed.
- **Sync selected** (batch): each report is queued into the same dialog, so a
  later blocked book cannot hide an earlier one. The final toast separates
  rebuilt, not rebuilt, and not downloaded.
- **Add from Google Docs**: the import returns its build report; a non-built
  result opens the dialog after the book is added.

The dialog is presentation-only (`BuildReportDialog.tsx`). The provider owns the
queue; no component decides what an outcome means or rescans the manuscript.

## Tests

- Core: findings list every refused mark in order, policy filtering, mark offset
  inside long and short excerpts, manager results carry the findings.
- ui-common: report mapping, produced formats from real paths, blocked build
  counted as not built, downloaded vs download failed, import report.
- React: dialog copy and mark highlight, queued reports, sync and publish paths
  opening the dialog only when the build needs attention.

## Sign-off status

Scoped decomposition seal: issued for the slice `09c1d6c` + `6e04b0a` +
`c1a703e`, with docs `eac7f53`/`251f9e0`. The `c1a703e` listener fix was
re-viewed as a presentation-only delta and the seal carries to it. Evidence:
`../devlogs/2026-12-08-build-results-decomposition-review.md` (including the
"Extension c1a703e" section). The seal covers the stable/volatile split,
dependency direction, orchestration placement, trait boundary and boundary
encapsulation. It does not cover correctness or E2E acceptance and is not a
milestone seal.

Scoped E2E/acceptance seal: issued for `c1a703e` plus test-only `b2e5201`.
Evidence: `../devlogs/2026-12-08-build-results-acceptance.md` and the two
`c1a703e` strict logs. Two consecutive runs covered a local blocked build,
multi-finding order under an H1, a single sync with the download confirmed and
the build blocked, add-from-Docs, a four-book mixed batch (1 built, 2 not
built, 1 download failed, with both blocked reports reachable), and a
barcode-free ebook front. The test-only commit adds no production change.

Milestone decomposition seal remains `0aca2a5`. Nothing pushed or merged.
