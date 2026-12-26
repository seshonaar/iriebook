//! Independent real-CLI acceptance for per-field rich text and field-level
//! cover styles.
//!
//! Drives the production cover workflow through a recording wrapper around the
//! real `designcraft-cli`, captures the merge payload and post-merge commands,
//! and verifies rendered front/wrap output:
//! - markdown enabled on a standard non-Blurb field and a custom field strips
//!   markers, applies alignment/emphasis/colour/size/transform;
//! - markdown-off Blurb and custom fields stay literal in merge data and PDF;
//! - field-level `text-transform` covers metadata defaults and overrides,
//!   preserving paragraph markers with inline override/restore;
//! - markdown toggles and field styles on metadata defaults reach the render;
//! - transient swatch references resolve to their created swatch commands.
//!
//! Run:
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test cover_per_field_formatting_cli_acceptance \
//!   -- --ignored --test-threads=1
//! ```

use iriebook::managers::cover_workflow::CoverWorkflow;
use iriebook::resource_access::designcraft::{
    DesignCraftCli, DesignCraftInspection, DesignCraftInspector,
};
use iriebook::utilities::cover_template::TemplatePlaceholderAnchor;
use iriebook_ui_common::cover_composition::workflow_with_executable;
use iriebook_ui_common::cover_panel::{
    CoverSetupInput, associate_design, export_wrap, preview_front, save_setup,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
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

/// Wrap the real CLI so each invocation's argv is recorded without changing its
/// behavior. The trace is test-side only; production has no fault hook.
fn recording_cli(trace: &Path) -> PathBuf {
    let wrapper = trace.with_extension("wrapper.sh");
    let script = format!(
        "#!/bin/sh\n{{\n  printf 'BEGIN\\n'\n  for arg in \"$@\"; do printf 'ARG\\t%s\\n' \"$arg\"; done\n}} >> '{}'\nexec designcraft-cli \"$@\"\n",
        trace.display()
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    wrapper
}

fn invocations(trace: &Path) -> Vec<Vec<String>> {
    let text = fs::read_to_string(trace).unwrap_or_default();
    text.split("BEGIN\n")
        .skip(1)
        .map(|block| {
            block
                .lines()
                .filter_map(|line| line.strip_prefix("ARG\t"))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|args: &Vec<String>| !args.is_empty())
        .collect()
}

fn commands(args: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--cmd" {
            if let Some(command) = args.get(index + 1) {
                result.push(command.clone());
            }
            index += 2;
        } else {
            index += 1;
        }
    }
    result
}

fn merge_command(args: &[String]) -> Vec<String> {
    commands(args)
        .into_iter()
        .filter(|command| command.starts_with("data.merge="))
        .collect()
}

fn merge_row(args: &[String]) -> Value {
    let merges = merge_command(args);
    assert_eq!(
        merges.len(),
        1,
        "one data.merge command per render invocation: {merges:?}"
    );
    let payload: Value =
        serde_json::from_str(&merges[0]["data.merge=".len()..]).expect("merge payload JSON");
    payload["rows"][0].clone()
}

fn payloads(args: &[String], prefix: &str) -> Vec<(usize, Value)> {
    let needle = format!("{prefix}=");
    commands(args)
        .into_iter()
        .enumerate()
        .filter_map(|(index, command)| {
            command.strip_prefix(&needle).map(|json| {
                (
                    index,
                    serde_json::from_str(json)
                        .unwrap_or_else(|error| panic!("{command} is not valid JSON: {error}")),
                )
            })
        })
        .collect()
}

fn merge_invocation(trace: &Path) -> Vec<String> {
    let mut merges: Vec<_> = invocations(trace)
        .into_iter()
        .filter(|args| !merge_command(args).is_empty())
        .collect();
    assert_eq!(
        merges.len(),
        1,
        "expected one render data.merge invocation in trace"
    );
    merges.remove(0)
}

fn placeholder_offsets(inspection: &DesignCraftInspection, field: &str) -> Vec<(u64, usize)> {
    inspection
        .placeholders
        .iter()
        .filter(|placeholder| placeholder.field == field)
        .filter_map(|placeholder| match placeholder.anchor {
            TemplatePlaceholderAnchor::Text { story, start, .. } => Some((story, start)),
            TemplatePlaceholderAnchor::Item { .. } => None,
        })
        .collect()
}

fn has_selection(args: &[String], story: u64, anchor: usize, focus: usize) -> bool {
    payloads(args, "text.select").into_iter().any(|(_, value)| {
        value["story"].as_u64() == Some(story)
            && value["anchor"].as_u64() == Some(anchor as u64)
            && value["focus"].as_u64() == Some(focus as u64)
    })
}

fn assert_styled_range(
    inspection: &DesignCraftInspection,
    args: &[String],
    field: &str,
    plain: &str,
    range: &str,
) {
    let start = plain
        .find(range)
        .unwrap_or_else(|| panic!("{range:?} is not in {plain:?}"));
    let end = start + range.len();
    let targets = placeholder_offsets(inspection, field);
    assert!(
        !targets.is_empty(),
        "{field} must have a text placeholder in the design"
    );
    for (story, base) in targets {
        assert!(
            has_selection(args, story, base + start, base + end),
            "{field} range {range:?} ({start}..{end}) was not selected in story {story} at base {base}"
        );
    }
}

fn assert_alignment(
    inspection: &DesignCraftInspection,
    args: &[String],
    field: &str,
    plain: &str,
    paragraph_start: &str,
    expected_align: &str,
) {
    let start = plain
        .find(paragraph_start)
        .unwrap_or_else(|| panic!("{paragraph_start:?} is not in {plain:?}"));
    let command_list = commands(args);
    let targets = placeholder_offsets(inspection, field);
    assert!(!targets.is_empty(), "{field} must have a text placeholder");
    for (story, base) in targets {
        let anchor = base + start;
        assert!(
            has_selection(args, story, anchor, anchor),
            "{field} paragraph start {paragraph_start:?} was not selected at {anchor} in story {story}"
        );
        let found = command_list.iter().enumerate().any(|(index, command)| {
            let Some(json) = command.strip_prefix("text.select=") else {
                return false;
            };
            let Ok(selection) = serde_json::from_str::<Value>(json) else {
                return false;
            };
            if selection["story"].as_u64() != Some(story)
                || selection["anchor"].as_u64() != Some(anchor as u64)
                || selection["focus"].as_u64() != Some(anchor as u64)
            {
                return false;
            }
            command_list.get(index + 1).is_some_and(|next| {
                next.strip_prefix("type.align=").is_some_and(|json| {
                    serde_json::from_str::<Value>(json)
                        .is_ok_and(|value| value["align"] == expected_align)
                })
            })
        });
        assert!(
            found,
            "{field} paragraph at {paragraph_start:?} must emit type.align={expected_align:?}"
        );
    }
}

fn normalized_pdf_text(pdf: &Path) -> String {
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
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn front_pixels(png: &Path) -> Vec<u8> {
    image::open(png)
        .expect("front preview must be a PNG")
        .to_rgb8()
        .into_raw()
}

fn export_wrap_pdf(
    workflow: &iriebook::managers::cover_workflow::CoverWorkflow,
    book: &Path,
) -> PathBuf {
    let exported = export_wrap(workflow, book, 320).expect("wrap export should render");
    PathBuf::from(exported.panel.last_export.expect("wrap export record").path)
}

fn keep_evidence(path: &Path, name: &str) {
    let Ok(directory) = std::env::var("COVER_PER_FIELD_EVIDENCE") else {
        return;
    };
    fs::create_dir_all(&directory).unwrap();
    fs::copy(path, Path::new(&directory).join(name)).unwrap();
}

fn prepared_book(
    workspace: &Path,
    tag: &str,
    metadata: &str,
    blurb: Option<&str>,
    cover_yaml: Option<&str>,
    design: &str,
    cli: &Path,
) -> (PathBuf, PathBuf, CoverWorkflow) {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    let target = workspace
        .join("designs")
        .join(format!("{design}.designcraft"));
    if design == "fresh-starter" {
        fs::copy(starter(), &target).unwrap();
    } else {
        fs::copy(fixture(&format!("{design}.designcraft")), &target).unwrap();
    }
    let folder = workspace.join(tag);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manuscript.md"),
        "# One\n\nFirst synthetic chapter.\n",
    )
    .unwrap();
    fs::write(folder.join("metadata.yaml"), metadata).unwrap();
    if let Some(blurb) = blurb {
        fs::write(folder.join("blurb.md"), blurb).unwrap();
    }
    if let Some(yaml) = cover_yaml {
        fs::write(folder.join("cover.yaml"), yaml).unwrap();
    }
    fs::copy(fixture("book-front.jpg"), folder.join("cover-art.jpg")).unwrap();
    fs::copy(fixture("book-wrap.jpg"), folder.join("cover-wrap.jpg")).unwrap();
    let book = folder.join("manuscript.md");
    let workflow = workflow_with_executable(workspace, cli);
    associate_design(&workflow, &book, design).unwrap();
    save_setup(&book, workspace, &setup_input()).unwrap();
    (folder, book, workflow)
}

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn per_field_markdown_renders_standard_and_custom_fields_and_keeps_disabled_literal() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let trace = workspace.join("cli-trace.txt");
    let cli = recording_cli(&trace);
    let cover_yaml = r#"Title:
  value: '[center] **Bold** *Italic* <span style="color: #ff0000; font-size: 20pt; text-transform: uppercase">Loud</span> tail'
  markdown: true
Series:
  value: '**Series Bold** and *Series Italic*'
  markdown: true
VolumeDisplay:
  value: '[center] **Custom** *Italic* <span style="color: #0000ff; font-size: 18pt; text-transform: uppercase">Span</span> end'
  markdown: true
Blurb:
  value: '[right] **LITERAL** <span style="color: red">MARKUP</span>'
  markdown: false
Motto:
  value: '**Literal custom** <span style="color: nope">x</span>'
"#;
    let (folder, book, workflow) = prepared_book(
        workspace,
        "per-field-markdown",
        "title: Metadata Title\nauthor: Metadata Author\nbelongs-to-collection: Metadata Series\nlanguage: ro\ngroup-position: 3\n",
        Some("[left] Plain blurb.\n"),
        Some(cover_yaml),
        "BOTH_SLOTS",
        &cli,
    );
    let design = workspace.join("designs/BOTH_SLOTS.designcraft");
    let cover_yaml_path = folder.join("cover.yaml");
    let master_before = fs::read(&design).unwrap();
    let yaml_before = fs::read(&cover_yaml_path).unwrap();
    let inspection = DesignCraftCli::from_path()
        .inspect_template(&design)
        .unwrap();

    let expected_title = "Bold Italic LOUD tail";
    let expected_series = "Series Bold and Series Italic";
    let expected_custom = "Custom Italic SPAN end";
    let literal_blurb = "[right] **LITERAL** <span style=\"color: red\">MARKUP</span>";
    let literal_motto = "**Literal custom** <span style=\"color: nope\">x</span>";

    // Front render through the real CLI and production workflow.
    fs::write(&trace, "").unwrap();
    let front = preview_front(&workflow, &book).unwrap();
    assert_eq!((front.width_px, front.height_px), (864, 1296));
    keep_evidence(Path::new(&front.path), "per-field-front.png");
    let front_args = merge_invocation(&trace);
    let front_row = merge_row(&front_args);
    assert_eq!(front_row["Title"], expected_title);
    assert_eq!(front_row["Series"], expected_series);
    assert_eq!(front_row["VolumeDisplay"], expected_custom);
    assert_eq!(front_row["Blurb"], literal_blurb);
    assert_eq!(front_row["Motto"], literal_motto);
    assert_eq!(front_row["Author"], "Metadata Author");
    assert!(
        !front_row["Title"].as_str().unwrap().contains("**")
            && !front_row["VolumeDisplay"]
                .as_str()
                .unwrap()
                .contains("<span"),
        "enabled fields merge plain text: {front_row}"
    );

    // Wrap render through the real CLI and production workflow.
    fs::write(&trace, "").unwrap();
    let wrap_path = export_wrap_pdf(&workflow, &book);
    keep_evidence(&wrap_path, "per-field-wrap.pdf");
    let wrap_args = merge_invocation(&trace);
    let wrap_row = merge_row(&wrap_args);
    assert_eq!(wrap_row["Title"], expected_title);
    assert_eq!(wrap_row["Series"], expected_series);
    assert_eq!(wrap_row["VolumeDisplay"], expected_custom);
    assert_eq!(wrap_row["Blurb"], literal_blurb);
    assert_eq!(wrap_row["Motto"], literal_motto);
    for field in [
        "Title",
        "Series",
        "VolumeDisplay",
        "Blurb",
        "Motto",
        "Author",
        "Volume",
        "SideVolume",
    ] {
        assert_eq!(
            wrap_row[field], front_row[field],
            "front and wrap merge the same {field}"
        );
    }

    let wrap_text = normalized_pdf_text(&wrap_path);
    for expected in [
        expected_series,
        expected_custom,
        literal_blurb,
        "MARKUP",
        "tail",
    ] {
        assert!(
            wrap_text.contains(expected),
            "wrap PDF must render {expected:?}: {wrap_text}"
        );
    }
    assert_eq!(
        wrap_text.matches("<span").count(),
        1,
        "only the disabled literal Blurb may show span markup: {wrap_text}"
    );
    assert_eq!(
        wrap_text.matches("[right]").count(),
        1,
        "only the disabled literal Blurb may show its marker: {wrap_text}"
    );
    assert!(
        !wrap_text.contains("[center]"),
        "enabled paragraph markers must be consumed: {wrap_text}"
    );

    for (label, args) in [("front", &front_args), ("wrap", &wrap_args)] {
        // Alignment from enabled paragraph markers; disabled Blurb's [right]
        // must not emit an align command.
        let aligns: Vec<_> = payloads(args, "type.align")
            .into_iter()
            .map(|(_, value)| value["align"].as_str().unwrap().to_owned())
            .collect();
        assert!(
            !aligns.is_empty() && aligns.iter().all(|align| align == "center"),
            "{label}: only enabled [center] markers may align, got {aligns:?}"
        );
        assert!(
            !payloads(args, "type.bold").is_empty(),
            "{label}: bold spans must emit type.bold"
        );
        assert!(
            !payloads(args, "type.italic").is_empty(),
            "{label}: italic spans must emit type.italic"
        );

        // Span colour swatches are transient and referenced through $N.name.
        let command_list = commands(args);
        let swatches = payloads(args, "swatch.create");
        let colors: BTreeSet<_> = swatches
            .iter()
            .map(|(_, value)| value["color"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            colors,
            BTreeSet::from(["#0000ff".to_string(), "#ff0000".to_string()]),
            "{label}: only enabled span colours create swatches"
        );
        let chars = payloads(args, "type.char");
        for (swatch_index, swatch) in &swatches {
            let expected_ref = format!("${swatch_index}.name");
            assert!(
                chars.iter().any(|(_, value)| {
                    value["attrs"]["fill"].as_str() == Some(expected_ref.as_str())
                }),
                "{label}: type.char must reference swatch {expected_ref} for {}",
                swatch["color"]
            );
        }
        let sizes: Vec<f64> = chars
            .iter()
            .filter_map(|(_, value)| value["attrs"]["size"].as_f64())
            .collect();
        assert!(
            sizes.contains(&20.0) && sizes.contains(&18.0),
            "{label}: span point sizes must reach type.char, got {sizes:?}"
        );
        assert!(
            !command_list
                .iter()
                .filter(|command| !command.starts_with("data.merge="))
                .any(|command| command.contains("Literal custom") || command.contains("MARKUP")),
            "{label}: disabled fields must not produce formatting commands"
        );

        // Byte-accurate post-merge selections on every placeholder target.
        assert_styled_range(&inspection, args, "Title", expected_title, "Bold");
        assert_styled_range(&inspection, args, "Title", expected_title, "Italic");
        assert_styled_range(&inspection, args, "Title", expected_title, "LOUD");
        assert_styled_range(
            &inspection,
            args,
            "VolumeDisplay",
            expected_custom,
            "Custom",
        );
        assert_styled_range(
            &inspection,
            args,
            "VolumeDisplay",
            expected_custom,
            "Italic",
        );
        assert_styled_range(&inspection, args, "VolumeDisplay", expected_custom, "SPAN");
        assert_styled_range(&inspection, args, "Series", expected_series, "Series Bold");
        assert_styled_range(
            &inspection,
            args,
            "Series",
            expected_series,
            "Series Italic",
        );
        assert_alignment(&inspection, args, "Title", expected_title, "Bold", "center");
        assert_alignment(
            &inspection,
            args,
            "VolumeDisplay",
            expected_custom,
            "Custom",
            "center",
        );
    }

    assert_eq!(
        fs::read(&design).unwrap(),
        master_before,
        "the master design must stay unchanged"
    );
    assert_eq!(
        fs::read(&cover_yaml_path).unwrap(),
        yaml_before,
        "rendering must not rewrite cover.yaml"
    );
}

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn field_style_transform_covers_defaults_and_overrides_with_inline_restore_and_markers() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let trace = workspace.join("cli-trace.txt");
    let cli = recording_cli(&trace);
    let (folder, book, workflow) = prepared_book(
        workspace,
        "field-style-transform",
        "title: '**mixed** title'\nauthor: Synthetic Author\nbelongs-to-collection: lower series\nlanguage: ro\ngroup-position: 3\n",
        Some(
            "[center] first <span style=\"text-transform: lowercase\">small</span> LAST\n[right] SECOND line\n",
        ),
        Some(
            r#"Title:
  markdown: true
  style:
    text-transform: uppercase
Blurb:
  style:
    text-transform: uppercase
"#,
        ),
        "fresh-starter",
        &cli,
    );
    let design = workspace.join("designs/fresh-starter.designcraft");
    let cover_yaml_path = folder.join("cover.yaml");
    let master_before = fs::read(&design).unwrap();
    let inspection = DesignCraftCli::from_path()
        .inspect_template(&design)
        .unwrap();

    // 1. Metadata defaults: field-level uppercase applies to Title and Blurb,
    // and Title markdown applies to its metadata default.
    fs::write(&trace, "").unwrap();
    let front_initial = preview_front(&workflow, &book).unwrap();
    let front_initial_pixels = front_pixels(Path::new(&front_initial.path));
    let front_initial_args = merge_invocation(&trace);
    let initial_row = merge_row(&front_initial_args);
    assert_eq!(initial_row["Title"], "MIXED TITLE");
    assert_eq!(initial_row["Author"], "Synthetic Author");
    assert_eq!(initial_row["Blurb"], "FIRST small LAST\nSECOND LINE");
    assert_eq!(initial_row["Series"], "lower series");
    assert_styled_range(
        &inspection,
        &front_initial_args,
        "Title",
        "MIXED TITLE",
        "MIXED",
    );

    fs::write(&trace, "").unwrap();
    let wrap_initial_path = export_wrap_pdf(&workflow, &book);
    keep_evidence(&wrap_initial_path, "field-style-default-wrap.pdf");
    let wrap_initial_args = merge_invocation(&trace);
    let wrap_initial_row = merge_row(&wrap_initial_args);
    for field in ["Title", "Author", "Series", "Blurb", "Volume", "SideVolume"] {
        assert_eq!(
            wrap_initial_row[field], initial_row[field],
            "front and wrap merge the same {field}"
        );
    }
    let initial_text = normalized_pdf_text(&wrap_initial_path);
    assert!(
        initial_text.contains("FIRST small LAST") && initial_text.contains("SECOND LINE"),
        "field transform must apply around inline override/restore with markers stripped: {initial_text}"
    );
    assert!(
        !initial_text.contains("[center]") && !initial_text.contains("[right]"),
        "enabled Blurb paragraph markers must be consumed: {initial_text}"
    );

    let expected_default_blurb = "FIRST small LAST\nSECOND LINE";
    assert_alignment(
        &inspection,
        &wrap_initial_args,
        "Blurb",
        expected_default_blurb,
        "FIRST",
        "center",
    );
    assert_alignment(
        &inspection,
        &wrap_initial_args,
        "Blurb",
        expected_default_blurb,
        "SECOND",
        "right",
    );

    // 2. Changing only the Title field style on the metadata default must
    // change the rendered front and merge payload.
    fs::write(
        &cover_yaml_path,
        r#"Title:
  markdown: true
  style:
    text-transform: lowercase
Blurb:
  style:
    text-transform: uppercase
"#,
    )
    .unwrap();
    fs::write(&trace, "").unwrap();
    let front_lower = preview_front(&workflow, &book).unwrap();
    let front_lower_pixels = front_pixels(Path::new(&front_lower.path));
    keep_evidence(Path::new(&front_lower.path), "field-style-lower-front.png");
    let lower_args = merge_invocation(&trace);
    let lower_row = merge_row(&lower_args);
    assert_eq!(
        lower_row["Title"], "mixed title",
        "field-level transform on the metadata Title default must reach the real CLI merge payload"
    );
    assert_eq!(lower_row["Blurb"], "FIRST small LAST\nSECOND LINE");

    // 3. Markdown off for Title keeps its metadata default markup literal and
    // emits no emphasis commands. A Blurb override receives the field
    // transform with inline override/restore and paragraph markers intact.
    fs::write(
        &cover_yaml_path,
        r#"Title:
  markdown: false
Blurb:
  value: |-
    [left] override <span style="text-transform: lowercase">small</span> END
    [center] SECOND override
  style:
    text-transform: uppercase
"#,
    )
    .unwrap();
    fs::write(&trace, "").unwrap();
    let front_literal = preview_front(&workflow, &book).unwrap();
    let front_literal_pixels = front_pixels(Path::new(&front_literal.path));
    keep_evidence(
        Path::new(&front_literal.path),
        "field-style-literal-front.png",
    );
    let literal_args = merge_invocation(&trace);
    let literal_row = merge_row(&literal_args);
    assert_eq!(
        literal_row["Title"], "**mixed** title",
        "markdown-off metadata default stays literal in the merge"
    );
    assert!(
        payloads(&literal_args, "type.bold").is_empty(),
        "markdown-off Title must not emit bold commands"
    );
    assert_ne!(
        front_literal_pixels, front_lower_pixels,
        "disabling markdown on the metadata Title default must reach the front render"
    );

    fs::write(&trace, "").unwrap();
    let wrap_override_path = export_wrap_pdf(&workflow, &book);
    keep_evidence(&wrap_override_path, "field-style-override-wrap.pdf");
    let override_args = merge_invocation(&trace);
    let override_row = merge_row(&override_args);
    let expected_override_blurb = "OVERRIDE small END\nSECOND OVERRIDE";
    assert_eq!(override_row["Title"], "**mixed** title");
    assert_eq!(override_row["Author"], "Synthetic Author");
    assert_eq!(override_row["Blurb"], expected_override_blurb);

    let override_text = normalized_pdf_text(&wrap_override_path);
    assert!(
        override_text.contains("OVERRIDE small END") && override_text.contains("SECOND OVERRIDE"),
        "overridden Blurb must apply base transform, inline lowercase span, and restore: {override_text}"
    );
    assert!(
        !override_text.contains("FIRST small LAST"),
        "the overridden Blurb must replace the metadata default: {override_text}"
    );
    assert!(
        !override_text.contains("[left]") && !override_text.contains("[center]"),
        "paragraph markers must be consumed even with a field transform: {override_text}"
    );

    assert!(
        payloads(&override_args, "type.bold").is_empty(),
        "markdown-off Title and transform-only Blurb must not emit bold commands"
    );
    assert_alignment(
        &inspection,
        &override_args,
        "Blurb",
        expected_override_blurb,
        "OVERRIDE",
        "left",
    );
    assert_alignment(
        &inspection,
        &override_args,
        "Blurb",
        expected_override_blurb,
        "SECOND",
        "center",
    );

    assert_eq!(
        fs::read(&design).unwrap(),
        master_before,
        "the master design must stay unchanged"
    );
    let stored_yaml = fs::read_to_string(&cover_yaml_path).unwrap();
    assert!(
        !stored_yaml.contains("mixed title")
            && !stored_yaml.contains("mixed** title")
            && !stored_yaml.contains("FIRST small"),
        "rendering must not copy metadata defaults into cover.yaml: {stored_yaml}"
    );
}
