//! Independent acceptance for the core content-image compression policy.
//!
//! Pins extension normalization versus same-family style preservation, transparent
//! PNG byte preservation, the quarter-size JPEG threshold, EXIF orientation and
//! metadata stripping, and idempotence of repeated optimization.

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use iriebook::engines::{ContentImageFormat, optimize_content_image};

fn noisy_rgb_image(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let seed = x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663);
        Rgb([
            ((seed >> 3) & 0xff) as u8,
            ((seed >> 11) & 0xff) as u8,
            ((seed >> 19) & 0xff) as u8,
        ])
    })
}

fn encode_png(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

fn encode_jpeg(image: &RgbImage, quality: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(image)
        .unwrap();
    bytes
}

fn png_with_transparency(width: u32, height: u32) -> Vec<u8> {
    let image = RgbaImage::from_fn(width, height, |x, y| {
        Rgba([
            (x * 4) as u8,
            (y * 4) as u8,
            90,
            if x < 4 { 0 } else { 255 },
        ])
    });
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

fn with_exif_orientation_and_comment(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    assert_eq!(&jpeg[..2], [0xFF, 0xD8], "JPEG must start with SOI");
    let comment = b"IRIEBOOK_METADATA_PROBE";
    let mut com = vec![0xFF, 0xFE];
    com.extend_from_slice(&((comment.len() + 2) as u16).to_be_bytes());
    com.extend_from_slice(comment);

    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II*\0");
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&0u16.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    let payload_len = 6 + tiff.len();
    let mut app1 = vec![0xFF, 0xE1];
    app1.extend_from_slice(&((payload_len + 2) as u16).to_be_bytes());
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&tiff);

    let mut out = Vec::new();
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&app1);
    out.extend_from_slice(&com);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn policy_normalizes_changed_png_extension_but_keeps_same_family_style_and_alpha_bytes() {
    let opaque = noisy_rgb_image(96, 72);
    let opaque_png = encode_png(&opaque);
    let optimized = optimize_content_image(&opaque_png, "Sketch.PNG").unwrap();
    assert!(optimized.reencoded);
    assert_eq!(optimized.format, ContentImageFormat::Jpeg);
    assert_eq!(
        optimized.file_name, "Sketch.jpg",
        "a PNG to JPEG conversion normalizes the extension to lowercase .jpg"
    );
    assert!(optimized.bytes.len() < opaque_png.len());
    assert_eq!(
        image::guess_format(&optimized.bytes).unwrap(),
        image::ImageFormat::Jpeg
    );
    let decoded = image::load_from_memory(&optimized.bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (96, 72));

    let tiny = RgbImage::from_pixel(2, 2, Rgb([20, 40, 60]));
    let tiny_png = encode_png(&tiny);
    let kept = optimize_content_image(&tiny_png, "Dot.PNG").unwrap();
    assert!(!kept.reencoded);
    assert_eq!(kept.format, ContentImageFormat::Png);
    assert_eq!(
        kept.file_name, "Dot.PNG",
        "a PNG kept as PNG preserves uppercase extension style"
    );
    assert_eq!(kept.bytes, tiny_png);

    let transparent = png_with_transparency(32, 32);
    let alpha = optimize_content_image(&transparent, "Logo.PNG").unwrap();
    assert!(!alpha.reencoded);
    assert_eq!(alpha.format, ContentImageFormat::Png);
    assert_eq!(alpha.file_name, "Logo.PNG");
    assert_eq!(alpha.bytes, transparent);
}

#[test]
fn policy_reencodes_jpeg_only_at_quarter_savings_applies_orientation_and_strips_metadata() {
    let pixels = noisy_rgb_image(160, 120);
    let high_quality = encode_jpeg(&pixels, 100);
    let with_metadata = with_exif_orientation_and_comment(&high_quality, 6);
    let optimized = optimize_content_image(&with_metadata, "Photo.JPEG").unwrap();

    assert!(optimized.reencoded);
    assert_eq!(optimized.format, ContentImageFormat::Jpeg);
    assert_eq!(
        optimized.file_name, "Photo.JPEG",
        "same-family JPEG keeps uppercase extension style"
    );
    assert!(optimized.bytes.len() * 4 <= with_metadata.len() * 3);
    assert_eq!(
        image::guess_format(&optimized.bytes).unwrap(),
        image::ImageFormat::Jpeg
    );
    let decoded = image::load_from_memory(&optimized.bytes).unwrap();
    assert_eq!(
        (decoded.width(), decoded.height()),
        (120, 160),
        "EXIF orientation 6 rotates the 160x120 image to 120x160"
    );
    assert!(
        !contains_bytes(&optimized.bytes, b"Exif\0\0"),
        "re-encoded JPEG must not carry the EXIF segment"
    );
    assert!(
        !contains_bytes(&optimized.bytes, b"IRIEBOOK_METADATA_PROBE"),
        "re-encoded JPEG must not carry the metadata comment"
    );

    let repeated = optimize_content_image(&optimized.bytes, &optimized.file_name).unwrap();
    assert!(!repeated.reencoded);
    assert_eq!(repeated.format, ContentImageFormat::Jpeg);
    assert_eq!(repeated.file_name, "Photo.JPEG");
    assert_eq!(repeated.bytes, optimized.bytes);

    let low_quality = encode_jpeg(&noisy_rgb_image(40, 30), 75);
    let kept = optimize_content_image(&low_quality, "Small.jpeg").unwrap();
    assert!(!kept.reencoded);
    assert_eq!(kept.format, ContentImageFormat::Jpeg);
    assert_eq!(
        kept.file_name, "Small.jpeg",
        "same-family JPEG keeps .jpeg extension style"
    );
    assert_eq!(kept.bytes, low_quality);
}
