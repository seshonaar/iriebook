use super::*;
use image::{Rgba, RgbaImage};
use std::fs;
use tempfile::TempDir;

fn book(root: &TempDir) -> PathBuf {
    let book = root.path().join("book.md");
    fs::write(&book, "# Book").unwrap();
    book
}

fn png(path: &Path, width: u32, height: u32, rgba: [u8; 4]) {
    RgbaImage::from_pixel(width, height, Rgba(rgba))
        .save(path)
        .unwrap();
}

#[test]
fn a_separate_raw_front_is_preferred_over_the_effective_cover() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover.jpg"), b"effective").unwrap();
    fs::write(root.path().join("cover-art.jpg"), b"raw").unwrap();
    fs::write(root.path().join("cover-wrap.jpg"), b"wrap").unwrap();

    let artwork = resolve(&book);
    let front = artwork.front.unwrap();
    assert_eq!(front.path, root.path().join("cover-art.jpg"));
    assert_eq!(front.origin, ArtworkOrigin::Raw);
    assert_eq!(artwork.wrap.unwrap(), root.path().join("cover-wrap.jpg"));
}

#[test]
fn the_effective_cover_is_the_front_fallback_for_old_books() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover.jpg"), b"effective").unwrap();

    let artwork = resolve(&book);
    let front = artwork.front.unwrap();
    assert_eq!(front.path, root.path().join("cover.jpg"));
    assert_eq!(front.origin, ArtworkOrigin::EffectiveFallback);
    assert!(artwork.wrap.is_none());
}

#[test]
fn staging_copies_and_hashes_the_bytes_the_renderer_reads() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover.jpg"), b"front").unwrap();
    fs::write(root.path().join("cover-wrap.jpg"), b"wrap").unwrap();
    let work = root.path().join("work");

    let staged = stage(&book, &work).unwrap();
    assert_eq!(fs::read(staged.front.as_ref().unwrap()).unwrap(), b"front");
    assert_eq!(fs::read(staged.wrap.as_ref().unwrap()).unwrap(), b"wrap");
    assert_eq!(
        staged.front_sha256,
        crate::utilities::hash::sha256_hex_bytes(b"front")
    );
    assert_eq!(
        staged.wrap_sha256,
        crate::utilities::hash::sha256_hex_bytes(b"wrap")
    );
}

#[test]
fn a_book_without_any_picture_is_refused() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    let error = stage(&book, &root.path().join("work")).unwrap_err();
    assert!(error.to_string().contains("no cover artwork"));
}

#[test]
fn a_chosen_png_is_installed_as_a_jpeg_at_the_canonical_name() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    let source = root.path().join("chosen front.png");
    png(&source, 30, 40, [10, 20, 30, 255]);

    install(&book, ArtworkSlot::Front, &source).unwrap();

    let destination = root.path().join("cover-art.jpg");
    let bytes = fs::read(&destination).unwrap();
    assert_eq!(&bytes[..2], &[0xFF, 0xD8]);
    let described = describe(&destination).unwrap();
    assert_eq!((described.width_px, described.height_px), (30, 40));
    assert!(source.is_file(), "the chosen source is copied, not moved");
}

#[test]
fn a_chosen_wrap_is_installed_under_the_wrap_name() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    let source = root.path().join("wraparound.png");
    png(&source, 60, 20, [200, 100, 50, 255]);

    install(&book, ArtworkSlot::Wrap, &source).unwrap();

    assert!(root.path().join("cover-wrap.jpg").is_file());
    assert!(!root.path().join("cover-art.jpg").exists());
}

#[test]
fn choosing_again_replaces_the_previous_picture() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    let first = root.path().join("first.png");
    let second = root.path().join("second.png");
    png(&first, 10, 10, [255, 0, 0, 255]);
    png(&second, 20, 20, [0, 0, 255, 255]);

    install(&book, ArtworkSlot::Front, &first).unwrap();
    install(&book, ArtworkSlot::Front, &second).unwrap();

    let described = describe(&root.path().join("cover-art.jpg")).unwrap();
    assert_eq!((described.width_px, described.height_px), (20, 20));
}

#[test]
fn an_unreadable_picture_is_refused_and_the_previous_one_survives() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover-art.jpg"), b"previous").unwrap();
    let source = root.path().join("notes.png");
    fs::write(&source, b"not an image").unwrap();

    let error = install(&book, ArtworkSlot::Front, &source).unwrap_err();

    assert!(matches!(error, IrieBookError::CoverArtwork(_)));
    assert_eq!(
        fs::read(root.path().join("cover-art.jpg")).unwrap(),
        b"previous"
    );
}

#[test]
fn clearing_removes_only_the_raw_picture() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover-art.jpg"), b"raw").unwrap();
    fs::write(root.path().join("cover.jpg"), b"effective").unwrap();

    assert!(clear(&book, ArtworkSlot::Front).unwrap());

    assert!(!root.path().join("cover-art.jpg").exists());
    assert_eq!(
        fs::read(root.path().join("cover.jpg")).unwrap(),
        b"effective"
    );
}

#[test]
fn clearing_an_absent_picture_is_not_an_error() {
    let root = TempDir::new().unwrap();
    let book = book(&root);

    assert!(!clear(&book, ArtworkSlot::Wrap).unwrap());
}

#[test]
fn transparent_pixels_are_flattened_onto_white() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    let source = root.path().join("transparent.png");
    png(&source, 24, 24, [255, 0, 0, 0]);

    install(&book, ArtworkSlot::Front, &source).unwrap();

    let decoded = image::open(root.path().join("cover-art.jpg"))
        .unwrap()
        .to_rgb8();
    let pixel = decoded.get_pixel(2, 2);
    assert!(
        pixel[0] > 240 && pixel[1] > 240 && pixel[2] > 240,
        "expected white, got {pixel:?}"
    );
}

#[test]
fn a_wrap_picture_prints_alone_unless_the_front_is_opted_in() {
    let front = PathBuf::from("front.jpg");
    let wrap = PathBuf::from("wrap.jpg");

    assert_eq!(
        wrap_pictures(false, Some(&front), Some(&wrap)),
        (None, Some(&wrap))
    );
    assert_eq!(
        wrap_pictures(true, Some(&front), Some(&wrap)),
        (Some(&front), Some(&wrap))
    );
    assert_eq!(
        wrap_pictures(false, Some(&front), None),
        (Some(&front), None)
    );
}

#[test]
fn an_unused_front_picture_does_not_enter_wrap_freshness() {
    let root = TempDir::new().unwrap();
    let book = book(&root);
    fs::write(root.path().join("cover.jpg"), b"front").unwrap();
    fs::write(root.path().join("cover-wrap.jpg"), b"wrap").unwrap();

    let (front, wrap) = wrap_digests(&book, false);
    assert!(front.is_empty());
    assert_eq!(wrap, crate::utilities::hash::sha256_hex_bytes(b"wrap"));

    let (front, wrap) = wrap_digests(&book, true);
    assert_eq!(front, crate::utilities::hash::sha256_hex_bytes(b"front"));
    assert_eq!(wrap, crate::utilities::hash::sha256_hex_bytes(b"wrap"));
}
