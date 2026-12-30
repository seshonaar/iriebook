use super::*;
use crate::engines::analysis::word_analyzer::WordAnalyzer;
use crate::engines::text_processing::markdown_transform::MarkdownTransformer;
use crate::engines::text_processing::quote_fixer::QuoteFixer;
use crate::engines::text_processing::whitespace_trimmer::WhitespaceTrimmer;
use crate::engines::text_processing::word_replacement::WordReplacer;
use crate::engines::validation::validator::Validator;
use crate::resource_access::content_images as content_image_store;
use crate::resource_access::pandoc::PandocConverter;
use crate::resource_access::publication_context::for_book;
use crate::resource_access::series_catalog::WorkspaceSeriesCandidateProvider;
use crate::resource_access::{archive::ZipArchiver, calibre::CalibreConverter, git::GitClient};
use crate::utilities::content_image_layout::{
    CONTENT_IMAGES_MANIFEST_FILE, ContentImageLayoutSettings, ContentImagePlacement,
};
use crate::utilities::types::PublicationOptions;
use image::{Rgb, RgbImage};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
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

fn write_png(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    RgbImage::from_pixel(16, 8, Rgb([20, 120, 180]))
        .save(path)
        .unwrap();
}

fn write_book(folder: &Path, content: &str) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("book.md"), content).unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "---\ntitle: Test\nauthor: Author\nlanguage: en\n---\n",
    )
    .unwrap();
}

fn write_manifest(book_path: &Path, entries: &[(&str, ContentImageLayoutSettings)]) {
    let manifest: BTreeMap<String, ContentImageLayoutSettings> = entries
        .iter()
        .map(|(path, settings)| ((*path).to_string(), settings.clone()))
        .collect();
    content_image_store::save_layout_manifest(book_path, &manifest).unwrap();
}

fn publish_markdown(folder: &Path, output: &Path) -> PublicationResult {
    let book_path = folder.join("book.md");
    let context = for_book(
        &book_path,
        PublicationOptions {
            embed_cover: false,
            epub: false,
            pdf: false,
            azw3: false,
            ..Default::default()
        },
    )
    .unwrap();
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

fn placed(placement: ContentImagePlacement) -> ContentImageLayoutSettings {
    ContentImageLayoutSettings {
        page_break: true,
        placement: Some(placement),
        ..ContentImageLayoutSettings::default()
    }
}

#[test]
fn injects_manifest_placed_images_after_dedication_and_before_chapters() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(
        &folder,
        "### *For someone*\n\n## Prologue\n\nOpening.\n\n## Chapter 7\n\nBody.\n",
    );
    write_png(&folder.join("images/after.png"));
    write_png(&folder.join("images/prologue.png"));
    write_png(&folder.join("images/chapter.png"));
    write_manifest(
        &folder.join("book.md"),
        &[
            (
                "images/after.png",
                placed(ContentImagePlacement::AfterDedication),
            ),
            (
                "images/prologue.png",
                placed(ContentImagePlacement::BeforeChapter {
                    chapter: 1,
                    title: "Prologue".to_string(),
                }),
            ),
            (
                "images/chapter.png",
                placed(ContentImagePlacement::BeforeChapter {
                    chapter: 2,
                    title: "Chapter 1".to_string(),
                }),
            ),
        ],
    );
    let output = temp.path().join("fixed.md");

    let result = publish_markdown(&folder, &output);
    assert!(result.validation_passed, "{:?}", result.validation_error);
    let text = fs::read_to_string(&output).unwrap();
    let after_image = text
        .find("![](images/after.png){.page-break .full-page}")
        .expect("after dedication image");
    let prologue_image = text
        .find("![](images/prologue.png){.page-break .full-page}")
        .expect("before prologue image");
    let prologue_heading = text.find("# Prologue").unwrap();
    let chapter_image = text
        .find("![](images/chapter.png){.page-break .full-page}")
        .expect("before chapter image");
    let chapter_heading = text.find("# Chapter 1").unwrap();
    assert_eq!(
        text.matches("# {.content-image-page .unnumbered .unlisted}")
            .count(),
        3
    );
    assert!(after_image < prologue_image);
    assert!(prologue_image < prologue_heading);
    assert!(prologue_heading < chapter_image);
    assert!(chapter_image < chapter_heading);
}

#[test]
fn rejects_manifest_placement_when_the_manuscript_also_references_the_image() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, "## Prologue\n\n![Map](images/map.png)\n");
    write_png(&folder.join("images/map.png"));
    write_manifest(
        &folder.join("book.md"),
        &[(
            "images/map.png",
            placed(ContentImagePlacement::BeforeChapter {
                chapter: 1,
                title: "Prologue".to_string(),
            }),
        )],
    );
    let output = temp.path().join("fixed.md");

    let result = publish_markdown(&folder, &output);

    assert!(!result.validation_passed);
    assert!(
        result
            .validation_error
            .as_deref()
            .is_some_and(|error| error.contains("cannot also be referenced")),
        "{:?}",
        result.validation_error
    );
    assert!(!output.exists());
}

#[test]
fn rejects_missing_dedication_out_of_range_or_stale_chapter_before_writing() {
    let cases = [
        (
            "## Prologue\n\nText.\n",
            "images/after.png",
            placed(ContentImagePlacement::AfterDedication),
            "no dedication page",
        ),
        (
            "## Prologue\n\nText.\n",
            "images/after.png",
            placed(ContentImagePlacement::BeforeChapter {
                chapter: 2,
                title: "Chapter 2".to_string(),
            }),
            "1 chapters",
        ),
        (
            "## Prologue\n\nText.\n",
            "images/after.png",
            placed(ContentImagePlacement::BeforeChapter {
                chapter: 1,
                title: "Unknown".to_string(),
            }),
            "Unknown",
        ),
    ];

    for (index, (manuscript, image, settings, expected)) in cases.into_iter().enumerate() {
        let temp = TempDir::new().unwrap();
        let folder = temp.path().join(format!("book-{index}"));
        write_book(&folder, manuscript);
        write_png(&folder.join(image));
        write_manifest(&folder.join("book.md"), &[(image, settings)]);
        let output = temp.path().join(format!("fixed-{index}.md"));

        let result = publish_markdown(&folder, &output);

        assert!(!result.validation_passed, "case {index}");
        assert!(
            result
                .validation_error
                .as_deref()
                .is_some_and(|error| error.contains(expected)),
            "case {index}: expected {expected:?}, got {:?}",
            result.validation_error
        );
        assert!(!output.exists());
    }
}

#[test]
fn malformed_content_image_manifest_fails_publication_before_writing() {
    let temp = TempDir::new().unwrap();
    let folder = temp.path().join("book");
    write_book(&folder, "## Prologue\n\nText.\n");
    fs::write(
        folder.join(CONTENT_IMAGES_MANIFEST_FILE),
        "version: 99\nimages: {}\n",
    )
    .unwrap();
    let output = temp.path().join("fixed.md");

    let result = publish_markdown(&folder, &output);

    assert!(!result.validation_passed);
    assert!(
        result
            .validation_error
            .as_deref()
            .is_some_and(|error| error.contains("version 1"))
    );
    assert!(!output.exists());
}
