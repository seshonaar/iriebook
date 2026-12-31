//! Shared preflight for canonical Markdown image references.
//!
//! The library stores image targets relative to the book folder. Publication writes the
//! transformed manuscript under `irie/`, so the renderer must be told the book folder as
//! Pandoc's resource path. Google Docs sync also runs this validator on expanded Markdown
//! before replacing the local manuscript. This module checks that local targets are safe
//! and present before either boundary is crossed.
//!
//! Slice A deliberately keeps the read-only filesystem proof (canonicalize/is-file) in
//! this preflight engine. The access is bounded and behind
//! `ImageReferenceValidationEngine`; if publication preflight grows beyond image targets,
//! split the probe into resource access rather than widening this exception.

use crate::engines::traits::ImageReferenceValidationEngine;
use crate::utilities::error::IrieBookError;
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::fs;
use std::path::{Component, Path};

/// Concrete publication preflight implementation.
pub(crate) struct ImageReferenceValidator;

impl ImageReferenceValidationEngine for ImageReferenceValidator {
    fn validate(&self, content: &str, book_folder: &Path) -> Result<(), IrieBookError> {
        validate_local_image_targets(content, book_folder)
    }
}

/// Validate every local image target in `content` against `book_folder`.
///
/// Remote HTTP(S) and protocol-relative targets are outside the local asset contract and
/// are left to Pandoc. Embedded data URIs and file URLs are rejected: images belong in the
/// book folder and must be referenced by a relative path.
pub(crate) fn validate_local_image_targets(
    content: &str,
    book_folder: &Path,
) -> Result<(), IrieBookError> {
    let root = fs::canonicalize(book_folder).map_err(|source| IrieBookError::FileRead {
        path: book_folder.display().to_string(),
        source,
    })?;

    for (event, range) in Parser::new_ext(content, Options::empty()).into_offset_iter() {
        let Event::Start(Tag::Image { dest_url, .. }) = event else {
            continue;
        };
        let line = line_number(content, range.start);
        validate_target(dest_url.as_ref(), line, &root)?;
    }
    Ok(())
}

fn validate_target(raw_target: &str, line: usize, book_folder: &Path) -> Result<(), IrieBookError> {
    let target = raw_target.trim();
    let target = strip_angle_brackets(target);

    if target.is_empty() {
        return Err(validation_error(line, "Image target is empty", target));
    }

    let lowered = target.to_ascii_lowercase();
    if lowered.starts_with("//")
        || lowered.starts_with("http://")
        || lowered.starts_with("https://")
    {
        return Ok(());
    }
    if lowered.starts_with("data:") {
        return Err(validation_error(
            line,
            "Embedded image data is not supported; keep the image in the book folder and reference it by relative path",
            target,
        ));
    }
    if let Some(scheme) = url_scheme(target) {
        return Err(validation_error(
            line,
            &format!("Unsupported local image scheme `{scheme}`"),
            target,
        ));
    }

    let decoded = urlencoding::decode(target).map_err(|_| {
        validation_error(
            line,
            "Image target is not valid UTF-8 after URL decoding",
            target,
        )
    })?;
    let relative = Path::new(decoded.as_ref());
    if !is_safe_relative_path(relative) {
        return Err(validation_error(
            line,
            "Image target must be a relative path inside the book folder",
            target,
        ));
    }

    let resolved = book_folder.join(relative);
    let canonical = match fs::canonicalize(&resolved) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(validation_error(
                line,
                &format!("Image file not found: {}", resolved.display()),
                target,
            ));
        }
        Err(source) => {
            return Err(IrieBookError::FileRead {
                path: resolved.display().to_string(),
                source,
            });
        }
    };

    if !canonical.starts_with(book_folder) {
        return Err(validation_error(
            line,
            "Image target resolves outside the book folder",
            target,
        ));
    }
    if !canonical.is_file() {
        return Err(validation_error(
            line,
            &format!(
                "Image target is not a regular file: {}",
                canonical.display()
            ),
            target,
        ));
    }
    Ok(())
}

/// Collect normalized book-relative targets of local Markdown image references.
///
/// Remote URLs, embedded data, unsupported schemes, and paths escaping the book folder are
/// ignored. The returned targets use `/` separators and omit leading `./` components.
pub(crate) fn referenced_local_targets(content: &str) -> Vec<String> {
    let mut targets = Vec::new();
    for event in Parser::new_ext(content, Options::empty()) {
        let Event::Start(Tag::Image { dest_url, .. }) = event else {
            continue;
        };
        if let Some(target) = normalized_local_target(dest_url.as_ref()) {
            targets.push(target);
        }
    }
    targets.sort();
    targets.dedup();
    targets
}

/// Normalize one local image target to the book-relative path used by the asset catalog.
///
/// Remote URLs, embedded data, unsupported schemes, unsafe paths, and paths resolving
/// outside the book folder are ignored.
pub(crate) fn normalized_local_target(raw_target: &str) -> Option<String> {
    let target = raw_target.trim();
    let target = strip_angle_brackets(target);
    if target.is_empty() {
        return None;
    }
    let lowered = target.to_ascii_lowercase();
    if lowered.starts_with("//")
        || lowered.starts_with("http://")
        || lowered.starts_with("https://")
    {
        return None;
    }
    if url_scheme(target).is_some() {
        return None;
    }
    let decoded = urlencoding::decode(target).ok()?;
    let path = Path::new(decoded.as_ref());
    if !is_safe_relative_path(path) {
        return None;
    }
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str()?.to_string()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn strip_angle_brackets(target: &str) -> &str {
    target
        .strip_prefix('<')
        .and_then(|inner| inner.strip_suffix('>'))
        .unwrap_or(target)
}

fn url_scheme(target: &str) -> Option<&str> {
    let colon = target.find(':')?;
    let scheme = &target[..colon];
    (!scheme.is_empty()
        && scheme
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.')))
    .then_some(scheme)
}

fn is_safe_relative_path(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    if path
        .to_string_lossy()
        .chars()
        .any(|ch| ch.is_control() || ch == '\\' || ch == '?')
    {
        return false;
    }
    path.components()
        .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

fn line_number(content: &str, offset: usize) -> usize {
    content[..offset.min(content.len())]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1
}

fn validation_error(line: usize, message: &str, target: &str) -> IrieBookError {
    IrieBookError::Validation(format!(
        "Image reference on line {line}: {message}: `{target}`"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn book_with_image(relative: &str) -> TempDir {
        let book = TempDir::new().unwrap();
        let target = book.path().join(relative);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, b"image").unwrap();
        book
    }

    #[test]
    fn accepts_a_relative_image_under_the_book_folder() {
        let book = book_with_image("images/map.png");
        validate_local_image_targets("![Map](images/map.png)", book.path()).unwrap();
    }

    #[test]
    fn accepts_spaces_in_a_markdown_angle_destination() {
        let book = book_with_image("images/old city.png");
        validate_local_image_targets("![Map](<images/old city.png>)", book.path()).unwrap();
    }

    #[test]
    fn accepts_percent_encoded_spaces() {
        let book = book_with_image("images/old city.png");
        validate_local_image_targets("![Map](images/old%20city.png)", book.path()).unwrap();
    }

    #[test]
    fn reports_a_missing_image_with_its_line() {
        let book = TempDir::new().unwrap();
        let error = validate_local_image_targets(
            "First line\nSecond line\n\n![Missing](images/missing.png)",
            book.path(),
        )
        .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("line 4"), "{message}");
        assert!(message.contains("images/missing.png"), "{message}");
    }

    #[test]
    fn refuses_parent_traversal() {
        let book = TempDir::new().unwrap();
        let error =
            validate_local_image_targets("![Escape](../outside.png)", book.path()).unwrap_err();
        assert!(
            error.to_string().contains("relative path inside"),
            "{error}"
        );
    }

    #[test]
    fn refuses_an_absolute_path() {
        let book = TempDir::new().unwrap();
        let error =
            validate_local_image_targets("![Absolute](/tmp/outside.png)", book.path()).unwrap_err();
        assert!(
            error.to_string().contains("relative path inside"),
            "{error}"
        );
    }

    #[test]
    fn refuses_embedded_image_data() {
        let book = TempDir::new().unwrap();
        let error =
            validate_local_image_targets("![Inline](data:image/png;base64,AAAA)", book.path())
                .unwrap_err();
        assert!(error.to_string().contains("Embedded image data"), "{error}");
    }

    #[test]
    fn refuses_file_urls() {
        let book = TempDir::new().unwrap();
        let error =
            validate_local_image_targets("![File](file:///tmp/pic.png)", book.path()).unwrap_err();
        assert!(
            error.to_string().contains("Unsupported local image scheme"),
            "{error}"
        );
    }

    #[test]
    fn leaves_remote_images_to_pandoc() {
        let book = TempDir::new().unwrap();
        validate_local_image_targets(
            "![Remote](https://example.com/pic.png) ![Protocol](//example.com/pic.png)",
            book.path(),
        )
        .unwrap();
    }

    #[test]
    fn ignores_image_like_text_inside_a_code_block() {
        let book = TempDir::new().unwrap();
        validate_local_image_targets(
            "```markdown\n![Not an image](images/missing.png)\n```",
            book.path(),
        )
        .unwrap();
    }

    #[test]
    fn validates_reference_style_images() {
        let book = TempDir::new().unwrap();
        let error =
            validate_local_image_targets("![Map][art]\n\n[art]: images/missing.png", book.path())
                .unwrap_err();
        assert!(error.to_string().contains("images/missing.png"), "{error}");
    }
}
