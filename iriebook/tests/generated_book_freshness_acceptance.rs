//! Independent real-publication acceptance for generated book freshness.
//!
//! Drives real Pandoc/XeLaTeX, Calibre, and ZIP archive generation through the
//! publication manager and inspects the hidden build stamps beside the real
//! EPUB, profile PDF, and AZW3 outputs. Covers content-hash freshness, ignored
//! timestamps and git revisions, input-change reasons, PDF-profile isolation,
//! output replacement, and the embed-cover toggle.

#![cfg(unix)]

use image::{Rgb, RgbImage};
use iriebook::engines::{
    analysis::word_analyzer::WordAnalyzer,
    text_processing::{
        markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
        whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
    },
    validation::validator::Validator,
};
use iriebook::managers::ebook_publication::{EbookPublicationManager, PublishArgs};
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, file, git::GitClient, pandoc::PandocConverter,
    publication_context, publication_provenance, series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::publication_provenance::{
    PUBLICATION_PROVENANCE_SCHEMA, PublicationOutputKind, PublicationOutputStaleReason,
    PublicationOutputStatus,
};
use iriebook::utilities::types::{PdfPageProfile, PublicationOptions};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;

const MANUSCRIPT: &str = "# Synthetic Book\n\n## Chapter 1\n\nThe old lantern glowed.\n";
const METADATA: &str = "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\nrights: \"© 2026 Synthetic Author\"\ncover-image: cover.jpg\n---\n";
const COPYRIGHT: &str = "All rights reserved.\n";

fn manager(workspace: PathBuf) -> EbookPublicationManager {
    EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        iriebook::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(workspace)),
    )
}

fn options(embed_cover: bool) -> PublicationOptions {
    PublicationOptions {
        embed_cover,
        epub: true,
        pdf: true,
        azw3: true,
        pdf_profile: PdfPageProfile::Draft2Digital,
    }
}

fn git(folder: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(folder)
        .args(args)
        .output()
        .expect("git must run");
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write_cover(path: &Path, color: [u8; 3]) {
    RgbImage::from_pixel(12, 18, Rgb(color)).save(path).unwrap();
}

struct FreshnessBook {
    _temp: TempDir,
    folder: PathBuf,
    book: PathBuf,
    epub: PathBuf,
    profile_pdf: PathBuf,
    azw3: PathBuf,
}

fn fixture(embed_cover: bool, publish_pdf: bool, publish_azw3: bool) -> FreshnessBook {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("synthetic-book");
    fs::create_dir_all(folder.join("images")).unwrap();
    fs::write(folder.join("book.md"), MANUSCRIPT).unwrap();
    fs::write(folder.join("metadata.yaml"), METADATA).unwrap();
    write_cover(&folder.join("cover.jpg"), [210, 80, 40]);
    fs::write(folder.join("copyright.txt"), COPYRIGHT).unwrap();
    fs::write(
        folder.join("content-images.yaml"),
        "version: 1\nimages:\n  images/map.png:\n    description: Map\n",
    )
    .unwrap();
    fs::write(folder.join("images/map.png"), b"synthetic map bytes").unwrap();
    fs::write(
        folder.join("config.json"),
        "{\n  \"replace-pairs\": [\n    {\"source\": \"lantern\", \"target\": \"beacon\"}\n  ]\n}\n",
    )
    .unwrap();

    let book = folder.join("book.md");
    let profile = PdfPageProfile::Draft2Digital;
    let document = file::load_pdf_profile_document(&book, profile).unwrap();
    file::save_pdf_profile_document(&book, profile, &document).unwrap();

    git(&folder, &["init"]);
    git(&folder, &["config", "user.email", "synthetic@example.com"]);
    git(&folder, &["config", "user.name", "Synthetic Author"]);
    git(&folder, &["add", "."]);
    git(&folder, &["commit", "-m", "Initial synthetic book"]);

    let epub = file::get_output_file_name(&book).unwrap();
    let profile_pdf = file::get_profile_pdf_path(&book, profile).unwrap();
    let azw3 = epub.with_extension("azw3");

    let options = PublicationOptions {
        embed_cover,
        epub: true,
        pdf: publish_pdf,
        azw3: publish_azw3,
        pdf_profile: profile,
    };
    let context = publication_context::for_book(&book, options).unwrap();
    let result = manager(temp.path().to_path_buf())
        .publish(PublishArgs {
            context,
            output_path: None,
            enable_word_stats: false,
            enable_publishing: true,
            config_root: Some(temp.path()),
            replace_pairs: None,
        })
        .unwrap();
    assert!(
        result.validation_passed,
        "publication failed: {:?}",
        result.validation_error
    );
    assert_eq!(result.epub_output_path.as_deref(), Some(epub.as_path()));
    assert_eq!(
        result.pdf_output_path.as_deref(),
        publish_pdf.then_some(profile_pdf.as_path())
    );
    assert_eq!(
        result.azw3_output_path.as_deref(),
        publish_azw3.then_some(azw3.as_path())
    );
    assert!(
        epub.is_file(),
        "EPUB was not generated at {}",
        epub.display()
    );
    if publish_pdf {
        assert!(
            profile_pdf.is_file(),
            "profile PDF was not generated at {}",
            profile_pdf.display()
        );
    }
    if publish_azw3 {
        assert!(
            azw3.is_file(),
            "AZW3 was not generated at {}",
            azw3.display()
        );
    }

    FreshnessBook {
        _temp: temp,
        folder,
        book,
        epub,
        profile_pdf,
        azw3,
    }
}

fn sidecar_path(output: &Path) -> PathBuf {
    let name = output.file_name().unwrap().to_string_lossy();
    output
        .parent()
        .unwrap()
        .join(format!(".{name}.iriebook-build.json"))
}

fn publication_epub_entries(epub: &Path) -> Vec<(String, Vec<u8>)> {
    let file = fs::File::open(epub).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        if entry.is_dir() || entry.name().unwrap() == "META-INF/calibre_bookmarks.txt" {
            continue;
        }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        entries.push((entry.name().unwrap().to_string(), bytes));
    }
    entries
}

fn rewrite_epub_with_calibre_bookmarks(
    epub: &Path,
    entries: &[(String, Vec<u8>)],
    stored_entry: &str,
) {
    let file = fs::File::create(epub).unwrap();
    let mut writer = zip::ZipWriter::new(file);
    let stored =
        zip::write::FileOptions::<()>::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::FileOptions::<()>::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let mimetype = entries
        .iter()
        .find(|(name, _)| name == "mimetype")
        .expect("published EPUB must contain mimetype");
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(&mimetype.1).unwrap();

    // Reorder and recompress publication members like an archive rewrite by a
    // reader, while keeping every member's uncompressed bytes intact.
    writer.add_directory("META-INF/", deflated).unwrap();
    for (name, bytes) in entries.iter().rev() {
        if name == "mimetype" {
            continue;
        }
        let options = if name == stored_entry {
            stored
        } else {
            deflated
        };
        writer.start_file(name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer
        .start_file("META-INF/calibre_bookmarks.txt", deflated)
        .unwrap();
    writer.write_all(b"encoding=json+base64:\nW10=\n").unwrap();
    writer.finish().unwrap();
}

fn status_for(
    book: &FreshnessBook,
    options: PublicationOptions,
    kind: PublicationOutputKind,
    output: &Path,
) -> PublicationOutputStatus {
    let inputs =
        publication_provenance::capture_current_publication_inputs(&book.book, options).unwrap();
    publication_provenance::publication_output_status(&inputs, kind, output)
}

fn built_at(status: &PublicationOutputStatus) -> String {
    match status {
        PublicationOutputStatus::Fresh { built_at } => built_at.clone(),
        other => panic!("expected fresh, got {other:?}"),
    }
}

fn stale_reasons(status: &PublicationOutputStatus) -> Vec<PublicationOutputStaleReason> {
    match status {
        PublicationOutputStatus::Outdated { reasons, .. } => reasons.clone(),
        other => panic!("expected outdated, got {other:?}"),
    }
}

fn assert_fresh(book: &FreshnessBook, options: PublicationOptions, kind: PublicationOutputKind) {
    let output = match kind {
        PublicationOutputKind::Epub => &book.epub,
        PublicationOutputKind::Pdf => &book.profile_pdf,
        PublicationOutputKind::Azw3 => &book.azw3,
    };
    let status = status_for(book, options, kind, output);
    assert!(
        matches!(status, PublicationOutputStatus::Fresh { .. }),
        "expected fresh {kind:?}, got {status:?}"
    );
}

fn assert_all_stale(
    book: &FreshnessBook,
    options: PublicationOptions,
    reason: PublicationOutputStaleReason,
) {
    for kind in [
        PublicationOutputKind::Epub,
        PublicationOutputKind::Pdf,
        PublicationOutputKind::Azw3,
    ] {
        let output = match kind {
            PublicationOutputKind::Epub => &book.epub,
            PublicationOutputKind::Pdf => &book.profile_pdf,
            PublicationOutputKind::Azw3 => &book.azw3,
        };
        let status = status_for(book, options, kind, output);
        assert_eq!(
            stale_reasons(&status),
            vec![reason],
            "expected {kind:?} outdated only for {reason:?}"
        );
    }
}

#[test]
fn real_publication_stamps_fresh_artifacts_and_content_changes_mark_them_outdated() {
    let book = fixture(true, true, true);
    let opts = options(true);

    // Every real generated artifact has a hidden sidecar beside it, and the
    // stamp records content identities plus the actual output bytes/SHA-256.
    for (kind, output) in [
        (PublicationOutputKind::Epub, &book.epub),
        (PublicationOutputKind::Pdf, &book.profile_pdf),
        (PublicationOutputKind::Azw3, &book.azw3),
    ] {
        let stamp_path = sidecar_path(output);
        assert!(
            stamp_path.is_file(),
            "missing build stamp {} for {kind:?}",
            stamp_path.display()
        );
        let stamp = publication_provenance::read_publication_stamp(output)
            .unwrap()
            .unwrap_or_else(|| panic!("unreadable build stamp for {kind:?}"));
        assert_eq!(stamp.schema, PUBLICATION_PROVENANCE_SCHEMA);
        assert!(
            stamp.built_at.contains('T'),
            "built_at must be a timestamp: {}",
            stamp.built_at
        );
        assert!(stamp.inputs.embed_cover);
        assert!(stamp.inputs.cover.is_some());
        assert!(stamp.inputs.copyright.is_some());
        assert!(stamp.inputs.manuscript.as_str().len() == 64);
        assert!(stamp.inputs.metadata.as_str().len() == 64);
        assert!(stamp.inputs.content_images.as_str().len() == 64);
        assert!(stamp.inputs.book_config.as_str().len() == 64);
        assert!(stamp.inputs.pdf_profile.as_str().len() == 64);
        assert!(stamp.inputs.generator.starts_with("iriebook/"));
        let bytes = fs::read(output).unwrap();
        assert_eq!(stamp.output.bytes, bytes.len() as u64);
        assert_eq!(
            stamp.output.sha256.as_str(),
            iriebook::utilities::hash::sha256_hex_bytes(&bytes)
        );
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&stamp_path).unwrap()).unwrap();
        let serialized = serde_json::to_string(&raw).unwrap();
        assert!(
            !serialized.contains("revision") && !serialized.contains("git_"),
            "stamp must not record a git revision: {serialized}"
        );
    }
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
    assert_fresh(&book, opts, PublicationOutputKind::Pdf);
    assert_fresh(&book, opts, PublicationOutputKind::Azw3);

    // Rewriting the same manuscript bytes changes mtime but not freshness, and
    // changing the git HEAD with an unrelated commit does not stale outputs.
    fs::write(&book.book, MANUSCRIPT).unwrap();
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
    fs::write(book.folder.join("notes.txt"), "unrelated notes\n").unwrap();
    git(&book.folder, &["add", "notes.txt"]);
    git(&book.folder, &["commit", "-m", "Unrelated commit"]);
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
    assert_fresh(&book, opts, PublicationOutputKind::Pdf);
    assert_fresh(&book, opts, PublicationOutputKind::Azw3);

    // Built time is display-only: replacing it in the stamp with an old date
    // does not change freshness.
    let stamp_path = sidecar_path(&book.epub);
    let mut raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&stamp_path).unwrap()).unwrap();
    raw["built_at"] = serde_json::json!("2000-01-01T00:00:00Z");
    fs::write(&stamp_path, serde_json::to_string_pretty(&raw).unwrap()).unwrap();
    assert_eq!(
        status_for(&book, opts, PublicationOutputKind::Epub, &book.epub),
        PublicationOutputStatus::Fresh {
            built_at: "2000-01-01T00:00:00Z".to_string(),
        }
    );
    fs::write(&stamp_path, serde_json::to_string_pretty(&raw).unwrap()).unwrap();
    // Restore a realistic built_at so later status comparisons stay readable.
    raw["built_at"] = serde_json::json!("2026-12-30T10:00:00Z");
    fs::write(&stamp_path, serde_json::to_string_pretty(&raw).unwrap()).unwrap();

    // Manuscript change stales every generated format.
    fs::write(&book.book, "# Synthetic Book\n\nChanged lantern text.\n").unwrap();
    assert_all_stale(&book, opts, PublicationOutputStaleReason::ManuscriptChanged);
    fs::write(&book.book, MANUSCRIPT).unwrap();

    // Effective metadata change stales every format without moving output paths.
    let changed_metadata = "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\nrights: \"Reserved Rights\"\ncover-image: cover.jpg\n---\n";
    fs::write(book.folder.join("metadata.yaml"), changed_metadata).unwrap();
    assert_all_stale(&book, opts, PublicationOutputStaleReason::MetadataChanged);
    fs::write(book.folder.join("metadata.yaml"), METADATA).unwrap();

    // Embedded cover change stales every format.
    let original_cover = fs::read(book.folder.join("cover.jpg")).unwrap();
    write_cover(&book.folder.join("cover.jpg"), [20, 120, 220]);
    assert_all_stale(&book, opts, PublicationOutputStaleReason::CoverChanged);
    fs::write(book.folder.join("cover.jpg"), &original_cover).unwrap();

    // Content image bytes and the manifest both belong to the same input.
    let original_map = fs::read(book.folder.join("images/map.png")).unwrap();
    fs::write(book.folder.join("images/map.png"), b"changed map bytes").unwrap();
    assert_all_stale(
        &book,
        opts,
        PublicationOutputStaleReason::ContentImagesChanged,
    );
    fs::write(book.folder.join("images/map.png"), &original_map).unwrap();
    fs::write(
        book.folder.join("content-images.yaml"),
        "version: 1\nimages:\n  images/map.png:\n    description: Changed Map\n",
    )
    .unwrap();
    assert_all_stale(
        &book,
        opts,
        PublicationOutputStaleReason::ContentImagesChanged,
    );
    fs::write(
        book.folder.join("content-images.yaml"),
        "version: 1\nimages:\n  images/map.png:\n    description: Map\n",
    )
    .unwrap();

    // Effective replacement rules from config.json stale every format.
    fs::write(
        book.folder.join("config.json"),
        "{\n  \"replace-pairs\": [\n    {\"source\": \"lantern\", \"target\": \"signal\"}\n  ]\n}\n",
    )
    .unwrap();
    assert_all_stale(&book, opts, PublicationOutputStaleReason::BookConfigChanged);
    fs::write(
        book.folder.join("config.json"),
        "{\n  \"replace-pairs\": [\n    {\"source\": \"lantern\", \"target\": \"beacon\"}\n  ]\n}\n",
    )
    .unwrap();

    // Copyright text change stales every format.
    fs::write(book.folder.join("copyright.txt"), "Changed copyright.\n").unwrap();
    assert_all_stale(&book, opts, PublicationOutputStaleReason::CopyrightChanged);
    fs::write(book.folder.join("copyright.txt"), COPYRIGHT).unwrap();

    // PDF profile edits stale only the PDF; EPUB and AZW3 remain fresh.
    let profile_path =
        file::get_pdf_profile_file(&book.book, PdfPageProfile::Draft2Digital, "profile.json")
            .unwrap();
    let original_profile = fs::read(&profile_path).unwrap();
    let mut profile = file::read_pdf_profile_document(&book.book, PdfPageProfile::Draft2Digital)
        .unwrap()
        .unwrap();
    profile.render.font_size = if profile.render.font_size == "11pt" {
        "12pt".to_string()
    } else {
        "11pt".to_string()
    };
    file::save_pdf_profile_document(&book.book, PdfPageProfile::Draft2Digital, &profile).unwrap();
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
    assert_fresh(&book, opts, PublicationOutputKind::Azw3);
    assert_eq!(
        stale_reasons(&status_for(
            &book,
            opts,
            PublicationOutputKind::Pdf,
            &book.profile_pdf
        )),
        vec![PublicationOutputStaleReason::PdfProfileChanged]
    );
    fs::write(&profile_path, original_profile).unwrap();
    assert_fresh(&book, opts, PublicationOutputKind::Pdf);

    // Replacing a generated output manually stales only that artifact.
    let original_epub = fs::read(&book.epub).unwrap();
    fs::write(&book.epub, b"manually replaced output").unwrap();
    assert_eq!(
        stale_reasons(&status_for(
            &book,
            opts,
            PublicationOutputKind::Epub,
            &book.epub
        )),
        vec![PublicationOutputStaleReason::OutputChanged]
    );
    assert_fresh(&book, opts, PublicationOutputKind::Pdf);
    assert_fresh(&book, opts, PublicationOutputKind::Azw3);
    fs::write(&book.epub, &original_epub).unwrap();
    assert_fresh(&book, opts, PublicationOutputKind::Epub);

    // Sanity: the recorded built_at is carried into outdated statuses too.
    fs::write(&book.book, "# Synthetic Book\n\nFinal changed text.\n").unwrap();
    let status = status_for(&book, opts, PublicationOutputKind::Epub, &book.epub);
    match status {
        PublicationOutputStatus::Outdated { built_at, reasons } => {
            assert_eq!(built_at, "2026-12-30T10:00:00Z");
            assert_eq!(
                reasons,
                vec![PublicationOutputStaleReason::ManuscriptChanged]
            );
        }
        other => panic!("expected outdated, got {other:?}"),
    }
    fs::write(&book.book, MANUSCRIPT).unwrap();
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
}

#[test]
fn cover_edits_are_ignored_while_embedding_is_off_and_toggling_embedding_stales_outputs() {
    let book = fixture(false, false, false);
    let off = PublicationOptions {
        embed_cover: false,
        epub: true,
        pdf: false,
        azw3: false,
        pdf_profile: PdfPageProfile::Draft2Digital,
    };
    let epub_built_at = built_at(&status_for(
        &book,
        off,
        PublicationOutputKind::Epub,
        &book.epub,
    ));

    let cover_path = book.folder.join("cover.jpg");
    let original_cover = fs::read(&cover_path).unwrap();
    write_cover(&cover_path, [15, 200, 90]);
    let status = status_for(&book, off, PublicationOutputKind::Epub, &book.epub);
    assert_eq!(
        status,
        PublicationOutputStatus::Fresh {
            built_at: epub_built_at.clone(),
        }
    );

    let on = PublicationOptions {
        embed_cover: true,
        ..off
    };
    let status = status_for(&book, on, PublicationOutputKind::Epub, &book.epub);
    assert_eq!(
        status,
        PublicationOutputStatus::Outdated {
            built_at: epub_built_at,
            reasons: vec![PublicationOutputStaleReason::CoverEmbeddingChanged],
        }
    );
    fs::write(&cover_path, original_cover).unwrap();
}

#[test]
fn real_epub_publication_records_payload_and_ignores_calibre_reader_metadata() {
    let book = fixture(true, true, true);
    let opts = options(true);

    let epub_stamp_path = sidecar_path(&book.epub);
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&epub_stamp_path).unwrap()).unwrap();
    let payload = raw["output"]
        .get("epub_payload")
        .unwrap_or_else(|| panic!("EPUB stamp must record canonical epub_payload: {raw}"));
    let entries = publication_epub_entries(&book.epub);
    let expected_payload_bytes: u64 = entries.iter().map(|(_, bytes)| bytes.len() as u64).sum();
    assert_eq!(payload["bytes"].as_u64(), Some(expected_payload_bytes));
    let payload_sha = payload["sha256"]
        .as_str()
        .expect("epub_payload must record a sha256 digest");
    assert_eq!(payload_sha.len(), 64);
    assert!(
        payload_sha
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    );
    let stamp = publication_provenance::read_publication_stamp(&book.epub)
        .unwrap()
        .unwrap();
    assert_ne!(payload_sha, stamp.output.sha256.as_str());
    assert_eq!(
        raw["output"]["bytes"].as_u64(),
        Some(fs::metadata(&book.epub).unwrap().len())
    );

    for output in [&book.profile_pdf, &book.azw3] {
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(sidecar_path(output)).unwrap()).unwrap();
        assert!(
            raw["output"].get("epub_payload").is_none(),
            "non-EPUB stamp {} must not record epub_payload",
            output.display()
        );
    }
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
    assert_fresh(&book, opts, PublicationOutputKind::Pdf);
    assert_fresh(&book, opts, PublicationOutputKind::Azw3);

    let original_raw = fs::read(&book.epub).unwrap();
    let stored_entry = entries
        .iter()
        .map(|(name, _)| name.as_str())
        .find(|name| *name != "mimetype")
        .expect("published EPUB must have publication members beside mimetype")
        .to_string();
    rewrite_epub_with_calibre_bookmarks(&book.epub, &entries, &stored_entry);

    let rewritten_raw = fs::read(&book.epub).unwrap();
    assert_ne!(original_raw, rewritten_raw);
    assert_ne!(
        iriebook::utilities::hash::sha256_hex_bytes(&original_raw),
        iriebook::utilities::hash::sha256_hex_bytes(&rewritten_raw)
    );
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
    assert_fresh(&book, opts, PublicationOutputKind::Pdf);
    assert_fresh(&book, opts, PublicationOutputKind::Azw3);

    // Changing a publication member still marks only the EPUB as modified,
    // even while reader bookmarks and archive reordering remain present.
    let mut changed_entries = publication_epub_entries(&book.epub);
    let content = changed_entries
        .iter_mut()
        .find(|(name, bytes)| {
            (name.ends_with(".xhtml") || name.ends_with(".html"))
                && !name.ends_with("nav.xhtml")
                && !bytes.is_empty()
        })
        .expect("published EPUB must contain a content document");
    content
        .1
        .extend_from_slice(b"\n<!-- synthetic publication content change -->\n");
    rewrite_epub_with_calibre_bookmarks(&book.epub, &changed_entries, &stored_entry);

    assert_eq!(
        stale_reasons(&status_for(
            &book,
            opts,
            PublicationOutputKind::Epub,
            &book.epub
        )),
        vec![PublicationOutputStaleReason::OutputChanged]
    );
    assert_fresh(&book, opts, PublicationOutputKind::Pdf);
    assert_fresh(&book, opts, PublicationOutputKind::Azw3);

    fs::write(&book.epub, original_raw).unwrap();
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
}

#[test]
fn legacy_epub_stamp_without_payload_keeps_raw_byte_comparison() {
    let book = fixture(true, true, true);
    let opts = options(true);
    let stamp_path = sidecar_path(&book.epub);
    let mut raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&stamp_path).unwrap()).unwrap();
    assert!(
        raw["output"].get("epub_payload").is_some(),
        "new publication stamp should start with epub_payload before simulating a legacy stamp"
    );
    raw["output"]
        .as_object_mut()
        .unwrap()
        .remove("epub_payload");
    fs::write(&stamp_path, serde_json::to_vec_pretty(&raw).unwrap()).unwrap();
    assert_fresh(&book, opts, PublicationOutputKind::Epub);

    let original_raw = fs::read(&book.epub).unwrap();
    let entries = publication_epub_entries(&book.epub);
    let stored_entry = entries
        .iter()
        .map(|(name, _)| name.as_str())
        .find(|name| *name != "mimetype")
        .expect("published EPUB must have publication members beside mimetype")
        .to_string();
    rewrite_epub_with_calibre_bookmarks(&book.epub, &entries, &stored_entry);
    assert_ne!(fs::read(&book.epub).unwrap(), original_raw);

    // A legacy stamp has no payload identity, so raw-byte comparison still
    // reports the reader-rewritten archive as modified until it is rebuilt.
    assert_eq!(
        stale_reasons(&status_for(
            &book,
            opts,
            PublicationOutputKind::Epub,
            &book.epub
        )),
        vec![PublicationOutputStaleReason::OutputChanged]
    );

    fs::write(&book.epub, original_raw).unwrap();
    assert_fresh(&book, opts, PublicationOutputKind::Epub);
}
