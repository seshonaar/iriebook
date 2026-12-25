//! Independent acceptance for the Cover tab field editor's panel and save
//! contract, including formatting choices and toggle states.
//!
//! Drives the production `panel_state`, `save_fields`, legacy
//! `save_custom_variables`, and `toggle_field_formatting` seams over real
//! files in a temporary book folder: standard rows with derived defaults and
//! formatting views, custom row ordering, explicit formatting choice saves
//! (exact sparse `text-transform: uppercase`, default omission), core toggle
//! transitions, trimmed-name classification, shared validation, and refused
//! saves leaving `cover.yaml` untouched.

use iriebook::resource_access::cover_fields;
use iriebook::utilities::cover_field_config::{
    CoverFieldFormattingChoice, CoverFieldFormattingToggle, STANDARD_COVER_FIELDS,
};
use iriebook::utilities::cover_style::TextTransform;
use iriebook_ui_common::cover_panel::{
    CoverFieldFormattingView, CoverFieldInput, CoverFieldKind, CoverPanelState, CoverVariableView,
    panel_state, save_custom_variables, save_fields, toggle_field_formatting,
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

fn formatting(choice: CoverFieldFormattingChoice) -> CoverFieldFormattingView {
    CoverFieldFormattingView {
        choice,
        markdown: choice.markdown(),
        uppercase: choice.uppercase(),
    }
}

fn standard_inputs() -> Vec<CoverFieldInput> {
    STANDARD_COVER_FIELDS
        .iter()
        .map(|name| CoverFieldInput {
            name: (*name).to_string(),
            value: String::new(),
            formatting: CoverFieldFormattingChoice::default_for(name),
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

fn set_formatting(inputs: &mut [CoverFieldInput], name: &str, choice: CoverFieldFormattingChoice) {
    inputs
        .iter_mut()
        .find(|field| field.name == name)
        .unwrap_or_else(|| panic!("missing standard input {name}"))
        .formatting = choice;
}

fn custom_with(name: &str, value: &str, formatting: CoverFieldFormattingChoice) -> CoverFieldInput {
    CoverFieldInput {
        name: name.to_string(),
        value: value.to_string(),
        formatting,
    }
}

fn custom(name: &str, value: &str) -> CoverFieldInput {
    custom_with(name, value, CoverFieldFormattingChoice::Literal)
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
fn panel_state_lists_standard_rows_with_defaults_formatting_and_sorted_custom_rows() {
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
                row.formatting.clone(),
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
                "Synthetic Title",
                formatting(CoverFieldFormattingChoice::Literal)
            ),
            (
                "Series",
                CoverFieldKind::Standard,
                "",
                "Synthetic Series",
                formatting(CoverFieldFormattingChoice::Uppercase)
            ),
            (
                "Volume",
                CoverFieldKind::Standard,
                "Cartea VII",
                "7",
                formatting(CoverFieldFormattingChoice::Literal)
            ),
            (
                "SideVolume",
                CoverFieldKind::Standard,
                "",
                "VII",
                formatting(CoverFieldFormattingChoice::Literal)
            ),
            (
                "Author",
                CoverFieldKind::Standard,
                "",
                "Synthetic Author",
                formatting(CoverFieldFormattingChoice::Literal)
            ),
            (
                "Blurb",
                CoverFieldKind::Standard,
                "",
                "Derived blurb.\nSecond line.",
                formatting(CoverFieldFormattingChoice::Markdown)
            ),
            (
                "Alpha",
                CoverFieldKind::Custom,
                "One",
                "",
                formatting(CoverFieldFormattingChoice::Literal)
            ),
            (
                "FormatOnly",
                CoverFieldKind::Custom,
                "",
                "",
                formatting(CoverFieldFormattingChoice::Lowercase)
            ),
            (
                "Tagline",
                CoverFieldKind::Custom,
                "First line\nSecond line",
                "",
                formatting(CoverFieldFormattingChoice::Capitalize)
            ),
        ],
        "standard rows carry core formatting views, then custom rows in name order including formatting-only entries"
    );
    assert_eq!(
        state.new_custom_formatting,
        formatting(CoverFieldFormattingChoice::Literal)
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
                row.formatting.choice,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "Title",
                CoverFieldKind::Standard,
                "",
                "Synthetic Title",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "Series",
                CoverFieldKind::Standard,
                "",
                "Synthetic Series",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "Volume",
                CoverFieldKind::Standard,
                "",
                "7",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "SideVolume",
                CoverFieldKind::Standard,
                "",
                "VII",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "Author",
                CoverFieldKind::Standard,
                "",
                "Synthetic Author",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "Blurb",
                CoverFieldKind::Standard,
                "",
                "Derived blurb.\nSecond line.",
                CoverFieldFormattingChoice::Markdown
            ),
        ],
        "a broken file still leaves standard rows, defaults, and default formatting visible for repair"
    );
    assert_eq!(
        state.new_custom_formatting,
        formatting(CoverFieldFormattingChoice::Literal)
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
        .map(|row| {
            (
                row.name.as_str(),
                row.kind,
                row.default_value.as_str(),
                row.formatting.choice,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "Title",
                CoverFieldKind::Standard,
                "",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "Series",
                CoverFieldKind::Standard,
                "",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "Volume",
                CoverFieldKind::Standard,
                "",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "SideVolume",
                CoverFieldKind::Standard,
                "",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "Author",
                CoverFieldKind::Standard,
                "",
                CoverFieldFormattingChoice::Literal
            ),
            (
                "Blurb",
                CoverFieldKind::Standard,
                "",
                CoverFieldFormattingChoice::Markdown
            ),
        ]
    );
    assert!(state.custom_variables.is_empty());
}

#[test]
fn save_fields_applies_explicit_choices_sparse_formatting_and_never_writes_defaults() {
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
    set_formatting(&mut inputs, "Title", CoverFieldFormattingChoice::Uppercase);
    set_value(&mut inputs, "Series", "");
    set_formatting(&mut inputs, "Series", CoverFieldFormattingChoice::Literal);
    set_value(&mut inputs, "Volume", "Cartea II");
    set_value(&mut inputs, "SideVolume", "   ");
    set_formatting(
        &mut inputs,
        "SideVolume",
        CoverFieldFormattingChoice::Markdown,
    );
    set_value(&mut inputs, "Author", "");
    set_formatting(&mut inputs, "Author", CoverFieldFormattingChoice::Literal);
    set_value(&mut inputs, "Blurb", "New blurb\nwith two lines");
    set_formatting(&mut inputs, "Blurb", CoverFieldFormattingChoice::Uppercase);
    inputs.push(custom_with(
        " Tagline ",
        "New Tagline",
        CoverFieldFormattingChoice::Markdown,
    ));
    inputs.push(custom("Imprint", "Editura"));
    inputs.push(custom_with(
        "FormatOnly",
        "",
        CoverFieldFormattingChoice::Uppercase,
    ));
    inputs.push(custom("", ""));

    let state = save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap();
    assert_eq!(row(&state, "Title").value, "New Title\nSecond line");
    assert_eq!(row(&state, "Title").default_value, "Synthetic Title");
    assert_eq!(
        row(&state, "Title").formatting,
        formatting(CoverFieldFormattingChoice::Uppercase)
    );
    assert_eq!(row(&state, "Series").value, "");
    assert_eq!(row(&state, "Series").default_value, "Synthetic Series");
    assert_eq!(
        row(&state, "Series").formatting,
        formatting(CoverFieldFormattingChoice::Literal)
    );
    assert_eq!(row(&state, "Volume").value, "Cartea II");
    assert_eq!(row(&state, "Volume").default_value, "7");
    assert_eq!(row(&state, "SideVolume").value, "");
    assert_eq!(row(&state, "SideVolume").default_value, "VII");
    assert_eq!(
        row(&state, "SideVolume").formatting,
        formatting(CoverFieldFormattingChoice::Markdown)
    );
    assert_eq!(row(&state, "Author").value, "");
    assert_eq!(
        row(&state, "Author").formatting,
        formatting(CoverFieldFormattingChoice::Literal)
    );
    assert_eq!(row(&state, "Blurb").value, "New blurb\nwith two lines");
    assert_eq!(
        row(&state, "Blurb").default_value,
        "Derived blurb.\nSecond line."
    );
    assert_eq!(
        row(&state, "Blurb").formatting,
        formatting(CoverFieldFormattingChoice::Uppercase)
    );
    assert_eq!(row(&state, "FormatOnly").value, "");
    assert_eq!(
        row(&state, "FormatOnly").formatting,
        formatting(CoverFieldFormattingChoice::Uppercase)
    );
    assert_eq!(row(&state, "Imprint").value, "Editura");
    assert_eq!(
        row(&state, "Imprint").formatting,
        formatting(CoverFieldFormattingChoice::Literal)
    );
    assert_eq!(row(&state, "Tagline").value, "New Tagline");
    assert_eq!(
        row(&state, "Tagline").formatting,
        formatting(CoverFieldFormattingChoice::Markdown)
    );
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
    let volume = stored.get("Volume").unwrap();
    assert_eq!(volume.value.as_deref(), Some("Cartea II"));
    assert_eq!(volume.markdown, None);
    assert_eq!(volume.style.text_transform, None);
    assert!(stored.get("SideVolume").is_some());
    let side_volume = stored.get("SideVolume").unwrap();
    assert_eq!(side_volume.value, None);
    assert_eq!(side_volume.markdown, Some(true));
    assert_eq!(side_volume.style.text_transform, None);
    assert_eq!(stored.standard_override("SideVolume"), None);
    assert_eq!(stored.standard_override("Author"), None);
    assert!(
        stored.get("Author").is_none(),
        "explicit Literal for Author removes the old formatting deviation"
    );
    let blurb = stored.get("Blurb").unwrap();
    assert_eq!(blurb.value.as_deref(), Some("New blurb\nwith two lines"));
    assert_eq!(blurb.markdown, None);
    assert_eq!(blurb.style.text_transform, Some(TextTransform::Uppercase));
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New Tagline"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(tagline.style.text_transform, None);
    assert_eq!(
        stored
            .get("Imprint")
            .and_then(|entry| entry.value.as_deref()),
        Some("Editura")
    );
    let format_only = stored.get("FormatOnly").unwrap();
    assert_eq!(format_only.value.as_deref(), Some(""));
    assert_eq!(format_only.markdown, Some(true));
    assert_eq!(
        format_only.style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert!(stored.get("Obsolete").is_none());

    let text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    for stale in [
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
        "text-transform: lowercase",
        "text-transform: capitalize",
        "uppercase: true",
        "markdown: false",
    ] {
        assert!(
            !text.contains(stale),
            "saving cover fields must never persist default, stale, or boolean formatting {stale:?}: {text}"
        );
    }
    for expected in [
        "New Title",
        "Cartea II",
        "New blurb",
        "New Tagline",
        "Editura",
        "markdown: true",
        "text-transform: uppercase",
    ] {
        assert!(text.contains(expected), "missing {expected:?}: {text}");
    }

    // Returning every standard field to blank default choices leaves no
    // overrides, no custom entries, and no formatting deviations in the file.
    let cleared = save_fields(&fixture.book, fixture.workspace(), &standard_inputs()).unwrap();
    assert_eq!(row(&cleared, "Title").value, "");
    assert_eq!(row(&cleared, "Title").default_value, "Synthetic Title");
    assert_eq!(
        row(&cleared, "Title").formatting,
        formatting(CoverFieldFormattingChoice::Literal)
    );
    assert_eq!(row(&cleared, "Volume").value, "");
    assert_eq!(
        row(&cleared, "Volume").formatting,
        formatting(CoverFieldFormattingChoice::Literal)
    );
    assert_eq!(
        row(&cleared, "Blurb").formatting,
        formatting(CoverFieldFormattingChoice::Markdown)
    );
    assert!(
        cleared
            .fields
            .iter()
            .all(|row| row.kind == CoverFieldKind::Standard)
    );
    let cleared_config = cover_fields::load(&fixture.book).unwrap();
    assert!(
        cleared_config.is_empty(),
        "all-default choices and blank values leave an empty cover config: {cleared_config:?}"
    );
    let cleared_text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    for omitted in [
        "Title",
        "Series",
        "Volume",
        "SideVolume",
        "Author",
        "Blurb",
        "Tagline",
        "Imprint",
        "Synthetic",
        "Derived",
        "text-transform",
        "markdown",
        "uppercase",
    ] {
        assert!(
            !cleared_text.contains(omitted),
            "cleared save must not retain {omitted:?}: {cleared_text}"
        );
    }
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
            field.formatting = CoverFieldFormattingChoice::Markdown;
        }
    }
    inputs.push(custom_with(
        "  Tagline  ",
        "New Tagline",
        CoverFieldFormattingChoice::Uppercase,
    ));
    inputs.push(custom("Imprint", "Editura"));

    let state = save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap();
    assert_eq!(row(&state, "Title").value, "New Title");
    assert_eq!(row(&state, "Title").default_value, "Synthetic Title");
    assert_eq!(
        row(&state, "Title").formatting,
        formatting(CoverFieldFormattingChoice::Markdown)
    );
    assert_eq!(row(&state, "Tagline").value, "New Tagline");
    assert_eq!(
        row(&state, "Tagline").formatting,
        formatting(CoverFieldFormattingChoice::Uppercase)
    );
    assert_eq!(row(&state, "Imprint").value, "Editura");
    let stored = cover_fields::load(&fixture.book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("New Title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, None);
    let tagline = stored.get("Tagline").unwrap();
    assert_eq!(tagline.value.as_deref(), Some("New Tagline"));
    assert_eq!(tagline.markdown, Some(true));
    assert_eq!(
        tagline.style.text_transform,
        Some(TextTransform::Uppercase),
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
    assert!(!text.contains("uppercase: true"));
    assert!(text.contains("text-transform: uppercase"));
}

#[test]
fn toggle_views_follow_core_policy_and_save_fields_stores_exact_sparse_uppercase() {
    use CoverFieldFormattingChoice::{Capitalize, Literal, Lowercase, Markdown, Uppercase};
    let transitions = [
        (Literal, CoverFieldFormattingToggle::Markdown, Markdown),
        (Markdown, CoverFieldFormattingToggle::Markdown, Literal),
        (Uppercase, CoverFieldFormattingToggle::Markdown, Literal),
        (Lowercase, CoverFieldFormattingToggle::Markdown, Literal),
        (Capitalize, CoverFieldFormattingToggle::Markdown, Literal),
        (Literal, CoverFieldFormattingToggle::Uppercase, Uppercase),
        (Markdown, CoverFieldFormattingToggle::Uppercase, Uppercase),
        (Lowercase, CoverFieldFormattingToggle::Uppercase, Uppercase),
        (Capitalize, CoverFieldFormattingToggle::Uppercase, Uppercase),
        (Uppercase, CoverFieldFormattingToggle::Uppercase, Markdown),
    ];
    for (from, toggle, expected) in transitions {
        assert_eq!(
            toggle_field_formatting(from, toggle),
            formatting(expected),
            "{from:?} + {toggle:?}"
        );
    }
    assert_eq!(
        formatting(Uppercase),
        CoverFieldFormattingView {
            choice: Uppercase,
            markdown: true,
            uppercase: true,
        }
    );

    let fixture = Fixture::new(Some(METADATA), Some(BLURB), None);
    let mut inputs = standard_inputs();
    set_value(&mut inputs, "Title", "Cover title");
    set_formatting(&mut inputs, "Title", Uppercase);
    set_formatting(&mut inputs, "Blurb", Uppercase);
    set_formatting(&mut inputs, "Volume", Markdown);
    inputs.push(custom_with("Tagline", "Night", Markdown));
    inputs.push(custom_with("Upper", "Shout", Uppercase));
    inputs.push(custom_with("Plain", "Literal", Literal));
    inputs.push(custom_with("Lower", "low", Lowercase));
    inputs.push(custom_with("Cap", "cap", Capitalize));
    inputs.push(custom_with("BlankNamed", "", Literal));

    let state = save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap();
    assert_eq!(row(&state, "Title").value, "Cover title");
    assert_eq!(row(&state, "Title").formatting, formatting(Uppercase));
    assert_eq!(row(&state, "Blurb").formatting, formatting(Uppercase));
    assert_eq!(row(&state, "Volume").formatting, formatting(Markdown));
    assert_eq!(row(&state, "Tagline").formatting, formatting(Markdown));
    assert_eq!(row(&state, "Upper").formatting, formatting(Uppercase));
    assert_eq!(row(&state, "Lower").formatting, formatting(Lowercase));
    assert_eq!(row(&state, "Cap").formatting, formatting(Capitalize));
    assert_eq!(row(&state, "Plain").formatting, formatting(Literal));
    assert_eq!(row(&state, "BlankNamed").formatting, formatting(Literal));

    let stored = cover_fields::load(&fixture.book).unwrap();
    let title = stored.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));
    let blurb = stored.get("Blurb").unwrap();
    assert_eq!(blurb.value, None);
    assert_eq!(
        blurb.markdown, None,
        "Blurb's default markdown on is omitted; only uppercase style is stored"
    );
    assert_eq!(blurb.style.text_transform, Some(TextTransform::Uppercase));
    let volume = stored.get("Volume").unwrap();
    assert_eq!(volume.value, None);
    assert_eq!(volume.markdown, Some(true));
    assert_eq!(volume.style.text_transform, None);
    assert!(stored.get("Series").is_none());
    assert!(stored.get("SideVolume").is_none());
    assert!(stored.get("Author").is_none());
    for (name, expected_markdown, expected_transform) in [
        ("Tagline", Some(true), None),
        ("Upper", Some(true), Some(TextTransform::Uppercase)),
        ("Plain", None, None),
        ("Lower", Some(true), Some(TextTransform::Lowercase)),
        ("Cap", Some(true), Some(TextTransform::Capitalize)),
    ] {
        let entry = stored.get(name).unwrap();
        assert_eq!(entry.markdown, expected_markdown, "{name} markdown");
        assert_eq!(
            entry.style.text_transform, expected_transform,
            "{name} transform"
        );
    }
    assert_eq!(stored.get("BlankNamed").unwrap().value.as_deref(), Some(""));

    let text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    assert!(text.contains("text-transform: uppercase"), "{text}");
    assert!(text.contains("text-transform: lowercase"), "{text}");
    assert!(text.contains("text-transform: capitalize"), "{text}");
    assert!(text.contains("markdown: true"), "{text}");
    for forbidden in [
        "uppercase: true",
        "markdown: false",
        "Synthetic Title",
        "Synthetic Series",
        "Synthetic Author",
        "Derived blurb",
        "VII",
    ] {
        assert!(
            !text.contains(forbidden),
            "unexpected boolean/default storage {forbidden:?}: {text}"
        );
    }

    // Uppercase off leaves Markdown on; a blank Blurb returns to its default
    // and leaves the file. Then Markdown off is literal and removes formatting.
    let mut after_upper_off = standard_inputs();
    set_value(&mut after_upper_off, "Title", "Cover title");
    set_formatting(
        &mut after_upper_off,
        "Title",
        Uppercase.toggled(CoverFieldFormattingToggle::Uppercase),
    );
    set_formatting(
        &mut after_upper_off,
        "Blurb",
        Uppercase.toggled(CoverFieldFormattingToggle::Uppercase),
    );
    set_formatting(&mut after_upper_off, "Volume", Markdown);
    after_upper_off.push(custom_with("Tagline", "Night", Markdown));
    after_upper_off.push(custom_with("Upper", "Shout", Uppercase));
    let after = save_fields(&fixture.book, fixture.workspace(), &after_upper_off).unwrap();
    assert_eq!(row(&after, "Title").formatting, formatting(Markdown));
    assert_eq!(row(&after, "Blurb").formatting, formatting(Markdown));
    let stored_after = cover_fields::load(&fixture.book).unwrap();
    let title = stored_after.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover title"));
    assert_eq!(title.markdown, Some(true));
    assert_eq!(title.style.text_transform, None);
    assert!(
        stored_after.get("Blurb").is_none(),
        "blank Blurb with default Markdown formatting leaves no entry"
    );
    assert!(stored_after.get("Upper").is_some());

    let mut literal = after_upper_off.clone();
    set_formatting(
        &mut literal,
        "Title",
        Markdown.toggled(CoverFieldFormattingToggle::Markdown),
    );
    let saved_literal = save_fields(&fixture.book, fixture.workspace(), &literal).unwrap();
    assert_eq!(row(&saved_literal, "Title").formatting, formatting(Literal));
    let stored_literal = cover_fields::load(&fixture.book).unwrap();
    let title = stored_literal.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Cover title"));
    assert_eq!(title.markdown, None);
    assert_eq!(title.style.text_transform, None);

    set_value(&mut literal, "Title", "");
    let cleared = save_fields(&fixture.book, fixture.workspace(), &literal).unwrap();
    assert_eq!(row(&cleared, "Title").value, "");
    assert_eq!(row(&cleared, "Title").formatting, formatting(Literal));
    assert!(
        cover_fields::load(&fixture.book)
            .unwrap()
            .get("Title")
            .is_none(),
        "blank literal Title, matching the default, leaves no entry"
    );
}

#[test]
fn hand_edited_lowercase_and_capitalize_choices_survive_until_toggled() {
    let fixture = Fixture::new(
        Some(METADATA),
        Some(BLURB),
        Some(
            "Title:\n  value: Hand Title\n  style:\n    text-transform: capitalize\n\
             Series:\n  value: Hand Series\n  style:\n    text-transform: lowercase\n",
        ),
    );
    let state = panel_state(&fixture.book, fixture.workspace()).unwrap();
    assert_eq!(
        row(&state, "Title").formatting,
        formatting(CoverFieldFormattingChoice::Capitalize)
    );
    assert_eq!(
        row(&state, "Series").formatting,
        formatting(CoverFieldFormattingChoice::Lowercase)
    );
    assert_eq!(
        row(&state, "Blurb").formatting,
        formatting(CoverFieldFormattingChoice::Markdown)
    );

    let mut inputs = standard_inputs();
    set_value(&mut inputs, "Title", "Hand Title");
    set_formatting(&mut inputs, "Title", CoverFieldFormattingChoice::Capitalize);
    set_value(&mut inputs, "Series", "Hand Series");
    set_formatting(&mut inputs, "Series", CoverFieldFormattingChoice::Lowercase);
    let saved = save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap();
    assert_eq!(
        row(&saved, "Title").formatting,
        formatting(CoverFieldFormattingChoice::Capitalize)
    );
    assert_eq!(
        row(&saved, "Series").formatting,
        formatting(CoverFieldFormattingChoice::Lowercase)
    );
    let stored = cover_fields::load(&fixture.book).unwrap();
    assert_eq!(
        stored.get("Title").unwrap().style.text_transform,
        Some(TextTransform::Capitalize)
    );
    assert_eq!(
        stored.get("Series").unwrap().style.text_transform,
        Some(TextTransform::Lowercase)
    );
    let text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    assert!(text.contains("text-transform: capitalize"), "{text}");
    assert!(text.contains("text-transform: lowercase"), "{text}");
    assert!(!text.contains("text-transform: uppercase"), "{text}");

    let upper = toggle_field_formatting(
        CoverFieldFormattingChoice::Lowercase,
        CoverFieldFormattingToggle::Uppercase,
    );
    assert_eq!(upper, formatting(CoverFieldFormattingChoice::Uppercase));
    inputs
        .iter_mut()
        .find(|field| field.name == "Series")
        .unwrap()
        .formatting = upper.choice;
    let saved_upper = save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap();
    assert_eq!(
        row(&saved_upper, "Series").formatting,
        formatting(CoverFieldFormattingChoice::Uppercase)
    );
    let stored_upper = cover_fields::load(&fixture.book).unwrap();
    assert_eq!(
        stored_upper.get("Series").unwrap().style.text_transform,
        Some(TextTransform::Uppercase)
    );
    assert_eq!(stored_upper.get("Series").unwrap().markdown, Some(true));
    let upper_text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    assert!(
        !upper_text.contains("text-transform: lowercase"),
        "{upper_text}"
    );
    assert!(
        upper_text.contains("text-transform: capitalize"),
        "{upper_text}"
    );
    assert!(
        upper_text.contains("text-transform: uppercase"),
        "{upper_text}"
    );

    let literal = toggle_field_formatting(
        CoverFieldFormattingChoice::Capitalize,
        CoverFieldFormattingToggle::Markdown,
    );
    assert_eq!(literal, formatting(CoverFieldFormattingChoice::Literal));
    inputs
        .iter_mut()
        .find(|field| field.name == "Title")
        .unwrap()
        .formatting = literal.choice;
    let saved_literal = save_fields(&fixture.book, fixture.workspace(), &inputs).unwrap();
    assert_eq!(
        row(&saved_literal, "Title").formatting,
        formatting(CoverFieldFormattingChoice::Literal)
    );
    let stored_literal = cover_fields::load(&fixture.book).unwrap();
    let title = stored_literal.get("Title").unwrap();
    assert_eq!(title.value.as_deref(), Some("Hand Title"));
    assert_eq!(title.markdown, None);
    assert_eq!(title.style.text_transform, None);
    let final_text = fs::read_to_string(&fixture.cover_yaml).unwrap();
    assert!(
        !final_text.contains("text-transform: capitalize"),
        "{final_text}"
    );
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
