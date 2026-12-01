use crate::managers::BookUIManager;
use iriebook::engines::analysis::word_analyzer::WordAnalyzer;
use iriebook::engines::comparison::differ::Differ;
use iriebook::engines::text_processing::markdown_transform::MarkdownTransformer;
use iriebook::engines::text_processing::quote_fixer::QuoteFixer;
use iriebook::engines::text_processing::whitespace_trimmer::WhitespaceTrimmer;
use iriebook::engines::text_processing::word_replacement::WordReplacer;
use iriebook::engines::traits::{
    DifferEngine, EditorialTransitionEngine, GoogleDocsImageDirectiveEngine,
    ImageReferenceValidationEngine, MarkdownTransformEngine, QuoteFixerEngine,
    SourceStructureEngine, TranslationChapterEngine, ValidatorEngine, WhitespaceTrimmerEngine,
    WordAnalyzerEngine,
};
use iriebook::engines::translation::contracts::{
    EditorialTransitions, SourceStructures, TranslationChapters,
};
use iriebook::engines::validation::validator::Validator;
use iriebook::engines::{default_google_docs_image_expander, default_image_reference_validator};
use iriebook::managers::{
    cover_workflow::CoverWorkflow, diff_manager::DiffManager,
    ebook_publication::EbookPublicationManager, edition_manager::EditionManager,
    editorial_drafts::EditorialDraftManager, editorial_manager::EditorialManager,
    epub_import::EpubImportManager, google_docs_sync::GoogleDocsSyncManager,
    publication_attempt::PublicationAttemptManager,
    publication_readiness::PublicationReadinessManager, repository_manager::RepositoryManager,
    source_coverage::SourceCoverageManager, source_structure::SourceStructureManager,
};
use iriebook::resource_access::diff_source::DiffSourceAccess;
use iriebook::resource_access::traits::{
    ArchiveAccess, CalibreAccess, GitAccess, GoogleDocsAccess, PandocAccess,
};
use iriebook::resource_access::{
    archive::ZipArchiver,
    calibre::CalibreConverter,
    designcraft::DesignCraftCli,
    diff_source::DiffSource,
    git::GitClient,
    github_auth::GitHubAuthenticator,
    google_auth::GoogleAuthenticator,
    google_docs::GoogleDocsClient,
    pandoc::PandocConverter,
    series_catalog::{SeriesCandidateProvider, WorkspaceSeriesCandidateProvider},
    source_locator::{SourceFolderLocator, WorkspaceSourceFolderLocator},
    translation_connections::{CredentialVault, TranslationConnections},
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Where this machine keeps connection records. Deliberately outside any workspace or book:
/// connection configuration and credentials must never travel with a repository.
fn default_connections_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("iriebook")
        .join("connections")
}

/// Centralized application state holding all managers
///
/// AppState is single source of truth for all manager instances.
/// It caches managers to avoid repeated instantiation and ensures
/// consistent dependencies across application.
///
/// Following Volatility-Based Design principle:
/// - UI layer (Tauri commands) should NEVER instantiate managers
/// - All manager access goes through AppState getters
/// - This makes UI layer thin and replaceable
pub struct AppState {
    editorial_sessions: Arc<crate::editorial_sessions::EditorialSessions>,
    /// One registry for the whole application: the editor and the generation manager must
    /// observe the same chapter ownership or the gate silently does nothing.
    generation_locks: Arc<iriebook::managers::generation_locks::ChapterGenerationLocks>,
    translation_connections: Arc<TranslationConnections>,
    companion_text: Arc<crate::companion_text::CompanionTextService>,
    translation_generation: Arc<crate::translation_generation::TranslationGenerationService>,
    translation_auto: Arc<crate::translation_auto::TranslationAutoService>,
    translation_source_update:
        Arc<crate::translation_source_update::TranslationSourceUpdateService>,
    translation_assessment: Arc<crate::translation_assessment::TranslationAssessmentService>,
    translation_knowledge_revision:
        Arc<crate::translation_knowledge_revision::TranslationKnowledgeRevisionService>,
    publication: Arc<crate::publication::PublicationService>,
    publication_preview: Arc<crate::publication_preview::PublicationPreviewService>,
    analysis_service: Arc<crate::analysis_cache::AnalysisService>,
    edition_manager: Arc<EditionManager>,
    epub_import_manager: Arc<EpubImportManager>,
    workspace_path: PathBuf,
    repository_manager: Arc<RepositoryManager>,
    google_docs_manager: Arc<GoogleDocsSyncManager>,
    diff_manager: Arc<DiffManager>,
    github_authenticator: Arc<GitHubAuthenticator>,
    google_authenticator: Arc<GoogleAuthenticator>,
    google_docs_client: Arc<dyn GoogleDocsAccess>,
    ebook_publication_manager: Arc<EbookPublicationManager>,
    book_ui_manager: Arc<Mutex<BookUIManager>>,
    cover_workflow: Arc<CoverWorkflow>,
    calibre_access: Arc<dyn CalibreAccess>,
    series_candidate_provider: Arc<dyn SeriesCandidateProvider>,
}

/// Builder for creating AppState with custom dependencies
///
/// Use this builder for E2E tests to inject mock implementations
/// of resource access traits. In production, use `AppState::new()`
/// which uses real implementations.
///
/// # Example
/// ```ignore
/// let mock_git = Arc::new(MockGitAccess::new());
/// let app_state = AppStateBuilder::new()
///     .workspace_path(PathBuf::from("/test"))
///     .with_git_access(mock_git)
///     .with_defaults_for_remaining()
///     .build();
/// ```
pub struct AppStateBuilder {
    translation_chapters: Option<Arc<dyn TranslationChapterEngine>>,
    editorial_transitions: Option<Arc<dyn EditorialTransitionEngine>>,
    source_structures: Option<Arc<dyn SourceStructureEngine>>,
    workspace_path: Option<PathBuf>,
    /// Machine-local home of connection records. Never inside a book folder.
    connections_root: Option<PathBuf>,
    /// Secret storage, injectable so a test never needs the real keyring.
    connections_vault: Option<Arc<dyn CredentialVault>>,
    // Resource Access traits
    git_access: Option<Arc<dyn GitAccess>>,
    google_docs_access: Option<Arc<dyn GoogleDocsAccess>>,
    pandoc_access: Option<Arc<dyn PandocAccess>>,
    calibre_access: Option<Arc<dyn CalibreAccess>>,
    archive_access: Option<Arc<dyn ArchiveAccess>>,
    diff_source: Option<Arc<dyn DiffSourceAccess>>,
    series_candidate_provider: Option<Arc<dyn SeriesCandidateProvider>>,
    source_folder_locator: Option<Arc<dyn SourceFolderLocator>>,
    epub_import_manager: Option<Arc<EpubImportManager>>,
    cover_workflow: Option<Arc<CoverWorkflow>>,
    // Engine traits
    validator: Option<Arc<dyn ValidatorEngine>>,
    quote_fixer: Option<Arc<dyn QuoteFixerEngine>>,
    whitespace_trimmer: Option<Arc<dyn WhitespaceTrimmerEngine>>,
    word_analyzer: Option<Arc<dyn WordAnalyzerEngine>>,
    markdown_transformer: Option<Arc<dyn MarkdownTransformEngine>>,
    image_reference_validator: Option<Arc<dyn ImageReferenceValidationEngine>>,
    google_docs_image_expander: Option<Arc<dyn GoogleDocsImageDirectiveEngine>>,
    differ: Option<Arc<dyn DifferEngine>>,
    // Authenticators (not trait-based yet, but included for completeness)
    github_authenticator: Option<Arc<GitHubAuthenticator>>,
    google_authenticator: Option<Arc<GoogleAuthenticator>>,
    // UI-specific
    use_mock_book_ui: bool,
}

impl Default for AppStateBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl AppStateBuilder {
    /// Create a new builder with no dependencies set
    pub fn new() -> Self {
        Self {
            translation_chapters: None,
            editorial_transitions: None,
            source_structures: None,
            workspace_path: None,
            connections_root: None,
            connections_vault: None,
            git_access: None,
            google_docs_access: None,
            pandoc_access: None,
            calibre_access: None,
            archive_access: None,
            diff_source: None,
            series_candidate_provider: None,
            source_folder_locator: None,
            epub_import_manager: None,
            cover_workflow: None,
            validator: None,
            quote_fixer: None,
            whitespace_trimmer: None,
            word_analyzer: None,
            markdown_transformer: None,
            image_reference_validator: None,
            google_docs_image_expander: None,
            differ: None,
            github_authenticator: None,
            google_authenticator: None,
            use_mock_book_ui: false,
        }
    }

    /// Set the workspace path (required)
    pub fn workspace_path(mut self, path: PathBuf) -> Self {
        self.workspace_path = Some(path);
        self
    }

    /// Inject the cover workflow. Production uses the DesignCraft CLI adapter.
    pub fn with_cover_workflow(mut self, workflow: Arc<CoverWorkflow>) -> Self {
        self.cover_workflow = Some(workflow);
        self
    }

    /// Override where machine-local connection records live.
    pub fn with_connections_root(mut self, path: PathBuf) -> Self {
        self.connections_root = Some(path);
        self
    }

    /// Inject secret storage. Without this the production keyring is used; a test that stores a
    /// secret must inject, so "tests never touch the keyring" is structural rather than a habit.
    pub fn with_connections_vault(mut self, vault: Arc<dyn CredentialVault>) -> Self {
        self.connections_vault = Some(vault);
        self
    }

    // --- Resource Access trait setters ---

    /// Inject a custom GitAccess implementation
    pub fn with_git_access(mut self, git: Arc<dyn GitAccess>) -> Self {
        self.git_access = Some(git);
        self
    }

    /// Inject a custom GoogleDocsAccess implementation
    pub fn with_google_docs_access(mut self, docs: Arc<dyn GoogleDocsAccess>) -> Self {
        self.google_docs_access = Some(docs);
        self
    }

    /// Inject a custom PandocAccess implementation
    pub fn with_pandoc_access(mut self, pandoc: Arc<dyn PandocAccess>) -> Self {
        self.pandoc_access = Some(pandoc);
        self
    }

    /// Inject a custom CalibreAccess implementation
    pub fn with_calibre_access(mut self, calibre: Arc<dyn CalibreAccess>) -> Self {
        self.calibre_access = Some(calibre);
        self
    }

    /// Inject a custom ArchiveAccess implementation
    pub fn with_archive_access(mut self, archive: Arc<dyn ArchiveAccess>) -> Self {
        self.archive_access = Some(archive);
        self
    }

    /// Inject a custom DiffSourceAccess implementation
    pub fn with_diff_source(mut self, diff_source: Arc<dyn DiffSourceAccess>) -> Self {
        self.diff_source = Some(diff_source);
        self
    }

    /// Inject a custom SeriesCandidateProvider implementation
    pub fn with_series_candidate_provider(
        mut self,
        provider: Arc<dyn SeriesCandidateProvider>,
    ) -> Self {
        self.series_candidate_provider = Some(provider);
        self
    }

    /// Inject a source-folder locator for companion text. Tests use this to keep the lookup
    /// deterministic without touching a real workspace walk.
    pub fn with_source_folder_locator(mut self, locator: Arc<dyn SourceFolderLocator>) -> Self {
        self.source_folder_locator = Some(locator);
        self
    }

    // --- Engine trait setters ---

    pub fn with_translation_chapters(mut self, engine: Arc<dyn TranslationChapterEngine>) -> Self {
        self.translation_chapters = Some(engine);
        self
    }

    pub fn with_editorial_transitions(
        mut self,
        engine: Arc<dyn EditorialTransitionEngine>,
    ) -> Self {
        self.editorial_transitions = Some(engine);
        self
    }

    pub fn with_source_structures(mut self, engine: Arc<dyn SourceStructureEngine>) -> Self {
        self.source_structures = Some(engine);
        self
    }

    /// Inject the EPUB source-import manager. Production uses the default ZIP + Pandoc wiring.
    pub fn with_epub_import_manager(mut self, manager: Arc<EpubImportManager>) -> Self {
        self.epub_import_manager = Some(manager);
        self
    }

    /// Inject a custom ValidatorEngine implementation
    pub fn with_validator(mut self, validator: Arc<dyn ValidatorEngine>) -> Self {
        self.validator = Some(validator);
        self
    }

    /// Inject a custom QuoteFixerEngine implementation
    pub fn with_quote_fixer(mut self, fixer: Arc<dyn QuoteFixerEngine>) -> Self {
        self.quote_fixer = Some(fixer);
        self
    }

    /// Inject a custom WhitespaceTrimmerEngine implementation
    pub fn with_whitespace_trimmer(mut self, trimmer: Arc<dyn WhitespaceTrimmerEngine>) -> Self {
        self.whitespace_trimmer = Some(trimmer);
        self
    }

    /// Inject a custom WordAnalyzerEngine implementation
    pub fn with_word_analyzer(mut self, analyzer: Arc<dyn WordAnalyzerEngine>) -> Self {
        self.word_analyzer = Some(analyzer);
        self
    }

    /// Inject a custom MarkdownTransformEngine implementation
    pub fn with_markdown_transformer(
        mut self,
        transformer: Arc<dyn MarkdownTransformEngine>,
    ) -> Self {
        self.markdown_transformer = Some(transformer);
        self
    }

    /// Inject a custom publication image-reference validator
    pub fn with_image_reference_validator(
        mut self,
        validator: Arc<dyn ImageReferenceValidationEngine>,
    ) -> Self {
        self.image_reference_validator = Some(validator);
        self
    }

    /// Inject a custom Google Docs image-directive expander
    pub fn with_google_docs_image_expander(
        mut self,
        expander: Arc<dyn GoogleDocsImageDirectiveEngine>,
    ) -> Self {
        self.google_docs_image_expander = Some(expander);
        self
    }

    /// Inject a custom DifferEngine implementation
    pub fn with_differ(mut self, differ: Arc<dyn DifferEngine>) -> Self {
        self.differ = Some(differ);
        self
    }

    // --- Authenticator setters ---

    /// Inject a custom GitHubAuthenticator
    pub fn with_github_authenticator(mut self, auth: Arc<GitHubAuthenticator>) -> Self {
        self.github_authenticator = Some(auth);
        self
    }

    /// Inject a custom GoogleAuthenticator
    pub fn with_google_authenticator(mut self, auth: Arc<GoogleAuthenticator>) -> Self {
        self.google_authenticator = Some(auth);
        self
    }

    /// Use mock BookUIManager (for tests)
    pub fn with_mock_book_ui(mut self) -> Self {
        self.use_mock_book_ui = true;
        self
    }

    /// Fill in any unset dependencies with real implementations
    ///
    /// Call this after setting your mock dependencies to fill in the rest
    /// with production implementations.
    pub fn with_defaults_for_remaining(mut self) -> Self {
        self.translation_chapters
            .get_or_insert_with(|| Arc::new(TranslationChapters));
        self.editorial_transitions
            .get_or_insert_with(|| Arc::new(EditorialTransitions));
        self.source_structures
            .get_or_insert_with(|| Arc::new(SourceStructures));
        let workspace = self
            .workspace_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("/tmp"));

        if self.git_access.is_none() {
            self.git_access = Some(Arc::new(GitClient));
        }
        if self.google_docs_access.is_none() {
            self.google_docs_access = Some(Arc::new(GoogleDocsClient::new()));
        }
        if self.pandoc_access.is_none() {
            self.pandoc_access = Some(Arc::new(PandocConverter));
        }
        if self.calibre_access.is_none() {
            self.calibre_access = Some(Arc::new(CalibreConverter));
        }
        if self.archive_access.is_none() {
            self.archive_access = Some(Arc::new(ZipArchiver));
        }
        if self.diff_source.is_none() {
            self.diff_source = Some(Arc::new(DiffSource::new(workspace.clone())));
        }
        if self.series_candidate_provider.is_none() {
            self.series_candidate_provider =
                Some(Arc::new(WorkspaceSeriesCandidateProvider::new(workspace)));
        }
        if self.source_folder_locator.is_none() {
            self.source_folder_locator = Some(Arc::new(WorkspaceSourceFolderLocator));
        }
        if self.epub_import_manager.is_none() {
            self.epub_import_manager = Some(Arc::new(EpubImportManager::default()));
        }
        if self.validator.is_none() {
            self.validator = Some(Arc::new(Validator));
        }
        if self.quote_fixer.is_none() {
            self.quote_fixer = Some(Arc::new(QuoteFixer));
        }
        if self.whitespace_trimmer.is_none() {
            self.whitespace_trimmer = Some(Arc::new(WhitespaceTrimmer));
        }
        if self.word_analyzer.is_none() {
            self.word_analyzer = Some(Arc::new(WordAnalyzer));
        }
        if self.markdown_transformer.is_none() {
            self.markdown_transformer = Some(Arc::new(MarkdownTransformer));
        }
        if self.differ.is_none() {
            self.differ = Some(Arc::new(Differ));
        }
        if self.github_authenticator.is_none() {
            self.github_authenticator = Some(Arc::new(GitHubAuthenticator::new()));
        }
        if self.google_authenticator.is_none() {
            self.google_authenticator = Some(Arc::new(GoogleAuthenticator::new()));
        }
        self
    }

    /// Build the AppState with all configured dependencies
    ///
    /// # Panics
    /// Panics if workspace_path is not set or if any required dependency is missing.
    /// Use `with_defaults_for_remaining()` before calling `build()` to fill in missing deps.
    pub fn build(self) -> AppState {
        let workspace_path = self
            .workspace_path
            .expect("workspace_path is required - call .workspace_path() first");

        // Resource Access
        let git_access = self.git_access.expect(
            "git_access is required - call .with_git_access() or .with_defaults_for_remaining()",
        );
        let google_docs_access = self
            .google_docs_access
            .expect("google_docs_access is required");
        let pandoc_access = self.pandoc_access.expect("pandoc_access is required");
        let calibre_access = self.calibre_access.expect("calibre_access is required");
        let archive_access = self.archive_access.expect("archive_access is required");
        let diff_source = self.diff_source.expect("diff_source is required");
        let series_candidate_provider = self
            .series_candidate_provider
            .expect("series_candidate_provider is required");

        // Engines
        let validator = self.validator.expect("validator is required");
        let quote_fixer = self.quote_fixer.expect("quote_fixer is required");
        let whitespace_trimmer = self
            .whitespace_trimmer
            .expect("whitespace_trimmer is required");
        let word_analyzer = self.word_analyzer.expect("word_analyzer is required");
        let analysis_service = Arc::new(crate::analysis_cache::AnalysisService::new(
            word_analyzer.clone(),
        ));
        let markdown_transformer = self
            .markdown_transformer
            .expect("markdown_transformer is required");
        let image_reference_validator = self
            .image_reference_validator
            .unwrap_or_else(default_image_reference_validator);
        let google_docs_image_expander = self
            .google_docs_image_expander
            .unwrap_or_else(default_google_docs_image_expander);
        let differ = self.differ.expect("differ is required");

        // Authenticators
        let github_authenticator = self
            .github_authenticator
            .expect("github_authenticator is required");
        let google_authenticator = self
            .google_authenticator
            .expect("google_authenticator is required");

        // Build managers with injected dependencies
        let editorial = Arc::new(EditorialManager::new(
            self.translation_chapters
                .expect("translation_chapters is required"),
            self.editorial_transitions
                .expect("editorial_transitions is required"),
        ));
        let drafts = Arc::new(EditorialDraftManager::new(editorial.clone()));
        let structures = Arc::new(SourceStructureManager::new(
            drafts.clone(),
            self.source_structures
                .expect("source_structures is required"),
        ));
        let repository_manager = Arc::new(RepositoryManager::new(git_access.clone()));
        let google_docs_manager = Arc::new(GoogleDocsSyncManager::new(
            google_docs_access.clone(),
            google_docs_image_expander,
            image_reference_validator.clone(),
        ));
        let diff_manager = Arc::new(DiffManager::new(diff_source, differ));
        let ebook_publication_manager = Arc::new(EbookPublicationManager::new(
            validator,
            quote_fixer,
            whitespace_trimmer,
            word_analyzer,
            markdown_transformer,
            Arc::new(WordReplacer::new()),
            image_reference_validator,
            pandoc_access,
            calibre_access.clone(),
            archive_access,
            git_access,
            series_candidate_provider.clone(),
        ));
        let publication_readiness = Arc::new(PublicationReadinessManager::new(
            editorial.clone(),
            Arc::new(SourceCoverageManager::default()),
        ));
        let (publication_attempts, publication_attempt_issue) =
            match PublicationAttemptManager::local_default() {
                Ok(manager) => (Some(Arc::new(manager)), None),
                Err(error) => (
                    None,
                    Some(crate::publication_views::PublicationFailureView {
                        code: crate::publication_views::PublicationFailureCodeView::AttemptStoreUnavailable,
                        message: Some(error.to_string()),
                    }),
                ),
            };
        let publication = Arc::new(crate::publication::PublicationService::new(
            publication_readiness,
            publication_attempts,
            publication_attempt_issue,
            ebook_publication_manager.clone(),
        ));
        let publication_preview =
            Arc::new(crate::publication_preview::PublicationPreviewService::new(
                ebook_publication_manager.clone(),
            ));
        let book_ui_manager = Arc::new(Mutex::new(BookUIManager::new(self.use_mock_book_ui)));
        let cover_workflow = self.cover_workflow.unwrap_or_else(|| {
            let cli = DesignCraftCli::from_path();
            Arc::new(CoverWorkflow::new(
                Arc::new(cli.clone()),
                Arc::new(cli.clone()),
                Arc::new(cli.clone()),
                Arc::new(cli),
            ))
        });

        let generation_locks =
            Arc::new(iriebook::managers::generation_locks::ChapterGenerationLocks::new());
        let connections_root = self
            .connections_root
            .unwrap_or_else(default_connections_root);
        let translation_connections = Arc::new(match self.connections_vault {
            Some(vault) => TranslationConnections::with_vault(connections_root, vault),
            None => TranslationConnections::new(connections_root),
        });
        let source_folder_locator = self
            .source_folder_locator
            .expect("source_folder_locator is required");
        let epub_import_manager = self
            .epub_import_manager
            .expect("epub_import_manager is required");
        let companion_text = Arc::new(crate::companion_text::CompanionTextService::new(
            translation_connections.clone(),
            source_folder_locator,
        ));
        let translation_generation = Arc::new(
            crate::translation_generation::TranslationGenerationService::new(
                crate::translation_generation::production_manager(
                    editorial.clone(),
                    generation_locks.clone(),
                ),
                translation_connections.clone(),
            ),
        );
        let editorial_sessions =
            Arc::new(crate::editorial_sessions::EditorialSessions::with_managers(
                workspace_path.clone(),
                editorial.clone(),
                drafts,
                structures,
                generation_locks.clone(),
            ));
        let translation_auto = Arc::new(crate::translation_auto::TranslationAutoService::new(
            translation_generation.clone(),
            editorial_sessions.clone(),
        ));
        let translation_source_update = Arc::new(
            crate::translation_source_update::TranslationSourceUpdateService::new(
                crate::translation_source_update::production_manager(
                    editorial.clone(),
                    generation_locks.clone(),
                ),
                crate::translation_source_update::production_coverage(editorial.clone()),
                editorial_sessions.clone(),
                translation_connections.clone(),
            ),
        );
        let assessment_manager = Arc::new(
            iriebook::managers::translation_assessment::TranslationAssessmentManager::new(
                editorial.clone(),
                Arc::new(iriebook::engines::translation::context_budget::ContextBudgetEngine),
                generation_locks.clone(),
            ),
        );
        let translation_assessment = Arc::new(
            crate::translation_assessment::TranslationAssessmentService::new(
                assessment_manager,
                editorial_sessions.clone(),
                translation_connections.clone(),
            ),
        );
        let knowledge_revision_manager = Arc::new(
            iriebook::managers::translation_knowledge_revision::TranslationKnowledgeRevisionManager::new(
                editorial.clone(),
                Arc::new(iriebook::engines::translation::context_budget::ContextBudgetEngine),
                generation_locks.clone(),
            ),
        );
        let translation_knowledge_revision = Arc::new(
            crate::translation_knowledge_revision::TranslationKnowledgeRevisionService::new(
                knowledge_revision_manager,
                translation_connections.clone(),
            ),
        );
        AppState {
            editorial_sessions,
            generation_locks,
            translation_connections,
            companion_text,
            translation_generation,
            translation_auto,
            translation_source_update,
            translation_assessment,
            translation_knowledge_revision,
            publication,
            publication_preview,
            analysis_service,
            edition_manager: Arc::new(EditionManager),
            epub_import_manager,
            workspace_path,
            repository_manager,
            google_docs_manager,
            diff_manager,
            github_authenticator,
            google_authenticator,
            google_docs_client: google_docs_access,
            ebook_publication_manager,
            book_ui_manager,
            cover_workflow,
            calibre_access,
            series_candidate_provider,
        }
    }
}

impl AppState {
    pub fn generation_locks(
        &self,
    ) -> Arc<iriebook::managers::generation_locks::ChapterGenerationLocks> {
        self.generation_locks.clone()
    }

    pub fn editorial_sessions(&self) -> Arc<crate::editorial_sessions::EditorialSessions> {
        self.editorial_sessions.clone()
    }

    pub fn translation_connections(&self) -> Arc<TranslationConnections> {
        self.translation_connections.clone()
    }

    pub fn companion_text(&self) -> Arc<crate::companion_text::CompanionTextService> {
        self.companion_text.clone()
    }

    pub fn translation_generation(
        &self,
    ) -> Arc<crate::translation_generation::TranslationGenerationService> {
        self.translation_generation.clone()
    }

    pub fn translation_auto(&self) -> Arc<crate::translation_auto::TranslationAutoService> {
        self.translation_auto.clone()
    }

    pub fn translation_source_update(
        &self,
    ) -> Arc<crate::translation_source_update::TranslationSourceUpdateService> {
        self.translation_source_update.clone()
    }

    pub fn translation_assessment(
        &self,
    ) -> Arc<crate::translation_assessment::TranslationAssessmentService> {
        self.translation_assessment.clone()
    }

    pub fn translation_knowledge_revision(
        &self,
    ) -> Arc<crate::translation_knowledge_revision::TranslationKnowledgeRevisionService> {
        self.translation_knowledge_revision.clone()
    }

    pub fn publication(&self) -> Arc<crate::publication::PublicationService> {
        self.publication.clone()
    }

    pub fn publication_preview(
        &self,
    ) -> Arc<crate::publication_preview::PublicationPreviewService> {
        self.publication_preview.clone()
    }

    pub fn analysis_service(&self) -> Arc<crate::analysis_cache::AnalysisService> {
        self.analysis_service.clone()
    }

    pub fn edition_manager(&self) -> Arc<EditionManager> {
        self.edition_manager.clone()
    }

    pub fn epub_import_manager(&self) -> Arc<EpubImportManager> {
        self.epub_import_manager.clone()
    }

    /// Create new AppState with all managers initialized using production implementations
    ///
    /// This is the ONLY place where managers should be constructed in production.
    /// All dependencies are assembled here and cached for reuse.
    ///
    /// For testing with mock dependencies, use `AppStateBuilder` instead.
    pub fn new(workspace_path: PathBuf) -> Self {
        AppStateBuilder::new()
            .workspace_path(workspace_path)
            .with_defaults_for_remaining()
            .build()
    }

    /// Create a builder for custom dependency injection (useful for testing)
    pub fn builder() -> AppStateBuilder {
        AppStateBuilder::new()
    }

    /// Get repository manager for git operations
    pub fn repository_manager(&self) -> Arc<RepositoryManager> {
        self.repository_manager.clone()
    }

    /// Get Google Docs sync manager
    pub fn google_docs_manager(&self) -> Arc<GoogleDocsSyncManager> {
        self.google_docs_manager.clone()
    }

    /// Get diff manager for revision analysis
    pub fn diff_manager(&self) -> Arc<DiffManager> {
        self.diff_manager.clone()
    }

    /// Get GitHub authenticator
    pub fn github_authenticator(&self) -> Arc<GitHubAuthenticator> {
        self.github_authenticator.clone()
    }

    /// Get Google authenticator
    pub fn google_authenticator(&self) -> Arc<GoogleAuthenticator> {
        self.google_authenticator.clone()
    }

    /// Get Google Docs client
    pub fn google_docs_client(&self) -> Arc<dyn GoogleDocsAccess> {
        self.google_docs_client.clone()
    }

    /// Get workspace path
    pub fn workspace_path(&self) -> &Path {
        &self.workspace_path
    }

    /// Get ebook publication manager for EPUB generation
    pub fn ebook_publication_manager(&self) -> Arc<EbookPublicationManager> {
        self.ebook_publication_manager.clone()
    }

    /// Get Calibre access for viewing ebooks
    pub fn calibre_access(&self) -> Arc<dyn CalibreAccess> {
        self.calibre_access.clone()
    }

    /// Get book UI manager for cover loading and book operations
    pub fn book_ui_manager(&self) -> Arc<Mutex<BookUIManager>> {
        self.book_ui_manager.clone()
    }

    /// Get the cover workflow for ebook front and wrap operations
    pub fn cover_workflow(&self) -> Arc<CoverWorkflow> {
        self.cover_workflow.clone()
    }

    /// Get series candidate provider
    pub fn series_candidate_provider(&self) -> Arc<dyn SeriesCandidateProvider> {
        self.series_candidate_provider.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn test_app_state_initializes_all_managers() {
        let workspace_path = PathBuf::from("/test/workspace");
        let app_state = AppState::new(workspace_path.clone());

        // Verify workspace path is set correctly
        assert_eq!(app_state.workspace_path(), workspace_path.as_path());

        // Verify all managers are initialized (not panicking)
        let _repo_manager = app_state.repository_manager();
        let _google_manager = app_state.google_docs_manager();
        let _diff_manager = app_state.diff_manager();
        let _github_auth = app_state.github_authenticator();
        let _google_auth = app_state.google_authenticator();
        let _docs_client = app_state.google_docs_client();
        let _publication = app_state.publication();
        let _publication_preview = app_state.publication_preview();
        let cover = app_state.cover_workflow();
        assert!(Arc::ptr_eq(&cover, &app_state.cover_workflow()));
    }

    #[test]
    fn test_app_state_getters_return_same_instance() {
        let workspace_path = PathBuf::from("/test/workspace");
        let app_state = AppState::new(workspace_path);

        // Get managers multiple times
        let repo1 = app_state.repository_manager();
        let repo2 = app_state.repository_manager();

        let google1 = app_state.google_docs_manager();
        let google2 = app_state.google_docs_manager();

        let diff1 = app_state.diff_manager();
        let diff2 = app_state.diff_manager();

        // Verify they point to the same instance (Arc::ptr_eq checks pointer equality)
        assert!(Arc::ptr_eq(&repo1, &repo2));
        assert!(Arc::ptr_eq(&google1, &google2));
        assert!(Arc::ptr_eq(&diff1, &diff2));
    }

    #[test]
    fn test_app_state_workspace_path() {
        let workspace_path = PathBuf::from("/my/custom/workspace");
        let app_state = AppState::new(workspace_path.clone());

        assert_eq!(app_state.workspace_path(), workspace_path.as_path());
    }

    #[test]
    fn test_builder_with_defaults() {
        let workspace_path = PathBuf::from("/test/workspace");
        let app_state = AppStateBuilder::new()
            .workspace_path(workspace_path.clone())
            .with_defaults_for_remaining()
            .build();

        assert_eq!(app_state.workspace_path(), workspace_path.as_path());
        // Verify managers are created
        let _repo = app_state.repository_manager();
        let _docs = app_state.google_docs_manager();
        let _diff = app_state.diff_manager();
        let _pub = app_state.ebook_publication_manager();
        assert!(Arc::ptr_eq(
            &app_state.epub_import_manager(),
            &app_state.epub_import_manager()
        ));
    }

    #[test]
    fn test_builder_injects_the_series_candidate_provider() {
        struct StubProvider;

        impl SeriesCandidateProvider for StubProvider {
            fn candidates(&self) -> iriebook::utilities::series::SeriesCandidateSet {
                iriebook::utilities::series::SeriesCandidateSet::default()
            }
        }

        let provider: Arc<dyn SeriesCandidateProvider> = Arc::new(StubProvider);
        let app_state = AppStateBuilder::new()
            .workspace_path(PathBuf::from("/test/workspace"))
            .with_series_candidate_provider(provider.clone())
            .with_defaults_for_remaining()
            .build();

        assert!(Arc::ptr_eq(
            &app_state.series_candidate_provider(),
            &provider
        ));
    }

    #[test]
    fn test_builder_creates_same_result_as_new() {
        let workspace_path = PathBuf::from("/test/workspace");

        // Both methods should create working AppState instances
        let via_new = AppState::new(workspace_path.clone());
        let via_builder = AppStateBuilder::new()
            .workspace_path(workspace_path.clone())
            .with_defaults_for_remaining()
            .build();

        // Verify both have same workspace path
        assert_eq!(via_new.workspace_path(), via_builder.workspace_path());
    }

    #[test]
    fn test_builder_static_method() {
        let workspace_path = PathBuf::from("/test/workspace");
        let app_state = AppState::builder()
            .workspace_path(workspace_path.clone())
            .with_defaults_for_remaining()
            .build();

        assert_eq!(app_state.workspace_path(), workspace_path.as_path());
    }

    #[test]
    #[should_panic(expected = "workspace_path is required")]
    fn test_builder_panics_without_workspace() {
        AppStateBuilder::new().with_defaults_for_remaining().build();
    }

    #[test]
    #[should_panic(expected = "git_access is required")]
    fn test_builder_panics_without_dependencies() {
        AppStateBuilder::new()
            .workspace_path(PathBuf::from("/test"))
            .build();
    }
}
