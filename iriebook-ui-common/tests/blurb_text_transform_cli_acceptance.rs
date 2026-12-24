//! Independent real-CLI acceptance for blurb text-transform spans.
//!
//! Drives the bundled starter through the production cover workflow, renders a
//! real front PNG and wrap PDF, and checks the transformed case in the PDF's
//! extracted text and styled runs. Also verifies nested restore, combination
//! with colour/size/bold, that transform-only spans add no styling, that the
//! master design is unchanged, and that malformed text-transform markup fails
//! with its paragraph number while preserving the last good preview.
//!
//! Run:
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test blurb_text_transform_cli_acceptance \
//!   -- --ignored --test-threads=1
//! ```

use iriebook::resource_access::cover_store::cover_root;
use iriebook_ui_common::cover_composition::production_workflow;
use iriebook_ui_common::cover_panel::{
    CoverPanelFailure, CoverSetupInput, associate_design, preview_front, preview_wrap, save_setup,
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

fn keep_evidence(path: &Path, name: &str) {
    let Ok(directory) = std::env::var("BLURB_TEXT_TRANSFORM_EVIDENCE") else {
        return;
    };
    fs::create_dir_all(&directory).unwrap();
    fs::copy(path, Path::new(&directory).join(name)).unwrap();
}

fn pdf_text(pdf: &Path) -> String {
    let output = Command::new("pdftotext")
        .arg(pdf)
        .arg("-")
        .output()
        .expect("pdftotext must run");
    assert!(
        output.status.success(),
        "pdftotext failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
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

fn parse_hex_color(color: &str) -> (i32, i32, i32) {
    let hex = color.trim_start_matches('#');
    assert_eq!(hex.len(), 6, "expected #rrggbb color, got {color:?}");
    (
        i32::from_str_radix(&hex[0..2], 16).unwrap(),
        i32::from_str_radix(&hex[2..4], 16).unwrap(),
        i32::from_str_radix(&hex[4..6], 16).unwrap(),
    )
}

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

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR artwork"]
fn real_cli_wrap_renders_transformed_case_nested_restore_and_combined_styles() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, manuscript) = prepared_book(workspace);
    with_blurb(
        &folder,
        "[left] <span style=\"text-transform: uppercase\">upper words straße</span>\n\
         [left] <span style=\"text-transform: lowercase\">LOWER WORDS</span> plain\n\
         [left] <span style=\"text-transform: capitalize\">hello-world it's 1st</span>\n\
         [left] <span style=\"text-transform: lowercase\">Outer \
         <span style=\"text-transform: uppercase\">Inner \
         <span style=\"text-transform: none\">KeepCase</span> Back</span> Tail</span>\n\
         [left] **<span style=\"color: #cc0000; font-size: 24pt; text-transform: uppercase\">loud red</span>** \
         tail <span style=\"color: #0000cc; text-transform: capitalize\">blue word</span>",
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

    let wrap = preview_wrap(&workflow, &manuscript, 320).unwrap();
    let wrap_path = PathBuf::from(&wrap.path);
    assert!(wrap_path.is_file(), "wrap preview PDF missing");
    keep_evidence(&wrap_path, "wrap-preview.pdf");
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

    // The rendered PDF actually contains the transformed text, including
    // Unicode uppercase expansion, capitalize punctuation rules, nested
    // override/restore, and case combined with colour/size/bold.
    let normalized = pdf_text(&wrap_path)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for expected in [
        "UPPER WORDS STRASSE",
        "lower words plain",
        "Hello-World It's 1st",
        "outer INNER KeepCase BACK tail",
        "LOUD RED tail Blue Word",
    ] {
        assert!(
            normalized.contains(expected),
            "rendered wrap text must contain {expected:?}: {normalized}"
        );
    }
    assert!(
        !normalized.contains("upper words"),
        "uppercase transform must not leave lowercase source text: {normalized}"
    );
    assert!(
        !normalized.contains("LOWER WORDS"),
        "lowercase transform must not leave uppercase source text: {normalized}"
    );

    let runs = pdf_text_runs(&wrap_path);

    // Transform-only spans change the characters but not the design's default
    // fill/size (no formatting commands are needed).
    let plain = run_containing(&runs, "plain");
    let upper = run_containing(&runs, "UPPER WORDS STRASSE");
    assert_eq!(upper.color, plain.color, "uppercase run keeps default fill");
    assert_eq!(upper.size, plain.size, "uppercase run keeps default size");
    let lower = run_containing(&runs, "lower words");
    assert_eq!(lower.color, plain.color, "lowercase run keeps default fill");
    assert_eq!(lower.size, plain.size, "lowercase run keeps default size");
    assert_eq!(upper.bold, plain.bold);
    assert_eq!(upper.italic, plain.italic);

    // Colour/size/bold still apply to the transformed characters.
    let loud = run_containing(&runs, "LOUD RED");
    assert!(loud.bold, "LOUD RED must stay bold: {loud:?}");
    assert!(!loud.italic, "LOUD RED must stay non-italic: {loud:?}");
    assert_near_color(&loud.color, "#cc0000", "LOUD RED");
    let scale = loud.size / 24.0;
    assert!(
        scale > 1.0,
        "rendered size scale should be positive: {scale}"
    );
    assert!(
        (loud.size - 24.0 * scale).abs() <= 0.8,
        "LOUD RED must render at the 24pt span size: {loud:?}"
    );
    let blue = run_containing(&runs, "Blue Word");
    assert_near_color(&blue.color, "#0000cc", "Blue Word");
    assert_eq!(
        blue.size, plain.size,
        "color/capitalize-only run keeps default size"
    );
    assert_ne!(blue.color, plain.color);
}

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR artwork"]
fn malformed_text_transform_fails_with_paragraph_and_preserves_last_good_preview() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, manuscript) = prepared_book(workspace);
    with_blurb(
        &folder,
        "[left] Good first paragraph\n[left] Good second paragraph",
    );
    let workflow = production_workflow(workspace);
    let first = preview_wrap(&workflow, &manuscript, 320).unwrap();
    let preview_pdf = PathBuf::from(&first.path);
    let original_bytes = fs::read(&preview_pdf).unwrap();
    let master = workspace.join("designs/fresh-starter.designcraft");
    let master_before = fs::read(&master).unwrap();

    with_blurb(
        &folder,
        "[left] A fine paragraph.\n[left] <span style=\"text-transform: shout\">bad case</span>.",
    );
    let failure = preview_wrap(&workflow, &manuscript, 320).unwrap_err();
    assert_blurb_error(&failure, "paragraph 2", "text-transform");
    assert_eq!(
        fs::read(&preview_pdf).unwrap(),
        original_bytes,
        "a rejected render must not replace the last good preview"
    );
    assert_eq!(fs::read(&master).unwrap(), master_before);

    let front_failure = preview_front(&workflow, &manuscript).unwrap_err();
    assert_blurb_error(&front_failure, "paragraph 2", "text-transform");

    with_blurb(
        &folder,
        "[left] A fine paragraph.\n[left] <span style=\"text-transform: uppercase; \
         text-transform: lowercase\">repeated case</span>.",
    );
    let failure = preview_wrap(&workflow, &manuscript, 320).unwrap_err();
    assert_blurb_error(&failure, "paragraph 2", "repeats");
    assert_eq!(
        fs::read(&preview_pdf).unwrap(),
        original_bytes,
        "repeated text-transform must not replace the last good preview"
    );

    assert!(
        !cover_root(&manuscript).join("exports/wrap.pdf").exists(),
        "malformed text-transform markup must not export a wrap"
    );
    assert_eq!(fs::read(&master).unwrap(), master_before);
}
