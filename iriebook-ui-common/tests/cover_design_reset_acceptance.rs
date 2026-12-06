//! Acceptance for Reset to Default on a workspace cover design.
//!
//! Three user-visible promises are pinned here:
//!   * the design file becomes byte-for-byte the bundled starter under the same
//!     name, so its digest changes and the thumbnail is re-keyed;
//!   * resetting is an edit, so it stays available while books name the design,
//!     and those books report their previews as stale;
//!   * missing designs report `missing_design` and symlinked designs are refused
//!     without touching the linked target.
//!
//! Fixtures come from `scripts/designcraft-design-library-fixture.py`
//! (`COVER_DESIGN_FIXTURE_DIR`, default `/tmp/opencode/dc-designs`). Thumbnail
//! rows need the real `designcraft-cli`.
//!
//! Run:
//! ```text
//! COVER_DESIGN_FIXTURE_DIR=/tmp/opencode/dc-designs \
//!   cargo test -p iriebook-ui-common --test cover_design_reset_acceptance \
//!   -- --ignored --test-threads=1
//! ```

use iriebook::managers::cover_workflow::CoverWorkflow;
use iriebook::utilities::cover_starter;
use iriebook::utilities::hash::sha256_hex_bytes;
use iriebook_ui_common::cover_composition::production_workflow;
use iriebook_ui_common::cover_designs_panel::{create_design, designs_state, reset_design};
use iriebook_ui_common::cover_panel::{associate_design, panel_state, preview_front};
use std::fs;
use std::path::{Path, PathBuf};

fn fixture_dir() -> PathBuf {
    std::env::var("COVER_DESIGN_FIXTURE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/opencode/dc-designs"))
}

fn fixture(name: &str) -> PathBuf {
    fixture_dir().join(name)
}

fn workflow_for(workspace: &Path) -> CoverWorkflow {
    production_workflow(workspace)
}

fn design_path(workspace: &Path, name: &str) -> PathBuf {
    workspace
        .join("designs")
        .join(format!("{name}.designcraft"))
}

fn sha_file(path: &Path) -> String {
    sha256_hex_bytes(&fs::read(path).unwrap())
}

/// Put a valid, non-starter design on disk under `name`.
fn install_edited_design(workspace: &Path, name: &str, fixture_name: &str) {
    fs::create_dir_all(workspace.join("designs")).unwrap();
    fs::copy(
        fixture(&format!("{fixture_name}.designcraft")),
        design_path(workspace, name),
    )
    .unwrap();
}

fn book_folder(workspace: &Path, name: &str) -> PathBuf {
    let folder = workspace.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("manuscript.md"),
        "# One\n\nFirst.\n\n# Two\n\nSecond.\n",
    )
    .unwrap();
    fs::write(
        folder.join("metadata.yaml"),
        "title: Synthetic cover title\nauthor: Cover Acceptance\nlanguage: ro\n",
    )
    .unwrap();
    fs::copy(fixture("book-front.jpg"), folder.join("cover-art.jpg")).unwrap();
    folder
}

fn manuscript(folder: &Path) -> PathBuf {
    folder.join("manuscript.md")
}

fn row<'a>(
    state: &'a iriebook_ui_common::cover_designs_panel::CoverDesignsState,
    name: &str,
) -> &'a iriebook_ui_common::cover_designs_panel::CoverDesignRow {
    state
        .designs
        .iter()
        .find(|row| row.name == name)
        .expect("design row is listed")
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn reset_writes_the_exact_bundled_starter_under_the_same_name() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    create_design(workspace, "canonical").unwrap();
    install_edited_design(workspace, "canonical", "CROP_MARKERS");
    let edited = sha_file(&design_path(workspace, "canonical"));
    let starter = sha256_hex_bytes(cover_starter::template_bytes());
    assert_ne!(edited, starter, "the fixture must differ from the starter");

    let state = reset_design(workspace, "canonical").unwrap();

    assert_eq!(
        fs::read(design_path(workspace, "canonical")).unwrap(),
        cover_starter::template_bytes(),
        "the design file must be the exact bundled starter bytes"
    );
    assert_eq!(
        row(&state, "canonical").sha256,
        starter,
        "the listed digest must be the starter digest"
    );
    assert_eq!(
        state.designs.len(),
        1,
        "reset must not create or remove designs"
    );
    assert_eq!(state.designs[0].name, "canonical", "the name must survive");

    // The same thing re-read from disk, not just the returned snapshot.
    let reread = designs_state(workspace).unwrap();
    assert_eq!(row(&reread, "canonical").sha256, starter);
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn reset_rekeys_the_thumbnail_to_the_new_digest() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    create_design(workspace, "canonical").unwrap();
    install_edited_design(workspace, "canonical", "CROP_MARKERS");
    let edited = sha_file(&design_path(workspace, "canonical"));

    let before = designs_state(workspace).unwrap();
    let before_row = row(&before, "canonical");
    let before_thumbnail = before_row
        .thumbnail_path
        .clone()
        .unwrap_or_else(|| panic!("thumbnailer needed: {:?}", before_row.problem));
    assert!(
        before_thumbnail.contains(&edited),
        "the old thumbnail must be keyed by the edited digest: {before_thumbnail}"
    );
    assert!(Path::new(&before_thumbnail).is_file());

    let after = reset_design(workspace, "canonical").unwrap();
    let after_row = row(&after, "canonical");
    let starter = sha256_hex_bytes(cover_starter::template_bytes());
    let after_thumbnail = after_row
        .thumbnail_path
        .clone()
        .unwrap_or_else(|| panic!("thumbnailer needed: {:?}", after_row.problem));
    assert!(
        after_thumbnail.contains(&starter),
        "the refreshed thumbnail must be keyed by the starter digest: {after_thumbnail}"
    );
    assert!(
        Path::new(&after_thumbnail).is_file(),
        "the refreshed thumbnail must be rendered"
    );
    assert_ne!(
        before_thumbnail, after_thumbnail,
        "a digest change must produce a different thumbnail file"
    );
}

#[test]
#[ignore = "requires designcraft-cli and COVER_DESIGN_FIXTURE_DIR fixtures"]
fn reset_is_allowed_while_books_use_the_design_and_stales_their_previews() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    install_edited_design(workspace, "canonical", "BOTH_SLOTS");
    let installed = sha_file(&design_path(workspace, "canonical"));
    let starter = sha256_hex_bytes(cover_starter::template_bytes());
    assert_ne!(installed, starter);

    let folder = book_folder(workspace, "book-a");
    let workflow = workflow_for(workspace);
    associate_design(&workflow, &manuscript(&folder), "canonical").unwrap();
    let preview = preview_front(&workflow, &manuscript(&folder)).unwrap();
    assert_eq!(preview.design_sha256, installed);

    let state = reset_design(workspace, "canonical").unwrap();
    let reset_row = row(&state, "canonical");
    assert_eq!(reset_row.used_by, vec!["book-a".to_string()]);
    assert_eq!(reset_row.sha256, starter);

    let panel = panel_state(&manuscript(&folder), workspace).unwrap();
    let design = panel.design.expect("the book still names the design");
    assert_eq!(
        design.name, "canonical",
        "the association name must survive"
    );
    assert_eq!(design.sha256, installed, "the recorded digest is unchanged");
    assert_eq!(design.current_sha256, starter);
    assert!(design.stale, "the recorded design is now stale");
    assert!(
        panel.preview_stale,
        "the existing front preview must be reported stale"
    );
    assert!(
        panel.preview_path.is_some(),
        "a stale preview is kept, not silently deleted"
    );
}

#[test]
#[ignore = "no DesignCraft required"]
fn resetting_a_missing_design_reports_missing_design() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();

    let error = reset_design(workspace, "absent").unwrap_err();

    assert_eq!(error.code, "missing_design", "{}", error.message);
    assert!(
        !design_path(workspace, "absent").exists(),
        "a missing reset must not create the design"
    );
}

#[cfg(unix)]
#[test]
#[ignore = "no DesignCraft required"]
fn resetting_a_symlinked_design_is_refused_and_leaves_the_target_alone() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path();
    let designs = workspace.join("designs");
    fs::create_dir_all(&designs).unwrap();
    let target = workspace.join("outside.designcraft");
    fs::write(&target, b"outside bytes").unwrap();
    std::os::unix::fs::symlink(&target, designs.join("linked.designcraft")).unwrap();

    let error = reset_design(workspace, "linked").unwrap_err();

    assert!(
        error.message.contains("symlink"),
        "the refusal must name the symlink: {}",
        error.message
    );
    assert_eq!(
        fs::read(&target).unwrap(),
        b"outside bytes",
        "the symlink target must not be rewritten"
    );
    assert!(
        fs::symlink_metadata(designs.join("linked.designcraft"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "the design entry must still be the symlink"
    );
}
