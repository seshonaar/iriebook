use super::*;

#[test]
fn starter_config_matches_the_bundled_bytes() {
    let config = config();
    config.validate().unwrap();
    assert_eq!(config.template.path, COVER_TEMPLATE_PATH);
    assert_eq!(config.template.sha256, sha256_hex_bytes(template_bytes()));
    assert_eq!(config.interior_page_count, None);
    assert_eq!(config.last_export, None);
}
