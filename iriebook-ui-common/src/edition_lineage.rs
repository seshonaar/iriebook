//! One resolution of an edition's place in a library.
//!
//! The editorial workspace and generation both need the same two paths, resolved the same
//! way: an edition inside the active library and the original manuscript it descends from.
//! Keeping one function here means a second caller cannot invent a slightly different
//! interpretation of lineage.

use crate::{book_catalog::BookIdentity, book_scanner::scan_for_books};
use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};

/// Resolve an edition and its source manuscript against one library.
///
/// Both must be discovered books with unambiguous lineage; anything else is a refusal, never
/// a fallback. The returned source is the original's manuscript file, the same path the
/// editorial workspace uses; callers that need the source book folder take its parent.
pub fn resolve_edition_source(library: &Path, edition: &Path) -> Result<(PathBuf, PathBuf)> {
    let root = library
        .canonicalize()
        .context("Library folder is unavailable")?;
    let edition = edition
        .canonicalize()
        .context("Edition folder is unavailable")?;
    ensure!(
        edition.starts_with(&root) && edition != root,
        "Edition must be inside the active library"
    );
    let books = scan_for_books(&root)?;
    let book = books
        .iter()
        .find(|b| b.path.as_path().parent() == Some(edition.as_path()))
        .context("Edition is not a discovered book in the active library")?;
    match &book.identity {
        BookIdentity::Translation {
            source_path: Some(source),
            issues,
            ..
        } if issues.is_empty() => {
            let source = source.canonicalize()?;
            ensure!(
                source.starts_with(&root),
                "Source must remain inside the active library"
            );
            Ok((edition, source))
        }
        _ => bail!("An edition must have unambiguous library lineage to resolve its source"),
    }
}
