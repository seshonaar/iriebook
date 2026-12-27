use iriebook::managers::diff_manager::DiffManager;
pub use iriebook::utilities::types::RevisionDiff;

/// Get diffs for all books/editions and loose text files changed in a revision.
///
/// Uses `DiffManager::get_revision_diffs()` so the manager owns virtual-book
/// composition, added/deleted handling and file classification.
pub async fn get_revision_diffs<F>(
    commit_hash: &str,
    diff_manager: &DiffManager,
    progress_callback: F,
) -> Result<Vec<RevisionDiff>, String>
where
    F: Fn(String) + Send + 'static,
{
    progress_callback("Scanning for changed books...".to_string());
    let diffs = diff_manager
        .get_revision_diffs(commit_hash)
        .await
        .map_err(|e| e.to_string())?;
    progress_callback(format!("Comparing {} books...", diffs.len()));
    progress_callback("Comparison complete".to_string());
    Ok(diffs)
}

/// Get diffs for all books/editions and loose text files changed in the working tree.
///
/// Uses `DiffManager::get_local_diffs()` so the manager owns virtual-book
/// composition, added/deleted handling and file classification.
pub async fn get_local_diffs<F>(
    diff_manager: &DiffManager,
    progress_callback: F,
) -> Result<Vec<RevisionDiff>, String>
where
    F: Fn(String) + Send + 'static,
{
    progress_callback("Scanning for uncommitted books...".to_string());
    let diffs = diff_manager
        .get_local_diffs()
        .await
        .map_err(|e| e.to_string())?;
    progress_callback(format!("Comparing {} books...", diffs.len()));
    progress_callback("Comparison complete".to_string());
    Ok(diffs)
}

/// Get diff between original book and processed fixed.md
///
/// Compares the original manuscript with the processed version in irie/fixed.md.
/// Returns error if fixed.md doesn't exist yet.
///
/// # Arguments
/// * `book_path` - Absolute path to the original book file
/// * `diff_manager` - The diff manager instance
///
/// # Returns
/// * `Ok(DiffComparison)` with the comparison
/// * `Err(String)` if fixed.md doesn't exist or comparison fails
pub async fn get_book_processing_diff(
    book_path: &str,
    diff_manager: &DiffManager,
) -> Result<iriebook::utilities::types::DiffComparison, String> {
    use iriebook::resource_access::file;
    use iriebook::utilities::types::{DiffRequest, DiffSourceId, DisplayName};
    use std::path::Path;

    let original_path = Path::new(book_path);

    // Generate path to fixed.md using existing utility
    let fixed_path = file::generate_output_path(original_path)
        .map_err(|e| format!("Failed to generate fixed.md path: {}", e))?;

    // Check if fixed.md exists
    if !fixed_path.exists() {
        return Err("No processed version available. Please process this book first.".to_string());
    }

    // Create diff request
    let request = DiffRequest {
        left_source: DiffSourceId(book_path.to_string()),
        left_display_name: DisplayName("Original".to_string()),
        right_source: DiffSourceId(fixed_path.display().to_string()),
        right_display_name: DisplayName("Processed".to_string()),
        relative_path: String::new(), // Not used for file-to-file comparison
    };

    // Use DiffManager with context trimming (same as git diffs)
    let context_config = iriebook::utilities::diff_trimmer::ContextConfig::default();
    diff_manager
        .compare_with_context(&request, context_config)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    // Note: Testing get_revision_diffs would require a mock DiffManager
    // For now, we're ensuring the module compiles correctly

    #[test]
    fn test_module_compiles() {
        // This test ensures the module compiles without errors
        assert!(true);
    }
}
