use super::{GitHubRemoteCredentials, RemoteCredentialProvider, is_github_remote_url};

#[test]
fn github_remote_urls_are_recognized_across_supported_forms() {
    for url in [
        "https://github.com/user/repo.git",
        "https://GITHUB.com/user/repo.git",
        "git@github.com:user/repo.git",
        "ssh://git@github.com/user/repo.git",
    ] {
        assert!(is_github_remote_url(url), "{url}");
    }
}

#[test]
fn non_github_remote_urls_are_not_claimed_by_github_provider() {
    for url in [
        "https://gitlab.com/user/repo.git",
        "file:///tmp/remote.git",
        "/tmp/remote.git",
        "ssh://git@example.com/user/repo.git",
    ] {
        assert!(!is_github_remote_url(url), "{url}");
        assert!(
            GitHubRemoteCredentials.credential_for(url).is_none(),
            "{url}"
        );
    }
}
