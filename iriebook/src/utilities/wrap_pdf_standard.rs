//! One owner for the print-wrap PDF standard vocabulary.
//!
//! The adapter asks DesignCraft for `cli_token()` and records
//! `snapshot_key()` in the export snapshot. DesignCraft reports a human label
//! (`PDF/X-1a:2003`); `matches_reported` ties that back to the same token so a
//! returned artifact cannot be recorded under a standard nobody requested.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrapPdfStandard {
    PdfX1a,
}

impl WrapPdfStandard {
    pub const CURRENT: Self = Self::PdfX1a;

    /// Token passed to `file.exportPdf` and `validate-pdf`.
    pub const fn cli_token(self) -> &'static str {
        match self {
            Self::PdfX1a => "x1a",
        }
    }

    /// Stable key recorded in the export snapshot.
    pub const fn snapshot_key(self) -> &'static str {
        match self {
            Self::PdfX1a => "pdf_x_1a",
        }
    }

    /// Human label DesignCraft reports for the artifact.
    pub const fn reported_label(self) -> &'static str {
        match self {
            Self::PdfX1a => "PDF/X-1a:2003",
        }
    }

    /// True when `reported` names this standard. Only the X-1a labels count:
    /// base PDF/X-1 does not carry the CMYK/spot-only restriction.
    pub fn matches_reported(self, reported: &str) -> bool {
        let reported = reported.trim();
        match self {
            Self::PdfX1a => matches!(reported, "PDF/X-1a:2003" | "PDF/X-1a"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tokens_are_the_print_wrap_contract() {
        assert_eq!(WrapPdfStandard::CURRENT.cli_token(), "x1a");
        assert_eq!(WrapPdfStandard::CURRENT.snapshot_key(), "pdf_x_1a");
        assert_eq!(
            WrapPdfStandard::CURRENT.reported_label(),
            "PDF/X-1a:2003"
        );
    }

    #[test]
    fn only_the_pdfx1a_labels_match() {
        assert!(WrapPdfStandard::CURRENT.matches_reported("PDF/X-1a:2003"));
        assert!(WrapPdfStandard::CURRENT.matches_reported("PDF/X-1a"));
        assert!(!WrapPdfStandard::CURRENT.matches_reported("PDF/X-1:2003"));
        assert!(!WrapPdfStandard::CURRENT.matches_reported("PDF/X-1"));
        assert!(!WrapPdfStandard::CURRENT.matches_reported("PDF/X-4"));
        assert!(!WrapPdfStandard::CURRENT.matches_reported("PDF/X-1a:2001"));
    }
}
