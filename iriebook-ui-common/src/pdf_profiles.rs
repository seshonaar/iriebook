use iriebook::engines::validation::pdf_profile::validate_pdf_profile_document;
use iriebook::resource_access::file;
use iriebook::utilities::types::{
    IdentifierDisplayMode, PdfPageProfile, PdfProfileDocument,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};

/// The per-book view of the one globally selected PDF profile.
///
/// The selection itself is a global publication option; this view only resolves
/// the selected profile against a book so its materialised `profile.json` can be
/// read or edited.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct PdfProfileState {
    pub active_profile: PdfPageProfile,
    pub active_label: String,
    pub width: String,
    pub height: String,
    pub identifier_display: IdentifierDisplayMode,
    pub profile_path: String,
}

pub fn get_pdf_profile_state(
    book_path: &Path,
    profile: PdfPageProfile,
) -> Result<PdfProfileState, String> {
    file::materialize_pdf_profile(book_path, profile).map_err(|error| error.to_string())?;
    let output_profile = profile.output_profile();
    let profile_path = file::get_pdf_profile_file(book_path, profile, "profile.json")
        .map_err(|error| error.to_string())?;

    Ok(PdfProfileState {
        active_profile: profile,
        active_label: output_profile.label.to_string(),
        width: output_profile.page.width.to_string(),
        height: output_profile.page.height.to_string(),
        identifier_display: output_profile.identifier_display,
        profile_path: path_to_string(profile_path),
    })
}

fn path_to_string(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

/// The book's full profile document, materialising the profile defaults when the
/// book has not opened it before.
pub fn get_pdf_profile_document(
    book_path: &Path,
    profile: PdfPageProfile,
) -> Result<PdfProfileDocument, String> {
    file::load_pdf_profile_document(book_path, profile).map_err(|error| error.to_string())
}

/// The pristine document for a profile, used by the editor's reset action.
pub fn pdf_profile_defaults(profile: PdfPageProfile) -> PdfProfileDocument {
    PdfProfileDocument::from(profile.output_profile())
}

/// Save the edited document after checking it still belongs to the selected
/// profile and that every field is publishable. Errors are user-facing lines.
pub fn save_pdf_profile_document(
    book_path: &Path,
    profile: PdfPageProfile,
    document: &PdfProfileDocument,
) -> Result<(), String> {
    if document.id != profile {
        return Err(format!(
            "This profile document belongs to {}, but {} is selected for the library.",
            document.id.label(),
            profile.label()
        ));
    }

    let problems = validate_pdf_profile_document(document);
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }

    file::save_pdf_profile_document(book_path, profile, document).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn profile_state_uses_the_selected_global_profile() {
        let directory = TempDir::new().unwrap();
        let book_path = directory.path().join("book.md");
        std::fs::write(&book_path, "# Book").unwrap();

        let state = get_pdf_profile_state(&book_path, PdfPageProfile::Bookbite).unwrap();

        assert_eq!(state.active_profile, PdfPageProfile::Bookbite);
        assert_eq!(state.active_label, "Bookbite");
        assert!(state.profile_path.ends_with("bookbite/profile.json"));
    }

    #[test]
    fn profile_state_has_no_cover_artwork_fields() {
        let directory = TempDir::new().unwrap();
        let book_path = directory.path().join("book.md");
        std::fs::write(&book_path, "# Book").unwrap();
        let profile_cover =
            file::get_pdf_profile_file(&book_path, PdfPageProfile::default(), "cover.jpg").unwrap();
        std::fs::create_dir_all(profile_cover.parent().unwrap()).unwrap();
        std::fs::write(&profile_cover, b"legacy").unwrap();

        let state = get_pdf_profile_state(&book_path, PdfPageProfile::default()).unwrap();
        let json = serde_json::to_value(&state).unwrap();

        assert!(json.get("cover_path").is_none());
        assert!(json.get("print_cover_path").is_none());
    }
}

#[cfg(test)]
#[path = "pdf_profile_editor_tests.rs"]
mod editor_tests;
