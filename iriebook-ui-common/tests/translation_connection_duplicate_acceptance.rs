//! Acceptance for `ad06076` (duplicate a connection from its row menu).
//!
//! These tests pin the parts of docs/translation-connections.md that the production
//! suites leave to the returned view: the copy is written immediately, the credential
//! is a copy rather than a shared reference, and a source with no credential duplicates
//! without inventing one. The vault is a test double because credential storage is a
//! separate, already-tested adapter.

use iriebook::resource_access::translation_connections::{
    CredentialVault, TranslationConnections,
};
use iriebook_ui_common::translation_connections::{self as editor, ConnectionCapabilitiesView, ConnectionDraft};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct MemoryVault {
    secrets: Mutex<std::collections::HashMap<String, String>>,
}

impl CredentialVault for MemoryVault {
    fn store(&self, account: &str, secret: &str) -> Result<(), String> {
        self.secrets
            .lock()
            .unwrap()
            .insert(account.into(), secret.into());
        Ok(())
    }

    fn retrieve(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self.secrets.lock().unwrap().get(account).cloned())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.secrets.lock().unwrap().remove(account);
        Ok(())
    }
}

fn facade_with(root: &std::path::Path, vault: Arc<MemoryVault>) -> TranslationConnections {
    TranslationConnections::with_vault(root, vault)
}

fn draft(name: &str, api_key: Option<&str>) -> ConnectionDraft {
    ConnectionDraft {
        id: None,
        name: name.into(),
        kind: "open_router".into(),
        base_url: "https://openrouter.ai/api/v1".into(),
        model: "anthropic/claude".into(),
        capabilities: ConnectionCapabilitiesView {
            model_discovery: true,
            structured_output: true,
            cancellation: false,
            usage_reporting: true,
        },
        context_window: Some(128_000),
        reasoning_effort: Some("high".into()),
        api_key: api_key.map(str::to_string),
    }
}

fn declared_connection(facade: &TranslationConnections) -> editor::ConnectionSettingsView {
    editor::upsert(
        facade,
        draft("Primary", Some("sk-primary")),
        &editor::load(facade).unwrap().revision,
    )
    .unwrap()
}

fn copy_of<'a>(
    view: &'a editor::ConnectionSettingsView,
    original: &str,
) -> &'a editor::ConnectionView {
    view.connections
        .iter()
        .find(|connection| connection.id != original)
        .expect("the duplicate is in the view")
}

#[test]
fn the_copy_is_written_immediately_and_survives_a_fresh_read() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = declared_connection(&facade);
    let original = created.connections[0].clone();
    let assigned =
        editor::set_role(&facade, "translator", Some(&original.id), &created.revision).unwrap();

    let duplicated = editor::duplicate(&facade, &original.id, &assigned.revision).unwrap();
    let copy = copy_of(&duplicated, &original.id).clone();

    // The returned view is not enough: the record must already be on disk.
    let fresh = editor::load(&facade).unwrap();
    assert_eq!(fresh.revision, duplicated.revision);
    assert_eq!(fresh.connections.len(), 2);
    let persisted = copy_of(&fresh, &original.id);
    assert_eq!(persisted.id, copy.id);
    assert_eq!(persisted.name, "Primary (copy)");
    assert_eq!(persisted.kind, original.kind);
    assert_eq!(persisted.base_url, original.base_url);
    assert_eq!(persisted.model, original.model);
    assert_eq!(persisted.capabilities.model_discovery, original.capabilities.model_discovery);
    assert_eq!(persisted.capabilities.structured_output, original.capabilities.structured_output);
    assert_eq!(persisted.capabilities.cancellation, original.capabilities.cancellation);
    assert_eq!(persisted.capabilities.usage_reporting, original.capabilities.usage_reporting);
    assert_eq!(persisted.context_window, original.context_window);
    assert_eq!(persisted.reasoning_effort, original.reasoning_effort);
    assert_eq!(persisted.credential, "present");
    // A copy is a candidate, not a silent reassignment.
    assert_eq!(fresh.roles.translator.as_deref(), Some(original.id.as_str()));

    // Abandoning the idea leaves an unused record, removable like any other.
    let after_remove = editor::remove(&facade, &copy.id, &fresh.revision).unwrap();
    assert_eq!(after_remove.connections.len(), 1);
    assert_eq!(after_remove.connections[0].id, original.id);
    assert_eq!(after_remove.roles.translator.as_deref(), Some(original.id.as_str()));
}

#[test]
fn a_source_without_a_secret_duplicates_without_inventing_one() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = editor::upsert(
        &facade,
        draft("Primary", None),
        &editor::load(&facade).unwrap().revision,
    )
    .unwrap();
    let original = created.connections[0].clone();
    assert_eq!(original.credential, "absent");

    let duplicated = editor::duplicate(&facade, &original.id, &created.revision).unwrap();

    let copy = copy_of(&duplicated, &original.id);
    assert_eq!(copy.credential, "absent");
    assert_eq!(copy.context_window, original.context_window);
    assert_eq!(copy.reasoning_effort, original.reasoning_effort);
    assert_eq!(duplicated.connections.len(), 2);
}

#[test]
fn the_copied_credential_is_not_a_shared_reference() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = declared_connection(&facade);
    let original = created.connections[0].clone();
    let duplicated = editor::duplicate(&facade, &original.id, &created.revision).unwrap();
    let copy = copy_of(&duplicated, &original.id).clone();
    assert_eq!(copy.credential, "present");
    assert_eq!(duplicated.connections[0].credential, "present");

    // Forgetting the copy must leave the original's secret in place.
    let copy_cleared = editor::clear_secret(&facade, &copy.id).unwrap();
    assert_eq!(copy_of(&copy_cleared, &original.id).credential, "absent");
    assert_eq!(copy_cleared.connections[0].credential, "present");

    // Giving the copy its own secret, then forgetting the original, must not touch it.
    let both = editor::store_secret(&facade, &copy.id, "sk-copy").unwrap();
    assert_eq!(both.connections[0].credential, "present");
    assert_eq!(copy_of(&both, &original.id).credential, "present");

    let original_cleared = editor::clear_secret(&facade, &original.id).unwrap();
    assert_eq!(original_cleared.connections[0].credential, "absent");
    assert_eq!(
        copy_of(&original_cleared, &original.id).credential,
        "present",
        "the copy keeps its own secret after the original is forgotten"
    );
}
