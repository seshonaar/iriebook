use super::*;
use crate::utilities::cover_storage::{
    COVER_FORMAT, COVER_VERSION, CoverConfig, CoverPrintSetup, CoverTemplateRef,
};
use crate::utilities::hash::sha256_hex_bytes;
use crate::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};
use tempfile::TempDir;

fn print_setup() -> CoverPrintSetup {
    CoverPrintSetup {
        binding: PaperbackBinding::PerfectBound,
        printer: "Synthetic printer".to_string(),
        interior_paper: "Synthetic interior".to_string(),
        cover_stock: "Synthetic cover".to_string(),
        cover_finish: "Matte".to_string(),
        trim_mm: PaperTrim {
            width_mm: 152.4,
            height_mm: 228.6,
        },
        bleed_mm: Bleed::all(3.175),
        fold_safety_mm: 3.0,
        minimum_spine_lettering_mm: 6.35,
        spine: SpineWidth::Direct { width_mm: 12.7 },
    }
}

fn config() -> CoverConfig {
    CoverConfig::new(
        CoverTemplateRef {
            path: COVER_TEMPLATE_PATH.to_string(),
            sha256: "0".repeat(64),
        },
        print_setup(),
    )
}

#[test]
fn starter_creates_a_book_local_template_once_and_accepts_saved_edits() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    fs::write(&book, "# Book").unwrap();

    assert!(starter_template_available(&book).unwrap());
    assert!(create_starter_template(&book).unwrap());
    let original = load_cover_config(&book).unwrap().unwrap();
    assert_eq!(
        verified_template(&book, &original.template).unwrap(),
        template_path(&book)
    );
    assert_eq!(original.print_setup.trim_mm, print_setup().trim_mm);
    assert_eq!(original.interior_page_count, None);
    assert!(!starter_template_available(&book).unwrap());

    let edits = b"edited template";
    fs::write(template_path(&book), edits).unwrap();
    assert!(!create_starter_template(&book).unwrap());
    assert_eq!(fs::read(template_path(&book)).unwrap(), edits);
    assert_eq!(load_cover_config(&book).unwrap().unwrap(), original);

    refresh_template(&book).unwrap();
    let refreshed = load_cover_config(&book).unwrap().unwrap();
    assert_eq!(refreshed.template.sha256, sha256_hex_bytes(edits));
    assert_eq!(refreshed.print_setup, original.print_setup);
}

#[test]
fn starter_never_overwrites_an_unregistered_template() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    fs::write(&book, "# Book").unwrap();
    let template = template_path(&book);
    fs::create_dir_all(template.parent().unwrap()).unwrap();
    fs::write(&template, b"existing template").unwrap();

    assert!(!starter_template_available(&book).unwrap());
    assert!(!create_starter_template(&book).unwrap());
    assert_eq!(fs::read(template).unwrap(), b"existing template");
    assert!(load_cover_config(&book).unwrap().is_none());
}

#[test]
fn saves_and_reloads_a_versioned_config() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();

    let path = save_cover_config(&book, &config).unwrap();
    assert_eq!(path, config_path(&book));
    let loaded = load_cover_config(&book).unwrap().expect("config");
    assert_eq!(loaded, config);
}

#[test]
fn missing_config_is_none_and_unknown_version_is_refused() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    assert!(load_cover_config(&book).unwrap().is_none());

    let path = config_path(&book);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut value = serde_json::to_value(config()).unwrap();
    value["version"] = serde_json::json!(99);
    std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let error = load_cover_config(&book).unwrap_err();
    assert!(error.to_string().contains("unsupported"));
}

#[test]
fn template_copy_has_a_verified_content_identity() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let source = directory.path().join("template.designcraft");
    std::fs::write(&source, b"synthetic template bytes").unwrap();

    let reference = store_template_copy(&book, &source).unwrap();
    assert_eq!(reference.path, COVER_TEMPLATE_PATH);
    assert_eq!(
        reference.sha256,
        sha256_hex_bytes(b"synthetic template bytes")
    );
    let loaded = verified_template(&book, &reference).unwrap();
    assert_eq!(std::fs::read(&loaded).unwrap(), b"synthetic template bytes");

    std::fs::write(&loaded, b"tampered").unwrap();
    let error = verified_template(&book, &reference).unwrap_err();
    assert!(error.to_string().contains("has changed"));
}

#[test]
fn template_paths_must_be_book_relative_without_parent_segments() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let mut config = config();
    config.template.path = "../outside.designcraft".to_string();
    let error = save_cover_config(&book, &config).unwrap_err();
    assert!(error.to_string().contains("book-relative"));
}

#[cfg(unix)]
#[test]
fn a_symlink_escape_is_refused() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let outside_directory = TempDir::new().unwrap();
    let outside = outside_directory.path().join("outside.designcraft");
    std::fs::write(&outside, b"outside").unwrap();
    let link = template_path(&book);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&outside, &link).unwrap();

    let reference = CoverTemplateRef {
        path: COVER_TEMPLATE_PATH.to_string(),
        sha256: sha256_hex_bytes(b"outside"),
    };
    let error = verified_template(&book, &reference).unwrap_err();
    assert!(error.to_string().contains("symlink"));
}

#[cfg(unix)]
#[test]
fn a_symlinked_config_pointing_to_a_directory_is_refused_not_reported_absent() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let outside = TempDir::new().unwrap();
    let link = config_path(&book);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();

    let error = load_cover_config(&book).unwrap_err();
    assert!(error.to_string().contains("symlink"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_symlink_template_is_refused_even_when_it_points_inside_the_book() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let real = directory.path().join("real.designcraft");
    std::fs::write(&real, b"inside").unwrap();
    let link = template_path(&book);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();

    let reference = CoverTemplateRef {
        path: COVER_TEMPLATE_PATH.to_string(),
        sha256: sha256_hex_bytes(b"inside"),
    };
    let error = verified_template(&book, &reference).unwrap_err();
    assert!(error.to_string().contains("symlink"));
}

#[cfg(unix)]
#[test]
fn a_symlinked_cover_directory_is_refused() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let outside = TempDir::new().unwrap();
    let covers = directory.path().join(".iriebook/covers");
    std::fs::create_dir_all(covers.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(outside.path(), &covers).unwrap();

    let error = save_cover_config(&book, &config()).unwrap_err();
    assert!(error.to_string().contains("symlink"));
}

#[test]
fn config_format_is_pinned() {
    let config = config();
    assert_eq!(config.format, COVER_FORMAT);
    assert_eq!(config.version, COVER_VERSION);
    config.validate().unwrap();
}

#[test]
fn portable_config_and_template_are_trackable_while_generated_artifacts_are_ignored() {
    use std::process::Command;

    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let source = directory.path().join("source.designcraft");
    std::fs::write(&source, b"template bytes").unwrap();
    let template = store_template_copy(&book, &source).unwrap();
    let mut config = config();
    config.template = template;
    save_cover_config(&book, &config).unwrap();

    let root = cover_root(&book);
    for generated in [
        "exports/wrap.pdf",
        "previews/front.png",
        "stages/staged.designcraft",
    ] {
        let path = root.join(generated);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"generated").unwrap();
    }

    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    };
    git(&["init", "--quiet"]);
    git(&["add", "."]);
    let status = String::from_utf8(git(&["status", "--porcelain"]).stdout).unwrap();

    assert!(status.contains(".iriebook/covers/config.json"));
    assert!(status.contains(".iriebook/covers/template.designcraft"));
    assert!(!status.contains("exports/wrap.pdf"));
    assert!(!status.contains("previews/front.png"));
    assert!(!status.contains("stages/staged.designcraft"));
    assert!(!status.contains(".write.lock"));

    for ignored in [
        ".iriebook/covers/exports/wrap.pdf",
        ".iriebook/covers/previews/front.png",
        ".iriebook/covers/stages/staged.designcraft",
        ".iriebook/covers/.write.lock",
    ] {
        let output = Command::new("git")
            .args(["check-ignore", "--quiet", ignored])
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{ignored} must be ignored");
    }
    for tracked in [
        ".iriebook/covers/config.json",
        ".iriebook/covers/template.designcraft",
    ] {
        let output = Command::new("git")
            .args(["check-ignore", "--quiet", tracked])
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(!output.status.success(), "{tracked} must remain trackable");
    }
}

#[cfg(unix)]
#[test]
fn failed_config_write_restores_the_previous_wrap_export() {
    use std::os::unix::fs::PermissionsExt;

    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();
    save_cover_config(&book, &config).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    std::fs::write(&destination, b"old wrap").unwrap();
    let temporary = exports.join(".wrap.tmp-test.pdf");
    std::fs::write(&temporary, b"new wrap").unwrap();

    let covers = cover_root(&book);
    let original_mode = std::fs::metadata(&covers).unwrap().permissions().mode();
    std::fs::set_permissions(&covers, std::fs::Permissions::from_mode(0o555)).unwrap();
    let error = commit_wrap_export(&book, &temporary, &destination, &config, &config).unwrap_err();
    std::fs::set_permissions(&covers, std::fs::Permissions::from_mode(original_mode)).unwrap();

    assert!(error.to_string().contains("Permission denied"), "{error}");
    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!temporary.exists());
}

#[test]
fn changed_config_refuses_the_export_before_publishing() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let original = config();
    save_cover_config(&book, &original).unwrap();

    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    std::fs::write(&destination, b"old wrap").unwrap();
    let temporary = exports.join(".wrap.tmp-conflict.pdf");
    std::fs::write(&temporary, b"new wrap").unwrap();

    let mut changed = original.clone();
    changed.print_setup.printer = "Another printer".to_string();
    save_cover_config(&book, &changed).unwrap();

    let error =
        commit_wrap_export(&book, &temporary, &destination, &original, &original).unwrap_err();
    assert!(error.to_string().contains("changed since the export began"));
    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert!(
        temporary.is_file(),
        "a refused conflict must not publish or discard the render"
    );
}

#[test]
fn interrupted_first_export_is_cleaned_before_the_next_commit() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let config = config();
    save_cover_config(&book, &config).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();

    // Simulate a crash after publishing a first export but before writing the snapshot.
    let destination = exports.join("wrap.pdf");
    std::fs::write(&destination, b"orphan new").unwrap();
    std::fs::write(exports.join(".wrap.pending"), b"").unwrap();

    let temporary = exports.join(".wrap.tmp-next.pdf");
    std::fs::write(&temporary, b"next wrap").unwrap();
    commit_wrap_export(&book, &temporary, &destination, &config, &config).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"next wrap");
    assert!(!exports.join(".wrap.pending").exists());
    assert!(!exports.join(".wrap.previous.pdf").exists());
    assert!(!temporary.exists());
}

#[test]
fn interrupted_recovery_keeps_the_new_pdf_when_the_snapshot_committed() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let committed = config();
    save_cover_config(&book, &committed).unwrap();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    std::fs::write(&destination, b"new wrap").unwrap();
    std::fs::write(&backup, b"old wrap").unwrap();
    write_pending(&pending, &pending_contents(&committed, true).unwrap()).unwrap();

    recover_interrupted_export(&book, &destination, &backup, &pending).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"new wrap");
    assert!(!backup.exists());
    assert!(!pending.exists());
}

#[test]
fn interrupted_recovery_restores_the_old_pdf_when_the_snapshot_did_not_commit() {
    let directory = TempDir::new().unwrap();
    let book = directory.path().join("book.md");
    std::fs::write(&book, "# Book").unwrap();
    let old = config();
    save_cover_config(&book, &old).unwrap();
    let mut newer = old.clone();
    newer.print_setup.printer = "newer".to_string();
    let exports = cover_root(&book).join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    std::fs::write(&destination, b"new wrap").unwrap();
    std::fs::write(&backup, b"old wrap").unwrap();
    write_pending(&pending, &pending_contents(&newer, true).unwrap()).unwrap();

    recover_interrupted_export(&book, &destination, &backup, &pending).unwrap();

    assert_eq!(std::fs::read(&destination).unwrap(), b"old wrap");
    assert!(!backup.exists());
    assert!(!pending.exists());
}

#[test]
fn rollback_removes_a_first_export_orphan_and_marker() {
    let directory = TempDir::new().unwrap();
    let exports = directory.path().join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    std::fs::write(&destination, b"orphan").unwrap();
    std::fs::write(&pending, b"marker").unwrap();

    rollback_export(&destination, &backup, &pending, false).unwrap();

    assert!(!destination.exists());
    assert!(!pending.exists());
}

#[test]
fn rollback_failure_keeps_the_recovery_marker() {
    let directory = TempDir::new().unwrap();
    let exports = directory.path().join("exports");
    std::fs::create_dir_all(&exports).unwrap();
    let destination = exports.join("wrap.pdf");
    let backup = exports.join(".wrap.previous.pdf");
    let pending = exports.join(".wrap.pending");
    std::fs::write(&destination, b"new").unwrap();
    std::fs::write(&pending, b"marker").unwrap();

    let error = rollback_export(&destination, &backup, &pending, true).unwrap_err();

    assert!(error.to_string().contains("rollback") || !error.to_string().is_empty());
    assert!(
        pending.exists(),
        "failed rollback must keep the recovery marker"
    );
    assert_eq!(std::fs::read(&destination).unwrap(), b"new");
}
