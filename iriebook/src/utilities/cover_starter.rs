//! Bundled DesignCraft cover starter bytes.
//!
//! The starter is a design source only. A design's authored trim and spine are
//! read from the file when it is associated; there is no book-local starter
//! configuration to keep in step with the bytes.

const TEMPLATE_BYTES: &[u8] = include_bytes!("../../resources/cover-starter.designcraft");

pub fn template_bytes() -> &'static [u8] {
    TEMPLATE_BYTES
}

#[cfg(test)]
#[path = "cover_starter_tests.rs"]
mod tests;
