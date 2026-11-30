//! Google Docs Sync Manager
//!
//! Orchestrates high-level Google Docs synchronization workflows.
//! This Manager coordinates sync operations but delegates low-level
//! operations to the GoogleDocsAccess trait implementation and file I/O.
//!
//! Workflows:
//! 1. Sync document from Google Docs to local markdown file
//! 2. Link book to Google Doc
//! 3. Unlink book from Google Doc

use crate::engines::traits::{GoogleDocsImageDirectiveEngine, ImageReferenceValidationEngine};
use crate::resource_access::file;
use crate::resource_access::traits::{DocumentSyncer, GoogleDocsAccess};
use crate::resource_access::translation_store::TranslationStore;
use crate::utilities::error::IrieBookError;
use crate::utilities::types::GoogleDocsSyncInfo;
use std::path::Path;
use std::sync::Arc;

// Re-export SyncResult for backward compatibility
pub use crate::resource_access::traits::SyncResult;

/// Google Docs Sync Manager for orchestrating sync workflows.
///
/// The manager owns sequencing only: exported Markdown is expanded by the injected
/// directive engine, validated by the injected image-reference preflight, and only then
/// written to the book.
pub struct GoogleDocsSyncManager {
    docs_access: Arc<dyn GoogleDocsAccess>,
    image_expander: Arc<dyn GoogleDocsImageDirectiveEngine>,
    image_validator: Arc<dyn ImageReferenceValidationEngine>,
}

impl GoogleDocsSyncManager {
    /// Create a new Google Docs sync manager
    ///
    /// # Arguments
    /// * `docs_access` - Google Docs access implementation (trait object)
    /// * `image_expander` - expands the text-only Google Docs image convention
    /// * `image_validator` - validates local Markdown image targets before writing
    pub fn new(
        docs_access: Arc<dyn GoogleDocsAccess>,
        image_expander: Arc<dyn GoogleDocsImageDirectiveEngine>,
        image_validator: Arc<dyn ImageReferenceValidationEngine>,
    ) -> Self {
        Self {
            docs_access,
            image_expander,
            image_validator,
        }
    }

    /// Sync a book from its linked Google Doc
    ///
    /// # Arguments
    /// * `book_path` - Path to the book's markdown file
    /// * `token` - Valid Google OAuth access token
    ///
    /// # Returns
    /// * `Ok(SyncResult)` with sync details
    /// * `Err(IrieBookError)` if sync fails
    pub async fn sync_document(
        &self,
        book_path: &Path,
        token: &str,
    ) -> Result<SyncResult, IrieBookError> {
        ensure_original(book_path)?;
        // Load sync info - first get the Option result
        let sync_info_option = file::load_google_docs_sync_info(book_path).map_err(|e| {
            IrieBookError::GoogleDocsApi(format!("Failed to load sync info: {}", e))
        })?;

        // If not linked, return NotLinked status
        let Some(mut sync_info) = sync_info_option else {
            return Ok(SyncResult::NotLinked);
        };

        let doc_id = &sync_info.google_doc_id;

        // Fetch document content as markdown from Google Docs
        let markdown_content = self.docs_access.export_as_markdown(doc_id, token).await?;
        let expanded_content = self.image_expander.expand(&markdown_content)?;
        let book_folder = file::get_book_folder(book_path);
        self.image_validator
            .validate(&expanded_content, &book_folder)?;

        // Write new content only after expansion and validation both succeed.
        file::write_file(book_path, &expanded_content)
            .map_err(|e| IrieBookError::GoogleDocsApi(format!("Failed to write file: {}", e)))?;

        // Update sync info status
        sync_info.mark_synced();
        file::save_google_docs_sync_info(book_path, &sync_info).map_err(|e| {
            IrieBookError::GoogleDocsApi(format!("Failed to save sync info: {}", e))
        })?;

        Ok(SyncResult::Synced)
    }

    /// Link a book to a Google Doc
    ///
    /// # Arguments
    /// * `book_path` - Path to the book's markdown file
    /// * `doc_id` - Google Doc ID to link to
    ///
    /// # Returns
    /// * `Ok(())` if link successful
    /// * `Err(IrieBookError)` if link fails
    pub fn link_document(&self, book_path: &Path, doc_id: String) -> Result<(), IrieBookError> {
        ensure_original(book_path)?;
        // Create new sync info
        let sync_info = GoogleDocsSyncInfo::new(doc_id);

        // Save sync info file
        file::save_google_docs_sync_info(book_path, &sync_info).map_err(|e| {
            IrieBookError::GoogleDocsApi(format!("Failed to save sync info: {}", e))
        })?;

        Ok(())
    }

    /// Unlink a book from its Google Doc
    ///
    /// # Arguments
    /// * `book_path` - Path to the book's markdown file
    ///
    /// # Returns
    /// * `Ok(())` if unlink successful
    /// * `Err(IrieBookError)` if unlink fails
    pub fn unlink_document(&self, book_path: &Path) -> Result<(), IrieBookError> {
        // Delete sync info file
        file::delete_google_docs_sync_info(book_path).map_err(|e| {
            IrieBookError::GoogleDocsApi(format!("Failed to delete sync info: {}", e))
        })?;

        Ok(())
    }
}

fn ensure_original(book_path: &Path) -> Result<(), IrieBookError> {
    let parent = book_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for folder in parent.ancestors() {
        if folder.as_os_str().is_empty() {
            break;
        }
        let edition = TranslationStore::load_edition(folder).map_err(|e| {
            IrieBookError::GoogleDocsApi(format!("Cannot validate edition state: {e:#}"))
        })?;
        let pending = folder
            .join(".iriebook/translation/pending.json")
            .try_exists()
            .map_err(|e| {
                IrieBookError::GoogleDocsApi(format!("Cannot validate pending edition: {e}"))
            })?;
        if edition.is_some() || pending {
            return Err(IrieBookError::GoogleDocsApi("Translation editions cannot link to or sync from Google Docs; sync the original instead".into()));
        }
    }
    Ok(())
}

#[async_trait::async_trait]
impl DocumentSyncer for GoogleDocsSyncManager {
    async fn sync_document(
        &self,
        book_path: &Path,
        token: &str,
    ) -> Result<SyncResult, IrieBookError> {
        // Delegate to the inherent method
        self.sync_document(book_path, token).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_access::traits::GoogleDocInfo;
    use std::sync::Arc;

    // Mock implementation for testing
    struct MockGoogleDocsAccess {
        content: String,
    }

    impl MockGoogleDocsAccess {
        fn new(content: impl Into<String>) -> Self {
            Self {
                content: content.into(),
            }
        }
    }

    #[async_trait::async_trait]
    impl GoogleDocsAccess for MockGoogleDocsAccess {
        async fn list_documents(
            &self,
            _token: &str,
            _max_results: u32,
        ) -> Result<Vec<GoogleDocInfo>, IrieBookError> {
            Ok(vec![])
        }

        async fn export_as_markdown(
            &self,
            _doc_id: &str,
            _token: &str,
        ) -> Result<String, IrieBookError> {
            Ok(self.content.clone())
        }
    }

    fn manager(content: impl Into<String>) -> GoogleDocsSyncManager {
        GoogleDocsSyncManager::new(
            Arc::new(MockGoogleDocsAccess::new(content)),
            crate::engines::default_google_docs_image_expander(),
            crate::engines::default_image_reference_validator(),
        )
    }

    fn book_with_sync_info() -> (tempfile::TempDir, std::path::PathBuf) {
        let temp = tempfile::TempDir::new().unwrap();
        let book_path = temp.path().join("book.md");
        std::fs::write(&book_path, "Original local manuscript\n").unwrap();
        file::save_google_docs_sync_info(&book_path, &GoogleDocsSyncInfo::new("doc-id".into()))
            .unwrap();
        (temp, book_path)
    }

    #[test]
    fn manager_can_be_created() {
        let _manager = manager("# Test Document\n\nMocked markdown content");
        // Just testing that construction works
    }

    #[tokio::test]
    async fn sync_expands_the_image_directive_before_writing() {
        let (temp, book_path) = book_with_sync_info();
        std::fs::create_dir_all(temp.path().join("images")).unwrap();
        std::fs::write(temp.path().join("images/map.png"), b"image").unwrap();

        let manager = manager("[IMAGE: images/map.png | The old city]{width=60%}\n");
        let result = manager.sync_document(&book_path, "token").await.unwrap();

        assert_eq!(result, SyncResult::Synced);
        assert_eq!(
            std::fs::read_to_string(&book_path).unwrap(),
            "![The old city](images/map.png){width=60%}\n"
        );
    }

    #[tokio::test]
    async fn sync_rejects_a_missing_image_without_overwriting_the_manuscript() {
        let (_temp, book_path) = book_with_sync_info();
        let manager = manager("[IMAGE: images/missing.png]\n");

        let error = manager
            .sync_document(&book_path, "token")
            .await
            .unwrap_err();

        assert!(
            error.to_string().contains("Image file not found"),
            "{error}"
        );
        assert_eq!(
            std::fs::read_to_string(&book_path).unwrap(),
            "Original local manuscript\n"
        );
    }

    #[tokio::test]
    async fn sync_rejects_embedded_images_without_overwriting_the_manuscript() {
        let (_temp, book_path) = book_with_sync_info();
        let manager = manager("![Inline](data:image/png;base64,AAAA)\n");

        let error = manager
            .sync_document(&book_path, "token")
            .await
            .unwrap_err();

        assert!(error.to_string().contains("Embedded image data"), "{error}");
        assert_eq!(
            std::fs::read_to_string(&book_path).unwrap(),
            "Original local manuscript\n"
        );
    }
}
