# Translation manifest format, version 1

This is the initial M1 identity/persistence schema, not the complete editorial-state
schema. Core creation and manuscript selection use it; lineage diagnostics and the UI
are still separate work.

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

Snapshots, knowledge, assessments, acceptance, and operation/checkpoint schemas are
not implemented here. Their later multi-file transactions must publish referenced
immutable outputs before their authoritative manifest/checkpoint.

## Evidence

`iriebook/tests/translation_storage.rs` covers moved sources, distinct same-language
editions, stale/concurrent saves, live locks, interrupted-write leftovers, malformed
and unsupported manifests, symlink rejection, role separation, and a real Git clone
that retains identities while excluding machine-local writer artifacts.
