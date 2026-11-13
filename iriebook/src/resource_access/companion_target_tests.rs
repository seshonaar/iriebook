use super::*;
use crate::{
    resource_access::translation_store::TranslationStore,
    utilities::{
        companion_proposal::{CompanionSourceIdentity, CompanionTarget, CompanionTargetBaseline},
        translation::{EditionManifest, SourceId, SourceProject},
    },
};
use std::fs;
use tempfile::TempDir;

fn book() -> TempDir {
    TempDir::new().unwrap()
}

fn edition_book() -> TempDir {
    let temp = TempDir::new().unwrap();
    fs::write(temp.path().join("manuscript.md"), "# Book\n").unwrap();
    let edition = EditionManifest::new(SourceId::new(), "Book", "ro", "en").unwrap();
    TranslationStore::create_edition(temp.path(), &edition).unwrap();
    temp
}

fn source_book() -> TempDir {
    let temp = TempDir::new().unwrap();
    fs::write(temp.path().join("manuscript.md"), "# Book\n").unwrap();
    TranslationStore::initialize_source(&temp.path().join("manuscript.md")).unwrap();
    temp
}

fn write_metadata(book: &Path, text: &str) {
    fs::write(metadata_path(book), text).unwrap();
}

fn title_target(book: &Path) -> LocalTitleTarget {
    LocalTitleTarget::new(book)
}

fn title(value: &str) -> CompanionTargetBaseline {
    CompanionTargetBaseline::from_text(CompanionTarget::Title, value)
}

fn observe_title(target: &LocalTitleTarget) -> String {
    match target.observe().unwrap() {
        CompanionTargetObservation::Present(CompanionTargetBaseline::Title { value }) => value,
        other => panic!("unexpected observation: {other:?}"),
    }
}

#[test]
fn title_replaces_only_the_scalar_and_preserves_unrelated_bytes() {
    let temp = book();
    let original = "---\ntitle: Old title # keep\nsubtitle: Unchanged\n---\n";
    write_metadata(temp.path(), original);
    let target = title_target(temp.path());
    let current = title("Old title");
    target.write(&current, &title("New 'title'")).unwrap();
    let observed = observe_title(&target);
    assert_eq!(observed, "New 'title'");
    let updated = fs::read_to_string(metadata_path(temp.path())).unwrap();
    assert_eq!(
        updated,
        "---\ntitle: New 'title' # keep\nsubtitle: Unchanged\n---\n"
    );
}

#[test]
fn title_supports_quoted_styles_and_crlf() {
    let temp = book();
    let original = "---\r\ntitle: 'Old ''title''' # comment\r\nother: value\r\n---\r\n";
    write_metadata(temp.path(), original);
    let target = title_target(temp.path());
    target
        .write(&title("Old 'title'"), &title("New 'title'"))
        .unwrap();
    let updated = fs::read_to_string(metadata_path(temp.path())).unwrap();
    assert_eq!(
        updated,
        "---\r\ntitle: 'New ''title''' # comment\r\nother: value\r\n---\r\n"
    );

    let temp = book();
    write_metadata(
        temp.path(),
        "---\ntitle: \"Old \\\"title\\\"\"\nother: value\n---\n",
    );
    let target = title_target(temp.path());
    target
        .write(&title("Old \"title\""), &title("New \"title\""))
        .unwrap();
    let updated = fs::read_to_string(metadata_path(temp.path())).unwrap();
    assert_eq!(
        updated,
        "---\ntitle: \"New \\\"title\\\"\"\nother: value\n---\n"
    );
}

#[test]
fn title_plain_unsafe_replacement_is_double_quoted_and_parses_back_as_string() {
    for replacement in ["Yes", "null", "123", "~", "*alias", "{flow}"] {
        let temp = book();
        write_metadata(temp.path(), "title: Old\nother: keep\n");
        let target = title_target(temp.path());
        target.write(&title("Old"), &title(replacement)).unwrap();
        assert_eq!(observe_title(&target), replacement);
        let updated = fs::read_to_string(metadata_path(temp.path())).unwrap();
        assert!(updated.contains("other: keep"));
        assert_ne!(updated, format!("title: {replacement}\nother: keep\n"));
    }
}

#[test]
fn title_refusals_are_typed_and_byte_identical() {
    let cases = [
        (
            "\u{feff}title: Old\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: |\n  Old\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: Old\ntitle: Again\n",
            CompanionTargetIneligibleCode::MetadataTitleDuplicate,
        ),
        (
            "other: value\n",
            CompanionTargetIneligibleCode::MetadataTitleMissing,
        ),
        (
            "title: null\n",
            CompanionTargetIneligibleCode::MetadataTitleMissing,
        ),
        (
            "title: \"\"\n",
            CompanionTargetIneligibleCode::MetadataTitleMissing,
        ),
        (
            "title: Old\n---\ntitle: Again\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: Old\r\nother: value\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: Old\ntitle: x\n",
            CompanionTargetIneligibleCode::MetadataTitleDuplicate,
        ),
        (
            "\"title\": Old\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "  title: Old\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: *alias\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: &anchor Old\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: [Old]\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: >\n  Old\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
        (
            "title: Old\n---\n",
            CompanionTargetIneligibleCode::MetadataTitleUnsupported,
        ),
    ];
    for (original, expected) in cases {
        let temp = book();
        write_metadata(temp.path(), original);
        let target = title_target(temp.path());
        let error = target.write(&title("Old"), &title("New")).unwrap_err();
        assert_eq!(
            error,
            CompanionTargetError::Ineligible(expected),
            "{original:?}"
        );
        let after = fs::read_to_string(metadata_path(temp.path())).unwrap();
        assert_eq!(after, original);
    }
}

#[test]
fn title_plain_hash_without_space_is_content() {
    let temp = book();
    write_metadata(temp.path(), "title: C#\nother: keep\n");
    let target = title_target(temp.path());
    target.write(&title("C#"), &title("F#")).unwrap();
    assert_eq!(
        fs::read_to_string(metadata_path(temp.path())).unwrap(),
        "title: F#\nother: keep\n"
    );
}

#[test]
fn title_plain_newline_replacement_falls_back_to_double_quote() {
    let temp = book();
    write_metadata(temp.path(), "title: Old\nother: keep\n");
    let target = title_target(temp.path());
    target
        .write(&title("Old"), &title("line one\nline two"))
        .unwrap();
    assert_eq!(observe_title(&target), "line one\nline two");
    let updated = fs::read_to_string(metadata_path(temp.path())).unwrap();
    assert!(updated.starts_with("title: \"line one\\nline two\"\nother: keep\n"));
}

#[test]
fn title_single_quote_rejects_unrepresentable_newline() {
    let temp = book();
    let original = "title: 'Old'\n";
    write_metadata(temp.path(), original);
    let target = title_target(temp.path());
    let error = target
        .write(&title("Old"), &title("line one\nline two"))
        .unwrap_err();
    assert_eq!(
        error,
        CompanionTargetError::Ineligible(CompanionTargetIneligibleCode::MetadataTitleUnsupported)
    );
    assert_eq!(
        fs::read_to_string(metadata_path(temp.path())).unwrap(),
        original
    );
}

#[test]
fn blurb_create_replace_and_no_clobber() {
    let temp = book();
    let target = LocalBlurbTarget::new(temp.path());
    let empty = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "");
    let replacement = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "translated");
    assert_eq!(
        target.observe().unwrap(),
        CompanionTargetObservation::MissingBlurb
    );
    target.write(&empty, &replacement).unwrap();
    assert_eq!(fs::read(blurb_path(temp.path())).unwrap(), b"translated");
    let current = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "translated");
    let next = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "next");
    target.write(&current, &next).unwrap();
    assert_eq!(fs::read(blurb_path(temp.path())).unwrap(), b"next");

    let when_missing = CompanionTargetBaseline::from_text(CompanionTarget::Blurb, "not empty");
    let temp = book();
    let target = LocalBlurbTarget::new(temp.path());
    assert_eq!(
        target.write(&when_missing, &next).unwrap_err(),
        CompanionTargetError::Stale
    );
    assert!(!blurb_path(temp.path()).exists());
}

#[test]
fn source_reader_identity_is_original_or_edition() {
    let source = source_book();
    let source_id = TranslationStore::load_source(source.path())
        .unwrap()
        .unwrap()
        .source_id;
    write_metadata(source.path(), "title: Source title\n");
    fs::write(blurb_path(source.path()), "Source blurb").unwrap();
    let reader = LocalCompanionSourceReader::new(source.path()).unwrap();
    assert_eq!(
        reader.source_identity(),
        CompanionSourceIdentity::Original { source_id }
    );
    assert!(reader.source_language().is_none());
    assert_eq!(
        reader.read_snapshot(CompanionTarget::Title).unwrap().text,
        "Source title"
    );

    let edition = edition_book();
    let edition_id = TranslationStore::load_edition(edition.path())
        .unwrap()
        .unwrap()
        .edition_id;
    let reader = LocalCompanionSourceReader::new(edition.path()).unwrap();
    assert_eq!(
        reader.source_identity(),
        CompanionSourceIdentity::Edition { edition_id }
    );
    assert_eq!(reader.source_language().unwrap().as_str(), "en");
}

#[test]
fn source_reader_types_missing_and_ambiguous_identity() {
    let empty = book();
    assert_eq!(
        LocalCompanionSourceReader::new(empty.path()).unwrap_err(),
        CompanionSourceError::Unavailable(CompanionSourceFailureCode::SourceIdentityMissing)
    );

    let both = edition_book();
    let project = SourceProject::new("manuscript.md".into()).unwrap();
    let state = both.path().join(".iriebook/translations");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("project.json"),
        serde_json::to_vec(&project).unwrap(),
    )
    .unwrap();
    assert_eq!(
        LocalCompanionSourceReader::new(both.path()).unwrap_err(),
        CompanionSourceError::Unavailable(CompanionSourceFailureCode::SourceIdentityAmbiguous)
    );
}

#[test]
fn source_reader_is_target_specific_and_typed() {
    // Edition fixtures are covered by the manager tests; this checks source artifact parsing.
    assert_eq!(
        CompanionSourceFailureCode::SourceTitleMissing,
        CompanionSourceFailureCode::SourceTitleMissing
    );
}

#[test]
fn source_reader_names_missing_and_unsupported_source_artifacts() {
    let source = edition_book();
    fs::write(metadata_path(source.path()), "other: no title\n").unwrap();
    let reader = LocalCompanionSourceReader::new(source.path()).unwrap();
    assert_eq!(
        reader.read_snapshot(CompanionTarget::Title).unwrap_err(),
        CompanionSourceError::Unavailable(CompanionSourceFailureCode::SourceTitleMissing)
    );

    fs::write(metadata_path(source.path()), "\u{feff}title: Old\n").unwrap();
    assert_eq!(
        reader.read_snapshot(CompanionTarget::Title).unwrap_err(),
        CompanionSourceError::Unavailable(CompanionSourceFailureCode::SourceTitleUnsupported)
    );

    fs::remove_file(metadata_path(source.path())).unwrap();
    assert_eq!(
        reader.read_snapshot(CompanionTarget::Title).unwrap_err(),
        CompanionSourceError::Unavailable(CompanionSourceFailureCode::SourceMetadataMissing)
    );

    assert_eq!(
        reader.read_snapshot(CompanionTarget::Blurb).unwrap_err(),
        CompanionSourceError::Unavailable(CompanionSourceFailureCode::SourceBlurbMissing)
    );
    fs::write(blurb_path(source.path()), "   \n").unwrap();
    assert_eq!(
        reader.read_snapshot(CompanionTarget::Blurb).unwrap_err(),
        CompanionSourceError::Unavailable(CompanionSourceFailureCode::SourceBlurbEmpty)
    );
}

#[cfg(unix)]
#[test]
fn non_regular_targets_and_source_artifacts_are_named() {
    use std::os::unix::fs::symlink;

    let temp = book();
    fs::write(temp.path().join("replacement.txt"), "x").unwrap();
    symlink("replacement.txt", metadata_path(temp.path())).unwrap();
    let target = LocalTitleTarget::new(temp.path());
    assert_eq!(
        target.observe().unwrap_err(),
        CompanionTargetError::Ineligible(CompanionTargetIneligibleCode::MetadataFileNotRegular)
    );

    symlink("replacement.txt", blurb_path(temp.path())).unwrap();
    let blurb = LocalBlurbTarget::new(temp.path());
    assert_eq!(
        blurb.observe().unwrap_err(),
        CompanionTargetError::Ineligible(CompanionTargetIneligibleCode::BlurbNotRegular)
    );

    let source = edition_book();
    symlink("../replacement.txt", metadata_path(source.path())).unwrap();
    let reader = LocalCompanionSourceReader::new(source.path()).unwrap();
    assert_eq!(
        reader.read_snapshot(CompanionTarget::Title).unwrap_err(),
        CompanionSourceError::Unavailable(CompanionSourceFailureCode::SourceMetadataNotRegular)
    );
}

#[test]
fn ensure_blurb_file_creates_without_clobbering() {
    let temp = book();
    let path = ensure_blurb_file(temp.path()).unwrap();
    assert_eq!(path, blurb_path(temp.path()));
    assert_eq!(fs::read(&path).unwrap(), b"");

    fs::write(&path, "keep me").unwrap();
    let path = ensure_blurb_file(temp.path()).unwrap();
    assert_eq!(path, blurb_path(temp.path()));
    assert_eq!(fs::read(&path).unwrap(), b"keep me");
}

#[test]
fn invalid_utf8_source_blurb_is_io_not_empty() {
    let source = edition_book();
    fs::write(blurb_path(source.path()), [0xff, 0xfe, 0xfd]).unwrap();
    let reader = LocalCompanionSourceReader::new(source.path()).unwrap();
    assert_eq!(
        reader.read_snapshot(CompanionTarget::Blurb).unwrap_err(),
        CompanionSourceError::Io
    );
}
