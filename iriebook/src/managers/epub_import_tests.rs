use super::EpubImportManager;
use crate::resource_access::epub_package::{
    EpubCover, EpubEncryptionEntry, EpubPackage, EpubPackageReader, EpubSpineItem, EpubTocEntry,
    EpubTocSource,
};
use crate::resource_access::file;
use crate::resource_access::traits::EpubConversionAccess;
use crate::utilities::error::IrieBookError;
use anyhow::Result;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde_json::json;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

struct FakeReader {
    package: EpubPackage,
}

impl EpubPackageReader for FakeReader {
    fn read(&self, _path: &Path) -> Result<EpubPackage> {
        Ok(self.package.clone())
    }
}

struct FakeConversion {
    create_body_image: bool,
    valid_cover: bool,
}

impl EpubConversionAccess for FakeConversion {
    fn extract_epub_ast(&self, _epub: &Path, media_dir: &Path) -> Result<String, IrieBookError> {
        let images = media_dir.join("images");
        fs::create_dir_all(&images).unwrap();
        if self.valid_cover {
            write_png(&images.join("cover.png")).unwrap();
        } else {
            fs::write(images.join("cover.png"), b"not an image").unwrap();
        }
        if self.create_body_image {
            write_png(&images.join("pic.png")).unwrap();
        }

        let cover = images.join("cover.png");
        let pic = images.join("pic.png");
        Ok(json!({
            "pandoc-api-version": [1, 23, 1, 2],
            "meta": {},
            "blocks": [
                image(cover.to_str().unwrap()),
                span("ch001.xhtml"),
                {"t": "Div", "c": [["", ["section"], []], [
                    {"t": "Header", "c": [1, ["", [], []], [{"t": "Str", "c": "Chapter"}] ]},
                    {"t": "Para", "c": [{"t": "Str", "c": "Body"}]},
                    image(pic.to_str().unwrap())
                ]]}
            ]
        })
        .to_string())
    }

    fn render_markdown_ast(
        &self,
        _ast_path: &Path,
        output: &Path,
    ) -> Result<String, IrieBookError> {
        fs::write(output, "# Rendered\n").unwrap();
        Ok("rendered".into())
    }
}

struct LinkedImageConversion;

impl EpubConversionAccess for LinkedImageConversion {
    fn extract_epub_ast(&self, _epub: &Path, media_dir: &Path) -> Result<String, IrieBookError> {
        let target = media_dir.join("OEBPS/banner.png");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        write_png(&target).unwrap();

        Ok(json!({
            "pandoc-api-version": [1, 23, 1, 2],
            "meta": {},
            "blocks": [
                span("ch001.xhtml"),
                {
                    "t": "Plain",
                    "c": [{
                        "t": "Link",
                        "c": [
                            ["", [], []],
                            [{"t": "Image", "c": [["", ["class_s6"], []], [], [target.to_str().unwrap(), ""]]}],
                            ["https://example.com", ""]
                        ]
                    }]
                }
            ]
        })
        .to_string())
    }

    fn render_markdown_ast(
        &self,
        _ast_path: &Path,
        output: &Path,
    ) -> Result<String, IrieBookError> {
        fs::write(output, "# Rendered\n").unwrap();
        Ok("rendered".into())
    }
}

struct UnsafeImageConversion;

impl EpubConversionAccess for UnsafeImageConversion {
    fn extract_epub_ast(&self, _epub: &Path, _media_dir: &Path) -> Result<String, IrieBookError> {
        Ok(json!({
            "pandoc-api-version": [1, 23, 1, 2],
            "meta": {},
            "blocks": [span("ch001.xhtml")]
        })
        .to_string())
    }

    fn render_markdown_ast(
        &self,
        _ast_path: &Path,
        output: &Path,
    ) -> Result<String, IrieBookError> {
        fs::write(output, "![banner](/tmp/outside.jpg)\n").unwrap();
        Ok("rendered".into())
    }
}

struct PlaceholderConversion;

impl EpubConversionAccess for PlaceholderConversion {
    fn extract_epub_ast(&self, _epub: &Path, _media_dir: &Path) -> Result<String, IrieBookError> {
        Ok(json!({
            "pandoc-api-version": [1, 23, 1, 2],
            "meta": {},
            "blocks": [{
                "t": "Para",
                "c": [{
                    "t": "Span",
                    "c": [
                        ["", ["image", "placeholder"], [["original-image-src", "text/images/missing.png"]]],
                        [{"t": "Str", "c": "missing"}]
                    ]
                }]
            }]
        })
        .to_string())
    }

    fn render_markdown_ast(
        &self,
        _ast_path: &Path,
        _output: &Path,
    ) -> Result<String, IrieBookError> {
        panic!("render must not be reached for a missing image placeholder")
    }
}

fn image(target: &str) -> serde_json::Value {
    json!({"t": "Para", "c": [{"t": "Image", "c": [["", [], []], [], [target, ""]]}]})
}

fn span(id: &str) -> serde_json::Value {
    json!({"t": "Para", "c": [{"t": "Span", "c": [[id, [], []], []]}]})
}

fn write_png(path: &Path) -> Result<()> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 255])))
        .write_to(&mut bytes, ImageFormat::Png)?;
    fs::write(path, bytes.into_inner())?;
    Ok(())
}

fn cover_bytes() -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 255])))
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

fn package(encryption: Vec<EpubEncryptionEntry>) -> EpubPackage {
    EpubPackage {
        version: Some("3.0".into()),
        metadata: crate::resource_access::epub_package::EpubMetadataFacts {
            titles: vec!["Fixture Book".into()],
            creators: vec!["Fixture Author".into()],
            languages: vec!["en-US".into()],
            ..Default::default()
        },
        spine: vec![EpubSpineItem {
            idref: "ch001".into(),
            path: "EPUB/text/ch001.xhtml".into(),
            media_type: Some("application/xhtml+xml".into()),
            linear: true,
            properties: Vec::new(),
        }],
        toc: vec![EpubTocEntry {
            title: "Chapter One".into(),
            path: "EPUB/text/ch001.xhtml".into(),
            fragment: None,
            level: 1,
            source: EpubTocSource::Nav,
        }],
        cover: Some(EpubCover {
            path: "EPUB/images/cover.png".into(),
            media_type: Some("image/png".into()),
            bytes: cover_bytes(),
        }),
        encryption,
        stylesheets: Vec::new(),
        content_documents: Vec::new(),
        nav_path: None,
    }
}

fn manager(package: EpubPackage, conversion: FakeConversion) -> EpubImportManager {
    EpubImportManager::new(Arc::new(FakeReader { package }), Arc::new(conversion))
}

fn fixture() -> (TempDir, PathBuf, PathBuf) {
    let temp = TempDir::new().unwrap();
    let library = temp.path().join("library");
    fs::create_dir_all(&library).unwrap();
    let source = temp.path().join("book.epub");
    fs::write(&source, b"fake epub").unwrap();
    (temp, library, source)
}

fn hidden_staging_entries(library: &Path) -> Vec<String> {
    fs::read_dir(library)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name.starts_with(".iriebook-import-"))
        .collect()
}

#[test]
fn imports_a_normal_source_book() {
    let (_temp, library, source) = fixture();
    let result = manager(
        package(Vec::new()),
        FakeConversion {
            create_body_image: true,
            valid_cover: true,
        },
    )
    .import(&source, &library)
    .unwrap();

    assert_eq!(result.chapter_count, 1);
    assert_eq!(result.image_count, 1);
    assert_eq!(result.book_path, library.join("book/book.md"));
    assert_eq!(
        fs::read_to_string(&result.book_path).unwrap(),
        "# Rendered\n"
    );
    assert!(library.join("book/cover.jpg").is_file());
    assert!(library.join("book/images/pic.png").is_file());
    assert!(library.join("book/irie").is_dir());
    assert!(!library.join("book/book.epub").exists());
    assert!(hidden_staging_entries(&library).is_empty());

    let metadata = file::load_metadata(&result.book_path).unwrap().unwrap();
    assert_eq!(metadata.title, "Fixture Book");
    assert_eq!(metadata.author, "Fixture Author");
    assert_eq!(metadata.language.as_deref(), Some("en-US"));
    assert_eq!(metadata.cover_image.as_deref(), Some("cover.jpg"));
}

#[test]
fn linked_body_images_are_copied_into_the_book() {
    let (_temp, library, source) = fixture();
    let manager = EpubImportManager::new(
        Arc::new(FakeReader {
            package: package(Vec::new()),
        }),
        Arc::new(LinkedImageConversion),
    );

    let result = manager.import(&source, &library).unwrap();

    assert_eq!(result.image_count, 1);
    assert!(library.join("book/images/OEBPS/banner.png").is_file());
    assert!(hidden_staging_entries(&library).is_empty());
}

#[test]
fn unsafe_rendered_image_targets_abort_import() {
    let (_temp, library, source) = fixture();
    let manager = EpubImportManager::new(
        Arc::new(FakeReader {
            package: package(Vec::new()),
        }),
        Arc::new(UnsafeImageConversion),
    );

    let error = manager.import(&source, &library).unwrap_err();

    assert!(matches!(
        error,
        super::EpubImportError::InvalidSource { .. }
    ));
    assert!(error.to_string().contains("invalid image references"));
    assert!(!library.join("book").exists());
    assert!(hidden_staging_entries(&library).is_empty());
}

#[test]
fn duplicate_folder_is_refused_without_touching_existing_files() {
    let (_temp, library, source) = fixture();
    let existing = library.join("book");
    fs::create_dir_all(existing.join("translations")).unwrap();
    fs::write(existing.join("translations/keep.txt"), "keep").unwrap();
    fs::write(existing.join("book.md"), "old manuscript").unwrap();

    let error = manager(
        package(Vec::new()),
        FakeConversion {
            create_body_image: true,
            valid_cover: true,
        },
    )
    .import(&source, &library)
    .unwrap_err();

    assert!(error.to_string().contains("already exists"));
    assert_eq!(
        fs::read_to_string(existing.join("translations/keep.txt")).unwrap(),
        "keep"
    );
    assert_eq!(
        fs::read_to_string(existing.join("book.md")).unwrap(),
        "old manuscript"
    );
    assert!(hidden_staging_entries(&library).is_empty());
}

#[test]
fn encrypted_content_is_rejected_before_staging() {
    let (_temp, library, source) = fixture();
    let error = manager(
        package(vec![EpubEncryptionEntry {
            algorithm: Some("http://www.idpf.org/2008/embedding".into()),
            path: "EPUB/text/ch001.xhtml".into(),
        }]),
        FakeConversion {
            create_body_image: true,
            valid_cover: true,
        },
    )
    .import(&source, &library)
    .unwrap_err();

    assert!(error.to_string().contains("Encrypted EPUB content"));
    assert!(!library.join("book").exists());
    assert!(hidden_staging_entries(&library).is_empty());
}

#[test]
fn missing_body_image_fails_and_cleans_staging() {
    let (_temp, library, source) = fixture();
    let error = manager(
        package(Vec::new()),
        FakeConversion {
            create_body_image: false,
            valid_cover: true,
        },
    )
    .import(&source, &library)
    .unwrap_err();

    assert!(error.to_string().contains("missing"));
    assert!(!library.join("book").exists());
    assert!(hidden_staging_entries(&library).is_empty());
}

#[test]
fn pandoc_missing_image_placeholder_is_a_missing_image_error() {
    let (_temp, library, source) = fixture();
    let manager = EpubImportManager::new(
        Arc::new(FakeReader {
            package: package(Vec::new()),
        }),
        Arc::new(PlaceholderConversion),
    );

    let error = manager.import(&source, &library).unwrap_err();

    assert!(matches!(error, super::EpubImportError::MissingImage { .. }));
    assert!(!library.join("book").exists());
    assert!(hidden_staging_entries(&library).is_empty());
}

#[test]
fn cover_conversion_failure_is_a_warning_and_clears_metadata() {
    let (_temp, library, source) = fixture();
    let mut package = package(Vec::new());
    package.cover.as_mut().unwrap().bytes = b"not an image".to_vec();
    let result = manager(
        package,
        FakeConversion {
            create_body_image: true,
            valid_cover: true,
        },
    )
    .import(&source, &library)
    .unwrap();

    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("Cover skipped"))
    );
    assert!(!library.join("book/cover.jpg").exists());
    let metadata = file::load_metadata(&result.book_path).unwrap().unwrap();
    assert_eq!(metadata.cover_image, None);
}

#[test]
fn font_encryption_is_allowed_with_a_warning() {
    let (_temp, library, source) = fixture();
    let result = manager(
        package(vec![EpubEncryptionEntry {
            algorithm: Some("http://www.idpf.org/2008/embedding".into()),
            path: "EPUB/fonts/book.otf".into(),
        }]),
        FakeConversion {
            create_body_image: true,
            valid_cover: true,
        },
    )
    .import(&source, &library)
    .unwrap();

    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("Encrypted font"))
    );
    assert!(result.book_path.exists());
}
