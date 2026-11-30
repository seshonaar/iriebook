use super::{AddBookErrorCode, add_book_with_rescan};
use crate::ui_state::BookInfo;
use anyhow::Result;
use iriebook::managers::epub_import::EpubImportManager;
use iriebook::resource_access::epub_package::{
    EpubPackage, EpubPackageReader, EpubSpineItem, EpubTocEntry, EpubTocSource,
};
use iriebook::resource_access::traits::EpubConversionAccess;
use iriebook::utilities::error::IrieBookError;
use serde_json::json;
use std::fs;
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

struct FakeConversion;

impl EpubConversionAccess for FakeConversion {
    fn extract_epub_ast(&self, _epub: &Path, media_dir: &Path) -> Result<String, IrieBookError> {
        let image_dir = media_dir.join("images");
        fs::create_dir_all(&image_dir).unwrap();
        fs::write(image_dir.join("pic.png"), b"pic").unwrap();
        let target = image_dir.join("pic.png");
        Ok(json!({
            "pandoc-api-version": [1, 23, 1, 2],
            "meta": {},
            "blocks": [
                {"t": "Para", "c": [{"t": "Span", "c": [["ch001.xhtml", [], []], []]}]},
                {"t": "Div", "c": [["", ["section"], []], [
                    {"t": "Header", "c": [1, ["", [], []], [{"t": "Str", "c": "Chapter"}]]},
                    {"t": "Para", "c": [{"t": "Image", "c": [["", [], []], [], [target.to_str().unwrap(), ""]]}]}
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
        fs::write(output, "# Imported\n").unwrap();
        Ok("rendered".into())
    }
}

fn package() -> EpubPackage {
    EpubPackage {
        version: Some("3.0".into()),
        metadata: iriebook::resource_access::epub_package::EpubMetadataFacts {
            titles: vec!["Fixture".into()],
            creators: vec!["Author".into()],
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
        cover: None,
        encryption: Vec::new(),
        stylesheets: Vec::new(),
        content_documents: Vec::new(),
        nav_path: None,
    }
}

fn fake_manager() -> EpubImportManager {
    EpubImportManager::new(
        Arc::new(FakeReader { package: package() }),
        Arc::new(FakeConversion),
    )
}

fn fixture() -> (TempDir, PathBuf, PathBuf) {
    let temp = TempDir::new().unwrap();
    let workspace = temp.path().join("library");
    fs::create_dir_all(&workspace).unwrap();
    let source = temp.path().join("book.epub");
    fs::write(&source, b"fake").unwrap();
    (temp, workspace, source)
}

#[test]
fn add_book_routes_epub_and_returns_import_summary() {
    let (_temp, workspace, source) = fixture();
    let result = add_book_with_rescan(&workspace, &source, &fake_manager()).unwrap();

    assert!(!result.is_duplicate);
    assert_eq!(result.book_path, workspace.join("book/book.md"));
    assert_eq!(
        fs::read_to_string(&result.book_path).unwrap(),
        "# Imported\n"
    );
    assert!(
        result
            .books
            .iter()
            .any(|book: &BookInfo| { book.path.as_path() == result.book_path })
    );
    let summary = result.import_summary.expect("EPUB summary");
    assert_eq!(summary.chapter_count, 1);
    assert_eq!(summary.image_count, 1);
    assert!(summary.warnings.is_empty());
}

#[test]
fn invalid_epub_maps_to_typed_error_without_creating_a_book() {
    let (_temp, workspace, source) = fixture();
    let error =
        add_book_with_rescan(&workspace, &source, &EpubImportManager::default()).unwrap_err();

    assert_eq!(error.code, AddBookErrorCode::InvalidEpub);
    assert!(!workspace.join("book").exists());
}

#[test]
fn duplicate_epub_maps_to_typed_error_and_preserves_existing_book() {
    let (_temp, workspace, source) = fixture();
    let existing = workspace.join("book");
    fs::create_dir_all(&existing).unwrap();
    fs::write(existing.join("keep.txt"), "keep").unwrap();

    let error = add_book_with_rescan(&workspace, &source, &fake_manager()).unwrap_err();

    assert_eq!(error.code, AddBookErrorCode::Duplicate);
    assert_eq!(
        fs::read_to_string(existing.join("keep.txt")).unwrap(),
        "keep"
    );
}
