use super::EpubMarkdownTransformer;
use crate::resource_access::epub_package::{
    EpubCover, EpubPackage, EpubSpineItem, EpubTocEntry, EpubTocSource,
};
use serde_json::{Value, json};
use std::path::Path;

const MEDIA: &str = "/tmp/media";

fn package(spine: &[&str], toc: &[(&str, &str)], cover: bool) -> EpubPackage {
    EpubPackage {
        version: Some("3.0".into()),
        metadata: Default::default(),
        spine: spine
            .iter()
            .map(|path| EpubSpineItem {
                idref: path.to_string(),
                path: (*path).to_string(),
                media_type: Some("application/xhtml+xml".into()),
                linear: true,
                properties: Vec::new(),
            })
            .collect(),
        toc: toc
            .iter()
            .map(|(path, title)| EpubTocEntry {
                title: (*title).to_string(),
                path: (*path).to_string(),
                fragment: None,
                level: 1,
                source: EpubTocSource::Nav,
            })
            .collect(),
        cover: cover.then(|| EpubCover {
            path: "EPUB/images/cover.png".into(),
            media_type: Some("image/png".into()),
            bytes: b"cover".to_vec(),
        }),
        encryption: Vec::new(),
    }
}

fn span(id: &str) -> Value {
    json!({"t": "Para", "c": [{"t": "Span", "c": [[id, [], []], []]}]})
}

fn header(level: u64, text: &str) -> Value {
    json!({"t": "Header", "c": [level, ["", [], []], inlines(text)]})
}

fn para(text: &str) -> Value {
    json!({"t": "Para", "c": inlines(text)})
}

fn inlines(text: &str) -> Vec<Value> {
    let mut result = Vec::new();
    for (index, word) in text.split_whitespace().enumerate() {
        if index > 0 {
            result.push(json!({"t": "Space"}));
        }
        result.push(json!({"t": "Str", "c": word}));
    }
    result
}

fn image(target: &str) -> Value {
    json!({"t": "Para", "c": [{"t": "Image", "c": [["", [], []], [], [target, ""]]}]})
}

fn div(classes: &[&str], children: Vec<Value>) -> Value {
    json!({"t": "Div", "c": [["", classes, []], children]})
}

fn ast(blocks: Vec<Value>) -> String {
    json!({"pandoc-api-version": [1, 23, 1, 2], "meta": {}, "blocks": blocks}).to_string()
}

fn transform(ast_json: &str, package: &EpubPackage) -> super::EpubMarkdownTransform {
    EpubMarkdownTransformer
        .transform(ast_json, package, Path::new(MEDIA))
        .unwrap()
}

fn text_of(blocks: &[Value]) -> String {
    fn walk(value: &Value, out: &mut String) {
        if let Value::Array(values) = value {
            for child in values {
                walk(child, out);
            }
            return;
        }
        if let Some(text) = value.get("c").and_then(Value::as_str)
            && value.get("t").and_then(Value::as_str) == Some("Str")
        {
            out.push_str(text);
            out.push(' ');
        }
        if let Some(children) = value.get("c") {
            match children {
                Value::Array(values) => {
                    for child in values {
                        walk(child, out);
                    }
                }
                Value::Object(_) => walk(children, out),
                _ => {}
            }
        }
    }
    let mut out = String::new();
    for block in blocks {
        walk(block, &mut out);
    }
    out
}

fn header_levels(blocks: &[Value]) -> Vec<u64> {
    fn walk(value: &Value, out: &mut Vec<u64>) {
        if value.get("t").and_then(Value::as_str) == Some("Header")
            && let Some(level) = value
                .get("c")
                .and_then(|c| c.get(0))
                .and_then(Value::as_u64)
        {
            out.push(level);
        }
        if let Some(children) = value.get("c") {
            match children {
                Value::Array(values) => {
                    for child in values {
                        walk(child, out);
                    }
                }
                Value::Object(_) => walk(children, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for block in blocks {
        walk(block, &mut out);
    }
    out
}

#[test]
fn filters_frontmatter_and_normalizes_chapters() {
    let package = package(
        &["EPUB/text/ch001.xhtml", "EPUB/text/ch002.xhtml"],
        &[("EPUB/text/ch002.xhtml", "Chapter One")],
        true,
    );
    let ast = ast(vec![
        image("/tmp/media/images/cover.png"),
        span("title_page.xhtml"),
        span("ch001.xhtml"),
        div(
            &["section", "copyright-page"],
            vec![header(1, ""), para("Copyright")],
        ),
        span("ch002.xhtml"),
        div(
            &["section"],
            vec![
                header(1, "Chapter One"),
                para("Body"),
                image("/tmp/media/images/pic.png"),
                header(2, "Subhead"),
            ],
        ),
        span("nav.xhtml"),
        json!({"t": "RawBlock", "c": ["html", "<nav>Contents</nav>"]}),
    ]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(result.chapter_count, 1);
    assert_eq!(header_levels(blocks), vec![2, 3]);
    assert_eq!(result.body_images.len(), 1);
    assert_eq!(result.body_images[0].target, "images/pic.png");
    assert!(
        result
            .dropped_pages
            .iter()
            .any(|page| page.contains("copyright"))
    );
    assert!(!text_of(blocks).contains("Copyright"));
    assert!(!text_of(blocks).contains("Contents"));
    assert!(!result.ast_json.contains("cover.png"));
}

#[test]
fn drops_cover_page_and_generated_previous_books_page() {
    let package = package(
        &[
            "EPUB/text/cover.xhtml",
            "EPUB/text/ch001.xhtml",
            "EPUB/text/ch002.xhtml",
        ],
        &[("EPUB/text/ch002.xhtml", "Chapter One")],
        false,
    );
    let ast = ast(vec![
        span("cover.xhtml"),
        div(
            &[],
            vec![
                header(1, ""),
                json!({"t": "RawBlock", "c": ["html", "<svg><image xlink:href=\"../media/file0.jpg\"/></svg>"]}),
            ],
        ),
        span("ch001.xhtml"),
        div(
            &["section", "previous-books-page", "unnumbered", "unlisted"],
            vec![header(1, "Cărțile anterioare"), para("I. Example Book")],
        ),
        span("ch002.xhtml"),
        div(&["section"], vec![header(1, "Chapter One"), para("Body")]),
    ]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(result.chapter_count, 1);
    assert_eq!(header_levels(blocks), vec![2]);
    assert!(!result.ast_json.contains("file0.jpg"));
    assert!(!text_of(blocks).contains("Cărțile anterioare"));
    assert!(
        result
            .dropped_pages
            .iter()
            .any(|page| page.contains("cover"))
    );
    assert!(
        result
            .dropped_pages
            .iter()
            .any(|page| page.contains("previous-books"))
    );
}

#[test]
fn reports_pandoc_missing_image_placeholders() {
    let package = package(&[], &[], false);
    let ast = ast(vec![json!({
        "t": "Para",
        "c": [
            {"t": "Span", "c": [
                ["", ["image", "placeholder"], [["original-image-src", "text/images/missing.png"]]],
                [{"t": "Str", "c": "missing"}]
            ]}
        ]
    })]);

    let result = transform(&ast, &package);
    assert_eq!(
        result.missing_images,
        vec![std::path::PathBuf::from("text/images/missing.png")]
    );
}

#[test]
fn headerless_chapter_uses_toc_title() {
    let package = package(
        &["EPUB/text/ch001.xhtml"],
        &[("EPUB/text/ch001.xhtml", "Chapter One")],
        false,
    );
    let ast = ast(vec![
        span("ch001.xhtml"),
        div(&["section"], vec![para("Body text")]),
    ]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(result.chapter_count, 1);
    assert_eq!(header_levels(blocks), vec![2]);
    assert!(text_of(blocks).contains("Chapter One"));
    assert!(result.warnings.is_empty());
}

#[test]
fn headerless_chapter_without_toc_gets_chapter_number_warning() {
    let package = package(&["EPUB/text/ch001.xhtml"], &[], false);
    let ast = ast(vec![
        span("ch001.xhtml"),
        div(&["section"], vec![para("Body text")]),
    ]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(header_levels(blocks), vec![2]);
    assert!(text_of(blocks).contains("Chapter 1"));
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("fallback"))
    );
}

#[test]
fn keeps_opening_material_without_forcing_a_chapter_heading() {
    let package = package(&["EPUB/text/dedication.xhtml"], &[], false);
    let ast = ast(vec![
        span("dedication.xhtml"),
        div(
            &["section", "dedication-page"],
            vec![header(1, ""), para("For the reader")],
        ),
    ]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(result.chapter_count, 0);
    assert!(header_levels(blocks).is_empty());
    assert!(text_of(blocks).contains("For the reader"));
}

#[test]
fn ambiguous_spine_marker_is_conservative() {
    let package = package(
        &["EPUB/text/a/ch1.xhtml", "EPUB/text/b/ch1.xhtml"],
        &[],
        false,
    );
    let ast = ast(vec![
        span("ch1.xhtml"),
        div(&["section"], vec![header(1, "Ambiguous")]),
    ]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(result.chapter_count, 0);
    assert_eq!(header_levels(blocks), vec![1]);
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("more than one package item"))
    );
}

#[test]
fn ambiguous_cover_is_not_removed() {
    let mut package = package(&[], &[], true);
    package.cover.as_mut().unwrap().path = "EPUB/sub/images/cover.png".into();
    let ast = ast(vec![
        image("/tmp/media/images/cover.png"),
        image("/tmp/media/sub/images/cover.png"),
    ]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();

    assert!(transformed.to_string().contains("cover.png"));
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("Cover image matched"))
    );
}

#[test]
fn no_markers_keeps_headings_and_warns() {
    let package = package(&[], &[], false);
    let ast = ast(vec![header(1, "One"), para("Body")]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(header_levels(blocks), vec![1]);
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("No Pandoc spine"))
    );
}

#[test]
fn remote_images_are_left_unchanged() {
    let package = package(&[], &[], false);
    let ast = ast(vec![image("https://example.com/pic.png")]);

    let result = transform(&ast, &package);
    assert!(result.ast_json.contains("https://example.com/pic.png"));
    assert!(result.body_images.is_empty());
}
