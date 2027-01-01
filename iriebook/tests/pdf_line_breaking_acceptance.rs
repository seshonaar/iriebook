//! Real-Pandoc/LaTeX acceptance for PDF paragraph line breaking.

#![cfg(unix)]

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
use iriebook::resource_access::{
    archive::ZipArchiver, calibre::CalibreConverter, git::GitClient, publication_context,
    series_catalog::WorkspaceSeriesCandidateProvider,
};
use iriebook::utilities::types::{PdfPageProfile, PdfProfileDocument, PublicationOptions};
use serial_test::serial;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tempfile::TempDir;

const BOOK: &str = "\
# Synthetic Book

## Chapter 1

Paragraph first opening. Words continue normally here and then extraordinarily comprehensiveness materializes without warning and changes the spacing of surrounding lines dramatically.

Paragraph second opening. Ordinary prose continues steadily here and then extraordinarily documentation materializes unexpectedly without warning and changes the spacing of surrounding lines dramatically.
";

struct PathRestore(Option<OsString>);

impl PathRestore {
    fn prepend(dir: &Path) -> Self {
        let original = std::env::var_os("PATH");
        let mut paths = vec![dir.to_path_buf()];
        if let Some(original) = &original {
            paths.extend(std::env::split_paths(original));
        }
        let joined = std::env::join_paths(paths).unwrap();
        // SAFETY: acceptance tests in this file are serialized with `#[serial]` and
        // the guard restores the original PATH on drop.
        unsafe { std::env::set_var("PATH", joined) };
        Self(original)
    }
}

impl Drop for PathRestore {
    fn drop(&mut self) {
        // SAFETY: see `prepend`.
        unsafe {
            match &self.0 {
                Some(original) => std::env::set_var("PATH", original),
                None => std::env::remove_var("PATH"),
            }
        }
    }
}

fn shell_quote(path: &Path) -> String {
    let raw = path.to_string_lossy();
    format!("'{}'", raw.replace('\'', "'\\''"))
}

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

fn real_pandoc_path() -> PathBuf {
    let output = Command::new("sh")
        .args(["-c", "command -v pandoc"])
        .output()
        .expect("locate pandoc");
    assert!(output.status.success(), "pandoc not found on PATH");
    PathBuf::from(String::from_utf8(output.stdout).unwrap().trim())
}

struct PandocCapture {
    bin_dir: PathBuf,
    args_path: PathBuf,
    header_path: PathBuf,
}

impl PandocCapture {
    fn install(root: &Path, real_pandoc: &Path) -> Self {
        let bin_dir = root.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let args_path = root.join("pandoc-args.txt");
        let header_path = root.join("captured-header.tex");
        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' '--- invocation ---' >> {args}\n\
             for arg in \"$@\"; do printf '%s\\n' \"$arg\" >> {args}; done\n\
             prev=\"\"\n\
             for arg in \"$@\"; do\n\
               if [ \"$prev\" = \"--include-in-header\" ]; then cp \"$arg\" {header}; fi\n\
               prev=\"$arg\"\n\
             done\n\
             exec {pandoc} \"$@\"\n",
            args = shell_quote(&args_path),
            header = shell_quote(&header_path),
            pandoc = shell_quote(real_pandoc),
        );
        let shim = bin_dir.join("pandoc");
        fs::write(&shim, script).unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            bin_dir,
            args_path,
            header_path,
        }
    }

    fn invocations(&self) -> Vec<Vec<String>> {
        let raw = fs::read_to_string(&self.args_path).unwrap();
        raw.split("--- invocation ---")
            .map(|chunk| {
                chunk
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .filter(|args| !args.is_empty())
            .collect()
    }

    fn header(&self) -> String {
        fs::read_to_string(&self.header_path).unwrap()
    }
}

fn write_profile(book: &Path, justified: bool) {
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
    document.render.justified = justified;
    document.render.pdf_engine = "xelatex".to_string();
    file::save_pdf_profile_document(book, PdfPageProfile::Draft2Digital, &document).unwrap();
}

fn publish_book(
    temp: &TempDir,
    options: PublicationOptions,
    justified: bool,
) -> iriebook::managers::ebook_publication::PublicationResult {
    let book = temp.path().join("book.md");
    fs::write(&book, BOOK).unwrap();
    fs::write(
        temp.path().join("metadata.yaml"),
        "---\ntitle: Synthetic Book\nauthor: Synthetic Author\nlanguage: en\n---\n",
    )
    .unwrap();
    write_profile(&book, justified);
    let context = publication_context::for_book(&book, options).unwrap();
    let result = manager(temp.path().to_path_buf())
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

fn pdf_layout_lines(pdf: &Path) -> Vec<String> {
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

fn body_paragraphs(lines: &[String]) -> Vec<Vec<String>> {
    let start = lines
        .iter()
        .position(|line| line.trim() == "CHAPTER 1")
        .expect("chapter heading in PDF text");
    let mut paragraphs = Vec::new();
    let mut current = Vec::new();
    for line in &lines[start + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
        }
        current.push(trimmed.to_string());
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    paragraphs
}

fn assert_header_contract(header: &str) {
    assert!(!header.contains("\\pretolerance"), "{header}");
    assert!(header.contains("\\hyphenpenalty=10000"), "{header}");
    assert!(header.contains("\\exhyphenpenalty=10000"), "{header}");
    assert!(header.contains("\\tolerance=2000"), "{header}");
    assert!(header.contains("\\emergencystretch=2em"), "{header}");
}

#[test]
#[serial]
fn justified_pdf_has_normal_line_breaking_and_header_contract() {
    let real_pandoc = real_pandoc_path();
    let temp = TempDir::new().unwrap();
    let capture = PandocCapture::install(temp.path(), &real_pandoc);
    let _path = PathRestore::prepend(&capture.bin_dir);

    let result = publish_book(
        &temp,
        PublicationOptions {
            embed_cover: false,
            epub: true,
            pdf: true,
            azw3: false,
            ..Default::default()
        },
        true,
    );

    let pdf = result.pdf_output_path.expect("expected PDF");
    let header = capture.header();
    assert_header_contract(&header);
    let invocations = capture.invocations();
    let pdf_args = invocations
        .iter()
        .find(|args| args.iter().any(|arg| arg == "--include-in-header"))
        .expect("PDF pandoc invocation");
    assert!(pdf_args.contains(&"fontsize=11pt".to_string()));
    assert!(pdf_args.contains(&"geometry:paperwidth=5.5in".to_string()));
    assert!(pdf_args.contains(&"geometry:paperheight=8.5in".to_string()));
    assert!(
        !pdf_args
            .iter()
            .any(|arg| arg == "include-before=\\raggedright")
    );
    let epub_args = invocations
        .iter()
        .find(|args| args.iter().any(|arg| arg == "epub3"))
        .expect("EPUB pandoc invocation");
    assert!(!epub_args.iter().any(|arg| arg == "--include-in-header"));
    assert!(
        !epub_args
            .iter()
            .any(|arg| arg == "include-before=\\raggedright")
    );

    let lines = pdf_layout_lines(&pdf);
    let paragraphs = body_paragraphs(&lines);
    assert_eq!(paragraphs.len(), 2, "body paragraphs:\n{lines:#?}");
    assert!(
        paragraphs[0]
            .join(" ")
            .starts_with("Paragraph first opening.")
    );
    assert!(
        paragraphs[1]
            .join(" ")
            .starts_with("Paragraph second opening.")
    );
    for paragraph in &paragraphs {
        for (index, line) in paragraph.iter().enumerate() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if index + 1 < paragraph.len() {
                assert!(
                    words.len() >= 2,
                    "isolated single-word body line {line:?} in {paragraph:#?}"
                );
            }
            let max_space_run = line
                .trim()
                .split(|c| c != ' ')
                .map(str::len)
                .max()
                .unwrap_or(0);
            assert!(
                max_space_run <= 2,
                "pathological word spacing ({max_space_run} spaces) in {line:?} from {paragraph:#?}"
            );
        }
    }

    let epub = result.epub_output_path.expect("expected EPUB");
    let file = fs::File::open(epub).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut combined = String::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        if entry.name().unwrap().ends_with(".xhtml") || entry.name().unwrap().ends_with(".html") {
            let mut content = String::new();
            entry.read_to_string(&mut content).unwrap();
            combined.push_str(&content);
        }
    }
    assert!(combined.contains("Paragraph first opening."));
    assert!(combined.contains("Paragraph second opening."));
    assert!(combined.contains("Chapter 1"));
}

#[test]
#[serial]
fn non_justified_profile_still_emits_raggedright_path() {
    let real_pandoc = real_pandoc_path();
    let temp = TempDir::new().unwrap();
    let capture = PandocCapture::install(temp.path(), &real_pandoc);
    let _path = PathRestore::prepend(&capture.bin_dir);

    let result = publish_book(
        &temp,
        PublicationOptions {
            embed_cover: false,
            epub: false,
            pdf: true,
            azw3: false,
            ..Default::default()
        },
        false,
    );

    let pdf_args = capture
        .invocations()
        .into_iter()
        .find(|args| args.iter().any(|arg| arg == "--include-in-header"))
        .expect("PDF pandoc invocation");
    assert!(
        pdf_args
            .iter()
            .any(|arg| arg == "include-before=\\raggedright"),
        "raggedright option missing from {pdf_args:#?}"
    );
    assert_header_contract(&capture.header());
    let pdf = result.pdf_output_path.expect("expected PDF");
    let text = pdf_layout_lines(&pdf).join("\n");
    assert!(text.contains("Paragraph first opening."));
    assert!(text.contains("Paragraph second opening."));
}
