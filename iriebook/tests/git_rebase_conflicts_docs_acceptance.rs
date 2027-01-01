//! Acceptance for the tracked Git rebase-before-push and conflict recovery
//! contract in `docs/library-git-save.md`.

use std::fs;
use std::path::Path;

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn library_git_save_contract_documents_rebase_before_push_and_canceled_conflicts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let docs = fs::read_to_string(root.join("docs/library-git-save.md"))
        .expect("read docs/library-git-save.md");
    let docs = collapsed(&docs);

    for expected in [
        "Get latest requires a clean working tree and refuses to pull over unsaved work.",
        "It fetches the remote branch and, when the remote has commits not already in the local branch, rebases local commits onto it before retrying any pending push.",
        "In remote mode, after committing, Save fetches the remote branch and rebases the local commits onto it when the remote has new commits, then pushes to the configured remote.",
        "If the push fails, the local commit remains pending and is retried by a later save or sync.",
        "Rebasing only runs when the remote branch has commits not already in the local branch; an already up-to-date branch or local-ahead branch is not rewritten.",
        "When an automatic rebase stops on conflicts, IrieBook cancels it (`git rebase --abort`) so the repository returns to its previous local state without conflict markers or an in-progress rebase.",
        "A local commit created by Save before the rebase remains in place as a pending push.",
        "No push is attempted.",
        "The conflict result includes the repository path, branch, remote branch, conflicted files, and a ready-to-paste recovery prompt.",
        "The desktop UI opens a dialog with that prompt in selectable text and a copy button so it can be handed to opencode or another assistant.",
        "Recovery instructions contain the repository path and the rebase operation; after resolving the conflict externally, retry Save to GitHub or Get latest.",
    ] {
        assert!(
            docs.contains(expected),
            "docs/library-git-save.md must document {expected:?}"
        );
    }
    assert!(
        !docs.contains("Conflicts during rebase are left in place for external resolution."),
        "docs/library-git-save.md must not retain the old in-place conflict contract"
    );
}
