//! Acceptance for the Cover tab picture flow, driven through the production
//! `set_artwork` / `clear_artwork` seam in `iriebook_ui_common::cover_panel`.
//!
//! These rows use real files and real decoding. They pin the observable disk
//! contract that the widget tests stub out and the unit tests only sample:
//!
//! - a chosen PNG lands as canonical `.jpg` bytes that really are JPEG;
//! - the effective `cover.jpg` is byte-identical before and after choosing and
//!   removing raw artwork;
//! - removing one raw picture leaves the other raw picture alone;
//! - an unusable source reports `invalid_artwork` and the previous picture
//!   survives untouched;
//! - a `cover.jpg`-only book reports a fallback front that cannot be removed.
//!
//! No fixtures, no CLI, no native runtime: the rows run by default.

use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use iriebook_ui_common::cover_panel::{
    CoverArtworkSlot, clear_artwork, panel_state, set_artwork,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// A workspace holding one book folder, with a manuscript and metadata.
fn workspace() -> (TempDir, PathBuf) {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    fs::write(&book, "# Book").unwrap();
    fs::write(
        directory.path().join("metadata.yaml"),
        "title: Acceptance Title\nauthor: Acceptance Author\n",
    )
    .unwrap();
    (directory, book)
}

fn png(path: &Path, width: u32, height: u32, color: Rgba<u8>) {
    RgbaImage::from_pixel(width, height, color)
        .save(path)
        .unwrap();
}

fn jpeg(path: &Path, width: u32, height: u32) {
    RgbImage::from_pixel(width, height, Rgb([12, 34, 56]))
        .save(path)
        .unwrap();
}

fn bytes(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap()
}

fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

fn decoded(path: &Path) -> DynamicImage {
    image::load_from_memory(&bytes(path)).unwrap()
}

#[test]
fn a_chosen_front_lands_as_canonical_jpeg_and_leaves_the_effective_cover() {
    let (directory, book) = workspace();
    jpeg(&directory.path().join("cover.jpg"), 40, 60);
    let effective_before = bytes(&directory.path().join("cover.jpg"));
    let source = directory.path().join("chosen.png");
    png(&source, 24, 32, Rgba([10, 20, 30, 255]));

    let state = set_artwork(
        &book,
        directory.path(),
        CoverArtworkSlot::Front,
        &source,
    )
    .unwrap();

    let raw = directory.path().join("cover-art.jpg");
    assert!(raw.is_file(), "front artwork must land at the canonical name");
    let raw_bytes = bytes(&raw);
    assert!(
        is_jpeg(&raw_bytes),
        "a chosen PNG must land as JPEG bytes, not mislabeled PNG"
    );
    assert_eq!(
        image::guess_format(&raw_bytes).unwrap(),
        ImageFormat::Jpeg
    );
    let decoded = decoded(&raw);
    assert_eq!((decoded.width(), decoded.height()), (24, 32));

    assert_eq!(
        bytes(&directory.path().join("cover.jpg")),
        effective_before,
        "choosing a raw front must not overwrite the effective cover"
    );

    let front = state.artwork.front.expect("front reported");
    assert_eq!(front.file_name, "cover-art.jpg");
    assert!(!front.fallback);
    assert_eq!((front.width_px, front.height_px), (24, 32));
    assert!(state.artwork.wrap.is_none());
}

#[test]
fn a_chosen_wrap_writes_its_own_raw_file_without_touching_front_or_effective() {
    let (directory, book) = workspace();
    jpeg(&directory.path().join("cover.jpg"), 40, 60);
    let effective_before = bytes(&directory.path().join("cover.jpg"));
    let front_source = directory.path().join("front.png");
    let wrap_source = directory.path().join("wrap.png");
    png(&front_source, 20, 30, Rgba([200, 100, 50, 255]));
    png(&wrap_source, 64, 24, Rgba([50, 100, 200, 255]));

    set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &front_source).unwrap();
    let front_before = bytes(&directory.path().join("cover-art.jpg"));

    let state = set_artwork(&book, directory.path(), CoverArtworkSlot::Wrap, &wrap_source).unwrap();

    let wrap = directory.path().join("cover-wrap.jpg");
    assert!(wrap.is_file());
    assert!(is_jpeg(&bytes(&wrap)));
    assert_eq!(
        (decoded(&wrap).width(), decoded(&wrap).height()),
        (64, 24)
    );
    assert_eq!(
        bytes(&directory.path().join("cover-art.jpg")),
        front_before,
        "choosing a wrap must not rewrite the raw front"
    );
    assert_eq!(
        bytes(&directory.path().join("cover.jpg")),
        effective_before
    );

    let wrap_view = state.artwork.wrap.expect("wrap reported");
    assert_eq!(wrap_view.file_name, "cover-wrap.jpg");
    assert!(!wrap_view.fallback);
    assert_eq!(
        state.artwork.front.expect("front still reported").file_name,
        "cover-art.jpg"
    );
}

#[test]
fn removing_the_front_deletes_only_the_raw_front_and_falls_back() {
    let (directory, book) = workspace();
    jpeg(&directory.path().join("cover.jpg"), 40, 60);
    let effective_before = bytes(&directory.path().join("cover.jpg"));
    let front_source = directory.path().join("front.png");
    let wrap_source = directory.path().join("wrap.png");
    png(&front_source, 20, 30, Rgba([1, 2, 3, 255]));
    png(&wrap_source, 60, 20, Rgba([4, 5, 6, 255]));
    set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &front_source).unwrap();
    set_artwork(&book, directory.path(), CoverArtworkSlot::Wrap, &wrap_source).unwrap();
    let wrap_before = bytes(&directory.path().join("cover-wrap.jpg"));

    let state = clear_artwork(&book, directory.path(), CoverArtworkSlot::Front).unwrap();

    assert!(!directory.path().join("cover-art.jpg").exists());
    assert!(directory.path().join("cover-wrap.jpg").is_file());
    assert_eq!(
        bytes(&directory.path().join("cover-wrap.jpg")),
        wrap_before,
        "removing the front must not touch the raw wrap"
    );
    assert_eq!(
        bytes(&directory.path().join("cover.jpg")),
        effective_before,
        "removing the raw front must not delete or rewrite cover.jpg"
    );

    let front = state.artwork.front.expect("fallback front reported");
    assert_eq!(front.file_name, "cover.jpg");
    assert!(front.fallback);
    assert_eq!(
        state.artwork.wrap.expect("wrap reported").file_name,
        "cover-wrap.jpg"
    );
}

#[test]
fn removing_the_wrap_deletes_only_the_raw_wrap() {
    let (directory, book) = workspace();
    let front_source = directory.path().join("front.png");
    let wrap_source = directory.path().join("wrap.png");
    png(&front_source, 20, 30, Rgba([1, 2, 3, 255]));
    png(&wrap_source, 60, 20, Rgba([4, 5, 6, 255]));
    set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &front_source).unwrap();
    set_artwork(&book, directory.path(), CoverArtworkSlot::Wrap, &wrap_source).unwrap();
    let front_before = bytes(&directory.path().join("cover-art.jpg"));

    let state = clear_artwork(&book, directory.path(), CoverArtworkSlot::Wrap).unwrap();

    assert!(!directory.path().join("cover-wrap.jpg").exists());
    assert_eq!(
        bytes(&directory.path().join("cover-art.jpg")),
        front_before,
        "removing the wrap must not touch the raw front"
    );
    assert!(state.artwork.wrap.is_none());
    assert_eq!(
        state.artwork.front.expect("front reported").file_name,
        "cover-art.jpg"
    );
}

#[test]
fn an_unusable_source_reports_invalid_artwork_and_keeps_the_previous_picture() {
    let (directory, book) = workspace();
    jpeg(&directory.path().join("cover.jpg"), 40, 60);
    let effective_before = bytes(&directory.path().join("cover.jpg"));
    let good = directory.path().join("good.png");
    png(&good, 20, 30, Rgba([9, 9, 9, 255]));
    set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &good).unwrap();
    let raw_before = bytes(&directory.path().join("cover-art.jpg"));

    let broken = directory.path().join("notes.png");
    fs::write(&broken, b"this is not a picture").unwrap();
    let failure =
        set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &broken).unwrap_err();

    assert_eq!(failure.code, "invalid_artwork");
    assert_eq!(
        bytes(&directory.path().join("cover-art.jpg")),
        raw_before,
        "a rejected choice must leave the previous raw picture intact"
    );
    assert_eq!(
        bytes(&directory.path().join("cover.jpg")),
        effective_before
    );

    let state = panel_state(&book, directory.path()).unwrap();
    let front = state.artwork.front.expect("previous front still reported");
    assert_eq!(front.file_name, "cover-art.jpg");
    assert!(!front.fallback);
}

#[test]
fn transparency_is_flattened_onto_white() {
    let (directory, book) = workspace();
    let source = directory.path().join("transparent.png");
    png(&source, 16, 16, Rgba([255, 0, 0, 0]));

    set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &source).unwrap();

    let picture = decoded(&directory.path().join("cover-art.jpg")).to_rgba8();
    let pixel = picture.get_pixel(8, 8);
    assert!(
        pixel[0] > 240 && pixel[1] > 240 && pixel[2] > 240,
        "a transparent source should flatten to white, saw {pixel:?}"
    );
}

#[test]
fn a_fallback_front_is_not_a_removable_raw_picture() {
    let (directory, book) = workspace();
    jpeg(&directory.path().join("cover.jpg"), 40, 60);
    let effective_before = bytes(&directory.path().join("cover.jpg"));

    let state = panel_state(&book, directory.path()).unwrap();
    let front = state.artwork.front.expect("fallback front reported");
    assert_eq!(front.file_name, "cover.jpg");
    assert!(front.fallback);
    assert!(!directory.path().join("cover-art.jpg").exists());

    let after = clear_artwork(&book, directory.path(), CoverArtworkSlot::Front).unwrap();

    assert!(directory.path().join("cover.jpg").is_file());
    assert_eq!(
        bytes(&directory.path().join("cover.jpg")),
        effective_before,
        "clearing an absent raw front must not delete the effective cover"
    );
    assert!(after.artwork.front.expect("fallback remains").fallback);
}

#[test]
fn a_chosen_picture_is_written_beside_the_book_not_the_workspace() {
    let directory = TempDir::new().unwrap();
    let book_folder = directory.path().join("a-book");
    fs::create_dir_all(&book_folder).unwrap();
    let book = book_folder.join("manuscript.md");
    fs::write(&book, "# Book").unwrap();
    let source = directory.path().join("front.png");
    png(&source, 12, 16, Rgba([7, 8, 9, 255]));

    set_artwork(&book, directory.path(), CoverArtworkSlot::Front, &source).unwrap();

    assert!(book_folder.join("cover-art.jpg").is_file());
    assert!(
        !directory.path().join("cover-art.jpg").exists(),
        "raw artwork belongs beside the book, not at the workspace root"
    );
}
