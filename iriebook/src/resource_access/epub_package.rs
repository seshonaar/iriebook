//! Read-only EPUB package access.
//!
//! This module adapts the EPUB container to owned package facts. It deliberately does not
//! map metadata to `BookMetadata`, transform Markdown, invoke Pandoc, or write files.
//! Those are separate policy/workflow concerns.

use anyhow::{Context, Result, bail, ensure};
use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesStart, BytesText, Event};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};
use zip::ZipArchive;

/// Raw metadata facts read from the EPUB package document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EpubMetadataFacts {
    pub titles: Vec<String>,
    pub creators: Vec<String>,
    pub languages: Vec<String>,
    pub identifiers: Vec<EpubIdentifierFacts>,
    pub rights: Vec<String>,
    /// Raw `<meta>` elements. Series/position interpretation is metadata policy and is
    /// deliberately left to a separate mapper.
    pub meta: Vec<EpubMetaFacts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubIdentifierFacts {
    pub scheme: Option<String>,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubMetaFacts {
    pub id: Option<String>,
    pub property: Option<String>,
    pub name: Option<String>,
    pub content: Option<String>,
    pub value: Option<String>,
    pub refines: Option<String>,
}

/// One package spine entry, resolved to an archive-relative path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubSpineItem {
    pub idref: String,
    pub path: String,
    pub media_type: Option<String>,
    pub linear: bool,
    pub properties: Vec<String>,
}

/// One raw table-of-contents entry from EPUB 3 nav or EPUB 2 NCX.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubTocEntry {
    pub title: String,
    pub path: String,
    pub fragment: Option<String>,
    pub level: usize,
    pub source: EpubTocSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpubTocSource {
    Nav,
    Ncx,
}

/// Cover bytes returned by the package reader so later layers do not reopen the archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubCover {
    pub path: String,
    pub media_type: Option<String>,
    pub bytes: Vec<u8>,
}

/// Raw encryption.xml entry. A later policy decides whether it is font obfuscation or
/// content DRM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubEncryptionEntry {
    pub algorithm: Option<String>,
    pub path: String,
}

/// Raw stylesheet text from the EPUB manifest.
///
/// CSS interpretation is an engine concern; the package reader only returns the bytes it
/// found and their archive-relative path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubStylesheet {
    pub path: String,
    pub css: String,
}

/// Raw XHTML spine document text.
///
/// Paragraph/class semantics are derived later by a pure engine. Keeping the raw document
/// lets that engine recover stylesheets that Pandoc's AST cannot represent, such as
/// paragraph-level CSS italics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubContentDocument {
    pub path: String,
    pub xhtml: String,
}

/// Owned EPUB package facts. Nested by concern; no library or Pandoc types.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EpubPackage {
    pub version: Option<String>,
    pub metadata: EpubMetadataFacts,
    pub spine: Vec<EpubSpineItem>,
    pub toc: Vec<EpubTocEntry>,
    pub cover: Option<EpubCover>,
    pub encryption: Vec<EpubEncryptionEntry>,
    pub stylesheets: Vec<EpubStylesheet>,
    pub content_documents: Vec<EpubContentDocument>,
    /// Manifest path declared as the EPUB navigation document, when present.
    pub nav_path: Option<String>,
}

/// Narrow source-reader boundary for M8.2 and tests.
pub trait EpubPackageReader: Send + Sync {
    fn read(&self, path: &Path) -> Result<EpubPackage>;
}

/// Concrete ZIP-backed EPUB package reader.
pub struct ZipEpubPackageReader;

impl EpubPackageReader for ZipEpubPackageReader {
    fn read(&self, path: &Path) -> Result<EpubPackage> {
        read_epub_package(path)
    }
}

/// Read the package facts from an EPUB file.
pub fn read_epub_package(path: &Path) -> Result<EpubPackage> {
    let file = File::open(path).with_context(|| format!("Open EPUB: {}", path.display()))?;
    let mut archive =
        ZipArchive::new(file).with_context(|| format!("Read EPUB ZIP: {}", path.display()))?;

    let container = read_required_entry(&mut archive, "META-INF/container.xml")?;
    let opf_path = parse_container(&container)?;
    let opf = read_required_entry(&mut archive, &opf_path)?;
    let parsed = parse_package_document(&opf, &opf_path)?;

    let spine = resolve_spine(&parsed)?;
    let toc = read_toc(&mut archive, &parsed)?;
    let cover = read_cover(&mut archive, &parsed)?;
    let encryption = read_encryption(&mut archive)?;
    let stylesheets = read_stylesheets(&mut archive, &parsed)?;
    let content_documents = read_content_documents(&mut archive, &spine)?;
    let nav_path = parsed
        .manifest
        .values()
        .find(|item| item.properties.iter().any(|property| property == "nav"))
        .map(|item| item.path.clone());

    Ok(EpubPackage {
        version: parsed.version,
        metadata: parsed.metadata,
        spine,
        toc,
        cover,
        encryption,
        stylesheets,
        content_documents,
        nav_path,
    })
}

#[derive(Debug, Clone)]
struct ManifestItem {
    id: String,
    path: String,
    media_type: Option<String>,
    properties: Vec<String>,
}

#[derive(Debug, Clone)]
struct SpineRef {
    idref: String,
    linear: bool,
    properties: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedPackage {
    version: Option<String>,
    metadata: EpubMetadataFacts,
    manifest: BTreeMap<String, ManifestItem>,
    spine_refs: Vec<SpineRef>,
    spine_toc: Option<String>,
    guide_cover: Option<String>,
}

fn parse_container(xml: &[u8]) -> Result<String> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(event) | Event::Empty(event) if local_name(&event) == "rootfile" => {
                let full_path = attribute(&event, "full-path", &reader)
                    .context("container rootfile is missing full-path")?;
                return canonical_archive_path("", &full_path)
                    .map(|(path, _)| path)
                    .context("Unsafe EPUB rootfile path");
            }
            Event::Eof => bail!("EPUB container has no rootfile"),
            _ => {}
        }
        buffer.clear();
    }
}

fn parse_package_document(xml: &[u8], opf_path: &str) -> Result<ParsedPackage> {
    let opf_dir = parent_path(opf_path);
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();

    let mut version = None;
    let mut metadata = EpubMetadataFacts::default();
    let mut manifest = BTreeMap::new();
    let mut spine_refs = Vec::new();
    let mut spine_toc = None;
    let mut guide_cover = None;

    let mut in_metadata = false;
    let mut in_manifest = false;
    let mut in_spine = false;
    let mut active_text: Option<ActiveText> = None;
    let mut active_meta: Option<ActiveMeta> = None;
    let mut active_meta_index: Option<usize> = None;

    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(event) => {
                let name = local_name(&event);
                match name.as_str() {
                    "package" => {
                        version = attribute(&event, "version", &reader);
                    }
                    "metadata" => in_metadata = true,
                    "manifest" => in_manifest = true,
                    "spine" => {
                        in_spine = true;
                        spine_toc = attribute(&event, "toc", &reader);
                    }
                    "item" if in_manifest => {
                        let item = manifest_item_from(&event, &reader, &opf_dir)?;
                        manifest.insert(item.id.clone(), item);
                    }
                    "itemref" if in_spine => {
                        spine_refs.push(spine_ref_from(&event, &reader));
                    }
                    "reference" => {
                        if attribute(&event, "type", &reader).as_deref() == Some("cover") {
                            guide_cover = attribute(&event, "href", &reader).and_then(|href| {
                                canonical_archive_path(&opf_dir, &href)
                                    .ok()
                                    .map(|(path, _)| path)
                            });
                        }
                    }
                    "title" | "creator" | "language" | "identifier" | "rights" if in_metadata => {
                        active_text = Some(ActiveText {
                            field: name,
                            value: String::new(),
                            scheme: attribute(&event, "scheme", &reader),
                        });
                    }
                    "meta" if in_metadata => {
                        metadata.meta.push(meta_from(&event, &reader));
                        active_meta_index = Some(metadata.meta.len() - 1);
                        active_meta = Some(ActiveMeta {
                            value: String::new(),
                        });
                    }
                    _ => {}
                }
            }
            Event::Empty(event) => {
                let name = local_name(&event);
                match name.as_str() {
                    "item" if in_manifest => {
                        let item = manifest_item_from(&event, &reader, &opf_dir)?;
                        manifest.insert(item.id.clone(), item);
                    }
                    "itemref" if in_spine => {
                        spine_refs.push(spine_ref_from(&event, &reader));
                    }
                    "reference" => {
                        if attribute(&event, "type", &reader).as_deref() == Some("cover") {
                            guide_cover = attribute(&event, "href", &reader).and_then(|href| {
                                canonical_archive_path(&opf_dir, &href)
                                    .ok()
                                    .map(|(path, _)| path)
                            });
                        }
                    }
                    "meta" if in_metadata => {
                        metadata.meta.push(meta_from(&event, &reader));
                    }
                    _ => {}
                }
            }
            Event::Text(event) => {
                let text = text_value(&event);
                if let Some(active) = active_text.as_mut() {
                    active.value.push_str(&text);
                }
                if let Some(active) = active_meta.as_mut() {
                    active.value.push_str(&text);
                }
            }
            Event::GeneralRef(event) => {
                if let Some(value) = general_ref_value(&event) {
                    if let Some(active) = active_text.as_mut() {
                        active.value.push_str(&value);
                    }
                    if let Some(active) = active_meta.as_mut() {
                        active.value.push_str(&value);
                    }
                }
            }
            Event::End(event) => {
                let name = local_name_from_end(&event);
                match name.as_str() {
                    "metadata" => in_metadata = false,
                    "manifest" => in_manifest = false,
                    "spine" => in_spine = false,
                    "title" | "creator" | "language" | "identifier" | "rights"
                        if active_text
                            .as_ref()
                            .is_some_and(|active| active.field == name) =>
                    {
                        let active = active_text.take().expect("checked active text");
                        let value = active.value.trim().to_string();
                        if !value.is_empty() {
                            match name.as_str() {
                                "title" => metadata.titles.push(value),
                                "creator" => metadata.creators.push(value),
                                "language" => metadata.languages.push(value),
                                "identifier" => metadata.identifiers.push(EpubIdentifierFacts {
                                    scheme: active.scheme,
                                    value,
                                }),
                                "rights" => metadata.rights.push(value),
                                _ => {}
                            }
                        }
                    }
                    "meta" => {
                        if let (Some(index), Some(active)) =
                            (active_meta_index.take(), active_meta.take())
                        {
                            let value = active.value.trim().to_string();
                            if !value.is_empty() {
                                metadata.meta[index].value = Some(value);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }

    Ok(ParsedPackage {
        version,
        metadata,
        manifest,
        spine_refs,
        spine_toc,
        guide_cover,
    })
}

struct ActiveText {
    field: String,
    value: String,
    scheme: Option<String>,
}

struct ActiveMeta {
    value: String,
}

fn manifest_item_from(
    event: &BytesStart<'_>,
    reader: &Reader<&[u8]>,
    opf_dir: &str,
) -> Result<ManifestItem> {
    let id = attribute(event, "id", reader).unwrap_or_default();
    let href = attribute(event, "href", reader).unwrap_or_default();
    let (path, _) = canonical_archive_path(opf_dir, &href)
        .with_context(|| format!("Unsafe manifest href: {href}"))?;
    Ok(ManifestItem {
        id,
        path,
        media_type: attribute(event, "media-type", reader),
        properties: attribute(event, "properties", reader)
            .map(|value| split_tokens(&value))
            .unwrap_or_default(),
    })
}

fn spine_ref_from(event: &BytesStart<'_>, reader: &Reader<&[u8]>) -> SpineRef {
    SpineRef {
        idref: attribute(event, "idref", reader).unwrap_or_default(),
        linear: attribute(event, "linear", reader)
            .map(|value| !value.eq_ignore_ascii_case("no"))
            .unwrap_or(true),
        properties: attribute(event, "properties", reader)
            .map(|value| split_tokens(&value))
            .unwrap_or_default(),
    }
}

fn meta_from(event: &BytesStart<'_>, reader: &Reader<&[u8]>) -> EpubMetaFacts {
    EpubMetaFacts {
        id: attribute(event, "id", reader),
        property: attribute(event, "property", reader),
        name: attribute(event, "name", reader),
        content: attribute(event, "content", reader),
        value: None,
        refines: attribute(event, "refines", reader),
    }
}

fn resolve_spine(parsed: &ParsedPackage) -> Result<Vec<EpubSpineItem>> {
    parsed
        .spine_refs
        .iter()
        .map(|reference| {
            let item = parsed.manifest.get(&reference.idref).with_context(|| {
                format!(
                    "Spine references missing manifest item: {}",
                    reference.idref
                )
            })?;
            Ok(EpubSpineItem {
                idref: reference.idref.clone(),
                path: item.path.clone(),
                media_type: item.media_type.clone(),
                linear: reference.linear,
                properties: reference.properties.clone(),
            })
        })
        .collect()
}

fn read_toc(archive: &mut ZipArchive<File>, parsed: &ParsedPackage) -> Result<Vec<EpubTocEntry>> {
    let nav_item = parsed
        .manifest
        .values()
        .find(|item| item.properties.iter().any(|property| property == "nav"));
    if let Some(item) = nav_item {
        let bytes = read_required_entry(archive, &item.path)?;
        let entries = parse_nav(&bytes, &item.path)?;
        if !entries.is_empty() {
            return Ok(entries);
        }
    }

    let ncx_item = parsed
        .spine_toc
        .as_ref()
        .and_then(|id| parsed.manifest.get(id))
        .or_else(|| {
            parsed
                .manifest
                .values()
                .find(|item| item.media_type.as_deref() == Some("application/x-dtbncx+xml"))
        });
    if let Some(item) = ncx_item {
        let bytes = read_required_entry(archive, &item.path)?;
        return parse_ncx(&bytes, &item.path);
    }

    Ok(Vec::new())
}

fn parse_nav(xml: &[u8], nav_path: &str) -> Result<Vec<EpubTocEntry>> {
    let base = parent_path(nav_path);
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut in_toc = false;
    let mut list_depth = 0usize;
    let mut link: Option<(String, String)> = None;
    let mut entries = Vec::new();

    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(event) => match local_name(&event).as_str() {
                "nav" => {
                    let epub_type = attribute(&event, "epub:type", &reader)
                        .or_else(|| attribute(&event, "type", &reader));
                    let role = attribute(&event, "role", &reader);
                    in_toc =
                        epub_type.as_deref() == Some("toc") || role.as_deref() == Some("doc-toc");
                }
                "ol" if in_toc => list_depth += 1,
                "a" if in_toc => {
                    let href = attribute(&event, "href", &reader).unwrap_or_default();
                    link = Some((href, String::new()));
                }
                _ => {}
            },
            Event::Empty(event) if local_name(&event) == "a" && in_toc => {
                let href = attribute(&event, "href", &reader).unwrap_or_default();
                push_toc_entry(
                    &mut entries,
                    &base,
                    href,
                    String::new(),
                    list_depth,
                    EpubTocSource::Nav,
                );
            }
            Event::Text(event) => {
                if let Some((_, title)) = link.as_mut() {
                    title.push_str(&text_value(&event));
                }
            }
            Event::GeneralRef(event) => {
                if let (Some((_, title)), Some(value)) = (link.as_mut(), general_ref_value(&event))
                {
                    title.push_str(&value);
                }
            }
            Event::End(event) => match local_name_from_end(&event).as_str() {
                "a" => {
                    if let Some((href, title)) = link.take() {
                        push_toc_entry(
                            &mut entries,
                            &base,
                            href,
                            title.trim().to_string(),
                            list_depth,
                            EpubTocSource::Nav,
                        );
                    }
                }
                "ol" if in_toc => list_depth = list_depth.saturating_sub(1),
                "nav" => in_toc = false,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }

    Ok(entries)
}

fn parse_ncx(xml: &[u8], ncx_path: &str) -> Result<Vec<EpubTocEntry>> {
    let base = parent_path(ncx_path);
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut stack: Vec<NcxPoint> = Vec::new();
    let mut roots = Vec::new();
    let mut in_nav_label = false;

    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(event) => match local_name(&event).as_str() {
                "navpoint" => stack.push(NcxPoint::default()),
                "navlabel" => in_nav_label = true,
                "content" => {
                    if let (Some(point), Some(src)) =
                        (stack.last_mut(), attribute(&event, "src", &reader))
                    {
                        point.src = Some(src);
                    }
                }
                _ => {}
            },
            Event::Empty(event) => {
                if local_name(&event) == "content"
                    && let (Some(point), Some(src)) =
                        (stack.last_mut(), attribute(&event, "src", &reader))
                {
                    point.src = Some(src);
                }
            }
            Event::Text(event) => {
                if in_nav_label && let Some(point) = stack.last_mut() {
                    point.title.push_str(&text_value(&event));
                }
            }
            Event::GeneralRef(event) => {
                if in_nav_label
                    && let (Some(point), Some(value)) =
                        (stack.last_mut(), general_ref_value(&event))
                {
                    point.title.push_str(&value);
                }
            }
            Event::End(event) => match local_name_from_end(&event).as_str() {
                "navlabel" => in_nav_label = false,
                "navpoint" => {
                    if let Some(point) = stack.pop() {
                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(point);
                        } else {
                            roots.push(point);
                        }
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }

    let mut entries = Vec::new();
    for point in roots {
        flatten_ncx(point, &base, 1, &mut entries);
    }
    Ok(entries)
}

#[derive(Debug, Default)]
struct NcxPoint {
    title: String,
    src: Option<String>,
    children: Vec<NcxPoint>,
}

fn flatten_ncx(point: NcxPoint, base: &str, level: usize, entries: &mut Vec<EpubTocEntry>) {
    if let Some(src) = point.src {
        push_toc_entry(
            entries,
            base,
            src,
            point.title.trim().to_string(),
            level,
            EpubTocSource::Ncx,
        );
    }
    for child in point.children {
        flatten_ncx(child, base, level + 1, entries);
    }
}

fn push_toc_entry(
    entries: &mut Vec<EpubTocEntry>,
    base: &str,
    href: String,
    title: String,
    level: usize,
    source: EpubTocSource,
) {
    if href.is_empty() {
        return;
    }
    if let Ok((path, fragment)) = canonical_archive_path(base, &href) {
        entries.push(EpubTocEntry {
            title,
            path,
            fragment,
            level: level.max(1),
            source,
        });
    }
}

fn read_cover(archive: &mut ZipArchive<File>, parsed: &ParsedPackage) -> Result<Option<EpubCover>> {
    let mut cover_item = parsed.manifest.values().find(|item| {
        item.properties
            .iter()
            .any(|property| property == "cover-image")
    });

    if cover_item.is_none() {
        let cover_id = parsed
            .metadata
            .meta
            .iter()
            .find(|meta| meta.name.as_deref() == Some("cover"))
            .and_then(|meta| meta.content.as_deref());
        if let Some(id) = cover_id {
            cover_item = parsed.manifest.get(id);
        }
    }

    let (path, media_type) = if let Some(item) = cover_item {
        (item.path.clone(), item.media_type.clone())
    } else if let Some(path) = &parsed.guide_cover {
        (path.clone(), None)
    } else {
        return Ok(None);
    };

    let bytes = read_optional_entry(archive, &path)?;
    Ok(bytes.map(|bytes| EpubCover {
        path,
        media_type,
        bytes,
    }))
}

fn read_stylesheets(
    archive: &mut ZipArchive<File>,
    parsed: &ParsedPackage,
) -> Result<Vec<EpubStylesheet>> {
    let mut stylesheets = Vec::new();
    for item in parsed.manifest.values() {
        let is_css = item.media_type.as_deref() == Some("text/css")
            || item.path.to_ascii_lowercase().ends_with(".css");
        if !is_css {
            continue;
        }
        if let Some(bytes) = read_optional_entry(archive, &item.path)? {
            stylesheets.push(EpubStylesheet {
                path: item.path.clone(),
                css: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
    }
    Ok(stylesheets)
}

fn read_content_documents(
    archive: &mut ZipArchive<File>,
    spine: &[EpubSpineItem],
) -> Result<Vec<EpubContentDocument>> {
    let mut seen = std::collections::BTreeSet::new();
    let mut documents = Vec::new();
    for item in spine {
        let is_xhtml = item.media_type.as_deref() == Some("application/xhtml+xml")
            || item.path.to_ascii_lowercase().ends_with(".xhtml")
            || item.path.to_ascii_lowercase().ends_with(".html");
        if !is_xhtml || !seen.insert(item.path.clone()) {
            continue;
        }
        if let Some(bytes) = read_optional_entry(archive, &item.path)? {
            documents.push(EpubContentDocument {
                path: item.path.clone(),
                xhtml: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
    }
    Ok(documents)
}

fn read_encryption(archive: &mut ZipArchive<File>) -> Result<Vec<EpubEncryptionEntry>> {
    let Some(bytes) = read_optional_entry(archive, "META-INF/encryption.xml")? else {
        return Ok(Vec::new());
    };
    let mut reader = Reader::from_reader(bytes.as_slice());
    reader.config_mut().trim_text(true);
    let mut buffer = Vec::new();
    let mut entries = Vec::new();
    let mut algorithm = None;
    let mut path = None;

    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(event) | Event::Empty(event) => match local_name(&event).as_str() {
                "encryptionmethod" => algorithm = attribute(&event, "Algorithm", &reader),
                "cipherreference" => path = attribute(&event, "URI", &reader),
                _ => {}
            },
            Event::End(event) => {
                if local_name_from_end(&event) == "encrypteddata" {
                    if let Some(path) = path.take()
                        && let Ok((path, _)) = canonical_archive_path("", &path)
                    {
                        entries.push(EpubEncryptionEntry {
                            algorithm: algorithm.clone(),
                            path,
                        });
                    }
                    algorithm = None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }

    Ok(entries)
}

fn read_required_entry(archive: &mut ZipArchive<File>, path: &str) -> Result<Vec<u8>> {
    read_optional_entry(archive, path)?
        .with_context(|| format!("EPUB is missing required entry: {path}"))
}

fn read_optional_entry(archive: &mut ZipArchive<File>, path: &str) -> Result<Option<Vec<u8>>> {
    let mut entry = match archive.by_name(path) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => {
            return Err(anyhow::Error::new(error))
                .with_context(|| format!("Open EPUB entry: {path}"));
        }
    };
    let mut bytes = Vec::new();
    entry
        .read_to_end(&mut bytes)
        .with_context(|| format!("Read EPUB entry: {path}"))?;
    Ok(Some(bytes))
}

fn general_ref_value(event: &BytesRef<'_>) -> Option<String> {
    if let Ok(Some(character)) = event.resolve_char_ref() {
        return Some(character.to_string());
    }
    let name = event.decode().ok()?;
    let value = match name.as_ref() {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        _ => return None,
    };
    Some(value.to_string())
}

fn text_value(event: &BytesText<'_>) -> String {
    let decoded = event.decode().unwrap_or_default().into_owned();
    quick_xml::escape::unescape(&decoded)
        .map(|value| value.into_owned())
        .unwrap_or(decoded)
}

fn local_name(event: &BytesStart<'_>) -> String {
    String::from_utf8_lossy(event.local_name().as_ref()).to_ascii_lowercase()
}

fn local_name_from_end(event: &quick_xml::events::BytesEnd<'_>) -> String {
    String::from_utf8_lossy(event.local_name().as_ref()).to_ascii_lowercase()
}

fn attribute(event: &BytesStart<'_>, name: &str, reader: &Reader<&[u8]>) -> Option<String> {
    event
        .attributes()
        .flatten()
        .find(|attribute| {
            let key = attribute.key.as_ref();
            let local = attribute.key.local_name();
            key == name.as_bytes()
                || local.as_ref() == name.rsplit(':').next().unwrap_or(name).as_bytes()
        })
        .and_then(|attribute| {
            attribute
                .decode_and_unescape_value(reader.decoder())
                .ok()
                .map(|value| value.into_owned())
        })
}

fn split_tokens(value: &str) -> Vec<String> {
    value.split_ascii_whitespace().map(str::to_string).collect()
}

fn parent_path(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(parent, _)| parent.to_string())
        .unwrap_or_default()
}

fn canonical_archive_path(base: &str, href: &str) -> Result<(String, Option<String>)> {
    ensure!(
        !href.contains('\\'),
        "Archive href uses a backslash: {href}"
    );
    let (raw_path, fragment) = match href.split_once('#') {
        Some((path, fragment)) => (path, Some(urlencoding::decode(fragment)?.into_owned())),
        None => (href, None),
    };
    let raw_path = raw_path.split_once('?').map_or(raw_path, |(path, _)| path);
    let decoded = urlencoding::decode(raw_path)?.into_owned();
    ensure!(
        !decoded.starts_with('/'),
        "Archive href is absolute: {href}"
    );
    ensure!(
        !decoded.contains(':'),
        "Archive href has a scheme or drive: {href}"
    );

    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                ensure!(
                    !parts.is_empty(),
                    "Archive href escapes the EPUB root: {href}"
                );
                parts.pop();
            }
            value => parts.push(value),
        }
    }
    ensure!(
        !parts.is_empty(),
        "Archive href resolves to an empty path: {href}"
    );
    Ok((parts.join("/"), fragment))
}

#[cfg(test)]
#[path = "epub_package_tests.rs"]
mod tests;
