use super::cover_loading_engine::{
    CoverLoadingEngine, CoverStatus, DefaultCoverLoadingEngine, MockCoverLoadingEngine,
    OnCoverLoaded,
};
use iriebook::resource_access::file::replace_cover_image;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Manager for book-related UI operations and state
///
/// Manages a collection of cover loading engines (one per book).
/// Refreshing the book list clears this collection.
pub struct BookUIManager {
    engines: Vec<(PathBuf, Arc<dyn CoverLoadingEngine>)>,
    use_mock_engine: bool,
    on_cover_loaded: Option<OnCoverLoaded>,
}

impl BookUIManager {
    pub fn new(use_mock_engine: bool) -> Self {
        Self {
            engines: Vec::new(),
            use_mock_engine,
            on_cover_loaded: None,
        }
    }

    /// Set callback to be invoked when any cover finishes loading
    pub fn set_on_cover_loaded<F>(&mut self, callback: F)
    where
        F: Fn(String) + Send + Sync + 'static,
    {
        self.on_cover_loaded = Some(Arc::new(callback));
    }

    /// Factory method: create appropriate engine implementation
    fn create_engine(&self, cover_path: &Path) -> Arc<dyn CoverLoadingEngine> {
        if self.use_mock_engine {
            Arc::new(MockCoverLoadingEngine::new())
        } else {
            Arc::new(DefaultCoverLoadingEngine::new(
                cover_path,
                self.on_cover_loaded.clone(),
            ))
        }
    }

    /// Get or create the engine for a book's current cover path.
    ///
    /// The key is the cover path because that is what the engine loads and what
    /// a cover replacement changes. Callers must not key this by the manuscript
    /// path: the engine would then reject the cover path as a mismatch.
    pub fn get_or_create_engine(&mut self, cover_path: &Path) -> Arc<dyn CoverLoadingEngine> {
        if let Some((_, engine)) = self.engines.iter().find(|(path, _)| path == cover_path) {
            return engine.clone();
        }

        let engine = self.create_engine(cover_path);
        self.engines
            .push((cover_path.to_path_buf(), engine.clone()));
        engine
    }

    /// Clear all engines (called when book list is refreshed)
    pub fn clear_engines(&mut self) {
        self.engines.clear();
    }

    fn remove_engine(&mut self, cover_path: &Path) {
        self.engines.retain(|(path, _)| path != cover_path);
    }

    /// Get thumbnail for a cover path. The path is the engine key.
    pub fn get_thumbnail(&mut self, cover_path: &Path) -> CoverStatus {
        let engine = self.get_or_create_engine(cover_path);
        engine.get_thumbnail(cover_path)
    }

    /// Refresh the in-memory thumbnail for a cover path after the core cover
    /// workflow has already written the replacement. The write owner stays in
    /// core; this only invalidates and reloads the UI cache.
    pub fn refresh_cover(&mut self, cover_path: &Path) {
        self.remove_engine(cover_path);
        let _ = self.get_thumbnail(cover_path);
    }

    /// Replace cover image and trigger a fresh thumbnail load
    pub fn replace_cover_image(
        &mut self,
        book_path: &Path,
        source_image: &Path,
    ) -> Result<(), String> {
        let cover_path = replace_cover_image(book_path, source_image).map_err(|e| e.to_string())?;

        if !cover_path.exists() {
            return Err(format!(
                "Cover image not found after replace: {}",
                cover_path.display()
            ));
        }

        self.refresh_cover(&cover_path);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_manager_creates_engine_on_first_request() {
        let mut manager = BookUIManager::new(true); // Use mock engine for test
        let cover_path = PathBuf::from("/test/cover.jpg");

        // First request should create engine and return NotStarted (mock default)
        let status = manager.get_thumbnail(&cover_path);
        assert!(matches!(status, CoverStatus::NotStarted));

        // Engine should be stored
        assert_eq!(manager.engines.len(), 1);
    }

    #[test]
    fn test_manager_reuses_existing_engine() {
        let mut manager = BookUIManager::new(true); // Use mock engine for test
        let cover_path = PathBuf::from("/test/cover.jpg");

        // First request
        let status1 = manager.get_thumbnail(&cover_path);
        let len1 = manager.engines.len();

        // Second request with the same cover path
        let status2 = manager.get_thumbnail(&cover_path);
        let len2 = manager.engines.len();

        // Mock engine returns NotStarted for new requests
        assert!(matches!(status1, CoverStatus::NotStarted));
        assert!(matches!(status2, CoverStatus::NotStarted));

        // Should not create another engine
        assert_eq!(len1, len2);
    }

    #[test]
    fn test_manager_clears_engines() {
        let mut manager = BookUIManager::new(true); // Use mock engine for test
        let cover_path = PathBuf::from("/test/cover.jpg");

        // Create an engine
        manager.get_thumbnail(&cover_path);
        assert_eq!(manager.engines.len(), 1);

        // Clear engines
        manager.clear_engines();
        assert_eq!(manager.engines.len(), 0);
    }

    #[test]
    fn test_manager_uses_mock_engine() {
        let mut manager = BookUIManager::new(true);
        let cover_path = PathBuf::from("/test/cover.jpg");

        // Mock engine should return NotStarted by default
        let status = manager.get_thumbnail(&cover_path);
        assert!(matches!(status, CoverStatus::NotStarted));
    }

    #[test]
    fn test_manager_creates_separate_engines() {
        let mut manager = BookUIManager::new(true); // Use mock engine for test
        let cover_path1 = PathBuf::from("/test/cover1.jpg");
        let cover_path2 = PathBuf::from("/test/cover2.jpg");

        // Create engines for different covers
        manager.get_thumbnail(&cover_path1);
        manager.get_thumbnail(&cover_path2);

        // Should have two engines
        assert_eq!(manager.engines.len(), 2);
    }

    #[test]
    fn test_replace_cover_image_resets_cover_keyed_engine() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let book_path = temp_dir.path().join("book.md");
        std::fs::write(&book_path, "# Test").unwrap();

        let source_image = temp_dir.path().join("source.png");
        let image = image::RgbImage::new(1, 1);
        image.save(&source_image).unwrap();

        let cover_path = temp_dir.path().join("cover.jpg");
        let mut manager = BookUIManager::new(true);

        let _ = manager.get_thumbnail(&cover_path);
        assert_eq!(manager.engines[0].0, cover_path);
        let initial_engine = manager.engines[0].1.clone();

        manager
            .replace_cover_image(&book_path, &source_image)
            .unwrap();

        assert_eq!(manager.engines.len(), 1);
        assert_eq!(manager.engines[0].0, cover_path);
        let new_engine = manager.engines[0].1.clone();
        assert!(!Arc::ptr_eq(&initial_engine, &new_engine));
    }
}
