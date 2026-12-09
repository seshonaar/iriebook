use super::*;
use crate::engines::analysis::word_analyzer::WordAnalyzer;
use crate::engines::text_processing::markdown_transform::MarkdownTransformer;
use crate::engines::text_processing::quote_fixer::QuoteFixer;
use crate::engines::text_processing::whitespace_trimmer::WhitespaceTrimmer;
use crate::engines::text_processing::word_replacement::WordReplacer;
use crate::engines::validation::validator::Validator;
use crate::resource_access::pandoc::PandocConverter;
use crate::resource_access::publication_context::for_book;
use crate::resource_access::series_catalog::WorkspaceSeriesCandidateProvider;
use crate::resource_access::{archive::ZipArchiver, calibre::CalibreConverter, git::GitClient};
use crate::utilities::types::PublicationOptions;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

fn manager(workspace: PathBuf) -> EbookPublicationManager {
    EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        crate::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(workspace)),
    )
}

fn write_book(folder: &Path, language: &str, content: &str) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("book.md"), content).unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        format!("---\ntitle: Test\nauthor: Author\nlanguage: {language}\n---\n"),
    )
    .unwrap();
}

fn options() -> PublicationOptions {
    PublicationOptions {
        embed_cover: false,
        epub: false,
        pdf: false,
        azw3: false,
        ..Default::default()
    }
}

fn publish(folder: &Path, output: &Path) -> PublicationResult {
    let book_path = folder.join("book.md");
    let context = for_book(&book_path, options()).unwrap();
    manager(folder.to_path_buf())
        .publish(PublishArgs {
            context,
            output_path: Some(output),
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap()
}

#[test]
fn single_quoted_dialogue_is_valid_and_preserved_as_single_quotes() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("en");
    let output = temp.path().join("fixed.md");
    write_book(&folder, "en", "She said 'Hello'.\n");

    let result = publish(&folder, &output);
    assert!(result.validation_passed, "{:?}", result.validation_error);
    assert_eq!(result.single_quotes_converted, 2);
    assert_eq!(result.quotes_converted, 0);
    assert!(
        fs::read_to_string(output)
            .unwrap()
            .contains("\u{2018}Hello\u{2019}")
    );
}

#[test]
fn german_single_quoted_dialogue_uses_german_single_pair() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("de");
    let output = temp.path().join("fixed.md");
    write_book(&folder, "de", "Er sagte 'Hallo'.\n");

    let result = publish(&folder, &output);
    assert!(result.validation_passed);
    assert_eq!(result.single_quotes_converted, 2);
    assert!(
        fs::read_to_string(output)
            .unwrap()
            .contains("\u{201A}Hallo\u{2018}")
    );
}

#[test]
fn generic_language_preserves_single_quotes() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("fr");
    let output = temp.path().join("fixed.md");
    write_book(&folder, "fr", "Il a dit 'bonjour'.\n");

    let result = publish(&folder, &output);
    assert!(result.validation_passed);
    assert_eq!(result.single_quotes_converted, 0);
    assert!(fs::read_to_string(output).unwrap().contains("'bonjour'"));
}

#[test]
fn unmatched_single_dialogue_is_a_structural_validation_failure() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("en");
    let output = temp.path().join("fixed.md");
    write_book(&folder, "en", "She said 'Hello.\n");

    let result = publish(&folder, &output);
    assert!(!result.validation_passed);
    assert!(
        result
            .validation_error
            .as_deref()
            .unwrap()
            .contains("Unbalanced single quotes")
    );
    assert_eq!(result.validation_findings.len(), 1);
    assert_eq!(
        result.validation_findings[0].kind,
        crate::utilities::publication_findings::ValidationFindingKind::UnmatchedSingleQuote
    );
    assert_eq!(result.validation_findings[0].mark, '\'');
    assert!(!output.exists());
}

#[test]
fn a_validation_failure_lists_every_refused_mark_and_not_only_the_last() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("en");
    let output = temp.path().join("fixed.md");
    write_book(
        &folder,
        "en",
        "So clear off!\"\n\n*Words are like smoke*,” he replied.\n\n“Unclosed\n",
    );

    let result = publish(&folder, &output);
    assert!(!result.validation_passed);
    assert_eq!(result.validation_findings.len(), 3);
    assert_eq!(
        result
            .validation_findings
            .iter()
            .map(|finding| (finding.line, finding.mark))
            .collect::<Vec<_>>(),
        vec![(1, '"'), (3, '”'), (5, '“')]
    );
    assert!(!output.exists());
}

#[test]
fn finding_lines_refer_to_the_manuscript_file_after_the_title_is_stripped() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("en");
    let output = temp.path().join("fixed.md");
    write_book(
        &folder,
        "en",
        "# Title\n\nFirst paragraph.\n\nHe said \"one.\n",
    );

    let result = publish(&folder, &output);
    assert!(!result.validation_passed);
    assert_eq!(result.validation_findings.len(), 1);
    // The build strips the leading H1 and one blank line; the finding still points at
    // line 5 of the file the user edits.
    assert_eq!(result.validation_findings[0].line, 5);
    assert!(!output.exists());
}

#[test]
fn orphan_curly_closing_quote_is_a_structural_validation_failure() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("en");
    let output = temp.path().join("fixed.md");
    write_book(&folder, "en", "*Words are like smoke*,” he replied.\n");

    let result = publish(&folder, &output);
    assert!(!result.validation_passed);
    assert!(
        result
            .validation_error
            .as_deref()
            .unwrap()
            .contains("Unbalanced quotes")
    );
    assert!(!output.exists());
}

#[test]
fn balanced_curly_quotes_are_valid() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("en");
    let output = temp.path().join("fixed.md");
    write_book(&folder, "en", "She said “hello” and left.\n");

    let result = publish(&folder, &output);
    assert!(result.validation_passed, "{:?}", result.validation_error);
    assert!(fs::read_to_string(output).unwrap().contains("“hello”"));
}
