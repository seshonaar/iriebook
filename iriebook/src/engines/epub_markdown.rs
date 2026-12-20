//! Pure Pandoc AST normalization for EPUB source import.
//!
//! The transformer receives Pandoc JSON and package facts. It never invokes Pandoc,
//! touches the filesystem, or stages an import.

use crate::engines::epub_markdown_style::apply_import_styles;
use crate::engines::epub_styles::EpubStyleFacts;
use crate::resource_access::epub_package::{EpubPackage, EpubTocEntry};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubBodyImage {
    pub source: PathBuf,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubMarkdownTransform {
    pub ast_json: String,
    pub body_images: Vec<EpubBodyImage>,
    pub missing_images: Vec<PathBuf>,
    pub dropped_pages: Vec<String>,
    pub chapter_count: usize,
    pub warnings: Vec<String>,
}

pub use crate::engines::epub_markdown_style::normalize_image_attribute_quotes;

pub struct EpubMarkdownTransformer;

impl EpubMarkdownTransformer {
    pub fn transform(
        &self,
        ast_json: &str,
        package: &EpubPackage,
        media_dir: &Path,
    ) -> Result<EpubMarkdownTransform> {
        self.transform_with_styles(ast_json, package, media_dir, &EpubStyleFacts::default())
    }

    pub(crate) fn transform_with_styles(
        &self,
        ast_json: &str,
        package: &EpubPackage,
        media_dir: &Path,
        styles: &EpubStyleFacts,
    ) -> Result<EpubMarkdownTransform> {
        let mut ast: Value = serde_json::from_str(ast_json)?;
        let blocks = ast
            .get_mut("blocks")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| anyhow::anyhow!("Pandoc AST has no blocks array"))?;

        let mut warnings = Vec::new();
        let mut dropped_pages = Vec::new();
        let mut segments = split_segments(std::mem::take(blocks));
        if segments.len() == 1 && segments[0].marker.is_none() {
            warnings
                .push("No Pandoc spine markers found; chapter headings were left unchanged".into());
        }

        let cover_targets = find_cover_targets(&segments, package, media_dir);
        let cover_target = match cover_targets.as_slice() {
            [] => None,
            [target] => Some(target.clone()),
            _ => {
                warnings.push(
                    "Cover image matched more than one body image; no body image was removed"
                        .into(),
                );
                None
            }
        };

        let mut chapter_count = 0usize;
        let mut kept = Vec::new();
        let mut missing_images = Vec::new();
        for segment in &mut segments {
            let marker = segment.marker.as_deref();
            let spine_match = marker
                .map(|marker| match_spine(package, marker))
                .unwrap_or(SpineMatch::None);
            let toc_entry = match &spine_match {
                SpineMatch::Unique(index) => toc_for_path(package, &package.spine[*index].path),
                _ => None,
            };
            let is_declared_nav =
                package
                    .nav_path
                    .as_deref()
                    .is_some_and(|nav| match &spine_match {
                        SpineMatch::Unique(index) => package.spine[*index].path == nav,
                        _ => marker.is_some_and(|marker| {
                            marker == nav
                                || nav.rsplit('/').next().is_some_and(|name| name == marker)
                        }),
                    });
            if is_declared_nav
                || marker.is_some_and(is_dropped_document)
                || toc_entry.is_some_and(|entry| is_dropped_toc_title(&entry.title))
            {
                dropped_pages.push(marker.unwrap_or_default().to_string());
                continue;
            }

            let mut opening = false;
            let mut block_drops = Vec::new();
            let mut filtered = filter_blocks(
                std::mem::take(&mut segment.blocks),
                &mut opening,
                &mut block_drops,
            );
            dropped_pages.extend(block_drops);
            if filtered.is_empty() {
                continue;
            }

            if marker.is_some() {
                match &spine_match {
                    SpineMatch::Ambiguous => warnings.push(format!(
                        "Spine marker {:?} matched more than one package item; chapter normalization skipped",
                        marker.unwrap_or_default()
                    )),
                    SpineMatch::None => warnings.push(format!(
                        "Spine marker {:?} did not match a package item; chapter normalization skipped",
                        marker.unwrap_or_default()
                    )),
                    SpineMatch::Unique(_) => {}
                }
            }
            let chapter = marker.is_some() && !opening && spine_match.is_chapter_candidate();
            if chapter {
                chapter_count += 1;
                normalize_chapter(&mut filtered, toc_entry, chapter_count, &mut warnings);
            }

            let style_document_path = match &spine_match {
                SpineMatch::Unique(index) => package.spine[*index].path.clone(),
                _ => marker.unwrap_or_default().to_string(),
            };
            missing_images.extend(find_missing_image_placeholders(&filtered));
            filtered = apply_import_styles(filtered, styles, &style_document_path);
            if let Some(marker) = marker
                && !filtered.is_empty()
            {
                // Cross-file links target the source spine marker; keep its anchor ahead of
                // the chapter content instead of consuming it with the segment split.
                prepend_anchor(&mut filtered, marker);
            }
            kept.push(filtered);
        }
        let mut kept = kept.into_iter().flatten().collect::<Vec<_>>();

        if let Some(target) = cover_target {
            remove_image_targets(&mut kept, &target);
        }

        let defined_ids = collect_defined_ids(&kept);
        let mut missing_links = BTreeSet::new();
        for block in &mut kept {
            sanitize_internal_links(block, &defined_ids, &mut missing_links);
        }
        for target in missing_links {
            warnings.push(format!(
                "Internal link target {target} was not found; kept as plain text"
            ));
        }

        let mut body_images = Vec::new();
        rewrite_body_images(&mut kept, media_dir, &mut body_images, &mut warnings);
        body_images.sort_by(|left, right| left.target.cmp(&right.target));
        body_images.dedup_by(|left, right| left.target == right.target);

        ast["blocks"] = Value::Array(kept);
        Ok(EpubMarkdownTransform {
            ast_json: serde_json::to_string(&ast)?,
            body_images,
            missing_images,
            dropped_pages,
            chapter_count,
            warnings,
        })
    }
}

#[derive(Debug)]
struct Segment {
    marker: Option<String>,
    blocks: Vec<Value>,
}

fn split_segments(blocks: Vec<Value>) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut current = Segment {
        marker: None,
        blocks: Vec::new(),
    };
    for block in blocks {
        if let Some(marker) = marker_id(&block) {
            if !current.blocks.is_empty() || current.marker.is_some() {
                segments.push(current);
            }
            current = Segment {
                marker: Some(marker),
                blocks: Vec::new(),
            };
        } else {
            current.blocks.push(block);
        }
    }
    if !current.blocks.is_empty() || current.marker.is_some() {
        segments.push(current);
    }
    if segments.is_empty() {
        segments.push(Segment {
            marker: None,
            blocks: Vec::new(),
        });
    }
    segments
}

fn marker_id(block: &Value) -> Option<String> {
    if block.get("t")?.as_str()? != "Para" {
        return None;
    }
    let inlines = block.get("c")?.as_array()?;
    if inlines.len() != 1 {
        return None;
    }
    let span = inlines[0].as_object()?;
    if span.get("t")?.as_str()? != "Span" {
        return None;
    }
    let id = span.get("c")?.get(0)?.get(0)?.as_str()?;
    (!id.trim().is_empty() && !id.contains(' ')).then(|| id.to_string())
}

fn filter_blocks(blocks: Vec<Value>, opening: &mut bool, dropped: &mut Vec<String>) -> Vec<Value> {
    let mut result = Vec::new();
    for block in blocks {
        if let Some(filtered) = filter_block(block, opening, dropped) {
            result.extend(filtered);
        }
    }
    result
}

fn filter_block(block: Value, opening: &mut bool, dropped: &mut Vec<String>) -> Option<Vec<Value>> {
    match block.get("t").and_then(Value::as_str) {
        Some("Div") => {
            let classes = block
                .get("c")
                .and_then(|c| c.get(0))
                .and_then(|attr| attr.get(1))
                .and_then(Value::as_array)
                .map(|classes| {
                    classes
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if classes.iter().any(|class| is_drop_class(class)) {
                dropped.push(format!("div:{classes:?}"));
                return None;
            }
            if classes.iter().any(|class| is_opening_class(class)) {
                *opening = true;
            }
            let id = block
                .get("c")
                .and_then(|c| c.get(0))
                .and_then(|attr| attr.get(0))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let children = block.get("c")?.get(1)?.as_array()?.clone();
            let mut filtered = filter_blocks(children, opening, dropped);
            prepend_anchor(&mut filtered, &id);
            Some(filtered)
        }
        Some("Header") => {
            let empty = block
                .get("c")
                .and_then(|c| c.get(2))
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty);
            (!empty).then_some(vec![block])
        }
        Some("RawBlock") => {
            let html = block
                .get("c")
                .and_then(|c| c.get(0))
                .and_then(Value::as_str)
                == Some("html");
            let text = block
                .get("c")
                .and_then(|c| c.get(1))
                .and_then(Value::as_str)
                .unwrap_or_default();
            if html && (text.contains("<nav") || text.contains("</nav>")) {
                return None;
            }
            Some(vec![block])
        }
        Some("Span") => {
            let empty = block
                .get("c")
                .and_then(|c| c.get(1))
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty);
            (!empty).then_some(vec![block])
        }
        _ => Some(vec![block]),
    }
}

fn anchor_paragraph(id: &str) -> Value {
    json!({
        "t": "Para",
        "c": [{"t": "Span", "c": [[id, [], []], []]}]
    })
}

fn prepend_anchor(blocks: &mut Vec<Value>, id: &str) {
    if id.is_empty() {
        return;
    }
    if let Some(first) = blocks.first_mut() {
        let inlines = match first.get("t").and_then(Value::as_str) {
            Some("Para" | "Plain") => first.get_mut("c").and_then(Value::as_array_mut),
            Some("Header") => first
                .get_mut("c")
                .and_then(|c| c.get_mut(2))
                .and_then(Value::as_array_mut),
            _ => None,
        };
        if let Some(inlines) = inlines {
            inlines.insert(0, json!({"t": "Span", "c": [[id, [], []], []]}));
            return;
        }
    }
    blocks.insert(0, anchor_paragraph(id));
}

fn collect_defined_ids(blocks: &[Value]) -> HashSet<String> {
    fn walk(value: &Value, ids: &mut HashSet<String>) {
        if let Value::Array(items) = value {
            for item in items {
                walk(item, ids);
            }
            return;
        }
        let Value::Object(map) = value else {
            return;
        };
        let attribute = match map.get("t").and_then(Value::as_str) {
            Some("Header") => map.get("c").and_then(|c| c.get(1)),
            Some("Span" | "Div" | "Link" | "Image" | "Code" | "CodeBlock" | "Figure" | "Table") => {
                map.get("c").and_then(|c| c.get(0))
            }
            _ => None,
        };
        if let Some(id) = attribute
            .and_then(Value::as_array)
            .and_then(|attr| attr.first())
            .and_then(Value::as_str)
            && !id.is_empty()
        {
            ids.insert(id.to_string());
        }
        if let Some(children) = map.get("c") {
            walk(children, ids);
        }
    }
    let mut ids = HashSet::new();
    for block in blocks {
        walk(block, &mut ids);
    }
    ids
}

/// Broken internal fragment links would remain dead in every published artifact. Keep their
/// visible text but drop the Link wrapper so the manuscript never promises a missing target.
fn sanitize_internal_links(
    value: &mut Value,
    defined: &HashSet<String>,
    missing: &mut BTreeSet<String>,
) {
    if let Value::Array(items) = value {
        for item in items {
            sanitize_internal_links(item, defined, missing);
        }
        return;
    }
    let broken_target = (value.get("t").and_then(Value::as_str) == Some("Link"))
        .then(|| {
            value
                .get("c")
                .and_then(|c| c.get(2))
                .and_then(|target| target.get(0))
                .and_then(Value::as_str)
        })
        .flatten()
        .filter(|target| target.starts_with('#') && target.len() > 1)
        .filter(|target| !defined.contains(&target[1..]))
        .map(str::to_string);
    if let Some(target) = broken_target {
        let mut node = std::mem::take(value);
        let id = node
            .get("c")
            .and_then(|c| c.get(0))
            .and_then(|attr| attr.get(0))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut content = node
            .get_mut("c")
            .and_then(|c| c.get_mut(1))
            .map(std::mem::take)
            .unwrap_or_else(|| Value::Array(Vec::new()));
        sanitize_internal_links(&mut content, defined, missing);
        let content = content.as_array().cloned().unwrap_or_default();
        missing.insert(target);
        *value = json!({"t": "Span", "c": [[id, [], []], content]});
        return;
    }
    if let Value::Object(map) = value {
        for child in map.values_mut() {
            sanitize_internal_links(child, defined, missing);
        }
    }
}

fn is_drop_class(class: &str) -> bool {
    matches!(
        class,
        "titlepage"
            | "title-page"
            | "copyright-page"
            | "previous-books-page"
            | "nav"
            | "toc"
            | "cover-page"
            | "cover"
            | "cover-image"
            | "landmarks"
    )
}

fn is_opening_class(class: &str) -> bool {
    matches!(
        class,
        "dedication"
            | "dedication-page"
            | "foreword"
            | "preface"
            | "prologue"
            | "epigraph"
            | "acknowledgments"
            | "introduction"
            | "author-note"
            | "letter"
    )
}

fn is_dropped_document(marker: &str) -> bool {
    let name = marker
        .rsplit('/')
        .next()
        .unwrap_or(marker)
        .to_ascii_lowercase();
    name.contains("titlepage")
        || name.contains("title_page")
        || name.starts_with("cover.")
        || name.contains("previous-books")
        || name == "nav.xhtml"
        || name == "toc.xhtml"
        || name == "nav.html"
        || name == "toc.html"
        || name.contains("copyright")
}

fn is_dropped_toc_title(title: &str) -> bool {
    let title = title.trim().to_lowercase();
    matches!(
        title.as_str(),
        "cover"
            | "titel"
            | "title"
            | "title page"
            | "impressum"
            | "imprint"
            | "copyright"
            | "colophon"
            | "inhalt"
            | "inhaltsverzeichnis"
            | "contents"
            | "table of contents"
            | "weitere titel der autorin"
            | "also by"
            | "previous books"
            | "about this book"
            | "über dieses buch"
            | "despre această carte"
            | "hat es dir gefallen?"
    )
}

enum SpineMatch {
    Unique(usize),
    Ambiguous,
    None,
}

impl SpineMatch {
    fn is_chapter_candidate(&self) -> bool {
        !matches!(self, Self::Ambiguous | Self::None)
    }
}

fn match_spine(package: &EpubPackage, marker: &str) -> SpineMatch {
    let marker = marker.split('#').next().unwrap_or(marker);
    let marker = marker.trim_start_matches('/');
    let matches = package
        .spine
        .iter()
        .enumerate()
        .filter(|(_, item)| item.path == marker || item.path.ends_with(&format!("/{marker}")))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    match matches.as_slice() {
        [index] => SpineMatch::Unique(*index),
        [] => SpineMatch::None,
        _ => SpineMatch::Ambiguous,
    }
}

fn toc_for_path<'a>(package: &'a EpubPackage, path: &str) -> Option<&'a EpubTocEntry> {
    package
        .toc
        .iter()
        .find(|entry| entry.path == path && entry.fragment.is_none())
        .or_else(|| package.toc.iter().find(|entry| entry.path == path))
}

fn normalize_chapter(
    blocks: &mut Vec<Value>,
    toc: Option<&EpubTocEntry>,
    chapter_number: usize,
    warnings: &mut Vec<String>,
) {
    if let Some(first_level) = first_header_level(blocks) {
        let shift = 2i64 - i64::from(first_level);
        shift_headers(blocks, shift);
        return;
    }

    let title = toc
        .map(|entry| entry.title.trim())
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            warnings.push(format!(
                "Chapter {chapter_number} had no heading or TOC title; inserted a fallback heading"
            ));
            format!("Chapter {chapter_number}")
        });
    blocks.insert(
        0,
        json!({"t": "Header", "c": [2, ["", [], []], inlines_from_text(&title)]}),
    );
}

fn first_header_level(blocks: &[Value]) -> Option<u8> {
    for block in blocks {
        match block.get("t").and_then(Value::as_str) {
            Some("Header") => {
                return block
                    .get("c")
                    .and_then(|c| c.get(0))
                    .and_then(Value::as_u64)
                    .map(|level| level as u8);
            }
            Some("Div") => {
                if let Some(children) = block
                    .get("c")
                    .and_then(|c| c.get(1))
                    .and_then(Value::as_array)
                    && let Some(level) = first_header_level(children)
                {
                    return Some(level);
                }
            }
            _ => {}
        }
    }
    None
}

fn shift_headers(blocks: &mut [Value], shift: i64) {
    for block in blocks {
        match block.get("t").and_then(Value::as_str) {
            Some("Header") => {
                if let Some(level) = block
                    .get_mut("c")
                    .and_then(|c| c.get_mut(0))
                    .and_then(|value| value.as_u64())
                {
                    let shifted = (i64::from(level as u8) + shift).clamp(1, 6);
                    block["c"][0] = json!(shifted);
                }
            }
            Some("Div") => {
                if let Some(children) = block
                    .get_mut("c")
                    .and_then(|c| c.get_mut(1))
                    .and_then(Value::as_array_mut)
                {
                    shift_headers(children, shift);
                }
            }
            _ => {}
        }
    }
}

fn inlines_from_text(text: &str) -> Vec<Value> {
    let mut inlines = Vec::new();
    for (index, word) in text.split_whitespace().enumerate() {
        if index > 0 {
            inlines.push(json!({"t": "Space"}));
        }
        inlines.push(json!({"t": "Str", "c": word}));
    }
    inlines
}

fn find_cover_targets(
    segments: &[Segment],
    package: &EpubPackage,
    media_dir: &Path,
) -> Vec<String> {
    let Some(cover) = &package.cover else {
        return Vec::new();
    };
    let mut targets = Vec::new();
    let mut collect = |value: &Value| {
        walk_images(value, &mut |image| {
            if let Some(target) = image_target(image)
                && let Some(relative) = media_relative(target, media_dir)
                && Path::new(&cover.path).ends_with(&relative)
            {
                targets.push(target.to_string());
            }
        });
    };
    for segment in segments {
        for block in &segment.blocks {
            collect(block);
        }
    }
    targets.sort();
    targets.dedup();
    targets
}

fn remove_image_targets(blocks: &mut Vec<Value>, target: &str) {
    let mut result = Vec::new();
    for mut block in std::mem::take(blocks) {
        if matches!(
            block.get("t").and_then(Value::as_str),
            Some("Para" | "Plain")
        ) && let Some(inlines) = block.get_mut("c").and_then(Value::as_array_mut)
        {
            let before = inlines.len();
            inlines.retain(|inline| image_target(inline) != Some(target));
            if inlines.is_empty() && before > 0 {
                continue;
            }
        }
        if block.get("t").and_then(Value::as_str) == Some("Div")
            && let Some(children) = block
                .get_mut("c")
                .and_then(|c| c.get_mut(1))
                .and_then(Value::as_array_mut)
        {
            let mut filtered = std::mem::take(children);
            remove_image_targets(&mut filtered, target);
            *children = filtered;
        }
        result.push(block);
    }
    *blocks = result;
}

fn rewrite_body_images(
    blocks: &mut [Value],
    media_dir: &Path,
    body_images: &mut Vec<EpubBodyImage>,
    warnings: &mut Vec<String>,
) {
    for block in blocks {
        walk_images_mut(block, &mut |image| {
            let Some(target) = image_target(image) else {
                return;
            };
            let Some(relative) = media_relative(target, media_dir) else {
                return;
            };
            let relative = relative
                .to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches('/')
                .to_string();
            if relative.is_empty()
                || Path::new(&relative)
                    .components()
                    .any(|component| !matches!(component, Component::Normal(_)))
            {
                warnings.push(format!("Unsafe extracted image path skipped: {relative}"));
                return;
            }
            let target_path = if relative.starts_with("images/") {
                relative.clone()
            } else {
                format!("images/{relative}")
            };
            body_images.push(EpubBodyImage {
                source: media_dir.join(&relative),
                target: target_path.clone(),
            });
            image["c"][2][0] = Value::String(target_path);
        });
    }
}

fn media_relative(target: &str, media_dir: &Path) -> Option<PathBuf> {
    if URL_SCHEME.iter().any(|scheme| target.starts_with(scheme)) {
        return None;
    }
    let path = Path::new(target);
    path.strip_prefix(media_dir).ok().map(Path::to_path_buf)
}

fn find_missing_image_placeholders(blocks: &[Value]) -> Vec<PathBuf> {
    fn walk(value: &Value, found: &mut Vec<PathBuf>) {
        if value.get("t").and_then(Value::as_str) == Some("Span")
            && let Some(attribute) = value
                .get("c")
                .and_then(|content| content.get(0))
                .and_then(Value::as_array)
            && attribute
                .get(1)
                .and_then(Value::as_array)
                .is_some_and(|classes| {
                    classes
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|class| class == "placeholder")
                })
            && let Some(key_values) = attribute.get(2).and_then(Value::as_array)
            && let Some(original) = key_values.iter().find_map(|entry| {
                let pair = entry.as_array()?;
                (pair.first()?.as_str()? == "original-image-src").then(|| pair.get(1))
            })
            && let Some(path) = original.and_then(Value::as_str)
            && !path.trim().is_empty()
        {
            found.push(PathBuf::from(path));
        }
        if value.get("t").and_then(Value::as_str) == Some("RawBlock")
            && let Some(html) = value
                .get("c")
                .and_then(|content| content.get(1))
                .and_then(Value::as_str)
            && let Some(position) = html.find("data-original-image-src=\"")
        {
            let rest = &html[position + "data-original-image-src=\"".len()..];
            if let Some(end) = rest.find('"')
                && !rest[..end].trim().is_empty()
            {
                found.push(PathBuf::from(&rest[..end]));
            }
        }
        if let Some(children) = value.get("c") {
            match children {
                Value::Array(values) => {
                    for child in values {
                        walk(child, found);
                    }
                }
                Value::Object(_) => walk(children, found),
                _ => {}
            }
        }
    }

    let mut found = Vec::new();
    for block in blocks {
        walk(block, &mut found);
    }
    found.sort();
    found.dedup();
    found
}

fn image_target(image: &Value) -> Option<&str> {
    (image.get("t")?.as_str()? == "Image")
        .then(|| image.get("c")?.get(2)?.get(0)?.as_str())
        .flatten()
}

fn walk_images(value: &Value, visit: &mut impl FnMut(&Value)) {
    if let Value::Array(values) = value {
        for child in values {
            walk_images(child, visit);
        }
        return;
    }
    if value.get("t").and_then(Value::as_str) == Some("Image") {
        visit(value);
    }
    if let Some(children) = value.get("c") {
        walk_images(children, visit);
    }
}

fn walk_images_mut(value: &mut Value, visit: &mut impl FnMut(&mut Value)) {
    if let Value::Array(values) = value {
        for child in values {
            walk_images_mut(child, visit);
        }
        return;
    }
    if value.get("t").and_then(Value::as_str) == Some("Image") {
        visit(value);
    }
    if let Some(children) = value.get_mut("c") {
        walk_images_mut(children, visit);
    }
}

const URL_SCHEME: &[&str] = &["http://", "https://", "data:", "file:"];

#[cfg(test)]
#[path = "epub_markdown_tests.rs"]
mod tests;
