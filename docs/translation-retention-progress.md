# Editorial history retention — progress record

State document for the retention slice at production `51bf870`, above `c70a115`. This is a
maintenance slice, not a milestone seal. The translation storage model stays portable and
content-addressed; this slice only releases versions no durable record names.

## Status

Implementation and headless tests are green. A pass was run against a copied real edition:
36 draft heads became 2, 236 snapshots became 55, snapshot bytes fell from 7,741,565 to
2,232,109, and the report reclaimed 5,954,042 bytes. The copied edition's state and both
remaining checkpoints still read.

Independent acceptance: **PASS at production `51bf870`**, test-only evidence commit `fc5aad2`,
report `../devlogs/2026-12-01-editorial-retention-acceptance.md`. Core/manager **3/3**, shared
open path **2/2**. Decomposition review is pending. Nothing is pushed.

## Why

Opening a clean edition creates a fresh editor branch head so two processes never share a
mutable head. Each changed edit writes a new content-addressed text snapshot, and a checkpoint
advances in place. The old head and its superseded snapshots stay on disk forever because the
storage contract never pruned them. A two-day editing record reached 36 draft heads and 236
snapshots (7.9 MB); 167 snapshots (5.1 MB) were named by no durable record.

Git is not the answer: the app must work without a Git repository, must capture uncommitted
external text, and must freeze operation inputs before any commit exists. Git remains the
transport for committed state, not the per-edit evidence store.

## Behaviour

A best-effort pass runs:

- when a clean edition opens, before the new clean head is created;
- after a successful save or acceptance, at most once every ten minutes per open session.

The pass holds the edition writer lock, validates the current editorial state, and skips
entirely when `pending-editorial.json` exists. It keeps:

- every dirty checkpoint;
- every checkpoint named by Refresh evidence;
- the newest two clean checkpoints;
- the active checkpoint explicitly, on the settlement trigger;
- every snapshot named by current state, a retained checkpoint, acceptance, operation,
  assessment, knowledge record, before record, Refresh evidence, pending intent, or any other
  state file under the edition `.iriebook`.

It removes only unreferenced clean checkpoints and snapshots no retained record names.

## Boundaries

- Policy is pure in `utilities::editorial_retention`; filesystem facts and deletion are in
  `resource_access::editorial_retention`; orchestration is
  `managers::editorial_retention::EditorialRetentionManager`.
- UI-common calls the manager on a clean open and on throttled settlement; no Tauri command or
  frontend button is required.
- A symlink under the edition state, an unreadable state file, or invalid current state makes
  the pass refuse rather than guess. Opening and saving continue with retention skipped.
- Deleting a snapshot from the working tree does not rewrite Git history. Earlier committed
  versions remain in the repository.
- Two clean heads are retained to tolerate a second idle editor. A third concurrent idle
  instance is outside the preserved set, but no dirty wording is ever removed.

## Tests

- Core policy: dirty and evidence-named heads survive; external refs keep snapshots; pending
  skips everything.
- Integration: dirty branch and snapshot survive; an orphaned snapshot is removed while its
  clean head remains; clean heads are bounded to two; Refresh evidence keeps an old clean head;
  an active head survives protection.
- UI-common: six ordinary clean opens stay bounded without a manual pass; existing clean reopen,
  dirty resume, recovery precedence and clone tests remain green.
- `cargo test -p iriebook` and `cargo test -p iriebook-ui-common` are green.

Independent acceptance at `51bf870` (`fc5aad2`) repeats the manager cases through its own
fixture and the shared open surface: clean heads bounded with state/retained heads readable;
dirty survives and pending skips; a symlink refuses without deletion; six clean opens stay
bounded; dirty work still requires `ResumeRequired`.

## Expected effect

Measured on a copied real edition: 36 draft heads -> 2 retained (3 while an editor is open),
236 snapshots -> 55 referenced versions, and snapshot bytes 7,741,565 -> 2,232,109. The pass
reported 5,954,042 bytes reclaimed. The edition state and the two remaining checkpoints read
after the pass. The live edition is unchanged until its app process is rebuilt and reopened.

## Named limits

- No manual cleanup command or UI button; the pass is automatic by design.
- No native UI case for the ten-minute settlement trigger. The clean-open trigger is covered at
  the shared open path; settlement is covered by production integration tests, not duplicated
  natively.
- The independent core acceptance uses a synthetic edition, not the copied real edition; the
  real-edition 36 -> 2 heads / 236 -> 55 snapshots measurement is production evidence, not
  independently reproduced.
- The symlink refusal test is Unix-only.
- No Git-history rewrite is asserted; retention removes working-tree snapshots only.
- No age-based deletion: an old clean head is kept if it is one of the newest two, regardless
  of age.
- Errors are logged and do not block opening or saving.
- Publication attempts are system-local readiness records, not edition snapshot references;
  they are not part of the reachability scan.
- The pass does not validate the content hash of unreferenced snapshots; it deletes them by
  name after the reachability decision.

## Next

- Receive bounded decomposition clearance at `51bf870` or a later production revision whose
  delta is empty.
- Rebuild and reopen the live app so the automatic pass runs on the real edition.
