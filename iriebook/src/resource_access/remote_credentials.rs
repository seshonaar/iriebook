//! Remote provider credential boundary.
//!
//! Git workflows only need to know whether a configured remote can be
//! authenticated. Provider-specific concerns (currently GitHub's OAuth token)
//! stay inside adapters of this resource-access trait.

use crate::resource_access::credential_storage::CredentialStore;

/// Supplies credentials for a configured Git remote, if this provider handles it.
///
/// Returning `None` means the provider cannot authenticate that remote; callers
/// must treat the workspace as local-only rather than attempting remote sync.
pub trait RemoteCredentialProvider: Send + Sync {
    fn credential_for(&self, remote_url: &str) -> Option<String>;
}

/// GitHub adapter for remote credentials.
pub struct GitHubRemoteCredentials;

impl RemoteCredentialProvider for GitHubRemoteCredentials {
    fn credential_for(&self, remote_url: &str) -> Option<String> {
        if !is_github_remote_url(remote_url) {
            return None;
        }
        CredentialStore::retrieve_github_token().ok()
    }
}

/// Whether a remote URL points at GitHub and can use the GitHub OAuth token.
pub fn is_github_remote_url(remote_url: &str) -> bool {
    let lower = remote_url.trim().to_ascii_lowercase();
    lower.starts_with("https://github.com/")
        || lower.starts_with("http://github.com/")
        || lower.starts_with("git@github.com:")
        || lower.starts_with("ssh://git@github.com/")
        || lower.starts_with("git://github.com/")
}

#[cfg(test)]
#[path = "remote_credentials_tests.rs"]
mod tests;
