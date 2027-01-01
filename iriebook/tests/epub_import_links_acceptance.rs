//! Acceptance for EPUB import internal links through the real import and
//! publication path: synthetic source EPUB -> imported manuscript -> EPUB artifact.

use iriebook::engines::{
    analysis::word_analyzer::WordAnalyzer,
    text_processing::{
        markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
        whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
    },
    validation::validator::Validator,
};
use iriebook::managers::ebook_publication::{EbookPublicationManager, PublishArgs};
use iriebook::managers::epub_import::EpubImportManager;
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::PublicationOptions;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;
use zip::write::FileOptions;

fn build_source_epub(folder: &TempDir) -> PathBuf {
    const FIXTURE_PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x04, 0x00, 0x00, 0x00, 0xb5,
        0x1c, 0x0c, 0x02, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64,
        0xf8, 0x0f, 0x00, 0x01, 0x05, 0x01, 0x01, 0x27, 0x18, 0xe3, 0x66, 0x00, 0x00, 0x00, 0x00,
        0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    let path = folder.path().join("fixture-links.epub");
    let file = File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let stored = FileOptions::<()>::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();

    let deflated =
        FileOptions::<()>::default().compression_method(zip::CompressionMethod::Deflated);
    let entries: &[(&str, &str)] = &[
        (
            "META-INF/container.xml",
            r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="EPUB/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#,
        ),
        (
            "EPUB/content.opf",
            r#"<?xml version="1.0"?>
<package version="3.0" xmlns="http://www.idpf.org/2007/opf" unique-identifier="book-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Fixture Link Book</dc:title>
    <dc:creator>Fixture Author</dc:creator>
    <dc:language>en</dc:language>
    <dc:identifier id="book-id">urn:uuid:fixture-link-book</dc:identifier>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="css" href="styles.css" media-type="text/css"/>
    <item id="img" href="images/fixture.png" media-type="image/png"/>
    <item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="c2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="c1"/><itemref idref="c2"/></spine>
</package>"#,
        ),
        (
            "EPUB/styles.css",
            r#"
.fixture-italic { font-style: italic; }
.fixture-bold { font-weight: bold; }
.fixture-ref { color: blue; }
.fixture-css { color: green; }
.fixture-heading { color: red; }
.fixture-ext { color: gray; }
.fixture-body { margin: 0; }
.fixture-image { width: 29.297%; color: orange; }
"#,
        ),
        (
            "EPUB/nav.xhtml",
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body><nav epub:type="toc"><ol>
  <li><a href="text/ch1.xhtml">Chapter One</a></li>
  <li><a href="text/ch2.xhtml">Chapter Two</a></li>
</ol></nav></body></html>"#,
        ),
        (
            "EPUB/text/ch1.xhtml",
            r##"<html xmlns="http://www.w3.org/1999/xhtml">
<head><link rel="stylesheet" href="../styles.css" type="text/css"/></head>
<body>
<h1 id="start" class="fixture-heading">Chapter One</h1>
<p class="fixture-body">See <a id="ref-one" href="#note-one" class="fixture-ref">1</a>,
<a href="ch2.xhtml#note-two" class="fixture-ref">2</a>,
<a href="ch2.xhtml#second" class="fixture-ref">next <span id="nested-anchor" class="fixture-css">nested</span> heading</a>,
<a id="file-link" href="ch2.xhtml" class="fixture-ref">next file</a>,
<a href="#div-anchor" class="fixture-ref">div anchor</a>,
<a href="#bold-anchor" class="fixture-ref">bold anchor</a>,
<a href="#styled-anchor" class="fixture-ref">styled anchor</a>,
<a href="#quote-anchor" class="fixture-ref">quote anchor</a>, and
<a href="#emphasis-anchor" class="fixture-ref">emphasis anchor</a>.
<a href="ch2.xhtml#missing-target" class="fixture-ref">Dangling target text</a>.
<a href="https://example.com/reference" class="fixture-ext">external reference</a>.</p>
<p><a href="https://example.com/banner-target" class="fixture-ext"><img src="../images/fixture.png" class="fixture-image" alt="Fixture banner"/></a></p>
<p id="note-one">Note one</p>
<p><span id="styled-anchor" class="fixture-italic">Styled word</span> stays.</p>
<p><span id="bold-anchor" class="fixture-bold">Bold word</span> stays and <em id="emphasis-anchor">emphasis target</em>.</p>
<blockquote id="quote-anchor"><p>Quoted passage.</p></blockquote>
<div id="div-anchor"><p>Div content</p></div>
</body></html>"##,
        ),
        (
            "EPUB/text/ch2.xhtml",
            r##"<html xmlns="http://www.w3.org/1999/xhtml">
<head><link rel="stylesheet" href="../styles.css" type="text/css"/></head>
<body>
<h1 id="second" class="fixture-heading">Chapter Two</h1>
<p id="note-two">Note two and <a href="ch1.xhtml#ref-one" class="fixture-ref">back</a>
to <a href="ch1.xhtml#start" class="fixture-ref">start</a>,
<a href="ch1.xhtml#file-link" class="fixture-ref">file link id</a>,
<a href="ch1.xhtml#nested-anchor" class="fixture-ref">nested anchor</a> and
<a href="ch1.xhtml#styled-anchor" class="fixture-ref">styled</a>.</p>
</body></html>"##,
        ),
    ];

    for (entry_name, text) in entries {
        zip.start_file(*entry_name, deflated).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.start_file("EPUB/images/fixture.png", deflated).unwrap();
    zip.write_all(FIXTURE_PNG).unwrap();
    zip.finish().unwrap();
    path
}

fn fragment_links(markdown: &str) -> BTreeSet<String> {
    let mut links = BTreeSet::new();
    let mut rest = markdown;
    while let Some(start) = rest.find("](#") {
        let after = &rest[start + 3..];
        let Some(end) = after.find(')') else {
            break;
        };
        links.insert(after[..end].to_string());
        rest = &after[end + 1..];
    }
    links
}

fn has_anchor(markdown: &str, id: &str) -> bool {
    let marker = format!("{{#{id}");
    let mut rest = markdown;
    while let Some(start) = rest.find(&marker) {
        let after = &rest[start + marker.len()..];
        if after.starts_with('}') || after.starts_with(' ') {
            return true;
        }
        rest = after;
    }
    false
}

fn attribute_values(xml: &str, attribute: &str) -> Vec<String> {
    let mut values = Vec::new();
    let needle = format!("{attribute}=\"");
    let mut rest = xml;
    while let Some(start) = rest.find(&needle) {
        let after = &rest[start + needle.len()..];
        let Some(end) = after.find('"') else {
            break;
        };
        values.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    values
}

fn manager(workspace: PathBuf) -> EbookPublicationManager {
    EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        iriebook::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(workspace)),
    )
}

#[test]
fn imported_epub_links_resolve_in_manuscript_and_published_epub() {
    let temp = TempDir::new().unwrap();
    let library = temp.path().join("library");
    fs::create_dir_all(&library).unwrap();
    let source = build_source_epub(&temp);
    let source_bytes = fs::read(&source).unwrap();

    let imported = EpubImportManager::default()
        .import(&source, &library)
        .expect("fixture EPUB imports");
    assert_eq!(
        fs::read(&source).unwrap(),
        source_bytes,
        "source EPUB must stay untouched"
    );
    assert_eq!(imported.chapter_count, 2);
    let markdown = fs::read_to_string(&imported.book_path).unwrap();

    let expected_targets: BTreeSet<String> = [
        "ch1.xhtml_note-one",
        "ch1.xhtml_ref-one",
        "ch1.xhtml_file-link",
        "ch1.xhtml_nested-anchor",
        "ch2.xhtml_note-two",
        "ch2.xhtml_second",
        "ch2.xhtml",
        "ch1.xhtml_div-anchor",
        "ch1.xhtml_bold-anchor",
        "ch1.xhtml_styled-anchor",
        "ch1.xhtml_quote-anchor",
        "ch1.xhtml_emphasis-anchor",
        "ch1.xhtml_start",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    let links = fragment_links(&markdown);
    assert_eq!(links, expected_targets, "imported links:\n{markdown}");
    for target in &links {
        assert!(
            has_anchor(&markdown, target),
            "link #{target} has no matching anchor:\n{markdown}"
        );
    }
    assert!(markdown.contains("Styled word"));
    assert!(markdown.contains("*Styled word*") || markdown.contains("_Styled word_"));
    assert!(markdown.contains("Bold word"));
    assert!(markdown.contains("**Bold word**") || markdown.contains("__Bold word__"));
    assert!(markdown.contains("emphasis target"));
    assert!(markdown.contains("Fixture banner"));
    assert!(markdown.contains("https://example.com/banner-target"));
    assert!(markdown.contains("29.297%"));
    assert!(markdown.contains("Dangling target text"));
    assert!(!markdown.contains("missing-target"));
    assert!(markdown.contains("https://example.com/reference"));
    for class in [
        "fixture-italic",
        "fixture-bold",
        "fixture-ref",
        "fixture-css",
        "fixture-heading",
        "fixture-ext",
        "fixture-body",
        "fixture-image",
    ] {
        assert!(
            !markdown.contains(class),
            "{class} leaked into:\n{markdown}"
        );
    }
    for target in ["note-one", "note-two", "quote-anchor", "emphasis-anchor"] {
        assert!(
            !imported
                .warnings
                .iter()
                .any(|warning| warning.contains(target)),
            "block-level anchor warning for {target}: {:?}",
            imported.warnings
        );
    }
    assert!(
        imported.warnings.iter().any(|warning| {
            warning.contains("Internal link target")
                && warning.contains("#ch2.xhtml_missing-target")
                && warning.contains("plain text")
        }),
        "missing warning: {:?}",
        imported.warnings
    );

    let folder = imported.book_path.parent().unwrap().to_path_buf();
    let options = PublicationOptions {
        embed_cover: false,
        epub: true,
        pdf: false,
        azw3: false,
        ..Default::default()
    };
    let context = publication_context::for_book(&imported.book_path, options).unwrap();
    let published = manager(folder)
        .publish(PublishArgs {
            context,
            output_path: None,
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .expect("fixture publishes");
    let epub_path = published.epub_output_path.expect("expected EPUB artifact");

    let mut archive = zip::ZipArchive::new(File::open(&epub_path).unwrap()).unwrap();
    let mut documents = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        if !(entry.name().unwrap().ends_with(".xhtml") || entry.name().unwrap().ends_with(".html"))
        {
            continue;
        }
        let mut xml = String::new();
        entry.read_to_string(&mut xml).unwrap();
        documents.push((entry.name().unwrap().to_string(), xml));
    }
    assert!(!documents.is_empty(), "published EPUB has no XHTML");

    let mut published_links = BTreeSet::new();
    for (name, xml) in &documents {
        let ids: BTreeSet<String> = attribute_values(xml, "id").into_iter().collect();
        for href in attribute_values(xml, "href") {
            let target = if let Some(target) = href.strip_prefix('#') {
                assert!(
                    ids.contains(target),
                    "{name}: href #{target} has no matching id in the same document"
                );
                target.to_string()
            } else if !href.contains("://") && !href.starts_with("mailto:") && href.contains('#') {
                let (path, target) = href.split_once('#').unwrap();
                let base = name.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
                let resolved = if path.starts_with('/') {
                    path.trim_start_matches('/').to_string()
                } else if base.is_empty() {
                    path.to_string()
                } else {
                    format!("{base}/{path}")
                };
                let normalized = normalize_zip_path(&resolved);
                let Some((_, target_xml)) =
                    documents.iter().find(|(entry, _)| entry == &normalized)
                else {
                    panic!("{name}: href {href} points at missing document {normalized}");
                };
                let target_ids: BTreeSet<String> =
                    attribute_values(target_xml, "id").into_iter().collect();
                assert!(
                    target_ids.contains(target),
                    "{name}: href {href} has no matching id in {normalized}"
                );
                target.to_string()
            } else {
                continue;
            };
            if !name.ends_with("nav.xhtml") {
                published_links.insert(target);
            }
        }
        for class in [
            "fixture-italic",
            "fixture-bold",
            "fixture-ref",
            "fixture-css",
            "fixture-heading",
            "fixture-ext",
            "fixture-body",
            "fixture-image",
        ] {
            assert!(!xml.contains(class), "{name}: {class} leaked into EPUB");
        }
        assert!(
            !xml.contains("missing-target"),
            "{name}: unresolved target leaked into EPUB"
        );
    }

    assert_eq!(
        published_links, expected_targets,
        "published EPUB internal links differ"
    );
    for target in &expected_targets {
        assert!(
            documents
                .iter()
                .any(|(_, xml)| attribute_values(xml, "id").iter().any(|id| id == target)),
            "published EPUB is missing anchor #{target}"
        );
    }
    let all_xml = documents
        .iter()
        .map(|(_, xml)| xml.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_xml.contains("Dangling target text"));
    assert!(
        !documents
            .iter()
            .any(|(_, xml)| is_inside_anchor(xml, "Dangling target text")),
        "unresolved reference must become plain text"
    );
    assert!(all_xml.contains("Fixture banner"));
    assert!(all_xml.contains("https://example.com/banner-target"));
    assert!(
        all_xml.contains("href=\"https://example.com/banner-target\""),
        "linked image target was dropped"
    );
    assert!(all_xml.contains("https://example.com/reference"));
    assert!(
        all_xml.contains("href=\"https://example.com/reference\""),
        "external link was dropped"
    );
}

fn is_inside_anchor(xml: &str, phrase: &str) -> bool {
    let Some(index) = xml.find(phrase) else {
        return false;
    };
    let prefix = &xml[..index];
    let open = prefix.rfind("<a ");
    let close = prefix.rfind("</a>");
    open.is_some_and(|open| close.is_none_or(|close| open > close))
}

fn normalize_zip_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}
