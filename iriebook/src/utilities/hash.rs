//! Lowercase SHA-256 content identities shared by durable references.
//!
//! Content hashes appear as snapshot references, source-change identities and change-set
//! digests. They are one shape, so the validation predicate and the hash formatting have
//! one home here rather than one copy per owning type.

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Whether a value is exactly a lowercase, 64-digit SHA-256 hex string.
pub fn is_lowercase_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The lowercase hex SHA-256 digest of UTF-8 text.
pub fn sha256_hex(value: &str) -> String {
    sha256_hex_bytes(value.as_bytes())
}

/// The lowercase hex SHA-256 digest of arbitrary bytes.
pub fn sha256_hex_bytes(value: &[u8]) -> String {
    Sha256::digest(value)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A validated lowercase SHA-256 digest. Invalid text cannot be constructed without a
/// failed parse, and serde deserialization uses the same predicate.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256Digest(String);

impl Sha256Digest {
    /// Hash text into a new digest. This cannot fail: the formatted result is always
    /// lowercase SHA-256.
    pub fn of(value: &str) -> Self {
        Self(sha256_hex(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Sha256Digest {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self> {
        ensure!(
            is_lowercase_sha256(&value),
            "A SHA-256 digest must be 64 lowercase hexadecimal digits"
        );
        Ok(Self(value))
    }
}

impl From<Sha256Digest> for String {
    fn from(value: Sha256Digest) -> Self {
        value.0
    }
}

impl std::fmt::Display for Sha256Digest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}
