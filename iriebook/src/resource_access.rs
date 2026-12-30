//! Resource Access layer - External resource abstraction
//!
//! Resource Access components encapsulate access to external resources:
//! - File I/O operations
//! - Configuration loading
//! - External tool execution (pandoc, calibre, zip)
//! - Git version control operations
//! - GitHub authentication
//! - Google OAuth authentication
//! - Google Docs API access
//! - Secure credential storage
//! - Diff source abstraction (filesystem and git revisions)
//!
//! Following the Righting Software Method, Resource Access:
//! - Abstracts "where to get data from"
//! - Hides implementation details of resource access
//! - Can be shared across Engines and Managers
//! - Makes testing easier through mocking/stubbing

pub mod archive;
pub mod assessment_store;
pub(crate) mod atomic_write;
pub mod barcode;
pub mod book_language;
pub mod calibre;
pub mod chapter_operations;
pub mod command;
pub mod config;
pub mod content_images;
pub mod cover_artifacts;
pub mod cover_artwork;
pub mod cover_design_usage;
pub mod cover_fields;
pub mod cover_store;
pub mod credential_storage;
pub mod design_library;
pub mod designcraft;
pub mod diff_source;
pub mod edge_artwork;
mod edition_deletion;
pub mod edition_files;
pub mod editorial_drafts;
pub mod editorial_migration;
pub mod editorial_retention;
pub mod editorial_store;
pub mod embedded_config;
pub mod epub_package;
pub mod file;
pub mod git;
mod git_snapshot_recovery;
pub mod github_auth;
pub mod google_auth;
pub mod google_docs;
pub mod pandoc;
pub mod pandoc_epub;
pub mod pdf_pages;
pub mod printed_edges;
pub mod publication_attempt_store;
pub mod publication_context;
pub mod publication_provenance;
pub mod remote_credentials;
pub mod series_catalog;
pub mod source_update_proposal_store;
pub mod state_write;
pub mod traits;
pub mod translation_connections;
pub mod translation_instructions;
pub mod translation_metadata;
pub mod translation_provider;
pub mod translation_providers;
pub mod translation_store;
pub mod workspace_walk;

// Re-export commonly used types for convenience
pub use credential_storage::CredentialStore;
pub use designcraft::{
    DesignCraftCli, DesignCraftFrontRenderer, DesignCraftInspection, DesignCraftInspector,
    DesignCraftPreflightAccess, DesignCraftVersion, DesignCraftWrapRenderer,
};
pub use diff_source::{DiffSource, DiffSourceAccess};
pub use git::GitClient;
pub use github_auth::{DeviceFlowData, GitHubAuthenticator, PollResult};
pub use google_auth::{AuthCodeTokenResponse, AuthFlow, GoogleAuthenticator};
pub use google_docs::GoogleDocsClient;
pub use series_catalog::{SeriesCandidateProvider, WorkspaceSeriesCandidateProvider};
pub use traits::GoogleDocInfo;
