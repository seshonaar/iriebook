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
use std::collections::BTreeMap;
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
///
/// A styled run can share a visual line while reporting a baseline a hair
/// different from the paragraph start (for example y=161.0 vs y=161.00001).
/// Cluster by baseline within a small tolerance first, then order each cluster
/// by x, so the paragraph start stays ahead of its own bold/italic run.
fn back_words(words: &[Word]) -> Vec<&Word> {
    let mut back: Vec<&Word> = words.iter().filter(|word| word.x1 < 420.0).collect();
    back.sort_by(|a, b| a.y0.partial_cmp(&b.y0).unwrap());
    let mut ordered = Vec::with_capacity(back.len());
    let mut index = 0;
    while index < back.len() {
        let baseline = back[index].y0;
        let mut end = index + 1;
        while end < back.len() && (back[end].y0 - baseline).abs() <= 2.0 {
            end += 1;
        }
        let mut line = back[index..end].to_vec();
        line.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap());
        ordered.extend(line);
        index = end;
    }
    ordered
}

#[test]
fn a_styled_run_with_a_slightly_different_baseline_stays_on_its_paragraph_line() {
    // Mirrors the real PDF where JUSTSTART sits at y=161.00001 and its bold run
    // at y=161.00000; a plain y-then-x sort would put the run before the start.
    let words = vec![
        Word {
            text: "JUSTSTART".into(),
            x0: 54.0,
            y0: 161.000_01,
            x1: 122.15,
        },
        Word {
            text: "boldcurrent".into(),
            x0: 281.48,
            y0: 161.0,
            x1: 361.41,
        },
        Word {
            text: "and".into(),
            x0: 372.31,
            y0: 161.0,
            x1: 396.0,
        },
    ];

    let back = back_words(&words);
    let paragraph = paragraph_between(&back, "JUSTSTART", &[]);
    let lines = lines_of(&paragraph);

    assert_eq!(lines.len(), 1, "one visual line: {lines:?}");
    assert!(lines[0].text.starts_with("JUSTSTART"), "{lines:?}");
    assert!(lines[0].text.contains("boldcurrent"), "{lines:?}");
    assert!(lines[0].text.contains("and"), "{lines:?}");
}

#[test]
#[ignore = "set COVER_RICH_BLURB_PROOF_PDF to an external mixed-alignment wrap"]
fn an_external_proof_pdf_keeps_a_bold_run_on_its_paragraph_line() {
    let pdf = PathBuf::from(
        std::env::var("COVER_RICH_BLURB_PROOF_PDF").expect("COVER_RICH_BLURB_PROOF_PDF"),
    );
    let words = pdf_words(&pdf);
    let back = back_words(&words);
    let paragraph = paragraph_between(&back, "JUSTSTART", &[]);
    let lines = lines_of(&paragraph);
    assert_eq!(lines.len(), 3, "the justified paragraph wraps: {lines:?}");
    assert!(lines[0].text.contains("JUSTSTART"), "{lines:?}");
    assert!(lines[0].text.contains("boldcurrent"), "{lines:?}");
    assert!(lines[0].text.contains("and"), "{lines:?}");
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
    sorted.sort_by(|a, b| a.y0.partial_cmp(&b.y0).unwrap());
    let mut lines = Vec::new();
    let mut index = 0;
    while index < sorted.len() {
        let baseline = sorted[index].y0;
        let mut end = index + 1;
        while end < sorted.len() && (sorted[end].y0 - baseline).abs() <= 2.0 {
            end += 1;
        }
        let mut line_words = sorted[index..end].to_vec();
        line_words.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap());
        lines.push(Line {
            y0: baseline,
            x0: line_words.first().unwrap().x0,
            x1: line_words
                .iter()
                .map(|word| word.x1)
                .fold(f64::MIN, f64::max),
            text: line_words
                .iter()
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        });
        index = end;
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

#[derive(Debug, Clone)]
struct TextRun {
    text: String,
    color: String,
    bold: bool,
    italic: bool,
}

/// Text runs with the colour `pdftohtml` reports for their fontspec. The image
/// conversion is disabled so the probe writes nothing beside the PDF.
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

    let mut font_colors: BTreeMap<String, String> = BTreeMap::new();
    for line in xml.lines() {
        let line = line.trim();
        if line.starts_with("<fontspec") {
            if let (Some(id), Some(color)) = (xml_attr(line, "id"), xml_attr(line, "color")) {
                font_colors.insert(id, color);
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
        let color = font_colors
            .get(&font)
            .unwrap_or_else(|| panic!("missing fontspec {font}: {tag}"))
            .clone();
        runs.push(TextRun {
            text: strip_tags(content),
            color,
            bold: content.contains("<b>"),
            italic: content.contains("<i>"),
        });
        rest = &rest[end + 7..];
    }
    assert!(!runs.is_empty(), "pdftohtml found no text in {pdf:?}");
    runs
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

fn blurb_run<'a>(runs: &'a [TextRun], needle: &str) -> &'a TextRun {
    runs.iter()
        .find(|run| run.text.contains(needle))
        .unwrap_or_else(|| panic!("no rendered run contains {needle}"))
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn the_blurb_outline_is_dark_gold_over_its_bright_gold_fill() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, workflow) = prepared_book(workspace);
    with_blurb(
        &folder,
        "[justify] STROKESTART the river speaks in **boldstroke** and *italicstroke* while the ferryman measures the returning season",
    );
    saved_setup(&folder, workspace);

    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    keep_evidence(Path::new(&wrap.path), "dark-gold-stroke-wrap.pdf");
    let words = pdf_words(Path::new(&wrap.path));
    let back = back_words(&words);
    assert_markers_stripped(&back);

    let (min_x, min_y, max_x, max_y) = back.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(min_x, min_y, max_x, max_y), word| {
            (
                min_x.min(word.x0),
                min_y.min(word.y0),
                max_x.max(word.x1),
                max_y.max(word.y0 + 20.0),
            )
        },
    );

    let raster = rasterize(Path::new(&wrap.path), &root.path().join("stroke-wrap"), 300);
    let pixels = image::open(&raster).unwrap().to_rgb8();
    let scale = f64::from(pixels.width()) / pdf_media_width_pt(Path::new(&wrap.path));
    let x0 = ((min_x - 2.0) * scale).floor().max(0.0) as u32;
    let y0 = ((min_y - 2.0) * scale).floor().max(0.0) as u32;
    let x1 = (((max_x + 2.0) * scale).ceil() as u32).min(pixels.width() - 1);
    let y1 = (((max_y + 2.0) * scale).ceil() as u32).min(pixels.height() - 1);

    let mut fill = 0usize;
    let mut outline = 0usize;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let [r, g, b] = pixels.get_pixel(x, y).0;
            if r >= 230 && g >= 180 && b <= 100 {
                fill += 1;
            } else if (90..=185).contains(&r) && (40..=135).contains(&g) && b <= 80 {
                outline += 1;
            }
        }
    }

    assert!(
        fill > 100,
        "the Bright Gold fill must stay visible, found {fill} fill pixels"
    );
    assert!(
        outline > 50,
        "the Dark Gold outline must be visible around the glyphs, found {outline} outline pixels"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn the_blurb_wears_the_title_gold_in_regular_bold_and_italic_runs() {
    // Bright Gold is the starter's Title stroke swatch; the shipped starter
    // paints the Back Blurb with the same swatch. Poppler reports it as
    // #fbc83c after colour management (the outlined Title itself renders as a
    // lighter outline tone, so the swatch value is the contract here).
    const GOLD: &str = "#fbc83c";
    const OLD_IVORY: &str = "#ded4bb";

    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, workflow) = prepared_book(workspace);
    with_blurb(
        &folder,
        "[left] LEFTSTART the north wind carried a quiet promise across the valley\n\
         [right] RIGHTSTART the southern road bent toward the harbour where lanterns gathered\n\
         [justify] JUSTSTART the river speaks in **boldcurrent** and *italiccurrent* while the ferryman measures the returning season",
    );
    saved_setup(&folder, workspace);

    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    keep_evidence(Path::new(&wrap.path), "gold-blurb-wrap.pdf");
    let runs = pdf_text_runs(Path::new(&wrap.path));

    for needle in [
        "LEFTSTART",
        "RIGHTSTART",
        "JUSTSTART",
        "boldcurrent",
        "italiccurrent",
    ] {
        let run = blurb_run(&runs, needle);
        assert_eq!(
            run.color, GOLD,
            "the blurb run {needle} must keep the Bright Gold fill: {run:?}"
        );
        assert_ne!(
            run.color, OLD_IVORY,
            "the blurb must no longer render in the old ivory"
        );
    }
    assert!(
        blurb_run(&runs, "boldcurrent").bold,
        "boldcurrent must be a bold run"
    );
    assert!(
        blurb_run(&runs, "italiccurrent").italic,
        "italiccurrent must be an italic run"
    );

    // Markers are still stripped and the justified paragraph still justifies.
    for run in &runs {
        if ["LEFTSTART", "RIGHTSTART", "JUSTSTART"]
            .iter()
            .any(|token| run.text.contains(token))
        {
            assert!(
                !run.text.contains('[') && !run.text.contains(']') && !run.text.contains('*'),
                "markers survive in {run:?}"
            );
        }
    }
    let words = pdf_words(Path::new(&wrap.path));
    let back = back_words(&words);
    let justified = paragraph_between(&back, "JUSTSTART", &[]);
    let lines = lines_of(&justified);
    let frame_right = lines.iter().map(|line| line.x1).fold(f64::MIN, f64::max);
    assert!(
        lines.first().unwrap().x1 > frame_right - 2.0,
        "the justified paragraph still reaches the right edge: {lines:?}"
    );
    assert!(
        lines.last().unwrap().x1 < frame_right - 12.0,
        "the justified last line is still short: {lines:?}"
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
fn an_unmarked_blurb_uses_the_starter_justify_and_paragraph_gap() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, workflow) = prepared_book(workspace);

    // No markers: the starter's Back Blurb style (leftJustified, spaceAfter 8)
    // must justify every paragraph and open a visible gap between them.
    with_blurb(
        &folder,
        "DEFAULTONE the harbour ledger remembers every vessel that waited for the morning tide while the clerk wrote each name in a careful hand\n\
         DEFAULTTWO the pages keep their patient order through every season and the lamps burn low above the quiet desk while the rain begins\n\
         DEFAULTTHREE the last ferry leaves the pier and the clerk closes the ledger for the night",
    );
    saved_setup(&folder, workspace);

    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    keep_evidence(Path::new(&wrap.path), "default-justify-wrap.pdf");
    let words = pdf_words(Path::new(&wrap.path));
    let back = back_words(&words);
    assert_markers_stripped(&back);

    let p1 = paragraph_between(&back, "DEFAULTONE", &["DEFAULTTWO", "DEFAULTTHREE"]);
    let p2 = paragraph_between(&back, "DEFAULTTWO", &["DEFAULTTHREE"]);
    let p3 = paragraph_between(&back, "DEFAULTTHREE", &[]);
    let lines1 = lines_of(&p1);
    let lines2 = lines_of(&p2);
    let lines3 = lines_of(&p3);
    assert!(lines1.len() >= 2, "P1 should wrap: {lines1:?}");
    assert!(lines2.len() >= 2, "P2 should wrap: {lines2:?}");
    assert!(lines3.len() >= 2, "P3 should wrap: {lines3:?}");

    let frame_left = lines1
        .iter()
        .chain(lines2.iter())
        .chain(lines3.iter())
        .map(|line| line.x0)
        .fold(f64::MAX, f64::min);
    let frame_right = lines1
        .iter()
        .chain(lines2.iter())
        .chain(lines3.iter())
        .map(|line| line.x1)
        .fold(f64::MIN, f64::max);
    for lines in [&lines1, &lines2, &lines3] {
        let (justified, last) = lines.split_at(lines.len() - 1);
        for line in justified {
            assert!(
                (line.x0 - frame_left).abs() <= 2.0 && (line.x1 - frame_right).abs() <= 2.0,
                "an unmarked paragraph must be justified: {line:?}"
            );
        }
        assert!(
            last[0].x1 < frame_right - 12.0,
            "the justified last line stays short: {last:?}"
        );
    }

    // Leading inside a paragraph is 16 pt; the style adds an 8 pt gap.
    let within = lines1[1].y0 - lines1[0].y0;
    let gap = lines2[0].y0 - lines1.last().unwrap().y0;
    assert!(within > 0.0, "lines advance: {lines1:?}");
    assert!(
        gap >= within + 4.0,
        "the paragraph gap ({gap} pt) must exceed normal leading ({within} pt)"
    );

    // Explicit markers still override the style's default justification.
    with_blurb(
        &folder,
        "[left] OVERRIDEONE the north wind carried a quiet promise across the valley while the old bell counted every breath\n\
         [center] OVERRIDETWO the southern road bent toward the harbour where lanterns gathered the last light of the day\n\
         [right] OVERRIDETHREE the river speaks in a steady voice while the ferryman measures the returning season",
    );
    let wrap = preview_wrap(&workflow, &manuscript(&folder), 320).unwrap();
    keep_evidence(Path::new(&wrap.path), "explicit-overrides-wrap.pdf");
    let words = pdf_words(Path::new(&wrap.path));
    let back = back_words(&words);
    let p1 = paragraph_between(&back, "OVERRIDEONE", &["OVERRIDETWO", "OVERRIDETHREE"]);
    let p2 = paragraph_between(&back, "OVERRIDETWO", &["OVERRIDETHREE"]);
    let p3 = paragraph_between(&back, "OVERRIDETHREE", &[]);
    let lines1 = lines_of(&p1);
    let lines2 = lines_of(&p2);
    let lines3 = lines_of(&p3);
    let frame_left = lines1.iter().map(|line| line.x0).fold(f64::MAX, f64::min);
    let frame_right = lines3.iter().map(|line| line.x1).fold(f64::MIN, f64::max);

    for line in &lines1 {
        assert!(
            (line.x0 - frame_left).abs() <= 2.0,
            "[left] must keep a straight left edge: {line:?}"
        );
    }
    assert!(
        lines1.iter().any(|line| line.x1 < frame_right - 12.0),
        "[left] overrides the default justification and stays ragged right: {lines1:?}"
    );

    let centre = (frame_left + frame_right) / 2.0;
    for line in &lines2 {
        let line_centre = (line.x0 + line.x1) / 2.0;
        assert!(
            (line_centre - centre).abs() <= 3.0,
            "[center] overrides the default justification: {line:?}"
        );
    }

    for line in &lines3 {
        assert!(
            (line.x1 - frame_right).abs() <= 2.0,
            "[right] must keep a straight right edge: {line:?}"
        );
    }
    assert!(
        lines3.iter().any(|line| line.x0 > frame_left + 12.0),
        "[right] overrides the default justification and is ragged left: {lines3:?}"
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
