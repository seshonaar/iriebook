//! Imported EPUB internal anchors and links must survive into the manuscript.

use iriebook::managers::epub_import::EpubImportManager;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use tempfile::TempDir;
use zip::write::FileOptions;

fn build_epub(folder: &TempDir, name: &str) -> PathBuf {
    let path = folder.path().join(name);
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
    <dc:title>Link Fixture</dc:title>
    <dc:creator>Fixture Author</dc:creator>
    <dc:language>en</dc:language>
    <dc:identifier id="book-id">urn:uuid:fixture</dc:identifier>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="c2" href="text/ch2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="c1"/><itemref idref="c2"/></spine>
</package>"#,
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
            r##"<html xmlns="http://www.w3.org/1999/xhtml"><body>
<h1 id="start">Chapter One</h1>
<p class="body-class">See <a id="ref-one" href="#note-one" class="class_ref">1</a>,
<a href="ch2.xhtml#note-two" class="class_ref">2</a>,
<a href="ch2.xhtml#second" class="class_ref">next chapter heading</a>, and
<a id="file-link" href="ch2.xhtml" class="class_ref">next</a>.</p>
<p><span id="note-one">Note one</span></p>
<p><span class="class_css" id="styled-anchor">Styled word</span> stays.</p>
</body></html>"##,
        ),
        (
            "EPUB/text/ch2.xhtml",
            r##"<html xmlns="http://www.w3.org/1999/xhtml"><body>
<h1 id="second">Chapter Two</h1>
<p><span id="note-two">Note two</span> and <a href="ch1.xhtml#ref-one">back</a> to <a href="ch1.xhtml#start">start</a>.</p>
</body></html>"##,
        ),
    ];
    for (entry_name, text) in entries {
        zip.start_file(*entry_name, deflated).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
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

#[test]
fn imported_epub_internal_links_keep_matching_anchors() {
    let temp = TempDir::new().unwrap();
    let library = temp.path().join("library");
    fs::create_dir_all(&library).unwrap();
    let source = build_epub(&temp, "fixture.epub");

    let imported = EpubImportManager::default()
        .import(&source, &library)
        .expect("fixture EPUB imports");
    let markdown = fs::read_to_string(&imported.book_path).unwrap();
    let links = fragment_links(&markdown);

    assert!(links.contains("ch1.xhtml_note-one"), "{links:?}");
    assert!(links.contains("ch2.xhtml_note-two"), "{links:?}");
    assert!(links.contains("ch2.xhtml"), "{links:?}");
    assert!(links.contains("ch1.xhtml_ref-one"), "{links:?}");
    assert!(links.contains("ch1.xhtml_start"), "{links:?}");
    assert!(links.contains("ch2.xhtml_second"), "{links:?}");

    for link in &links {
        assert!(
            markdown.contains(&format!("{{#{link}}}")),
            "link #{link} has no matching anchor:\n{markdown}"
        );
    }
    assert!(!markdown.contains("class_ref"));
    assert!(!markdown.contains("class_css"));
    assert!(!markdown.contains("body-class"));
}
