//! Independent real-CLI acceptance for standard cover bindings and sparse
//! `cover.yaml` overrides.
//!
//! Drives the bundled starter through the production cover workflow and real
//! `designcraft-cli`: standard overrides appear in wrap text and change the
//! rendered front; blank overrides revert to metadata/blurb defaults;
//! `SideVolume` defaults to the Romanised metadata volume independently of a
//! `Volume` override and can be overridden; the bundled starter binds
//! Volume/SideVolume and no longer binds VolumeDisplay/SideVolumeDisplay;
//! formatting deviations stale stored previews and exports without copying
//! metadata defaults into `cover.yaml`.
//!
//! Run:
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test cover_standard_bindings_cli_acceptance \
//!   -- --ignored --test-threads=1
//! ```

use iriebook::resource_access::cover_fields;
use iriebook::resource_access::cover_store::load_cover_state;
use iriebook::resource_access::designcraft::{DesignCraftCli, DesignCraftInspector};
use iriebook::utilities::cover_style::TextTransform;
use iriebook_ui_common::cover_composition::production_workflow;
use iriebook_ui_common::cover_panel::{
    CoverSetupInput, CoverVariableView, associate_design, export_wrap, panel_state, preview_front,
    save_custom_variables, save_setup,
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

fn prepared_book(
    workspace: &Path,
    tag: &str,
    metadata: &str,
    blurb: Option<&str>,
    cover_yaml: Option<&str>,
) -> (PathBuf, PathBuf) {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::copy(
        starter(),
        workspace.join("designs/fresh-starter.designcraft"),
    )
    .unwrap();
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
    let workflow = production_workflow(workspace);
    associate_design(&workflow, &book, "fresh-starter").unwrap();
    save_setup(&book, workspace, &setup_input()).unwrap();
    (folder, book)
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

fn front_pixels(png: &Path) -> (u32, u32, Vec<u8>) {
    let image = image::open(png)
        .expect("front preview must be a PNG")
        .to_rgb8();
    (image.width(), image.height(), image.into_raw())
}

fn export_wrap_pdf(
    workflow: &iriebook::managers::cover_workflow::CoverWorkflow,
    book: &Path,
) -> PathBuf {
    let exported = export_wrap(workflow, book, 320).expect("wrap export should render");
    PathBuf::from(exported.panel.last_export.expect("wrap export record").path)
}

fn keep_evidence(path: &Path, name: &str) {
    let Ok(directory) = std::env::var("COVER_STANDARD_BINDINGS_EVIDENCE") else {
        return;
    };
    fs::create_dir_all(&directory).unwrap();
    fs::copy(path, Path::new(&directory).join(name)).unwrap();
}

fn metadata(volume_position: u32, title: &str, author: &str, series: &str) -> String {
    format!(
        "title: {title}\nauthor: {author}\nbelongs-to-collection: {series}\nlanguage: ro\ngroup-position: {volume_position}\n"
    )
}

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR artwork"]
fn standard_overrides_render_and_blank_overrides_revert_to_metadata_defaults() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, book) = prepared_book(
        workspace,
        "standard-overrides",
        &metadata(17, "METADATA TITLE", "METADATA AUTHOR", "METADATA SERIES"),
        Some("[left] METADATA BLURB SENTENCE.\n"),
        Some(
            "Title: OVERRIDE TITLE\nSeries: OVERRIDE SERIES\nVolume: CARTEA IX\n\
             SideVolume: XXI\nAuthor: OVERRIDE AUTHOR\nBlurb: OVERRIDE BLURB SENTENCE.\n",
        ),
    );
    let workflow = production_workflow(workspace);
    let design = workspace.join("designs/fresh-starter.designcraft");
    let design_before = fs::read(&design).unwrap();
    let cover_yaml = folder.join("cover.yaml");
    let cover_yaml_before = fs::read(&cover_yaml).unwrap();

    let front = preview_front(&workflow, &book).unwrap();
    let (width, height, override_pixels) = front_pixels(Path::new(&front.path));
    assert_eq!((width, height), (864, 1296));
    keep_evidence(Path::new(&front.path), "override-front.png");

    let wrap_path = export_wrap_pdf(&workflow, &book);
    keep_evidence(&wrap_path, "override-wrap.pdf");
    let override_text = normalized_pdf_text(&wrap_path);
    for expected in [
        "CARTEA IX",
        "XXI",
        "OVERRIDE AUTHOR",
        "OVERRIDE BLURB SENTENCE.",
    ] {
        assert!(
            override_text.contains(expected),
            "override wrap must render {expected:?}: {override_text}"
        );
    }
    for default in ["METADATA AUTHOR", "METADATA BLURB", "XVII"] {
        assert!(
            !override_text.contains(default),
            "overridden field left default {default:?} in wrap: {override_text}"
        );
    }
    assert_eq!(
        fs::read(&cover_yaml).unwrap(),
        cover_yaml_before,
        "rendering must not rewrite cover.yaml or copy defaults into it"
    );
    assert_eq!(
        fs::read(&design).unwrap(),
        design_before,
        "rendering must not modify the master design"
    );

    // Blank standard values revert every field to its metadata/blurb default.
    fs::write(
        &cover_yaml,
        "Title: '   '\nSeries: ''\nVolume:\nSideVolume: '  '\nAuthor: ''\nBlurb: '   '\n",
    )
    .unwrap();
    let blank_yaml = fs::read(&cover_yaml).unwrap();
    let default_front = preview_front(&workflow, &book).unwrap();
    let (default_width, default_height, default_pixels) =
        front_pixels(Path::new(&default_front.path));
    assert_eq!((default_width, default_height), (864, 1296));
    assert_ne!(
        default_pixels, override_pixels,
        "reverting overrides must change the rendered front"
    );
    keep_evidence(Path::new(&default_front.path), "defaults-front.png");

    let default_wrap_path = export_wrap_pdf(&workflow, &book);
    keep_evidence(&default_wrap_path, "defaults-wrap.pdf");
    let default_text = normalized_pdf_text(&default_wrap_path);
    for expected in ["METADATA AUTHOR", "METADATA BLURB SENTENCE.", "XVII"] {
        assert!(
            default_text.contains(expected),
            "blank override must revert to metadata default {expected:?}: {default_text}"
        );
    }
    assert!(
        default_text.split_whitespace().any(|token| token == "17"),
        "metadata group-position must render as the raw Volume default: {default_text}"
    );
    for stale in ["OVERRIDE AUTHOR", "OVERRIDE BLURB", "CARTEA IX", "XXI"] {
        assert!(
            !default_text.contains(stale),
            "blank override must remove {stale:?} from the wrap: {default_text}"
        );
    }
    assert_eq!(
        fs::read(&cover_yaml).unwrap(),
        blank_yaml,
        "blank overrides must not be rewritten with metadata defaults"
    );

    // Title and Series use stroke-only starter styles, so their override text
    // is not in the PDF text layer; compare rendered front pixels against the
    // blank-override baseline instead. The baseline is metadata-default text,
    // so an ignored override or failed blank revert would compare equal.
    for (field, value) in [("Title", "OVERRIDE TITLE"), ("Series", "OVERRIDE SERIES")] {
        fs::write(&cover_yaml, format!("{field}: {value}\n")).unwrap();
        let rendered = preview_front(&workflow, &book).unwrap();
        let (_, _, pixels) = front_pixels(Path::new(&rendered.path));
        assert_ne!(
            pixels, default_pixels,
            "the standard {field} override must reach the front render"
        );
    }
    assert_eq!(fs::read(&design).unwrap(), design_before);
    let designs: Vec<_> = fs::read_dir(workspace.join("designs"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(designs, vec!["fresh-starter.designcraft".to_string()]);
}

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR artwork"]
fn side_volume_default_is_independent_of_volume_override_and_starter_binds_standard_names() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, book) = prepared_book(
        workspace,
        "side-volume",
        &metadata(17, "SPINE VOLUME BOOK", "SPINE AUTHOR", "SPINE SERIES"),
        Some("[left] Spine volume blurb.\n"),
        Some("Volume: CARTEA IX\n"),
    );
    let workflow = production_workflow(workspace);
    let cover_yaml = folder.join("cover.yaml");

    let first_path = export_wrap_pdf(&workflow, &book);
    keep_evidence(&first_path, "volume-only-wrap.pdf");
    let first_text = normalized_pdf_text(&first_path);
    assert!(
        first_text.contains("CARTEA IX"),
        "Volume override must render: {first_text}"
    );
    assert!(
        first_text.split_whitespace().any(|token| token == "XVII"),
        "SideVolume without an override must render the Romanised metadata volume: {first_text}"
    );
    assert!(
        !first_text.contains("VolumeDisplay") && !first_text.contains("SideVolumeDisplay"),
        "the starter must not emit legacy merge-field names: {first_text}"
    );

    fs::write(&cover_yaml, "Volume: CARTEA IX\nSideVolume: XXI\n").unwrap();
    let second_path = export_wrap_pdf(&workflow, &book);
    keep_evidence(&second_path, "side-override-wrap.pdf");
    let second_text = normalized_pdf_text(&second_path);
    assert!(
        second_text.contains("CARTEA IX") && second_text.contains("XXI"),
        "explicit SideVolume override must render beside Volume: {second_text}"
    );
    assert!(
        !second_text.split_whitespace().any(|token| token == "XVII"),
        "explicit SideVolume override must replace the Roman numeral default: {second_text}"
    );
    assert!(
        !second_text.contains("VolumeDisplay") && !second_text.contains("SideVolumeDisplay"),
        "the starter must not emit legacy merge-field names: {second_text}"
    );

    // Real CLI template inspection confirms the bundled starter binds the
    // standard names with the contracted uses and no old derived fields.
    let inspection = DesignCraftCli::from_path()
        .inspect_template(&starter())
        .unwrap();
    let uses: Vec<_> = inspection
        .fields
        .iter()
        .map(|field| (field.name.as_str(), field.uses))
        .collect();
    assert_eq!(
        uses,
        [
            ("Title", 2),
            ("Series", 1),
            ("Volume", 2),
            ("SideVolume", 2),
            ("Author", 4),
            ("Blurb", 1),
            ("FrontArtwork", 1),
            ("WrapArtwork", 1),
            ("ISBNBarcode", 1),
        ]
    );
    assert!(
        inspection.placeholders.iter().all(|placeholder| {
            placeholder.field != "VolumeDisplay" && placeholder.field != "SideVolumeDisplay"
        }),
        "starter placeholders must not name removed fields: {:?}",
        inspection
            .placeholders
            .iter()
            .map(|placeholder| placeholder.field.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
#[ignore = "requires designcraft-cli, poppler, starter fonts, and COVER_DESIGN_FIXTURE_DIR artwork"]
fn formatting_deviations_stale_preview_and_export_without_rewriting_cover_yaml() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, book) = prepared_book(
        workspace,
        "formatting-staleness",
        &metadata(17, "FORMATTING BOOK", "FORMAT AUTHOR", "FORMAT SERIES"),
        Some("[left] Formatting blurb.\n"),
        Some("Title:\n  style:\n    text-transform: uppercase\n"),
    );
    let workflow = production_workflow(workspace);
    let cover_yaml = folder.join("cover.yaml");
    let initial_yaml = fs::read(&cover_yaml).unwrap();
    let state = || panel_state(&book, workspace).unwrap();

    let front = preview_front(&workflow, &book).unwrap();
    assert_eq!((front.width_px, front.height_px), (864, 1296));
    assert!(
        !state().preview_stale,
        "fresh preview must match its record"
    );
    export_wrap(&workflow, &book, 320).unwrap();
    assert_eq!(state().export_state, "current");
    assert_eq!(
        fs::read(&cover_yaml).unwrap(),
        initial_yaml,
        "rendering and exporting must not rewrite formatting-only cover.yaml"
    );
    let stored = fs::read_to_string(&cover_yaml).unwrap();
    assert!(
        !stored.contains("FORMATTING BOOK")
            && !stored.contains("FORMAT AUTHOR")
            && !stored.contains("FORMAT SERIES")
            && !stored.contains("Formatting blurb"),
        "metadata defaults must not be copied into cover.yaml: {stored}"
    );
    let first_state = load_cover_state(&book).unwrap().unwrap();
    let first_metadata = &first_state
        .receipts
        .last_export
        .as_ref()
        .unwrap()
        .snapshot
        .metadata;
    let first_title = first_metadata
        .field_formatting
        .get("Title")
        .expect("export snapshot records the Title formatting deviation");
    assert!(first_title.markdown);
    assert_eq!(
        first_title.style.text_transform,
        Some(TextTransform::Uppercase)
    );

    // Changing only the style transform (text unchanged) stales both artifacts.
    fs::write(
        &cover_yaml,
        "Title:\n  style:\n    text-transform: lowercase\n",
    )
    .unwrap();
    let stale = state();
    assert!(
        stale.preview_stale,
        "changing only the transform must stale the stored preview"
    );
    assert_eq!(
        stale.export_state, "out_of_date",
        "changing only the transform must stale the stored export"
    );

    preview_front(&workflow, &book).unwrap();
    assert!(!state().preview_stale);
    export_wrap(&workflow, &book, 320).unwrap();
    assert_eq!(state().export_state, "current");
    let second_state = load_cover_state(&book).unwrap().unwrap();
    let second_title = second_state
        .receipts
        .last_export
        .as_ref()
        .unwrap()
        .snapshot
        .metadata
        .field_formatting
        .get("Title")
        .unwrap();
    assert_eq!(
        second_title.style.text_transform,
        Some(TextTransform::Lowercase)
    );

    // Changing a markdown-only formatting deviation also stales both records.
    fs::write(
        &cover_yaml,
        "Title:\n  style:\n    text-transform: lowercase\nTagline:\n  markdown: true\n",
    )
    .unwrap();
    let markdown_stale = state();
    assert!(
        markdown_stale.preview_stale,
        "changing a markdown deviation must stale the stored preview"
    );
    assert_eq!(
        markdown_stale.export_state, "out_of_date",
        "changing a markdown deviation must stale the stored export"
    );
    let after_text = fs::read_to_string(&cover_yaml).unwrap();
    assert!(
        after_text.contains("Tagline:") && after_text.contains("markdown: true"),
        "the hand-edited deviation is read as written: {after_text}"
    );
    assert!(
        !after_text.contains("FORMATTING BOOK"),
        "no metadata default was inserted while checking freshness"
    );
}

#[test]
#[ignore = "requires designcraft-cli, starter fonts, and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn saving_custom_variables_preserves_standard_overrides_and_formatting_without_defaults() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let (folder, book) = prepared_book(
        workspace,
        "save-variables",
        &metadata(17, "SAVE TITLE", "SAVE AUTHOR", "SAVE SERIES"),
        Some("[left] Save blurb.\n"),
        Some(
            "Title:\n  style:\n    text-transform: uppercase\n\
             Volume: CARTEA I\nTagline: Old\n",
        ),
    );
    let cover_yaml = folder.join("cover.yaml");
    let state = save_custom_variables(
        &book,
        workspace,
        &[
            CoverVariableView {
                name: "Tagline".into(),
                value: "New".into(),
            },
            CoverVariableView {
                name: "Imprint".into(),
                value: "Editura".into(),
            },
            CoverVariableView {
                name: String::new(),
                value: String::new(),
            },
        ],
    )
    .unwrap();
    let text = fs::read_to_string(&cover_yaml).unwrap();
    assert!(
        text.contains("text-transform: uppercase"),
        "the standard formatting-only entry must survive: {text}"
    );
    assert!(
        text.contains("Volume: CARTEA I"),
        "the standard override must survive: {text}"
    );
    assert!(text.contains("Tagline: New"), "{text}");
    assert!(text.contains("Imprint: Editura"), "{text}");
    for default in ["SAVE TITLE", "SAVE AUTHOR", "SAVE SERIES", "Save blurb"] {
        assert!(
            !text.contains(default),
            "saving custom variables must not copy metadata default {default:?}: {text}"
        );
    }
    let loaded = cover_fields::load(&book).unwrap();
    let title = loaded.get("Title").unwrap();
    assert_eq!(title.value, None);
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert_eq!(
        loaded
            .get("Volume")
            .and_then(|entry| entry.value.as_deref()),
        Some("CARTEA I")
    );
    assert_eq!(
        loaded.custom_values().into_iter().collect::<Vec<_>>(),
        vec![
            ("Imprint".to_string(), "Editura".to_string()),
            ("Tagline".to_string(), "New".to_string()),
        ],
        "standard fields never reappear as custom rows"
    );
    assert!(state.custom_variables_error.is_none());
    let names: Vec<_> = state
        .custom_variables
        .iter()
        .map(|variable| variable.name.as_str())
        .collect();
    assert_eq!(names, ["Imprint", "Tagline"]);

    let before_refusal = fs::read(&cover_yaml).unwrap();
    let failure = save_custom_variables(
        &book,
        workspace,
        &[CoverVariableView {
            name: "Title".into(),
            value: "Shadow".into(),
        }],
    )
    .unwrap_err();
    assert_eq!(failure.code, "invalid_cover_fields");
    assert!(
        failure.message.contains("standard cover variable"),
        "{}",
        failure.message
    );
    assert_eq!(
        fs::read(&cover_yaml).unwrap(),
        before_refusal,
        "a refused save must leave cover.yaml untouched"
    );
}
