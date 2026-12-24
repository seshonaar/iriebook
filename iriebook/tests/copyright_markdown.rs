//! Copyright page Markdown structure through publication.

use iriebook::engines::{
    analysis::word_analyzer::WordAnalyzer,
    text_processing::{
        markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
        whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
    },
    validation::validator::Validator,
};
use iriebook::managers::ebook_publication::{EbookPublicationManager, PublishArgs};
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::PublicationOptions;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;

const COPYRIGHT: &str = "\
First line of paragraph one,
second line of paragraph one.

Second paragraph with **bold** and *italic*.

- first item
- second item
";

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

#[test]
fn copyright_markdown_is_not_normalized_line_by_line() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book.md");
    fs::write(
        &book,
        "# Probe Book\n\n## Chapter 1\n\nFirst story line\nsecond story line.\n",
    )
    .unwrap();
    fs::write(
        temp.path().join("metadata.yaml"),
        "---\ntitle: Probe Book\nauthor: Probe Author\nlanguage: en\nrights: All Rights Reserved\n---\n",
    )
    .unwrap();
    fs::write(temp.path().join("copyright.txt"), COPYRIGHT).unwrap();

    let options = PublicationOptions {
        embed_cover: false,
        epub: false,
        pdf: false,
        azw3: false,
        ..Default::default()
    };
    let context = publication_context::for_book(&book, options).unwrap();
    let result = manager(temp.path().to_path_buf())
        .publish(PublishArgs {
            context,
            output_path: None,
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap();
    assert!(result.validation_passed, "{:?}", result.validation_error);

    let fixed = fs::read_to_string(temp.path().join("irie/fixed.md")).unwrap();
    let expected = "\
<div class=\"copyright-disclaimer\">First line of paragraph one,
second line of paragraph one.

Second paragraph with **bold** and *italic*.

- first item
- second item
</div>";
    assert!(
        fixed.contains(expected),
        "copyright block changed:\n{fixed}"
    );
    assert!(
        !fixed.contains("First line of paragraph one,\n\nsecond line of paragraph one."),
        "single newlines must not become paragraph breaks:\n{fixed}"
    );
    assert!(
        !fixed.contains("- first item\n\n- second item"),
        "list items must stay tight:\n{fixed}"
    );
    assert!(!fixed.contains("# Probe Book\n\n## Chapter 1"), "{fixed}");
}
