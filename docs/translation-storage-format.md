# Translation manifest format, version 1

This documents the M1 identity schema and the initial M2 editorial-state schema.
Assessment, source-update coverage, and generation operations remain
future work; these formats do not imply those features are implemented.

## Files

- Original book: `.iriebook/translations/project.json`
- Translation edition: `.iriebook/translation/edition.json`
- Local writer lock and ignore rules: `.iriebook/.write.lock`, `.iriebook/.gitignore`
- Local-only review history: `.iriebook/local/translation/` (ignored by Git)

An original keeps its existing Markdown filename. `project.json` records
`format_version`, a UUID `source_id`, and that folder-relative `manuscript` filename.
One source manifest cannot be reused for a second manuscript in the same folder.

An edition manifest records `format_version`, UUID `edition_id`, `source_id`, its
editorial `name`, `source_language`, `target_language`, and `manuscript` filename.
Multiple editions may share a language or label; IDs distinguish them. Language tags
are case-insensitive and normalized to lowercase. Validation checks tag shape rather
than registry membership; this does not claim full BCP 47 registry validation. A bare
`en` target language resolves to US English (`en-US`) in translation context and
prompts; explicit regional tags such as `en-GB` are preserved.

Lineage is an ID relationship. Discovery must resolve it against source manifests in
the library, detect duplicate IDs or missing sources, and surface ambiguity. There is
no second mutable list of editions in the source manifest and no absolute source path
that breaks when a library is cloned or moved. A move does not change identity.

## Write and recovery contract

`TranslationStore` is the filesystem adapter. It initializes source identity
idempotently and publishes edition manifests only after their manuscript exists.
It does not create a complete edition or copy publication assets itself.

`EditionManager` coordinates creation through the `EditionSeed` filesystem adapter:
reserve a new destination, write `.iriebook/translation/pending.json`, write independent
publication inputs, then publish the complete edition manifest last. Pending files
are retained on failure, not treated as a book, and never overwritten by an implicit
retry. Explicit recovery is currently external. A complete manifest takes precedence
over an obsolete pending marker left by interrupted cleanup.

Metadata preserves factual/unknown YAML fields and sets the requested publication
language. The manuscript starts empty; companion prose is copied because it is a
translatable publication input, not manuscript text. `blurb.md`, `copyright.txt`
and `cover.yaml` join `metadata.yaml` in the edition, and the editor projects
them as the [Metadata chapter](translation-metadata-chapter.md). Older editions
gain the chapter on their first clean open. Config starts with independent
publication defaults, without source-specific replacement rules. Supported image, CSS, and font assets are copied with relative paths
intact. Hidden directories/files, `translations/`, `irie/`, and `yard/` are
excluded; arbitrary JSON/config files and Google sync links are not copied.

- Validate before writing; reject unknown fields, duplicate fields, malformed JSON,
  nil/malformed identities, unsafe manuscript paths, and unsupported versions.
- Format 1 has no predecessor migration. Older/future versions are rejected explicitly;
  never infer defaults or rewrite an unreadable manifest.
- Write a uniquely named temporary file in the same directory, flush/sync it, then
  atomically publish the manifest. Creation must not overwrite an existing manifest.
  On Unix, sync the parent directory after publication.
- Serialize cooperating writers through an OS-backed per-book advisory lock. It is
  explicitly unlocked when the writer guard leaves scope, and the OS releases it on
  process exit/crash. Explicit unlock prevents a concurrently forked/duplicated file
  descriptor from extending the writer's lock lifetime. A leftover lock filename is
  not itself a live lock.
- Read-only projections (editor view, operation listings, assessment, manual instructions and
  generation views) do not take the writer lease: atomically published files let them see
  a complete old or new record. An already-cached editorial session also reopens without
  the lease unless a pending editorial intent needs full recovery validation. A projection
  that finds a pending dispatch marker while another writer holds the lease leaves the
  stored operation unchanged so the next inspection or settled event can recover it.
- Manifest saves compare the complete loaded baseline with current state. A stale
  save fails without replacement. Identity, source lineage, and manuscript filename
  cannot change through the edition-save API.
- Source and edition roles are mutually exclusive within one book folder.
- Incomplete `.tmp-*` files are never authoritative and are not silently deleted.
- Scoped Git ignore rules exclude local locks, temporary files, `local/`, draft heads and
  legacy sidecar paths. Existing scoped ignore rules are preserved. Only the committed
  translation state and the current snapshots it names travel through Git.
- Reject symlinked storage components, manifests, and lock files. This is defensive
  path validation, not a sandbox against hostile concurrent filesystem replacement.

Noncooperating external editors do not acquire the advisory lock. M2 must reconcile
explicit Refresh against editor baselines; this adapter does not promise to prevent
an arbitrary external edit occurring between its comparison and atomic replacement.

Editorial snapshots and acceptance now use the transaction contract below. Assessments
and generation operation/checkpoint schemas are not implemented yet.

## Editorial state and immutable snapshots (M2)

Additional files inside an edition's `.iriebook/translation/`:

- `chapters.json`: format version, edition/source IDs, unique revision UUID, full
  captured source and publication-manuscript snapshot references, and ordered chapters.
  An optional `metadata` record stores the source and working projections of the
  whole-book metadata chapter, its acceptance history, and the applied projection
  that acts as the edition-file conflict baseline. The baseline starts as the
  source projection written at creation and is replaced by each acceptance.
  Chapters created before the baseline was recorded seed it on a clean open when
  their files still match the captured source. The metadata record is separate
  from `chapters` so it never enters the manuscript.
- `snapshots/<sha256>.md`: exact UTF-8 content, without newline normalization or
  Markdown reserialization. References are strictly lowercase 64-digit SHA-256 hashes,
  not arbitrary relative paths. Identical source/draft/acceptance content is deduplicated.
  The portable folder retains only snapshots named by the current editorial state; every
  other snapshot is staged under the local cache below.
- `pending-editorial.json`: a durable prepared transaction containing `format_version`,
  `previous` (null for initialization), and `next` chapter states. It is normally removed
  after commit. It is not the M1 edition-creation `pending.json` marker.

Each chapter records its stable UUID, section kind, display heading, captured source
snapshot, working-text snapshot, and ordered acceptance records. Each acceptance has
its own UUID and UTC timestamp plus the exact full-source, chapter-source, and whole
translation snapshots it approved. Acceptance records are retained after later edits
and reacceptance; editing never silently replaces the accepted baseline. Acceptance
does not make a Git commit or claim that subsequently changed external source text
has been covered. `edited_since_acceptance` compares the current working text with
the last acceptance, independently of saved-to-disk status.

The publication manuscript is the exact concatenation of the ordered working chapter
texts. It remains an ordinary editable Markdown file, not a generated-only artifact.
Empty working chapters contribute no source-language fallback. Initialization refuses
a nonempty pre-existing translation until an explicit import/reconciliation workflow
can assign it safely. Initialization captures even uncommitted source text by content;
no Git commit is required to recover that baseline.

### Editorial write transaction

`EditorialManager` orchestrates chapter editing/acceptance; `EditorialStore` handles
the filesystem through a resource-owned `EditorialLease`. Chapter detection,
source partition/acceptance rules, and checkpoint-successor policy live in injectable
translation engines. Stores perform file-intrinsic checks only (schema/identity shape,
lineage, manifest comparisons, snapshot hashes, pending intents, and disk legality).
Managers materialize immutable text and invoke the engines **after acquiring the lease**,
not before locking. A normal save holds that same per-book OS lock through all phases:

1. Compare the complete loaded chapter state and canonical manuscript with their
   expected baselines. Refuse stale writers, external edits, or an existing pending
   intent. Validate edition lineage and reject malformed/unsupported state.
2. Publish every missing immutable snapshot for the transition into the local text cache
   atomically and sync it. Never replace an existing snapshot; verify its content hash
   instead. Validate full source partition, working-text concatenation, and every
   referenced acceptance snapshot.
3. Atomically publish the prepared transaction intent.
4. Atomically replace the ordinary manuscript with the prepared manuscript snapshot.
5. Atomically publish `chapters.json` last, then remove the completed intent and sync
   the directory. When the state commits, snapshots named by that state are promoted into
   the portable `snapshots/` folder and any previously portable snapshot no longer named
   by it is moved into the local cache. Old immutable outputs are never automatically
   deleted from local history.

`EditorialManager::prepare_save` and `recover_interrupted_save` expose the real
interruption boundaries, not testing-only production mocks. They orchestrate policy
validation while the lease owns the lock; `prepare`/`finish` on the lease handle only
storage publication/recovery. Disk recovery sequencing remains inside the store.
On restart, a pending intent blocks ordinary opens,
edits, and acceptance until **explicit** recovery. Recovery validates all outputs and
requires the manifest to match the recorded previous or next state. Before the new
manifest has committed, the manuscript must exactly match the previous or prepared
text. After manifest commit, only the prepared text permits intent cleanup. A third
revision, missing output, invalid hash, or conflicting manifest stops recovery without
overwriting external work. Snapshots and intent remain available for inspection.

An arbitrary simultaneous noncooperating filesystem edit between the final comparison
and atomic replacement remains outside the advisory-lock guarantee. Low-level
`EditorialStore` only blocks detected external changes; the checkpoint/Refresh layer
below provides explicit competing-revision preservation and resolution. Callers must
checkpoint newer pending text before attempting canonical writes. Do not treat the
low-level save API as a completed desktop autosave/Refresh workflow.

## Lean portable state and local review history

Only the translation itself is portable. The edition manifest, metadata/publication
inputs, manual instructions, `chapters.json`, the saved manuscript and the snapshots named by
the current editorial state travel through Git. They are sufficient to reopen, edit,
accept and publish the translation on another machine.

Review and generation history is local-only under `.iriebook/local/translation/`:

- `snapshots/<sha256>.md`: all staged or historical snapshot text not named by the current
  editorial state (draft edits, operation inputs/outputs, assessment evidence, old
  working versions);
- `operations/`: durable generation operation records and batch outputs;
- `assessments/`: local assessment reports; assessment findings are advisory and never a
  publication or acceptance gate;
- `refresh-reviews/`: immutable Refresh captures.
- `quarantine/`: local editor checkpoints that could not be validated and were parked
  rather than blocking the edition from opening.

These files are ignored by Git. A clone or another machine may have none of them.
Missing local review history is an absent feature, not a corrupt workspace: opening,
editing, accepting, saving and publishing the translation never require it. Snapshot
reads check the portable `snapshots/` folder first, then the local cache. Before treating
a snapshot as missing, the store checks the local Git history for the exact snapshot
path and accepts the bytes only when their SHA-256 matches the reference; recovered text
is cached locally on a best-effort basis. This recovery is optional and non-Git libraries
continue to use the filesystem store alone. Local draft checkpoints that still cannot
be validated are moved to `quarantine/` and skipped during opening, preserving their
files without blocking the saved edition. Immutable writes remain hash-verified in either
snapshot location.

Retired knowledge files from older builds are not active state. An existing
`knowledge.json` stays untouched in the edition folder and is never read for prompts,
selection, staleness or overlays; a legacy `knowledge-revisions/` or
`knowledge-before-<chapter>.json` may remain in local history untouched and unread.

### Manual instructions

Two independent human-authored homes hold the only authored guidance sent to AI work:

- `.iriebook/translations/manual-instructions.md` beside the original book, shared by all
  its editions;
- `.iriebook/translation/manual-instructions.md` inside one edition.

Each file is exact UTF-8 text and is never generated. A save compares the content hash it
read with the current file and refuses a stale write; an empty or whitespace-only save
removes that home. Composition labels and joins whichever homes exist, verbatim, without
rewriting their wording. The composed text is snapshotted as instructions on translation,
assessment and source-update operations.

A pending editorial intent remains in the portable translation folder while a save is in
progress, but its newly staged snapshot bytes live in the local cache. Recovery of an
unfinished local save therefore relies on that machine's cache; a clone does not carry a
half-finished operation or another machine's active review session.

### Lazy migration from portable history

Opening an older edition lazily moves its legacy history out of the portable tree under
the writer lease. Unreferenced `snapshots/` entries and legacy `operations/`,
`assessments/`, retired `knowledge-revisions/` and `knowledge-before-*.json`, and
`refresh-reviews/` move into `.iriebook/local/translation/` preserving their contents. The
active `chapters.json`, manuscript and metadata are not rewritten, and moved snapshots
remain readable through the local fallback, so dirty checkpoints keep working. Migration is
idempotent, rejects symlinked history without moving it, and does not overwrite an
existing local file with different bytes. The scoped `.gitignore` gains the local and
legacy ignore rules; a Git commit then records the removal of those historical paths from
the portable tree.

## Editor checkpoints and explicit Refresh (M2)

New portable version-1 records inside `.iriebook/translation/`:

- `drafts/<uuid>.json`: one branch's current checkpoint, with its own identity and
  revision UUID, complete saved baseline, and ordered chapter IDs/text snapshot refs.
  Edits compare the complete previous checkpoint before replacing it atomically.
  Different editor branches do not share a mutable head file. A clean open starts a fresh
  branch head so two processes never own the same mutable head; a dirty head is preserved
  and must be selected explicitly. Heads are local: the generated `.iriebook/.gitignore`
  excludes `drafts/`, because a fresh head on every clean open would otherwise add and
  retire files in Git without any wording change. Old snapshots remain immutable and are
  kept only while a retained record names them (see History retention below).
- `.iriebook/local/translation/refresh-reviews/<uuid>.json`: immutable local evidence
  containing the exact local checkpoint, observed saved chapter state, external manuscript
  snapshot, and external source snapshot. Merely recording or reopening a review changes
  no manuscript, chapter acceptance, or source coverage. Refresh reviews stay on the
  machine that observed them and do not travel through Git.

Each submitted editor edit writes its text snapshot and checkpoint **before** attempting
canonical autosave. A conflicting external file or failed canonical save therefore
leaves the newest successfully checkpointed local text recoverable on restart. A clone
carries the saved manuscript and its state-referenced snapshots, but not the local draft
head, so resume-unsubmitted-work across machines is not claimed. Local checkpoints that
cannot be validated after Git recovery and local-cache fallback are preserved under
`.iriebook/local/translation/quarantine/drafts/` and skipped for opening instead of
making the saved edition unopenable. Explicit edit/resume operations still reject an
invalid selected checkpoint rather than replacing it.
An I/O failure before checkpoint publication still requires the widget to retain its
input and show the error; persistence cannot guarantee a write to an unavailable disk.

## History retention

Snapshots are evidence, not a version-control system: the app must capture exact bytes
before a Git commit exists, and libraries need not be Git repositories at all. Because a
checkpoint advances in place and each edit writes a new content-addressed text version,
old versions accumulate unless a retention pass releases the ones no record names.

One best-effort pass runs when a clean edition opens, before the new clean head is
created. A long editing session repeats it after a successful save or acceptance, at most
once every ten minutes. The pass holds the book's writer lock, validates the current
editorial state first, and skips entirely when `pending-editorial.json` exists. It
operates only on the local cache and draft heads — never on snapshots named by the
portable editorial state. It keeps:

- every dirty checkpoint, because it contains wording not yet saved;
- every checkpoint named by immutable Refresh evidence;
- the newest two clean checkpoints, so a second idle editor instance is not surprised;
- every local snapshot named by the current state, any retained checkpoint, acceptance,
  operation, assessment, Refresh evidence, pending intent, or any other local record that
  contains a content hash.

It removes only unreferenced clean checkpoints and local snapshots no retained local
record names. Retiring a local draft head or local snapshot never changes Git status
because `local/` and `drafts/` are ignored. The pass never deletes Refresh evidence,
operation records, assessment reports, acceptances, portable state snapshots, or the saved
manuscript.

Explicit Refresh flushes a pending branch only when both saved state and canonical
manuscript still match its baseline. Otherwise it captures the competing revisions
without overwriting either. It never guesses where externally edited Markdown belongs:
resolution requires an explicit complete ordered assignment of text to stable chapter
IDs. The UI can prefill unchanged chapter text, but must not infer uncertain alignment.
An arbitrary manual merge is supported; choosing local or external text preserves the
other side's immutable snapshot. Resolution never accepts chapters automatically.

Resolving a review compares its checkpoint revision, observed saved state, and exact
external manuscript hash under the same book lock. New local edits, external text, or
saved-state changes invalidate the review. Source structure/correspondence changes in
saved project state are blocked pending separate structural reconciliation. Existing
acceptance evidence from both the editor baseline and observed state must survive.
New raw source wording is captured as evidence, not silently adopted as source coverage.

An explicit review-resolution write includes optional `observed_manuscript` in its
`pending-editorial.json` intent. That immutable snapshot is the precise allowed
pre-publication manuscript baseline, rather than the older saved chapter manuscript.
Recovery uses the same conflict checks and never overwrites a third external revision.
Ordinary intents omit the field; existing version-1 intents without it retain their
original behavior. Older builds reject the additional field rather than misreading it.

After manuscript/manifest publication, the branch checkpoint advances last. A crash
between those steps retains both the old branch and the committed new manuscript/state.
Resume the checkpoint and Refresh explicitly; never automatically replay a stale branch.
Refresh reviews remain immutable even after successful resolution.

`EditorialSessions` in `iriebook-ui-common` owns cached branches through AppState.
It confines paths to the library and rejects ambiguous lineage. Ordinary navigation
returns the same cached checkpoint; stale revision-token actions are rejected. Restart
with dirty branches requires explicit checkpoint selection, not silent latest-file
selection or abandonment. Source freshness is a separate optional fact **at the last
explicit Refresh**; resolving translation wording does not turn known source staleness
into a current-source claim. Unknown freshness is not reported as current.

Desktop commands, editor widgets/debounce, structural reconciliation, and save-before-
Git orchestration are not wired by this slice. Core checkpoint/Refresh APIs do not
imply that the bilingual editor is already available.

### Source structural review (read-only)

`SourceStructureManager` builds a deterministic preview from an existing Refresh
review, its checkpoint's validated full-source ranges, and persisted chapter IDs.
It exposes exact-evidence matches, new sections, unresolved old IDs/new sections,
and separate source/saved/pending wording with acceptance evidence. No provisional
new UUID becomes an identity merely by opening a preview.

Explicit correspondence planning requires every new source section once in order,
assigned to a unique known old identity or explicitly new. All unused old identities
are retained separately; no choice implicitly duplicates, merges, or removes wording.
The plan is bound to the Refresh review ID, checkpoint revision, and observed source
hash. Current checkpoint, saved state, and external manuscript are checked under the
book lock. Plans are read-only observations, not future write authorization: any
adoption API must revalidate its inputs at publication.

Source observations remain pinned to the last explicit Refresh. This is intentionally
not a claim that the live source has remained unchanged. An intervening live source
edit enters the workspace only through another Refresh.

This slice introduces no files or schema changes and does not persist correspondence
choices. `chapters.json` remains the captured editorial baseline; plans do not change
source coverage, acceptance, publication order/text, or checkpoint state. Durable
structural adoption is a separate explicit action, described below.

### Explicit source-structure adoption

Adoption is distinct from preview/plan and requires a current immutable Refresh review,
a settled (not dirty) checkpoint, unchanged saved state, and no competing external
translation manuscript. Pending/competing translation edits must be saved or explicitly
resolved first. The source stays pinned to that Refresh observation, not a newer live
source read. New local/saved/external-translation revisions invalidate the adoption.

Version-1 `chapters.json` has optional fail-closed extensions:

- `source_structure`: the adopted observation's `review_id`, full-source snapshot,
  ordered active `chapters`, and `retained` descriptors. Each descriptor records stable
  ID, kind/heading, exact section snapshot, and its full observed manuscript snapshot.
  Full context matters for Markdown references defined outside a section. Retained
  descriptors keep their last observation, not an invented position in the new source.
- `chapters[].captured_manuscript`: absent on original chapters (their captured full
  source is still the existing top-level `source`). Newly inserted untranslated chapters
  capture the observed full manuscript here. Existing chapters' captured source,
  manuscript reference, working text, and acceptance history do not change on adoption.

The top-level `source` is **not replaced by the observed source**. Observed correspondence
and translation coverage are distinct. Accepting an old chapter's wording records its
old captured source; it cannot clear the difference from newly observed wording.
New chapters begin empty and unaccepted; accepting them later uses their own capture.
Reopening exposes observed source text and retained/source-difference facts separately
from the captured translation baseline. Ordinary save/accept/translation-resolution
cannot silently change an adopted structure.

SourceStructureEngine validates explicit assignments into correspondence/retention sets.
EditorialTransitionEngine constructs the new state and snapshots: active chapters in
assignment order, then unassigned chapters in prior publication order. All prior wording
remains in the publication; retaining a chapter is not permission to delete it. New
sections get caller-allocated fresh IDs and empty text, never copied source or duplicated
translation. Repeated adoption may restore a retained identity explicitly.

Managers compose those two engine calls under the existing resource-owned lease, then
use snapshots → intent → manuscript → manifest → checkpoint advancement. Stores see
the flat engine-computed chapter order and hash-verified references, not retention rules.
The existing three crash windows and stale-checkpoint recovery contract apply unchanged.
Immutable local Refresh records retain earlier choices/baselines; local retention keeps
the local snapshots those records name.

Optional fields are omitted from untouched legacy records, which reopen unchanged.
New readers validate both shapes; older builds reject the unfamiliar fields rather than
misreading adopted chapters. No new files, database, live source watching, AI calls,
narrow translation updates, removal of retained wording, or coverage advancement are
introduced. Desktop adoption controls remain to be wired.

## Evidence

`iriebook/tests/translation_storage.rs` covers moved sources, distinct same-language
editions, stale/concurrent saves, live locks, interrupted-write leftovers, malformed
and unsupported manifests, symlink rejection, role separation, and a real Git clone
that retains identities while excluding machine-local writer artifacts.
