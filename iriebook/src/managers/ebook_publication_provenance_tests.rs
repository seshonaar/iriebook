use super::*;
use crate::engines::analysis::word_analyzer::WordAnalyzer;
use crate::engines::text_processing::markdown_transform::MarkdownTransformer;
use crate::engines::text_processing::quote_fixer::QuoteFixer;
use crate::engines::text_processing::whitespace_trimmer::WhitespaceTrimmer;
use crate::engines::text_processing::word_replacement::WordReplacer;
use crate::engines::validation::validator::Validator;
use crate::resource_access::config::PdfConfig;
use crate::resource_access::git::GitClient;
use crate::resource_access::publication_context::for_book;
use crate::resource_access::publication_provenance::{
    capture_current_publication_inputs, publication_output_status,
};
use crate::resource_access::series_catalog::WorkspaceSeriesCandidateProvider;
use crate::utilities::error::IrieBookError;
use crate::utilities::publication_provenance::{
    PublicationOutputKind, PublicationOutputStaleReason, PublicationOutputStatus,
};
use crate::utilities::types::{PdfPageProfile, PublicationOptions};
use std::fs;
use tempfile::TempDir;

struct FakePandoc;

impl PandocAccess for FakePandoc {
    fn convert_to_epub(
        &self,
        _original_input: &Path,
        _fixed_md: &Path,
        output_epub: &Path,
        _custom_metadata_path: Option<&Path>,
        _embed_cover: bool,
    ) -> std::result::Result<String, IrieBookError> {
        if let Some(parent) = output_epub.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(output_epub, b"FAKE_EPUB")
            .map_err(|error| IrieBookError::Validation(error.to_string()))?;
        Ok("fake epub".to_string())
    }

    fn convert_to_pdf(
        &self,
        _original_input: &Path,
        _fixed_md: &Path,
        output_pdf: &Path,
        _metadata_path: &Path,
        _pdf_config: &PdfConfig,
        _embed_cover: bool,
    ) -> std::result::Result<String, IrieBookError> {
        if let Some(parent) = output_pdf.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(output_pdf, b"FAKE_PDF")
            .map_err(|error| IrieBookError::Validation(error.to_string()))?;
        Ok("fake pdf".to_string())
    }
}

struct FakeCalibre;

impl CalibreAccess for FakeCalibre {
    fn convert_to_kindle(
        &self,
        _input_md: &Path,
        input_epub: &Path,
    ) -> std::result::Result<String, IrieBookError> {
        let output = input_epub.with_extension("azw3");
        fs::write(output, b"FAKE_AZW3")
            .map_err(|error| IrieBookError::Validation(error.to_string()))?;
        Ok("fake azw3".to_string())
    }

    fn stamp_metadata(
        &self,
        _file_path: &Path,
        _series: &str,
        _index: u32,
    ) -> std::result::Result<String, IrieBookError> {
        Ok("stamped".to_string())
    }

    fn view_ebook(&self, _epub_path: &Path) -> std::result::Result<String, IrieBookError> {
        Ok("viewed".to_string())
    }
}

struct FakeArchive;

impl ArchiveAccess for FakeArchive {
    fn create_book_archive(
        &self,
        _input_epub: &Path,
        _input_pdf: Option<&Path>,
    ) -> std::result::Result<String, IrieBookError> {
        Ok("archived".to_string())
    }
}

fn manager(workspace: &Path) -> EbookPublicationManager {
    EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        crate::engines::default_image_reference_validator(),
        Arc::new(FakePandoc),
        Arc::new(FakeCalibre),
        Arc::new(FakeArchive),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(
            workspace.to_path_buf(),
        )),
    )
}

fn options() -> PublicationOptions {
    PublicationOptions {
        embed_cover: true,
        epub: true,
        pdf: true,
        azw3: true,
        pdf_profile: PdfPageProfile::Draft2Digital,
    }
}

#[test]
fn successful_publication_records_fresh_stamps_for_all_generated_formats() {
    let temp = TempDir::new().unwrap();
    let book_dir = temp.path().join("book");
    fs::create_dir_all(&book_dir).unwrap();
    let book_path = book_dir.join("book.md");
    fs::write(&book_path, "# Chapter\n\nOriginal text.\n").unwrap();
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: Test Book\nauthor: Test Author\nlanguage: en\ncover_image: cover.jpg\n---\n",
    )
    .unwrap();
    fs::write(book_dir.join("cover.jpg"), b"cover bytes").unwrap();
    fs::write(book_dir.join("copyright.txt"), "Copyright text\n").unwrap();

    let result = manager(temp.path())
        .publish(PublishArgs {
            context: for_book(&book_path, options()).unwrap(),
            output_path: Some(&book_dir.join("fixed.md")),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap();
    assert!(result.validation_passed, "{:?}", result.validation_error);

    let epub = result.epub_output_path.unwrap();
    let pdf = result.pdf_output_path.unwrap();
    let azw3 = result.azw3_output_path.unwrap();
    let current = capture_current_publication_inputs(&book_path, options()).unwrap();

    assert!(matches!(
        publication_output_status(&current, PublicationOutputKind::Epub, &epub),
        PublicationOutputStatus::Fresh { .. }
    ));
    assert!(matches!(
        publication_output_status(&current, PublicationOutputKind::Pdf, &pdf),
        PublicationOutputStatus::Fresh { .. }
    ));
    assert!(matches!(
        publication_output_status(&current, PublicationOutputKind::Azw3, &azw3),
        PublicationOutputStatus::Fresh { .. }
    ));

    fs::write(&book_path, "# Chapter\n\nChanged text.\n").unwrap();
    let changed = capture_current_publication_inputs(&book_path, options()).unwrap();
    assert_eq!(
        publication_output_status(&changed, PublicationOutputKind::Epub, &epub),
        PublicationOutputStatus::Outdated {
            built_at: match publication_output_status(&current, PublicationOutputKind::Epub, &epub)
            {
                PublicationOutputStatus::Fresh { built_at } => built_at,
                other => panic!("expected fresh, got {other:?}"),
            },
            reasons: vec![PublicationOutputStaleReason::ManuscriptChanged],
        }
    );
}
