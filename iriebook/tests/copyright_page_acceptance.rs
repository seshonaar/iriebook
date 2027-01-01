//! Real-Pandoc/LaTeX acceptance for Markdown copyright pages.

use iriebook::engines::{
    analysis::word_analyzer::WordAnalyzer,
    text_processing::{
        markdown_transform::MarkdownTransformer, quote_fixer::QuoteFixer,
        whitespace_trimmer::WhitespaceTrimmer, word_replacement::WordReplacer,
    },
    validation::validator::Validator,
};
use iriebook::managers::ebook_publication::{EbookPublicationManager, PublishArgs};
use iriebook::resource_access::file;
use iriebook::resource_access::pandoc::PandocConverter;
use iriebook::resource_access::translation_store::TranslationStore;
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::{
    CopyrightRenderingConfig, PdfPageProfile, PdfProfileDocument, PublicationOptions,
};
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;

const COPYRIGHT: &str = "\
No part of this synthetic publication may be reproduced,
distributed, or transmitted in any form without the prior
written permission of the author.

This is a work of fiction. Names, characters, places, and incidents are either products of the imagination or are used fictitiously.

**Ebook edition** — *first printing*

- Reading copy
- Not for resale

HTML break<br />after break.
";

fn manager(workspace: PathBuf) -> EbookPublicationManager {
    EbookPublicationManager::new(
        Arc::new(Validator),
        Arc::new(QuoteFixer),
        Arc::new(WhitespaceTrimmer),
        Arc::new(WordAnalyzer),
        Arc::new(MarkdownTransformer),
        Arc::new(WordReplacer::new()),
        iriebook::engines::default_image_reference_validator(),
        Arc::new(PandocConverter),
        Arc::new(CalibreConverter),
        Arc::new(ZipArchiver),
        Arc::new(GitClient),
        Arc::new(WorkspaceSeriesCandidateProvider::new(workspace)),
    )
}

fn collapse_ws(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn assert_order(text: &str, markers: &[&str]) {
    let mut cursor = 0;
    for marker in markers {
        let Some(found) = text[cursor..].find(marker) else {
            panic!("missing {marker:?} after byte {cursor} in order:\n{text}");
        };
        cursor += found + marker.len();
    }
}

fn run_git(dir: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> String {
    let mut command = Command::new("git");
    command
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn commit_fixture(dir: &Path) -> (String, String) {
    run_git(dir, &["init", "--quiet"], &[]);
    run_git(dir, &["add", "."], &[]);
    run_git(
        dir,
        &[
            "-c",
            "user.name=Synthetic Author",
            "-c",
            "user.email=synthetic@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--no-gpg-sign",
            "-m",
            "synthetic copyright fixture",
        ],
        &[
            ("GIT_AUTHOR_DATE", "2026-01-02T00:00:00Z"),
            ("GIT_COMMITTER_DATE", "2026-01-02T00:00:00Z"),
        ],
    );
    let full_hash = run_git(dir, &["rev-parse", "HEAD"], &[]);
    let short_hash = full_hash.trim().chars().take(6).collect::<String>();
    (short_hash, "2026-01-02".to_string())
}

fn write_profile(book: &Path, copyright: CopyrightRenderingConfig) {
    let mut document = PdfProfileDocument::from(PdfPageProfile::Draft2Digital.output_profile());
    assert_eq!(document.page.width, "5.5in");
    assert_eq!(document.page.height, "8.5in");
    document.render.enabled = true;
    document.render.font_family = "Liberation Serif".to_string();
    document.render.font_size = "11pt".to_string();
    document.render.line_spacing = 1.2;
    document.render.inner_margin = "2.2cm".to_string();
    document.render.outer_margin = "1.8cm".to_string();
    document.render.top_margin = "1.8cm".to_string();
    document.render.bottom_margin = "1.8cm".to_string();
    document.render.justified = true;
    document.render.pdf_engine = "xelatex".to_string();
    document.copyright = copyright;
    file::save_pdf_profile_document(book, PdfPageProfile::Draft2Digital, &document).unwrap();
}

fn publish_book(
    book: &Path,
    workspace: &Path,
    options: PublicationOptions,
) -> iriebook::managers::ebook_publication::PublicationResult {
    let context = publication_context::for_book(book, options).unwrap();
    let result = manager(workspace.to_path_buf())
        .publish(PublishArgs {
            context,
            output_path: None,
            enable_word_stats: false,
            enable_publishing: true,
            config_root: None,
            replace_pairs: None,
        })
        .unwrap();
    assert!(result.validation_passed, "{:?}", result.validation_error);
    result
}

fn read_epub(epub: &Path) -> Vec<(String, String)> {
    let file = fs::File::open(epub).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().to_string();
        if name.ends_with(".xhtml") || name.ends_with(".html") || name.ends_with(".opf") {
            let mut content = String::new();
            entry.read_to_string(&mut content).unwrap();
            entries.push((name, content));
        }
    }
    entries
}

fn epub_spine(entries: &[(String, String)]) -> Vec<(String, String)> {
    let by_path: HashMap<&str, &str> = entries
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_str()))
        .collect();
    let (opf_path, opf) = entries
        .iter()
        .find(|(name, _)| name.ends_with(".opf"))
        .expect("EPUB package document");
    let base = Path::new(opf_path).parent().unwrap_or(Path::new(""));

    let item_re = Regex::new(r#"<item\b[^>]*>"#).unwrap();
    let id_re = Regex::new(r#"\bid="([^"]+)""#).unwrap();
    let href_re = Regex::new(r#"\bhref="([^"]+)""#).unwrap();
    let mut manifest = HashMap::new();
    for tag in item_re.find_iter(opf) {
        let tag = tag.as_str();
        let Some(id) = id_re.captures(tag) else {
            continue;
        };
        let Some(href) = href_re.captures(tag) else {
            continue;
        };
        manifest.insert(id[1].to_string(), href[1].to_string());
    }

    let itemref_re = Regex::new(r#"<itemref\b[^>]*>"#).unwrap();
    let idref_re = Regex::new(r#"\bidref="([^"]+)""#).unwrap();
    let mut spine = Vec::new();
    for tag in itemref_re.find_iter(opf) {
        let Some(idref) = idref_re.captures(tag.as_str()) else {
            continue;
        };
        let href = manifest
            .get(&idref[1])
            .unwrap_or_else(|| panic!("spine itemref {:?} missing from manifest", &idref[1]));
        let joined = base.join(href);
        let path = joined.to_string_lossy().replace('\\', "/");
        if let Some(content) = by_path.get(path.as_str()) {
            spine.push((path, content.to_string()));
        }
    }
    assert!(!spine.is_empty(), "EPUB spine should list documents");
    spine
}

fn pdf_text_lines(pdf: &Path) -> Vec<String> {
    let output = Command::new("pdftotext")
        .args(["-layout", "-enc", "UTF-8"])
        .arg(pdf)
        .arg("-")
        .output()
        .expect("run pdftotext");
    assert!(
        output.status.success(),
        "pdftotext failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[derive(Debug)]
struct BboxLine {
    x_min: f64,
    y_min: f64,
    text: String,
}

fn pdf_copyright_bbox_lines(pdf: &Path, marker: &str) -> Vec<BboxLine> {
    let output = Command::new("pdftotext")
        .args(["-bbox-layout", "-enc", "UTF-8"])
        .arg(pdf)
        .arg("-")
        .output()
        .expect("run pdftotext -bbox-layout");
    assert!(
        output.status.success(),
        "pdftotext -bbox-layout failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let html = String::from_utf8(output.stdout).unwrap();
    let line_re = Regex::new(r#"(?s)<line\b([^>]*)>(.*?)</line>"#).unwrap();
    let x_min_re = Regex::new(r#"\bxMin="([0-9.]+)""#).unwrap();
    let y_min_re = Regex::new(r#"\byMin="([0-9.]+)""#).unwrap();
    let word_re = Regex::new(r#"(?s)<word\b[^>]*>(.*?)</word>"#).unwrap();

    for page in html.split("<page ").skip(1) {
        let mut lines = Vec::new();
        for capture in line_re.captures_iter(page) {
            let attributes = &capture[1];
            let x_min = x_min_re.captures(attributes).unwrap()[1]
                .parse::<f64>()
                .unwrap();
            let y_min = y_min_re.captures(attributes).unwrap()[1]
                .parse::<f64>()
                .unwrap();
            let words = word_re
                .captures_iter(&capture[2])
                .map(|word| word[1].to_string())
                .collect::<Vec<_>>()
                .join(" ");
            lines.push(BboxLine {
                x_min,
                y_min,
                text: words,
            });
        }
        if lines
            .iter()
            .any(|line| collapse_ws(&line.text).contains(marker))
        {
            return lines;
        }
    }
    panic!("no PDF page line contains {marker:?}");
}

#[test]
fn copyright_markdown_renders_and_pdf_paragraphs_have_visible_spacing() {
    let temp = TempDir::new().unwrap();
    let workspace = temp.path().join("workspace");
    let book_dir = workspace.join("book");
    fs::create_dir_all(&book_dir).unwrap();
    let book = book_dir.join("book.md");
    fs::write(
        &book,
        "# Synthetic Book\n\n## Chapter 1\n\nSynthetic manuscript body.\n",
    )
    .unwrap();
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: \"Synthetic Book\"\nauthor: \"Synthetic Author\"\nlanguage: en\nrights: \"All Rights Reserved\"\nidentifier:\n  - scheme: ISBN-13\n    text: \"978-0-00-000000-2\"\n---\n",
    )
    .unwrap();
    fs::write(book_dir.join("copyright.txt"), COPYRIGHT).unwrap();
    write_profile(&book, CopyrightRenderingConfig::Standard);
    let (short_hash, commit_date) = commit_fixture(&book_dir);

    let result = publish_book(
        &book,
        &workspace,
        PublicationOptions {
            embed_cover: false,
            epub: true,
            pdf: true,
            azw3: false,
            ..Default::default()
        },
    );

    let year = chrono::Utc::now().format("%Y").to_string();
    let fixed = fs::read_to_string(book_dir.join("irie/fixed.md")).unwrap();
    assert!(
        fixed.contains(COPYRIGHT),
        "copyright markdown block was changed:\n{fixed}"
    );
    assert!(
        !fixed.contains("No part of this synthetic publication may be reproduced,\n\ndistributed"),
        "single copyright newlines became paragraph breaks:\n{fixed}"
    );
    assert!(
        !fixed.contains("- Reading copy\n\n- Not for resale"),
        "copyright list items became loose:\n{fixed}"
    );

    let epub = result.epub_output_path.expect("expected EPUB");
    let entries = read_epub(&epub);
    let copyright_doc = entries
        .iter()
        .find(|(_, content)| content.contains("copyright-disclaimer"))
        .map(|(_, content)| content.as_str())
        .expect("EPUB copyright page");
    let normalized_doc = collapse_ws(copyright_doc);
    assert_order(
        &normalized_doc,
        &[
            "class=\"copyright-owner\"",
            "© ",
            &year,
            "Synthetic Author",
            "class=\"copyright-rights\"",
            "All Rights Reserved",
            "class=\"copyright-disclaimer\"",
            "ISBN-13: 978-0-00-000000-2",
            &format!("IrieBook revision: {short_hash} ({commit_date})"),
        ],
    );

    let disclaimer_start = normalized_doc
        .find("<div class=\"copyright-disclaimer\">")
        .expect("copyright disclaimer div");
    let disclaimer_end = normalized_doc[disclaimer_start..]
        .find("</div>")
        .expect("copyright disclaimer close")
        + disclaimer_start;
    let disclaimer = &normalized_doc[disclaimer_start..disclaimer_end];
    assert!(
        disclaimer.contains(
            "<p>No part of this synthetic publication may be reproduced, distributed, or transmitted in any form without the prior written permission of the author.</p>"
        ),
        "single source newlines did not join into one EPUB paragraph:\n{disclaimer}"
    );
    assert!(
        disclaimer.contains(
            "<p>This is a work of fiction. Names, characters, places, and incidents are either products of the imagination or are used fictitiously.</p>"
        ),
        "blank line did not create a separate EPUB paragraph:\n{disclaimer}"
    );
    assert!(
        disclaimer.contains("<p><strong>Ebook edition</strong> — <em>first printing</em></p>"),
        "inline bold/italic Markdown did not render in EPUB:\n{disclaimer}"
    );
    assert!(
        disclaimer.contains("<ul> <li>Reading copy</li> <li>Not for resale</li> </ul>"),
        "tight Markdown list did not render in EPUB:\n{disclaimer}"
    );
    assert!(
        !disclaimer.contains("<li><p>") && !disclaimer.contains("</p></li>"),
        "list items gained paragraph wrappers:\n{disclaimer}"
    );
    assert!(
        disclaimer.contains("<p>HTML break<br />after break.</p>"),
        "raw HTML br did not render in EPUB:\n{disclaimer}"
    );
    assert!(
        !copyright_doc.contains("Descrierea CIP"),
        "standard profile must not emit PDF-only CIP block in EPUB"
    );

    let pdf = result.pdf_output_path.expect("expected PDF");
    let lines = pdf_text_lines(&pdf);
    let text = collapse_ws(&lines.join("\n"));
    assert_order(
        &text,
        &[
            &format!("© {year} Synthetic Author"),
            "All Rights Reserved",
            "No part of this synthetic publication may be reproduced, distributed, or transmitted in any form without the prior written permission of the author.",
            "This is a work of fiction. Names, characters, places, and incidents are either products of the imagination or are used fictitiously.",
            "Ebook edition — first printing",
            "Reading copy",
            "Not for resale",
            "HTML breakafter break.",
            "ISBN-13: 978-0-00-000000-2",
            &format!("IrieBook revision: {short_hash} ({commit_date})"),
            "CHAPTER 1",
            "Synthetic manuscript body.",
        ],
    );
    assert!(
        !text.contains("**") && !text.contains("- Reading copy"),
        "PDF kept raw Markdown syntax:\n{text}"
    );

    let bbox_lines = pdf_copyright_bbox_lines(&pdf, "No part of this synthetic publication");
    let find_line = |needle: &str| {
        bbox_lines
            .iter()
            .position(|line| collapse_ws(&line.text).contains(needle))
            .unwrap_or_else(|| panic!("missing bbox line containing {needle:?}"))
    };
    let p1_start = find_line("No part of this synthetic publication");
    let p2_start = find_line("This is a work of fiction.");
    let p3_start = find_line("Ebook edition");
    let list_start = find_line("Reading copy");
    let list_second = find_line("Not for resale");
    let last_disclaimer_line = find_line("HTML breakafter break.");
    let isbn_line = find_line("ISBN-13: 978-0-00-000000-2");
    let revision_line = find_line(&format!("IrieBook revision: {short_hash} ({commit_date})"));
    assert!(
        p1_start + 1 < p2_start
            && p2_start + 1 < p3_start
            && p3_start + 1 == list_start
            && list_second + 1 == last_disclaimer_line
            && last_disclaimer_line + 1 == isbn_line
            && isbn_line + 1 == revision_line,
        "expected multi-line copyright paragraphs followed by generated ISBN and revision lines in bbox layout: {bbox_lines:#?}"
    );

    let pitches = |slice: &[BboxLine]| -> Vec<f64> {
        slice
            .windows(2)
            .map(|pair| pair[1].y_min - pair[0].y_min)
            .collect()
    };
    let p1_pitches = pitches(&bbox_lines[p1_start..p2_start]);
    let p2_pitches = pitches(&bbox_lines[p2_start..p3_start]);
    assert!(
        !p1_pitches.is_empty() && !p2_pitches.is_empty(),
        "both disclaimer paragraphs should wrap across multiple PDF lines"
    );
    let base_pitch = p1_pitches[0];
    for pitch in p1_pitches.iter().chain(p2_pitches.iter()) {
        assert!(
            (pitch - base_pitch).abs() < 0.5,
            "wrapped line pitch {pitch:.3} differs from normal line pitch {base_pitch:.3}: {bbox_lines:#?}"
        );
    }

    // 0.75em parskip at the disclaimer size adds ~7.5pt beyond the normal line
    // pitch; the superseded 0.5em spacing (~5pt excess) falls below this bound.
    let gap_p1_p2 = bbox_lines[p2_start].y_min - bbox_lines[p2_start - 1].y_min;
    let gap_p2_p3 = bbox_lines[p3_start].y_min - bbox_lines[p3_start - 1].y_min;
    for gap in [gap_p1_p2, gap_p2_p3] {
        let excess = gap - base_pitch;
        assert!(
            excess > 6.5 && excess < 8.0,
            "paragraph gap {gap:.3}pt should exceed the {base_pitch:.3}pt line pitch by the visible 0.75em parskip (~7.5pt); excess {excess:.3}pt"
        );
    }
    let list_pitch = bbox_lines[list_second].y_min - bbox_lines[list_start].y_min;
    assert!(
        (list_pitch - base_pitch).abs() < 0.5,
        "tight list items should use normal line pitch {base_pitch:.3}pt, got {list_pitch:.3}pt"
    );
    let gap_disclaimer_isbn = bbox_lines[isbn_line].y_min - bbox_lines[last_disclaimer_line].y_min;
    let gap_isbn_revision = bbox_lines[revision_line].y_min - bbox_lines[isbn_line].y_min;
    let disclaimer_paragraph_excess = gap_p1_p2 - base_pitch;
    for (label, gap) in [
        ("last disclaimer line to ISBN", gap_disclaimer_isbn),
        ("ISBN to IrieBook revision", gap_isbn_revision),
    ] {
        let excess = gap - base_pitch;
        assert!(
            excess > 6.5 && excess < 8.0,
            "{label} gap {gap:.3}pt should exceed the {base_pitch:.3}pt line pitch by the visible 0.75em parskip (~7.5pt); excess {excess:.3}pt"
        );
        assert!(
            (excess - disclaimer_paragraph_excess).abs() < 0.5,
            "{label} paragraph spacing excess {excess:.3}pt should match the disclaimer paragraph spacing excess {disclaimer_paragraph_excess:.3}pt"
        );
    }
    println!(
        "copyright PDF layout: line_pitch={base_pitch:.3}pt paragraph_gaps=({gap_p1_p2:.3}pt, {gap_p2_p3:.3}pt) generated_gaps=({gap_disclaimer_isbn:.3}pt, {gap_isbn_revision:.3}pt) list_pitch={list_pitch:.3}pt"
    );
}

#[test]
fn copyright_frontmatter_order_survives_previous_books_and_bnr_block() {
    let temp = TempDir::new().unwrap();
    let workspace = temp.path().join("workspace");
    let previous_dir = workspace.join("previous");
    let book_dir = workspace.join("current");
    fs::create_dir_all(&previous_dir).unwrap();
    fs::create_dir_all(&book_dir).unwrap();

    let previous_book = previous_dir.join("book.md");
    fs::write(&previous_book, "# Synthetic Prequel\n\nPrequel body.\n").unwrap();
    fs::write(
        previous_dir.join("metadata.yaml"),
        "---\ntitle: \"Synthetic Prequel\"\nauthor: \"Synthetic Author\"\nlanguage: en\nbelongs-to-collection: \"Synthetic Series\"\ngroup-position: 1\n---\n",
    )
    .unwrap();
    TranslationStore::initialize_source(&previous_book).unwrap();

    let book = book_dir.join("book.md");
    fs::write(
        &book,
        "# Synthetic Book\n\n## Chapter 1\n\n### Synthetic Subtitle\n\nSynthetic manuscript body.\n",
    )
    .unwrap();
    fs::write(
        book_dir.join("metadata.yaml"),
        "---\ntitle: \"Synthetic Book\"\nauthor: \"Synthetic Author\"\nlanguage: en\nrights: \"All Rights Reserved\"\nbelongs-to-collection: \"Synthetic Series\"\ngroup-position: 2\nidentifier:\n  - scheme: ISBN-13\n    text: \"978-0-00-000000-2\"\n---\n",
    )
    .unwrap();
    fs::write(book_dir.join("copyright.txt"), COPYRIGHT).unwrap();
    TranslationStore::initialize_source(&book).unwrap();
    write_profile(
        &book,
        CopyrightRenderingConfig::BibliotecaNationalaRomaniei {
            author_heading: "Synthetic, Author".to_string(),
            title: "Synthetic Book".to_string(),
            title_suffix: " / Synthetic Author. - Synthetic City : Synthetic Press, 2026"
                .to_string(),
            isbn: "978-0-00-000000-9".to_string(),
            catalog_number: "821.0".to_string(),
        },
    );
    let (short_hash, commit_date) = commit_fixture(&book_dir);

    let result = publish_book(
        &book,
        &workspace,
        PublicationOptions {
            embed_cover: false,
            epub: true,
            pdf: true,
            azw3: false,
            ..Default::default()
        },
    );

    let year = chrono::Utc::now().format("%Y").to_string();
    let fixed = fs::read_to_string(book_dir.join("irie/fixed.md")).unwrap();
    assert_order(
        &fixed,
        &[
            "class=\"copyright-owner\"",
            "class=\"copyright-rights\"",
            "class=\"copyright-disclaimer\"",
            "ISBN-13: 978-0-00-000000-2",
            &format!("IrieBook revision: {short_hash} ({commit_date})"),
            ".previous-books-page",
            "Synthetic Prequel",
            "Descrierea CIP a Bibliotecii Naționale a României",
            "# Chapter 1",
        ],
    );

    let epub = result.epub_output_path.expect("expected EPUB");
    let entries = read_epub(&epub);
    let spine = epub_spine(&entries);
    let spine_position = |needle: &str| {
        spine
            .iter()
            .position(|(_, content)| content.contains(needle))
            .unwrap_or_else(|| panic!("EPUB spine has no document containing {needle:?}"))
    };
    let copyright_pos = spine_position("copyright-disclaimer");
    let previous_pos = spine_position("Synthetic Prequel");
    let chapter_pos = spine_position("Synthetic manuscript body.");
    assert!(
        copyright_pos < previous_pos && previous_pos < chapter_pos,
        "EPUB spine order changed: copyright={copyright_pos} previous={previous_pos} chapter={chapter_pos}"
    );
    assert!(
        !spine
            .iter()
            .any(|(_, content)| content.contains("Descrierea CIP")),
        "raw LaTeX PDF-only CIP block must not leak into EPUB"
    );
    let epub_copyright = &spine[copyright_pos].1;
    assert_order(
        epub_copyright,
        &[
            "class=\"copyright-owner\"",
            &format!("© {year} Synthetic Author"),
            "class=\"copyright-rights\"",
            "All Rights Reserved",
            "class=\"copyright-disclaimer\"",
            "ISBN-13: 978-0-00-000000-2",
            &format!("IrieBook revision: {short_hash} ({commit_date})"),
        ],
    );
    let epub_chapter = collapse_ws(&spine[chapter_pos].1);
    assert!(
        epub_chapter.contains("<p class=\"subtitle\"> Synthetic Subtitle </p>"),
        "prior H2+H3 subtitle slice regressed in EPUB chapter:\n{epub_chapter}"
    );

    let pdf = result.pdf_output_path.expect("expected PDF");
    let text = collapse_ws(&pdf_text_lines(&pdf).join("\n"));
    assert_order(
        &text,
        &[
            &format!("© {year} Synthetic Author"),
            "All Rights Reserved",
            "No part of this synthetic publication may be reproduced, distributed, or transmitted in any form without the prior written permission of the author.",
            "This is a work of fiction. Names, characters, places, and incidents are either products of the imagination or are used fictitiously.",
            "Ebook edition — first printing",
            "Reading copy",
            "Not for resale",
            "HTML breakafter break.",
            "ISBN-13: 978-0-00-000000-2",
            &format!("IrieBook revision: {short_hash} ({commit_date})"),
            "Previous book",
            "Synthetic Prequel",
            "Descrierea CIP a Bibliotecii Naționale a României",
            "Synthetic, Author",
            "Synthetic Book",
            "Synthetic City : Synthetic Press, 2026",
            "ISBN 978-0-00-000000-9",
            "821.0",
            "Responsabilitatea pentru conținut",
            "CHAPTER 1",
            "Synthetic Subtitle",
            "Synthetic manuscript body.",
        ],
    );
    let bbox_lines = pdf_copyright_bbox_lines(&pdf, "No part of this synthetic publication");
    let find_line = |needle: &str| {
        bbox_lines
            .iter()
            .position(|line| collapse_ws(&line.text).contains(needle))
            .unwrap_or_else(|| panic!("missing bbox line containing {needle:?}"))
    };
    let disclaimer_start = find_line("No part of this synthetic publication");
    let disclaimer_second_line = find_line("or transmitted in any form");
    let base_pitch = bbox_lines[disclaimer_second_line].y_min - bbox_lines[disclaimer_start].y_min;
    let revision_line = find_line(&format!("IrieBook revision: {short_hash} ({commit_date})"));
    let previous_heading = find_line("Previous book");
    let first_previous = find_line("I. Synthetic Prequel");
    let cip_press = find_line("Synthetic Press, 2026");
    let cip_isbn = find_line("ISBN 978-0-00-000000-9");
    let cip_catalog = find_line("821.0");
    assert_eq!(
        cip_isbn,
        cip_press + 1,
        "CIP ISBN line should directly follow the publisher line: {bbox_lines:#?}"
    );
    assert_eq!(
        cip_catalog,
        cip_isbn + 1,
        "CIP catalog number should directly follow the ISBN line with no blank row: {bbox_lines:#?}"
    );
    let adjacent_cip_pitch = bbox_lines[cip_isbn].y_min - bbox_lines[cip_press].y_min;
    let catalog_pitch = bbox_lines[cip_catalog].y_min - bbox_lines[cip_isbn].y_min;
    assert!(
        bbox_lines[cip_catalog].y_min > bbox_lines[cip_isbn].y_min,
        "CIP catalog number should sit below the ISBN line: {bbox_lines:#?}"
    );
    assert!(
        (catalog_pitch - adjacent_cip_pitch).abs() < 0.5,
        "CIP catalog number line pitch {catalog_pitch:.3}pt should match adjacent CIP line pitch {adjacent_cip_pitch:.3}pt with no 1.2em blank row: {bbox_lines:#?}"
    );
    assert!(
        (bbox_lines[cip_catalog].x_min - bbox_lines[cip_isbn].x_min).abs() < 0.01,
        "CIP catalog number xMin {:.3} should share the ISBN line xMin {:.3} indent: {bbox_lines:#?}",
        bbox_lines[cip_catalog].x_min,
        bbox_lines[cip_isbn].x_min
    );
    let revision_to_previous = bbox_lines[previous_heading].y_min - bbox_lines[revision_line].y_min;
    assert!(
        (revision_to_previous - 2.0 * base_pitch).abs() < 0.5,
        "previous-books heading should keep the existing two-line-pitch separation after the copyright revision line: expected {:.3}pt, got {revision_to_previous:.3}pt",
        2.0 * base_pitch
    );
    let previous_item_pitch = bbox_lines[first_previous].y_min - bbox_lines[previous_heading].y_min;
    assert!(
        (previous_item_pitch - base_pitch).abs() < 0.5,
        "previous-books items should stay tight at the normal {base_pitch:.3}pt line pitch outside the copyright paragraph group, got {previous_item_pitch:.3}pt"
    );
    println!(
        "copyright frontmatter order verified: copyright -> previous books -> PDF CIP block -> H2/H3 subtitle -> manuscript; previous_books_layout heading_gap={revision_to_previous:.3}pt item_pitch={previous_item_pitch:.3}pt line_pitch={base_pitch:.3}pt; cip_catalog_layout isbn_to_catalog_pitch={catalog_pitch:.3}pt adjacent_cip_pitch={adjacent_cip_pitch:.3}pt x_min={:.3}pt",
        bbox_lines[cip_catalog].x_min
    );
}

#[test]
fn copyright_contract_docs_note_larger_pdf_paragraph_gap() {
    let docs_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/copyright-page.md");
    let docs = fs::read_to_string(&docs_path)
        .unwrap_or_else(|error| panic!("read {}: {error}", docs_path.display()));
    assert!(
        docs.contains("`\\parskip`"),
        "docs should name the PDF parskip setting:\n{docs}"
    );
    assert!(
        docs.contains("0.75em at the disclaimer font size"),
        "docs should document the 0.75em PDF disclaimer paragraph gap:\n{docs}"
    );
    assert!(
        !docs.contains("0.5em at the disclaimer font size"),
        "docs must not retain the old 0.5em disclaimer gap:\n{docs}"
    );
    assert!(
        !docs.contains("matching the paragraph spacing in EPUB"),
        "docs must not claim the PDF gap matches unchanged EPUB spacing:\n{docs}"
    );
}
