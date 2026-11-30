use iriebook::{
    managers::editorial_manager::EditorialManager,
    resource_access::translation_store::TranslationStore, utilities::translation::EditionManifest,
};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

fn git(directory: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn accepted_snapshots_and_unaccepted_edits_survive_clone_without_local_heads() {
    let root = TempDir::new().unwrap();
    let repo = root.path().join("books");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]);
    git(&repo, &["config", "user.email", "test@example.com"]);
    git(&repo, &["config", "user.name", "Editorial test"]);
    let book = repo.join("novel");
    fs::create_dir(&book).unwrap();
    let source = book.join("original.md");
    fs::write(&source, "## Source\nOriginal wording\n").unwrap();
    let project = TranslationStore::initialize_source(&source).unwrap();
    let edition = book.join("translations/english");
    fs::create_dir_all(&edition).unwrap();
    fs::write(edition.join("manuscript.md"), "").unwrap();
    TranslationStore::create_edition(
        &edition,
        &EditionManifest::new(project.source_id, "English", "ro", "en").unwrap(),
    )
    .unwrap();
    let initial = EditorialManager::default()
        .initialize(&source, &edition)
        .unwrap();
    let chapter = initial.state.chapters[0].id;
    let saved = EditorialManager::default()
        .save_chapter(
            &edition,
            &initial.state,
            chapter,
            "## Translation\nAccepted wording\n",
        )
        .unwrap();
    let accepted = EditorialManager::default()
        .accept_chapter(&edition, &saved.state, chapter)
        .unwrap();
    let edited = EditorialManager::default()
        .save_chapter(
            &edition,
            &accepted.state,
            chapter,
            "## Translation\nLater unaccepted edit\n",
        )
        .unwrap();
    assert!(edited.chapters[0].edited_since_acceptance);
    // A branch head is local mutable working state, not portable evidence. It must not
    // appear in the library's Git history even when every other file is added.
    let drafts = edition.join(".iriebook/translation/drafts");
    fs::create_dir_all(&drafts).unwrap();
    fs::write(drafts.join("local-head.json"), "{}\n").unwrap();
    git(&repo, &["add", "."]);
    git(
        &repo,
        &["commit", "--quiet", "-m", "test: save editorial work"],
    );
    let tracked = git(&repo, &["ls-files"]);
    assert!(tracked.contains("chapters.json"));
    assert!(tracked.contains("/snapshots/"));
    assert!(!tracked.contains("/drafts/"));
    assert!(!tracked.contains(".write.lock"));
    assert!(!tracked.contains("pending-editorial.json"));
    assert!(
        !fs::read_to_string(edition.join(".iriebook/translation/chapters.json"))
            .unwrap()
            .contains(repo.to_str().unwrap())
    );
    let clone = root.path().join("another-machine");
    git(
        root.path(),
        &[
            "clone",
            "--quiet",
            repo.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    let reopened = EditorialManager::default()
        .open(&clone.join("novel/translations/english"))
        .unwrap();
    assert!(
        !clone
            .join("novel/translations/english/.iriebook/translation/drafts/local-head.json")
            .exists(),
        "local branch heads must not travel through Git"
    );
    assert_eq!(reopened.state, edited.state);
    assert!(reopened.chapters[0].edited_since_acceptance);
    assert_eq!(
        reopened.chapters[0].working,
        "## Translation\nLater unaccepted edit\n"
    );
    assert_eq!(
        reopened.state.chapters[0].acceptances,
        accepted.state.chapters[0].acceptances
    );
    assert_eq!(
        fs::read_to_string(clone.join("novel/translations/english/manuscript.md")).unwrap(),
        reopened.chapters[0].working
    );
    let books = iriebook_ui_common::book_scanner::scan_for_books(&clone).unwrap();
    assert_eq!(
        books.len(),
        2,
        "Snapshot Markdown must not appear as extra books"
    );
}
