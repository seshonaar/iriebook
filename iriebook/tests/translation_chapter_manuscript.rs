//! Opt-in, read-only validation against a local manuscript. No private book text is
//! copied into fixtures, logs, snapshots, or the repository.

use iriebook::engines::translation::chapters::{detect_sections, reconcile_sections};
use iriebook::utilities::translation_chapters::{ChapterId, ChapterRecord, SectionKind};

#[test]
#[ignore = "requires IRIEBOOK_TRANSLATION_SOURCE pointing to a local Markdown manuscript"]
fn local_manuscript_structure_and_identity_round_trip() {
    let path = std::env::var_os("IRIEBOOK_TRANSLATION_SOURCE")
        .expect("Set IRIEBOOK_TRANSLATION_SOURCE to the manuscript path");
    let bytes_before = std::fs::read(&path).unwrap();
    let text = std::str::from_utf8(&bytes_before).unwrap();
    let sections = detect_sections(text).unwrap();
    let records: Vec<_> = sections
        .iter()
        .map(|section| ChapterRecord {
            id: ChapterId::new(),
            kind: section.kind,
            heading: section.heading.clone(),
            source: text[section.range.clone()].to_owned(),
            body: text[section.body_range.clone()].to_owned(),
        })
        .collect();
    let reconstructed: String = records.iter().map(|r| r.source.as_str()).collect();
    assert_eq!(reconstructed, text);
    let result = reconcile_sections(&records, text).unwrap();
    assert!(result.unresolved_previous.is_empty());
    assert!(result.unresolved_sections.is_empty());
    assert_eq!(result.chapters.len(), records.len());
    for (chapter, record) in result.chapters.iter().zip(&records) {
        assert_eq!(chapter.id, record.id);
    }
    // Rename and swap two real chapters in memory only; preserve the source file.
    let movable: Vec<_> = sections
        .iter()
        .enumerate()
        .filter(|(_, section)| section.kind == SectionKind::Chapter)
        .map(|(index, _)| index)
        .take(2)
        .collect();
    assert_eq!(
        movable.len(),
        2,
        "Select a manuscript with at least two H2 chapters"
    );
    let mut order: Vec<_> = (0..records.len()).collect();
    order.swap(movable[0], movable[1]);
    let mut changed = String::new();
    for index in &order {
        if *index == movable[0] {
            changed.push_str("## Renamed for read-only validation\n");
            changed.push_str(&records[*index].body);
        } else {
            changed.push_str(&records[*index].source);
        }
    }
    let reconciled = reconcile_sections(&records, &changed).unwrap();
    assert!(reconciled.unresolved_previous.is_empty());
    assert!(reconciled.unresolved_sections.is_empty());
    for (chapter, index) in reconciled.chapters.iter().zip(&order) {
        assert_eq!(chapter.id, records[*index].id);
    }
    assert_eq!(std::fs::read(&path).unwrap(), bytes_before);
    println!(
        "Read-only validation: {} bytes, {} sections ({} H2 chapters, {} opening sections); lossless partition and rename/reorder identity passed",
        text.len(),
        sections.len(),
        sections
            .iter()
            .filter(|s| s.kind == SectionKind::Chapter)
            .count(),
        sections
            .iter()
            .filter(|s| s.kind == SectionKind::Opening)
            .count(),
    );
}
