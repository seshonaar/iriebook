use super::CoverMergeFields;
use crate::utilities::types::BookMetadata;

#[test]
fn maps_edition_metadata_to_merge_fields_with_explicit_optional_values() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        belongs_to_collection: Some("Synthetic Series".to_string()),
        group_position: Some(3),
        ..BookMetadata::default()
    };

    let fields = CoverMergeFields::from_metadata(&metadata, Some("A blurb.".to_string()));
    assert_eq!(fields.title, "Synthetic Title");
    assert_eq!(fields.author, "Synthetic Author");
    assert_eq!(fields.series.as_deref(), Some("Synthetic Series"));
    assert_eq!(fields.volume.as_deref(), Some("3"));
    assert_eq!(fields.blurb.as_deref(), Some("A blurb."));
    assert!(fields.validate().is_ok());
}

#[test]
fn mapping_leaves_optional_values_empty_and_refuses_required_ones() {
    let metadata = BookMetadata {
        title: "Synthetic Title".to_string(),
        author: "Synthetic Author".to_string(),
        ..BookMetadata::default()
    };
    let fields = CoverMergeFields::from_metadata(&metadata, None);
    assert!(fields.series.is_none());
    assert!(fields.volume.is_none());
    assert!(fields.blurb.is_none());

    assert!(CoverMergeFields::new("", "Author").validate().is_err());
    assert!(CoverMergeFields::new("Title", "").validate().is_err());
}
