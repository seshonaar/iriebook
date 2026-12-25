//! Independent acceptance for the Cover tab field editor's panel contract.
//!
//! Drives the production `panel_state`, `save_fields`, and compatibility
//! `save_custom_variables` seams over real files in a temporary book folder:
//! standard rows and derived defaults, custom row order and formatting-only
//! entries, explicit editor saves that preserve formatting, blank standard
//! reverts without persisting defaults, shared custom-name validation, and
//! refused saves leaving `cover.yaml` untouched.

use iriebook::resource_access::cover_fields;
use iriebook::utilities::cover_field_config::STANDARD_COVER_FIELDS;
use iriebook::utilities::cover_style::TextTransform;
use iriebook_ui_common::cover_panel::{
    CoverFieldInput, CoverFieldKind, CoverPanelState, CoverVariableView, panel_state,
    save_custom_variables, save_fields,
};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const METADATA: &str = "title: Synthetic Title\nauthor: Synthetic Author\nbelongs-to-collection: Synthetic Series\ngroup-position: 7\nlanguage: en\n";
const BLURB: &str = "Derived blurb.\nSecond line.";

struct Fixture {
    directory: TempDir,
    book: PathBuf,
    cover_yaml: PathBuf,
}

impl Fixture {
    fn new(metadata: Option<&str>, blurb: Option<&str>, cover_yaml: Option<&str>) -> Self {
        let directory = TempDir::new().unwrap();
        let book = directory.path().join("book.md");
        fs::write(&book, "# Synthetic book\n").unwrap();
        if let Some(metadata) = metadata {
            fs::write(directory.path().join("metadata.yaml"), metadata).unwrap();
        }
        if let Some(blurb) = blurb {
            fs::write(directory.path().join("blurb.md"), blurb).unwrap();
        }
        let cover_yaml_path = directory.path().join("cover.yaml");
        if let Some(yaml) = cover_yaml {
            fs::write(&cover_yaml_path, yaml).unwrap();
        }
        Self {
            directory,
            book,
            cover_yaml: cover_yaml_path,
        }
    }

    fn workspace(&self) -> &Path {
        self.directory.path()
    }
}

fn standard_inputs() -> Vec<CoverFieldInput> {
    STANDARD_COVER_FIELDS
        .iter()
        .map(|name| CoverFieldInput {
            name: (*name).to_string(),
            value: String::new(),
        })
        .collect()
}

fn set_value(inputs: &mut [CoverFieldInput], name: &str, value: &str) {
    inputs
        .iter_mut()
        .find(|field| field.name == name)
        .unwrap_or_else(|| panic!("missing standard input {name}"))
        .value = value.to_string();
}

fn custom(name: &str, value: &str) -> CoverFieldInput {
    CoverFieldInput {
        name: name.to_string(),
        value: value.to_string(),
    }
}

fn row<'a>(
    state: &'a CoverPanelState,
    name: &str,
) -> &'a iriebook_ui_common::cover_panel::CoverFieldRowView {
    state
        .fields
        .iter()
        .find(|row| row.name == name)
        .unwrap_or_else(|| panic!("missing field row {name}"))
}

#[test]
fn panel_state_lists_standard_rows_with_derived_defaults_and_sorted_custom_rows() {
    let fixture = Fixture::new(
        Some(METADATA),
        Some(BLURB),
        Some(
            "Title: Override Title\n\
             Volume: Cartea VII\n\
             SideVolume: '   '\n\
             Series:\n  markdown: true\n  style:\n    text-transform: uppercase\n\
             FormatOnly:\n  style:\n    text-transform: lowercase\n\
             Tagline:\n  value: |-\n    First line\n    Second line\n  markdown: true\n  style:\n    text-transform: capitalize\n\
             Alpha: One\n",
        ),
    );
    let state = panel_state(&fixture.book, fixture.workspace()).unwrap();
    let rows: Vec<_> = state
        .fields
        .iter()
        .map(|row| {
            (
                row.name.as_str(),
                row.kind,
                row.value.as_str(),
                row.default_value.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "Title",
                CoverFieldKind::Standard,
                "Override Title",
                "Synthetic Title"
            ),
            ("Series", CoverFieldKind::Standard, "", "Synthetic Series"),
            ("Volume", CoverFieldKind::Standard, "Cartea VII", "7"),
            ("SideVolume", CoverFieldKind::Standard, "", "VII"),
            ("Author", CoverFieldKind::Standard, "", "Synthetic Author"),
            (
                "Blurb",
                CoverFieldKind::Standard,
                "",
                "Derived blurb.\nSecond line."
            ),
            ("Alpha", CoverFieldKind::Custom, "One", ""),
            ("FormatOnly", CoverFieldKind::Custom, "", ""),
            (
                "Tagline",
                CoverFieldKind::Custom,
                "First line\nSecond line",
                ""
            ),
        ],
        "standard rows come first in catalog order with defaults, then custom rows in name order including formatting-only entries"
    );
    assert_eq!(
        state.custom_variables,
        vec![
            CoverVariableView {
                name: "Alpha".into(),
                value: "One".into(),
            },
            CoverVariableView {
                name: "Tagline".into(),
                value: "First line\nSecond line".into(),
            },
        ],
        "the legacy custom-variable view stays limited to custom entries with values"
    );
    assert!(state.custom_variables_error.is_none());
    assert_eq!(
        Path::new(&state.custom_variables_path),
        fixture.cover_yaml.as_path()
    );
}

#[test]
fn panel_state_surfaces_malformed_cover_yaml_and_keeps_standard_defaults_for_repair() {
    let fixture = Fixture::new(
        Some(METADATA),
        Some(BLURB),
        Some("Title:\n  style:\n    color: red\n"),
    );
    let state = panel_state(&fixture.book, fixture.workspace()).unwrap();
    let error = state
        .custom_variables_error
        .expect("malformed cover.yaml must surface its error");
    assert!(
        error.contains("unsupported style property"),
        "unexpected error: {error}"
    );
    let rows: Vec<_> = state
        .fields
        .iter()
        .map(|row| {
            (
                row.name.as_str(),
                row.kind,
                row.value.as_str(),
                row.default_value.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Title", CoverFieldKind::Standard, "", "Synthetic Title"),
            ("Series", CoverFieldKind::Standard, "", "Synthetic Series"),
            ("Volume", CoverFieldKind::Standard, "", "7"),
            ("SideVolume", CoverFieldKind::Standard, "", "VII"),
            ("Author", CoverFieldKind::Standard, "", "Synthetic Author"),
            (
                "Blurb",
                CoverFieldKind::Standard,
                "",
                "Derived blurb.\nSecond line."
            ),
        ],
        "a broken file still leaves the standard rows and their defaults visible for repair"
    );
    assert!(state.custom_variables.is_empty());
}

#[test]
fn panel_state_keeps_standard_rows_when_metadata_and_blurb_are_absent() {
    let fixture = Fixture::new(None, None, None);
    let state = panel_state(&fixture.book, fixture.workspace()).unwrap();
    let rows: Vec<_> = state
        .fields
        .iter()
        .map(|row| (row.name.as_str(), row.kind, row.default_value.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("Title", CoverFieldKind::Standard, ""),
            ("Series", CoverFieldKind::Standard, ""),
            ("Volume", CoverFieldKind::Standard, ""),
            ("SideVolume", CoverFieldKind::Standard, ""),
            ("Author", CoverFieldKind::Standard, ""),
            ("Blurb", CoverFieldKind::Standard, ""),
        ]
    );
    assert!(state.custom_variables.is_empty());
}

#[test]
fn save_fields_preserves_formatting_clears_blank_standards_and_never_writes_defaults() {
    let fixture = Fixture::new(
        Some(METADATA),
        Some(BLURB),
        Some(
            "Title:\n  value: Old Title\n  markdown: true\n  style:\n    text-transform: uppercase\n\
             Series: Old Series\n\
             Author:\n  markdown: true\n  style:\n    text-transform: capitalize\n\
             Blurb:\n  value: Old Blurb\n  style:\n    text-transform: lowercase\n\
             Tagline:\n  value: Old Tagline\n  markdown: true\n  style:\n    text-transform: lowercase\n\
             FormatOnly:\n  style:\n    text-transform: uppercase\n\
             Obsolete: Gone\n",
        ),
    );

    let mut inputs = standard_inputs();
    set_value(&mut inputs, "Title", "New Title\nSecond line");
    set_value(&mut inputs, "Series", "");
    set_value(&mut inputs, "Volume", "Cartea II");
    set_value(&mut inputs, "SideVolume", "   ");
    set_value(&mut inputs, "Author", "");
    set_value(&mut inputs, "Blurb", "New blurb\nwith two lines");
    inputs.push(custom(" Tagline ", "New Tagline"));
    inputs.push(custom("Imprint", "Editura"));
    inputs.push(custom("FormatOnly", ""));
    inputs.push(custom("", ""));

    let state = save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap();
    assert_eq!(row(&state, "Title").value, "New Title\nSecond line");
    assert_eq!(row(&state, "Title").default_value, "Synthetic Title");
    assert_eq!(row(&state, "Series").value, "");
    assert_eq!(row(&state, "Series").default_value, "Synthetic Series");
    assert_eq!(row(&state, "Volume").value, "Cartea II");
    assert_eq!(row(&state, "Volume").default_value, "7");
    assert_eq!(row(&state, "SideVolume").value, "");
    assert_eq!(row(&state, "SideVolume").default_value, "VII");
    assert_eq!(row(&state, "Author").value, "");
    assert_eq!(row(&state, "Author").default_value, "Synthetic Author");
    assert_eq!(row(&state, "Blurb").value, "New blurb\nwith two lines");
    assert_eq!(
        row(&state, "Blurb").default_value,
        "Derived blurb.\nSecond line."
    );
    assert_eq!(row(&state, "FormatOnly").value, "");
    assert_eq!(row(&state, "Imprint").value, "Editura");
    assert_eq!(row(&state, "Tagline").value, "New Tagline");
    assert!(state.fields.iter().all(|row| row.name != "Obsolete"));
    let custom_names: Vec<_> = state
        .fields
        .iter()
        .filter(|row| row.kind == CoverFieldKind::Custom)
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(custom_names, ["FormatOnly", "Imprint", "Tagline"]);

    let stored = cover_fields::load(&fixture.book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("New Title\nSecond line"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert_eq!(stored.standard_override("Series"), None);
    assert!(stored.get("Series").is_none());
    assert_eq!(stored.standard_override("Volume"), Some("Cartea II"));
    assert_eq!(stored.standard_override("SideVolume"), None);
    assert_eq!(stored.standard_override("Author"), None);
    let author = stored.get("Author").unwrap();
    assert_eq!(author.value, None);
    assert_eq!(author.markdown, Some(true));
    assert_eq!(author.style.text_transform, Some(TextTransform::Capitalize));
    assert_eq!(
        stored.standard_override("Blurb"),
        Some("New blurb\nwith two lines")
    );
    assert_eq!(
        stored.get("Blurb").unwrap().style.text_transform,
        Some(TextTransform::Lowercase)
    );
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New Tagline"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(tagline.style.text_transform, Some(TextTransform::Lowercase));
    assert_eq!(
        stored
            .get("Imprint")
            .and_then(|entry| entry.value.as_deref()),
        Some("Editura")
    );
    let format_only = stored.get("FormatOnly").unwrap();
    assert_eq!(format_only.value.as_deref().unwrap_or_default(), "");
    assert_eq!(
        format_only.style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert!(stored.get("Obsolete").is_none());

    let text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    for default in [
        "Synthetic Title",
        "Synthetic Series",
        "Synthetic Author",
        "Derived blurb",
        "VII",
        "Old Title",
        "Old Series",
        "Old Blurb",
        "Old Tagline",
        "Gone",
    ] {
        assert!(
            !text.contains(default),
            "saving cover fields must never persist default or stale text {default:?}: {text}"
        );
    }
    for expected in [
        "New Title",
        "Cartea II",
        "New blurb",
        "New Tagline",
        "Imprint",
        "Editura",
        "markdown: true",
        "text-transform: uppercase",
        "text-transform: lowercase",
        "text-transform: capitalize",
    ] {
        assert!(text.contains(expected), "missing {expected:?}: {text}");
    }

    // Clearing every standard row and omitting custom rows removes overrides
    // and custom entries while keeping standard formatting-only entries.
    let cleared = save_fields(&fixture.book, fixture.workspace(), &standard_inputs()).unwrap();
    assert_eq!(row(&cleared, "Title").value, "");
    assert_eq!(row(&cleared, "Title").default_value, "Synthetic Title");
    assert_eq!(row(&cleared, "Volume").value, "");
    assert_eq!(row(&cleared, "Volume").default_value, "7");
    assert_eq!(row(&cleared, "SideVolume").default_value, "VII");
    assert_eq!(
        row(&cleared, "Blurb").default_value,
        "Derived blurb.\nSecond line."
    );
    assert!(
        cleared
            .fields
            .iter()
            .all(|row| row.kind == CoverFieldKind::Standard)
    );
    let cleared_text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    for default in [
        "Synthetic Title",
        "Synthetic Series",
        "Synthetic Author",
        "Derived blurb",
        "New Title",
        "New blurb",
        "New Tagline",
        "Cartea II",
    ] {
        assert!(
            !cleared_text.contains(default),
            "cleared save must not write default or stale text {default:?}: {cleared_text}"
        );
    }
    assert!(cleared_text.contains("text-transform: uppercase"));
    assert!(cleared_text.contains("text-transform: lowercase"));
    assert!(cleared_text.contains("text-transform: capitalize"));
    let cleared_config = cover_fields::load(&fixture.book).unwrap();
    for name in STANDARD_COVER_FIELDS {
        assert_eq!(
            cleared_config.standard_override(name),
            None,
            "{name} must have no override after a blank save"
        );
    }
    assert!(cleared_config.custom_entries().next().is_none());
    let title = cleared_config.get("Title").unwrap();
    assert_eq!(title.value, None);
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    let author = cleared_config.get("Author").unwrap();
    assert_eq!(author.value, None);
    assert_eq!(author.markdown, Some(true));
    assert_eq!(author.style.text_transform, Some(TextTransform::Capitalize));
    let blurb = cleared_config.get("Blurb").unwrap();
    assert_eq!(blurb.value, None);
    assert_eq!(blurb.style.text_transform, Some(TextTransform::Lowercase));
}

#[test]
fn save_fields_refuses_incomplete_duplicate_and_invalid_rows_without_writing() {
    let fixture = Fixture::new(
        Some(METADATA),
        Some(BLURB),
        Some("Title: Existing\nTagline:\n  value: Keep\n  markdown: true\n"),
    );
    let before = fs::read(&fixture.cover_yaml).unwrap();

    let mut missing_standard = standard_inputs();
    missing_standard.retain(|field| field.name != "Title");
    let mut duplicate_standard = standard_inputs();
    duplicate_standard.push(custom("Title", "Second"));
    let mut duplicate_trimmed_standard = standard_inputs();
    duplicate_trimmed_standard.push(custom(" Title ", "Second"));
    let mut blank_named_custom = standard_inputs();
    blank_named_custom.push(custom("   ", "Orphan"));
    let mut invalid_start = standard_inputs();
    invalid_start.push(custom("1Bad", "x"));
    let mut invalid_spaces = standard_inputs();
    invalid_spaces.push(custom("Bad Key", "x"));
    let mut invalid_long = standard_inputs();
    invalid_long.push(custom(&"A".repeat(65), "x"));
    let mut reserved = standard_inputs();
    reserved.push(custom("ISBNBarcode", "override.png"));
    let mut duplicate_custom = standard_inputs();
    duplicate_custom.push(custom("Tagline", "One"));
    duplicate_custom.push(custom(" Tagline ", "Two"));

    let cases: Vec<(&str, Vec<CoverFieldInput>, &str)> = vec![
        ("missing standard", missing_standard, "Missing standard"),
        ("duplicate standard", duplicate_standard, "more than once"),
        (
            "duplicate trimmed standard",
            duplicate_trimmed_standard,
            "more than once",
        ),
        ("blank custom name", blank_named_custom, "needs a name"),
        (
            "custom starting with a digit",
            invalid_start,
            "must start with a letter",
        ),
        ("custom with spaces", invalid_spaces, "may only use letters"),
        (
            "custom longer than 64 characters",
            invalid_long,
            "1 to 64 characters",
        ),
        ("reserved custom name", reserved, "reserved"),
        (
            "duplicate trimmed custom name",
            duplicate_custom,
            "more than once",
        ),
    ];
    for (label, inputs, needle) in cases {
        let failure = save_fields(&fixture.book, fixture.workspace(), &inputs)
            .expect_err(&format!("{label} must be refused"));
        assert_eq!(failure.code, "invalid_cover_fields", "{label}: {failure:?}");
        assert!(
            failure.message.contains(needle),
            "{label}: expected {needle:?} in {:?}",
            failure.message
        );
        assert_eq!(
            fs::read(&fixture.cover_yaml).unwrap(),
            before,
            "{label}: a refused save must leave cover.yaml untouched"
        );
    }

    let malformed = Fixture::new(
        Some(METADATA),
        None,
        Some("Title:\n  style:\n    color: red\n"),
    );
    let malformed_before = fs::read(&malformed.cover_yaml).unwrap();
    let failure = save_fields(&malformed.book, malformed.workspace(), &standard_inputs())
        .expect_err("a malformed existing cover.yaml must refuse an editor save");
    assert_eq!(failure.code, "invalid_cover_fields");
    assert!(
        failure.message.contains("unsupported style property"),
        "{}",
        failure.message
    );
    assert_eq!(fs::read(&malformed.cover_yaml).unwrap(), malformed_before);
}

#[test]
fn save_fields_classifies_trimmed_names_and_accepts_padded_standard_and_custom_rows() {
    let fixture = Fixture::new(
        Some(METADATA),
        Some(BLURB),
        Some("Title: Old Title\nTagline:\n  value: Old Tagline\n  markdown: true\n"),
    );
    let mut inputs = standard_inputs();
    for field in &mut inputs {
        if field.name == "Title" {
            field.name = "  Title  ".into();
            field.value = "New Title".into();
        }
    }
    inputs.push(custom("  Tagline  ", "New Tagline"));
    inputs.push(custom("Imprint", "Editura"));

    let state = save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap();
    assert_eq!(row(&state, "Title").value, "New Title");
    assert_eq!(row(&state, "Title").default_value, "Synthetic Title");
    assert_eq!(row(&state, "Tagline").value, "New Tagline");
    assert_eq!(row(&state, "Imprint").value, "Editura");
    let stored = cover_fields::load(&fixture.book).unwrap();
    assert_eq!(
        stored.standard_override("Title"),
        Some("New Title"),
        "the core classifies trimmed standard names without a presentation kind"
    );
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New Tagline"));
    assert_eq!(
        tagline.markdown,
        Some(true),
        "custom formatting follows the trimmed custom name"
    );
    assert_eq!(
        stored
            .get("Imprint")
            .and_then(|entry| entry.value.as_deref()),
        Some("Editura")
    );
    let text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    assert!(!text.contains("Synthetic Title"));
    assert!(!text.contains("Old Title"));
    assert!(!text.contains("Old Tagline"));
}

#[test]
fn save_fields_shares_custom_validation_with_legacy_save_custom_variables() {
    let fixture = Fixture::new(
        Some(METADATA),
        Some(BLURB),
        Some(
            "Title:\n  value: Keep Title\n  markdown: true\n  style:\n    text-transform: uppercase\n\
             Author:\n  markdown: true\n\
             Tagline:\n  value: Old Tagline\n  markdown: true\n\
             Obsolete: Gone\n",
        ),
    );
    let before = fs::read(&fixture.cover_yaml).unwrap();

    let invalid = [
        ("reserved name", "ISBNBarcode", "override.png", "reserved"),
        ("invalid name", "1Bad", "x", "must start with a letter"),
        ("blank name", "   ", "Orphan", "needs a name"),
    ];
    for (label, name, value, needle) in invalid {
        let mut inputs = standard_inputs();
        inputs.push(custom(name, value));
        let from_fields = save_fields(&fixture.book, fixture.workspace(), &inputs)
            .expect_err(&format!("save_fields {label} must be refused"));
        let from_legacy = save_custom_variables(
            &fixture.book,
            fixture.workspace(),
            &[CoverVariableView {
                name: name.to_string(),
                value: value.to_string(),
            }],
        )
        .expect_err(&format!("save_custom_variables {label} must be refused"));
        assert_eq!(from_fields, from_legacy, "{label}: shared validation");
        assert_eq!(from_fields.code, "invalid_cover_fields", "{label}");
        assert!(
            from_fields.message.contains(needle),
            "{label}: {from_fields:?}"
        );
        assert_eq!(fs::read(&fixture.cover_yaml).unwrap(), before, "{label}");
    }

    let standard_named_legacy = save_custom_variables(
        &fixture.book,
        fixture.workspace(),
        &[CoverVariableView {
            name: "Title".into(),
            value: "Shadow".into(),
        }],
    )
    .unwrap_err();
    assert_eq!(standard_named_legacy.code, "invalid_cover_fields");
    assert!(
        standard_named_legacy
            .message
            .contains("standard cover variable"),
        "{}",
        standard_named_legacy.message
    );
    assert_eq!(fs::read(&fixture.cover_yaml).unwrap(), before);

    let duplicate_fields = {
        let mut inputs = standard_inputs();
        inputs.push(custom("Tagline", "One"));
        inputs.push(custom(" Tagline ", "Two"));
        save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap_err()
    };
    let duplicate_legacy = save_custom_variables(
        &fixture.book,
        fixture.workspace(),
        &[
            CoverVariableView {
                name: "Tagline".into(),
                value: "One".into(),
            },
            CoverVariableView {
                name: " Tagline ".into(),
                value: "Two".into(),
            },
        ],
    )
    .unwrap_err();
    assert_eq!(duplicate_fields, duplicate_legacy);
    assert!(duplicate_fields.message.contains("more than once"));
    assert_eq!(fs::read(&fixture.cover_yaml).unwrap(), before);

    // Successful legacy custom-variable save keeps standard overrides and
    // formatting, preserves edited custom formatting, and replaces customs.
    let state = save_custom_variables(
        &fixture.book,
        fixture.workspace(),
        &[
            CoverVariableView {
                name: "Tagline".into(),
                value: "New Tagline".into(),
            },
            CoverVariableView {
                name: " Imprint ".into(),
                value: "Editura".into(),
            },
            CoverVariableView {
                name: "   ".into(),
                value: "   ".into(),
            },
        ],
    )
    .unwrap();
    let stored = cover_fields::load(&fixture.book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Keep Title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    assert_eq!(
        stored.get("Author").unwrap().markdown,
        Some(true),
        "standard formatting-only entries survive the legacy custom save"
    );
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New Tagline"));
    assert_eq!(
        tagline.markdown,
        Some(true),
        "formatting follows a same-named custom variable"
    );
    assert_eq!(
        stored
            .get("Imprint")
            .and_then(|entry| entry.value.as_deref()),
        Some("Editura")
    );
    assert!(stored.get("Obsolete").is_none());
    assert_eq!(
        state.custom_variables,
        vec![
            CoverVariableView {
                name: "Imprint".into(),
                value: "Editura".into(),
            },
            CoverVariableView {
                name: "Tagline".into(),
                value: "New Tagline".into(),
            },
        ]
    );
    let text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    assert!(text.contains("Keep Title"));
    assert!(!text.contains("Synthetic Title"));
    assert!(!text.contains("Old Tagline"));
    assert!(!text.contains("Gone"));
}
