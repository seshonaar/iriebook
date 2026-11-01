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
}
