//! Acceptance for the bundled starter's stacked volume/title story.
//!
//! 244d404 regenerated the starter from a generator that authored separate
//! volume and title frames, so a two-line title covered `<<VolumeDisplay>>`.
//! 96472ac authors one bottom-anchored story:
//!
//! ```text
//! <<Volume>>   Volume Shadow
//! <<Volume>>   Volume
//! <<Title>>    Title
//! ```
//!
//! The rows here render the real wrap and locate the gold bands on the solid
//! acceptance art, so they measure the layout rather than the archive shape:
//!
//!   * the volume line stays above the first title line for one-line and
//!     two-line titles, and moves up with the extra title line;
//!   * the title sits evenly between the volume line and the author line, and
//!     the last title line and the author line keep their baseline gap;
//!   * the volume text stays vector/extractable;
//!   * a design created from the regressed `244d404` starter overlaps, and
//!     Reset to Default repairs it.
//!
//! The wraps need the real `designcraft-cli` and fixtures from
//! `scripts/designcraft-design-library-fixture.py`
//! (`COVER_DESIGN_FIXTURE_DIR`, default `/tmp/opencode/dc-designs`).
//!
//! The repair row also needs the old starter:
//!
//! ```text
//! git show 244d404:iriebook/resources/cover-starter.designcraft \
//!   > /tmp/opencode/regressed-starter.designcraft
//! ```
//!
//! Run:
//! ```text
//! COVER_REGRESSED_STARTER=/tmp/opencode/regressed-starter.designcraft \
//! COVER_VOLUME_TITLE_EVIDENCE=/tmp/opencode/volume-title-evidence \
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test cover_starter_volume_title_acceptance \
//!   -- --ignored --test-threads=1
//! ```

use iriebook::managers::cover_workflow::CoverWorkflow;
use iriebook::utilities::cover_starter;
use iriebook::utilities::hash::sha256_hex_bytes;
use iriebook_ui_common::cover_composition::production_workflow;
use iriebook_ui_common::cover_designs_panel::{designs_state, reset_design};
use iriebook_ui_common::cover_panel::{CoverSetupInput, associate_design, export_wrap, save_setup};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const TITLE_RGB: (u8, u8, u8) = (251, 200, 61);
const TITLE_TOLERANCE: u8 = 10;
const VOLUME_RGB: (u8, u8, u8) = (231, 176, 34);
const VOLUME_TOLERANCE: u8 = 8;
const MIN_ROW_PIXELS: usize = 6;
/// The front trim starts at 486 pt on the wrap; spine text stays left of it.
const FRONT_X_PT: f64 = 486.0;
const WRAP_WIDTH_PT: f64 = 936.0;

fn fixture_dir() -> PathBuf {
    std::env::var("COVER_DESIGN_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opencode/dc-designs"))
}

fn fixture(name: &str) -> PathBuf {
    fixture_dir().join(name)
}

fn workflow_for(workspace: &Path) -> CoverWorkflow {
    production_workflow(workspace)
}

fn install_starter(workspace: &Path, name: &str) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../iriebook/resources/cover-starter.designcraft");
    install_design_file(workspace, name, &source);
}

fn install_design_file(workspace: &Path, name: &str, source: &Path) {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::copy(
        source,
        workspace
            .join("designs")
            .join(format!("{name}.designcraft")),
    )
    .unwrap();
}

fn design_path(workspace: &Path, name: &str) -> PathBuf {
    workspace
        .join("designs")
        .join(format!("{name}.designcraft"))
}

fn setup_input() -> CoverSetupInput {
    CoverSetupInput {
        binding: "perfect_bound".into(),
        printer: "Synthetic printer".into(),
        interior_paper: "Cream 80".into(),
        cover_stock: "Matte 300".into(),
        cover_finish: "Matte".into(),
        trim_width_mm: "152.4".into(),
        trim_height_mm: "228.6".into(),
        bleed_mm: "3.175".into(),
        fold_safety_mm: "0.0".into(),
        minimum_spine_lettering_mm: "0.0".into(),
        spine_mode: "given".into(),
        spine_width_mm: "19.05".into(),
        thickness_per_page_mm: String::new(),
        leaf_caliper_mm: String::new(),
        allowance_mm: String::new(),
        page_count: Some("320".into()),
        use_front_artwork_on_wrap: false,
    }
}

/// Render the wrap for a book with `title` and a `CARTEA I` volume line.
fn render_wrap(
    workspace: &Path,
    design: &str,
    tag: &str,
    title: &str,
    cover_yaml: &str,
) -> (PathBuf, PathBuf) {
    let folder = workspace.join(tag);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manuscript.md"),
        "# One\n\nFirst.\n\n# Two\n\nSecond.\n",
    )
    .unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        format!("title: {title}\nauthor: Cover Acceptance\nlanguage: ro\n"),
    )
    .unwrap();
    fs::write(folder.join("cover.yaml"), cover_yaml).unwrap();
    fs::copy(fixture("book-front.jpg"), folder.join("cover-art.jpg")).unwrap();
    fs::copy(fixture("book-wrap.jpg"), folder.join("cover-wrap.jpg")).unwrap();

    let book = folder.join("manuscript.md");
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &book, design).unwrap();
    save_setup(&book, workspace, &setup_input()).unwrap();
    let exported = export_wrap(&workflow, &book, 320).unwrap();
    let wrap_path = PathBuf::from(exported.panel.last_export.expect("wrap export record").path);

    let evidence = std::env::var_os("COVER_VOLUME_TITLE_EVIDENCE").map(PathBuf::from);
    let pdf = match &evidence {
        Some(directory) => {
            fs::create_dir_all(directory).unwrap();
            let kept = directory.join(format!("{tag}.pdf"));
            fs::copy(&wrap_path, &kept).unwrap();
            kept
        }
        None => wrap_path,
    };
    (pdf, folder)
}

#[derive(Debug, Clone, Copy)]
struct Band {
    top_pt: f64,
    bottom_pt: f64,
}

/// Locate the horizontal bands carrying `colour` in the front panel.
///
/// The acceptance art is solid (magenta front, red/green wrap), so only the
/// gold type matches. Volume fill and the author fill are `Signature Gold`;
/// the title stroke is `Bright Gold`, which the tighter tolerance keeps apart.
fn bands(png: &Path, colour: (u8, u8, u8), tolerance: u8) -> Vec<Band> {
    let pixels = image::open(png).unwrap().to_rgb8();
    let scale = f64::from(pixels.width()) / WRAP_WIDTH_PT;
    let front_x = (FRONT_X_PT * scale).round() as u32;
    let mut rows = Vec::new();
    for y in 0..pixels.height() {
        let mut count = 0usize;
        for x in front_x..pixels.width() {
            let pixel = pixels.get_pixel(x, y);
            if pixel.0[0].abs_diff(colour.0) <= tolerance
                && pixel.0[1].abs_diff(colour.1) <= tolerance
                && pixel.0[2].abs_diff(colour.2) <= tolerance
            {
                count += 1;
            }
        }
        if count >= MIN_ROW_PIXELS {
            rows.push(y);
        }
    }
    let mut bands: Vec<Band> = Vec::new();
    let mut start = None;
    let mut previous = 0u32;
    for y in rows {
        match start {
            None => start = Some(y),
            Some(_) if y > previous + 2 => {
                bands.push(Band {
                    top_pt: f64::from(start.unwrap()) / scale,
                    bottom_pt: f64::from(previous) / scale,
                });
                start = Some(y);
            }
            Some(_) => {}
        }
        previous = y;
    }
    if let Some(start) = start {
        bands.push(Band {
            top_pt: f64::from(start) / scale,
            bottom_pt: f64::from(previous) / scale,
        });
    }
    bands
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

struct GoldLayout {
    volume: Band,
    titles: Vec<Band>,
    author: Band,
}

fn front_gold_layout(pdf: &Path, tag: &str) -> GoldLayout {
    let directory = tempfile::tempdir().unwrap();
    let png = rasterize(
        pdf,
        &directory.path().join(format!("cover-volume-title-{tag}")),
    );
    let volume_bands = bands(&png, VOLUME_RGB, VOLUME_TOLERANCE);
    assert!(
        volume_bands.len() >= 2,
        "{tag}: signature-gold bands for volume and author: {volume_bands:?}"
    );
    let titles = bands(&png, TITLE_RGB, TITLE_TOLERANCE);
    assert!(!titles.is_empty(), "{tag}: no title band found");
    GoldLayout {
        volume: volume_bands[0],
        titles,
        author: *volume_bands.last().unwrap(),
    }
}

#[derive(Debug)]
struct Word {
    text: String,
    y0: f64,
    y1: f64,
}

/// Extract the volume line from the wrap's text layer.
fn volume_words(pdf: &Path) -> Vec<Word> {
    let output = Command::new("pdftotext")
        .arg("-bbox")
        .arg(pdf)
        .arg("-")
        .output()
        .expect("pdftotext must run");
    assert!(output.status.success(), "pdftotext failed for {pdf:?}");
    let xml = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut words = Vec::new();
    let mut rest = xml.as_str();
    while let Some(start) = rest.find("<word ") {
        rest = &rest[start + 6..];
        let Some(end) = rest.find("</word>") else {
            break;
        };
        let block = &rest[..end];
        let (attributes, text) = block.split_once('>').expect("word tag closes");
        let attr = |name: &str| -> f64 {
            let needle = format!("{name}=\"");
            let value = attributes
                .find(&needle)
                .unwrap_or_else(|| panic!("word tag has {name}: {attributes}"));
            let start = value + needle.len();
            let end = attributes[start..].find('"').unwrap() + start;
            attributes[start..end].parse().unwrap()
        };
        if text == "CARTEA" || text == "I" {
            let x = attr("xMin");
            if x > FRONT_X_PT {
                words.push(Word {
                    text: text.to_string(),
                    y0: attr("yMin"),
                    y1: attr("yMax"),
                });
            }
        }
        rest = &rest[end + 7..];
    }
    assert!(
        words.iter().any(|word| word.text == "CARTEA"),
        "the volume line is not extractable: {words:?}"
    );
    assert!(
        words.iter().any(|word| word.text == "I"),
        "the volume number is not extractable: {words:?}"
    );
    words
}

fn assert_no_overlap(tag: &str, layout: &GoldLayout) {
    let first_title = layout.titles[0];
    assert!(
        layout.volume.bottom_pt + 2.0 < first_title.top_pt,
        "{tag}: the volume line must sit above the first title line without overlap: volume={:?}, first title={:?}",
        layout.volume,
        first_title
    );
}

/// Last title line and the author line keep their gap regardless of title length.
fn title_author_gap(layout: &GoldLayout) -> (f64, f64) {
    let last_title = layout.titles.last().unwrap();
    (last_title.top_pt, layout.author.top_pt - last_title.top_pt)
}

/// The visible space above the first title line and below the last one stays
/// balanced between the volume line and the author.
fn assert_title_gaps_are_balanced(tag: &str, layout: &GoldLayout) {
    let above = layout.titles[0].top_pt - layout.volume.bottom_pt;
    let below = layout.author.top_pt - layout.titles.last().unwrap().bottom_pt;
    assert!(
        (above - below).abs() <= 4.0,
        "{tag}: the title must sit evenly between volume and author: above={above:.1} pt, below={below:.1} pt"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn one_and_two_line_titles_keep_the_volume_above_the_title() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    install_starter(workspace, "fresh-starter");

    let (one_pdf, _) = render_wrap(
        workspace,
        "fresh-starter",
        "one-line",
        "Harbour",
        "Volume: CARTEA I\n",
    );
    let (two_pdf, _) = render_wrap(
        workspace,
        "fresh-starter",
        "two-line",
        "Harbour Ledger",
        "Volume: CARTEA I\n",
    );

    let one_words = volume_words(&one_pdf);
    let one = front_gold_layout(&one_pdf, "one-line");
    assert_eq!(one.titles.len(), 1, "one-line title: {:?}", one.titles);
    assert_no_overlap("one-line", &one);
    assert_title_gaps_are_balanced("one-line", &one);
    let (one_title_top, one_gap) = title_author_gap(&one);

    let two_words = volume_words(&two_pdf);
    let two = front_gold_layout(&two_pdf, "two-line");
    assert_eq!(two.titles.len(), 2, "two-line title: {:?}", two.titles);
    assert_no_overlap("two-line", &two);
    assert_title_gaps_are_balanced("two-line", &two);
    let (two_title_top, two_gap) = title_author_gap(&two);

    // The extra title line pushes the volume line up; the last title line and
    // the author stay where they were.
    let moved_up = one.volume.top_pt - two.volume.top_pt;
    assert!(
        (moved_up - 50.0).abs() <= 4.0,
        "the volume line must move up by about one title leading: {moved_up:.1} pt"
    );
    assert!(
        (one_title_top - two_title_top).abs() <= 2.0,
        "the last title baseline must not move: one={one_title_top:.1}, two={two_title_top:.1}"
    );
    assert!(
        (one_gap - two_gap).abs() <= 2.0,
        "the title-to-author gap must not change: one={one_gap:.1}, two={two_gap:.1}"
    );

    // Both volume lines remain text, not outlines only.
    for (tag, words) in [("one-line", &one_words), ("two-line", &two_words)] {
        let cartea = words.iter().find(|word| word.text == "CARTEA").unwrap();
        let roman = words.iter().find(|word| word.text == "I").unwrap();
        assert!(
            (cartea.y0 - roman.y0).abs() <= 1.0 && (cartea.y1 - roman.y1).abs() <= 1.0,
            "{tag}: the volume line is one line: {words:?}"
        );
    }
}

#[test]
#[ignore = "requires designcraft-cli, fixtures, and COVER_REGRESSED_STARTER"]
fn a_regressed_design_overlaps_and_reset_to_default_repairs_it() {
    let regressed =
        PathBuf::from(std::env::var("COVER_REGRESSED_STARTER").expect("COVER_REGRESSED_STARTER"));
    assert_ne!(
        fs::read(&regressed).unwrap(),
        cover_starter::template_bytes(),
        "the regression fixture must be the old starter"
    );
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    install_design_file(workspace, "legacy", &regressed);

    // One-line title: the volume line and the title are already apart.
    let legacy_fields = "VolumeDisplay: CARTEA I\nSideVolumeDisplay: I\n";
    let (old_one_pdf, _) = render_wrap(
        workspace,
        "legacy",
        "regressed-one",
        "Harbour",
        legacy_fields,
    );
    let old_one = front_gold_layout(&old_one_pdf, "regressed-one");
    assert_eq!(old_one.titles.len(), 1);
    assert_no_overlap("regressed one-line", &old_one);
    let old_title_top = old_one.titles[0].top_pt;

    // Two-line title: the separate fixed volume frame sits behind the title.
    let (old_two_pdf, _) = render_wrap(
        workspace,
        "legacy",
        "regressed-two",
        "Harbour Ledger",
        legacy_fields,
    );
    let old_two = front_gold_layout(&old_two_pdf, "regressed-two");
    assert_eq!(old_two.titles.len(), 2, "{:?}", old_two.titles);
    assert!(
        old_two.titles[0].top_pt < old_two.volume.bottom_pt,
        "the regression must show the title over the volume: volume={:?}, first title={:?}",
        old_two.volume,
        old_two.titles[0]
    );

    let state = reset_design(workspace, "legacy").unwrap();
    let starter = sha256_hex_bytes(cover_starter::template_bytes());
    assert_eq!(
        fs::read(design_path(workspace, "legacy")).unwrap(),
        cover_starter::template_bytes()
    );
    let row = state
        .designs
        .iter()
        .find(|row| row.name == "legacy")
        .unwrap();
    assert_eq!(row.sha256, starter);
    assert_eq!(designs_state(workspace).unwrap().designs[0].sha256, starter);

    // Re-rendering the repaired design: no overlap, balanced title gaps, and
    // the title sits lower than the pre-regression one-line layout.
    let standard_fields = "Volume: CARTEA I\nSideVolume: I\n";
    let (fixed_one_pdf, _) =
        render_wrap(workspace, "legacy", "fixed-one", "Harbour", standard_fields);
    let fixed_one = front_gold_layout(&fixed_one_pdf, "fixed-one");
    assert_eq!(fixed_one.titles.len(), 1);
    assert_no_overlap("fixed one-line", &fixed_one);
    assert_title_gaps_are_balanced("fixed one-line", &fixed_one);
    let fixed_title_top = fixed_one.titles[0].top_pt;
    assert!(
        fixed_title_top > old_title_top + 15.0,
        "reset must lower the last title line into its balanced position: old={old_title_top:.1}, fixed={fixed_title_top:.1}"
    );

    let (fixed_two_pdf, _) = render_wrap(
        workspace,
        "legacy",
        "fixed-two",
        "Harbour Ledger",
        standard_fields,
    );
    let fixed_two = front_gold_layout(&fixed_two_pdf, "fixed-two");
    assert_eq!(fixed_two.titles.len(), 2, "{:?}", fixed_two.titles);
    assert_no_overlap("fixed two-line", &fixed_two);
    assert_title_gaps_are_balanced("fixed two-line", &fixed_two);
    volume_words(&fixed_two_pdf);
}
