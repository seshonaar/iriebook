//! Pure composition of one book's virtual book for change views.
//!
//! A translation edition stores its manuscript in ordered chapter snapshots instead
//! of one file; an original book stores it in one manuscript file. Change views
//! present either as one virtual book, folding the manuscript together with its
//! publication companions and manual guidance. No I/O happens here: callers read
//! the parts and this module fixes their order, labels and asset notices.

use std::collections::BTreeSet;

pub const EDITION_MANIFEST_PATH: &str = ".iriebook/translation/edition.json";
pub const EDITORIAL_STATE_PATH: &str = ".iriebook/translation/chapters.json";
pub const EDITION_SNAPSHOTS_PATH: &str = ".iriebook/translation/snapshots";
pub const EDITION_INSTRUCTIONS_PATH: &str = ".iriebook/translation/manual-instructions.md";
pub const SOURCE_PROJECT_PATH: &str = ".iriebook/translations/project.json";
pub const BOOK_INSTRUCTIONS_PATH: &str = ".iriebook/translations/manual-instructions.md";

pub const METADATA_FILE: &str = "metadata.yaml";
pub const COVER_FILE: &str = "cover.yaml";
pub const BLURB_FILE: &str = "blurb.md";
pub const COPYRIGHT_FILE: &str = "copyright.txt";
pub const CONTENT_IMAGES_FILE: &str = "content-images.yaml";
pub const CONFIG_FILE: &str = "config.json";

/// Publication companions folded into every book's virtual book, in display order.
pub const COMPANION_FILES: &[&str] = &[
    METADATA_FILE,
    COVER_FILE,
    BLURB_FILE,
    COPYRIGHT_FILE,
    CONTENT_IMAGES_FILE,
    CONFIG_FILE,
];

const DIFFABLE_TEXT_EXTENSIONS: &[&str] = &["md", "yaml", "yml", "json", "txt"];
const EXCLUDED_BOOK_DIRECTORIES: &[&str] = &["irie", "yard"];
const KNOWN_SATELLITE_FILES: &[&str] = &["blurb.md", "copyright.txt"];

/// The parts of one book that make up its virtual book.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VirtualBookInputs {
    pub metadata: Option<String>,
    pub cover: Option<String>,
    pub blurb: Option<String>,
    pub copyright: Option<String>,
    pub content_images: Option<String>,
    pub config: Option<String>,
    pub manuscript: String,
    pub book_guidance: Option<String>,
    pub edition_guidance: Option<String>,
    pub asset_changes: Vec<String>,
}

/// Compose one deterministic virtual book in its display order.
pub fn compose_virtual_book(inputs: &VirtualBookInputs) -> String {
    let mut sections = Vec::new();
    push_section(&mut sections, "Metadata", inputs.metadata.as_deref());
    push_section(&mut sections, "Cover", inputs.cover.as_deref());
    push_section(&mut sections, "Blurb", inputs.blurb.as_deref());
    push_section(&mut sections, "Copyright", inputs.copyright.as_deref());
    push_section(
        &mut sections,
        "Content images",
        inputs.content_images.as_deref(),
    );
    push_section(&mut sections, "Configuration", inputs.config.as_deref());
    push_section(&mut sections, "Manuscript", Some(&inputs.manuscript));
    push_section(
        &mut sections,
        "Book guidance",
        inputs.book_guidance.as_deref(),
    );
    push_section(
        &mut sections,
        "Edition guidance",
        inputs.edition_guidance.as_deref(),
    );
    if !inputs.asset_changes.is_empty() {
        sections.push(format!(
            "# Changed assets\n\n{}",
            inputs.asset_changes.join("\n")
        ));
    }
    format!("{}\n", sections.join("\n\n"))
}

fn push_section(sections: &mut Vec<String>, label: &str, content: Option<&str>) {
    let Some(content) = content else {
        return;
    };
    let body = content.trim_end_matches(['\n', '\r']);
    if body.is_empty() {
        sections.push(format!("# {label}"));
    } else {
        sections.push(format!("# {label}\n\n{body}"));
    }
}

pub fn join_folder(folder: &str, relative: &str) -> String {
    if folder.is_empty() {
        relative.to_owned()
    } else {
        format!("{folder}/{relative}")
    }
}

pub fn path_in_folder(path: &str, folder: &str) -> bool {
    if folder.is_empty() {
        !path.is_empty()
    } else {
        path.starts_with(&format!("{folder}/"))
    }
}

/// Discover edition folders from repository-relative tree paths.
pub fn edition_folders_from_files(files: &[String]) -> BTreeSet<String> {
    files
        .iter()
        .filter_map(|path| edition_folder_from_manifest_path(path))
        .collect()
}

fn edition_folder_from_manifest_path(path: &str) -> Option<String> {
    if path == EDITION_MANIFEST_PATH {
        return Some(String::new());
    }
    path.strip_suffix(&format!("/{EDITION_MANIFEST_PATH}"))
        .map(str::to_owned)
}

/// Discover source-book folders whose source identity is registered.
pub fn source_project_folders_from_files(files: &[String]) -> BTreeSet<String> {
    files
        .iter()
        .filter_map(|path| {
            if path == SOURCE_PROJECT_PATH {
                return Some(String::new());
            }
            path.strip_suffix(&format!("/{SOURCE_PROJECT_PATH}"))
                .map(str::to_owned)
        })
        .collect()
}

/// Unregistered original manuscripts, matching the library's book-discovery exclusions.
pub fn original_manuscript_candidates(
    files: &[String],
    edition_folders: &BTreeSet<String>,
    registered_folders: &BTreeSet<String>,
) -> BTreeSet<String> {
    files
        .iter()
        .filter(|path| {
            let segments: Vec<&str> = path.split('/').collect();
            if segments.len() < 2 {
                return false;
            }
            if segments.iter().any(|segment| {
                segment.starts_with('.') || EXCLUDED_BOOK_DIRECTORIES.contains(segment)
            }) {
                return false;
            }
            if registered_folders
                .iter()
                .any(|folder| path_in_folder(path, folder))
            {
                return false;
            }
            if edition_folders
                .iter()
                .any(|folder| path_in_folder(path, folder))
            {
                return false;
            }
            let Some(filename) = segments.last() else {
                return false;
            };
            let Some((stem, extension)) = filename.rsplit_once('.') else {
                return false;
            };
            if !extension.eq_ignore_ascii_case("md") || stem.is_empty() {
                return false;
            }
            let lowercase = filename.to_lowercase();
            if lowercase == "summary.md"
                || lowercase == "previous-books-template.md"
                || lowercase.contains("fixed")
                || KNOWN_SATELLITE_FILES.contains(&lowercase.as_str())
            {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

pub fn book_folder(path: &str) -> Option<String> {
    path.rsplit_once('/').map(|(folder, _)| folder.to_owned())
}

/// Source-book folder owning an edition folder created under `translations/`.
pub fn source_folder_for_edition(edition_folder: &str) -> Option<String> {
    let parts: Vec<&str> = edition_folder.split('/').collect();
    let translations_index = parts.len().checked_sub(2)?;
    if parts.get(translations_index) != Some(&"translations") {
        return None;
    }
    Some(parts[..translations_index].join("/"))
}

/// Source-book folder whose shared manual instructions changed, if this is such a path.
pub fn book_guidance_source_folder(path: &str) -> Option<String> {
    if path == BOOK_INSTRUCTIONS_PATH {
        return Some(String::new());
    }
    path.strip_suffix(&format!("/{BOOK_INSTRUCTIONS_PATH}"))
        .map(str::to_owned)
}

/// Storage paths consumed by virtual-book composition or internal state, never shown raw.
pub fn is_translation_internal_path(path: &str) -> bool {
    has_segments(path, &[".iriebook", "translation"])
        || has_segments(path, &[".iriebook", "translations"])
}

fn has_segments(path: &str, pattern: &[&str]) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    segments
        .windows(pattern.len())
        .any(|window| window == pattern)
}

/// Text files the change view can show directly outside book folders.
pub fn is_diffable_text_path(path: &str) -> bool {
    let Some((_, extension)) = path.rsplit_once('.') else {
        return false;
    };
    DIFFABLE_TEXT_EXTENSIONS
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
}

/// Editions affected by changed repository paths.
pub fn affected_edition_folders(
    changed_files: &[String],
    edition_folders: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut affected = BTreeSet::new();
    for path in changed_files {
        for edition in edition_folders {
            if path_in_folder(path, edition) {
                affected.insert(edition.clone());
            }
        }
        if let Some(source) = book_guidance_source_folder(path) {
            for edition in edition_folders {
                if source_folder_for_edition(edition).as_deref() == Some(source.as_str()) {
                    affected.insert(edition.clone());
                }
            }
        }
    }
    affected
}

/// Whether a path belongs to one of the known edition folders.
pub fn path_in_edition(path: &str, edition_folder: &str) -> bool {
    !edition_folder.is_empty() && path_in_folder(path, edition_folder)
}

pub fn companion_paths(folder: &str) -> Vec<String> {
    COMPANION_FILES
        .iter()
        .map(|file| join_folder(folder, file))
        .collect()
}

#[cfg(test)]
#[path = "virtual_book_tests.rs"]
mod tests;
