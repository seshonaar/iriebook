//! Book-wide auto-translation.
//!
//! The service is split by reason for change: contracts, lifecycle/preview, chapter loop,
//! and the editorial application seam.

mod editorial;
mod run;
mod service;
mod types;

pub use service::TranslationAutoService;
pub use types::*;
