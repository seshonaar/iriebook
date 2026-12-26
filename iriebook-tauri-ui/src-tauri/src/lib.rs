//! Tauri application entry point
//!
//! This module is the thin Tauri layer that wires up commands and events.
//! All business logic is delegated to iriebook-ui-common or iriebook crates.

mod blocking;
mod books;
mod cloud;
mod content_images;
mod cover;
mod diff;
mod editorial;
mod external_open;
mod git;
mod infrastructure;
mod publication;
mod state;
mod translation_assessment;
mod translation_auto;
mod translation_generation;
mod translation_knowledge;
mod translation_source_update;
mod translation_structure_validation;
mod translations;
mod updater;

use std::path::PathBuf;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

/// Initialize the tracing subscriber for logging
///
/// Sets up dual output:
/// - Console (stderr) for development
/// - JSON file logging with daily rotation for production debugging
fn init_tracing() {
    // Determine log directory - use platform-specific data directory
    let log_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("iriebook")
        .join("logs");

    // Create log directory if it doesn't exist
    if let Err(e) = std::fs::create_dir_all(&log_dir) {
        eprintln!("Warning: Failed to create log directory: {}", e);
    }

    // Set up file appender with daily rotation
    let file_appender = RollingFileAppender::new(Rotation::DAILY, &log_dir, "iriebook.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);

    // Store guard in a Box::leak to keep it alive for the program's lifetime
    // This is intentional - the guard must live as long as the application
    Box::leak(Box::new(_guard));

    // Set up filter - default to info for iriebook crates
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("iriebook=info,iriebook_ui_common=info"));

    // Build the subscriber with both console and file layers
    tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(std::io::stderr))
        .with(fmt::layer().with_writer(non_blocking).json())
        .init();

    tracing::info!("Logging initialized - log directory: {}", log_dir.display());
}

use iriebook_ui_common::{
    BookListChangedEvent, CoverReloadEvent, GitOperationProgressEvent,
    GoogleDocsBatchSyncUpdateEvent, GoogleDocsProgressEvent, ProcessingUpdateEvent,
    translation_assessment::{
        TranslationAssessmentFailedEvent, TranslationAssessmentFinishedEvent,
        TranslationAssessmentProgressEvent,
    },
    translation_auto::{
        TranslationAutoFailedEvent, TranslationAutoFinishedEvent, TranslationAutoProgressEvent,
    },
    translation_generation::{
        TranslationGenerationFailedEvent, TranslationGenerationFinishedEvent,
        TranslationGenerationProgressEvent,
    },
    translation_knowledge_revision::{
        KnowledgeRevisionFailedEvent, KnowledgeRevisionFinishedEvent,
        KnowledgeRevisionProgressEvent,
    },
    translation_source_update::{
        TranslationSourceUpdateFailedEvent, TranslationSourceUpdateFinishedEvent,
        TranslationSourceUpdateProgressEvent,
    },
};
use state::{AppStateHolder, GoogleAuthState};

fn bindings_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![
            // Infrastructure: session, dialogs, utilities
            infrastructure::load_session,
            infrastructure::save_session,
            infrastructure::set_publication_options,
            infrastructure::set_pdf_profile,
            infrastructure::get_pdf_page_profiles,
            infrastructure::init_mock_state,
            infrastructure::select_folder,
            infrastructure::select_file,
            infrastructure::select_files,
            infrastructure::open_folder,
            infrastructure::open_file,
            infrastructure::get_book_satellite_files,
            infrastructure::open_book_satellite_file,
            infrastructure::open_browser,
            infrastructure::open_authoring_guide,
            // Books: scanning, covers, metadata, processing, CRUD
            books::scan_books,
            books::load_cover_image,
            books::load_book_metadata,
            books::save_book_metadata,
            books::load_book_config_file,
            books::save_book_config_file,
            books::get_book_style_options,
            books::save_book_style_options,
            books::get_autocomplete_authors,
            books::get_autocomplete_series,
            books::replace_cover_image,
            books::get_book_pdf_profile,
            books::get_book_pdf_profile_document,
            books::get_book_pdf_profile_defaults,
            books::save_book_pdf_profile_document,
            // Cover: DesignCraft ebook front and paperback wrap
            cover::cover_panel_state,
            cover::cover_designs_state,
            cover::cover_design_create,
            cover::cover_design_duplicate,
            cover::cover_design_rename,
            cover::cover_design_reset_to_default,
            cover::cover_design_delete,
            cover::cover_design_import,
            cover::cover_design_path,
            cover::cover_associate_design,
            cover::cover_set_artwork,
            cover::cover_clear_artwork,
            cover::cover_save_custom_variables,
            cover::cover_save_fields,
            cover::cover_toggle_field_formatting,
            cover::cover_save_setup,
            cover::cover_profile_page_count,
            cover::cover_preview_front,
            cover::cover_adopt_front,
            cover::cover_preview_wrap,
            cover::cover_export_wrap,
            // Content images: catalog and mutations for a book's images/ folder
            content_images::content_images_state,
            content_images::content_images_import,
            content_images::content_images_replace,
            content_images::content_images_rename,
            content_images::content_images_delete,
            content_images::content_images_save_layout,
            books::get_book_outputs,
            books::start_processing,
            books::add_book,
            books::check_duplicate,
            books::delete_book,
            books::change_book_file,
            books::get_book_analysis,
            translations::get_book_list_view,
            translations::reconcile_book_collection,
            translations::restore_book_collection,
            translations::create_translation_edition,
            // Edition publication: readiness, explicit consent, preview and recovery
            publication::publication_view,
            publication::publication_start,
            publication::publication_confirm,
            publication::publication_resume,
            publication::publication_abandon,
            publication::publication_preview,
            // Editorial: all state and workflows remain in shared Rust sessions
            editorial::editorial_open,
            editorial::editorial_inspect_open,
            editorial::editorial_recover_open,
            editorial::editorial_checkpoints,
            editorial::editorial_resume,
            editorial::editorial_apply,
            editorial::editorial_settle,
            editorial::editorial_switch_library,
            editorial::editorial_reconnect,
            editorial::editorial_live_recovery,
            editorial::editorial_get_latest,
            editorial::editorial_inspect_library_status,
            editorial::editorial_confirm_library_status,
            editorial::editorial_inspect_status,
            editorial::editorial_confirm_status,
            editorial::editorial_git_save,
            editorial::editorial_metadata_refresh_preview,
            editorial::editorial_source_preview,
            editorial::editorial_source_plan,
            editorial::editorial_recover,
            // Translation: machine-local connections and generation
            translation_generation::translation_connections_view,
            translation_generation::translation_connections_upsert,
            translation_generation::translation_connections_remove,
            translation_generation::translation_connections_duplicate,
            translation_generation::translation_connections_set_role,
            translation_generation::translation_connections_discover_models,
            translation_generation::translation_connections_store_secret,
            translation_generation::translation_connections_clear_secret,
            translation_generation::translation_generation_preview,
            translation_generation::translation_generation_regenerate,
            translation_generation::translation_generation_start,
            translation_generation::translation_generation_cancel,
            translation_generation::translation_generation_acknowledge,
            translation_generation::translation_generation_operations,
            translation_generation::translation_generation_operation,
            translation_generation::translation_generation_assembled,
            translation_generation::translation_generation_set_knowledge_before,
            // Translation: book-wide auto run over unaccepted chapters
            translation_auto::translation_auto_preview,
            translation_auto::translation_auto_start,
            translation_auto::translation_auto_cancel,
            translation_auto::translation_auto_status,
            // Translation: assessment runs, reports, findings and apply
            translation_assessment::translation_assessment_view,
            translation_assessment::translation_assessment_start,
            translation_assessment::translation_assessment_cancel,
            translation_assessment::translation_assessment_acknowledge,
            translation_assessment::translation_assessment_preview,
            translation_assessment::translation_assessment_apply,
            translation_assessment::translation_overlays,
            // Translation: book-level structure validation over saved chapters
            translation_structure_validation::translation_structure_validation,
            translation_structure_validation::translation_structure_correction_apply,
            // Translation: source freshness, narrow updates and publication retirement
            translation_source_update::translation_source_coverage,
            translation_source_update::translation_source_update_preview,
            translation_source_update::translation_source_update_start,
            translation_source_update::translation_source_update_cancel,
            translation_source_update::translation_source_update_acknowledge,
            translation_source_update::translation_source_update_operations,
            translation_source_update::translation_source_update_operation,
            translation_source_update::translation_source_proposal,
            translation_source_update::translation_source_apply,
            translation_source_update::translation_source_resolve,
            translation_source_update::translation_source_advance,
            translation_source_update::translation_source_retire,
            // Translation: manual instructions and knowledge entries
            translation_knowledge::translation_instructions_view,
            translation_knowledge::translation_instructions_save,
            translation_knowledge::translation_knowledge_view,
            translation_knowledge::translation_knowledge_add,
            translation_knowledge::translation_knowledge_replace,
            translation_knowledge::translation_knowledge_set_status,
            translation_knowledge::translation_knowledge_remove,
            translation_knowledge::translation_knowledge_revision_view,
            translation_knowledge::translation_knowledge_revision_start,
            translation_knowledge::translation_knowledge_revision_apply,
            translation_knowledge::translation_knowledge_revision_reconcile,
            translation_knowledge::translation_knowledge_revision_cancel,
            translation_knowledge::translation_knowledge_import_preview,
            translation_knowledge::translation_knowledge_import_adopt,
            translation_knowledge::translation_knowledge_import_copy_instructions,
            // Cloud: GitHub auth
            cloud::github_device_flow_start,
            cloud::github_device_flow_poll,
            cloud::github_store_token,
            cloud::github_check_auth,
            cloud::github_logout,
            // Cloud: Google auth
            cloud::google_auth_start,
            cloud::google_auth_cancel,
            cloud::google_check_auth,
            cloud::google_logout,
            // Cloud: Google Docs
            cloud::google_list_docs,
            cloud::google_link_doc,
            cloud::google_add_book_from_doc,
            cloud::google_sync_doc,
            cloud::google_sync_selected,
            cloud::google_unlink_doc,
            // Git: repository operations
            git::git_check_initialized,
            git::git_clone_repository,
            git::git_sync,
            git::git_save,
            git::git_reset_local_changes,
            git::git_get_log,
            git::git_get_status,
            git::git_get_remote_url,
            // Diff: viewing changes
            diff::git_get_revision_diffs,
            diff::git_get_local_diffs,
            diff::get_book_processing_diff,
            // Updater
            updater::check_for_updates,
        ])
        .events(tauri_specta::collect_events![
            ProcessingUpdateEvent,
            GitOperationProgressEvent,
            GoogleDocsProgressEvent,
            GoogleDocsBatchSyncUpdateEvent,
            BookListChangedEvent,
            CoverReloadEvent,
            TranslationGenerationProgressEvent,
            TranslationGenerationFinishedEvent,
            TranslationGenerationFailedEvent,
            TranslationAutoProgressEvent,
            TranslationAutoFinishedEvent,
            TranslationAutoFailedEvent,
            TranslationAssessmentProgressEvent,
            TranslationAssessmentFinishedEvent,
            TranslationAssessmentFailedEvent,
            KnowledgeRevisionProgressEvent,
            KnowledgeRevisionFinishedEvent,
            KnowledgeRevisionFailedEvent,
            TranslationSourceUpdateProgressEvent,
            TranslationSourceUpdateFinishedEvent,
            TranslationSourceUpdateFailedEvent,
            updater::UpdateProgressEvent
        ])
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();
    let builder = bindings_builder();

    #[cfg(debug_assertions)]
    export_typescript_bindings(&builder);

    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .manage(GoogleAuthState::new())
        .manage(AppStateHolder::new())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(any(debug_assertions, test))]
fn export_typescript_bindings(builder: &tauri_specta::Builder<tauri::Wry>) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bindings.ts");
    builder
        .export(specta_typescript::Typescript::default(), &path)
        .expect("Failed to export TypeScript bindings");
    // Normalize the exporter's trailing whitespace; never hand-maintain generated types.
    let generated = std::fs::read_to_string(&path).expect("Failed to read generated bindings");
    let formatted = generated
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(path, formatted).expect("Failed to normalize generated bindings");
}

#[cfg(test)]
#[path = "bindings_tests.rs"]
mod bindings_tests;

#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;
