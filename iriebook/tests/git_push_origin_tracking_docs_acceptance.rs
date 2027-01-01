//! Acceptance for the tracked origin push / tracking status contract in
//! `docs/library-git-save.md`.

use std::fs;
use std::path::Path;

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn library_git_save_contract_documents_origin_push_tracking_and_credential_handling() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let docs = fs::read_to_string(root.join("docs/library-git-save.md"))
        .expect("read docs/library-git-save.md");
    let docs = collapsed(&docs);

    for expected in [
        "Push goes through the configured `origin` remote, with any remote credential supplied to that Git process only and never stored in the remote URL.",
        "Pushing through `origin` updates the local remote-tracking branch so status becomes clean immediately after a successful push.",
    ] {
        assert!(
            docs.contains(expected),
            "docs/library-git-save.md must document {expected:?}"
        );
    }
    assert!(
        !docs.contains("tokenized URL") && !docs.contains("token in the URL"),
        "docs/library-git-save.md must not document token-in-URL pushes"
    );
}
