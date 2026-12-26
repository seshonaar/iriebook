//! Independent real-CLI acceptance for blurb inline-span colour and size.
//!
//! Renders the bundled starter through the production cover workflow and
//! inspects a real front PNG and wrap PDF. The wrap text layer verifies that
//! color, named colors, nested inheritance, emphasis combination, and point
//! sizes actually render; the master design bytes stay unchanged on front and
//! wrap renders (transient swatches live only in the staged render). Malformed
//! span markup fails with the paragraph number and leaves the last good export
//! intact. Ignored by default because it needs `designcraft-cli`, poppler tools,
//! starter fonts, and the generated fixtures:
//!
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test blurb_color_size_cli_acceptance \
//!   -- --ignored --test-threads=1
//! ```

use iriebook_ui_common::cover_composition::production_workflow;
use iriebook_ui_common::cover_panel::{
    CoverPanelFailure, CoverSetupInput, associate_design, export_wrap, preview_front, save_setup,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    let directory = std::env::var("COVER_DESIGN_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opencode/dc-designs"));
    directory.join(name)
}

fn starter() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../iriebook/resources/cover-starter.designcraft")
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

fn prepared_book(workspace: &Path) -> (PathBuf, PathBuf) {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    let design = workspace.join("designs/fresh-starter.designcraft");
    fs::copy(starter(), &design).unwrap();
    let folder = workspace.join("book");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manuscript.md"),
        "# One\n\nFirst synthetic chapter.\n",
    )
    .unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\n",
    )
    .unwrap();
    fs::copy(fixture("book-front.jpg"), folder.join("cover-art.jpg")).unwrap();
    fs::copy(fixture("book-wrap.jpg"), folder.join("cover-wrap.jpg")).unwrap();
    let manuscript = folder.join("manuscript.md");
    let workflow = production_workflow(workspace);
    associate_design(&workflow, &manuscript, "fresh-starter").unwrap();
    save_setup(&manuscript, workspace, &setup_input()).unwrap();
    (folder, manuscript)
}

fn with_blurb(folder: &Path, blurb: &str) {
    fs::write(folder.join("blurb.md"), blurb).unwrap();
}

fn export_wrap_pdf(
    workflow: &iriebook::managers::cover_workflow::CoverWorkflow,
    manuscript: &Path,
) -> PathBuf {
    let exported = export_wrap(workflow, manuscript, 320).expect("wrap export should render");
    PathBuf::from(exported.panel.last_export.expect("wrap export record").path)
}

fn keep_evidence(path: &Path, name: &str) {
    let Ok(directory) = std::env::var("BLURB_COLOR_SIZE_EVIDENCE") else {
        return;
    };
    fs::create_dir_all(&directory).unwrap();
    fs::copy(path, Path::new(&directory).join(name)).unwrap();
}

#[derive(Debug, Clone)]
struct TextRun {
    text: String,
    color: String,
    size: f64,
    bold: bool,
    italic: bool,
}

fn xml_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_string())
}

fn strip_tags(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut inside = false;
    for character in value.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => text.push(character),
            _ => {}
        }
    }
    text
}

fn pdf_text_runs(pdf: &Path) -> Vec<TextRun> {
    let output = Command::new("pdftohtml")
        .args(["-i", "-xml", "-stdout"])
        .arg(pdf)
        .output()
        .expect("pdftohtml must run");
    assert!(
        output.status.success(),
        "pdftohtml failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let xml = String::from_utf8_lossy(&output.stdout).into_owned();
    let mut specs: BTreeMap<String, (String, f64)> = BTreeMap::new();
    for line in xml.lines() {
        let line = line.trim();
        if line.starts_with("<fontspec") {
            if let (Some(id), Some(color), Some(size)) = (
                xml_attr(line, "id"),
                xml_attr(line, "color"),
                xml_attr(line, "size"),
            ) {
                specs.insert(id, (color, size.parse().unwrap()));
            }
        }
    }
    let mut runs = Vec::new();
    let mut rest = xml.as_str();
    while let Some(start) = rest.find("<text ") {
        rest = &rest[start + 6..];
        let Some(end) = rest.find("</text>") else {
            break;
        };
        let block = &rest[..end];
        let (tag, content) = block.split_once('>').expect("text tag closes");
        let font = xml_attr(tag, "font").expect("text tag names a font");
        let (color, size) = specs
            .get(&font)
            .unwrap_or_else(|| panic!("missing fontspec {font}: {tag}"))
            .clone();
        runs.push(TextRun {
            text: strip_tags(content),
            color,
            size,
            bold: content.contains("<b>"),
            italic: content.contains("<i>"),
        });
        rest = &rest[end + 7..];
    }
    assert!(!runs.is_empty(), "pdftohtml found no text in {pdf:?}");
    runs
}

fn run_containing<'a>(runs: &'a [TextRun], needle: &str) -> &'a TextRun {
    runs.iter()
        .find(|run| run.text.contains(needle))
        .unwrap_or_else(|| panic!("no rendered run contains {needle}: {runs:?}"))
}

fn assert_blurb_error(failure: &CoverPanelFailure, paragraph: &str, needle: &str) {
    assert_eq!(failure.code, "render_failed", "{}", failure.message);
    assert!(
        failure.message.contains("Blurb formatting"),
        "the error should name the field: {}",
        failure.message
    );
    assert!(
        failure.message.contains(paragraph),
        "the error should carry the paragraph number: {}",
        failure.message
    );
    assert!(
        failure.message.contains(needle),
        "the error should carry the problem: {}",
        failure.message
    );
}

fn parse_hex_color(color: &str) -> (i32, i32, i32) {
    let hex = color.trim_start_matches('#');
    assert_eq!(hex.len(), 6, "expected #rrggbb color, got {color:?}");
    (
        i32::from_str_radix(&hex[0..2], 16).unwrap(),
        i32::from_str_radix(&hex[2..4], 16).unwrap(),
        i32::from_str_radix(&hex[4..6], 16).unwrap(),
    )
}

/// The PDF is converted to CMYK and back by Poppler, so the reported RGB is
/// close to, not byte-identical with, the CSS color requested in the blurb.
fn assert_near_color(actual: &str, requested: &str, label: &str) {
    let actual_rgb = parse_hex_color(actual);
    let requested_rgb = parse_hex_color(requested);
    let distance = ((actual_rgb.0 - requested_rgb.0).pow(2)
        + (actual_rgb.1 - requested_rgb.1).pow(2)
        + (actual_rgb.2 - requested_rgb.2).pow(2)) as f64;
    assert!(
        distance.sqrt() <= 115.0,
        "{label}: rendered color {actual} should be near requested {requested} (distance {:.1})",
        distance.sqrt()
    );
}

fn assert_style(run: &TextRun, expected: &str) {
    let (r, g, b) = parse_hex_color(&run.color);
    match expected {
        "red" => assert!(
            r > g + 100 && r > b + 100,
            "expected a red run, got {} for {run:?}",
            run.color
        ),
        "blue" => assert!(
            b > r + 80 && b > g + 45,
            "expected a blue run, got {} for {run:?}",
            run.color
        ),
        "green" => assert!(
            g > r + 45 && g > b + 45,
            "expected a green run, got {} for {run:?}",
            run.color
        ),
        "gold" => assert!(
            r > 200 && g > 170 && b < 110,
            "expected a gold run, got {} for {run:?}",
            run.color
        ),
        other => panic!("unknown expected style {other}"),
    }
}

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR artwork"]
fn real_cli_front_and_wrap_render_blurb_color_and_size_without_master_swatches() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, manuscript) = prepared_book(workspace);
    with_blurb(
        &folder,
        "[left] PLAINBASE\n\
         [left] <span style=\"color: #cc0000; font-size: 24pt\">**REDBIG**</span> \
         <span style=\"color: #0000cc; font-size: 10pt\">BLUESMALL</span> \
         <span style=\"color: red\">REDNAME</span> \
         <span style=\"font-size: 30pt\">BIGONLY</span>\n\
         [left] <span style=\"color: #fbc83c; font-size: 16pt\">OUTER \
         <span style=\"color: #008000\">INNER</span> \
         <span style=\"font-size: 9pt\">INNERSMALL</span> BACK</span>",
    );

    let master = workspace.join("designs/fresh-starter.designcraft");
    let master_before = fs::read(&master).unwrap();
    let workflow = production_workflow(workspace);

    let front = preview_front(&workflow, &manuscript).unwrap();
    let front_path = PathBuf::from(&front.path);
    assert!(front_path.is_file(), "front preview PNG missing");
    assert_eq!((front.width_px, front.height_px), (864, 1296));
    keep_evidence(&front_path, "front-preview.png");
    assert_eq!(
        fs::read(&master).unwrap(),
        master_before,
        "front render must not modify the master design"
    );

    let wrap_path = export_wrap_pdf(&workflow, &manuscript);
    assert!(wrap_path.is_file(), "wrap export PDF missing");
    keep_evidence(&wrap_path, "wrap.pdf");
    assert_eq!(
        fs::read(&master).unwrap(),
        master_before,
        "wrap render must not modify the master design"
    );
    let entries: Vec<_> = fs::read_dir(workspace.join("designs"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["fresh-starter.designcraft".to_string()]);

    let runs = pdf_text_runs(&wrap_path);
    let plain = run_containing(&runs, "PLAINBASE");
    let red_big = run_containing(&runs, "REDBIG");
    let blue_small = run_containing(&runs, "BLUESMALL");
    let red_name = run_containing(&runs, "REDNAME");
    let big_only = run_containing(&runs, "BIGONLY");
    let outer = run_containing(&runs, "OUTER ");
    let inner = run_containing(&runs, "INNER");
    let inner_small = run_containing(&runs, "INNERSMALL");
    let back = run_containing(&runs, " BACK");

    // Colours actually render: hex colors, CSS name normalization, nested
    // inherited color, and size-only spans keeping the default fill.
    assert_style(plain, "gold");
    assert_style(red_big, "red");
    assert_style(blue_small, "blue");
    assert_style(red_name, "red");
    assert_style(big_only, "gold");
    assert_style(outer, "gold");
    assert_style(inner, "green");
    assert_style(inner_small, "gold");
    assert_style(back, "gold");
    assert_near_color(&red_big.color, "#cc0000", "REDBIG");
    assert_near_color(&blue_small.color, "#0000cc", "BLUESMALL");
    assert_near_color(&red_name.color, "#ff0000", "REDNAME (named red)");
    assert_near_color(&outer.color, "#fbc83c", "OUTER");
    assert_near_color(&inner.color, "#008000", "INNER");
    assert_ne!(red_big.color, plain.color);
    assert_ne!(blue_small.color, plain.color);
    assert_ne!(red_name.color, plain.color);
    assert_eq!(
        big_only.color, plain.color,
        "size-only inherits default fill"
    );
    assert_eq!(
        inner_small.color, outer.color,
        "size-only nested inherits color"
    );
    assert_eq!(back.color, outer.color, "color restored after nested span");
    assert_ne!(inner.color, outer.color, "nested color overrides outer");

    // Emphasis combines with span color/size.
    assert!(red_big.bold, "REDBIG must stay bold: {red_big:?}");
    assert!(!red_big.italic, "REDBIG must stay non-italic: {red_big:?}");

    // Font sizes actually render with the requested pt ratios (pdftohtml
    // reports a uniformly scaled integer size; compare ratios).
    let scale = red_big.size / 24.0;
    assert!(
        scale > 1.0,
        "rendered size scale should be positive: {scale}"
    );
    for (run, requested_pt, label) in [
        (red_big, 24.0, "REDBIG"),
        (blue_small, 10.0, "BLUESMALL"),
        (big_only, 30.0, "BIGONLY"),
        (outer, 16.0, "OUTER"),
        (inner_small, 9.0, "INNERSMALL"),
    ] {
        let expected = requested_pt * scale;
        assert!(
            (run.size - expected).abs() <= 0.8,
            "{label}: rendered size {} should be about {expected} for {requested_pt}pt: {run:?}",
            run.size
        );
    }
    assert_eq!(
        inner.size, outer.size,
        "nested color-only span inherits size"
    );
    assert_eq!(
        back.size, outer.size,
        "outer size restored after nested span"
    );
    assert_eq!(
        red_name.size, plain.size,
        "color-only span inherits the design's paragraph size"
    );
    assert!(red_big.size > plain.size);
    assert!(blue_small.size < plain.size);
    assert!(big_only.size > outer.size);
    assert!(inner_small.size < outer.size);
}

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR artwork"]
fn malformed_blurb_span_fails_with_paragraph_number_and_keeps_last_good_export() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, manuscript) = prepared_book(workspace);
    // Seed one good export first, then verify malformed markup does not replace it.
    with_blurb(
        &folder,
        "[left] Good first paragraph\n[left] Good second paragraph",
    );
    let workflow = production_workflow(workspace);
    let export_pdf = export_wrap_pdf(&workflow, &manuscript);
    let original_bytes = fs::read(&export_pdf).unwrap();
    let master = workspace.join("designs/fresh-starter.designcraft");
    let master_before = fs::read(&master).unwrap();

    with_blurb(
        &folder,
        "[left] A fine paragraph.\n[left] <span style=\"color: #12345\">bad token</span>.",
    );
    let failure = export_wrap(&workflow, &manuscript, 320).unwrap_err();
    assert_blurb_error(&failure, "paragraph 2", "color");
    assert_eq!(
        fs::read(&export_pdf).unwrap(),
        original_bytes,
        "a rejected render must not replace the last good export"
    );
    assert_eq!(fs::read(&master).unwrap(), master_before);

    let front_failure = preview_front(&workflow, &manuscript).unwrap_err();
    assert_blurb_error(&front_failure, "paragraph 2", "color");

    with_blurb(
        &folder,
        "[left] A fine paragraph.\n[left] <span style=\"font-size: 12px\">bad size</span>.",
    );
    let failure = export_wrap(&workflow, &manuscript, 320).unwrap_err();
    assert_blurb_error(&failure, "paragraph 2", "pt");
    assert_eq!(
        fs::read(&export_pdf).unwrap(),
        original_bytes,
        "malformed span markup must not replace the last good export"
    );
    assert_eq!(fs::read(&master).unwrap(), master_before);
}
