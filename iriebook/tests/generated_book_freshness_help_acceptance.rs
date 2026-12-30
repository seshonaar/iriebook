//! Independent acceptance for the generated-book-freshness contract docs and
//! the authoring-guide entry.

use std::fs;
use std::path::Path;

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn authoring_guide_explains_fresh_outdated_and_unknown_output_links() {
    let html = iriebook::engines::help::render_authoring_guide();
    for expected in [
        "Check whether generated books match current sources",
        "Book detail toolbar output links: normal link color is fresh, amber with a warning icon is outdated (hover shows why), and muted with a help icon is an older build with no record; rebuild to make it fresh",
    ] {
        assert!(
            html.contains(expected),
            "authoring guide must document {expected:?}"
        );
    }
}

#[test]
fn freshness_contract_docs_pin_states_inputs_stamps_and_toolbar_behavior() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let freshness = fs::read_to_string(root.join("docs/generated-book-freshness.md"))
        .expect("read docs/generated-book-freshness.md");
    let freshness = collapsed(&freshness);
    for expected in [
        "# Generated book freshness",
        "lists generated EPUB, PDF, and AZW3 artifacts under `yard/`",
        "Freshness hashing runs on a background blocking worker when book details load",
        "The detail panel opens immediately and applies output statuses when the check finishes, so hashing never blocks the UI",
        "**Fresh**: the artifact matches the current build inputs and its own recorded bytes",
        "The link keeps the normal link color; its tooltip shows **Up to date** and the build time",
        "For EPUB, the comparison uses the canonical publication archive payload, so opening a book in a reader that adds its own metadata (such as Calibre's `META-INF/calibre_bookmarks.txt`) does not mark it modified",
        "**Outdated**: at least one input changed after the build, or the output file was replaced/modified",
        "The link is amber/orange with a small warning icon; the tooltip lists every reason and the build time",
        "**Unknown**: no valid build record exists, such as an artifact generated before this feature or a corrupted/unsupported stamp",
        "The link is muted with a small help icon and the tooltip asks for a rebuild to verify",
        "States are computed per link, so an EPUB can be fresh while a profile PDF is outdated",
        "Freshness compares content hashes, never file timestamps and never Git revision",
        "manuscript text",
        "effective metadata, publication identity, and resolved language selection",
        "`cover.jpg` plus the **Embed cover** option",
        "`content-images.yaml` and every regular file under `images/`",
        "effective replacement rules from `config.json`",
        "`copyright.txt`",
        "the selected profile's effective PDF profile document",
        "the generator identity",
        "the generated output file's bytes and SHA-256",
        "the generated output file's bytes and SHA-256, plus for EPUB a canonical SHA-256 over the publication archive members",
        "EPUB publication payload fingerprints hash each member's name and uncompressed bytes in sorted order, ignoring directory entries and the reader-only `META-INF/calibre_bookmarks.txt` file that Calibre's ebook viewer adds for reading positions",
        "Reordering, recompressing, or adding that reader metadata does not mark the EPUB outdated; changing any publication member still does",
        "Stamps written before this payload field existed remain valid and compare the raw output bytes, so an EPUB already modified before its stamp is updated needs one rebuild to record the payload fingerprint",
        "The PDF profile only affects PDF artifacts; changing it leaves EPUB and AZW3 fresh",
        "Changing the cover file only affects outputs when cover embedding is on for both the recorded and current build; changing the **Embed cover** setting itself always makes the artifact outdated",
        "The Git revision is not stored or compared, even though copyright pages may print a revision line; that line alone does not mark an artifact outdated",
        "yard/.<artifact filename>.iriebook-build.json",
        "The stamp is schema-versioned and records the input snapshot, the build timestamp, and the output fingerprint",
        "EPUB stamps also record the canonical publication payload fingerprint as an optional field; older stamps without it still compare raw output bytes",
        "Missing, corrupt, or unsupported stamps produce **Unknown**",
        "A stamp write failure is reported in publication command output and does not fail a publication that already wrote its artifact",
    ] {
        assert!(
            freshness.contains(expected),
            "docs/generated-book-freshness.md must document {expected:?}"
        );
    }

    let toolbar = fs::read_to_string(root.join("docs/book-detail-toolbar.md"))
        .expect("read docs/book-detail-toolbar.md");
    let toolbar = collapsed(&toolbar);
    for expected in [
        "Output links are listed directly, without a **View Book** label",
        "Each link shows its generated freshness state: normal link color for fresh, amber/orange with a warning icon for outdated, and muted with a help icon for unknown legacy builds; the tooltip lists stale reasons and the build time",
        "See `docs/generated-book-freshness.md`",
    ] {
        assert!(
            toolbar.contains(expected),
            "docs/book-detail-toolbar.md must document {expected:?}"
        );
    }
}
