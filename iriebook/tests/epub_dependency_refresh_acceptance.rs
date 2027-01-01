//! Independent acceptance for the quick-xml 0.43 / zip 9.10 EPUB paths after
//! the Rust dependency refresh: package parsing with entity-bearing XML and
//! Pandoc EPUB write/rewrite/import round-trips.

use iriebook::resource_access::epub_package::{EpubTocSource, read_epub_package};
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::pandoc_epub::PandocEpubConverter;
use iriebook::resource_access::traits::{EpubConversionAccess, PandocAccess};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use zip::write::FileOptions;

fn build_epub(root: &Path, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    let path = root.join(name);
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    let stored = FileOptions::<()>::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    let deflated =
        FileOptions::<()>::default().compression_method(zip::CompressionMethod::Deflated);
    for (entry_name, bytes) in entries {
        zip.start_file(*entry_name, deflated).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn read_epub_entries(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut entries = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        entries.insert(name, bytes);
    }
    entries
}

fn synthetic_epub(root: &Path) -> PathBuf {
    let entries: Vec<(&str, &[u8])> = vec![
        (
            "META-INF/container.xml",
            br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="EPUB/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
        ),
        (
            "EPUB/content.opf",
            br##"<?xml version="1.0" encoding="UTF-8"?>
<package version="3.0" xmlns="http://www.idpf.org/2007/opf" xmlns:opf="http://www.idpf.org/2007/opf" unique-identifier="book-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Synthetic &amp; Algebra &#x2014; Volume</dc:title>
    <dc:creator>A. &lt;Fixture&gt; Author</dc:creator>
    <dc:language>en-US</dc:language>
    <dc:identifier id="book-id" opf:scheme="ISBN">978-0-00-000000-1</dc:identifier>
    <dc:rights>All rights &amp; reserves</dc:rights>
    <meta property="belongs-to-collection" id="series">Series &amp; Saga</meta>
    <meta refines="#series" property="group-position">2</meta>
    <meta name="cover" content="cover-image"/>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="chapter" href="text/chapter.xhtml" media-type="application/xhtml+xml" properties="svg"/>
    <item id="style" href="styles/book.css" media-type="text/css"/>
    <item id="cover-image" href="images/cover.png" media-type="image/png" properties="cover-image"/>
  </manifest>
  <spine toc="nav"><itemref idref="chapter" linear="yes" properties="page-spread-left"/></spine>
</package>"##,
        ),
        (
            "EPUB/nav.xhtml",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
<nav epub:type="toc"><ol>
  <li><a href="text/chapter.xhtml#opening">Opening &amp; Overture</a>
    <ol><li><a href="text/chapter.xhtml#detail">Detail &#x2014; One</a></li></ol>
  </li>
</ol></nav>
</body></html>"#,
        ),
        (
            "EPUB/text/chapter.xhtml",
            br#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<body>
<p id="opening">Alpha &amp; Beta &#x2014; opening.</p>
<p id="detail">Second &lt;detail&gt; paragraph.</p>
</body></html>"#,
        ),
        ("EPUB/styles/book.css", b"p { font-style: italic; }\n"),
        ("EPUB/images/cover.png", b"synthetic-cover-bytes"),
    ];
    build_epub(root, "synthetic.epub", &entries)
}

#[test]
fn read_epub_package_decodes_entities_and_namespaced_facts() {
    let temp = TempDir::new().unwrap();
    let epub = synthetic_epub(temp.path());

    let package = read_epub_package(&epub).unwrap();

    assert_eq!(package.version.as_deref(), Some("3.0"));
    assert_eq!(
        package.metadata.titles,
        vec!["Synthetic & Algebra — Volume".to_string()]
    );
    assert_eq!(
        package.metadata.creators,
        vec!["A. <Fixture> Author".to_string()]
    );
    assert_eq!(package.metadata.languages, vec!["en-US".to_string()]);
    assert_eq!(
        package.metadata.rights,
        vec!["All rights & reserves".to_string()]
    );
    assert_eq!(package.metadata.identifiers.len(), 1);
    assert_eq!(
        package.metadata.identifiers[0].scheme.as_deref(),
        Some("ISBN")
    );
    assert_eq!(package.metadata.identifiers[0].value, "978-0-00-000000-1");
    assert!(package.metadata.meta.iter().any(|meta| {
        meta.property.as_deref() == Some("belongs-to-collection")
            && meta.value.as_deref() == Some("Series & Saga")
    }));
    assert!(package.metadata.meta.iter().any(|meta| {
        meta.property.as_deref() == Some("group-position") && meta.value.as_deref() == Some("2")
    }));

    assert_eq!(package.spine.len(), 1);
    assert_eq!(package.spine[0].path, "EPUB/text/chapter.xhtml");
    assert_eq!(package.spine[0].idref, "chapter");
    assert!(package.spine[0].linear);
    assert_eq!(
        package.spine[0].properties,
        vec!["page-spread-left".to_string()]
    );

    assert_eq!(package.toc.len(), 2);
    assert_eq!(package.toc[0].title, "Opening & Overture");
    assert_eq!(package.toc[0].path, "EPUB/text/chapter.xhtml");
    assert_eq!(package.toc[0].fragment.as_deref(), Some("opening"));
    assert_eq!(package.toc[0].level, 1);
    assert_eq!(package.toc[0].source, EpubTocSource::Nav);
    assert_eq!(package.toc[1].title, "Detail — One");
    assert_eq!(package.toc[1].fragment.as_deref(), Some("detail"));
    assert_eq!(package.toc[1].level, 2);

    let cover = package.cover.expect("cover image");
    assert_eq!(cover.path, "EPUB/images/cover.png");
    assert_eq!(cover.media_type.as_deref(), Some("image/png"));
    assert_eq!(cover.bytes, b"synthetic-cover-bytes");

    assert_eq!(package.stylesheets.len(), 1);
    assert_eq!(package.stylesheets[0].path, "EPUB/styles/book.css");
    assert!(package.stylesheets[0].css.contains("font-style: italic"));
    assert_eq!(package.content_documents.len(), 1);
    assert_eq!(package.content_documents[0].path, "EPUB/text/chapter.xhtml");
    assert!(
        package.content_documents[0]
            .xhtml
            .contains("Alpha &amp; Beta")
    );
    assert_eq!(package.nav_path.as_deref(), Some("EPUB/nav.xhtml"));
}

#[test]
fn pandoc_epub_publication_rewrites_round_trip_through_zip9_and_package_reader() {
    let temp = TempDir::new().unwrap();
    let book = temp.path().join("book");
    fs::create_dir_all(&book).unwrap();
    let manuscript = book.join("book.md");
    fs::write(
        &manuscript,
        "# Chapter One\n\nAlpha & Beta — opening paragraph.\n\nSecond paragraph with *emphasis*.\n",
    )
    .unwrap();
    fs::write(
        book.join("metadata.yaml"),
        "---\ntitle: \"Synthetic & Volume\"\nauthor: \"Fixture Author\"\nlanguage: en-US\nbelongs-to-collection: \"Synthetic Saga\"\ngroup-position: 2\ntitle-page-style: ornate\n---\n",
    )
    .unwrap();
    let epub = temp.path().join("published.epub");

    PandocConverter
        .convert_to_epub(&manuscript, &manuscript, &epub, None, false)
        .expect("Pandoc EPUB publication should succeed");

    let entries = read_epub_entries(&epub);
    assert_eq!(
        entries.get("mimetype").map(Vec::as_slice),
        Some(b"application/epub+zip".as_slice())
    );
    let title_page = entries
        .iter()
        .find(|(name, _)| name.ends_with("title_page.xhtml"))
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .expect("published EPUB has a title page");
    assert!(
        title_page.contains("title-style-ornate"),
        "title page style rewrite missing:\n{title_page}"
    );
    assert!(
        title_page.contains("titlepage-has-series-stars")
            && title_page.contains("titlepage-series")
            && title_page.contains("Synthetic Saga"),
        "title page series rewrite missing:\n{title_page}"
    );
    assert!(
        title_page.contains("✦ ✦"),
        "series position should render two default stars:\n{title_page}"
    );

    let package = read_epub_package(&epub).expect("quick-xml package read");
    assert!(
        package
            .metadata
            .titles
            .iter()
            .any(|title| title.contains("Synthetic & Volume")),
        "titles: {:?}",
        package.metadata.titles
    );
    assert!(
        package
            .metadata
            .creators
            .iter()
            .any(|creator| creator == "Fixture Author"),
        "creators: {:?}",
        package.metadata.creators
    );
    assert_eq!(package.metadata.languages, vec!["en-US".to_string()]);
    assert!(!package.spine.is_empty());
    let content: String = package
        .content_documents
        .iter()
        .map(|document| document.xhtml.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(content.contains("Alpha &amp; Beta") || content.contains("Alpha & Beta"));
    assert!(content.contains("Second paragraph"));
    assert!(
        package
            .toc
            .iter()
            .any(|entry| entry.title.contains("Chapter One")),
        "toc: {:?}",
        package.toc
    );

    let media = temp.path().join("media");
    let ast = PandocEpubConverter
        .extract_epub_ast(&epub, &media)
        .expect("published EPUB should import through Pandoc after zip rewrites");
    assert!(
        ast.contains("\"c\":\"Alpha\""),
        "AST missing first paragraph: {ast}"
    );
    assert!(
        ast.contains("\"c\":\"Second\"") && ast.contains("\"c\":\"paragraph\""),
        "AST missing second paragraph: {ast}"
    );
    assert!(
        ast.contains("\"t\":\"Emph\"") && ast.contains("\"c\":\"emphasis\""),
        "AST missing emphasis text: {ast}"
    );
}
