use iriebook::{
    managers::{
        edition_manager::{CreateEditionRequest, EditionManager},
        editorial_drafts::EditorialDraftManager,
        editorial_manager::EditorialManager,
    },
    utilities::translation_metadata::{self, MetadataBundle, MetadataField, MetadataFieldKey},
};
use std::{fs, sync::Arc};
use tempfile::TempDir;

struct Fixture {
    _root: TempDir,
    source: std::path::PathBuf,
    edition: std::path::PathBuf,
}

fn fixture() -> Fixture {
    let root = TempDir::new().unwrap();
    let folder = root.path().join("book");
    fs::create_dir_all(&folder).unwrap();
    let source = folder.join("novel.md");
    fs::write(&source, "## Chapter one\n\nOriginal prose.\n").unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Rebeliunea călărețului\nauthor: Andrei Popescu\nbelongs-to-collection: Cronicile Nordului\nrights: Toate drepturile rezervate.\nlanguage: ro\n",
    )
    .unwrap();
    fs::write(
        folder.join("blurb.md"),
        "[justify] Când regele dispare, **un călăreț** știe de ce.\n",
    )
    .unwrap();
    fs::write(
        folder.join("copyright.txt"),
        "Responsabilitatea pentru conținut aparține autorului.\n",
    )
    .unwrap();
    fs::write(
        folder.join("cover.yaml"),
        "# Custom cover variables for this book.\nVolumeDisplay: CARTEA I\n",
    )
    .unwrap();
    let created = EditionManager::create_edition(
        &source,
        CreateEditionRequest {
            folder_name: Some("english".into()),
            name: "English".into(),
            source_language: "ro".into(),
            target_language: "en".into(),
        },
    )
    .unwrap();
    let edition = created.manuscript_path.parent().unwrap().to_path_buf();
    Fixture {
        _root: root,
        source,
        edition,
    }
}

fn translated(source_text: &str) -> String {
    let source = translation_metadata::parse(source_text).unwrap();
    let fields = source
        .fields()
        .iter()
        .map(|field| MetadataField {
            key: field.key.clone(),
            value: match &field.key {
                MetadataFieldKey::Title => "The Rider's Rebellion".into(),
                MetadataFieldKey::Series => "Chronicles of the North".into(),
                MetadataFieldKey::Rights => "All rights reserved.".into(),
                MetadataFieldKey::Blurb => {
                    "[justify] When the king disappears, **one rider** knows why.".into()
                }
                MetadataFieldKey::Copyright => {
                    "Responsibility for the content belongs to the author.".into()
                }
                MetadataFieldKey::Cover(name) if name == "VolumeDisplay" => "BOOK I".into(),
                _ => field.value.clone(),
            },
        })
        .collect();
    translation_metadata::render(&MetadataBundle::new(fields).unwrap())
}

#[test]
fn a_translation_edition_starts_with_one_unaccepted_metadata_chapter() {
    let fixture = fixture();
    let editorial = EditorialManager::default();
    let workspace = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let metadata = workspace.metadata.expect("metadata chapter is missing");
    assert_eq!(metadata.source, metadata.working);
    assert!(!metadata.edited_since_acceptance);
    let source = translation_metadata::parse(&metadata.source).unwrap();
    assert_eq!(source.title(), Some("Rebeliunea călărețului"));
    assert_eq!(source.cover_field("VolumeDisplay"), Some("CARTEA I"));
    assert!(source.blurb().unwrap().contains("**un călăreț**"));
    assert_eq!(workspace.chapters.len(), 1);
}

#[test]
fn an_existing_translation_gains_the_metadata_chapter_on_its_first_clean_open() {
    let fixture = fixture();
    let editorial = EditorialManager::default();
    let workspace = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    // Editions created before the feature had no companion files at all.
    for file in ["blurb.md", "copyright.txt", "cover.yaml"] {
        fs::remove_file(fixture.edition.join(file)).unwrap();
    }
    let current = workspace.state;
    // Simulate an edition written before the metadata chapter existed.
    let mut legacy = current.clone();
    legacy.metadata = None;
    legacy.revision = uuid::Uuid::new_v4();
    {
        let lease =
            iriebook::resource_access::editorial_store::EditorialStore::lease(&fixture.edition)
                .unwrap();
        lease.prepare(Some(&current), &legacy, None).unwrap();
        lease.finish().unwrap();
    }
    let reopened = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let metadata = reopened
        .metadata
        .expect("legacy edition did not gain metadata");
    assert_eq!(metadata.source, metadata.working);
    assert!(metadata.working.contains("## Title"));
    assert!(metadata.working.contains("## Back-cover blurb"));
    assert!(metadata.working.contains("## Cover text: VolumeDisplay"));
    assert!(
        reopened
            .state
            .metadata
            .as_ref()
            .unwrap()
            .acceptances
            .is_empty()
    );
    // The upgrade restores the companions older editions never copied, without
    // rewriting their values.
    assert!(fixture.edition.join("blurb.md").exists());
    assert!(fixture.edition.join("cover.yaml").exists());
    assert!(fixture.edition.join("copyright.txt").exists());
    assert!(
        fs::read_to_string(fixture.edition.join("blurb.md"))
            .unwrap()
            .contains("Când regele")
    );
}

#[test]
fn saving_the_metadata_chapter_does_not_touch_publication_files() {
    let fixture = fixture();
    let editorial = Arc::new(EditorialManager::default());
    let drafts = EditorialDraftManager::new(editorial.clone());
    let workspace = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let metadata_id = workspace.metadata.as_ref().unwrap().id;
    let checkpoint = drafts.start(&fixture.edition).unwrap();
    let text = translated(&workspace.metadata.as_ref().unwrap().source);
    let edited = drafts
        .edit(&fixture.edition, &checkpoint, metadata_id, &text)
        .unwrap();
    drafts.flush(&fixture.edition, &edited).unwrap();
    assert!(
        fs::read_to_string(fixture.edition.join("blurb.md"))
            .unwrap()
            .contains("Când regele")
    );
    let saved = editorial.open(&fixture.edition).unwrap();
    assert_eq!(saved.metadata.unwrap().working, text);
}

#[test]
fn accepting_the_metadata_chapter_writes_every_translated_file() {
    let fixture = fixture();
    let editorial = Arc::new(EditorialManager::default());
    let drafts = EditorialDraftManager::new(editorial.clone());
    let workspace = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let metadata_id = workspace.metadata.as_ref().unwrap().id;
    let checkpoint = drafts.start(&fixture.edition).unwrap();
    let text = translated(&workspace.metadata.as_ref().unwrap().source);
    let edited = drafts
        .edit(&fixture.edition, &checkpoint, metadata_id, &text)
        .unwrap();
    let accepted = drafts
        .accept(&fixture.edition, &edited, metadata_id)
        .unwrap();
    assert_eq!(accepted.metadata.as_ref().unwrap().id, metadata_id);

    let blurb = fs::read_to_string(fixture.edition.join("blurb.md")).unwrap();
    assert!(blurb.contains("**one rider**"), "{blurb}");
    let metadata = fs::read_to_string(fixture.edition.join("metadata.yaml")).unwrap();
    assert!(
        metadata.contains("title: The Rider's Rebellion"),
        "{metadata}"
    );
    assert!(metadata.contains("language: en"), "{metadata}");
    let copyright = fs::read_to_string(fixture.edition.join("copyright.txt")).unwrap();
    assert!(copyright.contains("Responsibility for the content"));
    let cover = fs::read_to_string(fixture.edition.join("cover.yaml")).unwrap();
    assert!(cover.contains("VolumeDisplay: BOOK I"), "{cover}");

    let reopened = editorial.open(&fixture.edition).unwrap();
    let record = reopened.state.metadata.as_ref().unwrap();
    assert_eq!(record.acceptances.len(), 1);
    assert_eq!(record.applied.as_ref(), Some(&record.working));
    assert_eq!(
        record.acceptances.last().unwrap().translation,
        record.working
    );
}

#[test]
fn an_invalid_blurb_or_an_external_change_refuses_acceptance() {
    let fixture = fixture();
    let editorial = Arc::new(EditorialManager::default());
    let drafts = EditorialDraftManager::new(editorial.clone());
    let workspace = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let metadata_id = workspace.metadata.as_ref().unwrap().id;
    let checkpoint = drafts.start(&fixture.edition).unwrap();
    let text =
        translated(&workspace.metadata.as_ref().unwrap().source).replace("[justify]", "[center]");
    let edited = drafts
        .edit(&fixture.edition, &checkpoint, metadata_id, &text)
        .unwrap();
    let error = drafts
        .accept(&fixture.edition, &edited, metadata_id)
        .unwrap_err()
        .to_string();
    assert!(error.contains("square-bracket markers"), "{error}");

    let checkpoint = drafts.start(&fixture.edition).unwrap();
    let text = translated(&workspace.metadata.as_ref().unwrap().source);
    let edited = drafts
        .edit(&fixture.edition, &checkpoint, metadata_id, &text)
        .unwrap();
    fs::write(
        fixture.edition.join("blurb.md"),
        "[justify] Someone edited this outside IrieBook.\n",
    )
    .unwrap();
    let error = drafts
        .accept(&fixture.edition, &edited, metadata_id)
        .unwrap_err()
        .to_string();
    assert!(error.contains("changed outside the editor"), "{error}");
}

#[test]
fn refreshing_from_the_original_book_preserves_translations_and_history() {
    let fixture = fixture();
    let editorial = Arc::new(EditorialManager::default());
    let drafts = EditorialDraftManager::new(editorial.clone());
    let workspace = editorial
        .initialize(&fixture.source, &fixture.edition)
        .unwrap();
    let metadata_id = workspace.metadata.as_ref().unwrap().id;
    let checkpoint = drafts.start(&fixture.edition).unwrap();
    let text = translated(&workspace.metadata.as_ref().unwrap().source);
    let edited = drafts
        .edit(&fixture.edition, &checkpoint, metadata_id, &text)
        .unwrap();
    let accepted = drafts
        .accept(&fixture.edition, &edited, metadata_id)
        .unwrap();
    let applied = accepted.baseline.metadata.as_ref().unwrap().applied.clone();

    let source_folder = fixture.source.parent().unwrap();
    fs::write(
        source_folder.join("metadata.yaml"),
        "title: Titlu schimbat\nauthor: Andrei Popescu\nbelongs-to-collection: Cronicile Nordului\nrights: Drepturi noi.\nlanguage: ro\n",
    )
    .unwrap();
    fs::write(
        source_folder.join("blurb.md"),
        "[justify] Un text nou pentru copertă.\n",
    )
    .unwrap();
    fs::write(
        source_folder.join("cover.yaml"),
        "# Custom cover variables for this book.\nVolumeDisplay: CARTEA I\nTagline: Un jurământ nou.\n",
    )
    .unwrap();

    let preview = drafts
        .metadata_refresh_preview(&fixture.source, &fixture.edition, &accepted)
        .unwrap();
    assert!(preview.fields.iter().any(|field| {
        field.key == MetadataFieldKey::Title
            && field.action == translation_metadata::MetadataRefreshAction::Changed
            && field.translation_kept
    }));
    assert!(preview.fields.iter().any(|field| {
        field.key == MetadataFieldKey::Cover("Tagline".into())
            && field.action == translation_metadata::MetadataRefreshAction::Added
    }));

    let refreshed = drafts
        .refresh_metadata(&fixture.source, &fixture.edition, &accepted)
        .unwrap();
    let metadata = refreshed.baseline.metadata.as_ref().unwrap();
    assert_eq!(metadata.acceptances.len(), 1);
    assert_eq!(metadata.applied, applied);
    let working = translation_metadata::parse(
        &iriebook::resource_access::editorial_store::EditorialStore::read_snapshot(
            &fixture.edition,
            &refreshed.metadata.as_ref().unwrap().text,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(working.title(), Some("The Rider's Rebellion"));
    assert_eq!(
        working.blurb(),
        Some("[justify] When the king disappears, **one rider** knows why.")
    );
    assert_eq!(working.cover_field("Tagline"), Some("Un jurământ nou."));
    // Publication files still hold the last accepted projection.
    let metadata_yaml = fs::read_to_string(fixture.edition.join("metadata.yaml")).unwrap();
    assert!(
        metadata_yaml.contains("title: The Rider's Rebellion"),
        "{metadata_yaml}"
    );

    // Accepting again writes the preserved wording under the new source.
    let accepted_again = drafts
        .accept(&fixture.edition, &refreshed, metadata_id)
        .unwrap();
    assert_eq!(
        accepted_again
            .baseline
            .metadata
            .as_ref()
            .unwrap()
            .acceptances
            .len(),
        2
    );
    assert!(
        fs::read_to_string(fixture.edition.join("metadata.yaml"))
            .unwrap()
            .contains("title: The Rider's Rebellion")
    );
}
