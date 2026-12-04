//! Native acceptance for cover rich-blurb formatting and the back-panel border.
//!
//! Runs real `designcraft-cli` renders through the production cover seam and
//! inspects the resulting PDFs with poppler (`pdftotext -bbox`, `pdffonts`,
//! `pdftoppm`). Ignored by default because it needs the CLI and the generated
//! design fixtures:
//!
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test cover_rich_blurb_acceptance \
//!   -- --ignored --test-threads=1
//! ```
//!
//! Coverage:
//! - mixed `[left]`/`[right]`/`[justify]` paragraphs plus `**bold**`/`*italic*`;
//! - markers stripped, paragraph edges measured from word bounding boxes;
//! - a long `[justify]` paragraph actually wraps, and a marker change stales a
//!   stored front preview while the front crop stays byte-identical;
//! - malformed markup fails with a paragraph number and writes no wrap;
//! - a fresh starter design draws no hairline around the back cover (live
//!   designs that still carry the old stroke are a reported caveat).

use iriebook::managers::cover_workflow::CoverWorkflow;
use iriebook::resource_access::cover_store::cover_root;
use iriebook_ui_common::cover_composition::production_workflow;
use iriebook_ui_common::cover_panel::{
    CoverPanelFailure, CoverPanelState, CoverSetupInput, associate_design, panel_state,
    preview_front, preview_wrap, save_setup,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

fn design_path(workspace: &Path, name: &str) -> PathBuf {
    workspace
        .join("designs")
        .join(format!("{name}.designcraft"))
}

fn give_front_art(folder: &Path) {
    fs::copy(fixture("book-front.jpg"), folder.join("cover-art.jpg")).unwrap();
}

fn give_wrap_art(folder: &Path) {
    fs::copy(fixture("book-wrap.jpg"), folder.join("cover-wrap.jpg")).unwrap();
}

fn book_folder(workspace: &Path, name: &str) -> PathBuf {
    let folder = workspace.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manuscript.md"),
        "# One\n\nFirst.\n\n# Two\n\nSecond.\n",
    )
    .unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\n",
    )
    .unwrap();
    folder
}

fn manuscript(folder: &Path) -> PathBuf {
    folder.join("manuscript.md")
}

fn base_input() -> CoverSetupInput {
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

/// Copy the bundled starter as a fresh workspace design. The starter's Blurb
/// frame is 342 x 560 pt, tall enough for a multi-paragraph proof.
fn install_starter(workspace: &Path, name: &str) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../iriebook/resources/cover-starter.designcraft");
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::copy(source, design_path(workspace, name)).unwrap();
}

/// A book on a fresh starter design, associated but with no setup yet.
fn prepared_book(root: &Path) -> (PathBuf, CoverWorkflow) {
    install_starter(root, "fresh-starter");
    let folder = book_folder(root, "book");
    give_front_art(&folder);
    give_wrap_art(&folder);
    let workflow = workflow_for(root);
    associate_design(&workflow, &manuscript(&folder), "fresh-starter").unwrap();
    (folder, workflow)
}

fn with_blurb(folder: &Path, blurb: &str) {
    fs::write(folder.join("blurb.md"), blurb).unwrap();
}

/// Optionally keep a rendered artifact for the acceptance record.
fn keep_evidence(path: &Path, name: &str) {
    let Ok(directory) = std::env::var("COVER_RICH_BLURB_EVIDENCE") else {
        return;
    };
    fs::create_dir_all(&directory).unwrap();
    fs::copy(path, Path::new(&directory).join(name)).unwrap();
}

fn saved_setup(folder: &Path, workspace: &Path) -> CoverPanelState {
    save_setup(&manuscript(folder), workspace, &base_input()).unwrap()
}

// ---- PDF probing ----

#[derive(Debug, Clone)]
struct Word {
    text: String,
    x0: f64,
    y0: f64,
    x1: f64,
}

#[derive(Debug, Clone)]
struct Line {
    y0: f64,
    x0: f64,
    x1: f64,
    text: String,
}

fn pdf_words(pdf: &Path) -> Vec<Word> {
    let output = Command::new("pdftotext")
        .arg("-bbox")
        .arg(pdf)
        .arg("-")
        .output()
        .expect("pdftotext must run");
    assert!(
        output.status.success(),
        "pdftotext failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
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
        words.push(Word {
            text: text.to_string(),
            x0: attr("xMin"),
            y0: attr("yMin"),
            x1: attr("xMax"),
        });
        rest = &rest[end + 7..];
    }
    assert!(!words.is_empty(), "pdftotext found no words in {pdf:?}");
    words
}

/// Keep only back-panel words in reading order. The starter's blurb frame ends
/// at x 387 pt plus the 9 pt bleed; the front panel starts beyond x 450.
fn back_words(words: &[Word]) -> Vec<&Word> {
    let mut back: Vec<&Word> = words.iter().filter(|word| word.x1 < 420.0).collect();
    back.sort_by(|a, b| {
        a.y0.partial_cmp(&b.y0)
            .unwrap()
            .then(a.x0.partial_cmp(&b.x0).unwrap())
    });
    back
}

fn paragraph_between<'a>(words: &[&'a Word], start: &str, next: &[&str]) -> Vec<&'a Word> {
    let index = words
        .iter()
        .position(|word| word.text == start)
        .unwrap_or_else(|| panic!("missing paragraph token {start}"));
    let mut end = words.len();
    for token in next {
        if let Some(offset) = words[index + 1..]
            .iter()
            .position(|word| word.text == *token)
        {
            end = end.min(index + 1 + offset);
        }
    }
    words[index..end].to_vec()
}

fn lines_of(words: &[&Word]) -> Vec<Line> {
    let mut sorted = words.to_vec();
    sorted.sort_by(|a, b| {
        a.y0.partial_cmp(&b.y0)
            .unwrap()
            .then(a.x0.partial_cmp(&b.x0).unwrap())
    });
    let mut lines: Vec<Line> = Vec::new();
    for word in sorted {
        match lines.last_mut() {
            Some(line) if (word.y0 - line.y0).abs() < 2.0 => {
                line.x0 = line.x0.min(word.x0);
                line.x1 = line.x1.max(word.x1);
                line.text.push(' ');
                line.text.push_str(&word.text);
            }
            _ => lines.push(Line {
                y0: word.y0,
                x0: word.x0,
                x1: word.x1,
                text: word.text.clone(),
            }),
        }
    }
    lines
}

fn assert_markers_stripped(words: &[&Word]) {
    let text = words
        .iter()
        .map(|word| word.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        !text.contains('[') && !text.contains(']') && !text.contains('*'),
        "the rendered blurb still carries markup: {text}"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn mixed_blurb_aligns_paragraphs_and_keeps_emphasis_in_the_wrap() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, workflow) = prepared_book(workspace);

    with_blurb(
        &folder,
        "[left] LEFTSTART the north wind carried a quiet promise across the valley while the old bell counted every deliberate breath\n\
         [right] RIGHTSTART the southern road bent toward the harbour where lanterns gathered the last light of the working day\n\
         [justify] JUSTSTART the river speaks in **boldcurrent** and *italiccurrent* while the ferryman measures the returning season",
    );
    saved_setup(&folder, workspace);

    let preview = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    keep_evidence(Path::new(&preview.path), "mixed-alignment-wrap.pdf");
    let words = pdf_words(Path::new(&preview.path));
    let back = back_words(&words);
    assert_markers_stripped(&back);

    let p1 = paragraph_between(&back, "LEFTSTART", &["RIGHTSTART", "JUSTSTART"]);
    let p2 = paragraph_between(&back, "RIGHTSTART", &["JUSTSTART"]);
    let p3 = paragraph_between(&back, "JUSTSTART", &[]);
    let lines1 = lines_of(&p1);
    let lines2 = lines_of(&p2);
    let lines3 = lines_of(&p3);
    assert!(lines1.len() >= 2, "P1 should wrap: {lines1:?}");
    assert!(lines2.len() >= 2, "P2 should wrap: {lines2:?}");
    assert!(lines3.len() >= 2, "P3 should wrap: {lines3:?}");

    let frame_left = lines1
        .iter()
        .chain(lines3.iter())
        .map(|line| line.x0)
        .fold(f64::MAX, f64::min);
    let frame_right = lines2
        .iter()
        .chain(lines3.iter())
        .map(|line| line.x1)
        .fold(f64::MIN, f64::max);

    for line in &lines1 {
        assert!(
            (line.x0 - frame_left).abs() <= 2.0,
            "P1 must keep a straight left edge: {line:?}"
        );
    }
    assert!(
        lines1.iter().any(|line| line.x1 < frame_right - 12.0),
        "P1 must be ragged on the right: {lines1:?}"
    );

    for line in &lines2 {
        assert!(
            (line.x1 - frame_right).abs() <= 2.0,
            "P2 must keep a straight right edge: {line:?}"
        );
    }
    assert!(
        lines2.iter().any(|line| line.x0 > frame_left + 12.0),
        "P2 must be ragged on the left: {lines2:?}"
    );

    let (justified, last) = lines3.split_at(lines3.len() - 1);
    for line in justified {
        assert!(
            (line.x0 - frame_left).abs() <= 2.0 && (line.x1 - frame_right).abs() <= 2.0,
            "justified lines must reach both edges: {line:?}"
        );
    }
    assert!(
        last[0].x1 < frame_right - 12.0,
        "the justified last line must stay short: {last:?}"
    );

    let fonts = pdf_fonts(Path::new(&preview.path));
    assert!(
        fonts.contains("Bold"),
        "the wrap must embed a bold face: {fonts}"
    );
    assert!(
        fonts.contains("Italic"),
        "the wrap must embed an italic face: {fonts}"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_long_justified_paragraph_wraps_and_a_marker_change_stales_the_front_preview() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, workflow) = prepared_book(workspace);

    let plain_but_long = "The harbour ledger remembers every vessel that waited for the morning tide, and the clerk writes each name in a careful hand so that no arrival is lost between one season and the next, and the pages keep their patient order while the lamps burn low above the desk, and then the clerk closes the ledger for the night.";
    with_blurb(&folder, &format!("[justify] {plain_but_long}"));
    saved_setup(&folder, workspace);

    let before = preview_front(&workflow, &manuscript(&folder)).unwrap();
    keep_evidence(Path::new(&before.path), "long-justify-front-before.png");
    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    keep_evidence(Path::new(&wrap.path), "long-justify-wrap.pdf");
    let words = pdf_words(Path::new(&wrap.path));
    let back = back_words(&words);
    assert_markers_stripped(&back);
    let lines = lines_of(&back);
    assert!(
        lines.len() >= 3,
        "a long justified paragraph must wrap over several lines: {lines:?}"
    );
    let frame_left = lines.iter().map(|line| line.x0).fold(f64::MAX, f64::min);
    let frame_right = lines.iter().map(|line| line.x1).fold(f64::MIN, f64::max);
    let (justified, last) = lines.split_at(lines.len() - 1);
    for line in justified {
        assert!(
            (line.x0 - frame_left).abs() <= 2.0 && (line.x1 - frame_right).abs() <= 2.0,
            "every non-last justified line must reach both edges: {line:?}"
        );
    }
    assert!(
        last[0].x1 < frame_right - 12.0,
        "the last justified line stays short: {last:?}"
    );

    assert!(
        !panel_state(&manuscript(&folder), workspace)
            .unwrap()
            .preview_stale,
        "the fresh front preview matches its record"
    );

    // Changing only the paragraph marker changes the raw blurb digest.
    with_blurb(&folder, &format!("[right] {plain_but_long}"));
    assert!(
        panel_state(&manuscript(&folder), workspace)
            .unwrap()
            .preview_stale,
        "a marker change must stale the stored front preview"
    );

    let after = preview_front(&workflow, &manuscript(&folder)).unwrap();
    keep_evidence(Path::new(&after.path), "long-justify-front-after.png");
    assert_eq!(
        (after.width_px, after.height_px),
        (before.width_px, before.height_px)
    );
    assert_eq!(
        after.content_sha256, before.content_sha256,
        "back-blurb formatting must not change the EPUB front crop"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn malformed_blurb_markup_fails_with_a_paragraph_number_and_writes_no_wrap() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, workflow) = prepared_book(workspace);
    saved_setup(&folder, workspace);

    let wrap_preview = cover_root(&manuscript(&folder))
        .join("previews")
        .join("wrap-preview.pdf");
    let wrap_export = cover_root(&manuscript(&folder))
        .join("exports")
        .join("wrap.pdf");
    assert!(!wrap_preview.exists());
    assert!(!wrap_export.exists());

    with_blurb(&folder, "[left] A fine paragraph.\n[rigth] A typo marker.");
    let failure = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap_err();
    assert_blurb_error(&failure, "paragraph 2", "[rigth]");
    assert!(
        !wrap_preview.exists(),
        "a rejected preview must not publish a partial wrap"
    );

    with_blurb(
        &folder,
        "[left] A fine paragraph.\n**open bold on the second line",
    );
    let failure = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap_err();
    assert_blurb_error(&failure, "paragraph 2", "unmatched");
    assert!(
        !wrap_preview.exists(),
        "an unmatched emphasis must not publish a partial wrap"
    );
    assert!(
        !wrap_export.exists(),
        "malformed markup must not reach the wrap export"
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
        "the error should carry the marker: {}",
        failure.message
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn a_fresh_starter_wrap_has_no_hairline_around_the_back_cover() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, workflow) = prepared_book(workspace);
    with_blurb(&folder, "[justify] A short fresh-starter blurb.");
    saved_setup(&folder, workspace);

    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    keep_evidence(Path::new(&wrap.path), "fresh-starter-wrap.pdf");
    let raster = rasterize(
        Path::new(&wrap.path),
        &root.path().join("starter-wrap"),
        150,
    );
    let pixels = image::open(&raster).unwrap().to_rgb8();
    assert!(
        dark_back_edge(&pixels, back_edge_px(Path::new(&wrap.path), &pixels)).is_none(),
        "a fresh starter must not draw a hairline around the back cover"
    );

    // Negative control for the detector and the live-design caveat: the
    // fixture designs still carry the old 1 pt black back-panel stroke.
    install_fixture(workspace, "BOTH_SLOTS");
    let old_folder = book_folder(workspace, "old-stroke-book");
    give_front_art(&old_folder);
    give_wrap_art(&old_folder);
    with_blurb(&old_folder, "[justify] A short legacy blurb.");
    associate_design(&workflow, &manuscript(&old_folder), "BOTH_SLOTS").unwrap();
    saved_setup(&old_folder, workspace);
    let old_wrap = preview_wrap(&workflow, &manuscript(&old_folder), 320).unwrap();
    keep_evidence(Path::new(&old_wrap.path), "old-stroke-fixture-wrap.pdf");
    let old_raster = rasterize(
        Path::new(&old_wrap.path),
        &root.path().join("old-wrap"),
        150,
    );
    let old_pixels = image::open(&old_raster).unwrap().to_rgb8();
    assert!(
        dark_back_edge(
            &old_pixels,
            back_edge_px(Path::new(&old_wrap.path), &old_pixels)
        )
        .is_some(),
        "the detector must see the old stroke that live designs still carry"
    );
}

fn back_edge_px(pdf: &Path, pixels: &image::RgbImage) -> u32 {
    let scale = f64::from(pixels.width()) / pdf_media_width_pt(pdf);
    // The back panel starts at the bleed; a hairline would sit on that edge.
    (3.175 * scale * 72.0 / 25.4).round() as u32
}

/// The first dark pixel near the back-cover left or top edge, if any. A black
/// hairline survives as a dark pixel; flat artwork and paper do not.
fn dark_back_edge(pixels: &image::RgbImage, edge: u32) -> Option<(u32, u32)> {
    let height = pixels.height();
    let width = pixels.width();
    for y in [height / 4, height / 2, height * 3 / 4] {
        for x in edge.saturating_sub(4)..=edge + 4 {
            let pixel = pixels.get_pixel(x, y);
            if pixel.0.iter().copied().max().unwrap() <= 110 {
                return Some((x, y));
            }
        }
    }
    for x in [width / 6, width / 3] {
        for y in edge.saturating_sub(4)..=edge + 4 {
            let pixel = pixels.get_pixel(x, y);
            if pixel.0.iter().copied().max().unwrap() <= 110 {
                return Some((x, y));
            }
        }
    }
    None
}

fn install_fixture(workspace: &Path, fixture_name: &str) {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::copy(
        fixture(&format!("{fixture_name}.designcraft")),
        design_path(workspace, fixture_name),
    )
    .unwrap();
}

fn pdf_fonts(pdf: &Path) -> String {
    let output = Command::new("pdffonts")
        .arg(pdf)
        .output()
        .expect("pdffonts must run");
    assert!(
        output.status.success(),
        "pdffonts failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn pdf_media_width_pt(pdf: &Path) -> f64 {
    let output = Command::new("pdfinfo")
        .args(["-box"])
        .arg(pdf)
        .output()
        .expect("pdfinfo must run");
    let text = String::from_utf8_lossy(&output.stdout);
    let media: Vec<f64> = text
        .lines()
        .find(|line| line.starts_with("MediaBox:"))
        .expect("MediaBox line")
        .split_whitespace()
        .filter_map(|token| token.parse().ok())
        .collect();
    assert_eq!(media.len(), 4, "MediaBox must have four numbers");
    media[2] - media[0]
}

fn rasterize(pdf: &Path, prefix: &Path, dpi: u32) -> PathBuf {
    let output = Command::new("pdftoppm")
        .args(["-png", "-r", &dpi.to_string(), "-singlefile"])
        .arg(pdf)
        .arg(prefix)
        .output()
        .expect("pdftoppm must run");
    assert!(
        output.status.success(),
        "pdftoppm failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    prefix.with_extension("png")
}
