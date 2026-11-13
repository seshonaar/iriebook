//! Atomic EPUB source import.
//!
//! Package facts, Pandoc conversion, AST normalization and metadata policy are injected or
//! pure collaborators. This manager owns staging, asset copying, metadata/cover finalization
//! and the atomic library publish.

use crate::engines::epub_markdown::EpubMarkdownTransformer;
use crate::engines::epub_metadata::EpubMetadataMapper;
use crate::resource_access::epub_package::{EpubPackage, EpubPackageReader, ZipEpubPackageReader};
use crate::resource_access::file;
use crate::resource_access::pandoc_epub::PandocEpubConverter;
use crate::resource_access::traits::EpubConversionAccess;
use anyhow::{Context, Result, bail, ensure};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedEpub {
    pub book_path: PathBuf,
    pub chapter_count: usize,
    pub image_count: usize,
    pub dropped_pages: Vec<String>,
    pub warnings: Vec<String>,
}

pub struct EpubImportManager {
    reader: Arc<dyn EpubPackageReader>,
    conversion: Arc<dyn EpubConversionAccess>,
}

impl EpubImportManager {
    pub fn new(
        reader: Arc<dyn EpubPackageReader>,
        conversion: Arc<dyn EpubConversionAccess>,
    ) -> Self {
        Self { reader, conversion }
    }

    pub fn import(&self, source: &Path, workspace: &Path) -> Result<ImportedEpub> {
        ensure!(
            source
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("epub")),
            "Source must be an .epub file: {}",
            source.display()
        );
        ensure!(
            source.is_file(),
            "EPUB source does not exist: {}",
            source.display()
        );
        ensure!(
            workspace.is_dir(),
            "Library workspace does not exist: {}",
            workspace.display()
        );

        let stem = source
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::trim)
            .filter(|stem| !stem.is_empty() && *stem != "." && *stem != "..")
            .with_context(|| format!("Cannot derive a book folder from {}", source.display()))?;
        let destination = workspace.join(stem);
        ensure!(
            !destination.exists(),
            "Book folder already exists: {}. Delete or rename it before importing.",
            destination.display()
        );

        let package = self.reader.read(source)?;
        let mut warnings = encryption_policy(&package)?;

        let staging = tempfile::Builder::new()
            .prefix(".iriebook-import-")
            .tempdir_in(workspace)
            .context("Create EPUB import staging directory")?;
        let media_dir = staging.path().join("media");
        fs::create_dir_all(&media_dir).context("Create EPUB media staging directory")?;
        let book_dir = staging.path().join("book");
        fs::create_dir_all(&book_dir).context("Create EPUB book staging directory")?;

        let ast = self.conversion.extract_epub_ast(source, &media_dir)?;
        let transformed = EpubMarkdownTransformer.transform(&ast, &package, &media_dir)?;
        warnings.extend(transformed.warnings);
        let ast_path = staging.path().join("ast.json");
        fs::write(&ast_path, transformed.ast_json).context("Write transformed Pandoc AST")?;

        let manuscript_name = format!("{stem}.md");
        let manuscript_path = book_dir.join(&manuscript_name);
        let _ = self
            .conversion
            .render_markdown_ast(&ast_path, &manuscript_path)?;
        ensure!(
            manuscript_path.is_file() && fs::metadata(&manuscript_path)?.len() > 0,
            "Pandoc produced an empty Markdown manuscript"
        );

        let mut metadata = EpubMetadataMapper::map(&package, stem);
        metadata.cover_image = None;
        if package.cover.is_some() {
            match write_cover(&package, &staging, &manuscript_path) {
                Ok(()) => metadata.cover_image = Some("cover.jpg".to_string()),
                Err(error) => warnings.push(format!("Cover skipped: {error:#}")),
            }
        }

        copy_body_images(&transformed.body_images, &book_dir, &media_dir)?;
        file::save_metadata_exact(&manuscript_path, &metadata)?;
        fs::create_dir_all(book_dir.join("irie")).context("Create book irie directory")?;

        ensure!(
            !destination.exists(),
            "Book folder appeared while importing: {}. Nothing was replaced.",
            destination.display()
        );
        fs::rename(&book_dir, &destination)
            .with_context(|| format!("Publish imported EPUB to {}", destination.display()))?;

        Ok(ImportedEpub {
            book_path: destination.join(manuscript_name),
            chapter_count: transformed.chapter_count,
            image_count: transformed.body_images.len(),
            dropped_pages: transformed.dropped_pages,
            warnings,
        })
    }
}

impl Default for EpubImportManager {
    fn default() -> Self {
        Self::new(
            Arc::new(ZipEpubPackageReader),
            Arc::new(PandocEpubConverter),
        )
    }
}

fn encryption_policy(package: &EpubPackage) -> Result<Vec<String>> {
    let mut warnings = Vec::new();
    for entry in &package.encryption {
        if is_font_path(&entry.path) {
            warnings.push(format!(
                "Encrypted font ignored during EPUB import: {}",
                entry.path
            ));
            continue;
        }
        bail!(
            "Encrypted EPUB content is not supported (no decryption is attempted): {}",
            entry.path
        );
    }
    Ok(warnings)
}

fn is_font_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".ttf", ".otf", ".woff", ".woff2", ".eot"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

fn write_cover(package: &EpubPackage, staging: &TempDir, manuscript_path: &Path) -> Result<()> {
    let cover = package.cover.as_ref().context("Cover facts are missing")?;
    let extension = cover_extension(cover.media_type.as_deref(), &cover.path);
    let source = staging.path().join(format!("cover-source.{extension}"));
    fs::write(&source, &cover.bytes).context("Write staged EPUB cover")?;
    file::replace_cover_image(manuscript_path, &source)?;
    Ok(())
}

fn cover_extension(media_type: Option<&str>, path: &str) -> &'static str {
    match media_type {
        Some("image/jpeg") | Some("image/jpg") => "jpg",
        Some("image/png") => "png",
        Some("image/gif") => "gif",
        Some("image/webp") => "webp",
        Some("image/bmp") => "bmp",
        Some("image/tiff") => "tiff",
        Some("image/svg+xml") => "svg",
        _ => match Path::new(path)
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("jpg" | "jpeg") => "jpg",
            Some("png") => "png",
            Some("gif") => "gif",
            Some("webp") => "webp",
            Some("bmp") => "bmp",
            Some("tif" | "tiff") => "tiff",
            Some("svg") => "svg",
            _ => "img",
        },
    }
}

fn copy_body_images(
    images: &[crate::engines::epub_markdown::EpubBodyImage],
    book_dir: &Path,
    media_dir: &Path,
) -> Result<()> {
    for image in images {
        ensure!(
            image.target.starts_with("images/")
                && Path::new(&image.target)
                    .components()
                    .all(|component| matches!(component, Component::Normal(_))),
            "Unsafe imported image target: {}",
            image.target
        );
        ensure!(
            image.source.starts_with(media_dir),
            "Extracted image escaped the media directory: {}",
            image.source.display()
        );
        ensure!(
            image.source.is_file(),
            "Extracted body image is missing: {}",
            image.source.display()
        );
        let target = book_dir.join(&image.target);
        fs::create_dir_all(target.parent().context("Imported image has no parent")?)
            .with_context(|| format!("Create image directory for {}", image.target))?;
        fs::copy(&image.source, &target)
            .with_context(|| format!("Copy imported image to {}", target.display()))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "epub_import_tests.rs"]
mod tests;
