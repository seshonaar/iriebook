//! Docs contract acceptance for fresh Draft with AI connections and historical
//! provider/model provenance in docs/translation-connections.md and
//! docs/translation-editor-workflow.md.

use std::{fs, path::Path};

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn connections_and_editor_docs_document_fresh_drafts_and_provenance_only() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let connections = collapsed(
        &fs::read_to_string(root.join("docs/translation-connections.md"))
            .expect("read docs/translation-connections.md"),
    );
    let editor = collapsed(
        &fs::read_to_string(root.join("docs/translation-editor-workflow.md"))
            .expect("read docs/translation-editor-workflow.md"),
    );

    for expected in [
        "Connections are resolved for each call from the machine-local settings.",
        "Provider and model names stored on historical operations are informational provenance only",
        "A provider call uses the model configured on the active connection, and Draft with AI always takes the translator role's current connection.",
    ] {
        assert!(
            connections.contains(expected),
            "docs/translation-connections.md must document {expected:?}"
        );
    }

    for expected in [
        "It always resolves the translator role as it is at start and plans a fresh attempt with that connection; it does not reuse a cached completed or resumable attempt from the chapter.",
        "An existing live attempt is superseded (or an unresolved unknown outcome blocks with its acknowledgement rule), and the provider/model stored on historical records is informational provenance only, never the model a new provider call sends.",
        "A missing translator role refuses instead of falling back to cached text or another connection.",
    ] {
        assert!(
            editor.contains(expected),
            "docs/translation-editor-workflow.md must document {expected:?}"
        );
    }
}
