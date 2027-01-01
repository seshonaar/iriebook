# Translation connections

Machine-local description of how this computer reaches a translation service, and the editor
that changes it. A connection is not book data: it never travels with a repository.

## What a connection is

A record names an identity, a visible name, a provider kind, a base URL, a model, declared
capabilities, an optional context window and an optional reasoning effort. An omitted endpoint or
model means the kind's usual one; the default lives with the kind, not in a second table in the
presentation layer.

Identity is stable. Renaming, repointing or re-tuning a connection never moves its identity, so
roles and stored credentials keep referring to the same thing.

Connections are resolved for each call from the machine-local settings. Provider and model names
stored on historical operations are informational provenance only — they describe which AI
produced an output, not a per-chapter connection setting. A provider call uses the model
configured on the active connection, and Draft with AI always takes the translator role's
current connection.

## Secrets

A secret lives in the operating system's credential store, keyed by connection identity. The
record never holds it, no view returns it, and no error message repeats it. Three credential
states are distinguished because they lead to different actions: `present`, `absent`, and
`unavailable` — a locked or broken store is not the same fact as "no credential".

## The editing path

Every write reloads the file, verifies the revision the caller rendered, applies the change and
saves against the revision it read. Nothing in the presentation layer caches settings or patches
a view optimistically: a rejected write leaves the interface showing exactly what the backend
last said. A draft that names an identity which no longer exists is a stale edit, not a silent
create.

The assessor role can also be reassigned from the compact selector beside **Review with AI** in
the chapter header. That selector uses the same revision-checked role write and never clears an
assignment; clearing remains available here in the AI Connection settings.

## Duplicate

`Duplicate` is a per-connection row action, in the same overflow menu as edit, credential and
remove.

- The copy is an ordinary new record with a new identity. It keeps every declared setting:
  kind, endpoint, model, capabilities, context window and reasoning effort.
- The copy's name is derived so two rows stay distinguishable: `Primary (copy)`, then
  `Primary (copy 2)`, and so on.
- The stored credential is copied onto the new identity when the machine can read it, so the copy
  is usable for model discovery and generation without retyping the key.
- Roles are untouched. Duplicating a connection never reassigns the translator or assessor
  job; a copy is a candidate until someone selects it.
- The copy is written immediately. Abandoning the idea leaves an unused record, removable like any
  other.
- The action does not open the editor. It adds the row; `Edit` tunes the copy through the same
  single write path as every other connection.

## Named limits

- Duplication does not deduplicate. Two records may describe the same endpoint and model; only
  their names differ.
- A credential store that cannot answer copies nothing, and duplication still succeeds, because the
  record was already saved. A copy that could not happen is not reported as a failed command; the
  copy's own row carries the state to act on.
- "The copy reports what the original reports" holds when the store cannot answer at all. If
  reading succeeds and writing the new entry fails, the copy reads `absent` while the original
  reads `present`. The boundary does not distinguish "nothing to copy" from "could not copy",
  because no caller acts on that difference yet.
- Copying a credential is not a shared reference. Forgetting the credential on the copy leaves the
  original's credential intact, and the reverse is also true.
- Removing a connection removes the record, its role assignments and its place in the settings
  file; it does not delete the credential entry. An identity's secret can outlive the identity, and
  a duplicate adds a second entry of the same shape.
- The `(copy)` suffix is saved record data, not rendered chrome. Changing the wording later is a
  migration of stored names, not a translation-file edit.
- Duplicate does not copy history: no generation operation or assessment refers to a copy
  just because it referred to the original.
