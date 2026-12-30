use super::*;

fn digest(value: &str) -> Sha256Digest {
    Sha256Digest::of(value)
}

fn snapshot(value: &str) -> PublicationInputSnapshot {
    PublicationInputSnapshot {
        manuscript: digest(&format!("manuscript-{value}")),
        metadata: digest(&format!("metadata-{value}")),
        cover: Some(digest(&format!("cover-{value}"))),
        embed_cover: true,
        content_images: digest(&format!("images-{value}")),
        book_config: digest(&format!("config-{value}")),
        copyright: Some(digest(&format!("copyright-{value}"))),
        pdf_profile: digest(&format!("profile-{value}")),
        generator: "iriebook/test".to_string(),
    }
}

fn output(value: &str) -> PublicationOutputFileFingerprint {
    PublicationOutputFileFingerprint {
        bytes: value.len() as u64,
        sha256: digest(value),
        epub_payload: None,
    }
}

fn output_with_payload(raw: &str, payload: &str) -> PublicationOutputFileFingerprint {
    PublicationOutputFileFingerprint {
        bytes: raw.len() as u64,
        sha256: digest(raw),
        epub_payload: Some(PublicationOutputPayloadFingerprint {
            bytes: payload.len() as u64,
            sha256: digest(payload),
        }),
    }
}

fn stamp(
    inputs: PublicationInputSnapshot,
    output: PublicationOutputFileFingerprint,
) -> PublicationBuildStamp {
    PublicationBuildStamp {
        schema: PUBLICATION_PROVENANCE_SCHEMA,
        built_at: "2026-12-30T10:00:00Z".to_string(),
        inputs,
        output,
    }
}

#[test]
fn identical_inputs_and_output_are_fresh() {
    let current = snapshot("a");
    let stamp = stamp(current.clone(), output("book"));

    assert_eq!(
        evaluate_publication_output(
            &stamp,
            &current,
            PublicationOutputKind::Epub,
            &output("book")
        ),
        PublicationOutputStatus::Fresh {
            built_at: "2026-12-30T10:00:00Z".to_string()
        }
    );
}

#[test]
fn every_input_category_maps_to_its_own_reason() {
    let recorded = snapshot("b");
    let mut current = recorded.clone();
    current.manuscript = digest("changed-manuscript");
    current.metadata = digest("changed-metadata");
    current.cover = Some(digest("changed-cover"));
    current.content_images = digest("changed-images");
    current.book_config = digest("changed-config");
    current.copyright = Some(digest("changed-copyright"));
    current.pdf_profile = digest("changed-profile");
    current.generator = "iriebook/next".to_string();

    let reasons = compare_publication_inputs(&recorded, &current, PublicationOutputKind::Pdf);

    assert_eq!(
        reasons,
        vec![
            PublicationOutputStaleReason::ManuscriptChanged,
            PublicationOutputStaleReason::MetadataChanged,
            PublicationOutputStaleReason::CoverChanged,
            PublicationOutputStaleReason::ContentImagesChanged,
            PublicationOutputStaleReason::BookConfigChanged,
            PublicationOutputStaleReason::CopyrightChanged,
            PublicationOutputStaleReason::PdfProfileChanged,
            PublicationOutputStaleReason::GeneratorChanged,
        ]
    );
}

#[test]
fn pdf_profile_changes_do_not_stale_epub_or_azw3() {
    let recorded = snapshot("b");
    let mut current = recorded.clone();
    current.pdf_profile = digest("other-profile");

    assert!(
        compare_publication_inputs(&recorded, &current, PublicationOutputKind::Epub).is_empty()
    );
    assert!(
        compare_publication_inputs(&recorded, &current, PublicationOutputKind::Azw3).is_empty()
    );
    assert_eq!(
        compare_publication_inputs(&recorded, &current, PublicationOutputKind::Pdf),
        vec![PublicationOutputStaleReason::PdfProfileChanged]
    );
}

#[test]
fn cover_changes_only_matter_when_cover_embedding_is_on() {
    let mut recorded = snapshot("b");
    recorded.embed_cover = false;
    let mut current = recorded.clone();
    current.cover = None;

    assert!(
        compare_publication_inputs(&recorded, &current, PublicationOutputKind::Epub).is_empty()
    );

    current.embed_cover = true;
    assert_eq!(
        compare_publication_inputs(&recorded, &current, PublicationOutputKind::Epub),
        vec![PublicationOutputStaleReason::CoverEmbeddingChanged]
    );
}

#[test]
fn output_file_change_is_reported_after_input_reasons() {
    let current = snapshot("a");
    let stamp = stamp(current.clone(), output("original output"));
    let actual = output("replaced output");

    assert_eq!(
        evaluate_publication_output(&stamp, &current, PublicationOutputKind::Epub, &actual),
        PublicationOutputStatus::Outdated {
            built_at: "2026-12-30T10:00:00Z".to_string(),
            reasons: vec![PublicationOutputStaleReason::OutputChanged],
        }
    );
}

#[test]
fn epub_payload_match_ignores_reader_metadata_rewrites_but_detects_content_change() {
    let current = snapshot("a");
    let stamp = stamp(current.clone(), output_with_payload("raw-build", "payload"));

    assert_eq!(
        evaluate_publication_output(
            &stamp,
            &current,
            PublicationOutputKind::Epub,
            &output_with_payload("raw-with-viewer-bookmarks", "payload")
        ),
        PublicationOutputStatus::Fresh {
            built_at: "2026-12-30T10:00:00Z".to_string()
        }
    );
    assert_eq!(
        evaluate_publication_output(
            &stamp,
            &current,
            PublicationOutputKind::Epub,
            &output_with_payload("raw-with-viewer-bookmarks", "changed payload")
        ),
        PublicationOutputStatus::Outdated {
            built_at: "2026-12-30T10:00:00Z".to_string(),
            reasons: vec![PublicationOutputStaleReason::OutputChanged],
        }
    );
    assert_eq!(
        evaluate_publication_output(
            &stamp,
            &current,
            PublicationOutputKind::Epub,
            &output("raw-build")
        ),
        PublicationOutputStatus::Outdated {
            built_at: "2026-12-30T10:00:00Z".to_string(),
            reasons: vec![PublicationOutputStaleReason::OutputChanged],
        }
    );
}

#[test]
fn legacy_stamps_without_epub_payload_compare_raw_output_bytes() {
    let current = snapshot("a");
    let stamp = stamp(current.clone(), output("raw-build"));

    assert_eq!(
        evaluate_publication_output(
            &stamp,
            &current,
            PublicationOutputKind::Epub,
            &output_with_payload("raw-build", "new payload")
        ),
        PublicationOutputStatus::Fresh {
            built_at: "2026-12-30T10:00:00Z".to_string()
        }
    );
    assert_eq!(
        evaluate_publication_output(
            &stamp,
            &current,
            PublicationOutputKind::Epub,
            &output("raw-with-bookmarks")
        ),
        PublicationOutputStatus::Outdated {
            built_at: "2026-12-30T10:00:00Z".to_string(),
            reasons: vec![PublicationOutputStaleReason::OutputChanged],
        }
    );
}

#[test]
fn status_serializes_with_a_tagged_state() {
    let value = serde_json::to_value(PublicationOutputStatus::Outdated {
        built_at: "2026-12-30T10:00:00Z".to_string(),
        reasons: vec![PublicationOutputStaleReason::ManuscriptChanged],
    })
    .unwrap();

    assert_eq!(
        value,
        serde_json::json!({
            "state": "outdated",
            "built_at": "2026-12-30T10:00:00Z",
            "reasons": ["manuscript_changed"],
        })
    );
    assert_eq!(
        serde_json::to_value(PublicationOutputStatus::Unknown).unwrap(),
        serde_json::json!({ "state": "unknown" })
    );
}
