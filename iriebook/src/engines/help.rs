//! Authoring guide rendering
//!
//! Serves the bundled `assets/authoring-guide.html` as a self-contained HTML
//! document for display in the user's default browser. Magic numbers that the
//! prose references (scene-break threshold, fuzzy-prefix edit distance, ...) are
//! interpolated from the engine's own `pub const`s so the guide can never drift
//! out of sync with the rules it describes.

use crate::engines::text_processing::markdown_transform::{
    CHUNKY_PARAGRAPH_THRESHOLD, FUZZY_PREFIX_MAX_EDIT_DISTANCE,
};

/// The raw bundled HTML, compiled into the binary.
const AUTHORING_GUIDE_HTML: &str = include_str!("../../assets/authoring-guide.html");

/// Token → value pairs surfaced from code so the guide never drifts.
///
/// Add an entry here whenever the prose references a tunable constant. The token
/// must appear in `assets/authoring-guide.html` as `{{TOKEN}}`.
fn interpolation_map() -> Vec<(&'static str, String)> {
    vec![
        (
            "CHUNKY_PARAGRAPH_THRESHOLD",
            CHUNKY_PARAGRAPH_THRESHOLD.to_string(),
        ),
        (
            "FUZZY_PREFIX_MAX_EDIT_DISTANCE",
            FUZZY_PREFIX_MAX_EDIT_DISTANCE.to_string(),
        ),
    ]
}

/// Replace every `{{TOKEN}}` placeholder in `html` with its code-derived value.
fn interpolate(html: &str) -> String {
    let mut out = html.to_string();
    for (token, value) in interpolation_map() {
        let placeholder = format!("{{{{{token}}}}}");
        out = out.replace(&placeholder, &value);
    }
    out
}

/// The fully interpolated authoring guide as self-contained HTML.
pub fn authoring_guide_html() -> String {
    interpolate(AUTHORING_GUIDE_HTML)
}

/// The authoring guide as a self-contained HTML document (for the browser).
pub fn render_authoring_guide() -> String {
    authoring_guide_html()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolate_replaces_known_tokens() {
        let input = "Scene breaks need {{CHUNKY_PARAGRAPH_THRESHOLD}} lines, typos allow \
             edit distance {{FUZZY_PREFIX_MAX_EDIT_DISTANCE}}.";
        let out = interpolate(input);
        assert!(!out.contains("{{"), "unresolved token left behind: {out}");
        assert!(out.contains("need 10 lines"));
        assert!(out.contains("edit distance 2."));
    }

    #[test]
    fn render_authoring_guide_serves_complete_html() {
        let html = render_authoring_guide();
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<title>IrieBook Authoring Guide</title>"));
        assert!(html.contains("<body"));
    }

    #[test]
    fn bundled_guide_contains_rendered_examples() {
        let html = render_authoring_guide();
        assert!(html.contains("rendering-example"));
        assert!(html.contains("<p class=\"ebook-scene-break\">❦</p>"));
        assert!(html.contains("<section class=\"ebook-page dedication-page\""));
    }

    #[test]
    fn bundled_guide_has_no_unresolved_tokens() {
        // Every token we promise to interpolate must actually be resolved in the
        // rendered guide. Lowercase {{mustache}} placeholders that document the
        // previous-books template syntax are legitimate prose, not our tokens.
        let rendered = authoring_guide_html();
        for (token, _) in interpolation_map() {
            let placeholder = format!("{{{{{token}}}}}");
            assert!(
                !rendered.contains(&placeholder),
                "authoring-guide.html contains unresolved token {placeholder}"
            );
        }
    }

    #[test]
    fn bundled_guide_loads_without_panic() {
        let html = render_authoring_guide();
        assert!(html.len() > 200);
    }

    #[test]
    fn bundled_guide_covers_translation_editions() {
        let html = render_authoring_guide();
        assert!(html.contains("id=\"translation-editions\""));
        assert!(html.contains("Translation editions"));
        assert!(html.contains("Create translation edition"));
        assert!(html.contains("Accept chapter"));
        assert!(html.contains("Metadata chapter"));
        assert!(html.contains("Auto-translate"));
        assert!(html.contains("Source freshness"));
    }

    #[test]
    fn bundled_guide_explains_metadata_ai_drafts_are_reviewed() {
        let html = render_authoring_guide();
        assert!(html.contains("A metadata draft is always saved for review"));
        assert!(html.contains("never accepted automatically"));
        assert!(html.contains("the Metadata chapter is the exception"));
        assert!(html.contains("never auto-accepted"));
    }

    #[test]
    fn bundled_guide_explains_manual_translation_guidance() {
        let html = render_authoring_guide();
        assert!(html.contains("Manual translation guidance"));
        assert!(html.contains("<strong>Edition guidance</strong> (shown first)"));
        assert!(html.contains("<strong>Book guidance</strong>"));
        assert!(html.contains("never generated or rewritten by AI"));
        assert!(html.contains("translation, review and source-update prompts"));
        assert!(html.contains("passed verbatim"));
        assert!(html.contains("refuses a stale save"));
        assert!(html.contains("saving an empty field removes that guidance"));
        assert!(!html.contains("for reusable terminology and notes"));
    }

    #[test]
    fn bundled_guide_covers_cover_design() {
        let html = render_authoring_guide();
        assert!(html.contains("id=\"cover-design\""));
        assert!(html.contains("Cover designs"));
        assert!(html.contains("Preview ebook front"));
        assert!(html.contains("Use as ebook cover"));
        assert!(html.contains("Draft2Digital"));
        assert!(html.contains("Bookbite"));
    }

    #[test]
    fn bundled_guide_explains_the_cover_spine() {
        let html = render_authoring_guide();
        assert!(html.contains("the spine carries the author, the volume line, and the title"));
        assert!(html.contains("SideVolume: IV"));
        assert!(html.contains("Volume: CARTEA XVII"));
        assert!(html.contains("same treatment as its front-cover counterpart"));
    }

    #[test]
    fn bundled_guide_documents_the_isbn_barcode() {
        let html = render_authoring_guide();
        assert!(html.contains("ISBN barcode"));
        assert!(html.contains("ISBN-10 and ISBN-13"));
        assert!(html.contains("never appears on the ebook front"));
        assert!(html.contains("ISBNBarcode"));
        assert!(html.contains("missing or invalid ISBN"));
    }

    #[test]
    fn bundled_guide_documents_blurb_alignment_tags() {
        let html = render_authoring_guide();
        for tag in ["[left]", "[center]", "[right]", "[justify]"] {
            assert!(html.contains(tag), "blurb help is missing {tag}: {html}");
        }
        assert!(html.contains("**bold**"));
        assert!(html.contains("*italic*"));
        assert!(html.contains("font-size"));
        assert!(html.contains("text-transform"));
        assert!(html.contains("color: #fbc83c"));
        assert!(html.contains("justified by default") || html.contains("justified"));
        assert!(html.contains("rich-text markup enabled by default"));
        assert!(html.contains("Formatting is per cover field"));
        assert!(html.contains("style.text-transform"));
    }
}
