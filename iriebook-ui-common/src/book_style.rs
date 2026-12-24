//! Shared style-options operations for book-detail UI adapters.

use iriebook::resource_access::file;
use iriebook::utilities::book_style::BookStyleOptions;
use std::path::Path;

/// Read a book's effective style options. Core supplies defaults and validation.
pub fn get_book_style_options(book_path: &Path) -> Result<BookStyleOptions, String> {
    let metadata = file::load_metadata(book_path)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Metadata not found".to_string())?;
    Ok(BookStyleOptions::from_metadata(&metadata))
}

/// Persist the operator's explicit style choices in the book's metadata.
pub fn save_book_style_options(book_path: &Path, options: &BookStyleOptions) -> Result<(), String> {
    let mut metadata = file::load_metadata(book_path)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "Metadata not found".to_string())?;
    options.apply_to_metadata(&mut metadata)?;
    file::save_metadata_exact(book_path, &metadata).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "book_style_tests.rs"]
mod tests;
