use super::*;

fn framed(index: u32, body: &str) -> String {
    format!("<<<PASSAGE {index}>>>\n{body}\n<<<END PASSAGE {index}>>>\n")
}

#[test]
fn passages_from_one_batch_become_blank_line_separated_markdown() {
    let response = framed(1, "Primul paragraf.") + &framed(2, "Al doilea paragraf.");
    let text = assemble_batches([(0, response.as_str())]).unwrap();
    assert_eq!(text, "Primul paragraf.\n\nAl doilea paragraf.\n");
}

#[test]
fn batches_are_assembled_in_plan_order_even_when_handed_over_out_of_order() {
    let first = framed(1, "First batch.");
    let second = framed(1, "Second batch.");
    let text = assemble_batches([(1, second.as_str()), (0, first.as_str())]).unwrap();
    assert_eq!(text, "First batch.\n\nSecond batch.\n");
}

#[test]
fn frames_within_a_batch_are_assembled_in_passage_order() {
    let response = framed(2, "Second.") + &framed(1, "First.");
    let text = assemble_batches([(0, response.as_str())]).unwrap();
    assert_eq!(text, "First.\n\nSecond.\n");
}

#[test]
fn surrounding_newlines_are_trimmed_but_markdown_structure_is_preserved() {
    let response = framed(1, "\n## Heading\n\nline with hard break  \nnext line\n\n");
    let text = assemble_batches([(0, response.as_str())]).unwrap();
    assert_eq!(text, "## Heading\n\nline with hard break  \nnext line\n");
}

#[test]
fn an_output_without_frames_is_refused_rather_than_shown_as_a_translation() {
    let error = assemble_batches([(0, "No passage frames here.")]).unwrap_err();
    assert!(format!("{error:#}").contains("no passage frames"));
}

#[test]
fn empty_frame_bodies_are_not_promoted_to_chapter_text() {
    let response = framed(1, "   ");
    let error = assemble_batches([(0, response.as_str())]).unwrap_err();
    assert!(format!("{error:#}").contains("no usable text"));
}
