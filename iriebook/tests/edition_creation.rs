use iriebook::managers::edition_manager::{CreateEditionRequest, EditionManager};
use iriebook::resource_access::{file, translation_store::TranslationStore};
use std::{fs, path::Path};
use tempfile::TempDir;

fn original(root: &Path) -> std::path::PathBuf {
    let folder = root.join("original");
    fs::create_dir(&folder).unwrap();
    let manuscript = folder.join("novel.md");
    fs::write(&manuscript, "## Chapter one\nOriginal prose\n").unwrap();
    fs::write(folder.join("metadata.yaml"), "---\ntitle: Original title\nauthor: Author Name\nlanguage: ro\ncover-image: artwork/front.jpg\ncustom-field: preserve me\n---\n").unwrap();
    fs::create_dir(folder.join("artwork")).unwrap();
    fs::write(folder.join("artwork/front.jpg"), b"cover bytes").unwrap();
    fs::write(folder.join("artwork/scene.png"), b"scene image").unwrap();
    fs::write(folder.join("cover.jpg"), b"thumbnail cover").unwrap();
    fs::create_dir(folder.join("images")).unwrap();
    fs::write(folder.join("images/map.png"), b"map bytes").unwrap();
    fs::write(folder.join(".env"), "SECRET=private").unwrap();
    fs::write(folder.join("google-docs.json"), "source link").unwrap();
    manuscript
}

fn request(folder: &str) -> CreateEditionRequest {
    CreateEditionRequest {
        folder_name: Some(folder.into()),
        name: "Literary English".into(),
        source_language: "ro".into(),
        target_language: "en".into(),
    }
}

#[test]
fn creation_forks_assets_and_metadata_but_not_source_text_or_local_configuration() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let created = EditionManager::create_edition(&source, request("english")).unwrap();
    let folder = created.manuscript_path.parent().unwrap();
    assert_eq!(fs::read_to_string(&created.manuscript_path).unwrap(), "");
    let metadata = file::load_metadata(&created.manuscript_path)
        .unwrap()
        .unwrap();
    assert_eq!(metadata.language.as_deref(), Some("en"));
    assert_eq!(metadata.title, "Original title");
    assert_eq!(metadata.author, "Author Name");
    assert!(
        fs::read_to_string(folder.join("metadata.yaml"))
            .unwrap()
            .contains("custom-field: preserve me")
    );
    assert_eq!(
        fs::read(folder.join("artwork/front.jpg")).unwrap(),
        b"cover bytes"
    );
    assert_eq!(
        fs::read(folder.join("artwork/scene.png")).unwrap(),
        b"scene image"
    );
    assert_eq!(
        fs::read(folder.join("images/map.png")).unwrap(),
        b"map bytes"
    );
    assert_eq!(
        fs::read(folder.join("cover.jpg")).unwrap(),
        b"thumbnail cover"
    );
    assert!(!folder.join("google-docs.json").exists());
    assert!(!folder.join(".env").exists());
    assert_eq!(
        created.manifest.source_id,
        TranslationStore::load_source(source.parent().unwrap())
            .unwrap()
            .unwrap()
            .source_id
    );
    assert_eq!(
        Some(created.manifest),
        TranslationStore::load_edition(folder).unwrap()
    );
    fs::write(folder.join("cover.jpg"), b"edition-only cover").unwrap();
    fs::write(folder.join("metadata.yaml"), "title: Edition title\n").unwrap();
    assert_eq!(
        fs::read(source.parent().unwrap().join("cover.jpg")).unwrap(),
        b"thumbnail cover"
    );
    assert_eq!(
        file::load_metadata(&source).unwrap().unwrap().title,
        "Original title"
    );
}

#[test]
fn creation_copies_the_companion_and_cover_text_the_translator_must_translate() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let folder = source.parent().unwrap();
    fs::write(folder.join("blurb.md"), "[justify] Un text de copertă.\n").unwrap();
    fs::write(
        folder.join("copyright.txt"),
        "Toate drepturile rezervate.\n",
    )
    .unwrap();
    fs::write(
        folder.join("cover.yaml"),
        "# Custom cover variables for this book.\nVolumeDisplay: CARTEA I\nTagline: Un jurământ.\n",
    )
    .unwrap();

    let created = EditionManager::create_edition(&source, request("english")).unwrap();
    let edition = created.manuscript_path.parent().unwrap();
    assert_eq!(
        fs::read_to_string(edition.join("blurb.md")).unwrap(),
        "[justify] Un text de copertă.\n"
    );
    assert_eq!(
        fs::read_to_string(edition.join("copyright.txt")).unwrap(),
        "Toate drepturile rezervate.\n"
    );
    assert_eq!(
        fs::read_to_string(edition.join("cover.yaml")).unwrap(),
        "# Custom cover variables for this book.\nVolumeDisplay: CARTEA I\nTagline: Un jurământ.\n"
    );
    // The source keeps its own copies; the edition is independent.
    fs::write(edition.join("blurb.md"), "translated").unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("blurb.md")).unwrap(),
        "[justify] Un text de copertă.\n"
    );
}

#[cfg(unix)]
#[test]
fn creation_refuses_a_symlinked_companion_file() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let folder = source.parent().unwrap();
    fs::write(root.path().join("outside-blurb.md"), "outside").unwrap();
    std::os::unix::fs::symlink(
        root.path().join("outside-blurb.md"),
        folder.join("blurb.md"),
    )
    .unwrap();
    assert!(EditionManager::create_edition(&source, request("english")).is_err());
}

#[test]
fn multiple_same_language_editions_are_allowed_but_existing_directories_are_never_reused() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let first = EditionManager::create_edition(&source, request("english-one")).unwrap();
    let second = EditionManager::create_edition(&source, request("english-two")).unwrap();
    assert_ne!(first.manifest.edition_id, second.manifest.edition_id);
    assert_eq!(first.manifest.source_id, second.manifest.source_id);
    fs::write(&first.manuscript_path, "Precious translated prose").unwrap();
    assert!(EditionManager::create_edition(&source, request("english-one")).is_err());
    assert_eq!(
        fs::read_to_string(first.manuscript_path).unwrap(),
        "Precious translated prose"
    );
    let reserved = source.parent().unwrap().join("translations/reserved");
    fs::create_dir(&reserved).unwrap();
    assert!(EditionManager::create_edition(&source, request("reserved")).is_err());
    assert_eq!(fs::read_dir(reserved).unwrap().count(), 0);
}

#[test]
fn automatic_folders_use_normalized_languages_and_skip_occupied_paths() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let translations = source.parent().unwrap().join("translations");
    let automatic = |language: &str| CreateEditionRequest {
        folder_name: None,
        target_language: language.into(),
        ..request("unused")
    };

    let first = EditionManager::create_edition(&source, automatic("EN")).unwrap();
    assert_eq!(first.manuscript_path, translations.join("en/manuscript.md"));
    fs::write(&first.manuscript_path, "Keep first draft").unwrap();
    let second = EditionManager::create_edition(&source, automatic("en")).unwrap();
    assert_eq!(
        second.manuscript_path,
        translations.join("en-2/manuscript.md")
    );
    assert_ne!(first.manifest.edition_id, second.manifest.edition_id);
    fs::write(translations.join("en-3"), "Keep occupied path").unwrap();
    let third = EditionManager::create_edition(&source, automatic("en")).unwrap();
    assert_eq!(
        third.manuscript_path,
        translations.join("en-4/manuscript.md")
    );
    assert_eq!(
        fs::read_to_string(first.manuscript_path).unwrap(),
        "Keep first draft"
    );
    assert_eq!(
        fs::read_to_string(translations.join("en-3")).unwrap(),
        "Keep occupied path"
    );
    let regional = EditionManager::create_edition(&source, automatic("en-GB")).unwrap();
    assert_eq!(
        regional.manuscript_path,
        translations.join("en-gb/manuscript.md")
    );
    let reserved = EditionManager::create_edition(&source, automatic("con")).unwrap();
    assert_eq!(
        reserved.manuscript_path,
        translations.join("edition-con/manuscript.md")
    );
}

#[test]
fn concurrent_automatic_reservations_allocate_distinct_folders() {
    use iriebook::resource_access::edition_files::EditionSeed;
    use iriebook::utilities::translation::LanguageTag;

    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let start = std::sync::Barrier::new(2);
    let reserve = || {
        let seed = EditionSeed::prepare(&source, None, &LanguageTag::parse("en").unwrap()).unwrap();
        start.wait();
        seed.reserve().unwrap()
    };

    let folders = std::thread::scope(|scope| {
        let first = scope.spawn(reserve);
        let second = scope.spawn(reserve);
        [first.join().unwrap(), second.join().unwrap()]
    });
    let translations = source.parent().unwrap().join("translations");
    assert!(folders.contains(&translations.join("en")));
    assert!(folders.contains(&translations.join("en-2")));
}

#[test]
fn editions_cannot_be_used_as_new_originals() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let edition = EditionManager::create_edition(&source, request("english")).unwrap();
    assert!(EditionManager::create_edition(&edition.manuscript_path, request("nested")).is_err());
    let nested = edition
        .manuscript_path
        .parent()
        .unwrap()
        .join("images/notes.md");
    fs::write(&nested, "Auxiliary text").unwrap();
    assert!(EditionManager::create_edition(&nested, request("nested")).is_err());
}

#[test]
fn unsafe_destination_names_and_external_asset_references_are_rejected_before_creation() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    for folder in [
        "",
        "..",
        "../escape",
        "/absolute",
        ".hidden",
        "en\\escape",
        "CON",
        "trailing.",
    ] {
        assert!(
            EditionManager::create_edition(&source, request(folder)).is_err(),
            "{folder:?}"
        );
    }
    assert!(!source.parent().unwrap().join("translations").exists());
    fs::write(
        source.parent().unwrap().join("metadata.yaml"),
        "cover-image: ../../outside.jpg\n",
    )
    .unwrap();
    assert!(EditionManager::create_edition(&source, request("english")).is_err());
    assert!(!source.parent().unwrap().join("translations").exists());
}

#[cfg(unix)]
#[test]
fn symlinked_asset_directories_or_destination_roots_are_rejected() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let outside = TempDir::new().unwrap();
    std::os::unix::fs::symlink(
        outside.path(),
        source.parent().unwrap().join("translations"),
    )
    .unwrap();
    assert!(EditionManager::create_edition(&source, request("english")).is_err());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn symlinked_assets_are_not_followed_or_copied() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("private.png"), "Private image").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("private.png"),
        source.parent().unwrap().join("images/linked.png"),
    )
    .unwrap();
    assert!(EditionManager::create_edition(&source, request("english")).is_err());
    assert!(!source.parent().unwrap().join("translations").exists());
}

#[test]
fn scanner_lists_each_edition_once_and_hides_pending_and_auxiliary_markdown() {
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let created = EditionManager::create_edition(&source, request("english")).unwrap();
    let folder = created.manuscript_path.parent().unwrap();
    fs::write(folder.join("notes.md"), "Not a book").unwrap();
    fs::write(folder.join("images/caption.md"), "Not a book").unwrap();
    fs::write(
        source.parent().unwrap().join("notes.md"),
        "Not another original",
    )
    .unwrap();
    let pending = source.parent().unwrap().join("translations/interrupted");
    fs::create_dir_all(pending.join(".iriebook/translation")).unwrap();
    fs::write(pending.join(".iriebook/translation/pending.json"), "{}").unwrap();
    fs::write(pending.join("manuscript.md"), "Partial draft").unwrap();
    let books = iriebook_ui_common::book_scanner::scan_for_books(root.path()).unwrap();
    assert_eq!(books.len(), 2, "{books:?}");
    assert!(books.iter().any(|b| b.path.as_path() == source));
    assert!(
        books
            .iter()
            .any(|b| b.path.as_path() == created.manuscript_path)
    );
}

#[test]
fn failed_creation_preserves_files_and_never_publishes_a_complete_edition() {
    use iriebook::resource_access::edition_files::EditionSeed;
    use iriebook::utilities::translation::{EditionManifest, LanguageTag};
    let root = TempDir::new().unwrap();
    let source = original(root.path());
    let project = TranslationStore::initialize_source(&source).unwrap();
    let seed = EditionSeed::prepare(
        &source,
        Some("interrupted"),
        &LanguageTag::parse("en").unwrap(),
    )
    .unwrap();
    let folder = seed.reserve().unwrap();
    let manifest = EditionManifest::new(project.source_id, "English", "ro", "en").unwrap();
    // An unexpected existing file forces a real failure after publishing the pending marker.
    fs::write(folder.join("metadata.yaml"), "Keep existing work").unwrap();
    assert!(seed.write(&folder, &manifest).is_err());
    assert_eq!(
        fs::read_to_string(folder.join("metadata.yaml")).unwrap(),
        "Keep existing work"
    );
    assert!(folder.join(".iriebook/translation/pending.json").exists());
    assert!(TranslationStore::load_edition(&folder).unwrap().is_none());
    let books = iriebook_ui_common::book_scanner::scan_for_books(root.path()).unwrap();
    assert_eq!(books.len(), 1);
    assert!(EditionManager::create_edition(&source, request("interrupted")).is_err());
}

#[test]
fn created_editions_retain_assets_and_lineage_after_a_real_git_clone() {
    use std::process::Command;
    fn git(folder: &Path, args: &[&str]) {
        let output = Command::new("git")
            .args(args)
            .current_dir(folder)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let root = TempDir::new().unwrap();
    let library = root.path().join("library");
    fs::create_dir(&library).unwrap();
    fs::write(library.join(".gitignore"), ".env\n").unwrap();
    let source = original(&library);
    let created = EditionManager::create_edition(&source, request("english")).unwrap();
    git(&library, &["init"]);
    git(&library, &["config", "user.name", "Edition Test"]);
    git(&library, &["config", "user.email", "edition@example.test"]);
    git(&library, &["add", "."]);
    git(&library, &["commit", "-m", "Create edition"]);
    git(root.path(), &["clone", "library", "clone"]);
    let clone = root.path().join("clone");
    let cloned_edition = clone.join("original/translations/english");
    assert_eq!(
        Some(created.manifest.clone()),
        TranslationStore::load_edition(&cloned_edition).unwrap()
    );
    assert_eq!(
        TranslationStore::load_source(&clone.join("original"))
            .unwrap()
            .unwrap()
            .source_id,
        created.manifest.source_id
    );
    assert_eq!(
        fs::read(cloned_edition.join("artwork/front.jpg")).unwrap(),
        b"cover bytes"
    );
    assert_eq!(
        fs::read(cloned_edition.join("images/map.png")).unwrap(),
        b"map bytes"
    );
    let books = iriebook_ui_common::book_scanner::scan_for_books(&clone).unwrap();
    assert_eq!(books.len(), 2);
    assert!(books.iter().all(|b| !b.selected));
}
