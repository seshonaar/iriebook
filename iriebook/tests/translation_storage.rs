//! Storage contracts for the first portable translation format.

use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::utilities::translation::{EditionManifest, LanguageTag, SourceId};
use std::fs;
use tempfile::TempDir;

fn source(root: &std::path::Path) -> std::path::PathBuf {
    let path = root.join("original.md");
    fs::write(&path, "## First chapter\nOriginal text\n").unwrap();
    path
}

#[test]
fn source_identity_is_idempotent_and_survives_a_project_move() {
    let root = TempDir::new().unwrap();
    let book = root.path().join("book");
    fs::create_dir(&book).unwrap();
    let manuscript = source(&book);
    let project = TranslationStore::initialize_source(&manuscript).unwrap();
    assert_eq!(
        project,
        TranslationStore::initialize_source(&manuscript).unwrap()
    );
    fs::rename(&book, root.path().join("moved")).unwrap();
    assert_eq!(
        Some(project),
        TranslationStore::load_source(&root.path().join("moved")).unwrap()
    );
    assert_eq!(
        fs::read_to_string(root.path().join("moved/original.md")).unwrap(),
        "## First chapter\nOriginal text\n"
    );
}

#[test]
fn a_second_manuscript_cannot_silently_take_over_an_existing_source_identity() {
    let root = TempDir::new().unwrap();
    let first = source(root.path());
    let project = TranslationStore::initialize_source(&first).unwrap();
    let second = root.path().join("other.md");
    fs::write(&second, "Other book").unwrap();
    assert!(TranslationStore::initialize_source(&second).is_err());
    assert_eq!(
        Some(project),
        TranslationStore::load_source(root.path()).unwrap()
    );
}

#[test]
fn same_language_editions_have_distinct_ids_and_portable_lineage() {
    let root = TempDir::new().unwrap();
    let project = TranslationStore::initialize_source(&source(root.path())).unwrap();
    let mut ids = Vec::new();
    for label in ["Literary English", "Second English edition"] {
        let folder = root.path().join(label);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("manuscript.md"), "").unwrap();
        let edition = EditionManifest::new(project.source_id, label, "ro", "en").unwrap();
        TranslationStore::create_edition(&folder, &edition).unwrap();
        assert_eq!(
            Some(edition.clone()),
            TranslationStore::load_edition(&folder).unwrap()
        );
        assert_eq!(edition.source_id, project.source_id);
        let bytes = fs::read_to_string(folder.join(".iriebook/translation/edition.json")).unwrap();
        assert!(!bytes.contains(root.path().to_str().unwrap()));
        ids.push(edition.edition_id);
    }
    assert_ne!(ids[0], ids[1]);
}

#[test]
fn stale_saves_and_reinitialization_preserve_existing_state() {
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("manuscript.md"), "Draft").unwrap();
    let original = EditionManifest::new(SourceId::new(), "English", "ro", "en").unwrap();
    TranslationStore::create_edition(root.path(), &original).unwrap();
    assert!(TranslationStore::create_edition(root.path(), &original).is_err());
    let mut revised = original.clone();
    revised.name = "Revised English".into();
    TranslationStore::save_edition(root.path(), &original, &revised).unwrap();
    let mut stale_edit = original.clone();
    stale_edit.name = "Stale editor".into();
    assert!(TranslationStore::save_edition(root.path(), &original, &stale_edit).is_err());
    assert_eq!(
        Some(revised),
        TranslationStore::load_edition(root.path()).unwrap()
    );
}

#[test]
fn unsupported_conflicted_or_invalid_manifests_are_not_replaced() {
    for content in [
        "{\"format_version\":999}",
        "<<<<<<< HEAD\n{}\n=======\n{}\n>>>>>>> remote",
        "{\"format_version\":1,\"source_id\":\"not-an-id\",\"manuscript\":\"original.md\"}",
        "{\"format_version\":1,\"source_id\":\"00000000-0000-0000-0000-000000000000\",\"manuscript\":\"../outside.md\"}",
        "{\"format_version\":1,\"source_id\":\"58b460ec-e926-4eba-a482-d18b2caf47d8\",\"manuscript\":\"../outside.md\"}",
        "{\"format_version\":1,\"source_id\":\"58b460ec-e926-4eba-a482-d18b2caf47d8\",\"manuscript\":\"original.md\",\"secret\":\"must-not-disappear\"}",
        "{\"format_version\":1,\"format_version\":1,\"source_id\":\"58b460ec-e926-4eba-a482-d18b2caf47d8\",\"manuscript\":\"original.md\"}",
    ] {
        let root = TempDir::new().unwrap();
        let manuscript = source(root.path());
        let folder = root.path().join(".iriebook/translations");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("project.json"), content).unwrap();
        assert!(TranslationStore::load_source(root.path()).is_err());
        assert!(TranslationStore::initialize_source(&manuscript).is_err());
        assert_eq!(
            fs::read_to_string(folder.join("project.json")).unwrap(),
            content
        );
    }
}

#[test]
fn invalid_language_tags_and_identity_changes_are_rejected() {
    for invalid in ["", "../en", "en_US", " en", "en--US"] {
        assert!(LanguageTag::parse(invalid).is_err(), "{invalid:?}");
    }
    for valid in ["ro", "en", "de", "en-GB", "zh-Hant", "pt-BR"] {
        assert!(LanguageTag::parse(valid).is_ok(), "{valid:?}");
    }
    assert_eq!(
        LanguageTag::parse("en-GB").unwrap(),
        LanguageTag::parse("EN-gb").unwrap()
    );
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("manuscript.md"), "").unwrap();
    let edition = EditionManifest::new(SourceId::new(), "English", "ro", "en").unwrap();
    TranslationStore::create_edition(root.path(), &edition).unwrap();
    let mut changed = edition.clone();
    changed.source_id = SourceId::new();
    assert!(TranslationStore::save_edition(root.path(), &edition, &changed).is_err());
    assert_eq!(
        Some(edition),
        TranslationStore::load_edition(root.path()).unwrap()
    );
}

#[test]
fn concurrent_initialization_allocates_only_one_source_identity() {
    let root = TempDir::new().unwrap();
    let manuscript = source(root.path());
    let results = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let manuscript = &manuscript;
                scope.spawn(move || TranslationStore::initialize_source(manuscript))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    let stored = TranslationStore::load_source(root.path()).unwrap().unwrap();
    assert!(results.iter().any(Result::is_ok));
    for result in results.into_iter().flatten() {
        assert_eq!(result, stored);
    }
}

#[cfg(unix)]
#[test]
fn symlinked_storage_cannot_write_outside_the_book() {
    let root = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let manuscript = source(root.path());
    std::os::unix::fs::symlink(outside.path(), root.path().join(".iriebook")).unwrap();
    assert!(TranslationStore::initialize_source(&manuscript).is_err());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn an_edition_cannot_become_a_source_or_vice_versa() {
    let root = TempDir::new().unwrap();
    let manuscript = source(root.path());
    TranslationStore::initialize_source(&manuscript).unwrap();
    let mut edition = EditionManifest::new(SourceId::new(), "English", "ro", "en").unwrap();
    edition.manuscript = "original.md".into();
    assert!(TranslationStore::create_edition(root.path(), &edition).is_err());

    let second = TempDir::new().unwrap();
    fs::write(second.path().join("original.md"), "").unwrap();
    TranslationStore::create_edition(second.path(), &edition).unwrap();
    assert!(TranslationStore::initialize_source(&second.path().join("original.md")).is_err());
}

#[test]
fn a_live_lock_blocks_saves_and_crash_leftovers_do_not_become_state() {
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("manuscript.md"), "").unwrap();
    let original = EditionManifest::new(SourceId::new(), "English", "ro", "en").unwrap();
    TranslationStore::create_edition(root.path(), &original).unwrap();
    let path = root.path().join(".iriebook/translation/edition.json");
    let baseline = fs::read(&path).unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(root.path().join(".iriebook/.write.lock"))
        .unwrap();
    lock.lock().unwrap();
    let mut updated = original.clone();
    updated.name = "New name".into();
    assert!(TranslationStore::save_edition(root.path(), &original, &updated).is_err());
    assert_eq!(fs::read(&path).unwrap(), baseline);
    drop(lock);

    // A killed writer can leave a temporary file, but only the manifest is authoritative.
    let orphan = root.path().join(".iriebook/translation/.tmp-interrupted");
    fs::write(&orphan, "{incomplete").unwrap();
    assert_eq!(
        Some(original.clone()),
        TranslationStore::load_edition(root.path()).unwrap()
    );
    TranslationStore::save_edition(root.path(), &original, &updated).unwrap();
    assert_eq!(
        Some(updated),
        TranslationStore::load_edition(root.path()).unwrap()
    );
    assert_eq!(fs::read_to_string(orphan).unwrap(), "{incomplete");
}

#[test]
fn competing_editors_cannot_both_overwrite_the_same_baseline() {
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("manuscript.md"), "").unwrap();
    let original = EditionManifest::new(SourceId::new(), "English", "ro", "en").unwrap();
    TranslationStore::create_edition(root.path(), &original).unwrap();
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|i| {
                let original = &original;
                let barrier = &barrier;
                let folder = root.path();
                scope.spawn(move || {
                    let mut updated = original.clone();
                    updated.name = format!("Editor {i}");
                    barrier.wait();
                    TranslationStore::save_edition(folder, original, &updated)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
}

#[test]
fn a_git_clone_reconstructs_ids_without_lock_or_temporary_files() {
    use std::path::Path;
    use std::process::Command;
    fn git(path: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    let root = TempDir::new().unwrap();
    let repo = root.path().join("library");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init"]);
    git(&repo, &["config", "user.name", "Storage Test"]);
    git(&repo, &["config", "user.email", "storage@example.test"]);
    let project = TranslationStore::initialize_source(&source(&repo)).unwrap();
    let folder = repo.join("translations/english");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("manuscript.md"), "Draft translation").unwrap();
    let edition = EditionManifest::new(project.source_id, "English", "ro", "en").unwrap();
    TranslationStore::create_edition(&folder, &edition).unwrap();
    fs::write(folder.join(".iriebook/translation/.tmp-crash"), "partial").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "Portable edition"]);
    let files = git(&repo, &["ls-files"]);
    assert!(!files.contains(".write.lock"));
    assert!(!files.contains(".tmp-crash"));
    assert!(files.contains("project.json"));
    assert!(files.contains("edition.json"));
    git(root.path(), &["clone", "library", "clone"]);
    let clone = root.path().join("clone");
    assert_eq!(
        Some(project),
        TranslationStore::load_source(&clone).unwrap()
    );
    assert_eq!(
        Some(edition),
        TranslationStore::load_edition(&clone.join("translations/english")).unwrap()
    );
}

#[cfg(unix)]
#[test]
fn dangling_lock_symlinks_are_not_followed() {
    let root = TempDir::new().unwrap();
    let manuscript = source(root.path());
    fs::create_dir(root.path().join(".iriebook")).unwrap();
    let target = root.path().join("must-not-create");
    std::os::unix::fs::symlink(&target, root.path().join(".iriebook/.write.lock")).unwrap();
    assert!(TranslationStore::initialize_source(&manuscript).is_err());
    assert!(!target.exists());
}
