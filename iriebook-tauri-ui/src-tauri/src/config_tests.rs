#[test]
fn asset_protocol_reaches_book_local_dot_folders() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let scope = &config["app"]["security"]["assetProtocol"]["scope"];

    assert_eq!(
        scope["requireLiteralLeadingDot"], false,
        "previews and design thumbnails live under .iriebook"
    );
    assert!(
        scope["allow"]
            .as_array()
            .is_some_and(|allow| allow.iter().any(|path| path == "**")),
        "the asset protocol keeps app-wide read scope"
    );
}
