use super::*;
use image::{Rgb, RgbImage, Rgba, RgbaImage};

fn noisy_rgb_png(width: u32, height: u32) -> Vec<u8> {
    let image = RgbImage::from_fn(width, height, |x, y| {
        let seed = x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663);
        Rgb([
            ((seed >> 3) & 0xff) as u8,
            ((seed >> 11) & 0xff) as u8,
            ((seed >> 19) & 0xff) as u8,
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

fn noisy_jpeg(width: u32, height: u32, quality: u8) -> Vec<u8> {
    let image = RgbImage::from_fn(width, height, |x, y| {
        let seed = x.wrapping_mul(83492791) ^ y.wrapping_mul(2654435761);
        Rgb([
            ((seed >> 4) & 0xff) as u8,
            ((seed >> 13) & 0xff) as u8,
            ((seed >> 22) & 0xff) as u8,
        ])
    });
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(
        &mut std::io::Cursor::new(&mut bytes),
        quality,
    )
    .encode_image(&image)
    .unwrap();
    bytes
}

fn format_of(bytes: &[u8]) -> image::ImageFormat {
    image::guess_format(bytes).unwrap()
}

#[test]
fn opaque_png_converts_to_smaller_jpeg_with_jpg_name() {
    let input = noisy_rgb_png(96, 72);
    assert!(
        input.len() > 1000,
        "fixture must be large enough to compress"
    );
    let optimized = optimize_content_image(&input, "Sketch.PNG").unwrap();

    assert!(optimized.reencoded);
    assert_eq!(optimized.format, ContentImageFormat::Jpeg);
    assert_eq!(optimized.file_name, "Sketch.jpg");
    assert!(optimized.bytes.len() < input.len());
    assert_eq!(format_of(&optimized.bytes), image::ImageFormat::Jpeg);
    let decoded = image::load_from_memory(&optimized.bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (96, 72));
}

#[test]
fn opaque_png_keeps_name_and_bytes_when_jpeg_would_not_be_smaller() {
    let image = RgbImage::from_pixel(2, 2, Rgb([20, 40, 60]));
    let mut input = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut input),
            image::ImageFormat::Png,
        )
        .unwrap();
    let optimized = optimize_content_image(&input, "dot.png").unwrap();

    assert!(!optimized.reencoded);
    assert_eq!(optimized.format, ContentImageFormat::Png);
    assert_eq!(optimized.file_name, "dot.png");
    assert_eq!(optimized.bytes, input);
}

#[test]
fn png_with_transparency_stays_png_and_keeps_bytes() {
    let image = RgbaImage::from_fn(64, 64, |x, y| {
        Rgba([
            (x * 4) as u8,
            (y * 4) as u8,
            90,
            if x < 8 { 0 } else { 255 },
        ])
    });
    let mut input = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut input),
            image::ImageFormat::Png,
        )
        .unwrap();
    let optimized = optimize_content_image(&input, "logo.png").unwrap();

    assert!(!optimized.reencoded);
    assert_eq!(optimized.format, ContentImageFormat::Png);
    assert_eq!(optimized.file_name, "logo.png");
    assert_eq!(optimized.bytes, input);
}

#[test]
fn jpeg_is_reencoded_only_when_it_shrinks_by_at_least_a_quarter() {
    let input = noisy_jpeg(160, 120, 100);
    let optimized = optimize_content_image(&input, "Photo.JPEG").unwrap();
    assert!(optimized.reencoded);
    assert_eq!(optimized.format, ContentImageFormat::Jpeg);
    assert_eq!(optimized.file_name, "Photo.JPEG");
    assert!(optimized.bytes.len() * 4 <= input.len() * 3);

    let repeated = optimize_content_image(&optimized.bytes, &optimized.file_name).unwrap();
    assert!(!repeated.reencoded);
    assert_eq!(repeated.bytes, optimized.bytes);
    assert_eq!(repeated.file_name, optimized.file_name);
}

#[test]
fn invalid_image_bytes_are_reported_with_the_file_name() {
    let error = optimize_content_image(b"not an image", "broken.png").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("broken.png"), "{message}");
}

#[test]
fn unsupported_extension_is_rejected() {
    let error = optimize_content_image(b"anything", "vector.svg").unwrap_err();
    assert!(error.to_string().contains("Unsupported"), "{error}");
}
