//! Framework-independent connection editor.
//!
//! Every mutation reloads through the core facade and saves against the revision it just
//! read. Nothing here caches settings: a presentation copy that outlived an operation would
//! turn the facade's revision check into decoration and give endpoint and model facts a second
//! home in the UI.

use anyhow::{Context, Result, ensure};
use iriebook::resource_access::{
    translation_connections::{
        ConnectionId, ConnectionRecord, ConnectionSettings, CredentialState, TranslationConnections,
    },
    translation_provider::{ModelDescriptor, ProviderCapabilities},
    translation_providers::{ProviderConfig, ProviderKind, build},
};
use iriebook::utilities::chapter_operations::ReasoningEffort;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct ConnectionCapabilitiesView {
    pub model_discovery: bool,
    pub structured_output: bool,
    pub cancellation: bool,
    pub usage_reporting: bool,
}

impl From<ProviderCapabilities> for ConnectionCapabilitiesView {
    fn from(capabilities: ProviderCapabilities) -> Self {
        Self {
            model_discovery: capabilities.model_discovery,
            structured_output: capabilities.structured_output,
            cancellation: capabilities.cancellation,
            usage_reporting: capabilities.usage_reporting,
        }
    }
}

impl From<ConnectionCapabilitiesView> for ProviderCapabilities {
    fn from(view: ConnectionCapabilitiesView) -> Self {
        Self {
            model_discovery: view.model_discovery,
            structured_output: view.structured_output,
            cancellation: view.cancellation,
            usage_reporting: view.usage_reporting,
        }
    }
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConnectionView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub model: String,
    pub capabilities: ConnectionCapabilitiesView,
    /// Declared model window, when this machine knows it. `None` means the domain fallback.
    pub context_window: Option<u32>,
    /// Declared reasoning effort, when this machine chooses one. `None` means the endpoint's own
    /// default, which for a reasoning model can spend the output budget before translating.
    pub reasoning_effort: Option<String>,
    /// `present`, `absent` or `unavailable`. Never the secret itself.
    pub credential: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct RoleSelectionView {
    pub translator: Option<String>,
    pub assessor: Option<String>,
    pub knowledge: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConnectionSettingsView {
    /// Pass this back on the next mutation. It is the only concurrency token the UI holds.
    pub revision: String,
    pub connections: Vec<ConnectionView>,
    pub roles: RoleSelectionView,
}

#[derive(Clone, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct ConnectionDraft {
    /// `None` creates a connection; `Some` edits that identity in place.
    pub id: Option<String>,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub model: String,
    pub capabilities: ConnectionCapabilitiesView,
    pub context_window: Option<u32>,
    pub reasoning_effort: Option<String>,
    /// Transient secret for this save or model-discovery request. It is stored in the OS
    /// keyring when present and is never written to connection settings or returned in a view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

impl std::fmt::Debug for ConnectionDraft {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectionDraft")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("capabilities", &self.capabilities)
            .field("context_window", &self.context_window)
            .field("reasoning_effort", &self.reasoning_effort)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConnectionModelView {
    pub id: String,
    pub context_window: Option<u32>,
    pub supports_structured_output: Option<bool>,
}

fn kind_from(value: &str) -> Result<ProviderKind> {
    serde_json::from_value::<ProviderKind>(Value::String(value.into()))
        .with_context(|| format!("Unknown connection kind: {value}"))
}

fn kind_to(kind: ProviderKind) -> Result<String> {
    match serde_json::to_value(kind)? {
        Value::String(value) => Ok(value),
        other => Ok(other.to_string()),
    }
}

fn connection_id(value: &str) -> Result<ConnectionId> {
    ConnectionId::try_from(value)
}

fn credential_label(state: CredentialState) -> &'static str {
    match state {
        CredentialState::Present => "present",
        CredentialState::Absent => "absent",
        CredentialState::Unavailable => "unavailable",
    }
}

fn view(
    facade: &TranslationConnections,
    settings: &ConnectionSettings,
) -> Result<ConnectionSettingsView> {
    let mut connections = Vec::with_capacity(settings.connections.len());
    for record in &settings.connections {
        connections.push(ConnectionView {
            id: record.id.to_string(),
            name: record.name.clone(),
            kind: kind_to(record.kind)?,
            base_url: record.base_url.clone(),
            model: record.model.clone(),
            capabilities: record.capabilities.into(),
            context_window: record.context_window,
            reasoning_effort: record.reasoning_effort.map(|effort| effort.as_str().into()),
            credential: credential_label(facade.credential_state(record.id)).into(),
        });
    }
    Ok(ConnectionSettingsView {
        revision: settings.revision.to_string(),
        connections,
        roles: RoleSelectionView {
            translator: settings.roles.translator.map(|id| id.to_string()),
            assessor: settings.roles.assessor.map(|id| id.to_string()),
            knowledge: settings.roles.knowledge.map(|id| id.to_string()),
        },
    })
}

pub fn load(facade: &TranslationConnections) -> Result<ConnectionSettingsView> {
    let settings = facade.load()?;
    view(facade, &settings)
}

/// Reload, verify the caller's revision, apply, save. The reload is what makes the revision
/// check meaningful: a cached view would let two windows disagree silently.
fn commit(
    facade: &TranslationConnections,
    expected_revision: &str,
    apply: impl FnOnce(&mut ConnectionSettings) -> Result<()>,
) -> Result<ConnectionSettings> {
    let current = facade.load()?;
    ensure!(
        current.revision.to_string() == expected_revision,
        "Connection settings changed since this view was loaded; reload before saving"
    );
    let mut updated = current.clone();
    apply(&mut updated)?;
    facade.save(&current, &updated)
}

fn mutate(
    facade: &TranslationConnections,
    expected_revision: &str,
    apply: impl FnOnce(&mut ConnectionSettings) -> Result<()>,
) -> Result<ConnectionSettingsView> {
    let saved = commit(facade, expected_revision, apply)?;
    view(facade, &saved)
}

pub fn upsert(
    facade: &TranslationConnections,
    draft: ConnectionDraft,
    expected_revision: &str,
) -> Result<ConnectionSettingsView> {
    let kind = kind_from(&draft.kind)?;
    let draft_id = draft.id.as_deref().map(connection_id).transpose()?;
    let record_id = draft_id.unwrap_or_default();
    let api_key = draft
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|secret| !secret.is_empty())
        .map(str::to_string);
    if api_key.is_some() {
        ensure!(
            kind != ProviderKind::Deterministic,
            "The deterministic provider does not use an API key"
        );
    }
    let result = mutate(facade, expected_revision, |settings| {
        let record = ConnectionRecord {
            id: record_id,
            name: draft.name.clone(),
            kind,
            // An omitted endpoint means "the kind's usual one": the default lives in the kind,
            // not in a second table in the presentation layer.
            base_url: if draft.base_url.trim().is_empty() {
                kind.default_base_url().into()
            } else {
                draft.base_url.clone()
            },
            // An omitted model means "the kind's usual one": the default lives with the kind,
            // not in a second table in the presentation layer.
            model: if draft.model.trim().is_empty() {
                kind.default_model().unwrap_or_default().into()
            } else {
                draft.model.clone()
            },
            capabilities: draft.capabilities.clone().into(),
            context_window: draft.context_window,
            reasoning_effort: draft
                .reasoning_effort
                .as_deref()
                .map(str::parse::<ReasoningEffort>)
                .transpose()?,
        };
        record.validate()?;
        match settings
            .connections
            .iter_mut()
            .find(|existing| existing.id == record.id)
        {
            Some(existing) => *existing = record,
            None => {
                // A draft that names an identity which no longer exists is a stale edit, not a
                // silent create.
                if draft_id.is_some() {
                    anyhow::bail!("That connection no longer exists; reload before saving");
                }
                settings.connections.push(record);
            }
        }
        Ok(())
    })?;

    if let Some(secret) = api_key {
        facade.store_secret(record_id, &secret)?;
        let settings = facade.load()?;
        return view(facade, &settings);
    }
    Ok(result)
}

/// A visible, distinct label for a copy. Duplicates are ordinary records; only the name keeps
/// two rows telling the same story apart in the list and in the role pickers.
fn copy_name(taken: &[ConnectionRecord], name: &str) -> String {
    let free = |candidate: &str| !taken.iter().any(|existing| existing.name == candidate);
    let first = format!("{name} (copy)");
    if free(&first) {
        return first;
    }
    let mut index = 2;
    loop {
        let candidate = format!("{name} (copy {index})");
        if free(&candidate) {
            return candidate;
        }
        index += 1;
    }
}

/// Copy one connection into a new identity. The copy keeps every declared setting — endpoint,
/// model, capabilities, window and effort — so a variant starts from the original rather than
/// from the kind's defaults. Roles keep pointing at the original: a copy is a candidate, not a
/// silent reassignment of the work already assigned.
pub fn duplicate(
    facade: &TranslationConnections,
    id: &str,
    expected_revision: &str,
) -> Result<ConnectionSettingsView> {
    let source_id = connection_id(id)?;
    let mut copy_id: Option<ConnectionId> = None;
    let saved = commit(facade, expected_revision, |settings| {
        let source = settings
            .find(source_id)
            .context("That connection no longer exists; reload before saving")?
            .clone();
        let copy = ConnectionRecord {
            id: ConnectionId::new(),
            name: copy_name(&settings.connections, &source.name),
            ..source
        };
        copy_id = Some(copy.id);
        settings.connections.push(copy);
        Ok(())
    })?;
    if let Some(copy_id) = copy_id {
        // A credential is keyed by identity, so the copied record starts with none until the
        // machine's stored secret is attached to the new identity.
        facade.copy_credential(source_id, copy_id);
    }
    view(facade, &saved)
}

/// Discover models for an unsaved draft or an existing connection. A typed secret is used for
/// this request only; when absent, an existing connection's stored secret is reused.
pub async fn discover_models(
    facade: &TranslationConnections,
    draft: &ConnectionDraft,
) -> Result<Vec<ConnectionModelView>> {
    let kind = kind_from(&draft.kind)?;
    let base_url = if draft.base_url.trim().is_empty() {
        kind.default_base_url().to_string()
    } else {
        draft.base_url.trim().to_string()
    };
    let model = if draft.model.trim().is_empty() {
        kind.default_model().unwrap_or("discovery").to_string()
    } else {
        draft.model.trim().to_string()
    };
    let mut credential = draft
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|secret| !secret.is_empty())
        .map(str::to_string);

    if credential.is_none() {
        let settings = facade.load()?;
        if let Some(id) = draft.id.as_deref().map(connection_id).transpose()? {
            credential = facade.compose(&settings, id)?.credential;
        }
    }
    ensure!(
        !kind.requires_credential() || credential.is_some(),
        "This connection needs an API key before models can be loaded"
    );

    let config = ProviderConfig {
        kind,
        base_url,
        model,
        credential,
        capabilities: draft.capabilities.clone().into(),
        context_window: draft.context_window,
        reasoning_effort: draft
            .reasoning_effort
            .as_deref()
            .map(str::parse::<ReasoningEffort>)
            .transpose()?,
    };
    let provider = build(config).map_err(|error| anyhow::anyhow!("{error}"))?;
    let models = provider
        .list_models()
        .await
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(models.into_iter().map(model_view).collect())
}

fn model_view(model: ModelDescriptor) -> ConnectionModelView {
    ConnectionModelView {
        id: model.id,
        context_window: model.context_window,
        supports_structured_output: model.supports_structured_output,
    }
}

pub fn remove(
    facade: &TranslationConnections,
    id: &str,
    expected_revision: &str,
) -> Result<ConnectionSettingsView> {
    let id = connection_id(id)?;
    mutate(facade, expected_revision, |settings| {
        let before = settings.connections.len();
        settings
            .connections
            .retain(|connection| connection.id != id);
        ensure!(
            settings.connections.len() != before,
            "That connection no longer exists; reload before saving"
        );
        for role in [
            &mut settings.roles.translator,
            &mut settings.roles.assessor,
            &mut settings.roles.knowledge,
        ] {
            if role.as_ref() == Some(&id) {
                *role = None;
            }
        }
        Ok(())
    })
}

pub fn set_role(
    facade: &TranslationConnections,
    role: &str,
    connection: Option<&str>,
    expected_revision: &str,
) -> Result<ConnectionSettingsView> {
    let id = connection.map(connection_id).transpose()?;
    mutate(facade, expected_revision, |settings| {
        if let Some(id) = id {
            ensure!(
                settings.find(id).is_some(),
                "That connection does not exist"
            );
        }
        match role {
            "translator" => settings.roles.translator = id,
            "assessor" => settings.roles.assessor = id,
            "knowledge" => settings.roles.knowledge = id,
            other => anyhow::bail!("Unknown role: {other}"),
        }
        Ok(())
    })
}

/// Store a secret and return the refreshed view, so the caller never has to guess the state.
pub fn store_secret(
    facade: &TranslationConnections,
    id: &str,
    secret: &str,
) -> Result<ConnectionSettingsView> {
    ensure!(!secret.trim().is_empty(), "A secret cannot be empty");
    let id = connection_id(id)?;
    let settings = facade.load()?;
    ensure!(
        settings.find(id).is_some(),
        "That connection does not exist"
    );
    facade.store_secret(id, secret)?;
    view(facade, &settings)
}

pub fn clear_secret(facade: &TranslationConnections, id: &str) -> Result<ConnectionSettingsView> {
    let id = connection_id(id)?;
    let settings = facade.load()?;
    ensure!(
        settings.find(id).is_some(),
        "That connection does not exist"
    );
    facade.delete_secret(id)?;
    view(facade, &settings)
}
