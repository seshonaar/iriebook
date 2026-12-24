# Library save and Git synchronization

Save to GitHub commits the library workspace and pushes it to the configured
remote. The save staging and commit steps use the native `git` CLI.

- Save refuses to run while a Git lock or in-progress operation is present
  (rebase, merge, cherry-pick, revert, sequencer, or bisect) or while there are
  unresolved conflicts. No files or operation state are discarded.
- Staging uses `git add -A`, so new, modified, and deleted files are staged
  together while `.gitignore` rules stay in effect. File modes and symlinks are
  recorded as native Git records them.
- Commit creation uses `git commit` with the supplied commit message and the
  configured Git identity. If nothing is staged, Save does not create an empty
  commit and reports "Nothing to commit".
- After committing, Save pushes to the configured remote. If the push fails,
  the local commit remains pending and is retried by a later save or sync.
- Sync requires a clean working tree and refuses to pull over unsaved work.
  Conflicts during rebase are left in place for external resolution.
