//! Independent acceptance for book-detail output freshness discovery.
//!
//! Exercises the real book folder, generated-output files, hidden sidecars,
//! and `get_available_book_outputs` status mapping for EPUB, profile PDF,
//! legacy root PDF, and AZW3 artifacts.

use iriebook::resource_access::file;
use iriebook::resource_access::publication_provenance::{
    capture_current_publication_inputs, read_publication_stamp, write_publication_output_stamp,
};
use iriebook::utilities::publication_provenance::{
    PublicationOutputStaleReason, PublicationOutputStatus,
};
use iriebook::utilities::types::{PdfPageProfile, PublicationOptions};
use iriebook_ui_common::{BookOutputFormat, BookOutputLink, get_available_book_outputs};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const METADATA: &str = "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\nrights: \"© 2026 Synthetic Author\"\ncover-image: cover.jpg\n---\n";
const MANUSCRIPT: &str = "# Synthetic Book\n\n## Chapter 1\n\nOriginal prose.\n";

fn options(embed_cover: bool) -> PublicationOptions {
    PublicationOptions {
        embed_cover,
        epub: true,
        pdf: true,
        azw3: true,
        pdf_profile: PdfPageProfile::Draft2Digital,
    }
}

struct Fixture {
    _temp: TempDir,
    folder: PathBuf,
    book: PathBuf,
    epub: PathBuf,
    legacy_pdf: PathBuf,
    profile_pdf: PathBuf,
    azw3: PathBuf,
}

impl Fixture {
    fn new(embed_cover: bool) -> Self {
        let temp = TempDir::new().unwrap();
        let folder = temp.path().join("synthetic-book");
        fs::create_dir_all(folder.join("images")).unwrap();
        fs::write(folder.join("book.md"), MANUSCRIPT).unwrap();
        fs::write(folder.join("metadata.yaml"), METADATA).unwrap();
        fs::write(folder.join("cover.jpg"), b"original cover bytes").unwrap();
        fs::write(folder.join("copyright.txt"), "Original copyright.\n").unwrap();
        fs::write(
            folder.join("content-images.yaml"),
            "version: 1\nimages:\n  images/map.png:\n    description: Map\n",
        )
        .unwrap();
        fs::write(folder.join("images/map.png"), b"original map bytes").unwrap();
        fs::write(
            folder.join("config.json"),
            "{\"replace-pairs\": [{\"source\": \"old\", \"target\": \"new\"}]}\n",
        )
        .unwrap();

        let book = folder.join("book.md");
        let document =
            file::load_pdf_profile_document(&book, PdfPageProfile::Draft2Digital).unwrap();
        file::save_pdf_profile_document(&book, PdfPageProfile::Draft2Digital, &document).unwrap();

        let epub = file::get_output_file_name(&book).unwrap();
        let legacy_pdf = epub.with_extension("pdf");
        let profile_pdf = file::get_profile_pdf_path(&book, PdfPageProfile::Draft2Digital).unwrap();
        let azw3 = epub.with_extension("azw3");
        fs::create_dir_all(profile_pdf.parent().unwrap()).unwrap();
        fs::write(&epub, b"generated epub bytes").unwrap();
        fs::write(&legacy_pdf, b"legacy root pdf bytes").unwrap();
        fs::write(&profile_pdf, b"generated profile pdf bytes").unwrap();
        fs::write(&azw3, b"generated azw3 bytes").unwrap();

        let inputs = capture_current_publication_inputs(&book, options(embed_cover)).unwrap();
        write_publication_output_stamp(&epub, &inputs).unwrap();
        write_publication_output_stamp(&profile_pdf, &inputs).unwrap();
        write_publication_output_stamp(&azw3, &inputs).unwrap();

        Self {
            _temp: temp,
            folder,
            book,
            epub,
            legacy_pdf,
            profile_pdf,
            azw3,
        }
    }

    fn output(&self, path: &Path) -> BookOutputLink {
        get_available_book_outputs(&self.book, options(true))
            .unwrap()
            .into_iter()
            .find(|output| output.path == path.to_string_lossy())
            .unwrap_or_else(|| panic!("missing output link for {}", path.display()))
    }

    fn outputs(&self, opts: PublicationOptions) -> Vec<BookOutputLink> {
        get_available_book_outputs(&self.book, opts).unwrap()
    }

    fn sidecar(&self, output: &Path) -> PathBuf {
        let name = output.file_name().unwrap().to_string_lossy();
        output
            .parent()
            .unwrap()
            .join(format!(".{name}.iriebook-build.json"))
    }
}

fn reasons(status: &PublicationOutputStatus) -> Vec<PublicationOutputStaleReason> {
    match status {
        PublicationOutputStatus::Outdated { reasons, .. } => reasons.clone(),
        other => panic!("expected outdated, got {other:?}"),
    }
}

fn assert_fresh(status: &PublicationOutputStatus) {
    assert!(
        matches!(status, PublicationOutputStatus::Fresh { .. }),
        "expected fresh, got {status:?}"
    );
}

#[test]
fn discovery_reports_fresh_epub_profile_pdf_and_azw3_while_legacy_root_pdf_is_unknown() {
    let fixture = Fixture::new(true);
    let outputs = fixture.outputs(options(true));

    assert_eq!(outputs.len(), 4);
    assert_eq!(outputs[0].format, BookOutputFormat::Epub);
    assert_eq!(outputs[0].path, fixture.epub.to_string_lossy());
    assert_eq!(outputs[0].display_name, "epub");
    assert_fresh(&outputs[0].status);

    assert_eq!(outputs[1].format, BookOutputFormat::Pdf);
    assert_eq!(outputs[1].path, fixture.legacy_pdf.to_string_lossy());
    assert_eq!(outputs[1].display_name, "pdf");
    assert_eq!(outputs[1].status, PublicationOutputStatus::Unknown);

    assert_eq!(outputs[2].format, BookOutputFormat::Pdf);
    assert_eq!(outputs[2].path, fixture.profile_pdf.to_string_lossy());
    assert_eq!(outputs[2].display_name, "Draft2Digital");
    assert_fresh(&outputs[2].status);

    assert_eq!(outputs[3].format, BookOutputFormat::Azw3);
    assert_eq!(outputs[3].path, fixture.azw3.to_string_lossy());
    assert_eq!(outputs[3].display_name, "azw3");
    assert_fresh(&outputs[3].status);

    for output in [&fixture.epub, &fixture.profile_pdf, &fixture.azw3] {
        assert!(
            fixture.sidecar(output).is_file(),
            "expected hidden sidecar for {}",
            output.display()
        );
        let stamp = read_publication_stamp(output).unwrap().unwrap();
        assert_eq!(stamp.schema, 1);
        assert!(stamp.inputs.embed_cover);
        assert!(stamp.inputs.cover.is_some());
    }
    assert!(
        !fixture.sidecar(&fixture.legacy_pdf).exists(),
        "legacy root PDF must not gain a guessed sidecar"
    );
}

#[test]
fn every_documented_input_change_and_output_replacement_reports_the_exact_reason() {
    let fixture = Fixture::new(true);

    // Manuscript
    fs::write(&fixture.book, "# Synthetic Book\n\nChanged prose.\n").unwrap();
    for output in [&fixture.epub, &fixture.profile_pdf, &fixture.azw3] {
        assert_eq!(
            reasons(&fixture.output(output).status),
            vec![PublicationOutputStaleReason::ManuscriptChanged]
        );
    }
    assert_eq!(
        fixture.output(&fixture.legacy_pdf).status,
        PublicationOutputStatus::Unknown
    );
    fs::write(&fixture.book, MANUSCRIPT).unwrap();

    // Metadata (rights change keeps the generated filename/output path stable)
    fs::write(
        fixture.folder.join("metadata.yaml"),
        METADATA.replace("© 2026 Synthetic Author", "Reserved Rights"),
    )
    .unwrap();
    for output in [&fixture.epub, &fixture.profile_pdf, &fixture.azw3] {
        assert_eq!(
            reasons(&fixture.output(output).status),
            vec![PublicationOutputStaleReason::MetadataChanged]
        );
    }
    fs::write(fixture.folder.join("metadata.yaml"), METADATA).unwrap();

    // Cover file with embedding on
    let original_cover = fs::read(fixture.folder.join("cover.jpg")).unwrap();
    fs::write(fixture.folder.join("cover.jpg"), b"changed cover bytes").unwrap();
    for output in [&fixture.epub, &fixture.profile_pdf, &fixture.azw3] {
        assert_eq!(
            reasons(&fixture.output(output).status),
            vec![PublicationOutputStaleReason::CoverChanged]
        );
    }
    fs::write(fixture.folder.join("cover.jpg"), &original_cover).unwrap();

    // Content images file and manifest
    let original_map = fs::read(fixture.folder.join("images/map.png")).unwrap();
    fs::write(fixture.folder.join("images/map.png"), b"changed map bytes").unwrap();
    for output in [&fixture.epub, &fixture.profile_pdf, &fixture.azw3] {
        assert_eq!(
            reasons(&fixture.output(output).status),
            vec![PublicationOutputStaleReason::ContentImagesChanged]
        );
    }
    fs::write(fixture.folder.join("images/map.png"), &original_map).unwrap();
    let original_manifest = fs::read(fixture.folder.join("content-images.yaml")).unwrap();
    fs::write(
        fixture.folder.join("content-images.yaml"),
        "version: 1\nimages:\n  images/map.png:\n    description: Renamed Map\n",
    )
    .unwrap();
    for output in [&fixture.epub, &fixture.profile_pdf, &fixture.azw3] {
        assert_eq!(
            reasons(&fixture.output(output).status),
            vec![PublicationOutputStaleReason::ContentImagesChanged]
        );
    }
    fs::write(
        fixture.folder.join("content-images.yaml"),
        &original_manifest,
    )
    .unwrap();

    // Effective replacement rules
    let original_config = fs::read(fixture.folder.join("config.json")).unwrap();
    fs::write(
        fixture.folder.join("config.json"),
        "{\"replace-pairs\": [{\"source\": \"old\", \"target\": \"changed\"}]}\n",
    )
    .unwrap();
    for output in [&fixture.epub, &fixture.profile_pdf, &fixture.azw3] {
        assert_eq!(
            reasons(&fixture.output(output).status),
            vec![PublicationOutputStaleReason::BookConfigChanged]
        );
    }
    fs::write(fixture.folder.join("config.json"), &original_config).unwrap();

    // Copyright
    let original_copyright = fs::read(fixture.folder.join("copyright.txt")).unwrap();
    fs::write(fixture.folder.join("copyright.txt"), "Changed copyright.\n").unwrap();
    for output in [&fixture.epub, &fixture.profile_pdf, &fixture.azw3] {
        assert_eq!(
            reasons(&fixture.output(output).status),
            vec![PublicationOutputStaleReason::CopyrightChanged]
        );
    }
    fs::write(fixture.folder.join("copyright.txt"), &original_copyright).unwrap();

    // PDF profile only stales the PDF artifact
    let profile_path =
        file::get_pdf_profile_file(&fixture.book, PdfPageProfile::Draft2Digital, "profile.json")
            .unwrap();
    let original_profile = fs::read(&profile_path).unwrap();
    let mut document =
        file::read_pdf_profile_document(&fixture.book, PdfPageProfile::Draft2Digital)
            .unwrap()
            .unwrap();
    document.render.font_size = if document.render.font_size == "11pt" {
        "12pt".to_string()
    } else {
        "11pt".to_string()
    };
    file::save_pdf_profile_document(&fixture.book, PdfPageProfile::Draft2Digital, &document)
        .unwrap();
    assert_fresh(&fixture.output(&fixture.epub).status);
    assert_fresh(&fixture.output(&fixture.azw3).status);
    assert_eq!(
        reasons(&fixture.output(&fixture.profile_pdf).status),
        vec![PublicationOutputStaleReason::PdfProfileChanged]
    );
    assert_eq!(
        fixture.output(&fixture.legacy_pdf).status,
        PublicationOutputStatus::Unknown
    );
    fs::write(&profile_path, original_profile).unwrap();

    // Replacing one output file stales only that artifact
    let original_epub = fs::read(&fixture.epub).unwrap();
    fs::write(&fixture.epub, b"manually replaced bytes").unwrap();
    assert_eq!(
        reasons(&fixture.output(&fixture.epub).status),
        vec![PublicationOutputStaleReason::OutputChanged]
    );
    assert_fresh(&fixture.output(&fixture.profile_pdf).status);
    assert_fresh(&fixture.output(&fixture.azw3).status);
    fs::write(&fixture.epub, &original_epub).unwrap();
    assert_fresh(&fixture.output(&fixture.epub).status);
}

#[test]
fn missing_corrupt_and_unsupported_stamps_are_unknown() {
    let fixture = Fixture::new(true);

    // Missing stamp on AZW3
    let azw3_stamp = fixture.sidecar(&fixture.azw3);
    let azw3_stamp_bytes = fs::read(&azw3_stamp).unwrap();
    fs::remove_file(&azw3_stamp).unwrap();
    assert_eq!(
        fixture.output(&fixture.azw3).status,
        PublicationOutputStatus::Unknown
    );
    fs::write(&azw3_stamp, azw3_stamp_bytes).unwrap();
    assert_fresh(&fixture.output(&fixture.azw3).status);

    // Corrupt stamp JSON on EPUB
    let epub_stamp = fixture.sidecar(&fixture.epub);
    let epub_stamp_bytes = fs::read(&epub_stamp).unwrap();
    fs::write(&epub_stamp, b"{ not json").unwrap();
    assert_eq!(
        fixture.output(&fixture.epub).status,
        PublicationOutputStatus::Unknown
    );
    assert_fresh(&fixture.output(&fixture.profile_pdf).status);
    fs::write(&epub_stamp, epub_stamp_bytes).unwrap();
    assert_fresh(&fixture.output(&fixture.epub).status);

    // Unsupported schema on profile PDF
    let pdf_stamp = fixture.sidecar(&fixture.profile_pdf);
    let mut raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&pdf_stamp).unwrap()).unwrap();
    raw["schema"] = serde_json::json!(999);
    fs::write(&pdf_stamp, serde_json::to_string_pretty(&raw).unwrap()).unwrap();
    assert_eq!(
        fixture.output(&fixture.profile_pdf).status,
        PublicationOutputStatus::Unknown
    );
    assert_fresh(&fixture.output(&fixture.epub).status);
    assert_eq!(
        fixture.output(&fixture.legacy_pdf).status,
        PublicationOutputStatus::Unknown
    );
}

#[test]
fn cover_edits_are_ignored_with_embedding_off_and_toggling_embedding_reports_change() {
    let fixture = Fixture::new(false);
    let off = PublicationOptions {
        embed_cover: false,
        ..options(false)
    };
    let outputs = fixture.outputs(off);
    let epub = outputs
        .iter()
        .find(|link| link.path == fixture.epub.to_string_lossy())
        .unwrap();
    let built_at = match &epub.status {
        PublicationOutputStatus::Fresh { built_at } => built_at.clone(),
        other => panic!("expected fresh, got {other:?}"),
    };

    fs::write(fixture.folder.join("cover.jpg"), b"edited cover while off").unwrap();
    let still_fresh = fixture.outputs(off);
    assert_eq!(
        still_fresh
            .iter()
            .find(|link| link.path == fixture.epub.to_string_lossy())
            .unwrap()
            .status,
        PublicationOutputStatus::Fresh {
            built_at: built_at.clone()
        }
    );

    let toggled = fixture.outputs(options(true));
    assert_eq!(
        toggled
            .iter()
            .find(|link| link.path == fixture.epub.to_string_lossy())
            .unwrap()
            .status,
        PublicationOutputStatus::Outdated {
            built_at,
            reasons: vec![PublicationOutputStaleReason::CoverEmbeddingChanged],
        }
    );
}
