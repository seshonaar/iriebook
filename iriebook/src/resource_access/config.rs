//! Configuration loading with cascade
//!
//! Loads config from: local config.json → global ~/.iriebook/config.json → defaults

use crate::utilities::types::PdfProfileTitlePageDocument;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Compatibility view for callers that need the merged raw PDF settings and explicit
/// analysis words. It never carries language policy or legacy-default provenance.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IrieBookConfig {
    #[serde(default)]
    pub word_analysis: WordAnalysisConfig,
    #[serde(default)]
    pub pdf: PdfConfig,
}

/// Raw on-disk config. `word_analysis` keeps the storage-format provenance marker; the
/// analyzer never sees this type.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawIrieBookConfig {
    #[serde(default)]
    pub word_analysis: WordAnalysisConfigLayer,
    #[serde(default)]
    pub pdf: PdfConfig,
}

/// Engine-facing analysis config. Language policy and storage provenance stay outside it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordAnalysisConfig {
    #[serde(default)]
    pub excluded_words: HashSet<String>,
}

/// Raw analysis section, including the config-format version marker. Missing/zero means a
/// legacy section; version 2 means current explicit config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordAnalysisConfigLayer {
    #[serde(default)]
    pub defaults_version: u32,
    #[serde(flatten)]
    pub config: WordAnalysisConfig,
}

impl Default for WordAnalysisConfigLayer {
    fn default() -> Self {
        Self {
            defaults_version: 2,
            config: WordAnalysisConfig::default(),
        }
    }
}

/// One raw config layer and the issue that prevented it from loading, if any.
#[derive(Debug, Clone, Default)]
pub struct ConfigLayer {
    pub config: Option<RawIrieBookConfig>,
    pub issue: Option<String>,
}

/// Raw global and library-root config layers. A malformed layer does not discard a valid
/// one; publication can warn and use what loaded, analysis can surface the issue typed.
#[derive(Debug, Clone, Default)]
pub struct ConfigLayers {
    pub global: ConfigLayer,
    pub local: ConfigLayer,
}

impl ConfigLayers {
    pub fn issues(&self) -> impl Iterator<Item = &str> {
        [self.global.issue.as_deref(), self.local.issue.as_deref()]
            .into_iter()
            .flatten()
    }

    pub fn has_issues(&self) -> bool {
        self.issues().next().is_some()
    }

    /// Existing PDF precedence: defaults, then global, then library-root.
    pub fn merged_pdf(&self) -> PdfConfig {
        let mut pdf = PdfConfig::default();
        if let Some(global) = &self.global.config {
            pdf = global.pdf.clone();
        }
        if let Some(local) = &self.local.config {
            pdf = local.pdf.clone();
        }
        pdf
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PdfConfig {
    #[serde(default = "default_pdf_enabled")]
    pub enabled: bool,
    #[serde(default = "default_pdf_page_width")]
    pub page_width: String,
    #[serde(default = "default_pdf_page_height")]
    pub page_height: String,
    #[serde(default)]
    pub title_page: PdfProfileTitlePageDocument,
    #[serde(default = "default_pdf_font_family")]
    pub font_family: String,
    #[serde(default = "default_pdf_font_size")]
    pub font_size: String,
    #[serde(default = "default_pdf_line_spacing")]
    pub line_spacing: f64,
    #[serde(default = "default_pdf_inner_margin")]
    pub inner_margin: String,
    #[serde(default = "default_pdf_outer_margin")]
    pub outer_margin: String,
    #[serde(default = "default_pdf_top_margin")]
    pub top_margin: String,
    #[serde(default = "default_pdf_bottom_margin")]
    pub bottom_margin: String,
    #[serde(default = "default_pdf_justified")]
    pub justified: bool,
    #[serde(default = "default_pdf_engine")]
    pub pdf_engine: String,
}

impl Default for PdfConfig {
    fn default() -> Self {
        Self {
            enabled: default_pdf_enabled(),
            page_width: default_pdf_page_width(),
            page_height: default_pdf_page_height(),
            title_page: PdfProfileTitlePageDocument::default(),
            font_family: default_pdf_font_family(),
            font_size: default_pdf_font_size(),
            line_spacing: default_pdf_line_spacing(),
            inner_margin: default_pdf_inner_margin(),
            outer_margin: default_pdf_outer_margin(),
            top_margin: default_pdf_top_margin(),
            bottom_margin: default_pdf_bottom_margin(),
            justified: default_pdf_justified(),
            pdf_engine: default_pdf_engine(),
        }
    }
}

fn default_pdf_enabled() -> bool {
    true
}

fn default_pdf_page_width() -> String {
    "5.5in".to_string()
}

fn default_pdf_page_height() -> String {
    "8.5in".to_string()
}

fn default_pdf_font_family() -> String {
    "Liberation Serif".to_string()
}

fn default_pdf_font_size() -> String {
    "11pt".to_string()
}

fn default_pdf_line_spacing() -> f64 {
    1.2
}

fn default_pdf_inner_margin() -> String {
    "2.2cm".to_string()
}

fn default_pdf_outer_margin() -> String {
    "1.8cm".to_string()
}

fn default_pdf_top_margin() -> String {
    "1.8cm".to_string()
}

fn default_pdf_bottom_margin() -> String {
    "1.8cm".to_string()
}

fn default_pdf_justified() -> bool {
    true
}

fn default_pdf_engine() -> String {
    "xelatex".to_string()
}

/// Load raw configuration for callers that only need merged PDF settings and explicit
/// analysis words. This is a compatibility helper: it does not apply language defaults,
/// legacy-default interpretation or cache policy.
pub fn load_config(current_dir: &Path) -> Result<IrieBookConfig> {
    let layers = load_config_layers(current_dir);
    let mut config = IrieBookConfig::default();

    for layer in [&layers.global, &layers.local] {
        if let Some(raw) = &layer.config {
            config
                .word_analysis
                .excluded_words
                .extend(raw.word_analysis.config.excluded_words.clone());
            config.pdf = raw.pdf.clone();
        }
    }

    Ok(config)
}

/// Load the raw global and library-root layers. A missing file is an absent layer; a
/// malformed file is retained as a per-layer issue so the other valid layer is preserved.
/// Language policy is applied later by the core composer.
pub fn load_config_layers(current_dir: &Path) -> ConfigLayers {
    load_config_layers_with_home(current_dir, dirs::home_dir().as_deref())
}

pub(crate) fn load_config_layers_with_home(
    current_dir: &Path,
    home: Option<&Path>,
) -> ConfigLayers {
    let global = home
        .map(|home| ConfigLayer::from_path(home.join(".iriebook/config.json")))
        .unwrap_or_default();
    let local = ConfigLayer::from_path(current_dir.join("config.json"));
    ConfigLayers { global, local }
}

impl ConfigLayer {
    fn from_path(path: PathBuf) -> Self {
        if !path.exists() {
            return Self::default();
        }
        match try_load_config(&path) {
            Ok(config) => Self {
                config: Some(config),
                issue: None,
            },
            Err(error) => Self {
                config: None,
                issue: Some(format!("{}: {error}", path.display())),
            },
        }
    }
}

/// Create or update the editable library-root config with missing default sections.
///
/// Existing valid settings are preserved. Invalid JSON is never overwritten.
pub fn ensure_config_defaults(config_root: &Path) -> Result<()> {
    let config_path = config_root.join("config.json");
    let mut default_value = serde_json::to_value(RawIrieBookConfig::default())
        .context("Failed to serialize default config")?;

    if !config_path.exists() {
        let content = serde_json::to_string_pretty(&default_value)
            .context("Failed to serialize default config")?;
        std::fs::write(&config_path, format!("{}\n", content))
            .with_context(|| format!("Failed to write config file: {}", config_path.display()))?;
        return Ok(());
    }

    let content = std::fs::read_to_string(&config_path)
        .with_context(|| format!("Failed to read config file: {}", config_path.display()))?;
    let mut current: serde_json::Value = serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse config file: {}", config_path.display()))?;

    if !current.is_object() {
        anyhow::bail!(
            "Config file root must be a JSON object: {}",
            config_path.display()
        );
    }
    if !default_value.is_object() {
        anyhow::bail!("Default config root must be a JSON object");
    }

    // Never promote an existing legacy section by stamping a new version onto it. Only a
    // newly created file or a newly added word_analysis section gets version 2.
    if current.get("word_analysis").is_some()
        && let Some(default_word_analysis) = default_value
            .get_mut("word_analysis")
            .and_then(|value| value.as_object_mut())
    {
        default_word_analysis.remove("defaults_version");
    }

    let changed = merge_missing_defaults(&mut current, &default_value);

    if changed {
        let next_content =
            serde_json::to_string_pretty(&current).context("Failed to serialize merged config")?;
        std::fs::write(&config_path, format!("{}\n", next_content))
            .with_context(|| format!("Failed to write config file: {}", config_path.display()))?;
    }

    Ok(())
}

fn merge_missing_defaults(current: &mut serde_json::Value, defaults: &serde_json::Value) -> bool {
    let (Some(current_object), Some(default_object)) =
        (current.as_object_mut(), defaults.as_object())
    else {
        return false;
    };

    let mut changed = false;
    for (key, default_value) in default_object {
        match current_object.get_mut(key) {
            Some(current_value) if current_value.is_object() && default_value.is_object() => {
                changed |= merge_missing_defaults(current_value, default_value);
            }
            Some(_) => {}
            None => {
                current_object.insert(key.clone(), default_value.clone());
                changed = true;
            }
        }
    }

    changed
}

fn try_load_config(path: &Path) -> Result<RawIrieBookConfig> {
    if !path.exists() {
        anyhow::bail!("Config file does not exist");
    }

    let content = std::fs::read_to_string(path)?;
    let config: RawIrieBookConfig = serde_json::from_str(&content)?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn loads_default_config_when_no_files_exist() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let config = load_config(temp_dir.path())?;

        assert!(config.word_analysis.excluded_words.is_empty());

        Ok(())
    }

    #[test]
    fn loads_local_config_without_language_defaults() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let config_path = temp_dir.path().join("config.json");

        fs::write(
            &config_path,
            r#"{
            "word_analysis": {
                "excluded_words": ["custom1", "custom2"]
            }
        }"#,
        )?;

        let config = load_config(temp_dir.path())?;

        assert!(config.word_analysis.excluded_words.contains("custom1"));
        assert!(config.word_analysis.excluded_words.contains("custom2"));
        assert!(!config.word_analysis.excluded_words.contains("care"));
        assert!(!config.word_analysis.excluded_words.contains("este"));
        assert!(!config.word_analysis.excluded_words.contains("pentru"));

        Ok(())
    }

    #[test]
    fn invalid_json_falls_back_to_neutral_raw_config() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let config_path = temp_dir.path().join("config.json");

        // Write malformed JSON
        fs::write(&config_path, "{ invalid json }")?;

        // The compatibility loader ignores the bad layer; language defaults belong to the
        // analysis composer, not this raw config.
        let config = load_config(temp_dir.path())?;
        assert!(config.word_analysis.excluded_words.is_empty());

        Ok(())
    }

    #[test]
    fn missing_config_is_not_error() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let result = load_config(temp_dir.path());
        assert!(result.is_ok());
        Ok(())
    }

    #[test]
    fn default_config_has_no_language_specific_words() {
        let config = IrieBookConfig::default();
        assert!(config.word_analysis.excluded_words.is_empty());

        let raw = RawIrieBookConfig::default();
        assert_eq!(raw.word_analysis.defaults_version, 2);
        assert!(raw.word_analysis.config.excluded_words.is_empty());
    }

    #[test]
    fn default_config_has_pdf_print_defaults() {
        let config = IrieBookConfig::default();

        assert!(config.pdf.enabled);
        assert_eq!(config.pdf.page_width, "5.5in");
        assert_eq!(config.pdf.page_height, "8.5in");
        assert_eq!(config.pdf.font_family, "Liberation Serif");
        assert_eq!(config.pdf.font_size, "11pt");
        assert_eq!(config.pdf.line_spacing, 1.2);
        assert_eq!(config.pdf.inner_margin, "2.2cm");
        assert_eq!(config.pdf.outer_margin, "1.8cm");
        assert_eq!(config.pdf.top_margin, "1.8cm");
        assert_eq!(config.pdf.bottom_margin, "1.8cm");
        assert!(config.pdf.justified);
        assert_eq!(config.pdf.pdf_engine, "xelatex");
    }

    #[test]
    fn ensure_config_defaults_creates_missing_config() -> Result<()> {
        let temp_dir = TempDir::new()?;

        ensure_config_defaults(temp_dir.path())?;

        let config_path = temp_dir.path().join("config.json");
        assert!(config_path.exists());

        let config = try_load_config(&config_path)?;
        assert_eq!(config.pdf, PdfConfig::default());
        assert_eq!(config.word_analysis.defaults_version, 2);
        assert!(config.word_analysis.config.excluded_words.is_empty());

        Ok(())
    }

    #[test]
    fn ensure_config_defaults_adds_missing_pdf_section_without_removing_words() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let config_path = temp_dir.path().join("config.json");
        fs::write(
            &config_path,
            r#"{
              "word_analysis": {
                "excluded_words": ["custom"]
              }
            }"#,
        )?;

        ensure_config_defaults(temp_dir.path())?;

        let content = fs::read_to_string(&config_path)?;
        let value: serde_json::Value = serde_json::from_str(&content)?;
        assert!(value.get("pdf").is_some());

        let config = try_load_config(&config_path)?;
        assert_eq!(config.word_analysis.defaults_version, 0);
        assert!(
            config
                .word_analysis
                .config
                .excluded_words
                .contains("custom")
        );
        assert_eq!(config.pdf, PdfConfig::default());

        Ok(())
    }

    #[test]
    fn ensure_config_defaults_adds_missing_pdf_fields() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let config_path = temp_dir.path().join("config.json");
        fs::write(
            &config_path,
            r#"{
              "pdf": {
                "font_family": "Liberation Serif"
              }
            }"#,
        )?;

        ensure_config_defaults(temp_dir.path())?;

        let config = try_load_config(&config_path)?;
        assert_eq!(config.pdf.font_family, "Liberation Serif");
        assert_eq!(config.pdf.page_width, "5.5in");
        assert_eq!(config.pdf.inner_margin, "2.2cm");
        assert_eq!(config.word_analysis.defaults_version, 2);
        assert!(config.word_analysis.config.excluded_words.is_empty());

        Ok(())
    }

    #[test]
    fn ensure_config_defaults_does_not_overwrite_invalid_json() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let config_path = temp_dir.path().join("config.json");
        fs::write(&config_path, "{ invalid json }")?;

        assert!(ensure_config_defaults(temp_dir.path()).is_err());
        assert_eq!(fs::read_to_string(&config_path)?, "{ invalid json }");

        Ok(())
    }
}

#[cfg(test)]
#[path = "config_m7_tests.rs"]
mod m7_tests;
