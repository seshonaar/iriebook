//! Narrow Pandoc adapter for EPUB source import.
//!
//! Publication conversion remains in `pandoc.rs`; this adapter only exposes the two
//! source-import operations.

use crate::resource_access::command;
use crate::resource_access::pandoc::resolve_pandoc_path;
use crate::resource_access::traits::EpubConversionAccess;
use crate::utilities::error::IrieBookError;
use anyhow::{Context, Result};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::Command;
use tempfile::NamedTempFile;
use zip::ZipArchive;
use zip::write::FileOptions;

const SKIP_ID_TAGS: &[&str] = &[
    "html", "head", "body", "title", "style", "script", "meta", "link", "base", "svg", "math",
    "image", "span", "a", "img", "h1", "h2", "h3", "h4", "h5", "h6", "div", "table", "figure",
    "code", "li", "tr", "td", "th", "tbody", "thead", "tfoot",
];

const VOID_ID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Pandoc-backed EPUB source converter.
pub struct PandocEpubConverter;

impl EpubConversionAccess for PandocEpubConverter {
    fn extract_epub_ast(&self, epub: &Path, media_dir: &Path) -> Result<String, IrieBookError> {
        fs::create_dir_all(media_dir).map_err(|error| IrieBookError::FileWrite {
            path: media_dir.display().to_string(),
            source: error,
        })?;

        let rewritten = prepare_epub_for_pandoc(epub).map_err(|error| {
            IrieBookError::Validation(format!(
                "Prepare EPUB anchors for Pandoc failed for {}: {error:#}",
                epub.display()
            ))
        })?;
        let input = rewritten.as_ref().map_or(epub, NamedTempFile::path);
        let mut command = Command::new(resolve_pandoc_path());
        command
            .arg(input)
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

fn is_xhtml_entry(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
}

/// Pandoc's EPUB reader drops id attributes on elements such as `<p>` and `<blockquote>`
/// because their AST nodes have no attribute slot. Before invoking Pandoc, move those ids
/// to inline `<span id>` anchors that the reader preserves so every source link target
/// survives import. Returns `None` when no document needs rewriting.
fn prepare_epub_for_pandoc(epub: &Path) -> Result<Option<NamedTempFile>> {
    let mut source =
        ZipArchive::new(File::open(epub).with_context(|| format!("Open {}", epub.display()))?)?;
    let mut needs_rewrite = false;
    for index in 0..source.len() {
        let mut entry = source.by_index(index)?;
        if entry.name().ends_with('/') {
            continue;
        }
        let name = entry.name().to_string();
        if !is_xhtml_entry(&name) {
            continue;
        }
        let mut xml = String::new();
        entry.read_to_string(&mut xml)?;
        if rewrite_epub_ids(&xml) != xml {
            needs_rewrite = true;
            break;
        }
    }
    if !needs_rewrite {
        return Ok(None);
    }

    let temp = tempfile::Builder::new()
        .prefix("iriebook-epub-")
        .suffix(".epub")
        .tempfile()?;
    {
        let mut source = ZipArchive::new(File::open(epub)?)?;
        let mut writer = zip::ZipWriter::new(temp.reopen()?);
        for index in 0..source.len() {
            let mut entry = source.by_index(index)?;
            let name = entry.name().to_string();
            let options = FileOptions::<()>::default().compression_method(if name == "mimetype" {
                zip::CompressionMethod::Stored
            } else {
                zip::CompressionMethod::Deflated
            });
            if name.ends_with('/') {
                writer.add_directory(name, options)?;
                continue;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            if is_xhtml_entry(&name) {
                let xml = String::from_utf8_lossy(&bytes);
                let rewritten = rewrite_epub_ids(&xml);
                if rewritten != xml {
                    bytes = rewritten.into_bytes();
                }
            }
            writer.start_file(name, options)?;
            writer.write_all(&bytes)?;
        }
        writer.finish()?;
    }
    Ok(Some(temp))
}

fn rewrite_epub_ids(xhtml: &str) -> String {
    let lower = xhtml.to_ascii_lowercase();
    let Some(body_open) = find_open_tag(&lower, "body") else {
        return xhtml.to_string();
    };
    let Some(body_end) = find_tag_end(xhtml, body_open) else {
        return xhtml.to_string();
    };
    let Some(body_close) = lower[body_end..]
        .find("</body")
        .map(|offset| body_end + offset)
    else {
        return xhtml.to_string();
    };
    let (body, changed) = rewrite_body_tags(&xhtml[body_end..body_close]);
    if !changed {
        return xhtml.to_string();
    }
    let mut out = String::with_capacity(xhtml.len() + 128);
    out.push_str(&xhtml[..body_end]);
    out.push_str(&body);
    out.push_str(&xhtml[body_close..]);
    out
}

fn find_open_tag(lower: &str, target: &str) -> Option<usize> {
    let needle = format!("<{target}");
    let mut from = 0;
    while let Some(offset) = lower[from..].find(&needle) {
        let index = from + offset;
        let after = index + needle.len();
        if lower
            .as_bytes()
            .get(after)
            .is_some_and(|byte| matches!(byte, b'>' | b'/' | b' ' | b'\n' | b'\r' | b'\t'))
        {
            return Some(index);
        }
        from = after;
    }
    None
}

fn find_tag_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut quote = None;
    for (offset, byte) in bytes.iter().enumerate().skip(start + 1) {
        match quote {
            Some(active) => {
                if *byte == active {
                    quote = None;
                }
            }
            None => match byte {
                b'"' | b'\'' => quote = Some(*byte),
                b'>' => return Some(offset + 1),
                _ => {}
            },
        }
    }
    None
}

fn rewrite_body_tags(input: &str) -> (String, bool) {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len() + 64);
    let mut index = 0;
    let mut changed = false;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            let next = input[index..]
                .find('<')
                .map_or(bytes.len(), |offset| index + offset);
            out.push_str(&input[index..next]);
            index = next;
            continue;
        }
        if input[index..].starts_with("<!--") {
            if let Some(end) = input[index + 4..].find("-->") {
                let end = index + 4 + end + 3;
                out.push_str(&input[index..end]);
                index = end;
                continue;
            }
        }
        if input[index..].starts_with("<![CDATA[") {
            if let Some(end) = input[index + 9..].find("]]>") {
                let end = index + 9 + end + 3;
                out.push_str(&input[index..end]);
                index = end;
                continue;
            }
        }
        if input[index..].starts_with("<!") || input[index..].starts_with("<?") {
            if let Some(end) = find_tag_end(input, index) {
                out.push_str(&input[index..end]);
                index = end;
                continue;
            }
        }
        if input[index..].starts_with("</") {
            if let Some(end) = find_tag_end(input, index) {
                out.push_str(&input[index..end]);
                index = end;
                continue;
            }
        }
        if bytes
            .get(index + 1)
            .is_some_and(|byte| byte.is_ascii_alphabetic())
            && let Some(end) = find_tag_end(input, index)
        {
            let tag = &input[index..end];
            if let Some((rewritten, anchor, anchor_before)) = rewrite_start_tag(tag) {
                if anchor_before {
                    out.push_str(&anchor);
                    out.push_str(&rewritten);
                } else {
                    out.push_str(&rewritten);
                    out.push_str(&anchor);
                }
                changed = true;
            } else {
                out.push_str(tag);
            }
            index = end;
            continue;
        }
        out.push('<');
        index += 1;
    }
    (out, changed)
}

fn rewrite_start_tag(tag: &str) -> Option<(String, String, bool)> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?;
    let trimmed = inner.trim_end();
    let self_closing = trimmed.ends_with('/');
    let name_end = inner
        .find(|c: char| c.is_ascii_whitespace() || c == '/')
        .unwrap_or(inner.len());
    let name = inner[..name_end].to_ascii_lowercase();
    let local = name.rsplit(':').next().unwrap_or(&name);
    if SKIP_ID_TAGS.contains(&local) {
        return None;
    }
    let (start, end, value, quote) = find_id_attribute(inner, name_end)?;
    if value.trim().is_empty() {
        return None;
    }
    let mut without_id = String::with_capacity(inner.len());
    without_id.push_str(&inner[..start]);
    without_id.push_str(&inner[end..]);
    let quote = quote.unwrap_or('"');
    let anchor = format!("<span id={quote}{value}{quote}></span>");
    let before = self_closing || VOID_ID_TAGS.contains(&local);
    Some((format!("<{without_id}>"), anchor, before))
}

fn find_id_attribute(
    inner: &str,
    mut position: usize,
) -> Option<(usize, usize, String, Option<char>)> {
    let bytes = inner.as_bytes();
    while position < bytes.len() {
        let whitespace_start = position;
        while position < bytes.len() && bytes[position].is_ascii_whitespace() {
            position += 1;
        }
        if position >= bytes.len() {
            break;
        }
        if bytes[position] == b'/' {
            break;
        }
        let key_start = position;
        while position < bytes.len()
            && !bytes[position].is_ascii_whitespace()
            && bytes[position] != b'='
            && bytes[position] != b'/'
        {
            position += 1;
        }
        let key = &inner[key_start..position];
        let before_whitespace_end = position;
        while position < bytes.len() && bytes[position].is_ascii_whitespace() {
            position += 1;
        }
        let mut equals = false;
        if position < bytes.len() && bytes[position] == b'=' {
            equals = true;
            position += 1;
            while position < bytes.len() && bytes[position].is_ascii_whitespace() {
                position += 1;
            }
        }
        let mut quote = None;
        let mut value = String::new();
        if equals {
            if position < bytes.len() && matches!(bytes[position], b'"' | b'\'') {
                let active = bytes[position];
                quote = Some(active as char);
                position += 1;
                let value_start = position;
                while position < bytes.len() && bytes[position] != active {
                    position += 1;
                }
                value = inner[value_start..position].to_string();
                if position < bytes.len() {
                    position += 1;
                }
            } else {
                let value_start = position;
                while position < bytes.len()
                    && !bytes[position].is_ascii_whitespace()
                    && bytes[position] != b'/'
                {
                    position += 1;
                }
                value = inner[value_start..position].to_string();
            }
        }
        if key.eq_ignore_ascii_case("id") && equals {
            return Some((whitespace_start, position, value, quote));
        }
        if before_whitespace_end == position && !equals && position == key_start {
            position += 1;
        }
    }
    None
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
