//! Independent real-CLI acceptance for paperback spine lettering on a changed trim.
//!
//! Renders the bundled starter through the production cover workflow with a
//! changed trim (148 x 210 mm) and both a narrow and a wider requested spine.
//! It validates the exported PDF/X-1a wraps, verifies media dimensions, and
//! measures the rasterized spine lettering to prove its natural cross-spine
//! width does not stretch with the requested spine, that it follows the
//! requested centreline, and that it stays inside the fold-safe band.
//!
//! Run:
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test spine_lettering_natural_size_cli_acceptance \
//!   -- --ignored
//! ```

use iriebook::engines::print_cover::calculate_paperback_wrap;
use iriebook::utilities::print_cover::{
    Bleed, PaperTrim, PaperbackBinding, PaperbackWrapSpec, SpineWidth, mm_to_points,
};
use iriebook_ui_common::cover_composition::production_workflow;
use iriebook_ui_common::cover_panel::{CoverSetupInput, associate_design, export_wrap, save_setup};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const TRIM_WIDTH_MM: f64 = 148.0;
const TRIM_HEIGHT_MM: f64 = 210.0;
const BLEED_MM: f64 = 3.0;
const FOLD_SAFETY_MM: f64 = 2.5;
const MIN_SPINE_LETTERING_MM: f64 = 6.35;

fn fixture(name: &str) -> PathBuf {
    let directory = std::env::var("COVER_DESIGN_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opencode/dc-designs"));
    directory.join(name)
}

fn starter() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../iriebook/resources/cover-starter.designcraft")
}

fn install_starter(workspace: &Path) {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::copy(starter(), workspace.join("designs/starter.designcraft")).unwrap();
}

fn setup_input(spine_width_mm: f64) -> CoverSetupInput {
    CoverSetupInput {
        binding: "perfect_bound".into(),
        printer: "Synthetic printer".into(),
        interior_paper: "Cream 80".into(),
        cover_stock: "Matte 300".into(),
        cover_finish: "Matte".into(),
        trim_width_mm: TRIM_WIDTH_MM.to_string(),
        trim_height_mm: TRIM_HEIGHT_MM.to_string(),
        bleed_mm: BLEED_MM.to_string(),
        fold_safety_mm: FOLD_SAFETY_MM.to_string(),
        minimum_spine_lettering_mm: MIN_SPINE_LETTERING_MM.to_string(),
        spine_mode: "given".into(),
        spine_width_mm: spine_width_mm.to_string(),
        thickness_per_page_mm: String::new(),
        leaf_caliper_mm: String::new(),
        allowance_mm: String::new(),
        page_count: Some("320".into()),
        use_front_artwork_on_wrap: false,
    }
}

fn book(workspace: &Path, name: &str) -> PathBuf {
    let folder = workspace.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manuscript.md"),
        "# One\n\nFirst synthetic chapter.\n",
    )
    .unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Harbour\nauthor: Cover Acceptance\nlanguage: en\n",
    )
    .unwrap();
    fs::copy(fixture("book-front.jpg"), folder.join("cover-art.jpg")).unwrap();
    fs::copy(fixture("book-wrap.jpg"), folder.join("cover-wrap.jpg")).unwrap();
    folder.join("manuscript.md")
}

fn validate_pdf(path: &Path) {
    let output = Command::new("designcraft-cli")
        .args(["validate-pdf", &path.to_string_lossy(), "--standard", "x1a"])
        .output()
        .expect("designcraft-cli must run");
    assert!(
        output.status.success(),
        "validate-pdf failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let start = stdout.find('{').expect("validate-pdf must print JSON");
    let end = stdout.rfind('}').expect("validate-pdf must print JSON");
    let value: serde_json::Value = serde_json::from_str(&stdout[start..=end]).unwrap();
    assert_eq!(value["valid"], true, "PDF/X-1a validation failed: {value}");
}

fn pdf_media_size(path: &Path) -> (f64, f64) {
    let output = Command::new("pdfinfo")
        .arg("-box")
        .arg(path)
        .output()
        .expect("pdfinfo must run");
    assert!(output.status.success(), "pdfinfo failed for {path:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    let media: Vec<f64> = text
        .lines()
        .find(|line| line.starts_with("MediaBox:"))
        .expect("MediaBox line")
        .split_whitespace()
        .filter_map(|token| token.parse().ok())
        .collect();
    assert_eq!(media.len(), 4, "MediaBox: {media:?}");
    (media[2] - media[0], media[3] - media[1])
}

fn rasterize(pdf: &Path, prefix: &Path) -> PathBuf {
    let status = Command::new("pdftoppm")
        .args(["-r", "150", "-png", "-singlefile"])
        .arg(pdf)
        .arg(prefix.with_extension(""))
        .status()
        .expect("pdftoppm must run");
    assert!(status.success(), "pdftoppm failed for {pdf:?}");
    prefix.with_extension("png")
}

#[derive(Debug)]
struct SpineLettering {
    left_px: f64,
    right_px: f64,
    top_px: f64,
    bottom_px: f64,
    pixels_per_mm: f64,
    spine_center_px: f64,
    safe_left_px: f64,
    safe_right_px: f64,
}

impl SpineLettering {
    fn width_px(&self) -> f64 {
        self.right_px - self.left_px
    }

    fn center_px(&self) -> f64 {
        (self.left_px + self.right_px) / 2.0
    }
}

fn spine_lettering(
    png: &Path,
    geometry: &iriebook::utilities::print_cover::PaperbackWrapGeometry,
) -> SpineLettering {
    let image = image::open(png).unwrap().to_rgb8();
    let pixels_per_mm = f64::from(image.width()) / geometry.media_width_mm;
    let panel_left_mm = geometry.bleed.left_mm + geometry.spine_panel.left;
    let panel_right_mm = geometry.bleed.left_mm + geometry.spine_panel.right;
    let band_left = panel_left_mm * pixels_per_mm;
    let band_right = panel_right_mm * pixels_per_mm;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut count = 0usize;
    for y in 0..image.height() {
        for x in 0..image.width() {
            let px = f64::from(x) + 0.5;
            if px < band_left || px > band_right {
                continue;
            }
            let [r, g, b] = image.get_pixel(x, y).0;
            // Starter lettering golds render as Bright Gold (251, 200, 61) and
            // Signature Gold (231, 176, 34); the art sentinels are red/green.
            let gold = r >= 200 && g >= 140 && b <= 110 && i32::from(r) - i32::from(g) <= 100;
            if gold {
                count += 1;
                min_x = min_x.min(f64::from(x));
                max_x = max_x.max(f64::from(x));
                min_y = min_y.min(f64::from(y));
                max_y = max_y.max(f64::from(y));
            }
        }
    }
    assert!(
        count > 500,
        "spine lettering was not rendered in the gold range: {count} pixels"
    );
    SpineLettering {
        left_px: min_x,
        right_px: max_x,
        top_px: min_y,
        bottom_px: max_y,
        pixels_per_mm,
        spine_center_px: (panel_left_mm + geometry.spine_width_mm / 2.0) * pixels_per_mm,
        safe_left_px: (panel_left_mm + FOLD_SAFETY_MM) * pixels_per_mm,
        safe_right_px: (panel_right_mm - FOLD_SAFETY_MM) * pixels_per_mm,
    }
}

fn geometry(spine_width_mm: f64) -> iriebook::utilities::print_cover::PaperbackWrapGeometry {
    calculate_paperback_wrap(&PaperbackWrapSpec {
        trim: PaperTrim {
            width_mm: TRIM_WIDTH_MM,
            height_mm: TRIM_HEIGHT_MM,
        },
        bleed: Bleed::all(BLEED_MM),
        fold_safety_mm: FOLD_SAFETY_MM,
        minimum_spine_lettering_mm: MIN_SPINE_LETTERING_MM,
        binding: PaperbackBinding::PerfectBound,
        spine: SpineWidth::Direct {
            width_mm: spine_width_mm,
        },
    })
    .unwrap()
}

#[test]
#[ignore = "requires designcraft-cli, starter fonts, and COVER_DESIGN_FIXTURE_DIR artwork"]
fn changed_trim_renders_valid_wraps_for_narrow_and_wide_spines() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    install_starter(workspace);
    let workflow = production_workflow(workspace);

    let evidence = std::env::var_os("SPINE_LETTERING_EVIDENCE").map(PathBuf::from);
    if let Some(directory) = &evidence {
        fs::create_dir_all(directory).unwrap();
    }

    let mut measured = Vec::new();
    for (tag, spine_width_mm) in [("narrow", 15.5), ("wide", 28.0)] {
        let manuscript = book(workspace, tag);
        associate_design(&workflow, &manuscript, "starter").unwrap();
        let state = save_setup(&manuscript, workspace, &setup_input(spine_width_mm)).unwrap();
        assert_eq!(state.setup.as_ref().unwrap().trim_width_mm, TRIM_WIDTH_MM);
        assert_eq!(
            state.setup.as_ref().unwrap().spine_width_mm,
            Some(spine_width_mm)
        );

        let exported = export_wrap(&workflow, &manuscript, 320).unwrap();
        assert_eq!(exported.panel.export_state, "current");
        let pdf = manuscript
            .parent()
            .unwrap()
            .join(".iriebook/covers/exports/wrap.pdf");
        assert!(pdf.is_file(), "exported wrap missing for {tag}");
        validate_pdf(&pdf);

        let geometry = geometry(spine_width_mm);
        let (width, height) = pdf_media_size(&pdf);
        assert!(
            (width - mm_to_points(geometry.media_width_mm)).abs() < 0.05,
            "{tag}: media width {width} expected {}",
            mm_to_points(geometry.media_width_mm)
        );
        assert!(
            (height - mm_to_points(geometry.media_height_mm)).abs() < 0.05,
            "{tag}: media height {height} expected {}",
            mm_to_points(geometry.media_height_mm)
        );

        let png = rasterize(&pdf, &root.path().join(format!("wrap-{tag}-render")));
        let lettering = spine_lettering(&png, &geometry);
        assert!(
            lettering.top_px >= 0.0 && lettering.bottom_px > lettering.top_px,
            "{tag}: spine lettering vertical extent invalid: {lettering:?}"
        );
        assert!(
            lettering.left_px >= lettering.safe_left_px - 1.0
                && lettering.right_px <= lettering.safe_right_px + 1.0,
            "{tag}: lettering exits the {FOLD_SAFETY_MM} mm fold-safe spine band: {lettering:?}"
        );
        assert!(
            (lettering.center_px() - lettering.spine_center_px).abs()
                <= 2.0 * lettering.pixels_per_mm,
            "{tag}: lettering centreline is not near the requested spine centre: {lettering:?}"
        );
        measured.push((spine_width_mm, lettering));

        if let Some(directory) = &evidence {
            fs::copy(&pdf, directory.join(format!("wrap-{tag}.pdf"))).unwrap();
            fs::copy(&png, directory.join(format!("wrap-{tag}.png"))).unwrap();
        }
    }

    let (narrow_spine, narrow) = &measured[0];
    let (wide_spine, wide) = &measured[1];
    // The same authored spine lettering must keep its natural cross-spine
    // size at both requested widths, not stretch to fill either one.
    assert!(
        (narrow.width_px() - wide.width_px()).abs() <= 1.5,
        "spine lettering cross-spine width must not stretch with requested spine: \
         narrow({narrow_spine} mm)={} px, wide({wide_spine} mm)={} px",
        narrow.width_px(),
        wide.width_px()
    );
    // Moving the spine centre by half the width delta must move the lettering
    // by the same amount: it stays on the requested spine centreline.
    let expected_shift_px = (wide_spine - narrow_spine) / 2.0 * narrow.pixels_per_mm;
    let actual_shift_px = wide.center_px() - narrow.center_px();
    assert!(
        (actual_shift_px - expected_shift_px).abs() <= 1.5,
        "lettering must follow the requested spine centreline: expected {expected_shift_px:.2} px, got {actual_shift_px:.2} px"
    );
}
