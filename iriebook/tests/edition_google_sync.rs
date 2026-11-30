use iriebook::{
    managers::{
        edition_manager::{CreateEditionRequest, EditionManager},
        google_docs_sync::GoogleDocsSyncManager,
    },
    resource_access::{
        file,
        traits::{GoogleDocInfo, GoogleDocsAccess},
        translation_store::TranslationStore,
    },
    utilities::{error::IrieBookError, types::GoogleDocsSyncInfo},
};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use tempfile::TempDir;

struct CountingDocs(AtomicUsize);

#[async_trait::async_trait]
impl GoogleDocsAccess for CountingDocs {
    async fn list_documents(&self, _: &str, _: u32) -> Result<Vec<GoogleDocInfo>, IrieBookError> {
        Ok(vec![])
    }
    async fn export_as_markdown(&self, _: &str, _: &str) -> Result<String, IrieBookError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok("Remote original".into())
    }
}

#[tokio::test]
async fn editions_refuse_link_and_sync_even_with_an_accidentally_copied_google_link() {
    let root = TempDir::new().unwrap();
    let source = root.path().join("original.md");
    fs::write(&source, "Original").unwrap();
    file::save_google_docs_sync_info(&source, &GoogleDocsSyncInfo::new("source-doc".into()))
        .unwrap();
    let created = EditionManager::create_edition(
        &source,
        CreateEditionRequest {
            folder_name: Some("english".into()),
            name: "English".into(),
            source_language: "ro".into(),
            target_language: "en".into(),
        },
    )
    .unwrap();
    let docs = Arc::new(CountingDocs(AtomicUsize::new(0)));
    let manager = GoogleDocsSyncManager::new(
        docs.clone(),
        iriebook::engines::default_google_docs_image_expander(),
        iriebook::engines::default_image_reference_validator(),
    );
    assert!(
        file::load_google_docs_sync_info(&created.manuscript_path)
            .unwrap()
            .is_none()
    );
    assert!(
        manager
            .link_document(&created.manuscript_path, "wrong-doc".into())
            .is_err()
    );
    file::save_google_docs_sync_info(
        &created.manuscript_path,
        &GoogleDocsSyncInfo::new("copied-doc".into()),
    )
    .unwrap();
    fs::write(&created.manuscript_path, "Precious translation").unwrap();
    assert!(
        manager
            .sync_document(&created.manuscript_path, "token")
            .await
            .is_err()
    );
    assert_eq!(docs.0.load(Ordering::SeqCst), 0);
    assert_eq!(
        fs::read_to_string(&created.manuscript_path).unwrap(),
        "Precious translation"
    );
    // Existing original sync still works, including originals with registered source IDs.
    assert!(
        TranslationStore::load_source(root.path())
            .unwrap()
            .is_some()
    );
    manager.sync_document(&source, "token").await.unwrap();
    assert_eq!(docs.0.load(Ordering::SeqCst), 1);
    assert_eq!(fs::read_to_string(source).unwrap(), "Remote original");
}

#[tokio::test]
async fn conflicted_or_incomplete_edition_state_fails_closed_before_network_access() {
    for (filename, content) in [("edition.json", "<<<<<<< HEAD\n{}"), ("pending.json", "{}")] {
        let root = TempDir::new().unwrap();
        let book = root.path().join("manuscript.md");
        fs::write(&book, "Preserve draft").unwrap();
        fs::create_dir_all(root.path().join(".iriebook/translation")).unwrap();
        fs::write(
            root.path().join(".iriebook/translation").join(filename),
            content,
        )
        .unwrap();
        file::save_google_docs_sync_info(&book, &GoogleDocsSyncInfo::new("copied-doc".into()))
            .unwrap();
        let docs = Arc::new(CountingDocs(AtomicUsize::new(0)));
        let manager = GoogleDocsSyncManager::new(
            docs.clone(),
            iriebook::engines::default_google_docs_image_expander(),
            iriebook::engines::default_image_reference_validator(),
        );
        assert!(manager.sync_document(&book, "token").await.is_err());
        assert!(manager.link_document(&book, "other-doc".into()).is_err());
        assert_eq!(docs.0.load(Ordering::SeqCst), 0);
        assert_eq!(fs::read_to_string(book).unwrap(), "Preserve draft");
    }
}
