//! Build provenance persistence and input fingerprint capture.
//!
//! The manager writes one hidden sidecar beside each successful generated
//! artifact. Display callers capture the current book inputs with the same
//! functions and compare them to that sidecar. Hashing reads file bytes; file
//! timestamps are never used as freshness evidence.

use crate::resource_access::atomic_write;
use crate::resource_access::content_images;
use crate::resource_access::file;
use crate::resource_access::publication_context;
use crate::utilities::content_image_layout::CONTENT_IMAGES_MANIFEST_FILE;
use crate::utilities::hash::{Sha256Digest, sha256_hex_bytes};
use crate::utilities::publication_context::{PublicationContext, PublicationIdentity};
use crate::utilities::publication_language::PublicationLanguageSummary;
use crate::utilities::publication_provenance::{
    PUBLICATION_GENERATOR, PUBLICATION_PROVENANCE_SCHEMA, PublicationBuildStamp,
    PublicationInputSnapshot, PublicationOutputFileFingerprint, PublicationOutputKind,
    PublicationOutputPayloadFingerprint, PublicationOutputStaleReason, PublicationOutputStatus,
    evaluate_publication_output,
};
use crate::utilities::types::{
    BookMetadata, PdfPageProfile, PdfProfileDocument, PublicationOptions, ReplacePair,
};
use anyhow::{Context, Result};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const CALIBRE_BOOKMARKS_ENTRY: &str = "META-INF/calibre_bookmarks.txt";
const EPUB_PAYLOAD_DOMAIN: &[u8] = b"iriebook-epub-payload-v1\0";

/// Capture current inputs for a book from disk without mutating any files.
pub fn capture_current_publication_inputs(
    book_path: &Path,
    options: PublicationOptions,
) -> Result<PublicationInputSnapshot> {
    let options = options.normalized();
    let context = publication_context::for_book(book_path, options)?;
    let manuscript = file::read_file(book_path)?;
    let replace_pairs = file::load_book_config(book_path)?.and_then(|config| config.replace_pairs);
    capture_publication_inputs(&context, replace_pairs.as_deref(), &manuscript)
}

/// Capture the inputs the publication manager actually used for one build.
pub fn capture_publication_inputs(
    context: &PublicationContext,
    replace_pairs: Option<&[ReplacePair]>,
    manuscript_content: &str,
) -> Result<PublicationInputSnapshot> {
    let options = context.publication_options.normalized();
    let book_folder = file::get_book_folder(&context.book_path);

    Ok(PublicationInputSnapshot {
        manuscript: text_digest(manuscript_content),
        metadata: metadata_digest(context)?,
        cover: file_digest(&book_folder.join("cover.jpg"))?,
        embed_cover: options.embed_cover,
        content_images: content_images_digest(&context.book_path)?,
        book_config: serialized_digest(&replace_pairs.unwrap_or(&[]))?,
        copyright: file_digest(&book_folder.join("copyright.txt"))?,
        pdf_profile: pdf_profile_digest(&context.book_path, options.pdf_profile)?,
        generator: PUBLICATION_GENERATOR.to_string(),
    })
}

/// Write the hidden sidecar beside one generated artifact.
pub fn write_publication_output_stamp(
    output_path: &Path,
    inputs: &PublicationInputSnapshot,
) -> Result<()> {
    let stamp = PublicationBuildStamp {
        schema: PUBLICATION_PROVENANCE_SCHEMA,
        built_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        inputs: inputs.clone(),
        output: output_file_fingerprint(output_path)?,
    };
    let content = serde_json::to_string_pretty(&stamp)
        .context("Failed to serialize publication build stamp")?;
    let stamp_path = stamp_path_for(output_path);
    atomic_write::write(&stamp_path, format!("{content}\n").as_bytes(), None)
        .map_err(|error| anyhow::anyhow!("Failed to write build stamp: {error}"))?;
    Ok(())
}

/// Read one artifact's build stamp. Missing, unreadable, or unsupported stamps
/// are all reported as absent so callers show `Unknown` rather than a guess.
pub fn read_publication_stamp(output_path: &Path) -> Result<Option<PublicationBuildStamp>> {
    let stamp_path = stamp_path_for(output_path);
    let content = match fs::read_to_string(&stamp_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| {
                format!(
                    "Failed to read publication build stamp: {}",
                    stamp_path.display()
                )
            });
        }
    };
    let stamp: PublicationBuildStamp = match serde_json::from_str(&content) {
        Ok(stamp) => stamp,
        Err(_) => return Ok(None),
    };
    if stamp.schema != PUBLICATION_PROVENANCE_SCHEMA {
        return Ok(None);
    }
    Ok(Some(stamp))
}

/// Compare one existing artifact with current inputs and its recorded stamp.
pub fn publication_output_status(
    current_inputs: &PublicationInputSnapshot,
    kind: PublicationOutputKind,
    output_path: &Path,
) -> PublicationOutputStatus {
    let stamp = match read_publication_stamp(output_path) {
        Ok(Some(stamp)) => stamp,
        _ => return PublicationOutputStatus::Unknown,
    };
    let actual = match output_file_fingerprint(output_path) {
        Ok(actual) => actual,
        Err(_) => {
            return PublicationOutputStatus::Outdated {
                built_at: stamp.built_at,
                reasons: vec![PublicationOutputStaleReason::OutputChanged],
            };
        }
    };
    evaluate_publication_output(&stamp, current_inputs, kind, &actual)
}

fn stamp_path_for(output_path: &Path) -> PathBuf {
    let name = output_path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_string());
    output_path
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!(".{name}.iriebook-build.json"))
}

fn output_file_fingerprint(path: &Path) -> Result<PublicationOutputFileFingerprint> {
    let bytes = fs::read(path)
        .with_context(|| format!("Failed to read generated output: {}", path.display()))?;
    let epub_payload = if is_epub_output(path) {
        epub_payload_fingerprint(path).ok()
    } else {
        None
    };
    Ok(PublicationOutputFileFingerprint {
        bytes: bytes.len() as u64,
        sha256: digest_bytes(&bytes),
        epub_payload,
    })
}

fn is_epub_output(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("epub"))
}

fn epub_payload_fingerprint(path: &Path) -> Result<PublicationOutputPayloadFingerprint> {
    let file = fs::File::open(path)
        .with_context(|| format!("Failed to open EPUB archive: {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("Failed to read EPUB archive: {}", path.display()))?;
    let mut entries: Vec<(String, u64, [u8; 32])> = Vec::new();

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).with_context(|| {
            format!(
                "Failed to read EPUB archive entry {index} in {}",
                path.display()
            )
        })?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .with_context(|| {
                format!(
                    "Failed to read EPUB archive entry name in {}",
                    path.display()
                )
            })?
            .into_owned();
        if name == CALIBRE_BOOKMARKS_ENTRY {
            continue;
        }

        let mut hasher = Sha256::new();
        let mut bytes = 0u64;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = entry.read(&mut buffer).with_context(|| {
                format!(
                    "Failed to read EPUB archive entry {name} in {}",
                    path.display()
                )
            })?;
            if read == 0 {
                break;
            }
            bytes = bytes
                .checked_add(read as u64)
                .context("EPUB archive entry size overflow")?;
            hasher.update(&buffer[..read]);
        }
        entries.push((name, bytes, hasher.finalize().into()));
    }

    entries.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then(left.1.cmp(&right.1))
            .then(left.2.cmp(&right.2))
    });

    let mut payload = Sha256::new();
    payload.update(EPUB_PAYLOAD_DOMAIN);
    let mut total_bytes = 0u64;
    for (name, bytes, entry_digest) in &entries {
        payload.update((name.len() as u64).to_le_bytes());
        payload.update(name.as_bytes());
        payload.update(bytes.to_le_bytes());
        payload.update(entry_digest);
        total_bytes = total_bytes
            .checked_add(*bytes)
            .context("EPUB payload size overflow")?;
    }
    Ok(PublicationOutputPayloadFingerprint {
        bytes: total_bytes,
        sha256: digest_from_hasher(payload),
    })
}

fn digest_from_hasher(hasher: Sha256) -> Sha256Digest {
    let bytes = hasher.finalize();
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Sha256Digest::try_from(hex).expect("SHA-256 hex is a valid digest")
}

fn metadata_digest(context: &PublicationContext) -> Result<Sha256Digest> {
    #[derive(Serialize)]
    struct MetadataInputs<'a> {
        metadata: &'a BookMetadata,
        language: PublicationLanguageSummary,
        identity: String,
    }

    let inputs = MetadataInputs {
        metadata: &context.metadata,
        language: context.language_summary(),
        identity: identity_key(&context.identity),
    };
    serialized_digest(&inputs)
}

fn identity_key(identity: &PublicationIdentity) -> String {
    match identity {
        PublicationIdentity::Unregistered => "unregistered".to_string(),
        PublicationIdentity::Original { source_id } => format!("original:{source_id}"),
        PublicationIdentity::Edition {
            edition_id,
            source_id,
            target_language,
        } => format!(
            "edition:{edition_id}:{source_id}:{}",
            target_language.as_str()
        ),
    }
}

fn pdf_profile_digest(book_path: &Path, profile: PdfPageProfile) -> Result<Sha256Digest> {
    let document = match file::read_pdf_profile_document(book_path, profile)? {
        Some(document) => document,
        None => PdfProfileDocument::from(profile.output_profile()),
    };
    serialized_digest(&document)
}

fn content_images_digest(book_path: &Path) -> Result<Sha256Digest> {
    let mut entries: Vec<(String, Sha256Digest)> = Vec::new();
    if let Some(digest) = file_digest(&content_images::manifest_path(book_path))? {
        entries.push((CONTENT_IMAGES_MANIFEST_FILE.to_string(), digest));
    }
    collect_image_files(&content_images::folder(book_path), "images", &mut entries)?;
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    serialized_digest(&entries)
}

fn collect_image_files(
    directory: &Path,
    relative: &str,
    entries: &mut Vec<(String, Sha256Digest)>,
) -> Result<()> {
    let metadata = match fs::symlink_metadata(directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| {
                format!(
                    "Failed to inspect content images folder: {}",
                    directory.display()
                )
            });
        }
    };
    if !metadata.file_type().is_dir() {
        return Ok(());
    }

    let mut children = fs::read_dir(directory)
        .with_context(|| {
            format!(
                "Failed to read content images folder: {}",
                directory.display()
            )
        })?
        .collect::<std::io::Result<Vec<_>>>()?;
    children.sort_by_key(|entry| entry.file_name());

    for child in children {
        let path = child.path();
        let name = child.file_name().to_string_lossy().into_owned();
        let relative_path = format!("{relative}/{name}");
        let file_type = fs::symlink_metadata(&path)?.file_type();
        if file_type.is_dir() {
            collect_image_files(&path, &relative_path, entries)?;
        } else if file_type.is_file() {
            let bytes = fs::read(&path)
                .with_context(|| format!("Failed to read content image: {}", path.display()))?;
            entries.push((relative_path, digest_bytes(&bytes)));
        }
    }
    Ok(())
}

fn file_digest(path: &Path) -> Result<Option<Sha256Digest>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(digest_bytes(&bytes))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error)
            .with_context(|| format!("Failed to read publication input: {}", path.display())),
    }
}

fn serialized_digest<T: Serialize>(value: &T) -> Result<Sha256Digest> {
    let bytes = serde_json::to_vec(value).context("Failed to serialize publication input")?;
    Ok(digest_bytes(&bytes))
}

fn text_digest(value: &str) -> Sha256Digest {
    digest_bytes(value.as_bytes())
}

fn digest_bytes(bytes: &[u8]) -> Sha256Digest {
    Sha256Digest::try_from(sha256_hex_bytes(bytes)).expect("SHA-256 hex is a valid digest")
}

#[cfg(test)]
#[path = "publication_provenance_tests.rs"]
mod tests;
