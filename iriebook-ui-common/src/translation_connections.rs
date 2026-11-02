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
    translation_provider::ProviderCapabilities,
    translation_providers::ProviderKind,
};
use iriebook::utilities::translation_operations::ReasoningEffort;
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

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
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
fn mutate(
    facade: &TranslationConnections,
    expected_revision: &str,
    apply: impl FnOnce(&mut ConnectionSettings) -> Result<()>,
) -> Result<ConnectionSettingsView> {
    let current = facade.load()?;
    ensure!(
        current.revision.to_string() == expected_revision,
        "Connection settings changed since this view was loaded; reload before saving"
    );
    let mut updated = current.clone();
    apply(&mut updated)?;
    let saved = facade.save(&current, &updated)?;
    view(facade, &saved)
}

pub fn upsert(
    facade: &TranslationConnections,
    draft: ConnectionDraft,
    expected_revision: &str,
) -> Result<ConnectionSettingsView> {
    let kind = kind_from(&draft.kind)?;
    let draft_id = draft.id.as_deref().map(connection_id).transpose()?;
    mutate(facade, expected_revision, |settings| {
        let record = ConnectionRecord {
            id: draft_id.unwrap_or_default(),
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
    })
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
