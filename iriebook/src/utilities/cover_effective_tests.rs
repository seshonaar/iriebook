use super::*;

#[test]
fn book_root_cover_is_effective() {
    let projection = project_effective_cover(CoverPrecedenceFacts {
        book_root_cover_exists: true,
    });

    assert_eq!(projection.effective_cover, EffectiveEbookCover::BookRoot);
}

#[test]
fn absent_book_root_cover_is_none() {
    let projection = project_effective_cover(CoverPrecedenceFacts {
        book_root_cover_exists: false,
    });

    assert_eq!(projection.effective_cover, EffectiveEbookCover::None);
}
