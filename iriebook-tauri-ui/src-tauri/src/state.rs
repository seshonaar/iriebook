use iriebook::utilities::types::{PdfPageProfile, PublicationOptions};
use iriebook_ui_common::AppState;
#[cfg(feature = "e2e-mocks")]
use iriebook_ui_common::app_state::AppStateBuilder;
use iriebook_ui_common::editorial_libraries::{
    EditorLibrarySwitchRequest, EditorLibrarySwitchResult, EditorialLibraries,
};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::{Mutex, oneshot};

#[cfg(feature = "e2e-mocks")]
use iriebook_test_support::{
    MockArchiveAccess, MockCalibreAccess, MockGoogleDocsAccess, MockPandocAccess,
};

/// State management for Google Auth Flow cancellation
pub struct GoogleAuthState(pub Mutex<Option<oneshot::Sender<()>>>);

impl GoogleAuthState {
    pub fn new() -> Self {
        Self(Mutex::new(None))
    }
}

impl Default for GoogleAuthState {
    fn default() -> Self {
        Self::new()
    }
}

/// Thin desktop access to shared retained library owners and publication preferences.
pub struct AppStateHolder {
    libraries: EditorialLibraries,
    publication_options: Arc<RwLock<PublicationOptions>>,
}

impl AppStateHolder {
    pub fn inspect_library_status(
        &self,
    ) -> Result<iriebook_ui_common::editorial_libraries::EditorLibraryStatus, String> {
        self.libraries
            .inspect_status()
            .map_err(|e| format!("{e:#}"))
    }

    pub fn confirm_library_status(
        &self,
        status: iriebook_ui_common::editorial_libraries::EditorLibraryStatus,
        displayed_library: String,
    ) -> Result<iriebook_ui_common::editorial_libraries::EditorLibraryAttachment, String> {
        self.libraries
            .confirm_presentation(status, Some(std::path::Path::new(&displayed_library)))
            .map_err(|e| format!("{e:#}"))
    }
    pub fn new() -> Self {
        Self {
            libraries: EditorialLibraries::default(),
            publication_options: Arc::new(RwLock::new(PublicationOptions::default())),
        }
    }

    pub fn initialize(&self, workspace_path: PathBuf) -> Result<(), String> {
        self.libraries
            .initialize(workspace_path, AppState::new)
            .map_err(|e| format!("{e:#}"))
    }

    #[cfg(feature = "e2e-mocks")]
    pub fn initialize_with_mocks(&self, workspace_path: PathBuf) -> Result<(), String> {
        self.libraries
            .initialize(workspace_path, mock_library_state)
            .map_err(|e| format!("{e:#}"))
    }

    pub fn get(&self) -> Option<Arc<AppState>> {
        self.libraries.get()
    }

    pub fn for_library(&self, library: Option<&str>) -> Result<Arc<AppState>, String> {
        match library {
            Some(path) => self
                .libraries
                .for_library(std::path::Path::new(path))
                .map_err(|e| format!("{e:#}")),
            None => self.get().ok_or_else(|| "App state not initialized".into()),
        }
    }

    pub fn switch_library(
        &self,
        request: EditorLibrarySwitchRequest,
    ) -> Result<EditorLibrarySwitchResult, String> {
        // Normal AppState construction is shared; E2E injects the same existing
        // external-tool mocks used at startup, without a workflow bypass.
        #[cfg(not(feature = "e2e-mocks"))]
        let create = AppState::new;
        #[cfg(feature = "e2e-mocks")]
        let create = mock_library_state;
        self.libraries
            .switch(request, create)
            .map_err(|e| format!("{e:#}"))
    }

    pub fn publication_options(&self) -> PublicationOptions {
        *self.publication_options.read().unwrap()
    }

    pub fn set_publication_options(&self, options: PublicationOptions) {
        *self.publication_options.write().unwrap() = options.normalized();
    }

    /// Update only the global PDF profile, leaving the format choices intact.
    pub fn set_pdf_profile(&self, profile: PdfPageProfile) {
        let mut options = self.publication_options();
        options.pdf_profile = profile;
        self.set_publication_options(options);
    }
}

#[cfg(feature = "e2e-mocks")]
fn mock_library_state(workspace_path: PathBuf) -> AppState {
    // Real GitClient, mocked external publication tools and Google Docs only.
    AppStateBuilder::new()
        .workspace_path(workspace_path)
        .with_google_docs_access(Arc::new(MockGoogleDocsAccess::new()))
        .with_pandoc_access(Arc::new(MockPandocAccess::new()))
        .with_calibre_access(Arc::new(MockCalibreAccess::new()))
        .with_archive_access(Arc::new(MockArchiveAccess::new()))
        .with_defaults_for_remaining()
        .build()
}

impl Default for AppStateHolder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
