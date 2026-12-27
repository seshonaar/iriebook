//! Machine-local translation connections.
//!
//! A connection record describes how *this machine* reaches a service: endpoint, default
//! model and declared capabilities. Secrets live in the OS keyring and are referenced by
//! connection identity, never stored in the record. Nothing here is ever written inside a
//! book folder, so connection configuration cannot travel with a repository.

use crate::{
    resource_access::{
        credential_storage::CredentialStore, translation_provider::ProviderCapabilities,
        translation_providers::ProviderKind,
    },
    utilities::chapter_operations::ReasoningEffort,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

/// Pre-release format. Adding a field still bumps it: the version is a statement about the
/// shape, and `deny_unknown_fields` is a corruption guard rather than a compatibility promise.
pub const CONNECTIONS_FORMAT_VERSION: u32 = 3;
const FILE: &str = "connections.json";

/// Stable connection identity. A record may be renamed or repointed; its identity does not move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConnectionId(Uuid);

impl ConnectionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for ConnectionId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for ConnectionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl TryFrom<&str> for ConnectionId {
    type Error = anyhow::Error;

    fn try_from(value: &str) -> Result<Self> {
        let id = Uuid::parse_str(value)
            .map_err(|_| anyhow::anyhow!("Invalid connection identity: {value:?}"))?;
        ensure!(!id.is_nil(), "Connection identity must not be nil");
        Ok(Self(id))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionRecord {
    pub id: ConnectionId,
    pub name: String,
    pub kind: ProviderKind,
    pub base_url: String,
    pub model: String,
    /// Declared, editable per connection because compatible servers genuinely differ.
    pub capabilities: ProviderCapabilities,
    /// The model's context window, when this machine knows it. Declared rather than discovered:
    /// planning uses it, and an unknown window falls back to the domain preset instead of
    /// probing by sending an oversized request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    /// How much internal reasoning the model should spend, when the endpoint supports it.
    /// Declared rather than assumed: an unset value means the endpoint's default, and a
    /// reasoning model's default can consume the whole output reservation before translating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<ReasoningEffort>,
}

impl ConnectionRecord {
    pub fn new(name: &str, kind: ProviderKind) -> Self {
        Self {
            id: ConnectionId::new(),
            name: name.into(),
            kind,
            base_url: kind.default_base_url().into(),
            model: String::new(),
            capabilities: kind.default_capabilities(),
            context_window: None,
            reasoning_effort: None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(!self.name.trim().is_empty(), "A connection needs a name");
        ensure!(!self.model.trim().is_empty(), "A connection needs a model");
        if self.kind == ProviderKind::Deterministic {
            return Ok(());
        }
        ensure!(
            self.base_url.starts_with("http://") || self.base_url.starts_with("https://"),
            "A connection endpoint must be an http(s) URL"
        );
        ensure!(
            !self.base_url.contains('@'),
            "A connection endpoint must not embed credentials"
        );
        Ok(())
    }
}

/// Which connection each role uses. Roles are separate because they are different jobs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleDefaults {
    pub translator: Option<ConnectionId>,
    pub assessor: Option<ConnectionId>,
    /// Legacy retired knowledge-review role. Kept only so older settings files still load;
    /// no current operation resolves a connection through it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge: Option<ConnectionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionSettings {
    pub format_version: u32,
    pub revision: Uuid,
    pub connections: Vec<ConnectionRecord>,
    pub roles: RoleDefaults,
}

impl Default for ConnectionSettings {
    fn default() -> Self {
        Self {
            format_version: CONNECTIONS_FORMAT_VERSION,
            // Nil means "no file has been written yet", so a first save cannot look stale.
            revision: Uuid::nil(),
            connections: Vec::new(),
            roles: RoleDefaults::default(),
        }
    }
}

impl ConnectionSettings {
    /// Version 1 is readable: the only change in 2 is an optional declared window, so a
    /// settings file written by an earlier build keeps working. A newer version is refused,
    /// because guessing a shape this build does not know is how corruption gets written back.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=CONNECTIONS_FORMAT_VERSION).contains(&self.format_version),
            "Unsupported connections format {}; this build understands up to {}",
            self.format_version,
            CONNECTIONS_FORMAT_VERSION
        );
        for connection in &self.connections {
            connection.validate()?;
        }
        let mut ids = std::collections::HashSet::new();
        for connection in &self.connections {
            ensure!(
                ids.insert(connection.id),
                "Connection identities must be unique"
            );
        }
        for id in [
            self.roles.translator,
            self.roles.assessor,
            self.roles.knowledge,
        ]
        .into_iter()
        .flatten()
        {
            ensure!(
                self.connections
                    .iter()
                    .any(|connection| connection.id == id),
                "A role names a connection that does not exist"
            );
        }
        Ok(())
    }

    pub fn find(&self, id: ConnectionId) -> Option<&ConnectionRecord> {
        self.connections
            .iter()
            .find(|connection| connection.id == id)
    }
}

/// What the machine can say about one connection's credential. Three states, because
/// "absent" and "unavailable" lead a user to different actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialState {
    Present,
    Absent,
    Unavailable,
}

/// Secret storage boundary. The keyring implementation is the production one; tests supply an
/// in-memory vault, so the facade is exercised without touching the OS keyring.
pub trait CredentialVault: Send + Sync {
    fn store(&self, account: &str, secret: &str) -> Result<(), String>;
    /// `Ok(None)` means "no secret stored", which may be legitimate. `Err` means the store
    /// itself is unavailable, which is a different fact and must not be flattened into
    /// "no credential" - that would surface later as a provider 401.
    fn retrieve(&self, account: &str) -> Result<Option<String>, String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

/// Production vault. The lookup is a function pointer so the adapter's mapping can be tested
/// with a failing source; the mapping itself never goes through `has()`, which collapses
/// "absent" and "unavailable" by design.
pub struct KeyringVault {
    lookup: fn(&str) -> Result<Option<String>, String>,
}

impl Default for KeyringVault {
    fn default() -> Self {
        Self {
            lookup: keyring_lookup,
        }
    }
}

impl KeyringVault {
    pub fn new() -> Self {
        Self::default()
    }
}

fn keyring_lookup(account: &str) -> Result<Option<String>, String> {
    CredentialStore::retrieve_provider_secret_optional(account).map_err(|error| error.to_string())
}

impl CredentialVault for KeyringVault {
    fn store(&self, account: &str, secret: &str) -> Result<(), String> {
        CredentialStore::store_provider_secret(account, secret).map_err(|error| error.to_string())
    }

    fn retrieve(&self, account: &str) -> Result<Option<String>, String> {
        (self.lookup)(account)
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        CredentialStore::delete_provider_secret(account).map_err(|error| error.to_string())
    }
}

/// The core facade. The UI edits connections only through these methods, so the file layout
/// and secret handling stay below the boundary.
pub struct TranslationConnections {
    root: PathBuf,
    vault: Arc<dyn CredentialVault>,
}

impl TranslationConnections {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self::with_vault(root, Arc::new(KeyringVault::new()))
    }

    pub fn with_vault(root: impl Into<PathBuf>, vault: Arc<dyn CredentialVault>) -> Self {
        Self {
            root: root.into(),
            vault,
        }
    }

    fn path(&self) -> PathBuf {
        self.root.join(FILE)
    }

    pub fn load(&self) -> Result<ConnectionSettings> {
        let path = self.path();
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(ConnectionSettings::default())
            }
            Err(error) => Err(error.into()),
            Ok(metadata) => {
                ensure!(
                    metadata.file_type().is_file(),
                    "Connection settings must be a regular file: {}",
                    path.display()
                );
                let bytes = fs::read(&path)?;
                let mut settings: ConnectionSettings = serde_json::from_slice(&bytes)
                    .with_context(|| format!("Invalid connection settings: {}", path.display()))?;
                settings.validate()?;
                // Normalise a file written before the declared window existed. Nothing is
                // rewritten here: the next save carries the current version.
                settings.format_version = CONNECTIONS_FORMAT_VERSION;
                Ok(settings)
            }
        }
    }

    /// Replace the settings, refusing a stale writer so two windows cannot silently clobber
    /// each other's connections.
    pub fn save(
        &self,
        expected: &ConnectionSettings,
        updated: &ConnectionSettings,
    ) -> Result<ConnectionSettings> {
        updated.validate()?;
        let current = self.load()?;
        ensure!(
            current.revision == expected.revision,
            "Connection settings changed since they were loaded; reload before saving"
        );
        let mut next = updated.clone();
        next.revision = Uuid::new_v4();
        fs::create_dir_all(&self.root)?;
        let mut bytes = serde_json::to_vec_pretty(&next)?;
        bytes.push(b'\n');
        let temporary = self.root.join(format!(".{FILE}.tmp-{}", Uuid::new_v4()));
        fs::write(&temporary, &bytes)?;
        fs::rename(&temporary, self.path())?;
        Ok(next)
    }

    pub fn store_secret(&self, id: ConnectionId, secret: &str) -> Result<()> {
        self.vault
            .store(&id.to_string(), secret)
            .map_err(anyhow::Error::msg)
    }

    /// Never throws: a broken store is reported as `Unavailable`, which the UI can show
    /// without pretending the user has no credential.
    pub fn credential_state(&self, id: ConnectionId) -> CredentialState {
        match self.vault.retrieve(&id.to_string()) {
            Ok(Some(_)) => CredentialState::Present,
            Ok(None) => CredentialState::Absent,
            Err(_) => CredentialState::Unavailable,
        }
    }

    pub fn delete_secret(&self, id: ConnectionId) -> Result<()> {
        self.vault
            .delete(&id.to_string())
            .map_err(anyhow::Error::msg)
    }

    /// Copy one identity's credential onto another, so a duplicated connection reaches the same
    /// account without the user retyping a secret this machine already holds. The secret never
    /// leaves the facade.
    ///
    /// A store that cannot answer copies nothing and reports nothing: duplication already
    /// succeeded, so failing here would describe a saved record as a failed command. The copy's
    /// row then shows the same credential state as the original, which is the fact to act on.
    pub fn copy_credential(&self, from: ConnectionId, to: ConnectionId) {
        let Ok(Some(secret)) = self.vault.retrieve(&from.to_string()) else {
            return;
        };
        let _ = self.vault.store(&to.to_string(), &secret);
    }

    /// Resolve one connection into everything an adapter needs. The adapter receives this; it
    /// never reads the settings or the keyring itself.
    /// Resolve an explicit connection or one role default, then compose it. The role
    /// resolver is supplied by the caller so each role keeps its own fallback rule.
    pub fn compose_for(
        &self,
        connection: Option<&str>,
        role: impl FnOnce(&ConnectionSettings) -> Option<ConnectionId>,
        missing: &str,
    ) -> Result<crate::resource_access::translation_providers::ProviderConfig> {
        let settings: ConnectionSettings = self.load()?;
        let id = match connection {
            Some(id) => ConnectionId::try_from(id)?,
            None => role(&settings).with_context(|| missing.to_owned())?,
        };
        self.compose(&settings, id)
    }

    pub fn compose(
        &self,
        settings: &ConnectionSettings,
        id: ConnectionId,
    ) -> Result<crate::resource_access::translation_providers::ProviderConfig> {
        let record = settings
            .find(id)
            .context("That connection does not exist")?;
        record.validate()?;
        let credential = if record.kind == ProviderKind::Deterministic {
            None
        } else {
            let secret = self
                .vault
                .retrieve(&id.to_string())
                .map_err(|error| {
                    anyhow::anyhow!(
                        "The credential store is unavailable, so this connection cannot be used: {error}"
                    )
                })?;
            if record.kind.requires_credential() {
                ensure!(
                    secret
                        .as_ref()
                        .is_some_and(|secret| !secret.trim().is_empty()),
                    "This connection needs a stored credential before any request is made"
                );
            }
            secret
        };
        Ok(
            crate::resource_access::translation_providers::ProviderConfig {
                kind: record.kind,
                base_url: record.base_url.clone(),
                model: record.model.clone(),
                credential,
                capabilities: record.capabilities,
                context_window: record.context_window,
                reasoning_effort: record.reasoning_effort,
            },
        )
    }
}

/// Directory where machine-local connection settings live. Deliberately independent of any
/// book: a repository must never carry this file.
pub fn machine_root() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".iriebook"))
}

pub fn is_inside_book(settings_root: &Path, book_root: &Path) -> bool {
    settings_root.starts_with(book_root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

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

    #[test]
    fn a_connection_record_never_contains_its_secret() {
        let root = tempfile::tempdir().unwrap();
        let vault = Arc::new(MemoryVault::default());
        let facade = TranslationConnections::with_vault(root.path(), vault);
        let mut settings = facade.load().unwrap();
        let mut record = ConnectionRecord::new("OpenRouter", ProviderKind::OpenRouter);
        record.model = "anthropic/claude".into();
        let id = record.id;
        settings.connections.push(record);
        let saved = facade.save(&settings, &settings).unwrap();
        facade.store_secret(id, "sk-secret-value").unwrap();

        let on_disk = fs::read_to_string(root.path().join(FILE)).unwrap();
        assert!(!on_disk.contains("sk-secret-value"));
        assert!(on_disk.contains("anthropic/claude"));

        let composed = facade.compose(&saved, id).unwrap();
        assert_eq!(composed.credential.as_deref(), Some("sk-secret-value"));
        assert_eq!(composed.model, "anthropic/claude");
    }

    #[test]
    fn a_stale_writer_cannot_replace_newer_connections() {
        let root = tempfile::tempdir().unwrap();
        let facade =
            TranslationConnections::with_vault(root.path(), Arc::new(MemoryVault::default()));
        let initial = facade.load().unwrap();
        let mut first = initial.clone();
        let mut a = ConnectionRecord::new("A", ProviderKind::OpenRouter);
        a.model = "example/model".into();
        first.connections.push(a);
        let saved = facade.save(&initial, &first).unwrap();
        let mut second = saved.clone();
        let mut b = ConnectionRecord::new("B", ProviderKind::OpenAiCompatible);
        b.model = "local/model".into();
        second.connections.push(b);
        facade.save(&saved, &second).unwrap();
        // The original expectation is now stale.
        assert!(facade.save(&initial, &first).is_err());
    }

    #[test]
    fn an_endpoint_carrying_credentials_is_refused() {
        let mut record = ConnectionRecord::new("local", ProviderKind::OpenAiCompatible);
        record.model = "local".into();
        record.base_url = "https://user:pass@example.com/v1".into();
        assert!(record.validate().is_err());
        record.base_url = "https://example.com/v1".into();
        assert!(record.validate().is_ok());
    }

    #[test]
    fn roles_must_name_existing_connections() {
        let mut settings = ConnectionSettings::default();
        settings.roles.translator = Some(ConnectionId::new());
        assert!(settings.validate().is_err());
    }

    #[test]
    fn the_deterministic_connection_needs_no_endpoint_or_secret() {
        let root = tempfile::tempdir().unwrap();
        let facade =
            TranslationConnections::with_vault(root.path(), Arc::new(MemoryVault::default()));
        let settings = facade.load().unwrap();
        let mut record = ConnectionRecord::new("Offline", ProviderKind::Deterministic);
        record.model = "deterministic/echo".into();
        record.base_url.clear();
        let id = record.id;
        let mut with_record = settings.clone();
        with_record.connections.push(record);
        let saved = facade.save(&settings, &with_record).unwrap();
        let composed = facade.compose(&saved, id).unwrap();
        assert!(composed.credential.is_none());
    }

    #[test]
    fn settings_are_machine_local_not_book_local() {
        let home = Path::new("/home/someone");
        let book = Path::new("/home/someone/work/novel");
        let settings_root = machine_root().unwrap_or_else(|| home.join(".iriebook"));
        assert!(!is_inside_book(&settings_root, book));
        assert!(is_inside_book(book, book));
    }
}

#[cfg(test)]
mod vault_distinction_tests {
    use super::*;
    use std::sync::Mutex;

    struct UnavailableVault;
    impl CredentialVault for UnavailableVault {
        fn store(&self, _: &str, _: &str) -> Result<(), String> {
            Err("keyring locked".into())
        }
        fn retrieve(&self, _: &str) -> Result<Option<String>, String> {
            Err("keyring locked".into())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Err("keyring locked".into())
        }
    }

    struct EmptyVault(Mutex<std::collections::HashMap<String, String>>);
    impl CredentialVault for EmptyVault {
        fn store(&self, account: &str, secret: &str) -> Result<(), String> {
            self.0.lock().unwrap().insert(account.into(), secret.into());
            Ok(())
        }
        fn retrieve(&self, account: &str) -> Result<Option<String>, String> {
            Ok(self.0.lock().unwrap().get(account).cloned())
        }
        fn delete(&self, account: &str) -> Result<(), String> {
            self.0.lock().unwrap().remove(account);
            Ok(())
        }
    }

    fn settings_with(kind: ProviderKind) -> (ConnectionSettings, ConnectionId) {
        let mut settings = ConnectionSettings::default();
        let mut record = ConnectionRecord::new("c", kind);
        record.model = "m".into();
        if kind == ProviderKind::Deterministic {
            record.base_url.clear();
        }
        let id = record.id;
        settings.connections.push(record);
        (settings, id)
    }

    #[test]
    fn an_unavailable_credential_store_refuses_composition_rather_than_looking_empty() {
        let root = tempfile::tempdir().unwrap();
        let facade = TranslationConnections::with_vault(root.path(), Arc::new(UnavailableVault));
        let (settings, id) = settings_with(ProviderKind::OpenRouter);
        let error = facade.compose(&settings, id).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("credential store is unavailable"),
            "{error}"
        );
    }

    #[test]
    fn a_missing_credential_on_an_authenticated_kind_is_refused_before_any_request() {
        let root = tempfile::tempdir().unwrap();
        let facade =
            TranslationConnections::with_vault(root.path(), Arc::new(EmptyVault(Mutex::default())));
        let (settings, id) = settings_with(ProviderKind::OpenRouter);
        let error = facade.compose(&settings, id).unwrap_err();
        assert!(
            error.to_string().contains("needs a stored credential"),
            "{error}"
        );

        // A local server may legitimately need none.
        let (local, local_id) = settings_with(ProviderKind::OpenAiCompatible);
        assert!(
            facade
                .compose(&local, local_id)
                .unwrap()
                .credential
                .is_none()
        );
    }
}

#[cfg(test)]
mod keyring_adapter_tests {
    use super::*;

    #[test]
    fn an_unavailable_keyring_is_never_reported_as_an_empty_one() {
        let broken = KeyringVault {
            lookup: |_| Err("keyring locked".into()),
        };
        assert!(broken.retrieve("account").is_err());

        let empty = KeyringVault {
            lookup: |_| Ok(None),
        };
        assert_eq!(empty.retrieve("account").unwrap(), None);

        let present = KeyringVault {
            lookup: |_| Ok(Some("secret".into())),
        };
        assert_eq!(present.retrieve("account").unwrap(), Some("secret".into()));
    }
}
