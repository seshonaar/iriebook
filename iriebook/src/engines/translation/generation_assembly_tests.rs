use super::{super::context_budget::passages, *};

fn framed(index: u32, body: &str) -> String {
    format!("<<<PASSAGE {index}>>>\n{body}\n<<<END PASSAGE {index}>>>\n")
}

#[test]
fn restores_scene_breaks_across_batches_and_discards_model_spacing_inside_passages() {
    let source = passages("First.\r\nSecond.\r\n\r\n\r\n\r\nThird.");
    let first = framed(1, "\nPrimul.  \n\nAl doilea.\n\n");
    let blank = framed(1, "");
    let last = framed(1, "Al treilea.");
    let text = assemble_batches([
        (2, &source[2..], last.as_str()),
        (0, &source[..1], first.as_str()),
        (1, &source[1..2], blank.as_str()),
    ])
    .unwrap();
    assert_eq!(text, "Primul.  \r\nAl doilea.\r\n\r\n\r\n\r\nAl treilea.");
}

#[test]
fn restores_source_whitespace_within_a_passage() {
    let source = passages("## Heading\n \t\nIndented line\n");
    let response = framed(1, "## Titlu\n    Linie");
    let text = assemble_batches([(0, source.as_slice(), response.as_str())]).unwrap();
    assert_eq!(text, "## Titlu\n \t\n    Linie\n");
}

#[test]
fn frames_within_a_batch_are_assembled_in_passage_order() {
    let source = passages("Before.\n\nAfter.\n");
    let response = framed(2, "Second.") + &framed(1, "First.");
    let text = assemble_batches([(0, source.as_slice(), response.as_str())]).unwrap();
    assert_eq!(text, "First.\n\nSecond.\n");
}

#[test]
fn refuses_to_guess_where_breaks_go_if_the_model_splits_or_merges_lines() {
    let source = passages("First.\nSecond.\n");
    for body in ["Merged.", "First.\nSplit.\nSecond.", "   "] {
        let response = framed(1, body);
        let error = assemble_batches([(0, source.as_slice(), response.as_str())]).unwrap_err();
        assert!(error.to_string().contains("paragraph count differs"));
    }
}

#[test]
fn output_without_frames_is_refused() {
    let source = passages("Source.");
    let error = assemble_batches([(0, source.as_slice(), "No passage frames here.")]).unwrap_err();
    assert!(error.to_string().contains("no passage frames"));
}
