//! The Metadata chapter follows the ordinary chapter contract: it is the first
//! entry in the editor workspace, it is edited and accepted by chapter id, and
//! accepting it writes the edition's publication files.

use iriebook::{
    managers::{edition_manager::EditionManager, generation_locks::ChapterGenerationLocks},
    utilities::translation_metadata::{self, MetadataBundle, MetadataField, MetadataFieldKey},
};
use iriebook_ui_common::{
    editorial_commands::{
        self, EditorChapterInput, EditorSectionKind, EditorWriteIntent, EditorWriteRequest,
    },
    editorial_sessions::EditorialSessions,
};
use std::{fs, sync::Arc};
use tempfile::TempDir;

#[test]
fn the_metadata_chapter_is_first_and_accepting_it_writes_the_files() {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("novel");
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("original.md");
    fs::write(&source, "## One\nSource one\n").unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Rebeliunea\nauthor: Andrei\n",
    )
    .unwrap();
    fs::write(folder.join("blurb.md"), "[justify] Un text.\n").unwrap();
    fs::write(
        folder.join("cover.yaml"),
        "# Custom cover variables for this book.\nVolumeDisplay: CARTEA I\n",
    )
    .unwrap();
    let created = EditionManager::create_edition(
        &source,
        iriebook::managers::edition_manager::CreateEditionRequest {
            folder_name: Some("english".into()),
            name: "English".into(),
            source_language: "ro".into(),
            target_language: "en".into(),
        },
    )
    .unwrap();
    let edition = created.manuscript_path.parent().unwrap().to_path_buf();
    let sessions = EditorialSessions::new(
        root.path().to_path_buf(),
        Arc::new(ChapterGenerationLocks::new()),
    );
    let workspace =
        editorial_commands::open(&sessions, created.manuscript_path.to_str().unwrap()).unwrap();
    let metadata = workspace
        .chapters
        .first()
        .expect("the editor has no chapters");
    assert_eq!(metadata.kind, EditorSectionKind::Metadata);
    assert_eq!(metadata.heading, None);

    let source = translation_metadata::parse(&metadata.source).unwrap();
    let fields = source
        .fields()
        .iter()
        .map(|field| MetadataField {
            key: field.key.clone(),
            value: match &field.key {
                MetadataFieldKey::Title => "Rebellion".into(),
                MetadataFieldKey::Blurb => "[justify] A text.".into(),
                MetadataFieldKey::Cover(name) if name == "VolumeDisplay" => "BOOK I".into(),
                _ => field.value.clone(),
            },
        })
        .collect();
    let text = translation_metadata::render(&MetadataBundle::new(fields).unwrap());
    let result = editorial_commands::settle(
        &sessions,
        EditorWriteRequest {
            edition_id: workspace.edition_id,
            expected_revision: workspace.revision,
            edit: Some(EditorChapterInput {
                id: metadata.id,
                text,
            }),
            intent: EditorWriteIntent::Accept {
                chapter_id: metadata.id,
            },
        },
    )
    .unwrap();
    assert!(
        result.operation_error.is_none(),
        "{:?}",
        result.operation_error
    );
    let accepted = result
        .workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata.id)
        .unwrap();
    assert!(accepted.accepted, "the metadata chapter is not accepted");
    assert_eq!(
        fs::read_to_string(edition.join("blurb.md")).unwrap(),
        "[justify] A text.\n"
    );
    let metadata_yaml = fs::read_to_string(edition.join("metadata.yaml")).unwrap();
    assert!(
        metadata_yaml.contains("title: Rebellion"),
        "{metadata_yaml}"
    );
    assert!(
        fs::read_to_string(edition.join("cover.yaml"))
            .unwrap()
            .contains("VolumeDisplay: BOOK I")
    );
}
