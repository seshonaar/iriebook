use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

struct CountingThumbnailer {
    calls: AtomicUsize,
}

impl DesignCraftThumbnailer for CountingThumbnailer {
    fn render_thumbnail(
        &self,
        _design: &std::path::Path,
        output: &std::path::Path,
        _size: u32,
    ) -> Result<(), IrieBookError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        fs::write(output, b"png").map_err(|source| IrieBookError::FileWrite {
            path: output.display().to_string(),
            source,
        })
    }
}

fn library(root: &TempDir) -> CoverDesignLibrary {
    let library = CoverDesignLibrary::new(root.path());
    library.write_new("canonical", b"design").unwrap();
    library
}

#[test]
fn a_thumbnail_is_rendered_once_and_reused_for_the_same_digest() {
    let root = TempDir::new().unwrap();
    let library = library(&root);
    let digest = library.digest("canonical").unwrap();
    let thumbnailer = Arc::new(CountingThumbnailer {
        calls: AtomicUsize::new(0),
    });
    let manager = CoverDesignThumbnailManager::new(root.path(), thumbnailer.clone());

    let first = manager.ensure("canonical", &digest).unwrap();
    let second = manager.ensure("canonical", &digest).unwrap();

    assert_eq!(first, second);
    assert_eq!(thumbnailer.calls.load(Ordering::SeqCst), 1);
    assert!(first.starts_with(root.path().join(".iriebook/design-thumbnails")));
    assert!(first.is_file());
}

#[test]
fn a_new_digest_renders_a_new_thumbnail() {
    let root = TempDir::new().unwrap();
    let library = library(&root);
    let thumbnailer = Arc::new(CountingThumbnailer {
        calls: AtomicUsize::new(0),
    });
    let manager = CoverDesignThumbnailManager::new(root.path(), thumbnailer.clone());

    let first = manager
        .ensure("canonical", &library.digest("canonical").unwrap())
        .unwrap();
    library.write_new("noir", b"other").unwrap();
    let second = manager
        .ensure("noir", &library.digest("noir").unwrap())
        .unwrap();

    assert_ne!(first, second);
    assert_eq!(thumbnailer.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn a_missing_design_fails_before_the_renderer_runs() {
    let root = TempDir::new().unwrap();
    let thumbnailer = Arc::new(CountingThumbnailer {
        calls: AtomicUsize::new(0),
    });
    let manager = CoverDesignThumbnailManager::new(root.path(), thumbnailer.clone());

    let error = manager
        .ensure("absent", "0".repeat(64).as_str())
        .unwrap_err();
    assert!(error.to_string().contains("does not exist"));
    assert_eq!(thumbnailer.calls.load(Ordering::SeqCst), 0);
}
