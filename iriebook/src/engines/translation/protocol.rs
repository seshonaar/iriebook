//! The passage-frame contract shared by the prompt producer and the validator.
//!
//! One home for the syntax: the prompt writes frames with these constructors and the
//! validator parses with the same constants, so a drift cannot present as "the model
//! ignored our instructions" while the bug is in our own seam.

pub const PASSAGE_OPEN: &str = "<<<PASSAGE ";
pub const PASSAGE_CLOSE: &str = "<<<END PASSAGE ";
pub const FRAME_END: &str = ">>>";

/// Opening marker for passage `index` (one-based within a batch).
pub fn open(index: u32) -> String {
    format!("{PASSAGE_OPEN}{index}{FRAME_END}")
}

/// Closing marker for passage `index`.
pub fn close(index: u32) -> String {
    format!("{PASSAGE_CLOSE}{index}{FRAME_END}")
}

/// The marker text as it must be described to a model.
pub fn described() -> String {
    format!("{PASSAGE_OPEN}n{FRAME_END} and {PASSAGE_CLOSE}n{FRAME_END}")
}

/// `(passage index, body)` pairs in the order they appeared. Malformed frames are skipped;
/// validation owns the coverage verdict, while assembly only reads what a completed,
/// validated operation stored.
pub(crate) fn parse_frames(text: &str) -> Vec<(u32, &str)> {
    let mut frames = Vec::new();
    let mut cursor = 0usize;
    while let Some(open_at) = text[cursor..].find(PASSAGE_OPEN) {
        let open_at = cursor + open_at;
        let number_start = open_at + PASSAGE_OPEN.len();
        let Some(number_end) = text[number_start..].find(FRAME_END) else {
            break;
        };
        let number_end = number_start + number_end;
        let Ok(index) = text[number_start..number_end].trim().parse::<u32>() else {
            cursor = number_end;
            continue;
        };
        let body_start = number_end + FRAME_END.len();
        let close_marker = close(index);
        let Some(body_end) = text[body_start..].find(&close_marker) else {
            cursor = body_start;
            continue;
        };
        frames.push((index, &text[body_start..body_start + body_end]));
        cursor = body_start + body_end + close_marker.len();
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_round_trip_through_one_home() {
        assert_eq!(open(3), "<<<PASSAGE 3>>>");
        assert_eq!(close(3), "<<<END PASSAGE 3>>>");
        assert!(described().contains(&format!("{PASSAGE_OPEN}n{FRAME_END}")));
        assert!(described().contains(&format!("{PASSAGE_CLOSE}n{FRAME_END}")));
    }

    #[test]
    fn frames_are_read_as_bodies_in_order() {
        let response = format!(
            "{}\nPrima traducere.\n{}\n{}\nA doua traducere.\n{}\n",
            open(1),
            close(1),
            open(2),
            close(2),
        );
        let frames = parse_frames(&response);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0], (1, "\nPrima traducere.\n"));
        assert_eq!(frames[1], (2, "\nA doua traducere.\n"));
    }

    #[test]
    fn malformed_frames_are_skipped_for_validation_to_explain() {
        assert!(parse_frames("No frames here.").is_empty());
        assert!(parse_frames("<<<PASSAGE nope>>>\ntext\n<<<END PASSAGE nope>>>").is_empty());
        assert!(parse_frames("<<<PASSAGE 1>>>\nno close").is_empty());
    }
}
