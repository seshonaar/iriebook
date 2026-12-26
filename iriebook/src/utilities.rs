//! Utility layer - Cross-cutting concerns
//!
//! Utilities provide common infrastructure used by all other components:
//! - Type definitions (NewType pattern for type safety)
//! - Error handling (custom error types with rich context)
//!
//! Following the Righting Software Method, Utilities:
//! - Are non-volatile (rarely change)
//! - Provide cross-cutting concerns
//! - Can be accessed from any layer
//! - Do not contain business logic

pub mod analysis_cache_key;
pub mod assessment;
pub mod barcode;
pub mod book_language;
pub mod book_style;
pub mod chapter_operations;
pub mod content_image_layout;
pub mod cover_effective;
pub mod cover_field_config;
pub mod cover_metadata;
pub mod cover_rich_text;
pub mod cover_starter;
pub mod cover_storage;
pub mod cover_style;
pub mod cover_template;
pub mod cover_text_breaks;
pub mod diff_trimmer;
pub mod editorial;
pub mod editorial_drafts;
pub mod editorial_retention;
pub mod error;
pub mod hash;
pub mod isbn;
pub mod knowledge_import;
pub mod knowledge_revision;
pub mod print_cover;
pub mod print_defaults;
pub mod printed_edges;
pub mod publication_attempt;
pub mod publication_context;
pub mod publication_findings;
pub mod publication_language;
pub mod publication_readiness;
pub mod series;
pub mod source_coverage;
pub mod source_evolution;
pub mod source_structure;
pub mod source_update_application;
pub mod source_update_proposal;
pub mod translation;
pub mod translation_chapters;
pub mod translation_knowledge;
pub mod translation_metadata;
pub mod types;
pub mod wrap_pdf_standard;
