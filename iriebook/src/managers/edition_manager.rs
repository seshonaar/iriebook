//! Creation workflow. Edition text starts empty; no translation or paid call is implicit.

use crate::resource_access::{edition_files::EditionSeed, translation_store::TranslationStore};
use crate::utilities::translation::{EditionManifest, LanguageTag};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub struct CreateEditionRequest {
    pub folder_name: String,
    pub name: String,
    pub source_language: String,
    pub target_language: String,
}

pub struct CreatedEdition {
    pub manuscript_path: PathBuf,
    pub manifest: EditionManifest,
}

pub struct EditionManager;

impl EditionManager {
    pub fn create(&self, source: &Path, request: CreateEditionRequest) -> Result<CreatedEdition> {
        Self::create_edition(source, request)
    }

    pub fn create_edition(source: &Path, request: CreateEditionRequest) -> Result<CreatedEdition> {
        // Validate/capture publication inputs before allocating destination files.
        let language = LanguageTag::parse(&request.target_language)?;
        LanguageTag::parse(&request.source_language)?;
        let seed = EditionSeed::prepare(source, &request.folder_name, &language)?;
        let project = TranslationStore::initialize_source(source)?;
        let manifest = EditionManifest::new(
            project.source_id,
            &request.name,
            &request.source_language,
            &request.target_language,
        )?;
        let folder = seed.reserve(&request.folder_name)?;
        // A failed creation keeps its files and pending marker for explicit recovery.
        // It is never discovered as a completed book, and a retry never overwrites it.
        seed.write(&folder, &manifest).with_context(|| {
            format!(
                "Edition creation incomplete; files preserved at {}",
                folder.display()
            )
        })?;
        TranslationStore::create_edition(&folder, &manifest)?;
        seed.finish(&folder);
        Ok(CreatedEdition {
            manuscript_path: folder.join(&manifest.manuscript),
            manifest,
        })
    }
}
