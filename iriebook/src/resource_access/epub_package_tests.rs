use super::{EpubPackageReader, EpubTocSource, ZipEpubPackageReader, read_epub_package};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use tempfile::TempDir;
use zip::write::FileOptions;

fn build_epub(folder: &TempDir, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    let path = folder.path().join(name);
    let file = File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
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

fn epub3_entries() -> Vec<(&'static str, &'static [u8])> {
    vec![
        (
            "META-INF/container.xml",
            br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="EPUB/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#,
        ),
        (
            "EPUB/content.opf",
            br##"<?xml version="1.0"?>
<package version="3.0" xmlns="http://www.idpf.org/2007/opf" xmlns:opf="http://www.idpf.org/2007/opf" unique-identifier="book-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Fixture Book</dc:title>
    <dc:creator>Test Author</dc:creator>
    <dc:language>en-US</dc:language>
    <dc:identifier id="book-id" opf:scheme="ISBN">978-1-2345-6789-0</dc:identifier>
    <dc:rights>Copyright Test</dc:rights>
    <meta property="belongs-to-collection" id="series">Fixture Series</meta>
    <meta refines="#series" property="group-position">2</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="css" href="styles/style.css" media-type="text/css"/>
    <item id="cover" href="images/cover.png" media-type="image/png" properties="cover-image"/>
  </manifest>
  <spine toc="ncx"><itemref idref="c1" linear="yes"/></spine>
  <guide><reference type="cover" href="images/guide-cover.jpg"/></guide>
</package>"##,
        ),
        (
            "EPUB/nav.xhtml",
            br#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
<nav epub:type="toc"><ol>
  <li><a href="text/ch1.xhtml#start">Chapter &amp; One</a></li>
  <li><a href="text/ch2.xhtml">Chapter Two</a></li>
</ol></nav>
<nav epub:type="landmarks"><ol><li><a href="text/ch1.xhtml">Title Page</a></li></ol></nav>
</body></html>"#,
        ),
        ("EPUB/images/cover.png", b"cover-bytes"),
        ("EPUB/images/guide-cover.jpg", b"guide-bytes"),
        ("EPUB/styles/style.css", b".speech { font-style: italic; }"),
        ("EPUB/text/ch1.xhtml", b"<html><body><p class=\"speech\">one</p></body></html>"),
    ]
}

#[test]
fn reads_epub3_metadata_spine_nav_and_cover() {
    let temp = TempDir::new().unwrap();
    let path = build_epub(&temp, "book.epub", &epub3_entries());

    let package = read_epub_package(&path).unwrap();

    assert_eq!(package.version.as_deref(), Some("3.0"));
    assert_eq!(package.metadata.titles, vec!["Fixture Book"]);
    assert_eq!(package.metadata.creators, vec!["Test Author"]);
    assert_eq!(package.metadata.languages, vec!["en-US"]);
    assert_eq!(package.metadata.rights, vec!["Copyright Test"]);
    assert_eq!(package.metadata.identifiers.len(), 1);
    assert_eq!(
        package.metadata.identifiers[0].scheme.as_deref(),
        Some("ISBN")
    );
    assert_eq!(package.metadata.identifiers[0].value, "978-1-2345-6789-0");
    assert!(package.metadata.meta.iter().any(|meta| {
        meta.property.as_deref() == Some("belongs-to-collection")
            && meta.value.as_deref() == Some("Fixture Series")
    }));

    assert_eq!(package.spine.len(), 1);
    assert_eq!(package.spine[0].path, "EPUB/text/ch1.xhtml");
    assert!(package.spine[0].linear);

    assert_eq!(package.toc.len(), 2);
    assert_eq!(package.toc[0].title, "Chapter & One");
    assert_eq!(package.toc[0].path, "EPUB/text/ch1.xhtml");
    assert_eq!(package.toc[0].fragment.as_deref(), Some("start"));
    assert_eq!(package.toc[0].level, 1);
    assert_eq!(package.toc[0].source, EpubTocSource::Nav);
    assert_eq!(package.toc[1].path, "EPUB/text/ch2.xhtml");

    let cover = package.cover.expect("cover");
    assert_eq!(cover.path, "EPUB/images/cover.png");
    assert_eq!(cover.media_type.as_deref(), Some("image/png"));
    assert_eq!(cover.bytes, b"cover-bytes");

    assert!(package.encryption.is_empty());
    assert_eq!(package.stylesheets.len(), 1);
    assert_eq!(package.stylesheets[0].path, "EPUB/styles/style.css");
    assert!(package.stylesheets[0].css.contains("font-style: italic"));
    assert_eq!(package.content_documents.len(), 1);
    assert_eq!(package.content_documents[0].path, "EPUB/text/ch1.xhtml");
    assert!(
        package.content_documents[0]
            .xhtml
            .contains("class=\"speech\"")
    );
    assert_eq!(package.nav_path.as_deref(), Some("EPUB/nav.xhtml"));
}

#[test]
fn reader_trait_returns_the_same_package() {
    let temp = TempDir::new().unwrap();
    let path = build_epub(&temp, "book.epub", &epub3_entries());
    let reader = ZipEpubPackageReader;

    let package = reader.read(&path).unwrap();
    assert_eq!(package.metadata.titles, vec!["Fixture Book"]);
}

#[test]
fn reads_epub2_ncx_and_meta_cover() {
    let temp = TempDir::new().unwrap();
    let entries: Vec<(&str, &[u8])> = vec![
        (
            "META-INF/container.xml",
            br#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
        ),
        (
            "OEBPS/content.opf",
            br#"<package version="2.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:title>Old Book</dc:title>
    <dc:creator>Old Author</dc:creator>
    <dc:language>ro-RO</dc:language>
    <meta name="cover" content="cover-img"/>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="ch1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover-img" href="images/cover.jpg" media-type="image/jpeg"/>
  </manifest>
  <spine toc="ncx"><itemref idref="ch1"/><itemref idref="ch2"/></spine>
</package>"#,
        ),
        (
            "OEBPS/toc.ncx",
            br#"<ncx><navMap>
  <navPoint id="p1"><navLabel><text>Part One</text></navLabel><content src="text/ch1.xhtml"/>
    <navPoint id="p2"><navLabel><text>Chapter One</text></navLabel><content src="text/ch1.xhtml"/></navPoint>
  </navPoint>
  <navPoint id="p3"><navLabel><text>Part Two</text></navLabel><content src="text/ch2.xhtml"/></navPoint>
</navMap></ncx>"#,
        ),
        ("OEBPS/images/cover.jpg", b"epub2-cover"),
    ];

    let path = build_epub(&temp, "old.epub", &entries);
    let package = read_epub_package(&path).unwrap();

    assert_eq!(package.metadata.titles, vec!["Old Book"]);
    assert_eq!(package.metadata.languages, vec!["ro-RO"]);
    assert_eq!(package.spine.len(), 2);
    assert_eq!(package.spine[1].path, "OEBPS/text/ch2.xhtml");
    assert_eq!(package.toc.len(), 3);
    assert_eq!(package.toc[0].title, "Part One");
    assert_eq!(package.toc[0].level, 1);
    assert_eq!(package.toc[1].title, "Chapter One");
    assert_eq!(package.toc[1].level, 2);
    assert_eq!(package.toc[2].title, "Part Two");
    assert_eq!(package.toc[0].source, EpubTocSource::Ncx);
    assert_eq!(
        package.cover.as_ref().map(|cover| cover.path.as_str()),
        Some("OEBPS/images/cover.jpg")
    );
}

#[test]
fn reads_encryption_entries_without_applying_policy() {
    let temp = TempDir::new().unwrap();
    let mut entries = epub3_entries();
    entries.push((
        "META-INF/encryption.xml",
        br#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#">
  <enc:EncryptedData>
    <enc:EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/>
    <enc:CipherData><enc:CipherReference URI="EPUB/text/ch1.xhtml"/></enc:CipherData>
  </enc:EncryptedData>
</encryption>"#,
    ));
    let path = build_epub(&temp, "encrypted.epub", &entries);

    let package = read_epub_package(&path).unwrap();
    assert_eq!(package.encryption.len(), 1);
    assert_eq!(package.encryption[0].path, "EPUB/text/ch1.xhtml");
    assert_eq!(
        package.encryption[0].algorithm.as_deref(),
        Some("http://www.idpf.org/2008/embedding")
    );
}

#[test]
fn missing_container_is_an_error() {
    let temp = TempDir::new().unwrap();
    let path = build_epub(&temp, "broken.epub", &[]);

    let error = read_epub_package(&path).unwrap_err().to_string();
    assert!(error.contains("META-INF/container.xml"), "{error}");
}

#[test]
fn manifest_path_traversal_is_rejected() {
    let temp = TempDir::new().unwrap();
    let entries: Vec<(&str, &[u8])> = vec![
        (
            "META-INF/container.xml",
            br#"<container><rootfiles><rootfile full-path="EPUB/content.opf"/></rootfiles></container>"#,
        ),
        (
            "EPUB/content.opf",
            br#"<package version="3.0"><metadata/><manifest><item id="bad" href="../../outside.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="bad"/></spine></package>"#,
        ),
    ];
    let path = build_epub(&temp, "traversal.epub", &entries);

    let error = read_epub_package(&path).unwrap_err().to_string();
    assert!(error.contains("Unsafe manifest href") || error.contains("escapes"));
}

#[test]
fn malformed_xml_is_an_error() {
    let temp = TempDir::new().unwrap();
    let entries: Vec<(&str, &[u8])> = vec![("META-INF/container.xml", b"<container><rootfiles>")];
    let path = build_epub(&temp, "malformed.epub", &entries);

    assert!(read_epub_package(&path).is_err());
}

#[test]
fn no_cover_is_not_an_error() {
    let temp = TempDir::new().unwrap();
    let entries: Vec<(&str, &[u8])> = vec![
        (
            "META-INF/container.xml",
            br#"<container><rootfiles><rootfile full-path="EPUB/content.opf"/></rootfiles></container>"#,
        ),
        (
            "EPUB/content.opf",
            br#"<package version="3.0"><metadata><title>No Cover</title></metadata><manifest/><spine/></package>"#,
        ),
    ];
    let path = build_epub(&temp, "no-cover.epub", &entries);

    let package = read_epub_package(&path).unwrap();
    assert!(package.cover.is_none());
    assert_eq!(package.metadata.titles, vec!["No Cover"]);
}

#[test]
fn canonical_path_decodes_hrefs_and_rejects_schemes() {
    let temp = TempDir::new().unwrap();
    let entries: Vec<(&str, &[u8])> = vec![
        (
            "META-INF/container.xml",
            br#"<container><rootfiles><rootfile full-path="EPUB/content.opf"/></rootfiles></container>"#,
        ),
        (
            "EPUB/content.opf",
            br#"<package version="3.0"><metadata/><manifest><item id="c" href="text/ch%201.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#,
        ),
    ];
    let path = build_epub(&temp, "encoded.epub", &entries);
    let package = read_epub_package(&path).unwrap();
    assert_eq!(package.spine[0].path, "EPUB/text/ch 1.xhtml");

    let entries: Vec<(&str, &[u8])> = vec![
        (
            "META-INF/container.xml",
            br#"<container><rootfiles><rootfile full-path="EPUB/content.opf"/></rootfiles></container>"#,
        ),
        (
            "EPUB/content.opf",
            br#"<package version="3.0"><metadata/><manifest><item id="c" href="https://example.com/ch.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/></spine></package>"#,
        ),
    ];
    let path = build_epub(&temp, "remote.epub", &entries);
    assert!(read_epub_package(&path).is_err());
}
