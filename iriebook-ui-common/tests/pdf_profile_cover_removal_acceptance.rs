//! Acceptance for removing legacy PDF-profile covers.
//!
//! Profiles now own page geometry, identifier display, and title-page
//! typography only. `PdfProfileState` has no cover slots, and any
//! `profiles/pdf/<profile>/cover.jpg` / `printcover.jpg` left on disk are inert
//! and must survive unchanged. The generated PDF's root-cover embedding is
//! guarded by `resource_access::pandoc::resolve_cover_path`.

use iriebook::resource_access::file;
use iriebook::utilities::types::PdfPageProfile;
use iriebook_ui_common::pdf_profiles::{get_pdf_profile_state, set_active_pdf_profile};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn book(directory: &TempDir) -> PathBuf {
    let path = directory.path().join("book.md");
    fs::write(&path, "# Book").unwrap();
    fs::write(directory.path().join("cover.jpg"), b"root-cover").unwrap();
    path
}

fn legacy_artwork(book: &Path, profile: PdfPageProfile) -> (PathBuf, PathBuf) {
    let cover = file::get_pdf_profile_file(book, profile, "cover.jpg").unwrap();
    let print = file::get_pdf_profile_file(book, profile, "printcover.jpg").unwrap();
    fs::create_dir_all(cover.parent().unwrap()).unwrap();
    fs::write(&cover, b"legacy-profile-cover").unwrap();
    fs::write(&print, b"legacy-profile-print").unwrap();
    (cover, print)
}

#[test]
fn a_profile_state_has_no_cover_slots() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let profile = PdfPageProfile::Bookbite;
    let (cover, print) = legacy_artwork(&book, profile);

    let state = get_pdf_profile_state(&book).unwrap();
    let json = serde_json::to_value(&state).unwrap();

    assert!(json.get("cover_path").is_none(), "cover_path must be gone: {json}");
    assert!(
        json.get("print_cover_path").is_none(),
        "print_cover_path must be gone: {json}"
    );
    assert_eq!(
        state.profile_path,
        file::get_pdf_profile_file(&book, state.active_profile, "profile.json")
            .unwrap()
            .display()
            .to_string()
    );
    assert_eq!(fs::read(&cover).unwrap(), b"legacy-profile-cover");
    assert_eq!(fs::read(&print).unwrap(), b"legacy-profile-print");
    assert_eq!(
        fs::read(directory.path().join("cover.jpg")).unwrap(),
        b"root-cover"
    );
}

#[test]
fn switching_profiles_leaves_legacy_artwork_inert_and_untouched() {
    let directory = TempDir::new().unwrap();
    let book = book(&directory);
    let profile = PdfPageProfile::Draft2Digital;
    let (cover, print) = legacy_artwork(&book, profile);

    let state = set_active_pdf_profile(&book, profile).unwrap();
    let json = serde_json::to_value(&state).unwrap();

    assert!(json.get("cover_path").is_none());
    assert!(json.get("print_cover_path").is_none());
    assert_eq!(state.active_profile, profile);
    assert_eq!(fs::read(&cover).unwrap(), b"legacy-profile-cover");
    assert_eq!(fs::read(&print).unwrap(), b"legacy-profile-print");
    assert_eq!(
        fs::read(directory.path().join("cover.jpg")).unwrap(),
        b"root-cover",
        "profile work must not replace the book-root cover"
    );
}
