//! The connection editor reloads through the facade on every mutation, and never caches
//! settings or holds a secret.

use iriebook::resource_access::translation_connections::{
    ConnectionRecord, CredentialState, CredentialVault, TranslationConnections,
};
use iriebook::resource_access::translation_providers::ProviderKind;
use iriebook_ui_common::translation_connections::{
    self as editor, ConnectionCapabilitiesView, ConnectionDraft,
};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct MemoryVault {
    secrets: Mutex<std::collections::HashMap<String, String>>,
    broken: bool,
}

impl CredentialVault for MemoryVault {
    fn store(&self, account: &str, secret: &str) -> Result<(), String> {
        if self.broken {
            return Err("keyring locked".into());
        }
        self.secrets
            .lock()
            .unwrap()
            .insert(account.into(), secret.into());
        Ok(())
    }

    fn retrieve(&self, account: &str) -> Result<Option<String>, String> {
        if self.broken {
            return Err("keyring locked".into());
        }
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

fn draft(name: &str) -> ConnectionDraft {
    ConnectionDraft {
        id: None,
        name: name.into(),
        kind: "open_router".into(),
        base_url: "https://openrouter.ai/api/v1".into(),
        model: "anthropic/claude".into(),
        capabilities: ConnectionCapabilitiesView {
            model_discovery: true,
            structured_output: true,
            cancellation: true,
            usage_reporting: true,
        },
        context_window: None,
        reasoning_effort: None,
        api_key: None,
    }
}

#[test]
fn every_edit_reloads_and_saves_against_the_revision_it_read() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let first = editor::load(&facade).unwrap();
    let second = editor::upsert(&facade, draft("Primary"), &first.revision).unwrap();
    assert_ne!(second.revision, first.revision);
    assert_eq!(second.connections.len(), 1);

    // Reusing the revision the second view replaced is a stale write and must be refused.
    let error = editor::upsert(&facade, draft("Intruder"), &first.revision).unwrap_err();
    assert!(
        error.to_string().contains("reload before saving"),
        "{error}"
    );
    let fresh = editor::load(&facade).unwrap();
    assert_eq!(fresh.connections.len(), 1, "the stale write must not apply");
    assert_eq!(fresh.connections[0].name, "Primary");
}

#[test]
fn two_windows_cannot_silently_overwrite_each_other() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let window_a = editor::load(&facade).unwrap();
    let window_b = editor::load(&facade).unwrap();
    let after_a = editor::upsert(&facade, draft("From A"), &window_a.revision).unwrap();
    // B still holds the pre-A revision.
    assert!(editor::upsert(&facade, draft("From B"), &window_b.revision).is_err());
    // B reloads and succeeds.
    let refreshed = editor::load(&facade).unwrap();
    assert_eq!(refreshed.revision, after_a.revision);
    let after_b = editor::upsert(&facade, draft("From B"), &refreshed.revision).unwrap();
    assert_eq!(after_b.connections.len(), 2);
}

#[test]
fn a_secret_is_never_part_of_the_view() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = editor::upsert(
        &facade,
        draft("Primary"),
        &editor::load(&facade).unwrap().revision,
    )
    .unwrap();
    let id = created.connections[0].id.clone();
    assert_eq!(created.connections[0].credential, "absent");

    let with_secret = editor::store_secret(&facade, &id, "sk-live-secret").unwrap();
    assert_eq!(with_secret.connections[0].credential, "present");
    let rendered = serde_json::to_string(&with_secret).unwrap();
    assert!(!rendered.contains("sk-live-secret"), "{rendered}");

    let cleared = editor::clear_secret(&facade, &id).unwrap();
    assert_eq!(cleared.connections[0].credential, "absent");
}

#[test]
fn a_typed_key_is_stored_with_the_connection_and_never_rendered_back() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let mut typed = draft("OpenCode Go");
    typed.kind = "open_code_go".into();
    typed.base_url = "https://opencode.ai/inference/go/openai/v1".into();
    typed.model = "deepseek-v4.1-flash".into();
    typed.api_key = Some("sk-go-live-secret".into());

    let saved = editor::upsert(&facade, typed, &editor::load(&facade).unwrap().revision).unwrap();

    assert_eq!(saved.connections[0].credential, "present");
    let rendered = serde_json::to_string(&saved).unwrap();
    assert!(!rendered.contains("sk-go-live-secret"), "{rendered}");
    assert!(!format!("{saved:?}").contains("sk-go-live-secret"));
}

#[tokio::test]
async fn discovery_needs_a_key_when_the_provider_requires_one() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let error = editor::discover_models(&facade, &draft("No key"))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("needs an API key"), "{error}");
}

#[test]
fn an_unavailable_keyring_is_reported_as_unavailable_not_absent() {
    let root = tempfile::tempdir().unwrap();
    let broken = Arc::new(MemoryVault {
        broken: true,
        ..MemoryVault::default()
    });
    let facade = facade_with(root.path(), broken);
    let created = editor::upsert(
        &facade,
        draft("Primary"),
        &editor::load(&facade).unwrap().revision,
    )
    .unwrap();
    assert_eq!(created.connections[0].credential, "unavailable");
}

#[test]
fn roles_must_reference_an_existing_connection_and_are_cleared_on_removal() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = editor::upsert(
        &facade,
        draft("Primary"),
        &editor::load(&facade).unwrap().revision,
    )
    .unwrap();
    let id = created.connections[0].id.clone();

    assert!(
        editor::set_role(
            &facade,
            "translator",
            Some("not-a-real-id"),
            &created.revision
        )
        .is_err()
    );
    let assigned = editor::set_role(&facade, "translator", Some(&id), &created.revision).unwrap();
    assert_eq!(assigned.roles.translator.as_deref(), Some(id.as_str()));

    let removed = editor::remove(&facade, &id, &assigned.revision).unwrap();
    assert!(removed.connections.is_empty());
    assert!(
        removed.roles.translator.is_none(),
        "a removed connection must not stay assigned"
    );
}

#[test]
fn a_draft_naming_a_vanished_connection_does_not_silently_create_one() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let mut stale = draft("Ghost");
    stale.id =
        Some(iriebook::resource_access::translation_connections::ConnectionId::new().to_string());
    let error =
        editor::upsert(&facade, stale, &editor::load(&facade).unwrap().revision).unwrap_err();
    assert!(error.to_string().contains("no longer exists"), "{error}");
    assert!(editor::load(&facade).unwrap().connections.is_empty());
}

#[test]
fn the_view_reports_declared_capabilities_from_the_record() {
    let root = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::default());
    let facade = facade_with(root.path(), vault);
    let mut local = draft("Local");
    local.kind = "open_ai_compatible".into();
    local.base_url = "http://localhost:1234/v1".into();
    local.model = "local-model".into();
    local.capabilities.structured_output = false;
    let created = editor::upsert(&facade, local, &editor::load(&facade).unwrap().revision).unwrap();
    assert_eq!(created.connections[0].kind, "open_ai_compatible");
    assert!(!created.connections[0].capabilities.structured_output);
    assert_eq!(created.connections[0].model, "local-model");
}

#[test]
fn a_deterministic_connection_is_offered_with_its_real_capabilities() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let settings = facade.load().unwrap();
    let mut record = ConnectionRecord::new("Offline", ProviderKind::Deterministic);
    record.model = "deterministic/echo".into();
    let mut updated = settings.clone();
    updated.connections.push(record);
    let saved = facade.save(&settings, &updated).unwrap();
    assert_eq!(saved.connections[0].kind, ProviderKind::Deterministic);
    assert!(!saved.connections[0].capabilities.usage_reporting);
    assert_eq!(
        facade.credential_state(saved.connections[0].id),
        CredentialState::Absent
    );
}

#[test]
fn a_declared_context_window_is_part_of_the_record_and_survives_a_reload() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let mut declared = draft("Large window");
    declared.context_window = Some(128_000);
    let created =
        editor::upsert(&facade, declared, &editor::load(&facade).unwrap().revision).unwrap();
    assert_eq!(created.connections[0].context_window, Some(128_000));
    // A reload reads the same declaration; it is not re-derived from capabilities.
    assert_eq!(
        editor::load(&facade).unwrap().connections[0].context_window,
        Some(128_000)
    );

    // An omitted endpoint is the kind's own default, not a table in the presentation layer.
    assert_eq!(
        created.connections[0].base_url,
        "https://openrouter.ai/api/v1"
    );
}

#[test]
fn an_undeclared_window_stays_absent_rather_than_being_guessed() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = editor::upsert(
        &facade,
        draft("No window"),
        &editor::load(&facade).unwrap().revision,
    )
    .unwrap();
    assert_eq!(created.connections[0].context_window, None);
}

#[test]
fn a_first_connection_only_needs_a_provider_and_a_name() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let mut minimal = draft("Just works");
    minimal.model = String::new();
    minimal.base_url = String::new();
    minimal.reasoning_effort = None;
    minimal.context_window = None;

    let created =
        editor::upsert(&facade, minimal, &editor::load(&facade).unwrap().revision).unwrap();
    let connection = &created.connections[0];
    assert_eq!(connection.model, "~deepseek/deepseek-flash-latest");
    assert_eq!(connection.base_url, "https://openrouter.ai/api/v1");
    assert_eq!(
        connection.context_window, None,
        "the domain fallback answers"
    );
}

#[test]
fn the_offline_kind_defaults_to_its_own_model() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let mut offline = draft("Offline");
    offline.kind = "deterministic".into();
    offline.model = String::new();
    offline.base_url = String::new();
    let created =
        editor::upsert(&facade, offline, &editor::load(&facade).unwrap().revision).unwrap();
    assert_eq!(created.connections[0].model, "deterministic/echo");
}

/// One saved connection that declares every tunable setting, plus a stored secret, so a
/// duplicate has something to copy.
fn declared_connection(facade: &TranslationConnections) -> editor::ConnectionSettingsView {
    let mut varied = draft("Primary");
    varied.context_window = Some(128_000);
    varied.reasoning_effort = Some("high".into());
    varied.capabilities.cancellation = false;
    varied.api_key = Some("sk-primary".into());
    editor::upsert(facade, varied, &editor::load(facade).unwrap().revision).unwrap()
}

fn copy_of<'a>(
    view: &'a editor::ConnectionSettingsView,
    original: &str,
) -> &'a editor::ConnectionView {
    view.connections
        .iter()
        .find(|connection| connection.id != original)
        .expect("the duplicate is in the returned view")
}

#[test]
fn duplicating_keeps_every_declared_setting_under_a_new_identity() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = declared_connection(&facade);
    let original = created.connections[0].clone();
    let assigned =
        editor::set_role(&facade, "translator", Some(&original.id), &created.revision).unwrap();

    let duplicated = editor::duplicate(&facade, &original.id, &assigned.revision).unwrap();

    assert_eq!(duplicated.connections.len(), 2);
    let copy = copy_of(&duplicated, &original.id);
    assert_ne!(copy.id, original.id);
    assert_eq!(copy.name, "Primary (copy)");
    assert_eq!(copy.kind, original.kind);
    assert_eq!(copy.base_url, original.base_url);
    assert_eq!(copy.model, original.model);
    assert_eq!(copy.context_window, original.context_window);
    assert_eq!(copy.reasoning_effort, original.reasoning_effort);
    assert_eq!(
        copy.capabilities.cancellation,
        original.capabilities.cancellation
    );
    // The original is untouched, and the translator role still names it: a copy is a
    // candidate, not a silent reassignment of assigned work.
    assert_eq!(duplicated.connections[0].id, original.id);
    assert_eq!(duplicated.roles.translator.as_deref(), Some(original.id.as_str()));
    assert_ne!(duplicated.revision, assigned.revision);
}

#[test]
fn duplicating_carries_the_stored_credential_to_the_copy() {
    let root = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::default());
    let facade = facade_with(root.path(), vault.clone());
    let created = declared_connection(&facade);
    let original = created.connections[0].clone();
    assert_eq!(original.credential, "present");

    let duplicated = editor::duplicate(&facade, &original.id, &created.revision).unwrap();

    let copy = copy_of(&duplicated, &original.id);
    assert_eq!(copy.credential, "present");
    // The secret stays in the vault, keyed by the new identity; it never enters the view.
    assert_eq!(
        vault
            .secrets
            .lock()
            .unwrap()
            .get(&copy.id)
            .map(String::as_str),
        Some("sk-primary")
    );
    assert_eq!(
        facade.credential_state(original.id.as_str().try_into().unwrap()),
        CredentialState::Present
    );
}

#[test]
fn duplicating_works_when_the_credential_store_cannot_answer() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(
        root.path(),
        Arc::new(MemoryVault {
            broken: true,
            ..Default::default()
        }),
    );
    let mut plain = draft("Primary");
    plain.context_window = Some(64_000);
    let created = editor::upsert(&facade, plain, &editor::load(&facade).unwrap().revision).unwrap();
    let original = created.connections[0].clone();
    assert_eq!(original.credential, "unavailable");

    let duplicated = editor::duplicate(&facade, &original.id, &created.revision).unwrap();

    // Duplication already succeeded by the time the secret is copied, so an unavailable store
    // must not describe a saved record as a failed command. The copy reports the same state.
    let copy = copy_of(&duplicated, &original.id);
    assert_eq!(copy.credential, "unavailable");
    assert_eq!(copy.context_window, original.context_window);
}

#[test]
fn duplicating_refuses_a_stale_revision_or_a_vanished_connection() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = declared_connection(&facade);
    let original = created.connections[0].clone();

    let stale = editor::duplicate(&facade, &original.id, "an-older-revision").unwrap_err();
    assert!(stale.to_string().contains("reload before saving"), "{stale}");

    let vanished =
        iriebook::resource_access::translation_connections::ConnectionId::new().to_string();
    let gone = editor::duplicate(&facade, &vanished, &created.revision).unwrap_err();
    assert!(gone.to_string().contains("no longer exists"), "{gone}");

    assert_eq!(editor::load(&facade).unwrap().connections.len(), 1);
}

#[test]
fn repeated_duplicates_are_named_so_two_rows_can_be_told_apart() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let created = declared_connection(&facade);
    let original = created.connections[0].clone();

    let second = editor::duplicate(&facade, &original.id, &created.revision).unwrap();
    assert_eq!(copy_of(&second, &original.id).name, "Primary (copy)");
    let third = editor::duplicate(&facade, &original.id, &second.revision).unwrap();

    let names: Vec<&str> = third
        .connections
        .iter()
        .map(|connection| connection.name.as_str())
        .collect();
    assert!(names.contains(&"Primary"));
    assert!(names.contains(&"Primary (copy)"));
    assert!(names.contains(&"Primary (copy 2)"));
}

#[test]
fn a_reasoning_effort_outside_the_declared_set_is_refused_at_save() {
    let root = tempfile::tempdir().unwrap();
    let facade = facade_with(root.path(), Arc::new(MemoryVault::default()));
    let mut typed = draft("Typo");
    typed.reasoning_effort = Some("hihg".into());
    let error =
        editor::upsert(&facade, typed, &editor::load(&facade).unwrap().revision).unwrap_err();
    assert!(
        error.to_string().contains("Unknown reasoning effort"),
        "{error}"
    );
}
