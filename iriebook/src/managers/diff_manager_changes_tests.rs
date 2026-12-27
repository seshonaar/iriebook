use super::*;
use crate::engines::comparison::differ::Differ;
use crate::resource_access::diff_source::DiffSource;
use crate::utilities::editorial::{EditorialChapter, EditorialState, SnapshotId};
use crate::utilities::translation::{EditionManifest, SourceProject, TRANSLATION_FORMAT_VERSION};
use crate::utilities::translation_chapters::{ChapterId, SectionKind};
use std::fs;
use std::process::Command;
use tempfile::TempDir;
use uuid::Uuid;

struct Repo {
    _temp: TempDir,
    root: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let root = temp.path().to_path_buf();
        git(&root, &["init"]);
        git(&root, &["config", "user.email", "test@example.com"]);
        git(&root, &["config", "user.name", "Test User"]);
        Self { _temp: temp, root }
    }

    fn write(&self, relative: &str, content: impl AsRef<[u8]>) {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn remove(&self, relative: &str) {
        fs::remove_file(self.root.join(relative)).unwrap();
    }

    fn commit(&self, message: &str) -> String {
        git(&self.root, &["add", "-A"]);
        git(&self.root, &["commit", "-m", message]);
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&self.root)
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    fn manager(&self) -> DiffManager {
        let source = Arc::new(DiffSource::new(self.root.clone()));
        let differ = Arc::new(Differ);
        DiffManager::new(source, differ)
    }
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

struct EditionFixture {
    folder: String,
    manifest: EditionManifest,
    state: EditorialState,
    chapter_ids: Vec<ChapterId>,
}

fn write_edition(
    repo: &Repo,
    source_folder: &str,
    source_id: crate::utilities::translation::SourceId,
    name: &str,
    target_language: &str,
    chapter_texts: &[&str],
) -> EditionFixture {
    let manifest = EditionManifest::new(source_id, name, "ro", target_language).unwrap();
    let folder = format!("{source_folder}/translations/{}", name.to_lowercase());
    let manuscript: String = chapter_texts.concat();
    let mut chapters = Vec::new();
    let mut chapter_ids = Vec::new();
    for (index, text) in chapter_texts.iter().enumerate() {
        let source_text = format!("source chapter {}", index + 1);
        let source = SnapshotId::for_text(&source_text);
        let working = SnapshotId::for_text(text);
        write_snapshot(repo, &folder, &source, &source_text);
        write_snapshot(repo, &folder, &working, text);
        let id = ChapterId::new();
        chapter_ids.push(id);
        chapters.push(EditorialChapter {
            id,
            kind: SectionKind::Chapter,
            heading: Some(format!("Chapter {}", index + 1)),
            source,
            captured_manuscript: None,
            working,
            acceptances: Vec::new(),
            source_resolutions: Vec::new(),
            retired: false,
        });
    }
    let source_root = SnapshotId::for_text("whole source");
    write_snapshot(repo, &folder, &source_root, "whole source");
    let manuscript_snapshot = SnapshotId::for_text(&manuscript);
    write_snapshot(repo, &folder, &manuscript_snapshot, &manuscript);
    let state = EditorialState {
        format_version: TRANSLATION_FORMAT_VERSION,
        edition_id: manifest.edition_id,
        source_id: manifest.source_id,
        revision: Uuid::new_v4(),
        source: source_root,
        source_structure: None,
        manuscript: manuscript_snapshot,
        chapters,
        metadata: None,
    };
    repo.write(
        &format!("{folder}/.iriebook/translation/edition.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    );
    repo.write(
        &format!("{folder}/.iriebook/translation/chapters.json"),
        serde_json::to_string_pretty(&state).unwrap(),
    );
    repo.write(&format!("{folder}/{}", manifest.manuscript), &manuscript);
    repo.write(&format!("{folder}/cover.jpg"), b"\xFF\xD8original-cover");
    EditionFixture {
        folder,
        manifest,
        state,
        chapter_ids,
    }
}

fn write_snapshot(repo: &Repo, edition: &str, id: &SnapshotId, text: &str) {
    repo.write(
        &format!(
            "{edition}/.iriebook/translation/snapshots/{}.md",
            id.as_str()
        ),
        text,
    );
}

fn update_edition_text(repo: &Repo, fixture: &mut EditionFixture, texts: &[&str]) {
    let manuscript: String = texts.concat();
    let mut old_snapshots = Vec::new();
    for chapter in &mut fixture.state.chapters {
        old_snapshots.push(chapter.working.clone());
    }
    for (chapter, text) in fixture.state.chapters.iter_mut().zip(texts) {
        let working = SnapshotId::for_text(text);
        chapter.working = working.clone();
        write_snapshot(repo, &fixture.folder, &working, text);
    }
    let old_manuscript = fixture.state.manuscript.clone();
    let manuscript_snapshot = SnapshotId::for_text(&manuscript);
    write_snapshot(repo, &fixture.folder, &manuscript_snapshot, &manuscript);
    fixture.state.manuscript = manuscript_snapshot;
    fixture.state.revision = Uuid::new_v4();
    for old in old_snapshots
        .into_iter()
        .chain(std::iter::once(old_manuscript))
    {
        let path = repo.root.join(format!(
            "{}/.iriebook/translation/snapshots/{}.md",
            fixture.folder,
            old.as_str()
        ));
        if path.exists() && !fixture.state.snapshot_references().contains(&&old) {
            fs::remove_file(path).unwrap();
        }
    }
    repo.write(
        &format!("{}/.iriebook/translation/chapters.json", fixture.folder),
        serde_json::to_string_pretty(&fixture.state).unwrap(),
    );
    let manuscript_file = fixture.manifest.manuscript.clone();
    repo.write(
        &format!("{}/{manuscript_file}", fixture.folder),
        &manuscript,
    );
    let _ = &fixture.chapter_ids;
}

fn write_source_book(repo: &Repo, folder: &str, manuscript: &str) -> SourceProject {
    repo.write(
        &format!("{folder}/{}", "story.md"),
        "# Story\n\nOriginal prose.\n",
    );
    repo.write(
        &format!("{folder}/metadata.yaml"),
        "title: Story\nauthor: Writer\n",
    );
    repo.write(
        &format!("{folder}/cover.yaml"),
        "title_page:\n  accent: red\n",
    );
    repo.write(&format!("{folder}/blurb.md"), "Original blurb.\n");
    repo.write(&format!("{folder}/copyright.txt"), "Copyright original.\n");
    repo.write(&format!("{folder}/cover.jpg"), b"\xFF\xD8original-cover");
    let project = SourceProject::new(manuscript.to_string()).unwrap();
    repo.write(
        &format!("{folder}/.iriebook/translations/project.json"),
        serde_json::to_string_pretty(&project).unwrap(),
    );
    project
}

fn added_text(comparison: &DiffComparison) -> String {
    comparison
        .diff
        .segments
        .iter()
        .filter(|segment| segment.segment_type == SegmentType::Added)
        .map(|segment| segment.text.as_str())
        .collect()
}

fn right_text(comparison: &DiffComparison) -> String {
    comparison
        .diff
        .segments
        .iter()
        .filter(|segment| segment.segment_type != SegmentType::Removed)
        .map(|segment| segment.text.as_str())
        .collect()
}

fn left_text(comparison: &DiffComparison) -> String {
    comparison
        .diff
        .segments
        .iter()
        .filter(|segment| segment.segment_type != SegmentType::Added)
        .map(|segment| segment.text.as_str())
        .collect()
}

#[tokio::test]
async fn revision_virtual_book_folds_chapters_companions_guidance_and_assets() {
    let repo = Repo::new();
    let source = write_source_book(&repo, "library/story", "story.md");
    let mut edition = write_edition(
        &repo,
        "library/story",
        source.source_id,
        "English",
        "en",
        &["Chapter one.\n", "Chapter two.\n"],
    );
    repo.write(
        &format!("{}/metadata.yaml", edition.folder),
        "title: Translated Story\nauthor: Writer\n",
    );
    repo.write(&format!("{}/blurb.md", edition.folder), "Original blurb.\n");
    repo.write(
        &format!("{}/copyright.txt", edition.folder),
        "Copyright original.\n",
    );
    repo.commit("initial book and edition");

    update_edition_text(
        &repo,
        &mut edition,
        &["Chapter one revised.\n", "Chapter two.\n"],
    );
    repo.write(
        &format!("{}/metadata.yaml", edition.folder),
        "title: Revised Translated Story\nauthor: Writer\n",
    );
    repo.write(&format!("{}/blurb.md", edition.folder), "Revised blurb.\n");
    repo.write(
        &format!(
            "{}/.iriebook/translation/manual-instructions.md",
            edition.folder
        ),
        "Edition guidance updated.\n",
    );
    repo.write(
        "library/story/.iriebook/translations/manual-instructions.md",
        "Book guidance.\n",
    );
    repo.write(
        &format!("{}/cover.jpg", edition.folder),
        b"\xFF\xD8revised-cover",
    );
    let commit = repo.commit("translate and revise edition");

    let diffs = repo.manager().get_revision_diffs(&commit).await.unwrap();
    let edition_path = format!("{}/manuscript.md", edition.folder);
    assert_eq!(
        diffs.len(),
        2,
        "{:?}",
        diffs.iter().map(|d| &d.file_path).collect::<Vec<_>>()
    );
    let diff = diffs
        .iter()
        .find(|diff| diff.file_path == edition_path)
        .unwrap();
    assert_eq!(diff.display_name.as_deref(), Some("English"));
    let right = right_text(&diff.comparison);
    let left = left_text(&diff.comparison);
    assert!(right.contains("Chapter one revised."), "{right}");
    assert!(right.contains("title: Revised Translated Story"), "{right}");
    assert!(right.contains("Revised blurb."), "{right}");
    assert!(right.contains("Edition guidance updated."), "{right}");
    assert!(right.contains("Book guidance."), "{right}");
    assert!(right.contains("cover.jpg changed"), "{right}");
    assert!(left.contains("Chapter one."), "{left}");
    assert!(!diff.file_path.contains(".iriebook"));
    let source_diff = diffs
        .iter()
        .find(|diff| diff.file_path == "library/story/story.md")
        .unwrap();
    assert!(right_text(&source_diff.comparison).contains("Book guidance."));
}

#[tokio::test]
async fn root_and_followup_revision_diffs_fold_original_book_metadata_without_added_file_errors() {
    let repo = Repo::new();
    write_source_book(&repo, "library/book", "story.md");
    let root = repo.commit("root");

    let diffs = repo.manager().get_revision_diffs(&root).await.unwrap();
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].file_path, "library/book/story.md");
    assert_eq!(diffs[0].display_name, None);
    let text = right_text(&diffs[0].comparison);
    assert!(text.contains("Original prose."), "{text}");
    assert!(text.contains("title: Story"), "{text}");
    assert!(text.contains("Original blurb."), "{text}");

    repo.write(
        "library/book/metadata.yaml",
        "title: Changed Story\nauthor: Writer\n",
    );
    repo.write("library/book/cover.jpg", b"\xFF\xD8changed-cover");
    let second = repo.commit("change metadata and cover");
    let diffs = repo.manager().get_revision_diffs(&second).await.unwrap();
    assert_eq!(diffs.len(), 1);
    let text = right_text(&diffs[0].comparison);
    assert!(text.contains("title: Changed Story"), "{text}");
    assert!(text.contains("cover.jpg changed"), "{text}");

    repo.remove("library/book/metadata.yaml");
    let third = repo.commit("remove metadata");
    let diffs = repo.manager().get_revision_diffs(&third).await.unwrap();
    assert_eq!(diffs.len(), 1);
    let left = left_text(&diffs[0].comparison);
    assert!(left.contains("title: Changed Story"), "{left}");
}

#[tokio::test]
async fn revision_diffs_emit_one_virtual_book_per_affected_edition_and_source() {
    let repo = Repo::new();
    let source = write_source_book(&repo, "library/story", "story.md");
    let mut english = write_edition(
        &repo,
        "library/story",
        source.source_id,
        "English",
        "en",
        &["English one.\n"],
    );
    let mut french = write_edition(
        &repo,
        "library/story",
        source.source_id,
        "French",
        "fr",
        &["French one.\n"],
    );
    repo.commit("initial");

    repo.write(
        "library/story/story.md",
        "# Story\n\nRevised original prose.\n",
    );
    update_edition_text(&repo, &mut english, &["English one revised.\n"]);
    update_edition_text(&repo, &mut french, &["French one revised.\n"]);
    let commit = repo.commit("update all");
    let diffs = repo.manager().get_revision_diffs(&commit).await.unwrap();
    let paths: Vec<&str> = diffs.iter().map(|diff| diff.file_path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "library/story/translations/english/manuscript.md",
            "library/story/translations/french/manuscript.md",
            "library/story/story.md",
        ]
    );
    assert_eq!(diffs[0].display_name.as_deref(), Some("English"));
    assert_eq!(diffs[1].display_name.as_deref(), Some("French"));
    assert_eq!(diffs[2].display_name, None);
}

#[tokio::test]
async fn local_diffs_aggregate_snapshots_companions_and_assets_into_one_virtual_book() {
    let repo = Repo::new();
    let source = write_source_book(&repo, "library/story", "story.md");
    let mut edition = write_edition(
        &repo,
        "library/story",
        source.source_id,
        "English",
        "en",
        &["Chapter one.\n"],
    );
    repo.write(
        &format!("{}/metadata.yaml", edition.folder),
        "title: Story\n",
    );
    repo.commit("initial");

    update_edition_text(&repo, &mut edition, &["Chapter one edited locally.\n"]);
    repo.write(
        &format!("{}/metadata.yaml", edition.folder),
        "title: Locally Retitled\n",
    );
    repo.write(
        &format!("{}/cover.jpg", edition.folder),
        b"\xFF\xD8local-cover",
    );
    repo.write("loose-note.txt", "loose changed text\n");
    let diffs = repo.manager().get_local_diffs().await.unwrap();
    let edition_diffs: Vec<_> = diffs
        .iter()
        .filter(|diff| diff.file_path.starts_with(&edition.folder))
        .collect();
    assert_eq!(
        edition_diffs.len(),
        1,
        "{:?}",
        diffs.iter().map(|d| &d.file_path).collect::<Vec<_>>()
    );
    let right = right_text(&edition_diffs[0].comparison);
    assert!(right.contains("Chapter one edited locally."), "{right}");
    assert!(right.contains("title: Locally Retitled"), "{right}");
    assert!(right.contains("cover.jpg changed"), "{right}");
    assert!(!edition_diffs[0].file_path.contains(".iriebook"));
    assert!(diffs.iter().any(|diff| diff.file_path == "loose-note.txt"));
}

#[tokio::test]
async fn edition_without_editorial_state_falls_back_to_manuscript_file() {
    let repo = Repo::new();
    let source = write_source_book(&repo, "library/story", "story.md");
    let manifest = EditionManifest::new(source.source_id, "Fallback", "ro", "en").unwrap();
    let folder = "library/story/translations/fallback";
    repo.write(
        &format!("{folder}/.iriebook/translation/edition.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    );
    repo.write(
        &format!("{folder}/{}", manifest.manuscript),
        "First pass.\n",
    );
    repo.commit("initial");

    repo.write(
        &format!("{folder}/{}", manifest.manuscript),
        "Second pass.\n",
    );
    let diffs = repo.manager().get_local_diffs().await.unwrap();
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].file_path, format!("{folder}/manuscript.md"));
    assert_eq!(diffs[0].display_name.as_deref(), Some("Fallback"));
    let text = right_text(&diffs[0].comparison);
    assert!(text.contains("Second pass."), "{text}");
}

#[tokio::test]
async fn loose_files_report_added_and_deleted_sides_as_full_diffs() {
    let repo = Repo::new();
    repo.write("note.md", "before\n");
    let first = repo.commit("first");
    let diffs = repo.manager().get_revision_diffs(&first).await.unwrap();
    assert_eq!(diffs.len(), 1);
    let added = added_text(&diffs[0].comparison);
    assert!(added.contains("before"), "{added}");
    assert!(right_text(&diffs[0].comparison).contains("before"));

    repo.remove("note.md");
    let diffs = repo.manager().get_local_diffs().await.unwrap();
    assert_eq!(diffs.len(), 1);
    assert!(left_text(&diffs[0].comparison).contains("before"));
    assert!(!right_text(&diffs[0].comparison).contains("before"));
}

#[tokio::test]
async fn tiered_source_guidance_changes_affect_original_and_all_source_editions() {
    let repo = Repo::new();
    let source = write_source_book(&repo, "library/story", "story.md");
    let _english = write_edition(
        &repo,
        "library/story",
        source.source_id,
        "English",
        "en",
        &["English one.\n"],
    );
    repo.commit("initial");
    repo.write(
        "library/story/.iriebook/translations/manual-instructions.md",
        "Use Canadian spelling.\n",
    );
    let commit = repo.commit("book guidance");
    let diffs = repo.manager().get_revision_diffs(&commit).await.unwrap();
    let paths: Vec<&str> = diffs.iter().map(|d| d.file_path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "library/story/translations/english/manuscript.md",
            "library/story/story.md",
        ]
    );
    for diff in diffs {
        let text = right_text(&diff.comparison);
        assert!(text.contains("Use Canadian spelling."), "{text}");
    }
}
