use iriebook::resource_access::file;
use iriebook::utilities::types::{
    BookConfig, IdentifierDisplayMode, PdfPageProfile, PdfPageProfileInfo,
    available_pdf_page_profiles,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct PdfProfileState {
    pub active_profile: PdfPageProfile,
    pub available_profiles: Vec<PdfPageProfileInfo>,
    pub active_label: String,
    pub width: String,
    pub height: String,
    pub identifier_display: IdentifierDisplayMode,
    pub profile_path: String,
}

pub fn get_pdf_profile_state(book_path: &Path) -> Result<PdfProfileState, String> {
    let config = file::load_book_config(book_path)
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    pdf_profile_state_from_config(book_path, &config)
}

pub fn set_active_pdf_profile(
    book_path: &Path,
    profile: PdfPageProfile,
) -> Result<PdfProfileState, String> {
    let config =
        file::set_active_pdf_profile(book_path, profile).map_err(|error| error.to_string())?;
    pdf_profile_state_from_config(book_path, &config)
}

fn pdf_profile_state_from_config(
    book_path: &Path,
    config: &BookConfig,
) -> Result<PdfProfileState, String> {
    let profile = config.pdf.active_profile;
    file::materialize_pdf_profile(book_path, profile).map_err(|error| error.to_string())?;
    let output_profile = profile.output_profile();
    let profile_path = file::get_pdf_profile_file(book_path, profile, "profile.json")
        .map_err(|error| error.to_string())?;

    Ok(PdfProfileState {
        active_profile: profile,
        available_profiles: available_pdf_page_profiles(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn profile_state_has_no_cover_artwork_fields() {
        let directory = TempDir::new().unwrap();
        let book_path = directory.path().join("book.md");
        std::fs::write(&book_path, "# Book").unwrap();
        let profile_cover =
            file::get_pdf_profile_file(&book_path, PdfPageProfile::default(), "cover.jpg").unwrap();
        std::fs::create_dir_all(profile_cover.parent().unwrap()).unwrap();
        std::fs::write(&profile_cover, b"legacy").unwrap();

        let state = get_pdf_profile_state(&book_path).unwrap();
        let json = serde_json::to_value(&state).unwrap();

        assert!(json.get("cover_path").is_none());
        assert!(json.get("print_cover_path").is_none());
    }
}
