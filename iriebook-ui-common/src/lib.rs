//! Framework-agnostic UI common utilities for IrieBook
//!
//! This library contains shared functionality that can be used
//! across different UI frameworks (Slint, web, CLI, etc.)

pub mod actions;
pub mod analysis_cache;
pub mod app_state;
pub mod batch_google_docs_sync;
pub mod batch_processing;
pub mod book_catalog;
pub mod book_reconciliation;
pub mod book_satellites;
pub mod book_scanner;
pub mod book_style;
pub mod book_viewing;
pub mod build_report;
pub mod collection_management;
pub mod content_images;
pub mod cover_composition;
pub mod cover_designs_panel;
pub mod cover_panel;
pub mod default_paths;
pub mod diff_commands;
mod edition_discovery;
pub mod edition_lineage;
pub mod edition_operations;
pub mod editorial_commands;
pub mod editorial_git;
pub mod editorial_libraries;
pub mod editorial_sessions;
pub mod editorial_sync;
pub mod git_operations;
pub mod git_state;
pub mod google_auth_operations;
pub mod google_docs_operations;
pub mod help_page;
pub mod image_loading;
pub mod managers;
pub mod metadata_utils;
pub mod pdf_profiles;
pub mod processing;
pub mod publication;
mod publication_failure;
mod publication_outcome;
pub mod publication_preview;
mod publication_run;
pub mod publication_views;
mod run_progress;
pub mod session;
pub mod translation_assessment;
pub mod translation_auto;
pub mod translation_connections;
pub mod translation_generation;
pub mod translation_knowledge;
pub mod translation_knowledge_import;
pub mod translation_knowledge_revision;
pub mod translation_overlays;
pub mod translation_source_update;
pub mod translation_structure_validation;
pub mod ui_state;

// Re-export commonly used types
pub use actions::{AppAction, LogEntryPayload, LogEntryType, ProcessingProgress};
pub use analysis_cache::{AnalysisResponse, AnalysisService};
pub use app_state::AppState;
pub use batch_google_docs_sync::BatchGoogleDocsSyncProcessor;
pub use batch_processing::BatchProcessor;
pub use book_satellites::{
    BookSatelliteFile, ensure_book_satellite_file, is_known_book_satellite_file,
    known_book_satellite_files,
};
pub use book_scanner::scan_for_books;
pub use book_style::{get_book_style_options, save_book_style_options};
pub use book_viewing::{BookOutputFormat, BookOutputLink, get_available_book_outputs};
pub use build_report::{
    BuildFindingKindView, BuildFindingRoleView, BuildFindingView, BuildFormatView,
    BuildOutcomeView, BuildReportView, BuildSourceView,
};
pub use collection_management::{
    AddBookError, AddBookErrorCode, AddBookResult, ChangeBookResult, EpubImportSummary,
    add_book_with_rescan, change_book_with_rescan, check_for_duplicate, delete_book_with_rescan,
};
pub use content_images::{
    ContentImageChapterOption, ContentImageImportConflict, ContentImageImportDecision,
    ContentImageImportDecisionKind, ContentImageImportOutcome, ContentImageRow, ContentImagesState,
    content_images_delete, content_images_import, content_images_rename, content_images_replace,
    content_images_save_layout, content_images_state,
};
pub use cover_panel::{
    CoverDesignView, CoverFieldInput, CoverFieldKind, CoverFieldRowView, CoverLastExportView,
    CoverPanelFailure, CoverPanelState, CoverPreviewView, CoverSetupInput, CoverSetupView,
    CoverVariableView, CoverWrapPreviewView,
};
pub use default_paths::get_default_library_path;
pub use diff_commands::{
    RevisionDiff, get_book_processing_diff, get_local_diffs, get_revision_diffs,
};
pub use git_operations::{
    check_initialized, clone_repository, get_commit_history, get_remote_url, get_sync_status,
    reset_repository, save_repository, sync_repository,
};
pub use git_state::{DeviceFlowInfo, GitAuthStatus, GitCommit, GitSyncStatus};
pub use google_auth_operations::{check_authenticated, list_documents, logout, start_auth_flow};
pub use google_docs_operations::{
    GoogleDocRef, add_book_from_google_doc, link_document, sync_document, unlink_document,
};
pub use help_page::write_help_page;
pub use image_loading::{
    CoverImageData, THUMBNAIL_HEIGHT, THUMBNAIL_WIDTH, load_cover_as_data_url, load_cover_data,
};
pub use iriebook::resource_access::file::{
    load_book_config, load_metadata, replace_cover_image, save_book_config, save_metadata,
};
pub use iriebook::utilities::book_style::BookStyleOptions;
pub use iriebook::utilities::content_image_layout::ContentImageLayoutSettings;
pub use iriebook::utilities::types::{BookConfig, BookMetadata, ReplacePair};
pub use managers::{
    BookUIManager, CoverLoadingEngine, CoverStatus, DefaultCoverLoadingEngine,
    MockCoverLoadingEngine, OnCoverLoaded,
};
pub use metadata_utils::{MetadataEditState, collect_distinct_authors, collect_distinct_series};
pub use pdf_profiles::{
    PdfProfileState, get_pdf_profile_document, get_pdf_profile_state, pdf_profile_defaults,
    save_pdf_profile_document,
};
pub use processing::{
    BookListChangedEvent, BookProcessingQueue, CoverReloadEvent, GitOperationProgressEvent,
    GoogleDocsBatchSyncEvent, GoogleDocsBatchSyncUpdateEvent, GoogleDocsProgressEvent,
    ProcessingEvent, ProcessingMessage, ProcessingUpdateEvent, SyncBookOutcome,
    process_single_book,
};
pub use session::{SessionData, load_session, save_session};
pub use ui_state::{BookInfo, BookPath, FolderPath, PublishEnabled, UiState, WordStatsEnabled};
