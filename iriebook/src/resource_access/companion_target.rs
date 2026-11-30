//! Canonical companion apply targets and the core source reader.
//!
//! The local target resources own the only paths used by companion apply: `metadata.yaml` for
//! the title scalar and `blurb.md` for the blurb bytes. The source reader is deliberately
//! read-only and target-specific; it never shares the target writer.

use crate::{
    resource_access::translation_store::{TranslationStore, atomic_write_bytes},
    utilities::{
        companion_apply::{CompanionSourceFailureCode, CompanionTargetIneligibleCode},
        companion_proposal::{
            CompanionSourceIdentity, CompanionSourceSnapshot, CompanionTarget,
            CompanionTargetBaseline,
        },
        hash::sha256_hex_bytes,
        translation::{EditionId, LanguageTag},
    },
};
use serde_yaml::Value;
use std::{
    fmt::Debug,
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompanionTargetObservation {
    Present(CompanionTargetBaseline),
    /// Only a blurb may be absent; a missing title is an ineligible target.
    MissingBlurb,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompanionTargetError {
    #[error("companion target is ineligible: {0:?}")]
    Ineligible(CompanionTargetIneligibleCode),
    #[error("companion target edition does not match its owner")]
    EditionMismatch,
    #[error("companion target changed since it was read")]
    Stale,
    #[error("companion target read failed: {0}")]
    Io(String),
    #[error("companion target write failed: {0}")]
    Write(String),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompanionSourceError {
    #[error("companion source is unavailable: {0:?}")]
    Unavailable(CompanionSourceFailureCode),
    #[error("companion source read failed")]
    Io,
}

pub trait CompanionTargetResource: Send + Sync + Debug {
    fn target(&self) -> CompanionTarget;
    fn edition_id(&self) -> Result<EditionId, CompanionTargetError>;
    fn observe(&self) -> Result<CompanionTargetObservation, CompanionTargetError>;
    fn write(
        &self,
        expected: &CompanionTargetBaseline,
        replacement: &CompanionTargetBaseline,
    ) -> Result<(), CompanionTargetError>;
}

pub trait CompanionSourceReader: Send + Sync + Debug {
    fn source_identity(&self) -> CompanionSourceIdentity;
    fn read_snapshot(
        &self,
        target: CompanionTarget,
    ) -> Result<CompanionSourceSnapshot, CompanionSourceError>;
}

#[derive(Debug, Clone)]
pub struct LocalTitleTarget {
    book_folder: PathBuf,
}

impl LocalTitleTarget {
    pub fn new(book_folder: impl Into<PathBuf>) -> Self {
        Self {
            book_folder: book_folder.into(),
        }
    }

    fn metadata_path(&self) -> PathBuf {
        metadata_path(&self.book_folder)
    }
}

#[derive(Debug, Clone)]
pub struct LocalBlurbTarget {
    book_folder: PathBuf,
}

impl LocalBlurbTarget {
    pub fn new(book_folder: impl Into<PathBuf>) -> Self {
        Self {
            book_folder: book_folder.into(),
        }
    }

    fn blurb_path(&self) -> PathBuf {
        blurb_path(&self.book_folder)
    }
}

pub fn metadata_path(book_folder: &Path) -> PathBuf {
    book_folder.join("metadata.yaml")
}

pub fn blurb_path(book_folder: &Path) -> PathBuf {
    book_folder.join("blurb.md")
}

/// Ensure the canonical blurb exists without ever clobbering an existing file.
///
/// UI helpers use this instead of `fs::write`; creation is an atomic no-clobber publish in the
/// same core resource that apply uses. A concurrent regular file is preserved.
pub fn ensure_blurb_file(book_folder: &Path) -> Result<PathBuf, CompanionTargetError> {
    let path = blurb_path(book_folder);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() => return Ok(path),
        Ok(_) => {
            return Err(CompanionTargetError::Ineligible(
                CompanionTargetIneligibleCode::BlurbNotRegular,
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(CompanionTargetError::Io(error.to_string())),
    }
    match atomic_write_bytes(&path, &[], false) {
        Ok(()) => Ok(path),
        Err(error) => match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_file() => Ok(path),
            Ok(_) => Err(CompanionTargetError::Ineligible(
                CompanionTargetIneligibleCode::BlurbNotRegular,
            )),
            Err(_) => Err(CompanionTargetError::Write(error.to_string())),
        },
    }
}

impl CompanionTargetResource for LocalTitleTarget {
    fn target(&self) -> CompanionTarget {
        CompanionTarget::Title
    }

    fn edition_id(&self) -> Result<EditionId, CompanionTargetError> {
        edition_id(&self.book_folder)
    }

    fn observe(&self) -> Result<CompanionTargetObservation, CompanionTargetError> {
        let path = self.metadata_path();
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(CompanionTargetError::Ineligible(
                    CompanionTargetIneligibleCode::MetadataFileMissing,
                ));
            }
            Err(error) => return Err(CompanionTargetError::Io(error.to_string())),
            Ok(metadata) if !metadata.file_type().is_file() => {
                return Err(CompanionTargetError::Ineligible(
                    CompanionTargetIneligibleCode::MetadataFileNotRegular,
                ));
            }
            Ok(_) => {}
        }
        let text = fs::read_to_string(&path)
            .map_err(|error| CompanionTargetError::Io(error.to_string()))?;
        let document = parse_title_document(&text).map_err(title_error)?;
        Ok(CompanionTargetObservation::Present(
            CompanionTargetBaseline::Title {
                value: document.value,
            },
        ))
    }

    fn write(
        &self,
        expected: &CompanionTargetBaseline,
        replacement: &CompanionTargetBaseline,
    ) -> Result<(), CompanionTargetError> {
        let CompanionTargetBaseline::Title { value: expected } = expected else {
            return Err(CompanionTargetError::Stale);
        };
        let CompanionTargetBaseline::Title { value: replacement } = replacement else {
            return Err(CompanionTargetError::Stale);
        };
        let path = self.metadata_path();
        let text = fs::read_to_string(&path)
            .map_err(|error| CompanionTargetError::Io(error.to_string()))?;
        let document = parse_title_document(&text).map_err(title_error)?;
        if document.value != *expected {
            return Err(CompanionTargetError::Stale);
        }
        let bytes = compose_title_document(&text, &document, replacement).map_err(title_error)?;
        atomic_write_bytes(&path, bytes.as_bytes(), true)
            .map_err(|error| CompanionTargetError::Write(error.to_string()))
    }
}

impl CompanionTargetResource for LocalBlurbTarget {
    fn target(&self) -> CompanionTarget {
        CompanionTarget::Blurb
    }

    fn edition_id(&self) -> Result<EditionId, CompanionTargetError> {
        edition_id(&self.book_folder)
    }

    fn observe(&self) -> Result<CompanionTargetObservation, CompanionTargetError> {
        let path = self.blurb_path();
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(CompanionTargetObservation::MissingBlurb);
            }
            Err(error) => return Err(CompanionTargetError::Io(error.to_string())),
            Ok(metadata) if !metadata.file_type().is_file() => {
                return Err(CompanionTargetError::Ineligible(
                    CompanionTargetIneligibleCode::BlurbNotRegular,
                ));
            }
            Ok(_) => {}
        }
        let bytes = fs::read(&path).map_err(|error| CompanionTargetError::Io(error.to_string()))?;
        Ok(CompanionTargetObservation::Present(
            CompanionTargetBaseline::Blurb {
                sha256: sha256_hex_bytes(&bytes),
                bytes,
            },
        ))
    }

    fn write(
        &self,
        expected: &CompanionTargetBaseline,
        replacement: &CompanionTargetBaseline,
    ) -> Result<(), CompanionTargetError> {
        let CompanionTargetBaseline::Blurb {
            bytes: expected_bytes,
            ..
        } = expected
        else {
            return Err(CompanionTargetError::Stale);
        };
        let CompanionTargetBaseline::Blurb {
            bytes: replacement_bytes,
            ..
        } = replacement
        else {
            return Err(CompanionTargetError::Stale);
        };
        let path = self.blurb_path();
        let observation = self.observe()?;
        match observation {
            CompanionTargetObservation::MissingBlurb => {
                if !expected_bytes.is_empty() {
                    return Err(CompanionTargetError::Stale);
                }
                if let Err(error) = atomic_write_bytes(&path, replacement_bytes, false) {
                    if path.try_exists().unwrap_or(false) {
                        return Err(CompanionTargetError::Stale);
                    }
                    return Err(CompanionTargetError::Write(error.to_string()));
                }
                Ok(())
            }
            CompanionTargetObservation::Present(current) => {
                if current != *expected {
                    return Err(CompanionTargetError::Stale);
                }
                if let CompanionTargetBaseline::Blurb { bytes, .. } = current
                    && bytes.is_empty()
                {
                    // The replace branch is deliberately last-writer-wins for a noncooperating
                    // external editor between this read and the atomic rename.
                }
                atomic_write_bytes(&path, replacement_bytes, true)
                    .map_err(|error| CompanionTargetError::Write(error.to_string()))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct LocalCompanionSourceReader {
    book_folder: PathBuf,
    source_identity: CompanionSourceIdentity,
    source_language: Option<LanguageTag>,
}

impl LocalCompanionSourceReader {
    pub fn new(book_folder: impl Into<PathBuf>) -> Result<Self, CompanionSourceError> {
        let book_folder = book_folder.into();
        let edition =
            TranslationStore::load_edition(&book_folder).map_err(|_| CompanionSourceError::Io)?;
        let source =
            TranslationStore::load_source(&book_folder).map_err(|_| CompanionSourceError::Io)?;
        let (source_identity, source_language) = match (edition, source) {
            (Some(edition), None) => (
                CompanionSourceIdentity::Edition {
                    edition_id: edition.edition_id,
                },
                Some(edition.target_language),
            ),
            (None, Some(source)) => (
                CompanionSourceIdentity::Original {
                    source_id: source.source_id,
                },
                None,
            ),
            (Some(_), Some(_)) => {
                return Err(CompanionSourceError::Unavailable(
                    CompanionSourceFailureCode::SourceIdentityAmbiguous,
                ));
            }
            (None, None) => {
                return Err(CompanionSourceError::Unavailable(
                    CompanionSourceFailureCode::SourceIdentityMissing,
                ));
            }
        };
        Ok(Self {
            book_folder,
            source_identity,
            source_language,
        })
    }

    /// Construct from an already-validated locator result. The locator owns the manifest reads;
    /// this constructor does not probe the folder again.
    pub fn from_location(
        location: &crate::resource_access::source_locator::SourceLocation,
    ) -> Result<Self, CompanionSourceError> {
        let source_identity = match location.identity {
            crate::resource_access::source_locator::SourceLocatorKey::Original(source_id) => {
                CompanionSourceIdentity::Original { source_id }
            }
            crate::resource_access::source_locator::SourceLocatorKey::Edition(edition_id) => {
                CompanionSourceIdentity::Edition { edition_id }
            }
        };
        Ok(Self {
            book_folder: location.book_folder.clone(),
            source_identity,
            source_language: location.source_language.clone(),
        })
    }

    /// The language of the source text when the source is itself an edition. An original
    /// source has no language in its manifest; the owning edition supplies its source language.
    pub fn source_language(&self) -> Option<&LanguageTag> {
        self.source_language.as_ref()
    }
}

impl CompanionSourceReader for LocalCompanionSourceReader {
    fn source_identity(&self) -> CompanionSourceIdentity {
        self.source_identity
    }

    fn read_snapshot(
        &self,
        target: CompanionTarget,
    ) -> Result<CompanionSourceSnapshot, CompanionSourceError> {
        match target {
            CompanionTarget::Title => {
                let path = metadata_path(&self.book_folder);
                match fs::symlink_metadata(&path) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        return Err(CompanionSourceError::Unavailable(
                            CompanionSourceFailureCode::SourceMetadataMissing,
                        ));
                    }
                    Err(_error) => return Err(CompanionSourceError::Io),
                    Ok(metadata) if !metadata.file_type().is_file() => {
                        return Err(CompanionSourceError::Unavailable(
                            CompanionSourceFailureCode::SourceMetadataNotRegular,
                        ));
                    }
                    Ok(_) => {}
                }
                let text = fs::read_to_string(&path).map_err(|_| CompanionSourceError::Io)?;
                let document = parse_title_document(&text).map_err(|error| match error {
                    TitleParseError::Missing => CompanionSourceError::Unavailable(
                        CompanionSourceFailureCode::SourceTitleMissing,
                    ),
                    TitleParseError::Duplicate | TitleParseError::Unsupported => {
                        CompanionSourceError::Unavailable(
                            CompanionSourceFailureCode::SourceTitleUnsupported,
                        )
                    }
                })?;
                Ok(CompanionSourceSnapshot::new(document.value))
            }
            CompanionTarget::Blurb => {
                let path = blurb_path(&self.book_folder);
                match fs::symlink_metadata(&path) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        return Err(CompanionSourceError::Unavailable(
                            CompanionSourceFailureCode::SourceBlurbMissing,
                        ));
                    }
                    Err(_error) => return Err(CompanionSourceError::Io),
                    Ok(metadata) if !metadata.file_type().is_file() => {
                        return Err(CompanionSourceError::Unavailable(
                            CompanionSourceFailureCode::SourceBlurbNotRegular,
                        ));
                    }
                    Ok(_) => {}
                }
                let bytes = fs::read(&path).map_err(|_| CompanionSourceError::Io)?;
                let text = String::from_utf8(bytes).map_err(|_| CompanionSourceError::Io)?;
                if text.trim().is_empty() {
                    return Err(CompanionSourceError::Unavailable(
                        CompanionSourceFailureCode::SourceBlurbEmpty,
                    ));
                }
                Ok(CompanionSourceSnapshot::new(text))
            }
        }
    }
}

fn edition_id(book_folder: &Path) -> Result<EditionId, CompanionTargetError> {
    TranslationStore::load_edition(book_folder)
        .map_err(|error| CompanionTargetError::Io(error.to_string()))?
        .map(|edition| edition.edition_id)
        .ok_or(CompanionTargetError::EditionMismatch)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleStyle {
    Plain,
    SingleQuoted,
    DoubleQuoted,
}

#[derive(Debug, Clone)]
struct TitleDocument {
    value: String,
    style: TitleStyle,
    value_span: Range<usize>,
    parsed: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleParseError {
    Missing,
    Duplicate,
    Unsupported,
}

fn title_error(error: TitleParseError) -> CompanionTargetError {
    match error {
        TitleParseError::Missing => {
            CompanionTargetError::Ineligible(CompanionTargetIneligibleCode::MetadataTitleMissing)
        }
        TitleParseError::Duplicate => {
            CompanionTargetError::Ineligible(CompanionTargetIneligibleCode::MetadataTitleDuplicate)
        }
        TitleParseError::Unsupported => CompanionTargetError::Ineligible(
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
    }
}

fn parse_title_document(text: &str) -> Result<TitleDocument, TitleParseError> {
    let (content_start, content_end) = document_content(text)?;
    let content = &text[content_start..content_end];
    if content.trim_start().starts_with('{') || content.trim_start().starts_with('[') {
        return Err(TitleParseError::Unsupported);
    }
    if content.trim().is_empty() {
        return Err(TitleParseError::Missing);
    }
    let mut title_line = None;
    for (line_start, line_end) in line_ranges(content) {
        let line = trim_line_ending(&content[line_start..line_end]);
        let trimmed = line.trim_start_matches([' ', '\t']);
        if line.len() == trimmed.len() {
            if line.starts_with("title:") {
                if title_line.replace((line_start, line_end)).is_some() {
                    return Err(TitleParseError::Duplicate);
                }
            } else if line.starts_with("title :")
                || line.starts_with("'title'")
                || line.starts_with("\"title\"")
            {
                return Err(TitleParseError::Unsupported);
            }
        } else if trimmed.starts_with("title:") {
            return Err(TitleParseError::Unsupported);
        }
    }

    let parsed: Value = serde_yaml::from_str(content).map_err(|_| TitleParseError::Unsupported)?;
    let Value::Mapping(_) = &parsed else {
        return Err(TitleParseError::Unsupported);
    };

    let Some((line_start, line_end)) = title_line else {
        return Err(TitleParseError::Missing);
    };
    let line = trim_line_ending(&content[line_start..line_end]);
    let after_key = &line["title:".len()..];
    let leading = after_key.len() - after_key.trim_start_matches([' ', '\t']).len();
    let value_start_rel = "title:".len() + leading;
    let value_text = &line[value_start_rel..];
    if value_text.is_empty() || value_text.starts_with('#') {
        return Err(TitleParseError::Missing);
    }
    if value_text.starts_with('|')
        || value_text.starts_with('>')
        || value_text.starts_with('[')
        || value_text.starts_with('{')
        || value_text.starts_with('&')
        || value_text.starts_with('*')
        || value_text.starts_with('!')
    {
        return Err(TitleParseError::Unsupported);
    }

    let (style, token) = if let Some(rest) = value_text.strip_prefix('\'') {
        let end = find_single_quote(rest).ok_or(TitleParseError::Unsupported)?;
        let end = value_start_rel + 1 + end + 1;
        ensure_only_comment_after(&line[end..])?;
        (TitleStyle::SingleQuoted, &line[value_start_rel..end])
    } else if let Some(rest) = value_text.strip_prefix('"') {
        let end = find_double_quote(rest).ok_or(TitleParseError::Unsupported)?;
        let end = value_start_rel + 1 + end + 1;
        ensure_only_comment_after(&line[end..])?;
        (TitleStyle::DoubleQuoted, &line[value_start_rel..end])
    } else {
        let end = plain_comment_index(value_text).unwrap_or(value_text.len());
        let token = value_text[..end].trim_end();
        if token.is_empty() {
            return Err(TitleParseError::Missing);
        }
        if token.ends_with(':') {
            return Err(TitleParseError::Unsupported);
        }
        let end = value_start_rel + token.len();
        ensure_only_comment_after(&line[end..])?;
        (TitleStyle::Plain, &line[value_start_rel..end])
    };

    let value = match serde_yaml::from_str::<Value>(token) {
        Ok(Value::String(value)) if !value.trim().is_empty() => value,
        Ok(Value::Null) | Ok(Value::String(_)) => return Err(TitleParseError::Missing),
        _ => return Err(TitleParseError::Unsupported),
    };
    if parsed.get("title") != Some(&Value::String(value.clone())) {
        return Err(TitleParseError::Missing);
    }
    Ok(TitleDocument {
        value,
        style,
        value_span: content_start + line_start + value_start_rel
            ..content_start + line_start + value_start_rel + token.len(),
        parsed,
    })
}

fn document_content(text: &str) -> Result<(usize, usize), TitleParseError> {
    if text.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(TitleParseError::Unsupported);
    }
    let ranges = line_ranges(text);
    let mut saw_crlf = false;
    let mut saw_lf = false;
    for (start, end) in &ranges {
        let line = &text[*start..*end];
        if let Some(before) = line.strip_suffix('\n') {
            if before.ends_with('\r') {
                saw_crlf = true;
            } else {
                saw_lf = true;
            }
        }
        if line.contains('\r') && !line.ends_with("\r\n") {
            return Err(TitleParseError::Unsupported);
        }
    }
    if saw_crlf && saw_lf {
        return Err(TitleParseError::Unsupported);
    }
    let Some((first_start, first_end)) = ranges.first().copied() else {
        return Err(TitleParseError::Missing);
    };
    if trim_line_ending(&text[first_start..first_end]) == "---" {
        let Some((last_start, last_end)) = ranges
            .iter()
            .rev()
            .copied()
            .find(|(start, end)| !trim_line_ending(&text[*start..*end]).trim().is_empty())
        else {
            return Err(TitleParseError::Unsupported);
        };
        if last_start == first_start || trim_line_ending(&text[last_start..last_end]) != "---" {
            return Err(TitleParseError::Unsupported);
        }
        let content_start = first_end;
        if text[content_start..last_start]
            .lines()
            .any(|line| trim_line_ending(line) == "---")
        {
            return Err(TitleParseError::Unsupported);
        }
        Ok((content_start, last_start))
    } else {
        if ranges
            .iter()
            .any(|(start, end)| trim_line_ending(&text[*start..*end]) == "---")
        {
            return Err(TitleParseError::Unsupported);
        }
        Ok((0, text.len()))
    }
}

fn line_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            ranges.push((start, index + 1));
            start = index + 1;
        }
    }
    if start < text.len() {
        ranges.push((start, text.len()));
    }
    ranges
}

fn trim_line_ending(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

fn find_single_quote(text: &str) -> Option<usize> {
    let mut index = 0;
    while index < text.len() {
        let rest = &text[index..];
        if rest.starts_with("''") {
            index += 2;
            continue;
        }
        if rest.starts_with('\'') {
            return Some(index);
        }
        let ch = rest.chars().next()?;
        index += ch.len_utf8();
    }
    None
}

fn find_double_quote(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(index);
        }
    }
    None
}

fn plain_comment_index(text: &str) -> Option<usize> {
    let mut previous = None;
    for (index, ch) in text.char_indices() {
        if ch == '#' && previous.is_none_or(char::is_whitespace) {
            return Some(index);
        }
        previous = Some(ch);
    }
    None
}

fn ensure_only_comment_after(rest: &str) -> Result<(), TitleParseError> {
    let rest = rest.trim_start_matches([' ', '\t']);
    if rest.is_empty() || rest.starts_with('#') {
        Ok(())
    } else {
        Err(TitleParseError::Unsupported)
    }
}

fn compose_title_document(
    text: &str,
    document: &TitleDocument,
    replacement: &str,
) -> Result<String, TitleParseError> {
    let token = match document.style {
        TitleStyle::SingleQuoted => {
            if replacement
                .chars()
                .any(|ch| ch == '\n' || ch == '\r' || ch.is_control())
            {
                return Err(TitleParseError::Unsupported);
            }
            format!("'{}'", replacement.replace('\'', "''"))
        }
        TitleStyle::DoubleQuoted => double_quote(replacement)?,
        TitleStyle::Plain if plain_safe(replacement) => replacement.to_owned(),
        TitleStyle::Plain => double_quote(replacement)?,
    };
    let mut composed = String::with_capacity(text.len() - document.value_span.len() + token.len());
    composed.push_str(&text[..document.value_span.start]);
    composed.push_str(&token);
    composed.push_str(&text[document.value_span.end..]);

    let parsed = parse_title_document(&composed).map_err(|_| TitleParseError::Unsupported)?;
    if parsed.value != replacement {
        return Err(TitleParseError::Unsupported);
    }
    let (Value::Mapping(original), Value::Mapping(updated)) = (&document.parsed, &parsed.parsed)
    else {
        return Err(TitleParseError::Unsupported);
    };
    if original.len() != updated.len() {
        return Err(TitleParseError::Unsupported);
    }
    for (key, value) in original {
        if key.as_str() == Some("title") {
            continue;
        }
        if updated.get(key) != Some(value) {
            return Err(TitleParseError::Unsupported);
        }
    }
    Ok(composed)
}

fn double_quote(text: &str) -> Result<String, TitleParseError> {
    serde_json::to_string(text).map_err(|_| TitleParseError::Unsupported)
}

fn plain_safe(text: &str) -> bool {
    if text.is_empty() || text.trim() != text || text.contains('\n') || text.contains('\r') {
        return false;
    }
    if text.chars().any(char::is_control) {
        return false;
    }
    if text
        .chars()
        .next()
        .is_some_and(|ch| "-?:,[]{}#&*!|>'\"%@`".contains(ch))
    {
        return false;
    }
    if matches!(
        text.to_ascii_lowercase().as_str(),
        "yes" | "no" | "true" | "false" | "on" | "off" | "null"
    ) {
        return false;
    }
    matches!(serde_yaml::from_str::<Value>(text), Ok(Value::String(value)) if value == text)
}

#[cfg(test)]
#[path = "companion_target_tests.rs"]
mod tests;
