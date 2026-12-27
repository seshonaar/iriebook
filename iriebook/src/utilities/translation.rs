//! Portable edition identities and the initial manifest schema.
//!
//! Relationships use IDs, never absolute paths or language as identity. Source/edition
//! relationships are discovered from manifests instead of maintaining two mutable indexes.

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};
use uuid::Uuid;

pub const TRANSLATION_FORMAT_VERSION: u32 = 1;

macro_rules! identity {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            /// Deterministic identity for fixtures and migrations that already hold a UUID.
            pub fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            pub fn is_nil(self) -> bool {
                self.0.is_nil()
            }

            fn validate(self) -> Result<()> {
                ensure!(!self.0.is_nil(), "Translation identity must not be nil");
                Ok(())
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

identity!(SourceId);
identity!(EditionId);

/// Case-insensitive language key. Validates tag shape, not an IANA registry entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LanguageTag(String);

impl LanguageTag {
    pub fn parse(value: &str) -> Result<Self> {
        let mut parts = value.split('-');
        let primary = parts.next().unwrap_or_default();
        ensure!(
            (2..=8).contains(&primary.len()) && primary.bytes().all(|b| b.is_ascii_alphabetic()),
            "Invalid language tag: {value:?}"
        );
        let subtags: Vec<_> = parts.collect();
        ensure!(
            subtags
                .iter()
                .all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
                && subtags.last().is_none_or(|p| p.len() > 1),
            "Invalid language tag: {value:?}"
        );
        Ok(Self(value.to_ascii_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The lowercased primary language subtag, without region or script subtags.
    pub fn primary(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }
}

impl TryFrom<String> for LanguageTag {
    type Error = anyhow::Error;
    fn try_from(value: String) -> Result<Self> {
        Self::parse(&value)
    }
}

impl From<LanguageTag> for String {
    fn from(value: LanguageTag) -> Self {
        value.0
    }
}

/// One existing original manuscript per book folder; initialization never renames it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceProject {
    pub format_version: u32,
    pub source_id: SourceId,
    pub manuscript: String,
}

impl SourceProject {
    pub fn new(manuscript: String) -> Result<Self> {
        let result = Self {
            format_version: TRANSLATION_FORMAT_VERSION,
            source_id: SourceId::new(),
            manuscript,
        };
        result.validate()?;
        Ok(result)
    }

    pub fn validate(&self) -> Result<()> {
        validate_version(self.format_version)?;
        self.source_id.validate()?;
        validate_manuscript(&self.manuscript)
    }
}

/// The edition's own manuscript is initially empty, never silently filled with source text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditionManifest {
    pub format_version: u32,
    pub edition_id: EditionId,
    pub source_id: SourceId,
    pub name: String,
    pub source_language: LanguageTag,
    pub target_language: LanguageTag,
    pub manuscript: String,
}

impl EditionManifest {
    pub fn new(
        source_id: SourceId,
        name: &str,
        source_language: &str,
        target_language: &str,
    ) -> Result<Self> {
        let result = Self {
            format_version: TRANSLATION_FORMAT_VERSION,
            edition_id: EditionId::new(),
            source_id,
            name: name.to_owned(),
            source_language: LanguageTag::parse(source_language)?,
            target_language: LanguageTag::parse(target_language)?,
            manuscript: "manuscript.md".into(),
        };
        result.validate()?;
        Ok(result)
    }

    pub fn validate(&self) -> Result<()> {
        validate_version(self.format_version)?;
        self.edition_id.validate()?;
        self.source_id.validate()?;
        ensure!(
            !self.name.trim().is_empty() && !self.name.chars().any(char::is_control),
            "Edition name must be nonempty and contain no control characters"
        );
        validate_manuscript(&self.manuscript)
    }

    /// Target language used when preparing translation context and prompts.
    ///
    /// A bare `en` target defaults to US English (`en-US`); explicit regional
    /// tags such as `en-GB` are preserved so other English variants remain
    /// expressible.
    pub fn resolved_target_language(&self) -> &str {
        match self.target_language.as_str() {
            "en" | "en-us" => "en-US",
            other => other,
        }
    }
}

/// Edition-internal files are STRICT: one version, anything else refused.
///
/// Machine-local connection settings deliberately do the opposite — they accept a range and
/// normalise on read — and the difference is a decision, not an inconsistency. These manifests are
/// committed and shared, so a writer must agree with every reader of that repository, and guessing
/// at an unknown shape would write corruption into history. Connection settings belong to one
/// machine and only ever migrate forward, so reading an older one and upgrading it on the next save
/// loses nothing and asks the user to re-enter nothing. Unifying the two policies would either make
/// shared files speculative or make local settings throw away a working configuration.
pub(crate) fn validate_version(version: u32) -> Result<()> {
    if version != TRANSLATION_FORMAT_VERSION {
        bail!(
            "Unsupported translation format version {version}; this build supports version {TRANSLATION_FORMAT_VERSION}"
        );
    }
    Ok(())
}

fn validate_manuscript(value: &str) -> Result<()> {
    // A filename relative to the book folder, portable across Windows and Unix.
    let path = Path::new(value);
    ensure!(
        !value.is_empty()
            && !value.contains(['/', '\\', ':'])
            && !value.starts_with('.')
            && !value.chars().any(char::is_control)
            && path.components().count() == 1
            && matches!(path.components().next(), Some(Component::Normal(_)))
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md")),
        "Manuscript must be a Markdown filename within its book folder"
    );
    Ok(())
}

#[cfg(test)]
#[path = "translation_language_tests.rs"]
mod translation_language_tests;
