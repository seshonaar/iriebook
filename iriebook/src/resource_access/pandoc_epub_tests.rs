use super::PandocEpubConverter;
use crate::resource_access::traits::EpubConversionAccess;
use std::fs;
use tempfile::TempDir;

#[test]
fn renders_a_json_ast_to_markdown() {
    let temp = TempDir::new().unwrap();
    let ast = temp.path().join("ast.json");
    let output = temp.path().join("out.md");
    fs::write(
        &ast,
        r#"{"pandoc-api-version":[1,23,1,2],"meta":{},"blocks":[{"t":"Para","c":[{"t":"Str","c":"Hello"}]}]}"#,
    )
    .unwrap();

    let command_output = PandocEpubConverter
        .render_markdown_ast(&ast, &output)
        .unwrap();

    assert_eq!(fs::read_to_string(output).unwrap().trim(), "Hello");
    assert!(command_output.is_empty());
}

#[test]
fn renders_image_width_attributes_as_markdown_instead_of_raw_html() {
    let temp = TempDir::new().unwrap();
    let ast = temp.path().join("ast.json");
    let output = temp.path().join("out.md");
    fs::write(
        &ast,
        r#"{"pandoc-api-version":[1,23,1,2],"meta":{},"blocks":[{"t":"Para","c":[{"t":"Image","c":[["",[],[["width","29.297%"]]],[],["images/ornament.png",""]]}]}]}"#,
    )
    .unwrap();

    PandocEpubConverter
        .render_markdown_ast(&ast, &output)
        .unwrap();

    let markdown = fs::read_to_string(output).unwrap();
    assert_eq!(
        markdown.trim(),
        "![](images/ornament.png){width=\"29.297%\"}"
    );
    assert!(!markdown.contains("<img"));
}

#[test]
fn preserves_existing_typographic_quotes() {
    let temp = TempDir::new().unwrap();
    let ast = temp.path().join("ast.json");
    let output = temp.path().join("out.md");
    fs::write(
        &ast,
        r#"{"pandoc-api-version":[1,23,1,2],"meta":{},"blocks":[{"t":"Para","c":[{"t":"Str","c":"„Faszinierend“"}]}]}"#,
    )
    .unwrap();

    PandocEpubConverter
        .render_markdown_ast(&ast, &output)
        .unwrap();

    assert_eq!(fs::read_to_string(output).unwrap().trim(), "„Faszinierend“");
}

#[test]
fn markdown_renderer_preserves_structure_emphasis_links_and_code() {
    let temp = TempDir::new().unwrap();
    let ast = temp.path().join("ast.json");
    let output = temp.path().join("out.md");
    fs::write(
        &ast,
        r#"{"pandoc-api-version":[1,23,1,2],"meta":{},"blocks":[
          {"t":"Header","c":[2,["",[],[]],[{"t":"Str","c":"Chapter"}]]},
          {"t":"Para","c":[{"t":"Emph","c":[{"t":"Str","c":"italic"}]},{"t":"Space"},{"t":"Link","c":[["",[],[]],[{"t":"Str","c":"link"}],["https://example.com/",""]]}]},
          {"t":"CodeBlock","c":[["",[],[]],"fn main() {}"]},
          {"t":"HorizontalRule"}
        ]}"#,
    )
    .unwrap();

    PandocEpubConverter
        .render_markdown_ast(&ast, &output)
        .unwrap();

    let markdown = fs::read_to_string(output).unwrap();
    assert!(markdown.contains("## Chapter"));
    assert!(markdown.contains("*italic*"));
    assert!(markdown.contains("[link](https://example.com/)"));
    assert!(markdown.contains("fn main() {}"));
    assert!(markdown.contains("---"));
}
