# Library save and Git synchronization

Saving a revision commits the library workspace. When the configured remote has
available credentials from a remote credential provider, Save commits and pushes
to that remote. Otherwise the workspace operates as local revision control: Save
commits locally and never attempts a push, and the action is labelled
**Save revision**. The save staging and commit steps use the native `git` CLI.

## Local revision control

A library does not need a connected account or a Git remote to keep revision
history.

- If the library folder is not a Git repository yet, the first Save initializes
  a local repository there and ensures the standard `.gitignore` entries for
  `irie/` and the publication output folder (`yard/`).
- If Git has no configured identity, Save sets a repository-local fallback
  identity (`IrieBook` / `iriebook@local`). Existing configured identity is
  preserved; global configuration is never modified.
- Local commits are complete revisions. A clean local-only workspace reports a
  clean status rather than a pending push; uncommitted edits still mark it dirty
  and keep the local changes indicator visible.
- Reset Local discards uncommitted changes in both local-only and remote-backed
  workspaces.

## Get latest

Get latest is available only when the workspace has a configured remote and a
remote credential provider can authenticate that remote. In local-only mode the
action is disabled and the backend refuses it rather than attempting a network
fetch. GitHub is one remote credential adapter; remote support is selected by
the configured remote and provider credentials, not by repository or UI policy.

Get latest requires a clean working tree and refuses to pull over unsaved work.
It fetches the remote branch and, when the remote has commits not already in the
local branch, rebases local commits onto it before retrying any pending push.

## Save safety

- Save refuses to run while a Git lock or in-progress operation is present
  (rebase, merge, cherry-pick, revert, sequencer, or bisect) or while there are
  unresolved conflicts. No files or operation state are discarded.
- Staging uses `git add -A`, so new, modified, and deleted files are staged
  together while `.gitignore` rules stay in effect. File modes and symlinks are
  recorded as native Git records them.
- Commit creation uses `git commit` with the supplied commit message and the
  configured Git identity (or the repository-local fallback above). If nothing
  is staged, Save does not create an empty commit and reports "Nothing to
  commit".
- In remote mode, after committing, Save fetches the remote branch and rebases
  the local commits onto it when the remote has new commits, then pushes to the
  configured remote. If the push fails, the local commit remains pending and is
  retried by a later save or sync.
- Push goes through the configured `origin` remote, with any remote credential
  supplied to that Git process only and never stored in the remote URL. Pushing
  through `origin` updates the local remote-tracking branch so status becomes
  clean immediately after a successful push.
- Rebasing only runs when the remote branch has commits not already in the
  local branch; an already up-to-date branch or local-ahead branch is not
  rewritten.

## Rebase conflicts

When an automatic rebase stops on conflicts, IrieBook cancels it
(`git rebase --abort`) so the repository returns to its previous local state
without conflict markers or an in-progress rebase. A local commit created by
Save before the rebase remains in place as a pending push. No push is attempted.

The conflict result includes the repository path, branch, remote branch,
conflicted files, and a ready-to-paste recovery prompt. The desktop UI opens a
dialog with that prompt in selectable text and a copy button so it can be handed
to opencode or another assistant. Recovery instructions contain the repository
path and the rebase operation; after resolving the conflict externally, retry
Save to GitHub or Get latest.
