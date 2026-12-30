//! Book output discovery.

use anyhow::{Context, Result};
use iriebook::resource_access::file;
use iriebook::resource_access::publication_provenance::{
    capture_current_publication_inputs, publication_output_status,
};
use iriebook::utilities::publication_provenance::{
    PublicationInputSnapshot, PublicationOutputKind, PublicationOutputStatus,
};
use iriebook::utilities::types::{PdfPageProfile, PublicationOptions};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum BookOutputFormat {
    Epub,
    Pdf,
    Azw3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct BookOutputLink {
    pub format: BookOutputFormat,
    pub path: String,
    pub display_name: String,
    pub status: PublicationOutputStatus,
}

pub fn get_available_book_outputs(
    book_path: &Path,
    options: PublicationOptions,
) -> Result<Vec<BookOutputLink>> {
    let epub_path = file::get_output_file_name(book_path).context(
        "Failed to get output paths. Ensure metadata.yaml exists with title and author fields.",
    )?;

    let pdf_path = epub_path.with_extension("pdf");
    let azw3_path = epub_path.with_extension("azw3");
    let current_inputs = capture_current_publication_inputs(book_path, options).ok();

    let mut outputs = Vec::new();

    if epub_path.exists() {
        push_output(
            &mut outputs,
            BookOutputFormat::Epub,
            epub_path.clone(),
            "epub".to_string(),
            PublicationOutputKind::Epub,
            current_inputs.as_ref(),
        );
    }

    if pdf_path.exists() {
        push_output(
            &mut outputs,
            BookOutputFormat::Pdf,
            pdf_path,
            "pdf".to_string(),
            PublicationOutputKind::Pdf,
            current_inputs.as_ref(),
        );
    }

    for profile in PdfPageProfile::ALL {
        let Ok(profile_pdf_path) = file::get_profile_pdf_path(book_path, profile) else {
            continue;
        };

        if profile_pdf_path.exists() {
            push_output(
                &mut outputs,
                BookOutputFormat::Pdf,
                profile_pdf_path,
                pdf_profile_display_name(book_path, profile),
                PublicationOutputKind::Pdf,
                current_inputs.as_ref(),
            );
        }
    }

    if azw3_path.exists() {
        push_output(
            &mut outputs,
            BookOutputFormat::Azw3,
            azw3_path,
            "azw3".to_string(),
            PublicationOutputKind::Azw3,
            current_inputs.as_ref(),
        );
    }

    Ok(outputs)
}

fn push_output(
    outputs: &mut Vec<BookOutputLink>,
    format: BookOutputFormat,
    path: PathBuf,
    display_name: String,
    kind: PublicationOutputKind,
    current_inputs: Option<&PublicationInputSnapshot>,
) {
    let status = current_inputs
        .map(|inputs| publication_output_status(inputs, kind, &path))
        .unwrap_or(PublicationOutputStatus::Unknown);
    outputs.push(BookOutputLink {
        format,
        path: path.to_string_lossy().into_owned(),
        display_name,
        status,
    });
}

fn pdf_profile_display_name(book_path: &Path, profile: PdfPageProfile) -> String {
    let profile_document = file::get_pdf_profile_file(book_path, profile, "profile.json")
        .ok()
        .and_then(|profile_path| fs::read_to_string(profile_path).ok())
        .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok())
        .and_then(|value| {
            value
                .get("label")
                .and_then(|label| label.as_str())
                .map(str::to_string)
        });

    profile_document
        .filter(|label| !label.trim().is_empty())
        .unwrap_or_else(|| profile.label().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iriebook::resource_access::publication_provenance::write_publication_output_stamp;
    use iriebook::utilities::publication_provenance::{
        PublicationOutputStaleReason, PublicationOutputStatus,
    };
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_get_available_book_outputs_requires_metadata() {
        let temp_dir = TempDir::new().unwrap();
        let book_path = temp_dir.path().join("test.md");
        fs::write(&book_path, "# Test Book").unwrap();

        let result = get_available_book_outputs(&book_path, PublicationOptions::default());
        assert!(
            result.is_err(),
            "Expected error when metadata.yaml is missing"
        );
    }

    #[test]
    fn test_get_available_book_outputs_only_returns_existing_files() {
        let temp_dir = TempDir::new().unwrap();
        let book_path = temp_dir.path().join("test.md");
        fs::write(&book_path, "# Test Book").unwrap();
        fs::write(
            temp_dir.path().join("metadata.yaml"),
            "title: Test Book\nauthor: Test Author\n",
        )
        .unwrap();

        let epub_path = file::get_output_file_name(&book_path).unwrap();
        fs::write(&epub_path, "epub").unwrap();
        fs::write(epub_path.with_extension("pdf"), "pdf").unwrap();

        let outputs =
            get_available_book_outputs(&book_path, PublicationOptions::default()).unwrap();
        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].format, BookOutputFormat::Epub);
        assert_eq!(outputs[0].display_name, "epub");
        assert_eq!(outputs[1].format, BookOutputFormat::Pdf);
        assert_eq!(outputs[1].display_name, "pdf");
    }

    #[test]
    fn test_get_available_book_outputs_returns_profile_pdf_files() {
        let temp_dir = TempDir::new().unwrap();
        let book_path = temp_dir.path().join("test.md");
        fs::write(&book_path, "# Test Book").unwrap();
        fs::write(
            temp_dir.path().join("metadata.yaml"),
            "title: Test Book\nauthor: Test Author\n",
        )
        .unwrap();

        let epub_path = file::get_output_file_name(&book_path).unwrap();
        let output_dir = epub_path.parent().unwrap();
        let bookbite_pdf_path = output_dir
            .join("bookbite")
            .join(epub_path.file_name().unwrap())
            .with_extension("pdf");
        let draft_pdf_path = output_dir
            .join("draft_2_digital")
            .join(epub_path.file_name().unwrap())
            .with_extension("pdf");
        fs::create_dir_all(bookbite_pdf_path.parent().unwrap()).unwrap();
        fs::create_dir_all(draft_pdf_path.parent().unwrap()).unwrap();
        fs::write(&bookbite_pdf_path, "bookbite pdf").unwrap();
        fs::write(&draft_pdf_path, "draft pdf").unwrap();

        let outputs =
            get_available_book_outputs(&book_path, PublicationOptions::default()).unwrap();

        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].format, BookOutputFormat::Pdf);
        assert_eq!(outputs[0].display_name, "Draft2Digital");
        assert_eq!(outputs[0].path, draft_pdf_path.to_string_lossy());
        assert_eq!(outputs[1].format, BookOutputFormat::Pdf);
        assert_eq!(outputs[1].display_name, "Bookbite");
        assert_eq!(outputs[1].path, bookbite_pdf_path.to_string_lossy());
    }

    #[test]
    fn test_get_available_book_outputs_uses_profile_json_label() {
        let temp_dir = TempDir::new().unwrap();
        let book_path = temp_dir.path().join("test.md");
        fs::write(&book_path, "# Test Book").unwrap();
        fs::write(
            temp_dir.path().join("metadata.yaml"),
            "title: Test Book\nauthor: Test Author\n",
        )
        .unwrap();

        let epub_path = file::get_output_file_name(&book_path).unwrap();
        let bookbite_pdf_path = epub_path
            .parent()
            .unwrap()
            .join("bookbite")
            .join(epub_path.file_name().unwrap())
            .with_extension("pdf");
        let bookbite_profile_path = temp_dir.path().join("profiles/pdf/bookbite/profile.json");
        fs::create_dir_all(bookbite_pdf_path.parent().unwrap()).unwrap();
        fs::create_dir_all(bookbite_profile_path.parent().unwrap()).unwrap();
        fs::write(&bookbite_pdf_path, "bookbite pdf").unwrap();
        fs::write(
            bookbite_profile_path,
            r#"{
  "id": "bookbite",
  "label": "Bookbite print",
  "page": { "width": "148mm", "height": "210mm" },
  "render": { "pdf_engine": "xelatex" },
  "copyright": { "type": "standard" }
}"#,
        )
        .unwrap();

        let outputs =
            get_available_book_outputs(&book_path, PublicationOptions::default()).unwrap();

        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].format, BookOutputFormat::Pdf);
        assert_eq!(outputs[0].display_name, "Bookbite print");
        assert_eq!(outputs[0].path, bookbite_pdf_path.to_string_lossy());
    }

    #[test]
    fn test_get_available_book_outputs_reports_freshness_statuses() {
        let temp_dir = TempDir::new().unwrap();
        let book_path = temp_dir.path().join("test.md");
        fs::write(&book_path, "# Test Book").unwrap();
        fs::write(
            temp_dir.path().join("metadata.yaml"),
            "title: Test Book\nauthor: Test Author\n",
        )
        .unwrap();
        let options = PublicationOptions {
            embed_cover: false,
            ..PublicationOptions::default()
        };
        let epub_path = file::get_output_file_name(&book_path).unwrap();
        let pdf_path = epub_path.with_extension("pdf");
        fs::write(&epub_path, "epub").unwrap();
        fs::write(&pdf_path, "pdf").unwrap();
        let inputs = capture_current_publication_inputs(&book_path, options).unwrap();
        write_publication_output_stamp(&epub_path, &inputs).unwrap();
        write_publication_output_stamp(&pdf_path, &inputs).unwrap();

        let outputs = get_available_book_outputs(&book_path, options).unwrap();
        assert_eq!(outputs.len(), 2);
        let built_at = match &outputs[0].status {
            PublicationOutputStatus::Fresh { built_at } => built_at.clone(),
            other => panic!("expected fresh, got {other:?}"),
        };
        assert!(matches!(
            outputs[1].status,
            PublicationOutputStatus::Fresh { .. }
        ));

        fs::write(&book_path, "# Test Book\n\nChanged manuscript.\n").unwrap();
        let outputs = get_available_book_outputs(&book_path, options).unwrap();
        for output in outputs {
            assert_eq!(
                output.status,
                PublicationOutputStatus::Outdated {
                    built_at: built_at.clone(),
                    reasons: vec![PublicationOutputStaleReason::ManuscriptChanged],
                }
            );
        }
    }
}
