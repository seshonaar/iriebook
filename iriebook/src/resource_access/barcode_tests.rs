use super::*;
use crate::engines::barcode::tile_from_isbn;
use crate::utilities::barcode::ISBN_BARCODE_GEOMETRY;
use crate::utilities::isbn::Isbn;
use tempfile::tempdir;

fn render(raw: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempdir().unwrap();
    let path = directory.path().join("isbn.png");
    let isbn = Isbn::parse(raw).unwrap();
    render_barcode_tile(&tile_from_isbn(&isbn), &path).unwrap();
    (directory, path)
}

#[test]
fn writes_the_approved_tile_size_and_white_quiet_zones() {
    let (_directory, path) = render("978-0-306-40615-7");
    let image = image::open(&path).unwrap().to_luma8();
    assert_eq!(
        image.dimensions(),
        (
            ISBN_BARCODE_GEOMETRY.width_px,
            ISBN_BARCODE_GEOMETRY.height_px
        )
    );
    assert!(image.get_pixel(20, 100)[0] > 240, "left quiet zone");
    assert!(
        image.get_pixel(ISBN_BARCODE_GEOMETRY.width_px - 20, 100)[0] > 240,
        "right quiet zone"
    );
}

#[test]
fn draws_normal_and_guard_bars_at_the_expected_depths() {
    let (_directory, path) = render("978-0-306-40615-7");
    let image = image::open(&path).unwrap().to_luma8();
    // First start-guard module: x = 8 + 11 modules * 8 px.
    assert_eq!(image.get_pixel(96, 72)[0], 0);
    assert_eq!(image.get_pixel(96, 447)[0], 0, "guard descent");
    // A normal left-data module ends at 42 modules, not the guard depth.
    assert_eq!(image.get_pixel(128, 407)[0], 0);
    assert_eq!(image.get_pixel(128, 447)[0], 255);
}

#[test]
fn draws_the_caption_and_human_readable_digits() {
    let (_directory, path) = render("978-0-306-40615-7");
    let image = image::open(&path).unwrap().to_luma8();
    let dark_in = |x0: u32, y0: u32, x1: u32, y1: u32| {
        let mut count = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                if image.get_pixel(x, y)[0] < 128 {
                    count += 1;
                }
            }
        }
        count
    };
    assert!(dark_in(100, 10, 820, 60) > 100, "caption");
    assert!(dark_in(100, 410, 820, 479) > 100, "human-readable digits");
}

#[test]
#[ignore = "writes a review tile when BARCODE_PROOF is set"]
fn writes_a_review_tile_to_barcode_proof() {
    let Ok(path) = std::env::var("BARCODE_PROOF") else {
        return;
    };
    let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    render_barcode_tile(&tile_from_isbn(&isbn), std::path::Path::new(&path)).unwrap();
}

#[test]
fn isbn10_and_isbn13_render_the_same_symbol() {
    let (_first_dir, first) = render("0-306-40615-2");
    let (_second_dir, second) = render("978-0-306-40615-7");
    assert_eq!(
        std::fs::read(first).unwrap(),
        std::fs::read(second).unwrap()
    );
}
