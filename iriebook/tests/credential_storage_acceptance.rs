//! Acceptance for credential storage after the keyring 4.x dependency refresh.
//!
//! Headless runs cover the in-memory e2e-mocks store and the real-path
//! unavailable-store mapping. Real OS keyring round-trips remain manual because
//! the test environment has no unlocked Secret Service session.

#[cfg(feature = "e2e-mocks")]
mod e2e_mocks {
    use iriebook::resource_access::CredentialStore;
    use iriebook::resource_access::translation_connections::{
        ConnectionRecord, CredentialState, TranslationConnections,
    };
    use iriebook::resource_access::translation_providers::ProviderKind;
    use std::sync::Mutex;

    static STORE_LOCK: Mutex<()> = Mutex::new(());

    fn clear_known_entries() {
        let _ = CredentialStore::delete_github_token();
        let _ = CredentialStore::delete_google_token();
        let _ = CredentialStore::delete_provider_secret("acceptance-account-a");
        let _ = CredentialStore::delete_provider_secret("acceptance-account-b");
    }

    #[test]
    fn mock_keyring_round_trips_github_google_and_provider_secrets() {
        let _guard = STORE_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        clear_known_entries();

        CredentialStore::store_github_token("ghp_acceptance").unwrap();
        assert_eq!(
            CredentialStore::retrieve_github_token().unwrap(),
            "ghp_acceptance"
        );
        assert!(CredentialStore::has_github_token());

        CredentialStore::store_google_token(r#"{"refresh_token":"google-acceptance"}"#).unwrap();
        assert_eq!(
            CredentialStore::retrieve_google_token().unwrap(),
            r#"{"refresh_token":"google-acceptance"}"#
        );
        assert!(CredentialStore::has_google_token());

        // Services and provider accounts must not overwrite one another.
        CredentialStore::store_provider_secret("acceptance-account-a", "sk-a").unwrap();
        CredentialStore::store_provider_secret("acceptance-account-b", "sk-b").unwrap();
        assert_eq!(
            CredentialStore::retrieve_provider_secret("acceptance-account-a").unwrap(),
            "sk-a"
        );
        assert_eq!(
            CredentialStore::retrieve_provider_secret_optional("acceptance-account-b").unwrap(),
            Some("sk-b".to_string())
        );
        assert!(
            CredentialStore::retrieve_provider_secret_optional("acceptance-missing")
                .unwrap()
                .is_none()
        );
        assert!(CredentialStore::has_provider_secret("acceptance-account-a"));
        assert!(!CredentialStore::has_provider_secret("acceptance-missing"));

        CredentialStore::delete_provider_secret("acceptance-account-a").unwrap();
        assert!(
            CredentialStore::retrieve_provider_secret_optional("acceptance-account-a")
                .unwrap()
                .is_none()
        );
        assert!(!CredentialStore::has_provider_secret(
            "acceptance-account-a"
        ));
        assert!(
            CredentialStore::retrieve_provider_secret("acceptance-account-a")
                .unwrap_err()
                .to_string()
                .contains("Token not found")
        );
        assert_eq!(
            CredentialStore::retrieve_provider_secret_optional("acceptance-account-b").unwrap(),
            Some("sk-b".to_string())
        );

        // Deleting an absent provider entry is harmless in the in-memory store.
        CredentialStore::delete_provider_secret("acceptance-account-a").unwrap();
        assert_eq!(
            CredentialStore::retrieve_provider_secret_optional("acceptance-missing").unwrap(),
            None
        );

        clear_known_entries();
        assert!(
            CredentialStore::retrieve_provider_secret_optional("acceptance-account-b")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn translation_connections_use_mock_keyring_and_keep_secrets_out_of_settings() {
        let _guard = STORE_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        clear_known_entries();
        let root = tempfile::tempdir().unwrap();
        let facade = TranslationConnections::new(root.path());
        let initial = facade.load().unwrap();
        let mut updated = initial.clone();
        let mut record = ConnectionRecord::new("Acceptance API", ProviderKind::OpenRouter);
        record.model = "synthetic-model".into();
        updated.connections.push(record);
        let saved = facade.save(&initial, &updated).unwrap();
        let id = saved.connections[0].id;
        assert_eq!(facade.credential_state(id), CredentialState::Absent);

        facade.store_secret(id, "sk-acceptance-secret").unwrap();
        assert_eq!(facade.credential_state(id), CredentialState::Present);
        let persisted = std::fs::read_to_string(root.path().join("connections.json")).unwrap();
        assert!(
            !persisted.contains("sk-acceptance-secret"),
            "settings file must not contain provider secrets:\n{persisted}"
        );

        let reopened = TranslationConnections::new(root.path());
        assert_eq!(reopened.load().unwrap().connections.len(), 1);
        assert_eq!(reopened.credential_state(id), CredentialState::Present);
        reopened.delete_secret(id).unwrap();
        assert_eq!(reopened.credential_state(id), CredentialState::Absent);
        clear_known_entries();
    }
}

#[cfg(not(feature = "e2e-mocks"))]
mod real_path {
    use iriebook::resource_access::CredentialStore;
    use iriebook::resource_access::translation_connections::{
        ConnectionRecord, CredentialState, TranslationConnections,
    };
    use iriebook::resource_access::translation_providers::ProviderKind;

    /// With no usable Secret Service session, keyring 4.x must surface an
    /// unavailable store as an error rather than pretending the entry is absent.
    #[test]
    fn unavailable_keyring_is_an_error_not_an_absent_secret() {
        let runtime = tempfile::tempdir().unwrap();
        // All keyring access is confined to this single test binary; point the
        // session bus at a path that cannot exist before first keyring access.
        unsafe {
            std::env::set_var(
                "DBUS_SESSION_BUS_ADDRESS",
                format!(
                    "unix:path={}",
                    runtime.path().join("no-session-bus").display()
                ),
            );
            std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
        }

        let account = "acceptance-unavailable-probe";
        let result = CredentialStore::retrieve_provider_secret_optional(account);
        assert!(
            result.is_err(),
            "an unavailable keyring must not look like an absent secret: {result:?}"
        );
        assert!(!CredentialStore::has_provider_secret(account));

        let facade = TranslationConnections::new(runtime.path().join("settings"));
        let initial = facade.load().unwrap();
        let mut updated = initial.clone();
        let mut record = ConnectionRecord::new("Unavailable API", ProviderKind::OpenRouter);
        record.model = "synthetic-model".into();
        updated.connections.push(record);
        let saved = facade.save(&initial, &updated).unwrap();
        let id = saved.connections[0].id;
        assert_eq!(
            facade.credential_state(id),
            CredentialState::Unavailable,
            "a broken keyring must be reported as unavailable, not absent"
        );
        let store_error = facade
            .store_secret(id, "sk-should-not-be-persisted")
            .unwrap_err();
        assert!(
            store_error.to_string().contains("Failed to store token")
                || store_error
                    .to_string()
                    .contains("Failed to create keyring entry"),
            "unexpected unavailable-keyring error: {store_error}"
        );
    }
}
