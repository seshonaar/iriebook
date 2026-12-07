use super::*;
use crate::utilities::barcode::ISBN_BARCODE_GEOMETRY;

fn isbn() -> Isbn {
    Isbn::parse("978-0-306-40615-7").unwrap()
}

fn bits_string(bits: &[bool]) -> String {
    bits.iter()
        .map(|bit| if *bit { '1' } else { '0' })
        .collect()
}

#[test]
fn encodes_the_published_ean13_module_pattern() {
    let modules = ean13_modules(isbn().digits());
    assert_eq!(
        bits_string(&modules),
        "10101110110001001010011101111010100111010111101010101110011100101010000110011010011101000100101"
    );
}

#[test]
fn the_full_tile_has_the_quiet_zones_and_guard_regions() {
    let tile = tile_from_isbn(&isbn());
    assert_eq!(tile.modules.len(), FULL_MODULES);
    assert!(tile.modules[..QUIET_ZONE_LEFT].iter().all(|bit| !bit));
    assert!(
        tile.modules[QUIET_ZONE_LEFT + EAN13_MODULES..]
            .iter()
            .all(|bit| !bit)
    );
    assert!(tile.guard_modules[11..14].iter().all(|guard| *guard));
    assert!(tile.guard_modules[56..61].iter().all(|guard| *guard));
    assert!(tile.guard_modules[103..106].iter().all(|guard| *guard));
    assert_eq!(
        tile.guard_modules.iter().filter(|guard| **guard).count(),
        11
    );
}

#[test]
fn carries_the_display_caption_and_human_readable_groups() {
    let tile = tile_from_isbn(&isbn());
    assert_eq!(tile.caption, "ISBN 978-0-306-40615-7");
    assert_eq!(tile.first_digit, '9');
    assert_eq!(tile.left_digits, "780306");
    assert_eq!(tile.right_digits, "406157");
}

#[test]
fn the_approved_geometry_is_60_percent_and_matches_the_starter_slot() {
    assert_eq!(ISBN_BARCODE_GEOMETRY.module_px, 8);
    assert_eq!(ISBN_BARCODE_GEOMETRY.width_px, 920);
    assert_eq!(ISBN_BARCODE_GEOMETRY.height_px, 480);
    assert_eq!(ISBN_BARCODE_GEOMETRY.bar_height_px, 42 * 8);
    assert_eq!(ISBN_BARCODE_GEOMETRY.guard_height_px, 47 * 8);
    assert_eq!(
        ISBN_BARCODE_GEOMETRY.bar_top_px + ISBN_BARCODE_GEOMETRY.bar_height_px,
        408
    );
    assert_eq!(
        ISBN_BARCODE_GEOMETRY.bar_top_px + ISBN_BARCODE_GEOMETRY.guard_height_px,
        448
    );
    assert!(ISBN_BARCODE_GEOMETRY.digits_baseline_px > ISBN_BARCODE_GEOMETRY.bar_top_px as f32);
    assert!(ISBN_BARCODE_GEOMETRY.digits_baseline_px < ISBN_BARCODE_GEOMETRY.height_px as f32);
}
