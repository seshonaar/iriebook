# Translation manifest format, version 1

This documents the M1 identity schema and the initial M2 editorial-state schema.
Assessment, knowledge, source-update coverage, and generation operations remain
future work; these formats do not imply those features are implemented.

## Files

- Original book: `.iriebook/translations/project.json`
- Translation edition: `.iriebook/translation/edition.json`
- Local writer lock and ignore rules: `.iriebook/.write.lock`, `.iriebook/.gitignore`

An original keeps its existing Markdown filename. `project.json` records
`format_version`, a UUID `source_id`, and that folder-relative `manuscript` filename.
One source manifest cannot be reused for a second manuscript in the same folder.

An edition manifest records `format_version`, UUID `edition_id`, `source_id`, its
editorial `name`, `source_language`, `target_language`, and `manuscript` filename.
Multiple editions may share a language or label; IDs distinguish them. Language tags
are case-insensitive and normalized to lowercase. Validation checks tag shape rather
than registry membership; this does not claim full BCP 47 registry validation.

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
language. The manuscript starts empty; source text and companion prose are not
silently copied. Config starts with independent publication defaults, without
source-specific replacement rules. Supported image, CSS, and font assets are copied
with relative paths intact. Hidden directories/files, `translations/`, `irie/`, and
`yard/` are excluded; arbitrary JSON/config files and Google sync links are not copied.

- Validate before writing; reject unknown fields, duplicate fields, malformed JSON,
  nil/malformed identities, unsafe manuscript paths, and unsupported versions.
- Format 1 has no predecessor migration. Older/future versions are rejected explicitly;
  never infer defaults or rewrite an unreadable manifest.
- Write a uniquely named temporary file in the same directory, flush/sync it, then
  atomically publish the manifest. Creation must not overwrite an existing manifest.
  On Unix, sync the parent directory after publication.
- Serialize cooperating writers through an OS-backed per-book advisory lock. It is
  released on process exit/crash; a leftover lock filename is not itself a live lock.
- Manifest saves compare the complete loaded baseline with current state. A stale
  save fails without replacement. Identity, source lineage, and manuscript filename
  cannot change through the edition-save API.
- Source and edition roles are mutually exclusive within one book folder.
- Incomplete `.tmp-*` files are never authoritative and are not silently deleted.
- Scoped Git ignore rules exclude local locks and temporary files, not manifests or
  future editorial snapshots. Existing scoped ignore rules are preserved.
- Reject symlinked storage components, manifests, and lock files. This is defensive
  path validation, not a sandbox against hostile concurrent filesystem replacement.

Noncooperating external editors do not acquire the advisory lock. M2 must reconcile
explicit Refresh against editor baselines; this adapter does not promise to prevent
an arbitrary external edit occurring between its comparison and atomic replacement.

Editorial snapshots and acceptance now use the transaction contract below. Knowledge,
assessments, and generation operation/checkpoint schemas are not implemented yet.

## Editorial state and immutable snapshots (M2)

Additional files inside an edition's `.iriebook/translation/`:

- `chapters.json`: format version, edition/source IDs, unique revision UUID, full
  captured source and publication-manuscript snapshot references, and ordered chapters.
- `snapshots/<sha256>.md`: exact UTF-8 content, without newline normalization or
  Markdown reserialization. References are strictly lowercase 64-digit SHA-256 hashes,
  not arbitrary relative paths. Identical source/draft/acceptance content is deduplicated.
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
the filesystem. Pure transition rules live in the translation engine. A normal save
holds the existing per-book OS lock through all phases:

1. Compare the complete loaded chapter state and canonical manuscript with their
   expected baselines. Refuse stale writers, external edits, or an existing pending
   intent. Validate edition lineage and reject malformed/unsupported state.
2. Publish every missing immutable snapshot atomically and sync it. Never replace an
   existing snapshot; verify its content hash instead. Validate full source partition,
   working-text concatenation, and every referenced acceptance snapshot.
3. Atomically publish the prepared transaction intent.
4. Atomically replace the ordinary manuscript with the prepared manuscript snapshot.
5. Atomically publish `chapters.json` last, then remove the completed intent and sync
   the directory. Old immutable outputs are never automatically pruned.

The separate `prepare`/`finish_prepared` APIs expose the real interruption boundaries,
not testing-only production mocks. On restart, a pending intent blocks ordinary opens,
edits, and acceptance until **explicit** recovery. Recovery validates all outputs and
requires the manifest to match the recorded previous or next state. Before the new
manifest has committed, the manuscript must exactly match the previous or prepared
text. After manifest commit, only the prepared text permits intent cleanup. A third
revision, missing output, invalid hash, or conflicting manifest stops recovery without
overwriting external work. Snapshots and intent remain available for inspection.

An arbitrary simultaneous noncooperating filesystem edit between the final comparison
and atomic replacement remains outside the advisory-lock guarantee. Explicit Refresh
and in-app competing-revision resolution are still required; this slice only blocks
detected external changes. Pending newer text in a failed caller must remain in its
editor session until that reconciliation is implemented. Do not treat the core save API
as a completed desktop autosave/Refresh workflow.

All committed state and snapshots travel through Git. A pending intent is also durable
and portable when an interrupted operation is shared. Locks/temp files stay excluded.
The UI must flush and settle saves before invoking the existing Save to GitHub action;
that UI orchestration is not wired by this storage slice. No credentials, connection
configuration, absolute book paths, or AI request payloads are stored here.

## Evidence

`iriebook/tests/translation_storage.rs` covers moved sources, distinct same-language
editions, stale/concurrent saves, live locks, interrupted-write leftovers, malformed
and unsupported manifests, symlink rejection, role separation, and a real Git clone
that retains identities while excluding machine-local writer artifacts.
