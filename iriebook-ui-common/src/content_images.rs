//! Content image catalog, layout manifest, and mutations for one book's `images/` folder.
//!
//! The catalog reports files, header facts, manuscript/satellite usage, layout choices, and
//! the core-owned Google Docs directive for each image. Mutations manage files under the
//! book's `images/` folder and the book-local `content-images.yaml` manifest. Rename and
//! Delete never edit the manuscript or satellite files; Replace and Optimize images rewrite
//! manuscript and known satellite references when an image path changes extension.

use crate::book_satellites::known_book_satellite_files;
use iriebook::engines::text_processing::markdown_transform::{
    content_image_manuscript_structure, validate_content_image_placement,
};
use iriebook::engines::{
    default_content_image_reference_engine, format_content_image_directive_with_layout,
    optimize_content_image, rewrite_content_image_references,
};
use iriebook::resource_access::content_images as content_image_store;
use iriebook::resource_access::file;
use iriebook::utilities::content_image_layout::ContentImageLayoutSettings;
use iriebook::utilities::error::IrieBookError;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImageRow {
    /// Book-relative path with `/` separators, e.g. `images/map.png`.
    pub relative_path: String,
    /// Filesystem path used by presentation for thumbnails and zoom previews.
    pub path: String,
    pub width_px: u32,
    pub height_px: u32,
    pub byte_size: u32,
    pub revision: String,
    /// Whether the active manuscript or a book satellite references this image.
    pub used: bool,
    /// Explicit layout choices stored for this image; empty when unconfigured.
    pub layout: ContentImageLayoutSettings,
    /// Core-owned Google Docs directive for placing this image in the manuscript.
    pub syntax: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImageChapterOption {
    /// 1-based position among published chapters, including unnumbered openings.
    pub ordinal: u32,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImagesState {
    pub images: Vec<ContentImageRow>,
    pub chapters: Vec<ContentImageChapterOption>,
    pub has_dedication: bool,
}

/// Explicit user choice for one conflicting import destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ContentImageImportDecisionKind {
    Overwrite,
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImageImportDecision {
    pub source_path: String,
    pub decision: ContentImageImportDecisionKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImageImportConflict {
    pub source_path: String,
    pub file_name: String,
    pub relative_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ContentImageImportOutcome {
    NeedsDecisions {
        conflicts: Vec<ContentImageImportConflict>,
    },
    Completed {
        state: ContentImagesState,
        imported: u32,
        overwritten: u32,
        skipped: u32,
    },
}

/// Result of optimizing every supported content image in place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ContentImageOptimizeOutcome {
    pub state: ContentImagesState,
    /// Number of files whose stored bytes or path changed.
    pub optimized: u32,
    /// Total catalog size before optimization.
    pub bytes_before: u32,
    /// Total catalog size after optimization.
    pub bytes_after: u32,
}

/// Read the content image catalog for the book at `book_path`.
pub fn content_images_state(book_path: &Path) -> Result<ContentImagesState, String> {
    let files = content_image_store::list(book_path).map_err(|error| error.to_string())?;
    let manifest =
        content_image_store::load_layout_manifest(book_path).map_err(|error| error.to_string())?;
    let used = referenced_targets(book_path)?;
    let manuscript = file::read_file(book_path).map_err(|error| error.to_string())?;
    let structure = content_image_manuscript_structure(&manuscript);
    let chapters = structure
        .chapters
        .into_iter()
        .enumerate()
        .map(|(index, title)| ContentImageChapterOption {
            ordinal: count(index + 1),
            title,
        })
        .collect();
    let images = files
        .into_iter()
        .map(|image| {
            let layout = manifest
                .get(&image.relative_path)
                .cloned()
                .unwrap_or_default();
            let syntax = format_content_image_directive_with_layout(&image.relative_path, &layout);
            ContentImageRow {
                relative_path: image.relative_path.clone(),
                path: image.path.to_string_lossy().into_owned(),
                width_px: image.width_px,
                height_px: image.height_px,
                byte_size: image.byte_size.min(u32::MAX as u64) as u32,
                revision: image.revision,
                used: used.contains(&image.relative_path),
                layout,
                syntax,
            }
        })
        .collect();
    Ok(ContentImagesState {
        images,
        chapters,
        has_dedication: structure.has_dedication,
    })
}

/// Persist one image's explicit layout choices and return the refreshed catalog.
pub fn content_images_save_layout(
    book_path: &Path,
    relative_path: &str,
    settings: &ContentImageLayoutSettings,
) -> Result<ContentImagesState, String> {
    let normalized = settings.normalized().map_err(|error| error.to_string())?;
    content_images_state(book_path)?;
    let mut manifest =
        content_image_store::load_layout_manifest(book_path).map_err(|error| error.to_string())?;
    if let Some(placement) = &normalized.placement {
        if let Some((other_path, _)) = manifest.iter().find(|(other_path, other)| {
            other_path.as_str() != relative_path
                && other
                    .placement
                    .as_ref()
                    .is_some_and(|existing| existing.occupies_same_slot(placement))
        }) {
            return Err(content_image_error(format!(
                "Content image '{relative_path}' page placement conflicts with '{other_path}', which already targets the same page placement"
            )));
        }
        let manuscript = file::read_file(book_path).map_err(|error| error.to_string())?;
        let structure = content_image_manuscript_structure(&manuscript);
        validate_content_image_placement(relative_path, placement, &structure)
            .map_err(|error| error.to_string())?;
        let manuscript_targets = default_content_image_reference_engine()
            .referenced_targets(&manuscript)
            .map_err(|error| error.to_string())?;
        if manuscript_targets
            .iter()
            .any(|target| target == relative_path)
        {
            return Err(content_image_error(format!(
                "Content image '{relative_path}' is placed automatically by its page placement and cannot also be referenced in the manuscript; remove its directive or Markdown reference from the manuscript"
            )));
        }
    }
    let path = content_image_store::resolve_relative(book_path, relative_path)
        .map_err(|error| error.to_string())?;
    content_image_store::require_regular_file(&path, "Content image")
        .map_err(|error| error.to_string())?;

    let previous = manifest.get(relative_path).cloned();
    let next = (!normalized.is_empty()).then_some(normalized);
    if previous != next {
        match next {
            Some(settings) => {
                manifest.insert(relative_path.to_string(), settings);
            }
            None => {
                manifest.remove(relative_path);
            }
        }
        content_image_store::save_layout_manifest(book_path, &manifest)
            .map_err(|error| error.to_string())?;
    }
    content_images_state(book_path)
}

struct ImportCandidate {
    source_path: String,
    source: PathBuf,
    file_name: String,
    relative_path: String,
    destination: PathBuf,
    exists: bool,
    bytes: Vec<u8>,
}

struct ContentImageFileChange {
    old_path: PathBuf,
    new_path: PathBuf,
    old_bytes: Vec<u8>,
    new_bytes: Vec<u8>,
}

struct TextDocumentChange {
    path: PathBuf,
    old_content: String,
    new_content: String,
}

fn content_image_error(message: impl Into<String>) -> String {
    IrieBookError::ContentImage(message.into()).to_string()
}

fn count(value: usize) -> u32 {
    value.min(u32::MAX as usize) as u32
}

fn bytes_u32(value: u64) -> u32 {
    value.min(u32::MAX as u64) as u32
}

fn read_source_bytes(source: &Path) -> Result<Vec<u8>, String> {
    content_image_store::read_contents(source).map_err(|error| {
        content_image_error(format!(
            "Failed to read source image '{}': {error}",
            source.display()
        ))
    })
}

fn optimize_for_storage(
    bytes: &[u8],
    storage_file_name: &str,
) -> Result<(String, Vec<u8>), String> {
    let optimized =
        optimize_content_image(bytes, storage_file_name).map_err(|error| error.to_string())?;
    content_image_store::validate_file_name(&optimized.file_name)
        .map_err(|error| error.to_string())?;
    Ok((optimized.file_name, optimized.bytes))
}

fn replace_file_name(relative_path: &str, new_file_name: &str) -> Result<String, String> {
    relative_path
        .rsplit_once('/')
        .map(|(folder, _)| format!("{folder}/{new_file_name}"))
        .ok_or_else(|| content_image_error(format!("Invalid content image path: {relative_path}")))
}

fn collect_reference_rewrites(
    book_path: &Path,
    replacements: &BTreeMap<String, String>,
) -> Result<Vec<TextDocumentChange>, String> {
    if replacements.is_empty() {
        return Ok(Vec::new());
    }
    let mut changes = Vec::new();
    let manuscript = file::read_file(book_path).map_err(|error| error.to_string())?;
    let rewritten = rewrite_content_image_references(&manuscript, replacements);
    if rewritten != manuscript {
        changes.push(TextDocumentChange {
            path: book_path.to_path_buf(),
            old_content: manuscript,
            new_content: rewritten,
        });
    }
    let book_folder = file::get_book_folder(book_path);
    for satellite in known_book_satellite_files() {
        let path = book_folder.join(&satellite.file_name);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(content_image_error(format!(
                    "Failed to inspect {}: {error}",
                    path.display()
                )));
            }
        };
        if !metadata.file_type().is_file() {
            continue;
        }
        let content = file::read_file(&path).map_err(|error| error.to_string())?;
        let rewritten = rewrite_content_image_references(&content, replacements);
        if rewritten != content {
            changes.push(TextDocumentChange {
                path,
                old_content: content,
                new_content: rewritten,
            });
        }
    }
    Ok(changes)
}

fn apply_content_image_mutation(
    book_path: &Path,
    images: &[ContentImageFileChange],
    manifest_before: &BTreeMap<String, ContentImageLayoutSettings>,
    manifest_after: &BTreeMap<String, ContentImageLayoutSettings>,
    documents: &[TextDocumentChange],
) -> Result<(), String> {
    let mut written_images: Vec<usize> = Vec::new();
    let mut removed_originals: Vec<usize> = Vec::new();
    let mut manifest_written = false;
    let mut written_documents = 0usize;
    let outcome = (|| -> Result<(), String> {
        for (index, image) in images.iter().enumerate() {
            content_image_store::write_contents(&image.new_path, &image.new_bytes)
                .map_err(|error| error.to_string())?;
            written_images.push(index);
            if image.new_path != image.old_path {
                content_image_store::remove_path(&image.old_path)
                    .map_err(|error| error.to_string())?;
                removed_originals.push(index);
            }
        }
        if manifest_after != manifest_before {
            content_image_store::save_layout_manifest(book_path, manifest_after)
                .map_err(|error| error.to_string())?;
            manifest_written = true;
        }
        for document in documents {
            file::write_file(&document.path, &document.new_content)
                .map_err(|error| error.to_string())?;
            written_documents += 1;
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        for document in documents.iter().take(written_documents).rev() {
            let _ = file::write_file(&document.path, &document.old_content);
        }
        if manifest_written {
            let _ = content_image_store::save_layout_manifest(book_path, manifest_before);
        }
        for &index in removed_originals.iter().rev() {
            let image = &images[index];
            let _ = content_image_store::write_contents(&image.old_path, &image.old_bytes);
        }
        for &index in written_images.iter().rev() {
            let image = &images[index];
            if image.new_path != image.old_path {
                let _ = content_image_store::remove_path(&image.new_path);
            } else {
                let _ = content_image_store::write_contents(&image.old_path, &image.old_bytes);
            }
        }
        return Err(error);
    }
    Ok(())
}

fn validate_import_source(source_path: &str) -> Result<(PathBuf, String), String> {
    let source = PathBuf::from(source_path);
    let file_name =
        content_image_store::source_file_name(&source).map_err(|error| error.to_string())?;
    content_image_store::validate_file_name(&file_name).map_err(|error| error.to_string())?;
    if !content_image_store::is_supported_import_path(&source) {
        return Err(content_image_error(format!(
            "Unsupported image format for '{file_name}': expected png, jpg, or jpeg"
        )));
    }
    let metadata = fs::metadata(&source).map_err(|error| {
        content_image_error(format!(
            "Failed to read source image '{}': {error}",
            source.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(content_image_error(format!(
            "Source image is not a regular file: {}",
            source.display()
        )));
    }
    Ok((source, file_name))
}

/// Import selected image files into the book's `images/` folder, resolving conflicts only
/// with explicit per-file decisions.
pub fn content_images_import(
    book_path: &Path,
    source_paths: &[String],
    decisions: &[ContentImageImportDecision],
) -> Result<ContentImageImportOutcome, String> {
    content_images_state(book_path)?;

    let mut candidates = Vec::with_capacity(source_paths.len());
    let mut seen_names = HashSet::new();
    for source_path in source_paths {
        let (source, source_file_name) = validate_import_source(source_path)?;
        let source_bytes = read_source_bytes(&source)?;
        let (file_name, bytes) = optimize_for_storage(&source_bytes, &source_file_name)?;
        if !seen_names.insert(file_name.clone()) {
            return Err(content_image_error(format!(
                "Multiple selected images have the same file name: {file_name}"
            )));
        }
        let relative_path = format!("images/{file_name}");
        let destination = content_image_store::folder(book_path).join(&file_name);
        let exists =
            content_image_store::path_exists(&destination).map_err(|error| error.to_string())?;
        candidates.push(ImportCandidate {
            source_path: source_path.clone(),
            source,
            file_name,
            relative_path,
            destination,
            exists,
            bytes,
        });
    }

    let conflict_sources: HashSet<&str> = candidates
        .iter()
        .filter(|candidate| candidate.exists)
        .map(|candidate| candidate.source_path.as_str())
        .collect();
    let mut decisions_by_source: HashMap<&str, ContentImageImportDecisionKind> = HashMap::new();
    for decision in decisions {
        if !candidates
            .iter()
            .any(|candidate| candidate.source_path == decision.source_path)
        {
            return Err(content_image_error(format!(
                "Import decision references an unselected image: {}",
                decision.source_path
            )));
        }
        if decisions_by_source.contains_key(decision.source_path.as_str()) {
            return Err(content_image_error(format!(
                "Duplicate import decision for: {}",
                decision.source_path
            )));
        }
        if !conflict_sources.contains(decision.source_path.as_str()) {
            return Err(content_image_error(format!(
                "Import decision is only valid for a destination conflict: {}",
                decision.source_path
            )));
        }
        decisions_by_source.insert(decision.source_path.as_str(), decision.decision);
    }

    let unresolved: Vec<&ImportCandidate> = candidates
        .iter()
        .filter(|candidate| {
            candidate.exists && !decisions_by_source.contains_key(candidate.source_path.as_str())
        })
        .collect();
    if !unresolved.is_empty() {
        return Ok(ContentImageImportOutcome::NeedsDecisions {
            conflicts: unresolved
                .into_iter()
                .map(|candidate| ContentImageImportConflict {
                    source_path: candidate.source_path.clone(),
                    file_name: candidate.file_name.clone(),
                    relative_path: candidate.relative_path.clone(),
                })
                .collect(),
        });
    }

    for candidate in &candidates {
        if candidate.exists
            && decisions_by_source.get(candidate.source_path.as_str())
                == Some(&ContentImageImportDecisionKind::Overwrite)
        {
            content_image_store::require_regular_file(&candidate.destination, "Destination image")
                .map_err(|error| error.to_string())?;
        }
    }

    let has_writes = candidates.iter().any(|candidate| {
        decisions_by_source.get(candidate.source_path.as_str())
            != Some(&ContentImageImportDecisionKind::Skip)
    });
    if has_writes {
        content_image_store::ensure_images_folder(book_path).map_err(|error| error.to_string())?;
    }

    let mut imported = 0usize;
    let mut overwritten = 0usize;
    let mut skipped = 0usize;
    for candidate in &candidates {
        let decision = decisions_by_source
            .get(candidate.source_path.as_str())
            .copied();
        if decision == Some(ContentImageImportDecisionKind::Skip) {
            skipped += 1;
            continue;
        }
        if candidate.exists {
            content_image_store::require_regular_file(&candidate.destination, "Destination image")
                .map_err(|error| error.to_string())?;
            if content_image_store::same_file(&candidate.source, &candidate.destination)
                .map_err(|error| error.to_string())?
            {
                skipped += 1;
                continue;
            }
        }
        content_image_store::write_contents(&candidate.destination, &candidate.bytes)
            .map_err(|error| error.to_string())?;
        if candidate.exists {
            overwritten += 1;
        } else {
            imported += 1;
        }
    }

    let state = content_images_state(book_path)?;
    Ok(ContentImageImportOutcome::Completed {
        state,
        imported: count(imported),
        overwritten: count(overwritten),
        skipped: count(skipped),
    })
}

/// Replace an existing content image through the same compression policy as import.
///
/// The stored file may change extension when the policy picks a different encoding; layout
/// entries and manuscript or satellite references move with it.
pub fn content_images_replace(
    book_path: &Path,
    relative_path: &str,
    source_path: &str,
) -> Result<ContentImagesState, String> {
    let state = content_images_state(book_path)?;
    let destination = content_image_store::resolve_relative(book_path, relative_path)
        .map_err(|error| error.to_string())?;
    content_image_store::require_regular_file(&destination, "Content image")
        .map_err(|error| error.to_string())?;
    let (source, _) = validate_import_source(source_path)?;
    let existing_file_name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            content_image_error(format!("Invalid content image path: {relative_path}"))
        })?;
    let source_bytes = read_source_bytes(&source)?;
    let (stored_file_name, new_bytes) = optimize_for_storage(&source_bytes, existing_file_name)?;
    let new_relative_path = replace_file_name(relative_path, &stored_file_name)?;
    let new_destination = destination.with_file_name(&stored_file_name);
    let old_bytes = content_image_store::read_contents(&destination).map_err(|error| {
        content_image_error(format!(
            "Failed to read content image '{relative_path}': {error}"
        ))
    })?;
    if new_destination == destination && new_bytes == old_bytes {
        return Ok(state);
    }
    if new_destination != destination
        && content_image_store::path_exists(&new_destination).map_err(|error| error.to_string())?
    {
        return Err(content_image_error(format!(
            "An image named '{stored_file_name}' already exists"
        )));
    }
    let manifest_before =
        content_image_store::load_layout_manifest(book_path).map_err(|error| error.to_string())?;
    let mut manifest_after = manifest_before.clone();
    let mut replacements = BTreeMap::new();
    if new_relative_path != relative_path {
        if manifest_before.contains_key(&new_relative_path) {
            return Err(content_image_error(format!(
                "Content image layout already has an entry for '{new_relative_path}'"
            )));
        }
        if let Some(layout) = manifest_after.remove(relative_path) {
            manifest_after.insert(new_relative_path.clone(), layout);
        }
        replacements.insert(relative_path.to_string(), new_relative_path.clone());
    }
    let documents = collect_reference_rewrites(book_path, &replacements)?;
    let changes = [ContentImageFileChange {
        old_path: destination,
        new_path: new_destination,
        old_bytes,
        new_bytes,
    }];
    apply_content_image_mutation(
        book_path,
        &changes,
        &manifest_before,
        &manifest_after,
        &documents,
    )?;
    content_images_state(book_path)
}

/// Optimize every supported content image in place according to the core compression policy.
///
/// Converted PNG images may change extension; layout entries and manuscript or satellite
/// references are updated with them. Unsupported files and images the policy keeps unchanged
/// are left alone. Collisions and malformed state are rejected before any write.
pub fn content_images_optimize(book_path: &Path) -> Result<ContentImageOptimizeOutcome, String> {
    let state = content_images_state(book_path)?;
    let manifest_before =
        content_image_store::load_layout_manifest(book_path).map_err(|error| error.to_string())?;
    let mut manifest_after = manifest_before.clone();
    let existing_paths: HashSet<&str> = state
        .images
        .iter()
        .map(|image| image.relative_path.as_str())
        .collect();
    let mut planned_destinations: HashSet<String> = HashSet::new();
    let mut replacements = BTreeMap::new();
    let mut changes: Vec<ContentImageFileChange> = Vec::new();
    let mut optimized_count = 0usize;
    let mut bytes_before = 0u64;
    let mut bytes_after = 0u64;

    for row in &state.images {
        bytes_before += row.byte_size as u64;
        let old_path = PathBuf::from(&row.path);
        if !content_image_store::is_supported_import_path(&old_path) {
            bytes_after += row.byte_size as u64;
            continue;
        }
        let old_file_name = old_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                content_image_error(format!("Invalid content image path: {}", row.relative_path))
            })?;
        let old_bytes = content_image_store::read_contents(&old_path).map_err(|error| {
            content_image_error(format!(
                "Failed to read content image '{}': {error}",
                row.relative_path
            ))
        })?;
        let (new_file_name, new_bytes) = optimize_for_storage(&old_bytes, old_file_name)?;
        let new_relative_path = replace_file_name(&row.relative_path, &new_file_name)?;
        let changed = new_relative_path != row.relative_path || new_bytes != old_bytes;
        if !changed {
            bytes_after += old_bytes.len() as u64;
            continue;
        }
        let new_path = old_path.with_file_name(&new_file_name);
        if new_relative_path != row.relative_path {
            if existing_paths.contains(new_relative_path.as_str())
                || !planned_destinations.insert(new_relative_path.clone())
                || content_image_store::path_exists(&new_path).map_err(|error| error.to_string())?
            {
                return Err(content_image_error(format!(
                    "Cannot optimize '{}' because '{new_relative_path}' already exists",
                    row.relative_path
                )));
            }
            if manifest_before.contains_key(&new_relative_path) {
                return Err(content_image_error(format!(
                    "Cannot optimize '{}' because the layout manifest already has an entry for '{new_relative_path}'",
                    row.relative_path
                )));
            }
            if let Some(layout) = manifest_after.remove(&row.relative_path) {
                manifest_after.insert(new_relative_path.clone(), layout);
            }
            replacements.insert(row.relative_path.clone(), new_relative_path.clone());
        }
        optimized_count += 1;
        bytes_after += new_bytes.len() as u64;
        changes.push(ContentImageFileChange {
            old_path,
            new_path,
            old_bytes,
            new_bytes,
        });
    }

    let documents = collect_reference_rewrites(book_path, &replacements)?;
    apply_content_image_mutation(
        book_path,
        &changes,
        &manifest_before,
        &manifest_after,
        &documents,
    )?;
    let state = content_images_state(book_path)?;
    Ok(ContentImageOptimizeOutcome {
        state,
        optimized: count(optimized_count),
        bytes_before: bytes_u32(bytes_before),
        bytes_after: bytes_u32(bytes_after),
    })
}

/// Rename a content image in its current folder without touching manuscript references.
pub fn content_images_rename(
    book_path: &Path,
    relative_path: &str,
    new_file_name: &str,
) -> Result<ContentImagesState, String> {
    let state = content_images_state(book_path)?;
    content_image_store::validate_file_name(new_file_name).map_err(|error| error.to_string())?;
    let source = content_image_store::resolve_relative(book_path, relative_path)
        .map_err(|error| error.to_string())?;
    content_image_store::require_regular_file(&source, "Content image")
        .map_err(|error| error.to_string())?;
    let destination = source.with_file_name(new_file_name);
    if destination == source {
        return Ok(state);
    }
    if content_image_store::path_exists(&destination).map_err(|error| error.to_string())? {
        return Err(content_image_error(format!(
            "An image named '{new_file_name}' already exists"
        )));
    }
    let new_relative_path = relative_path
        .rsplit_once('/')
        .map(|(folder, _)| format!("{folder}/{new_file_name}"))
        .ok_or_else(|| {
            content_image_error(format!("Invalid content image path: {relative_path}"))
        })?;

    let mut manifest =
        content_image_store::load_layout_manifest(book_path).map_err(|error| error.to_string())?;
    let previous_manifest = manifest.clone();
    let moved_layout = manifest.remove(relative_path);
    if let Some(layout) = moved_layout {
        manifest.insert(new_relative_path.clone(), layout);
    }
    let manifest_changed = manifest != previous_manifest;

    content_image_store::rename_path(&source, &destination).map_err(|error| error.to_string())?;
    if manifest_changed
        && let Err(error) = content_image_store::save_layout_manifest(book_path, &manifest)
    {
        let rollback = content_image_store::rename_path(&destination, &source).and_then(|()| {
            content_image_store::save_layout_manifest(book_path, &previous_manifest)
        });
        if let Err(rollback_error) = rollback {
            return Err(content_image_error(format!(
                "{error}; failed to restore the renamed image and layout manifest: {rollback_error}"
            )));
        }
        return Err(error.to_string());
    }
    content_images_state(book_path)
}

/// Delete one content image file without touching manuscript or satellite references.
pub fn content_images_delete(
    book_path: &Path,
    relative_path: &str,
) -> Result<ContentImagesState, String> {
    content_images_state(book_path)?;
    let path = content_image_store::resolve_relative(book_path, relative_path)
        .map_err(|error| error.to_string())?;
    content_image_store::require_regular_file(&path, "Content image")
        .map_err(|error| error.to_string())?;

    let mut manifest =
        content_image_store::load_layout_manifest(book_path).map_err(|error| error.to_string())?;
    let previous_manifest = manifest.clone();
    if manifest.remove(relative_path).is_some() {
        content_image_store::save_layout_manifest(book_path, &manifest)
            .map_err(|error| error.to_string())?;
        if let Err(error) = content_image_store::remove_path(&path) {
            if let Err(restore_error) =
                content_image_store::save_layout_manifest(book_path, &previous_manifest)
            {
                return Err(content_image_error(format!(
                    "{error}; failed to restore the layout manifest: {restore_error}"
                )));
            }
            return Err(error.to_string());
        }
    } else {
        content_image_store::remove_path(&path).map_err(|error| error.to_string())?;
    }
    content_images_state(book_path)
}

fn referenced_targets(book_path: &Path) -> Result<HashSet<String>, String> {
    let engine = default_content_image_reference_engine();
    let mut targets = HashSet::new();
    let manuscript = file::read_file(book_path).map_err(|error| error.to_string())?;
    targets.extend(
        engine
            .referenced_targets(&manuscript)
            .map_err(|error| error.to_string())?,
    );
    let book_folder = file::get_book_folder(book_path);
    for satellite in known_book_satellite_files() {
        let path = book_folder.join(&satellite.file_name);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!("Failed to inspect {}: {error}", path.display()));
            }
        };
        if !metadata.file_type().is_file() {
            continue;
        }
        let content = file::read_file(&path).map_err(|error| error.to_string())?;
        targets.extend(
            engine
                .referenced_targets(&content)
                .map_err(|error| error.to_string())?,
        );
    }
    Ok(targets)
}

#[cfg(test)]
#[path = "content_images_tests.rs"]
mod tests;
