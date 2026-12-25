#[test]
fn authoring_guide_documents_cover_field_editor_and_format_toggles() {
    let html = iriebook::engines::help::render_authoring_guide();
    assert!(html.contains("Cover fields"));
    assert!(html.contains("read-only single-line previews"));
    assert!(html.contains("Markdown"));
    assert!(html.contains("Uppercase"));
    assert!(html.contains("style.text-transform"));
    assert!(html.contains("Enabling Uppercase also enables Markdown"));
    assert!(html.contains("turning Uppercase off leaves Markdown on"));
    assert!(html.contains("Leave a standard value blank to restore its default"));
}
