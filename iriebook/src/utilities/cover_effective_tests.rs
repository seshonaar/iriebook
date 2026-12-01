use super::*;

#[test]
fn book_root_cover_is_effective_even_when_legacy_artwork_exists() {
    let projection = project_effective_cover(CoverPrecedenceFacts {
        book_root_cover_exists: true,
        legacy_profile_artwork_exists: true,
    });

    assert_eq!(projection.effective_cover, EffectiveEbookCover::BookRoot);
    assert_eq!(
        projection.legacy_profile_artwork,
        LegacyProfileArtwork::Present
    );
}

#[test]
fn legacy_profile_artwork_is_labelled_without_becoming_effective() {
    let projection = project_effective_cover(CoverPrecedenceFacts {
        book_root_cover_exists: false,
        legacy_profile_artwork_exists: true,
    });

    assert_eq!(projection.effective_cover, EffectiveEbookCover::None);
    assert_eq!(
        projection.legacy_profile_artwork,
        LegacyProfileArtwork::Present
    );
}

#[test]
fn absent_artwork_reports_both_absences() {
    let projection = project_effective_cover(CoverPrecedenceFacts {
        book_root_cover_exists: false,
        legacy_profile_artwork_exists: false,
    });

    assert_eq!(projection.effective_cover, EffectiveEbookCover::None);
    assert_eq!(
        projection.legacy_profile_artwork,
        LegacyProfileArtwork::Absent
    );
}
