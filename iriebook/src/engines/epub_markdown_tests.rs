use super::EpubMarkdownTransformer;
use crate::engines::epub_styles::{EpubParagraphStyleKey, EpubStyleFacts, EpubTextStyle};
use crate::resource_access::epub_package::{
    EpubCover, EpubPackage, EpubSpineItem, EpubTocEntry, EpubTocSource,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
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
        stylesheets: Vec::new(),
        content_documents: Vec::new(),
        nav_path: None,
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

fn styled_image(target: &str, class: &str) -> Value {
    json!({"t": "Para", "c": [{"t": "Image", "c": [["", [class], []], [], [target, ""]]}]})
}

fn linked_image(target: &str, url: &str) -> Value {
    json!({
        "t": "Plain",
        "c": [{
            "t": "Link",
            "c": [
                ["", [], []],
                [{"t": "Image", "c": [["", [], []], [], [target, ""]]}],
                [url, ""]
            ]
        }]
    })
}

fn styled_span(class: &str, text: &str) -> Value {
    json!({"t": "Span", "c": [["", [class], []], [{"t": "Str", "c": text}]]})
}

fn inline_para(inlines: Vec<Value>) -> Value {
    json!({"t": "Para", "c": inlines})
}

fn styles() -> EpubStyleFacts {
    EpubStyleFacts {
        italic_classes: BTreeSet::from(["italic".to_string()]),
        bold_classes: BTreeSet::from(["bold".to_string()]),
        paragraph_styles: BTreeMap::from([(
            EpubParagraphStyleKey {
                document_path: String::new(),
                text: "A whole italic paragraph.".to_string(),
                occurrence: 0,
            },
            EpubTextStyle {
                italic: true,
                bold: false,
            },
        )]),
        image_widths: BTreeMap::from([
            ("ornament".to_string(), "29.297%".to_string()),
            ("hero".to_string(), "100%".to_string()),
        ]),
    }
}

fn div(classes: &[&str], children: Vec<Value>) -> Value {
    json!({"t": "Div", "c": [["", classes, []], children]})
}

fn ast(blocks: Vec<Value>) -> String {
    json!({"pandoc-api-version": [1, 23, 1, 2], "meta": {}, "blocks": blocks}).to_string()
}

fn transform(ast_json: &str, package: &EpubPackage) -> super::EpubMarkdownTransform {
    transform_with_styles(ast_json, package, &EpubStyleFacts::default())
}

fn transform_with_styles(
    ast_json: &str,
    package: &EpubPackage,
    style_facts: &EpubStyleFacts,
) -> super::EpubMarkdownTransform {
    EpubMarkdownTransformer
        .transform_with_styles(ast_json, package, Path::new(MEDIA), style_facts)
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
fn duplicate_appearances_of_the_same_cover_are_removed() {
    let package = package(&[], &[], true);
    let ast = ast(vec![
        image("/tmp/media/images/cover.png"),
        image("/tmp/media/images/cover.png"),
    ]);

    let result = transform(&ast, &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();

    assert!(!transformed.to_string().contains("cover.png"));
    assert!(result.body_images.is_empty());
    assert!(
        !result
            .warnings
            .iter()
            .any(|warning| warning.contains("Cover image matched"))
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

#[test]
fn rewrites_images_inside_link_labels() {
    let package = package(&[], &[], false);
    let ast = ast(vec![linked_image(
        "/tmp/media/OEBPS/banner.jpg",
        "https://example.com",
    )]);

    let result = transform(&ast, &package);

    assert_eq!(result.body_images.len(), 1);
    assert_eq!(result.body_images[0].target, "images/OEBPS/banner.jpg");
    assert!(result.ast_json.contains("images/OEBPS/banner.jpg"));
    assert!(!result.ast_json.contains("/tmp/media/OEBPS/banner.jpg"));
}

#[test]
fn linked_image_styles_are_cleared_too() {
    let package = package(&[], &[], false);
    let linked = json!({
        "t": "Link",
        "c": [
            ["", [], []],
            [{
                "t": "Image",
                "c": [["", ["ornament"], []], [], ["https://example.com/banner.jpg", ""]]
            }],
            ["https://example.com", ""]
        ]
    });
    let result = transform_with_styles(&ast(vec![inline_para(vec![linked])]), &package, &styles());

    assert!(!result.ast_json.contains("ornament"), "{}", result.ast_json);
    assert!(result.ast_json.contains("29.297%"), "{}", result.ast_json);
}

#[test]
fn applies_css_italic_spans_and_paragraph_styles() {
    let package = package(&[], &[], false);
    let result = transform_with_styles(
        &ast(vec![
            inline_para(vec![
                styled_span("italic", "Mortimer!"),
                json!({"t": "Str", "c": ","}),
            ]),
            para("A whole italic paragraph."),
        ]),
        &package,
        &styles(),
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(blocks[0]["c"][0]["t"], "Emph");
    assert_eq!(blocks[1]["c"][0]["t"], "Emph");
    assert!(text_of(blocks).contains("Mortimer!"));
    assert!(text_of(blocks).contains("A whole italic paragraph."));
}

#[test]
fn splits_fully_italic_hard_break_paragraphs_into_irie_poem_lines() {
    let package = package(&[], &[], false);
    let result = transform_with_styles(
        &ast(vec![inline_para(vec![
            json!({"t": "Emph", "c": [{"t": "Str", "c": "First line."}]}),
            json!({"t": "LineBreak"}),
            json!({"t": "Emph", "c": [{"t": "Str", "c": "Second line."}]}),
        ])]),
        &package,
        &styles(),
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0]["t"], "Para");
    assert_eq!(blocks[0]["c"][0]["t"], "Emph");
    assert_eq!(blocks[1]["t"], "Para");
    assert_eq!(blocks[1]["c"][0]["t"], "Emph");
}

#[test]
fn keeps_a_hard_break_paragraph_when_not_every_line_is_italic() {
    let package = package(&[], &[], false);
    let result = transform_with_styles(
        &ast(vec![inline_para(vec![
            json!({"t": "Emph", "c": [{"t": "Str", "c": "Italic."}]}),
            json!({"t": "LineBreak"}),
            json!({"t": "Str", "c": "Plain."}),
        ])]),
        &package,
        &styles(),
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0]["t"], "Para");
}

#[test]
fn converts_image_classes_to_width_attributes_and_clears_classes() {
    let package = package(&[], &[], false);
    let result = transform_with_styles(
        &ast(vec![
            styled_image("/tmp/media/images/ornament.png", "ornament"),
            styled_image("/tmp/media/images/hero.png", "hero"),
        ]),
        &package,
        &styles(),
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(blocks[0]["c"][0]["c"][0][1], json!([]));
    assert_eq!(blocks[0]["c"][0]["c"][0][2], json!([["width", "29.297%"]]));
    assert_eq!(blocks[1]["c"][0]["c"][0][2], json!([]));
}

#[test]
fn drops_spine_documents_by_toc_title_before_chapter_counting() {
    let package = package(
        &["EPUB/text/contents.xhtml", "EPUB/text/ch001.xhtml"],
        &[
            ("EPUB/text/contents.xhtml", "Inhalt"),
            ("EPUB/text/ch001.xhtml", "Chapter One"),
        ],
        false,
    );
    let result = transform(
        &ast(vec![
            span("contents.xhtml"),
            div(
                &["section"],
                vec![header(1, "Contents"), para("Wrong body")],
            ),
            span("ch001.xhtml"),
            div(
                &["section"],
                vec![header(1, "Chapter One"), para("Real body")],
            ),
        ]),
        &package,
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert_eq!(result.chapter_count, 1);
    assert!(!text_of(blocks).contains("Wrong body"));
    assert!(text_of(blocks).contains("Real body"));
}

#[test]
fn clears_css_classes_from_imported_headers_but_keeps_the_anchor() {
    let package = package(&[], &[], false);
    let result = transform(
        &ast(vec![json!({
            "t": "Header",
            "c": [1, ["heading-1", ["heading_s4r"], []], inlines("Prolog")]
        })]),
        &package,
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();

    assert_eq!(
        transformed["blocks"][0]["c"][1],
        json!(["heading-1", [], []])
    );
    assert!(!result.ast_json.contains("heading_s4r"));
}

#[test]
fn removes_writer_quotes_from_image_dimensions() {
    assert_eq!(
        super::normalize_image_attribute_quotes(
            "![](images/a.jpg){width=\"29.297%\"}\n![](images/b.jpg){height=\"2in\" width=\"50%\"}"
        ),
        "![](images/a.jpg){width=29.297%}\n![](images/b.jpg){height=2in width=50%}"
    );
    assert_eq!(
        super::normalize_image_attribute_quotes("Text with \"quotes\" stays."),
        "Text with \"quotes\" stays."
    );
}

#[test]
fn applies_paragraph_styles_by_document_and_occurrence() {
    let package = package(&["EPUB/text/ch1.xhtml", "EPUB/text/ch2.xhtml"], &[], false);
    let mut style_facts = styles();
    style_facts.paragraph_styles = BTreeMap::from([
        (
            EpubParagraphStyleKey {
                document_path: "EPUB/text/ch1.xhtml".into(),
                text: "Same line.".into(),
                occurrence: 0,
            },
            EpubTextStyle {
                italic: true,
                bold: false,
            },
        ),
        (
            EpubParagraphStyleKey {
                document_path: "EPUB/text/ch2.xhtml".into(),
                text: "Same line.".into(),
                occurrence: 0,
            },
            EpubTextStyle {
                italic: true,
                bold: false,
            },
        ),
    ]);
    let result = transform_with_styles(
        &ast(vec![
            span("ch1.xhtml"),
            para("Same line."),
            para("Same line."),
            span("ch2.xhtml"),
            para("Same line."),
        ]),
        &package,
        &style_facts,
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|block| block["t"] == "Para")
        .collect::<Vec<_>>();

    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0]["c"][0]["t"], "Emph");
    assert_ne!(blocks[1]["c"][0]["t"], "Emph");
    assert_eq!(blocks[2]["c"][0]["t"], "Emph");
}

#[test]
fn drops_the_declared_nav_document_even_without_a_toc_title_match() {
    let mut package = package(&["EPUB/text/nav-content.xhtml"], &[], false);
    package.nav_path = Some("EPUB/text/nav-content.xhtml".into());
    let result = transform(
        &ast(vec![
            span("nav-content.xhtml"),
            div(
                &["section"],
                vec![header(1, "Navigation"), para("Wrong body")],
            ),
        ]),
        &package,
    );

    assert_eq!(result.chapter_count, 0);
    assert!(!result.ast_json.contains("Wrong body"));
}

#[test]
fn unknown_spans_are_unwrapped_without_leaking_css_classes() {
    let package = package(&[], &[], false);
    let result = transform(
        &ast(vec![inline_para(vec![styled_span(
            "class_s2vk",
            "Gray text",
        )])]),
        &package,
    );

    assert!(text_of_placeholder(&result.ast_json).contains("Gray text"));
    assert!(!result.ast_json.contains("class_s2vk"));
}

#[test]
fn inline_anchor_ids_survive_span_style_cleanup() {
    let package = package(&[], &[], false);
    let result = transform_with_styles(
        &ast(vec![inline_para(vec![
            styled_span_with_id("note-target", "class_s2vk", "Gray text"),
            json!({"t": "Space"}),
            styled_span_with_id("bold-target", "bold", "Important"),
        ])]),
        &package,
        &styles(),
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert!(text_of(blocks).contains("Gray text"));
    assert!(text_of(blocks).contains("Important"));
    assert_eq!(
        span_ids(blocks),
        BTreeSet::from(["note-target".to_string(), "bold-target".to_string()])
    );
    assert!(!result.ast_json.contains("class_s2vk"));
    assert!(!result.ast_json.contains("\"bold\""));
}

#[test]
fn link_content_is_rewritten_without_losing_anchor_ids_or_leaking_classes() {
    let package = package(&[], &[], false);
    let linked = json!({
        "t": "Link",
        "c": [
            ["link-anchor", ["class_s3u1"], []],
            [styled_span_with_id("inside-link", "class_s3u2", "1")],
            ["#inside-link", ""]
        ]
    });
    let result = transform(&ast(vec![inline_para(vec![linked])]), &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let link = find_node(&transformed["blocks"], "Link").expect("the link survives");

    assert_eq!(link["c"][0], json!(["link-anchor", [], []]));
    assert_eq!(link["c"][2][0], json!("#inside-link"));
    assert_eq!(
        span_ids(std::slice::from_ref(link)),
        BTreeSet::from(["inside-link".to_string()])
    );
    assert!(!result.ast_json.contains("class_s3u1"));
    assert!(!result.ast_json.contains("class_s3u2"));
}

#[test]
fn divider_and_spine_anchor_ids_survive_flattening_for_internal_links() {
    let package = package(
        &["EPUB/text/ch001.xhtml", "EPUB/text/ch002.xhtml"],
        &[],
        false,
    );
    let cross_file = json!({
        "t": "Link",
        "c": [["", [], []], [{"t": "Str", "c": "Next"}], ["#ch002.xhtml", ""]]
    });
    let anchored_div = json!({
        "t": "Div",
        "c": [
            ["div-anchor", ["section"], []],
            [header(1, "Chapter One"), inline_para(vec![cross_file])]
        ]
    });
    let result = transform(
        &ast(vec![
            span("ch001.xhtml"),
            anchored_div,
            span("ch002.xhtml"),
            header(1, "Chapter Two"),
            para("Second body."),
        ]),
        &package,
    );
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();
    let ids = all_ids(blocks);
    let link = find_node(&transformed["blocks"], "Link").expect("the cross-file link survives");

    assert!(ids.contains("ch001.xhtml"), "{ids:?}");
    assert!(ids.contains("ch002.xhtml"), "{ids:?}");
    assert!(ids.contains("div-anchor"), "{ids:?}");
    assert_eq!(link["c"][2][0], json!("#ch002.xhtml"));
    assert!(!result.ast_json.contains("\"section\""));
}

#[test]
fn unresolved_internal_fragment_links_become_plain_text_instead_of_broken_links() {
    let package = package(&[], &[], false);
    let broken = json!({
        "t": "Link",
        "c": [["", [], []], [{"t": "Str", "c": "Missing"}], ["#gone", ""]]
    });
    let result = transform(&ast(vec![inline_para(vec![broken])]), &package);
    let transformed: Value = serde_json::from_str(&result.ast_json).unwrap();
    let blocks = transformed["blocks"].as_array().unwrap();

    assert!(text_of(blocks).contains("Missing"));
    assert!(find_node(&transformed["blocks"], "Link").is_none());
    assert!(!result.ast_json.contains("#gone"));
    assert!(
        result
            .warnings
            .iter()
            .any(|warning| warning.contains("gone")),
        "{:?}",
        result.warnings
    );
}

fn styled_span_with_id(id: &str, class: &str, text: &str) -> Value {
    json!({
        "t": "Span",
        "c": [[id, [class], []], [{"t": "Str", "c": text}]]
    })
}

fn find_node<'a>(value: &'a Value, kind: &str) -> Option<&'a Value> {
    if let Some(array) = value.as_array() {
        return array.iter().find_map(|child| find_node(child, kind));
    }
    if value.get("t").and_then(Value::as_str) == Some(kind) {
        return Some(value);
    }
    value.get("c").and_then(|child| find_node(child, kind))
}

fn span_ids(blocks: &[Value]) -> BTreeSet<String> {
    fn walk(value: &Value, ids: &mut BTreeSet<String>) {
        if let Some(array) = value.as_array() {
            for child in array {
                walk(child, ids);
            }
            return;
        }
        if value.get("t").and_then(Value::as_str) == Some("Span")
            && let Some(id) = value
                .get("c")
                .and_then(|c| c.get(0))
                .and_then(|attr| attr.get(0))
                .and_then(Value::as_str)
            && !id.is_empty()
        {
            ids.insert(id.to_string());
        }
        if let Some(children) = value.get("c") {
            walk(children, ids);
        }
    }
    let mut ids = BTreeSet::new();
    for block in blocks {
        walk(block, &mut ids);
    }
    ids
}

fn all_ids(blocks: &[Value]) -> BTreeSet<String> {
    fn walk(value: &Value, ids: &mut BTreeSet<String>) {
        if let Some(array) = value.as_array() {
            for child in array {
                walk(child, ids);
            }
            return;
        }
        let attr = match value.get("t").and_then(Value::as_str) {
            Some("Header") => value.get("c").and_then(|c| c.get(1)),
            Some("Span" | "Div" | "Link" | "CodeBlock" | "Code" | "Figure") => {
                value.get("c").and_then(|c| c.get(0))
            }
            _ => None,
        };
        if let Some(id) = attr.and_then(|attr| attr.get(0)).and_then(Value::as_str)
            && !id.is_empty()
        {
            ids.insert(id.to_string());
        }
        if let Some(children) = value.get("c") {
            walk(children, ids);
        }
    }
    let mut ids = BTreeSet::new();
    for block in blocks {
        walk(block, &mut ids);
    }
    ids
}

fn text_of_placeholder(ast_json: &str) -> String {
    let value: Value = serde_json::from_str(ast_json).unwrap();
    value
        .get("blocks")
        .and_then(Value::as_array)
        .map(|blocks| text_of(blocks))
        .unwrap_or_default()
}
