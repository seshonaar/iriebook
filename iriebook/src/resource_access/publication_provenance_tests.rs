use super::*;
use crate::utilities::types::PdfPageProfile;
use tempfile::TempDir;

fn options() -> PublicationOptions {
    PublicationOptions {
        embed_cover: true,
        epub: true,
        pdf: true,
        azw3: true,
        pdf_profile: PdfPageProfile::Draft2Digital,
    }
}

struct Fixture {
    _temp: TempDir,
    book_path: PathBuf,
    epub_path: PathBuf,
    pdf_path: PathBuf,
}

fn fixture(options: PublicationOptions) -> Fixture {
    let temp = TempDir::new().unwrap();
    let book_dir = temp.path().join("book");
    fs::create_dir_all(book_dir.join("images")).unwrap();
    fs::create_dir_all(book_dir.join("yard")).unwrap();
    fs::create_dir_all(book_dir.join("profiles/pdf/draft_2_digital")).unwrap();
    let book_path = book_dir.join("book.md");
    fs::write(&book_path, "# Chapter\n\nOriginal manuscript.\n").unwrap();
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: Test Book\nauthor: Test Author\nlanguage: en\ncover_image: cover.jpg\n---\n",
    )
    .unwrap();
    fs::write(book_dir.join("cover.jpg"), b"original cover").unwrap();
    fs::write(book_dir.join("copyright.txt"), b"Copyright text\n").unwrap();
    fs::write(
        book_dir.join("content-images.yaml"),
        "images/map.png:\n  description: Map\n",
    )
    .unwrap();
    fs::write(book_dir.join("images/map.png"), b"original image bytes").unwrap();
    fs::write(
        book_dir.join("config.json"),
        r#"{"replace-pairs": [{"source": "old", "target": "new"}]}"#,
    )
    .unwrap();
    let _ = file::load_pdf_profile_document(&book_path, options.pdf_profile).unwrap();
    let epub_path = book_dir.join("yard/test-book.epub");
    let pdf_path = book_dir.join("yard/draft_2_digital/test-book.pdf");
    fs::write(&epub_path, b"original epub bytes").unwrap();
    fs::create_dir_all(pdf_path.parent().unwrap()).unwrap();
    fs::write(&pdf_path, b"original pdf bytes").unwrap();
    Fixture {
        _temp: temp,
        book_path,
        epub_path,
        pdf_path,
    }
}

fn reasons(status: PublicationOutputStatus) -> Vec<PublicationOutputStaleReason> {
    match status {
        PublicationOutputStatus::Outdated { reasons, .. } => reasons,
        other => panic!("expected outdated, got {other:?}"),
    }
}

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = fs::File::create(path).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    let options = zip::write::FileOptions::<()>::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        archive.start_file(*name, options).unwrap();
        std::io::Write::write_all(&mut archive, bytes).unwrap();
    }
    archive.finish().unwrap();
}

#[test]
fn written_stamp_is_fresh_and_catches_output_replacement() {
    let fx = fixture(options());
    let inputs = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    write_publication_output_stamp(&fx.epub_path, &inputs).unwrap();

    assert!(matches!(
        publication_output_status(&inputs, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Fresh { .. }
    ));

    fs::write(&fx.epub_path, b"manually replaced bytes").unwrap();
    assert_eq!(
        reasons(publication_output_status(
            &inputs,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::OutputChanged]
    );
}

#[test]
fn manuscript_metadata_cover_content_images_config_and_copyright_changes_are_reported() {
    let fx = fixture(options());
    let inputs = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    write_publication_output_stamp(&fx.epub_path, &inputs).unwrap();
    let book_dir = fx.book_path.parent().unwrap();

    fs::write(&fx.book_path, "# Chapter\n\nChanged manuscript.\n").unwrap();
    let changed = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    assert_eq!(
        reasons(publication_output_status(
            &changed,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::ManuscriptChanged]
    );
    fs::write(&fx.book_path, "# Chapter\n\nOriginal manuscript.\n").unwrap();

    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: Renamed Book\nauthor: Test Author\nlanguage: en\ncover_image: cover.jpg\n---\n",
    )
    .unwrap();
    let changed = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    assert_eq!(
        reasons(publication_output_status(
            &changed,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::MetadataChanged]
    );
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: Test Book\nauthor: Test Author\nlanguage: en\ncover_image: cover.jpg\n---\n",
    )
    .unwrap();

    fs::write(book_dir.join("cover.jpg"), b"changed cover").unwrap();
    let changed = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    assert_eq!(
        reasons(publication_output_status(
            &changed,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::CoverChanged]
    );
    fs::write(book_dir.join("cover.jpg"), b"original cover").unwrap();

    fs::write(book_dir.join("images/map.png"), b"changed image").unwrap();
    let changed = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    assert_eq!(
        reasons(publication_output_status(
            &changed,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::ContentImagesChanged]
    );
    fs::write(book_dir.join("images/map.png"), b"original image bytes").unwrap();

    fs::write(
        book_dir.join("config.json"),
        r#"{"replace-pairs": [{"source": "old", "target": "changed"}]}"#,
    )
    .unwrap();
    let changed = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    assert_eq!(
        reasons(publication_output_status(
            &changed,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::BookConfigChanged]
    );
    fs::write(
        book_dir.join("config.json"),
        r#"{"replace-pairs": [{"source": "old", "target": "new"}]}"#,
    )
    .unwrap();

    fs::write(book_dir.join("copyright.txt"), b"Changed copyright\n").unwrap();
    let changed = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    assert_eq!(
        reasons(publication_output_status(
            &changed,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::CopyrightChanged]
    );
}

#[test]
fn pdf_profile_changes_stale_pdf_but_not_epub() {
    let fx = fixture(options());
    let inputs = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    write_publication_output_stamp(&fx.epub_path, &inputs).unwrap();
    write_publication_output_stamp(&fx.pdf_path, &inputs).unwrap();

    let mut document =
        file::read_pdf_profile_document(&fx.book_path, PdfPageProfile::Draft2Digital)
            .unwrap()
            .unwrap();
    document.render.font_size = "14pt".to_string();
    file::save_pdf_profile_document(&fx.book_path, PdfPageProfile::Draft2Digital, &document)
        .unwrap();

    let changed = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    assert!(matches!(
        publication_output_status(&changed, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Fresh { .. }
    ));
    assert_eq!(
        reasons(publication_output_status(
            &changed,
            PublicationOutputKind::Pdf,
            &fx.pdf_path
        )),
        vec![PublicationOutputStaleReason::PdfProfileChanged]
    );
}

#[test]
fn cover_edits_are_ignored_when_embedding_is_off_and_option_change_stales() {
    let mut off = options();
    off.embed_cover = false;
    let fx = fixture(off);
    let inputs = capture_current_publication_inputs(&fx.book_path, off).unwrap();
    write_publication_output_stamp(&fx.epub_path, &inputs).unwrap();

    fs::write(
        fx.book_path.parent().unwrap().join("cover.jpg"),
        b"changed cover",
    )
    .unwrap();
    let current = capture_current_publication_inputs(&fx.book_path, off).unwrap();
    assert!(matches!(
        publication_output_status(&current, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Fresh { .. }
    ));

    let current = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    assert_eq!(
        reasons(publication_output_status(
            &current,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::CoverEmbeddingChanged]
    );
}

#[test]
fn missing_corrupt_and_unsupported_stamps_are_unknown() {
    let fx = fixture(options());
    let inputs = capture_current_publication_inputs(&fx.book_path, options()).unwrap();

    assert_eq!(
        publication_output_status(&inputs, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Unknown
    );

    fs::write(stamp_path_for(&fx.epub_path), b"not json").unwrap();
    assert_eq!(
        publication_output_status(&inputs, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Unknown
    );

    write_publication_output_stamp(&fx.epub_path, &inputs).unwrap();
    let stamp_path = stamp_path_for(&fx.epub_path);
    let mut stamp: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&stamp_path).unwrap()).unwrap();
    stamp["schema"] = serde_json::json!(999);
    fs::write(&stamp_path, serde_json::to_vec(&stamp).unwrap()).unwrap();

    assert_eq!(
        publication_output_status(&inputs, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Unknown
    );
}

#[test]
fn calibre_viewer_bookmarks_do_not_mark_generated_epub_outdated() {
    let fx = fixture(options());
    let entries = [
        ("mimetype", b"application/epub+zip".as_slice()),
        (
            "EPUB/content.opf",
            b"<package>original</package>".as_slice(),
        ),
    ];
    write_zip(&fx.epub_path, &entries);
    let inputs = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    write_publication_output_stamp(&fx.epub_path, &inputs).unwrap();
    assert!(matches!(
        publication_output_status(&inputs, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Fresh { .. }
    ));

    write_zip(
        &fx.epub_path,
        &[
            (
                "EPUB/content.opf",
                b"<package>original</package>".as_slice(),
            ),
            (
                "META-INF/calibre_bookmarks.txt",
                b"encoding=json+base64:\nW10=\n".as_slice(),
            ),
            ("mimetype", b"application/epub+zip".as_slice()),
        ],
    );
    assert!(matches!(
        publication_output_status(&inputs, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Fresh { .. }
    ));

    write_zip(
        &fx.epub_path,
        &[
            ("mimetype", b"application/epub+zip".as_slice()),
            ("EPUB/content.opf", b"<package>changed</package>".as_slice()),
            (
                "META-INF/calibre_bookmarks.txt",
                b"encoding=json+base64:\nW10=\n".as_slice(),
            ),
        ],
    );
    assert_eq!(
        reasons(publication_output_status(
            &inputs,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::OutputChanged]
    );
}

#[test]
fn legacy_stamp_without_epub_payload_still_compares_raw_file_bytes() {
    let fx = fixture(options());
    write_zip(
        &fx.epub_path,
        &[
            ("mimetype", b"application/epub+zip".as_slice()),
            (
                "EPUB/content.opf",
                b"<package>original</package>".as_slice(),
            ),
        ],
    );
    let inputs = capture_current_publication_inputs(&fx.book_path, options()).unwrap();
    write_publication_output_stamp(&fx.epub_path, &inputs).unwrap();
    let stamp_path = stamp_path_for(&fx.epub_path);
    let mut raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&stamp_path).unwrap()).unwrap();
    raw["output"]
        .as_object_mut()
        .unwrap()
        .remove("epub_payload");
    fs::write(&stamp_path, serde_json::to_vec(&raw).unwrap()).unwrap();

    assert!(matches!(
        publication_output_status(&inputs, PublicationOutputKind::Epub, &fx.epub_path),
        PublicationOutputStatus::Fresh { .. }
    ));

    write_zip(
        &fx.epub_path,
        &[
            ("mimetype", b"application/epub+zip".as_slice()),
            (
                "EPUB/content.opf",
                b"<package>original</package>".as_slice(),
            ),
            (
                "META-INF/calibre_bookmarks.txt",
                b"encoding=json+base64:\nW10=\n".as_slice(),
            ),
        ],
    );
    assert_eq!(
        reasons(publication_output_status(
            &inputs,
            PublicationOutputKind::Epub,
            &fx.epub_path
        )),
        vec![PublicationOutputStaleReason::OutputChanged]
    );
}
