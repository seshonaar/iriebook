//! Narrow Pandoc adapter for EPUB source import.
//!
//! Publication conversion remains in `pandoc.rs`; this adapter only exposes the two
//! source-import operations.

use crate::resource_access::command;
use crate::resource_access::pandoc::resolve_pandoc_path;
use crate::resource_access::traits::EpubConversionAccess;
use crate::utilities::error::IrieBookError;
use std::fs;
use std::path::Path;
use std::process::Command;

/// Pandoc-backed EPUB source converter.
pub struct PandocEpubConverter;

impl EpubConversionAccess for PandocEpubConverter {
    fn extract_epub_ast(&self, epub: &Path, media_dir: &Path) -> Result<String, IrieBookError> {
        fs::create_dir_all(media_dir).map_err(|error| IrieBookError::FileWrite {
            path: media_dir.display().to_string(),
            source: error,
        })?;

        let mut command = Command::new(resolve_pandoc_path());
        command
            .arg(epub)
            .args(["-f", "epub", "-t", "json", "--extract-media"])
            .arg(media_dir);
        command::remove_appimage_environment(&mut command);

        let output = command.output().map_err(|error| IrieBookError::FileRead {
            path: "pandoc".into(),
            source: error,
        })?;
        if !output.status.success() {
            return Err(command_failure(epub, &output.stderr));
        }
        let ast = String::from_utf8_lossy(&output.stdout).into_owned();
        if ast.trim().is_empty() {
            return Err(command_failure(epub, b"Pandoc returned an empty AST"));
        }
        Ok(ast)
    }

    fn render_markdown_ast(&self, ast_path: &Path, output: &Path) -> Result<String, IrieBookError> {
        let mut command = Command::new(resolve_pandoc_path());
        command
            .args(["-f", "json", "-t", "markdown-smart", "--wrap=none", "-o"])
            .arg(output)
            .arg(ast_path);
        command::remove_appimage_environment(&mut command);

        let result = command.output().map_err(|error| IrieBookError::FileRead {
            path: "pandoc".into(),
            source: error,
        })?;
        if !result.status.success() {
            return Err(command_failure(ast_path, &result.stderr));
        }
        Ok(command::format_output(result))
    }
}

fn command_failure(path: &Path, stderr: &[u8]) -> IrieBookError {
    let message = String::from_utf8_lossy(stderr).trim().to_string();
    IrieBookError::FileRead {
        path: path.display().to_string(),
        source: std::io::Error::other(if message.is_empty() {
            "Pandoc command failed".to_string()
        } else {
            message
        }),
    }
}

#[cfg(test)]
#[path = "pandoc_epub_tests.rs"]
mod tests;
