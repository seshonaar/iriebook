use super::PandocEpubConverter;
use crate::resource_access::traits::EpubConversionAccess;
use std::fs;
use tempfile::TempDir;

#[test]
fn renders_a_json_ast_to_gfm() {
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
