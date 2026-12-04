use super::*;
use crate::utilities::cover_storage::{CoverConfig, CoverDesignRef, CoverPrintSetup};
use crate::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};
use std::fs;
use tempfile::TempDir;

fn setup() -> CoverPrintSetup {
    CoverPrintSetup {
        binding: PaperbackBinding::PerfectBound,
        printer: String::new(),
        interior_paper: String::new(),
        cover_stock: String::new(),
        cover_finish: String::new(),
        trim_mm: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed_mm: Bleed::all(3.175),
        fold_safety_mm: 0.0,
        minimum_spine_lettering_mm: 0.0,
        spine: SpineWidth::Direct { width_mm: 19.05 },
        use_front_artwork_on_wrap: false,
    }
}

fn book(root: &Path, name: &str, design: &str) {
    let directory = root.join(name);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("metadata.yaml"), "title: T\nauthor: A\n").unwrap();
    fs::write(directory.join("book.md"), "# T\n").unwrap();
    let mut config = CoverConfig::new(
        CoverDesignRef {
            name: design.to_string(),
            sha256: "0".repeat(64),
        },
        setup(),
    );
    config.design.name = design.to_string();
    cover_store::save_cover_config(&directory.join("book.md"), &config).unwrap();
}

#[test]
fn usage_reports_each_designs_books_and_ignores_unrelated_folders() {
    let root = TempDir::new().unwrap();
    book(root.path(), "book-a", "canonical");
    book(root.path(), "book-b", "canonical");
    book(root.path(), "book-c", "noir");
    fs::create_dir_all(root.path().join("designs")).unwrap();

    let usage = WorkspaceCoverDesignUsage::new(root.path());
    let map = usage.usage();

    assert_eq!(map["canonical"].len(), 2);
    assert_eq!(map["noir"].len(), 1);
    assert_eq!(usage.book_count("canonical"), 2);
    assert_eq!(usage.book_count("absent"), 0);
    assert_eq!(usage.used_by("noir"), map["noir"]);
}

#[test]
fn nested_books_are_found_by_the_shared_walker() {
    let root = TempDir::new().unwrap();
    fs::create_dir_all(root.path().join("shelf/deep")).unwrap();
    book(root.path(), "shelf/deep/book-a", "canonical");

    let usage = WorkspaceCoverDesignUsage::new(root.path());
    assert_eq!(usage.book_count("canonical"), 1);
}

#[test]
fn the_walker_never_enters_book_state_folders() {
    let root = TempDir::new().unwrap();
    book(root.path(), "book-a", "canonical");
    // A stray metadata.yaml inside hidden state must not count as a book.
    let state = root.path().join(".iriebook/translation");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("metadata.yaml"), "title: Ghost\nauthor: G\n").unwrap();
    fs::write(state.join("book.md"), "# Ghost\n").unwrap();

    let usage = WorkspaceCoverDesignUsage::new(root.path());
    assert_eq!(usage.book_count("canonical"), 1);
}
