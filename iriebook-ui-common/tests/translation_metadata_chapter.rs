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

#[test]
fn the_session_previews_and_applies_a_metadata_refresh_from_the_original() {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("novel");
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("original.md");
    fs::write(&source, "## One\nSource one\n").unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Titlu\nauthor: Andrei\n",
    )
    .unwrap();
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
    let opened =
        editorial_commands::open(&sessions, created.manuscript_path.to_str().unwrap()).unwrap();
    let metadata = opened.chapters.first().unwrap();
    let translated = translation_metadata::render(
        &MetadataBundle::new(
            translation_metadata::parse(&metadata.source)
                .unwrap()
                .fields()
                .iter()
                .map(|field| MetadataField {
                    key: field.key.clone(),
                    value: if field.key == MetadataFieldKey::Title {
                        "Title".into()
                    } else {
                        field.value.clone()
                    },
                })
                .collect(),
        )
        .unwrap(),
    );
    let accepted = editorial_commands::settle(
        &sessions,
        EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            edit: Some(EditorChapterInput {
                id: metadata.id,
                text: translated,
            }),
            intent: EditorWriteIntent::Accept {
                chapter_id: metadata.id,
            },
        },
    )
    .unwrap();
    let accepted = accepted.workspace;

    fs::write(
        folder.join("metadata.yaml"),
        "title: Titlu nou\nauthor: Andrei\n",
    )
    .unwrap();
    let preview = editorial_commands::metadata_refresh_preview(
        &sessions,
        iriebook_ui_common::editorial_commands::MetadataRefreshRequest {
            edition_id: accepted.edition_id,
            expected_revision: accepted.revision,
        },
    )
    .unwrap();
    assert_eq!(preview.fields.len(), 1);
    assert_eq!(preview.fields[0].label, "Title");
    assert_eq!(preview.fields[0].action, "changed");
    assert!(preview.fields[0].translation_kept);

    let refreshed = editorial_commands::settle(
        &sessions,
        EditorWriteRequest {
            edition_id: accepted.edition_id,
            expected_revision: accepted.revision,
            edit: None,
            intent: EditorWriteIntent::RefreshMetadata,
        },
    )
    .unwrap();
    assert!(refreshed.operation_error.is_none());
    let metadata_chapter = refreshed
        .workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata.id)
        .unwrap();
    assert!(metadata_chapter.source.contains("Titlu nou"));
    assert!(metadata_chapter.text.contains("Title"));
    // Acceptance is history; the publication file still holds the accepted value.
    assert!(
        fs::read_to_string(edition.join("metadata.yaml"))
            .unwrap()
            .contains("title: Title")
    );

    let accepted_again = editorial_commands::settle(
        &sessions,
        EditorWriteRequest {
            edition_id: refreshed.workspace.edition_id,
            expected_revision: refreshed.workspace.revision,
            edit: None,
            intent: EditorWriteIntent::Accept {
                chapter_id: metadata.id,
            },
        },
    )
    .unwrap();
    assert!(accepted_again.operation_error.is_none());
    assert!(
        fs::read_to_string(edition.join("metadata.yaml"))
            .unwrap()
            .contains("title: Title")
    );
}

#[test]
fn first_acceptance_after_a_metadata_refresh_writes_the_new_source_value() {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("novel");
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("original.md");
    fs::write(&source, "## One\nSource one\n").unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Titlu\nauthor: Andrei\n",
    )
    .unwrap();
    fs::write(folder.join("copyright.txt"), "Copyright 2025\n").unwrap();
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
    let opened =
        editorial_commands::open(&sessions, created.manuscript_path.to_str().unwrap()).unwrap();
    let metadata_id = opened.chapters.first().unwrap().id;
    let state = sessions.open(&edition).unwrap();
    let metadata_state = state.saved.state.metadata.as_ref().unwrap();
    assert_eq!(
        metadata_state.applied.as_ref(),
        Some(&metadata_state.source),
        "a fresh metadata chapter applies the source projection that edition creation wrote"
    );

    // The original book changes after the edition was created but before the
    // first acceptance. Refresh is the explicit way to bring the new value in.
    fs::write(folder.join("copyright.txt"), "Copyright 2026\n").unwrap();
    let preview = editorial_commands::metadata_refresh_preview(
        &sessions,
        iriebook_ui_common::editorial_commands::MetadataRefreshRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
        },
    )
    .unwrap();
    assert!(
        preview
            .fields
            .iter()
            .any(|field| field.label == "Copyright page"),
        "the refresh preview must name the changed copyright"
    );
    let refreshed = editorial_commands::settle(
        &sessions,
        EditorWriteRequest {
            edition_id: opened.edition_id,
            expected_revision: opened.revision,
            edit: None,
            intent: EditorWriteIntent::RefreshMetadata,
        },
    )
    .unwrap();
    assert!(refreshed.operation_error.is_none());
    let refreshed_metadata = refreshed
        .workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata_id)
        .unwrap();
    assert!(
        refreshed_metadata.text.contains("Copyright 2026"),
        "the untranslated copyright follows the refreshed source"
    );

    let accepted = editorial_commands::settle(
        &sessions,
        EditorWriteRequest {
            edition_id: refreshed.workspace.edition_id,
            expected_revision: refreshed.workspace.revision,
            edit: None,
            intent: EditorWriteIntent::Accept {
                chapter_id: metadata_id,
            },
        },
    )
    .unwrap();
    assert!(
        accepted.operation_error.is_none(),
        "accepting a freshly refreshed metadata chapter must not look like an external edit: {:?}",
        accepted.operation_error
    );
    assert_eq!(
        fs::read_to_string(edition.join("copyright.txt")).unwrap(),
        "Copyright 2026\n"
    );
    let accepted_metadata = accepted
        .workspace
        .chapters
        .iter()
        .find(|chapter| chapter.id == metadata_id)
        .unwrap();
    assert!(accepted_metadata.accepted);
}
