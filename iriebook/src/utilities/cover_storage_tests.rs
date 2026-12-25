use super::*;
use crate::utilities::print_cover::{Bleed, PaperTrim, PaperbackBinding, SpineWidth};

fn config() -> CoverConfig {
    CoverConfig::new(
        CoverDesignRef {
            name: "canonical".to_string(),
            sha256: "0".repeat(64),
        },
        CoverPrintSetup {
            binding: PaperbackBinding::PerfectBound,
            printer: "Synthetic printer".to_string(),
            interior_paper: "Synthetic interior".to_string(),
            cover_stock: "Synthetic cover".to_string(),
            cover_finish: "Matte".to_string(),
            trim_mm: PaperTrim {
                width_mm: 152.4,
                height_mm: 228.6,
            },
            bleed_mm: Bleed::all(3.175),
            fold_safety_mm: 3.0,
            minimum_spine_lettering_mm: 6.35,
            spine: SpineWidth::Direct { width_mm: 12.7 },
            use_front_artwork_on_wrap: false,
        },
    )
}

fn snapshot() -> CoverExportSnapshot {
    CoverExportSnapshot {
        page_count: 320,
        setup: config().print_setup,
        pdf_standard: "pdf_x_1a".to_string(),
        geometry_version: COVER_GEOMETRY_VERSION,
        render_contract_version: COVER_RENDER_CONTRACT_VERSION,
        design_sha256: "0".repeat(64),
        front_artwork_sha256: "0".repeat(64),
        wrap_artwork_sha256: "0".repeat(64),
        metadata: CoverMetadataSnapshot {
            title: "Synthetic Title".to_string(),
            series: String::new(),
            volume: String::new(),
            author: "Synthetic Author".to_string(),
            blurb: String::new(),
            ..Default::default()
        },
    }
}

#[test]
fn snapshot_inputs_resolve_calculated_spine_widths() {
    let mut setup = config().print_setup;
    setup.spine = SpineWidth::LeafCaliper {
        page_count: 100,
        leaf_caliper_mm: 0.12,
        allowance_mm: 1.0,
    };
    let snapshot = CoverExportSnapshot::from_inputs(
        &setup,
        &"a".repeat(64),
        &"b".repeat(64),
        &"c".repeat(64),
        320,
        CoverMetadataSnapshot::default(),
    );
    assert_eq!(snapshot.page_count, 320);
    assert_eq!(
        snapshot.setup.spine,
        SpineWidth::LeafCaliper {
            page_count: 320,
            leaf_caliper_mm: 0.12,
            allowance_mm: 1.0,
        }
    );
    assert_eq!(snapshot.design_sha256, "a".repeat(64));
}

#[test]
fn hand_written_config_may_omit_setup_labels() {
    let mut value = serde_json::to_value(config()).unwrap();
    for label in ["printer", "interior_paper", "cover_stock", "cover_finish"] {
        value["print_setup"].as_object_mut().unwrap().remove(label);
    }
    let decoded: CoverConfig = serde_json::from_value(value).unwrap();
    assert_eq!(decoded.print_setup.printer, "");
    assert_eq!(decoded.print_setup.interior_paper, "");
    assert_eq!(decoded.print_setup.cover_stock, "");
    assert_eq!(decoded.print_setup.cover_finish, "");
    decoded.validate().unwrap();
}

#[test]
fn hand_written_snapshot_may_omit_setup_labels() {
    let mut value = serde_json::to_value(snapshot()).unwrap();
    for label in ["printer", "interior_paper", "cover_stock", "cover_finish"] {
        value.as_object_mut().unwrap().remove(label);
    }
    let decoded: CoverExportSnapshot = serde_json::from_value(value).unwrap();
    assert_eq!(decoded.setup.printer, "");
    assert_eq!(decoded.setup.interior_paper, "");
    assert_eq!(decoded.setup.cover_stock, "");
    assert_eq!(decoded.setup.cover_finish, "");
}

#[test]
fn snapshot_setup_stays_flattened_in_the_version_one_json_shape() {
    let snapshot = snapshot();
    let value = serde_json::to_value(&snapshot).unwrap();
    assert!(value.get("setup").is_none());
    assert_eq!(value["printer"], "Synthetic printer");
    assert_eq!(value["trim_mm"]["width"], 152.4);
    assert_eq!(value["spine"]["kind"], "given");

    let decoded: CoverExportSnapshot = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, snapshot);
}

#[test]
fn durable_config_never_contains_local_export_receipts() {
    let config = config();
    let value = serde_json::to_value(&config).unwrap();
    assert!(value.get("last_export").is_none());
    assert!(value.get("last_printed_edges").is_none());
}

#[test]
fn last_export_keeps_version_facts_only_in_its_snapshot() {
    let receipts = CoverReceipts {
        last_export: Some(CoverLastExport {
            path: COVER_EXPORT_PATH.to_string(),
            exported_at: "2026-12-01T12:00:00Z".to_string(),
            snapshot: snapshot(),
        }),
        ..Default::default()
    };
    let mut value = serde_json::to_value(&receipts).unwrap();
    assert!(value["last_export"].get("pdf_standard").is_none());
    assert_eq!(value["last_export"]["snapshot"]["pdf_standard"], "pdf_x_1a");

    // Version-1 records written before the duplicate removal still parse.
    value["last_export"]["pdf_standard"] = serde_json::json!("pdf_x_1a");
    value["last_export"]["geometry_version"] = serde_json::json!(COVER_GEOMETRY_VERSION);
    value["last_export"]["render_contract_version"] =
        serde_json::json!(COVER_RENDER_CONTRACT_VERSION);
    let decoded: CoverReceipts = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, receipts);
    let reserialized = serde_json::to_value(decoded).unwrap();
    assert!(reserialized["last_export"].get("pdf_standard").is_none());
}

fn last_export() -> CoverLastExport {
    CoverLastExport {
        path: COVER_EXPORT_PATH.to_string(),
        exported_at: "2026-12-01T12:00:00Z".to_string(),
        snapshot: snapshot(),
    }
}

#[test]
fn no_export_is_never_exported() {
    assert_eq!(
        cover_export_state(None, &snapshot(), false),
        CoverExportState::NeverExported
    );
}

#[test]
fn deleted_export_is_missing_even_when_the_snapshot_matches() {
    let last = last_export();
    assert_eq!(
        cover_export_state(Some(&last), &snapshot(), false),
        CoverExportState::Missing
    );
    assert_eq!(
        cover_export_state(Some(&last), &snapshot(), true),
        CoverExportState::Current
    );
}

#[test]
fn any_snapshot_change_is_out_of_date() {
    let last = last_export();
    let mut changed = snapshot();
    changed.setup.binding = PaperbackBinding::Hinged;
    assert_eq!(
        cover_export_state(Some(&last), &changed, true),
        CoverExportState::OutOfDate
    );

    let mut changed = snapshot();
    changed.setup.printer = "Another printer".to_string();
    assert_eq!(
        cover_export_state(Some(&last), &changed, true),
        CoverExportState::OutOfDate
    );
    let mut changed = snapshot();
    changed.setup.use_front_artwork_on_wrap = true;
    assert_eq!(
        cover_export_state(Some(&last), &changed, true),
        CoverExportState::OutOfDate
    );
    let mut changed = snapshot();
    changed.pdf_standard = "pdf_x_4".to_string();
    assert_eq!(
        cover_export_state(Some(&last), &changed, true),
        CoverExportState::OutOfDate
    );
    let mut changed = snapshot();
    changed.geometry_version += 1;
    assert_eq!(
        cover_export_state(Some(&last), &changed, true),
        CoverExportState::OutOfDate
    );
    let mut changed = snapshot();
    changed.render_contract_version += 1;
    assert_eq!(
        cover_export_state(Some(&last), &changed, true),
        CoverExportState::OutOfDate
    );
    assert_eq!(CoverExportState::NeverExported.as_str(), "never_exported");
}

#[test]
fn metadata_snapshot_keeps_overrides_extras_and_side_volume() {
    let merge = crate::utilities::cover_metadata::CoverMergeFields::new("Title", "Author")
        .with_volume("CARTEA I")
        .with_side_volume("I")
        .with_extra("Tagline", "Night")
        .with_isbn("978-0-306-40615-7");
    let snapshot = CoverMetadataSnapshot::from(&merge);
    assert_eq!(snapshot.isbn, "978-0-306-40615-7");
    assert_eq!(snapshot.volume, "CARTEA I");
    assert_eq!(snapshot.side_volume, "I");
    assert_eq!(
        snapshot.extras.get("Tagline").map(String::as_str),
        Some("Night")
    );

    let encoded = serde_json::to_string(&snapshot).unwrap();
    let decoded: CoverMetadataSnapshot = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, snapshot);

    let digest = snapshot.digest();
    let changed = CoverMetadataSnapshot::from(
        &crate::utilities::cover_metadata::CoverMergeFields::new("Title", "Author")
            .with_volume("CARTEA II")
            .with_side_volume("II")
            .with_extra("Tagline", "Night")
            .with_isbn("978-0-306-40615-7"),
    );
    assert_ne!(digest, changed.digest());
    let changed_isbn = CoverMetadataSnapshot::from(
        &crate::utilities::cover_metadata::CoverMergeFields::new("Title", "Author")
            .with_volume("CARTEA I")
            .with_side_volume("I")
            .with_extra("Tagline", "Night")
            .with_isbn("978-0-306-40615-8"),
    );
    assert_ne!(digest, changed_isbn.digest());
    assert_eq!(digest, snapshot.digest(), "the digest must be stable");

    let legacy: CoverMetadataSnapshot = serde_json::from_str(
        r#"{"title":"Title","series":"","volume":"","author":"Author","blurb":""}"#,
    )
    .unwrap();
    assert!(legacy.extras.is_empty());
    assert!(legacy.isbn.is_empty());
    assert!(legacy.side_volume.is_empty());
    assert!(legacy.field_formatting.is_empty());
}

#[test]
fn formatting_toggles_change_the_snapshot_digest_without_duplicating_defaults() {
    use crate::utilities::cover_field_config::{CoverFieldConfig, CoverFieldEntry};
    use crate::utilities::cover_style::{CoverFieldStyle, TextTransform};

    let mut config = CoverFieldConfig::new();
    config.insert(
        "Title",
        CoverFieldEntry {
            value: None,
            markdown: None,
            style: CoverFieldStyle {
                text_transform: Some(TextTransform::Uppercase),
            },
        },
    );
    let merge = crate::utilities::cover_metadata::CoverMergeFields::from_metadata_with_config(
        &crate::utilities::types::BookMetadata {
            title: "Title".into(),
            author: "Author".into(),
            ..Default::default()
        },
        None,
        &config,
    );
    let snapshot = CoverMetadataSnapshot::from(&merge);
    assert_eq!(snapshot.title, "Title");
    assert_eq!(snapshot.field_formatting.len(), 1);
    let title = &snapshot.field_formatting["Title"];
    assert!(title.markdown);
    assert_eq!(title.style.text_transform, Some(TextTransform::Uppercase));

    let mut changed_config = config.clone();
    changed_config.insert(
        "Title",
        CoverFieldEntry {
            value: None,
            markdown: None,
            style: CoverFieldStyle {
                text_transform: Some(TextTransform::Lowercase),
            },
        },
    );
    let changed = CoverMetadataSnapshot::from(
        &crate::utilities::cover_metadata::CoverMergeFields::from_metadata_with_config(
            &crate::utilities::types::BookMetadata {
                title: "Title".into(),
                author: "Author".into(),
                ..Default::default()
            },
            None,
            &changed_config,
        ),
    );
    assert_ne!(snapshot.digest(), changed.digest());
}

#[test]
fn a_config_without_the_wrap_composition_flag_prints_the_full_wrap_alone() {
    let mut value = serde_json::to_value(config()).unwrap();
    value["print_setup"]
        .as_object_mut()
        .unwrap()
        .remove("use_front_artwork_on_wrap");

    let parsed: CoverConfig = serde_json::from_value(value).unwrap();

    assert!(!parsed.print_setup.use_front_artwork_on_wrap);
}
