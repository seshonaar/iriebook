use super::{
    ConfigLayer, ConfigLayers, PdfConfig, RawIrieBookConfig, ensure_config_defaults,
    load_config_layers_with_home, try_load_config,
};
use crate::engines::analysis::analysis_config::{AnalysisConfigComposer, AnalysisDefaultsKind};
use crate::utilities::translation::LanguageTag;
use std::fs;
use tempfile::TempDir;

const LEGACY_WORDS: &[&str] = &["într", "care", "este", "sunt", "dacă", "pentru"];

fn legacy_config(words: &[&str]) -> String {
    format!(
        r#"{{
  "word_analysis": {{
    "excluded_words": [{}]
  }}
}}"#,
        words
            .iter()
            .map(|word| format!("{word:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[test]
fn ensure_config_defaults_does_not_promote_an_existing_legacy_section() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("config.json");
    let mut words = LEGACY_WORDS.to_vec();
    words.push("custom");
    fs::write(&path, legacy_config(&words)).unwrap();

    ensure_config_defaults(temp.path()).unwrap();

    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(value.get("pdf").is_some());
    assert!(
        value["word_analysis"].get("defaults_version").is_none(),
        "an existing legacy section must not be promoted to version 2"
    );

    let raw = try_load_config(&path).unwrap();
    assert_eq!(raw.word_analysis.defaults_version, 0);
    assert!(raw.word_analysis.config.excluded_words.contains("custom"));
}

#[test]
fn ensure_config_defaults_keeps_an_existing_current_version() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("config.json");
    fs::write(
        &path,
        r#"{
  "word_analysis": {
    "defaults_version": 2,
    "excluded_words": ["care"]
  }
}"#,
    )
    .unwrap();

    ensure_config_defaults(temp.path()).unwrap();

    let raw = try_load_config(&path).unwrap();
    assert_eq!(raw.word_analysis.defaults_version, 2);
    assert!(raw.word_analysis.config.excluded_words.contains("care"));
}

#[test]
fn ensure_config_defaults_gives_a_new_word_section_version_two() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("config.json");
    fs::write(&path, r#"{"pdf": {"font_family": "Liberation Serif"}}"#).unwrap();

    ensure_config_defaults(temp.path()).unwrap();

    let raw = try_load_config(&path).unwrap();
    assert_eq!(raw.word_analysis.defaults_version, 2);
    assert!(raw.word_analysis.config.excluded_words.is_empty());
}

#[test]
fn load_config_layers_reads_global_and_library_versions_without_writing() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("home");
    let library = temp.path().join("library");
    fs::create_dir_all(home.join(".iriebook")).unwrap();
    fs::create_dir_all(&library).unwrap();

    let mut global_words = LEGACY_WORDS.to_vec();
    global_words.push("globalcustom");
    fs::write(
        home.join(".iriebook/config.json"),
        legacy_config(&global_words),
    )
    .unwrap();
    fs::write(
        library.join("config.json"),
        r#"{"word_analysis":{"excluded_words":["localcustom"]}}"#,
    )
    .unwrap();

    let before_global = fs::read(home.join(".iriebook/config.json")).unwrap();
    let before_local = fs::read(library.join("config.json")).unwrap();
    let layers = load_config_layers_with_home(&library, Some(&home));
    let after_global = fs::read(home.join(".iriebook/config.json")).unwrap();
    let after_local = fs::read(library.join("config.json")).unwrap();

    assert_eq!(before_global, after_global);
    assert_eq!(before_local, after_local);
    assert_eq!(
        layers
            .global
            .config
            .as_ref()
            .unwrap()
            .word_analysis
            .defaults_version,
        0
    );
    assert_eq!(
        layers
            .local
            .config
            .as_ref()
            .unwrap()
            .word_analysis
            .defaults_version,
        0
    );

    let language = LanguageTag::parse("en-US").unwrap();
    let composition = AnalysisConfigComposer::compose(
        Some(&layers.global.config.unwrap().word_analysis),
        Some(&layers.local.config.unwrap().word_analysis),
        Some(&language),
    );
    assert_eq!(composition.defaults, AnalysisDefaultsKind::English);
    assert!(composition.legacy_words_removed);
    assert!(composition.config.excluded_words.contains("globalcustom"));
    assert!(composition.config.excluded_words.contains("localcustom"));
    for &legacy in LEGACY_WORDS {
        assert!(
            !composition.config.excluded_words.contains(legacy),
            "legacy word leaked into English analysis: {legacy}"
        );
    }
}

#[test]
fn malformed_library_layer_keeps_a_valid_global_layer_and_reports_the_issue() {
    let temp = TempDir::new().unwrap();
    let home = temp.path().join("home");
    let library = temp.path().join("library");
    fs::create_dir_all(home.join(".iriebook")).unwrap();
    fs::create_dir_all(&library).unwrap();
    fs::write(
        home.join(".iriebook/config.json"),
        r#"{"word_analysis":{"excluded_words":["globalcustom"]}}"#,
    )
    .unwrap();
    fs::write(library.join("config.json"), "{ invalid json }").unwrap();

    let layers = load_config_layers_with_home(&library, Some(&home));
    assert!(layers.global.config.is_some());
    assert!(layers.global.issue.is_none());
    assert!(layers.local.config.is_none());
    assert!(layers.local.issue.is_some());
    assert!(layers.has_issues());
    assert!(
        layers
            .global
            .config
            .unwrap()
            .word_analysis
            .config
            .excluded_words
            .contains("globalcustom")
    );
}

#[test]
fn config_layers_keep_existing_local_pdf_replace_semantics() {
    let global = RawIrieBookConfig {
        pdf: PdfConfig {
            page_width: "global".into(),
            ..PdfConfig::default()
        },
        ..RawIrieBookConfig::default()
    };
    let local = RawIrieBookConfig {
        pdf: PdfConfig {
            page_height: "local".into(),
            ..PdfConfig::default()
        },
        ..RawIrieBookConfig::default()
    };
    let layers = ConfigLayers {
        global: ConfigLayer {
            config: Some(global),
            issue: None,
        },
        local: ConfigLayer {
            config: Some(local),
            issue: None,
        },
    };

    let pdf = layers.merged_pdf();
    assert_eq!(pdf.page_width, "5.5in");
    assert_eq!(pdf.page_height, "local");
}
