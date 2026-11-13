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
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedEpub {
    pub book_path: PathBuf,
    pub chapter_count: usize,
    pub image_count: usize,
    pub dropped_pages: Vec<String>,
    pub warnings: Vec<String>,
}

/// Expected import failures. UI layers map variants to localized codes; they never parse
/// the display message.
#[derive(Debug, Error)]
pub enum EpubImportError {
    #[error("Book folder already exists: {}", .path.display())]
    Duplicate { path: PathBuf },
    #[error("Invalid EPUB source: {message}")]
    InvalidSource { message: String },
    #[error("Encrypted EPUB content is not supported (no decryption is attempted): {path}")]
    Encrypted { path: String },
    #[error("Invalid EPUB package: {message}")]
    InvalidEpub { message: String },
    #[error("EPUB conversion failed: {message}")]
    Conversion { message: String },
    #[error("Extracted body image is missing: {}", .path.display())]
    MissingImage { path: PathBuf },
    #[error("EPUB import failed: {message}")]
    Io { message: String },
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

    pub fn import(&self, source: &Path, workspace: &Path) -> Result<ImportedEpub, EpubImportError> {
        validate_source(source, workspace)?;

        let stem = source
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::trim)
            .filter(|stem| !stem.is_empty() && *stem != "." && *stem != "..")
            .ok_or_else(|| EpubImportError::InvalidSource {
                message: format!("Cannot derive a book folder from {}", source.display()),
            })?;
        let destination = workspace.join(stem);
        if destination.exists() {
            return Err(EpubImportError::Duplicate { path: destination });
        }

        let package = self
            .reader
            .read(source)
            .map_err(|error| EpubImportError::InvalidEpub {
                message: error.to_string(),
            })?;
        let mut warnings = encryption_policy(&package)?;

        let staging = tempfile::Builder::new()
            .prefix(".iriebook-import-")
            .tempdir_in(workspace)
            .map_err(|error| io_error("create staging directory", error))?;
        let media_dir = staging.path().join("media");
        fs::create_dir_all(&media_dir)
            .map_err(|error| io_error("create media staging directory", error))?;
        let book_dir = staging.path().join("book");
        fs::create_dir_all(&book_dir)
            .map_err(|error| io_error("create book staging directory", error))?;

        let ast = self
            .conversion
            .extract_epub_ast(source, &media_dir)
            .map_err(|error| EpubImportError::Conversion {
                message: error.to_string(),
            })?;
        if let Some(path) = missing_image_placeholder(&ast) {
            return Err(EpubImportError::MissingImage { path });
        }
        let transformed = EpubMarkdownTransformer
            .transform(&ast, &package, &media_dir)
            .map_err(|error| EpubImportError::Conversion {
                message: error.to_string(),
            })?;
        warnings.extend(transformed.warnings);
        let ast_path = staging.path().join("ast.json");
        fs::write(&ast_path, transformed.ast_json)
            .map_err(|error| io_error("write transformed Pandoc AST", error))?;

        let manuscript_name = format!("{stem}.md");
        let manuscript_path = book_dir.join(&manuscript_name);
        self.conversion
            .render_markdown_ast(&ast_path, &manuscript_path)
            .map_err(|error| EpubImportError::Conversion {
                message: error.to_string(),
            })?;
        if !manuscript_path.is_file()
            || fs::metadata(&manuscript_path).map_or(true, |m| m.len() == 0)
        {
            return Err(EpubImportError::Conversion {
                message: "Pandoc produced an empty Markdown manuscript".into(),
            });
        }

        let mut metadata = EpubMetadataMapper::map(&package, stem);
        metadata.cover_image = None;
        if package.cover.is_some() {
            match write_cover(&package, &staging, &manuscript_path) {
                Ok(()) => metadata.cover_image = Some("cover.jpg".to_string()),
                Err(error) => warnings.push(format!("Cover skipped: {error:#}")),
            }
        }

        copy_body_images(&transformed.body_images, &book_dir, &media_dir)?;
        file::save_metadata_exact(&manuscript_path, &metadata)
            .map_err(|error| io_error("save imported metadata", error))?;
        fs::create_dir_all(book_dir.join("irie"))
            .map_err(|error| io_error("create book irie directory", error))?;

        if destination.exists() {
            return Err(EpubImportError::Duplicate { path: destination });
        }
        fs::rename(&book_dir, &destination)
            .map_err(|error| io_error("publish imported book", error))?;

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

fn missing_image_placeholder(ast: &str) -> Option<PathBuf> {
    fn walk(value: &serde_json::Value, found: &mut Option<PathBuf>) {
        if found.is_some() {
            return;
        }
        if value.get("t").and_then(serde_json::Value::as_str) == Some("RawBlock")
            && let Some(html) = value
                .get("c")
                .and_then(|content| content.get(1))
                .and_then(serde_json::Value::as_str)
            && let Some(position) = html.find("data-original-image-src=\"")
        {
            let rest = &html[position + "data-original-image-src=\"".len()..];
            if let Some(end) = rest.find('"')
                && !rest[..end].trim().is_empty()
            {
                *found = Some(PathBuf::from(&rest[..end]));
                return;
            }
        }
        if let Some(blocks) = value.get("blocks").and_then(serde_json::Value::as_array) {
            for child in blocks {
                walk(child, found);
            }
        }
        if let Some(children) = value.get("c") {
            match children {
                serde_json::Value::Array(values) => {
                    for child in values {
                        walk(child, found);
                    }
                }
                serde_json::Value::Object(_) => walk(children, found),
                _ => {}
            }
        }
    }

    let value = serde_json::from_str(ast).ok()?;
    let mut found = None;
    walk(&value, &mut found);
    found
}

fn validate_source(source: &Path, workspace: &Path) -> Result<(), EpubImportError> {
    if !source
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("epub"))
    {
        return Err(EpubImportError::InvalidSource {
            message: format!("Source must be an .epub file: {}", source.display()),
        });
    }
    if !source.is_file() {
        return Err(EpubImportError::InvalidSource {
            message: format!("EPUB source does not exist: {}", source.display()),
        });
    }
    if !workspace.is_dir() {
        return Err(EpubImportError::InvalidSource {
            message: format!("Library workspace does not exist: {}", workspace.display()),
        });
    }
    Ok(())
}

fn encryption_policy(package: &EpubPackage) -> Result<Vec<String>, EpubImportError> {
    let mut warnings = Vec::new();
    for entry in &package.encryption {
        if is_font_path(&entry.path) {
            warnings.push(format!(
                "Encrypted font ignored during EPUB import: {}",
                entry.path
            ));
            continue;
        }
        return Err(EpubImportError::Encrypted {
            path: entry.path.clone(),
        });
    }
    Ok(warnings)
}

fn is_font_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".ttf", ".otf", ".woff", ".woff2", ".eot"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

fn write_cover(
    package: &EpubPackage,
    staging: &TempDir,
    manuscript_path: &Path,
) -> anyhow::Result<()> {
    let cover = package
        .cover
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("Cover facts are missing"))?;
    let extension = cover_extension(cover.media_type.as_deref(), &cover.path);
    let source = staging.path().join(format!("cover-source.{extension}"));
    fs::write(&source, &cover.bytes)?;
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
) -> Result<(), EpubImportError> {
    for image in images {
        if !image.target.starts_with("images/")
            || !Path::new(&image.target)
                .components()
                .all(|component| matches!(component, Component::Normal(_)))
        {
            return Err(EpubImportError::InvalidSource {
                message: format!("Unsafe imported image target: {}", image.target),
            });
        }
        if !image.source.starts_with(media_dir) {
            return Err(EpubImportError::InvalidSource {
                message: format!(
                    "Extracted image escaped the media directory: {}",
                    image.source.display()
                ),
            });
        }
        if !image.source.is_file() {
            return Err(EpubImportError::MissingImage {
                path: image.source.clone(),
            });
        }
        let target = book_dir.join(&image.target);
        fs::create_dir_all(
            target
                .parent()
                .ok_or_else(|| EpubImportError::InvalidSource {
                    message: format!("Imported image has no parent: {}", image.target),
                })?,
        )
        .map_err(|error| io_error("create imported image directory", error))?;
        fs::copy(&image.source, &target).map_err(|error| io_error("copy imported image", error))?;
    }
    Ok(())
}

fn io_error(operation: &str, error: impl std::fmt::Display) -> EpubImportError {
    EpubImportError::Io {
        message: format!("{operation}: {error}"),
    }
}

#[cfg(test)]
#[path = "epub_import_tests.rs"]
mod tests;
