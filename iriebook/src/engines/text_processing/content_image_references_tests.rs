use super::*;

fn targets(content: &str) -> Vec<String> {
    ContentImageReferenceIndex
        .referenced_targets(content)
        .unwrap()
}

#[test]
fn indexes_canonical_markdown_images() {
    assert_eq!(
        targets("Before\n\n![Map](images/map.png)\n\n![Chart](images/chart.jpg)"),
        vec!["images/chart.jpg", "images/map.png"]
    );
}

#[test]
fn indexes_google_docs_directives_with_description_and_attributes() {
    assert_eq!(
        targets(
            "[IMAGE: images/map.png | The old city]{width=60%}\n\\[IMAGE: images/chart.jpg \\| Chart\\]"
        ),
        vec!["images/chart.jpg", "images/map.png"]
    );
}

#[test]
fn resolves_angle_brackets_and_percent_encoded_spaces() {
    assert_eq!(
        targets("![A](<images/old city.png>)\n![B](images/another%20one.jpg)"),
        vec!["images/another one.jpg", "images/old city.png"]
    );
}

#[test]
fn normalizes_leading_current_directory_and_deduplicates() {
    assert_eq!(
        targets("![A](./images/map.png)\n![B](images/map.png)\n[IMAGE: images/map.png]"),
        vec!["images/map.png"]
    );
}

#[test]
fn indexes_reference_style_markdown_images() {
    assert_eq!(
        targets("![Map][art]\n\n[art]: images/map.png"),
        vec!["images/map.png"]
    );
}

#[test]
fn ignores_fenced_and_inline_code() {
    let content = r#"```markdown
![Hidden](images/hidden.png)
[IMAGE: images/also-hidden.png]
```

`![Inline](images/inline.png)`

`[IMAGE: images/inline-directive.png]`"#;
    assert!(targets(content).is_empty());
}

#[test]
fn ignores_remote_embedded_and_escaping_targets() {
    let content = "![Remote](https://example.com/map.png)\n![Data](data:image/png;base64,AAAA)\n![Protocol](//example.com/map.png)\n![Scheme](file:///tmp/map.png)\n![Up](../outside.png)\n![Absolute](/tmp/map.png)";
    assert!(targets(content).is_empty());
}

#[test]
fn formats_the_base_google_docs_directive() {
    assert_eq!(
        format_image_directive("images/map.png"),
        "[IMAGE: images/map.png]"
    );
    assert_eq!(
        format_image_directive("images/nested/chart.jpg"),
        "[IMAGE: images/nested/chart.jpg]"
    );
}

#[test]
fn formats_configured_google_docs_directives_in_stable_attribute_order() {
    use crate::utilities::content_image_layout::ContentImageLayoutSettings;

    let layout = |description: Option<&str>,
                  width: Option<&str>,
                  height: Option<&str>,
                  page_break: bool| ContentImageLayoutSettings {
        description: description.map(str::to_string),
        width: width.map(str::to_string),
        height: height.map(str::to_string),
        anchor: None,
        page_break,
        page_container: ContentImagePageContainer::PrintableArea,
        placement: None,
        ..ContentImageLayoutSettings::default()
    };
    let anchored = |anchor: ContentImageAnchor| ContentImageLayoutSettings {
        description: Some("The old city".to_string()),
        width: Some("60%".to_string()),
        height: Some("2in".to_string()),
        anchor: Some(anchor),
        page_break: true,
        page_container: ContentImagePageContainer::PrintableArea,
        placement: None,
        ..ContentImageLayoutSettings::default()
    };

    assert_eq!(
        format_configured_image_directive(
            "images/map.png",
            &layout(Some("The old city"), Some("60%"), Some("2in"), true)
        ),
        "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break .printable-area}"
    );
    assert_eq!(
        format_configured_image_directive(
            "images/map.png",
            &layout(None, Some("60%"), None, false)
        ),
        "[IMAGE: images/map.png]{width=60%}"
    );
    assert_eq!(
        format_configured_image_directive(
            "images/map.png",
            &layout(Some("Map"), None, Some("2in"), false)
        ),
        "[IMAGE: images/map.png | Map]{height=2in}"
    );
    assert_eq!(
        format_configured_image_directive("images/map.png", &layout(None, None, None, true)),
        "[IMAGE: images/map.png]{.page-break .printable-area}"
    );
    assert_eq!(
        format_configured_image_directive("images/map.png", &ContentImageLayoutSettings::default()),
        "[IMAGE: images/map.png]"
    );
    assert_eq!(
        format_configured_image_directive("images/map.png", &anchored(ContentImageAnchor::TopLeft)),
        "[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=top-left .page-break .printable-area}"
    );
    assert_eq!(
        format_configured_image_directive(
            "images/map.png",
            &anchored(ContentImageAnchor::BottomRight)
        ),
        "[IMAGE: images/map.png | The old city]{width=60% height=2in anchor=bottom-right .page-break .printable-area}"
    );
    assert_eq!(
        format_configured_image_directive("images/map.png", &anchored(ContentImageAnchor::Center)),
        "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break .printable-area}"
    );
    assert_eq!(
        format_configured_image_directive(
            "images/map.png",
            &ContentImageLayoutSettings {
                description: Some("Map".to_string()),
                anchor: Some(ContentImageAnchor::TopLeft),
                ..ContentImageLayoutSettings::default()
            }
        ),
        "[IMAGE: images/map.png | Map]"
    );
}

#[test]
fn formats_full_page_containers_and_fit_fill_in_stable_class_order() {
    use crate::utilities::content_image_layout::{ContentImagePageContainer, ContentImagePageFill};

    let full_page =
        |description: Option<&str>,
         width: Option<&str>,
         height: Option<&str>,
         fill: Option<ContentImagePageFill>| ContentImageLayoutSettings {
            description: description.map(str::to_string),
            width: width.map(str::to_string),
            height: height.map(str::to_string),
            page_break: true,
            page_container: ContentImagePageContainer::FullPage,
            page_fill: fill,
            ..ContentImageLayoutSettings::default()
        };

    assert_eq!(
        format_configured_image_directive("images/map.png", &full_page(None, None, None, None)),
        "[IMAGE: images/map.png]{.page-break .full-page}"
    );
    assert_eq!(
        format_configured_image_directive(
            "images/map.png",
            &full_page(Some("The old city"), Some("60%"), Some("2in"), None)
        ),
        "[IMAGE: images/map.png | The old city]{width=60% height=2in .page-break .full-page}"
    );
    assert_eq!(
        format_configured_image_directive(
            "images/map.png",
            &full_page(
                Some("Map"),
                Some("60%"),
                None,
                Some(ContentImagePageFill::Fit)
            )
        ),
        "[IMAGE: images/map.png | Map]{width=60% .page-break .full-page .full-page-fit}"
    );
    assert_eq!(
        format_content_image_markdown(
            "images/old city.png",
            &ContentImageLayoutSettings {
                placement: Some(
                    crate::utilities::content_image_layout::ContentImagePlacement::AfterDedication,
                ),
                ..full_page(None, None, None, Some(ContentImagePageFill::Fit))
            }
        ),
        "![](<images/old city.png>){.page-break .full-page .full-page-fit}"
    );
}

#[test]
fn formats_manifest_placed_images_as_canonical_markdown() {
    let layout = |description: Option<&str>, width: Option<&str>, anchor: ContentImageAnchor| {
        ContentImageLayoutSettings {
            description: description.map(str::to_string),
            width: width.map(str::to_string),
            height: None,
            anchor: Some(anchor),
            page_break: true,
            page_container: ContentImagePageContainer::PrintableArea,
            placement: Some(
                crate::utilities::content_image_layout::ContentImagePlacement::AfterDedication,
            ),
            ..ContentImageLayoutSettings::default()
        }
    };

    assert_eq!(
        format_content_image_markdown(
            "images/map.png",
            &layout(
                Some("The [old] city"),
                Some("60%"),
                ContentImageAnchor::TopLeft
            )
        ),
        "![The \\[old\\] city](images/map.png){width=60% anchor=top-left .page-break .printable-area}"
    );
    assert_eq!(
        format_content_image_markdown(
            "images/old city.png",
            &layout(None, None, ContentImageAnchor::Center)
        ),
        "![](<images/old city.png>){.page-break .printable-area}"
    );
}

fn replacements(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(old, new)| ((*old).to_string(), (*new).to_string()))
        .collect()
}

#[test]
fn rewrites_google_docs_directives_preserving_descriptions_attributes_and_escapes() {
    let source = "Before [IMAGE: images/map.png | The old city]{width=60%}\n\\[IMAGE: images/old city.png \\| Village\\]\nAfter\n";
    let rewritten = rewrite_references(
        source,
        &replacements(&[
            ("images/map.png", "images/map.jpg"),
            ("images/old city.png", "images/old city.jpg"),
        ]),
    );
    assert_eq!(
        rewritten,
        "Before [IMAGE: images/map.jpg | The old city]{width=60%}\n\\[IMAGE: images/old city.jpg \\| Village\\]\nAfter\n"
    );
}

#[test]
fn rewrites_inline_markdown_images_in_angle_percent_and_plain_forms() {
    let source = "![Map](images/map.png \"Title\")\n![Old](<images/old city.png>)\n![Encoded](images/encoded%20image.png)\n![Dot](./images/dot.png)\n";
    let rewritten = rewrite_references(
        source,
        &replacements(&[
            ("images/map.png", "images/map.jpg"),
            ("images/old city.png", "images/old city.jpg"),
            ("images/encoded image.png", "images/encoded image.jpg"),
            ("images/dot.png", "images/dot.jpg"),
        ]),
    );
    assert_eq!(
        rewritten,
        "![Map](images/map.jpg \"Title\")\n![Old](<images/old city.jpg>)\n![Encoded](images/encoded%20image.jpg)\n![Dot](./images/dot.jpg)\n"
    );
}

#[test]
fn rewrites_reference_style_definitions_and_leaves_unrelated_references_alone() {
    let source = "![Map][map] and ![Other][other]\n\n[map]: <images/old city.png> \"Map\"\n[other]: images/other.png\n";
    let rewritten = rewrite_references(
        source,
        &replacements(&[("images/old city.png", "images/old city.jpg")]),
    );
    assert_eq!(
        rewritten,
        "![Map][map] and ![Other][other]\n\n[map]: <images/old city.jpg> \"Map\"\n[other]: images/other.png\n"
    );
}

#[test]
fn leaves_fenced_and_inline_code_remote_urls_and_other_images_untouched() {
    let source = "```markdown\n![Hidden](images/map.png)\n[IMAGE: images/map.png]\n```\n\n`![Inline](images/map.png)` and `[IMAGE: images/map.png]`\n\n![Remote](https://example.com/images/map.png)\n![Other](images/other.png)\n";
    let rewritten = rewrite_references(
        source,
        &replacements(&[("images/map.png", "images/map.jpg")]),
    );
    assert_eq!(rewritten, source);
}

#[test]
fn rewriting_preserves_crlf_and_returns_unchanged_content_when_no_path_moves() {
    let source = "![Map](images/map.png)\r\n[IMAGE: images/map.png]\r\n";
    assert_eq!(rewrite_references(source, &replacements(&[])), source);
    assert_eq!(
        rewrite_references(
            source,
            &replacements(&[("images/map.png", "images/map.jpg")])
        ),
        "![Map](images/map.jpg)\r\n[IMAGE: images/map.jpg]\r\n"
    );
}
