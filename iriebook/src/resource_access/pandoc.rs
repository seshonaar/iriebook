//! Pandoc access layer for EPUB conversion
//!
//! Provides access to the Pandoc command-line tool for converting
//! markdown files to EPUB format.

use crate::resource_access::config::PdfConfig;
use crate::resource_access::traits::PandocAccess;
use crate::resource_access::{command, file};
use crate::utilities::book_style::DEFAULT_TITLE_PAGE_SERIES_STAR;
use crate::utilities::error::IrieBookError;
use image::GenericImageView;
use regex::Regex;
use std::fs;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use tracing::debug;
use zip::write::FileOptions;

/// Concrete implementation of PandocAccess using the Pandoc command-line tool
pub struct PandocConverter;

impl PandocAccess for PandocConverter {
    fn convert_to_epub(
        &self,
        original_input: &Path,
        fixed_md: &Path,
        output_epub: &Path,
        custom_metadata_path: Option<&Path>,
        embed_cover: bool,
    ) -> Result<String, IrieBookError> {
        convert_to_epub_impl(
            original_input,
            fixed_md,
            output_epub,
            custom_metadata_path,
            embed_cover,
        )
    }

    fn convert_to_pdf(
        &self,
        original_input: &Path,
        fixed_md: &Path,
        output_pdf: &Path,
        metadata_path: &Path,
        pdf_config: &PdfConfig,
        embed_cover: bool,
    ) -> Result<String, IrieBookError> {
        convert_to_pdf_impl(
            original_input,
            fixed_md,
            output_pdf,
            metadata_path,
            pdf_config,
            embed_cover,
        )
    }
}

/// Implementation of EPUB conversion using Pandoc
///
/// Uses original_input to find metadata.yaml and cover.jpg in the root folder,
/// and fixed_md as the content to convert.
/// If custom_metadata_path is provided, it will be used instead of the book's metadata.yaml.
fn convert_to_epub_impl(
    original_input: &Path,
    fixed_md: &Path,
    output_epub: &Path,
    custom_metadata_path: Option<&Path>,
    embed_cover: bool,
) -> Result<String, IrieBookError> {
    let css_path = file::get_css_path().map_err(|e| IrieBookError::FileRead {
        path: "css".into(),
        source: std::io::Error::other(e),
    })?;

    // Use custom metadata path if provided, otherwise find metadata.yaml in book folder
    let metadata_path = if let Some(custom_path) = custom_metadata_path {
        custom_path.to_path_buf()
    } else {
        file::get_book_folder_file(original_input, "metadata.yaml").map_err(|e| {
            IrieBookError::FileRead {
                path: "metadata.yaml".into(),
                source: std::io::Error::other(e),
            }
        })?
    };

    let cover_path = resolve_cover_path(original_input, embed_cover)?;

    // Verify all required files exist before running Pandoc
    if !Path::new(&css_path).exists() {
        return Err(IrieBookError::FileRead {
            path: css_path.clone(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "CSS file not found"),
        });
    }

    if !metadata_path.exists() {
        return Err(IrieBookError::FileRead {
            path: metadata_path.to_string_lossy().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "metadata.yaml file not found",
            ),
        });
    }

    // Convert the fixed markdown content. The manuscript lives under irie/, while image
    // targets are relative to the book folder; Pandoc needs that folder as its resource path.
    let resource_path = book_resource_path(original_input)?;
    debug!(fixed_md = %fixed_md.display(), css = %css_path, "Starting EPUB conversion");
    let mut command = build_pandoc_command(
        fixed_md,
        output_epub,
        &css_path,
        &metadata_path,
        cover_path.as_deref(),
        &resource_path,
    );
    let pandoc_output = command.output().map_err(|e| IrieBookError::FileRead {
        path: "pandoc".into(),
        source: e,
    })?;

    let mut output = command::format_output(pandoc_output);

    if let Some((series_name, series_position)) =
        read_title_page_series_from_metadata(&metadata_path)?
    {
        let series_star = read_title_page_series_star_from_metadata(&metadata_path)?;
        let series_added = apply_title_page_series_to_epub(
            output_epub,
            &series_name,
            series_position,
            series_star.as_deref(),
        )?;
        if series_added {
            output.push_str(" | injected series info on title page");
        }
    }

    if let Some(style) = read_title_page_style_from_metadata(&metadata_path)? {
        let styled = apply_title_page_style_to_epub(output_epub, &style)?;
        if styled {
            output.push_str(" | applied title-page style");
        }
    }

    // When using custom metadata (rights removed), we also inject a custom
    // copyright page in markdown. Pandoc still places nav/toc before chapter
    // files, so we reorder EPUB spine to keep frontmatter flow consistent:
    // title -> copyright -> toc -> dedication -> body.
    if custom_metadata_path.is_some() {
        let reordered = reorder_epub_frontmatter_for_custom_copyright(output_epub)?;
        if reordered {
            output.push_str(" | adjusted EPUB spine order");
        }
    }

    Ok(output)
}

/// Implementation of PDF conversion using Pandoc and a configured PDF engine.
fn convert_to_pdf_impl(
    original_input: &Path,
    fixed_md: &Path,
    output_pdf: &Path,
    metadata_path: &Path,
    pdf_config: &PdfConfig,
    embed_cover: bool,
) -> Result<String, IrieBookError> {
    if !metadata_path.exists() {
        return Err(IrieBookError::FileRead {
            path: metadata_path.to_string_lossy().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "metadata.yaml file not found",
            ),
        });
    }

    debug!(
        fixed_md = %fixed_md.display(),
        output_pdf = %output_pdf.display(),
        "Starting PDF conversion"
    );
    let cover_path = resolve_cover_path(original_input, embed_cover)?;
    let title_page_metadata = read_pdf_title_page_metadata(metadata_path)?;
    let pdf_header_path = write_pdf_latex_header(
        output_pdf,
        cover_path.as_deref(),
        pdf_config,
        &title_page_metadata,
    )?;
    let pdf_filter_path = write_pdf_lua_filter(output_pdf)?;
    let resource_path = book_resource_path(original_input)?;

    let mut command = build_pdf_pandoc_command(
        fixed_md,
        output_pdf,
        metadata_path,
        pdf_config,
        &pdf_header_path,
        &pdf_filter_path,
        &resource_path,
    );
    let pandoc_output = command.output().map_err(|e| IrieBookError::FileRead {
        path: "pandoc".into(),
        source: e,
    })?;

    let _ = std::fs::remove_file(&pdf_header_path);
    let _ = std::fs::remove_file(&pdf_filter_path);

    let output = command::format_output(pandoc_output);
    if output.starts_with("Error:") || output.starts_with("Command failed") {
        return Err(IrieBookError::Validation(format!(
            "PDF generation failed. Ensure Pandoc can run the configured PDF engine '{}' and the font '{}' is installed, or edit the active profiles/pdf/<profile>/profile.json render settings. Liberation Serif is available via the fonts-liberation package on Ubuntu. If fc-match still points to a manually installed variable font, remove that font and run fc-cache -r -f. {}",
            pdf_config.pdf_engine, pdf_config.font_family, output
        )));
    }

    Ok(output)
}

/// Resolve the book folder Pandoc searches for relative image targets.
///
/// The final manuscript is staged under `irie/`; relative targets such as `images/...`
/// are intentionally relative to the book folder, not to that staged file.
fn book_resource_path(original_input: &Path) -> Result<PathBuf, IrieBookError> {
    let book_folder = file::get_book_folder(original_input);
    fs::canonicalize(&book_folder).map_err(|source| IrieBookError::FileRead {
        path: book_folder.display().to_string(),
        source,
    })
}

fn resolve_cover_path(
    original_input: &Path,
    embed_cover: bool,
) -> Result<Option<PathBuf>, IrieBookError> {
    if !embed_cover {
        return Ok(None);
    }

    let cover_path = file::get_book_folder_file(original_input, "cover.jpg").map_err(|e| {
        IrieBookError::FileRead {
            path: "cover.jpg".into(),
            source: std::io::Error::other(e),
        }
    })?;

    if !cover_path.exists() {
        return Err(IrieBookError::FileRead {
            path: cover_path.to_string_lossy().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "cover.jpg file not found"),
        });
    }

    Ok(Some(cover_path))
}

#[cfg(target_os = "macos")]
pub(crate) fn resolve_pandoc_path() -> &'static str {
    for path in ["/opt/homebrew/bin/pandoc", "/usr/local/bin/pandoc"] {
        if std::path::Path::new(path).exists() {
            return path;
        }
    }
    "pandoc"
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn resolve_pandoc_path() -> &'static str {
    "pandoc"
}

#[cfg(target_os = "macos")]
fn resolve_pdf_engine_path(engine: &str) -> String {
    let texbin = format!("/Library/TeX/texbin/{}", engine);
    if std::path::Path::new(&texbin).exists() {
        return texbin;
    }
    engine.to_string()
}

#[cfg(not(target_os = "macos"))]
fn resolve_pdf_engine_path(engine: &str) -> String {
    engine.to_string()
}

fn build_pandoc_command(
    fixed_md: &Path,
    output_epub: &Path,
    css_path: &str,
    metadata_path: &Path,
    cover_path: Option<&Path>,
    resource_path: &Path,
) -> Command {
    let mut command = Command::new(resolve_pandoc_path());
    command::remove_appimage_environment(&mut command);
    command
        .arg(fixed_md)
        .arg("-o")
        .arg(output_epub)
        .arg("--resource-path")
        .arg(resource_path)
        .arg("--toc")
        .arg("-t")
        .arg("epub3")
        .arg("--css")
        .arg(css_path)
        .arg("--metadata-file")
        .arg(metadata_path);

    if let Some(cover_path) = cover_path {
        command.arg("--epub-cover-image").arg(cover_path);
    }

    command.arg("--standalone").arg("--split-level=1");
    command
}

fn build_pdf_pandoc_command(
    fixed_md: &Path,
    output_pdf: &Path,
    metadata_path: &Path,
    pdf_config: &PdfConfig,
    pdf_header_path: &Path,
    pdf_filter_path: &Path,
    resource_path: &Path,
) -> Command {
    let mut command = Command::new(resolve_pandoc_path());
    command::remove_appimage_environment(&mut command);
    command
        .arg(fixed_md)
        .arg("-o")
        .arg(output_pdf)
        .arg("--resource-path")
        .arg(resource_path)
        .arg("--pdf-engine")
        .arg(&resolve_pdf_engine_path(&pdf_config.pdf_engine))
        .arg("--metadata-file")
        .arg(metadata_path)
        .arg("-M")
        .arg("has-frontmatter=false")
        .arg("--standalone")
        .arg("--include-in-header")
        .arg(pdf_header_path)
        .arg("--lua-filter")
        .arg(pdf_filter_path)
        .arg("-V")
        .arg(format!("mainfont={}", pdf_config.font_family))
        .arg("-V")
        .arg(format!("fontsize={}", pdf_config.font_size))
        .arg("-V")
        .arg(format!("linestretch={}", pdf_config.line_spacing))
        .arg("-V")
        .arg(format!("geometry:paperwidth={}", pdf_config.page_width))
        .arg("-V")
        .arg(format!("geometry:paperheight={}", pdf_config.page_height))
        .arg("-V")
        .arg(format!("geometry:inner={}", pdf_config.inner_margin))
        .arg("-V")
        .arg(format!("geometry:outer={}", pdf_config.outer_margin))
        .arg("-V")
        .arg(format!("geometry:top={}", pdf_config.top_margin))
        .arg("-V")
        .arg(format!("geometry:bottom={}", pdf_config.bottom_margin))
        .arg("-V")
        .arg("geometry:footskip=0.85cm")
        .arg("-V")
        .arg("documentclass=scrbook")
        .arg("-V")
        .arg("classoption=twoside")
        .arg("-V")
        .arg("classoption=open=any");

    if !pdf_config.justified {
        command.arg("-V").arg("classoption=DIV=calc");
        command.arg("-V").arg("include-before=\\raggedright");
    }

    command
}

fn write_pdf_latex_header(
    output_pdf: &Path,
    cover_path: Option<&Path>,
    pdf_config: &PdfConfig,
    title_page_metadata: &PdfTitlePageMetadata,
) -> Result<PathBuf, IrieBookError> {
    let header_path = output_pdf.with_extension("pdf-style.tex");
    if let Some(parent) = header_path.parent() {
        fs::create_dir_all(parent).map_err(|e| IrieBookError::FileWrite {
            path: parent.display().to_string(),
            source: e,
        })?;
    }

    let cover_command = match cover_path {
        Some(path) => build_pdf_cover_command(path, pdf_config)?,
        None => String::new(),
    };
    let title_page_commands =
        build_pdf_title_page_commands(title_page_metadata, &pdf_config.title_page);

    let include = format!(
        r#"\usepackage{{graphicx}}
\usepackage{{geometry}}
\usepackage{{fontspec}}
\usepackage{{etoolbox}}
\usepackage{{needspace}}
\usepackage{{indentfirst}}
\usepackage{{scrlayer-scrpage}}
\usepackage{{eso-pic}}

\makeatletter
\newsavebox\iriePandocImageBox
\newsavebox\irieFullPageImageBox
\newsavebox\irieFullPageTempBox
\newif\ifirieFullPageFit
\providecommand*\pandocbounded[1]{{}}%
\renewcommand*\pandocbounded[1]{{%
  \sbox\iriePandocImageBox{{#1}}%
  \Gscale@div\@tempa{{\textheight}}{{\dimexpr\ht\iriePandocImageBox+\dp\iriePandocImageBox\relax}}%
  \Gscale@div\@tempb{{\linewidth}}{{\wd\iriePandocImageBox}}%
  \ifdim\@tempb\p@<\@tempa\p@\let\@tempa\@tempb\fi%
  \scalebox{{\@tempa}}{{\usebox\iriePandocImageBox}}%
}}
\newcommand*\irieFullPageBounded[1]{{%
  \sbox\iriePandocImageBox{{#1}}%
  \Gscale@div\@tempa{{\textheight}}{{\dimexpr\ht\iriePandocImageBox+\dp\iriePandocImageBox\relax}}%
  \Gscale@div\@tempb{{\linewidth}}{{\wd\iriePandocImageBox}}%
  \ifirieFullPageFit
    \ifdim\@tempb\p@<\@tempa\p@\let\@tempa\@tempb\fi
  \else
    \ifdim\@tempb\p@>\@tempa\p@\let\@tempa\@tempb\fi
  \fi
  \scalebox{{\@tempa}}{{\usebox\iriePandocImageBox}}%
}}
\newcommand*\irieFullPageOverlay{{%
  \AddToShipoutPictureBG*{{%
    \AtPageLowerLeft{{%
      \makebox[\paperwidth][c]{{%
        \raisebox{{\dimexpr.5\paperheight-.5\ht\irieFullPageImageBox+.5\dp\irieFullPageImageBox\relax}}{{\usebox{{\irieFullPageImageBox}}}}%
      }}%
    }}%
  }}%
}}
\makeatother

\clearpairofpagestyles
\newcommand{{\irieCenteredPageNumber}}{{%
  \ifodd\value{{page}}%
    \hspace*{{\dimexpr.5\paperwidth-1in-\oddsidemargin-.5\textwidth\relax}}%
  \else
    \hspace*{{\dimexpr.5\paperwidth-1in-\evensidemargin-.5\textwidth\relax}}%
  \fi
  \makebox[0pt][c]{{\pagemark}}%
}}
\cfoot*{{\irieCenteredPageNumber}}

\setlength{{\parindent}}{{1.5em}}
\setlength{{\parskip}}{{0pt}}
\newbox\irieMeasureParagraphBox
\newsavebox{{\irieSingleLineMeasureBox}}
\newdimen\irieMeasureParagraphHeight
\newdimen\irieMeasureRemaining
\newdimen\irieMeasureShortage
\newdimen\iriePreviousDepth
\newdimen\irieMeasureProjectedTotal
\newdimen\irieMaxPageTotal
\newif\ifirieAllowFullPageExtension
\newif\ifirieEmergencyPageExtended
\newcommand{{\irieEmergencyPageLine}}[1]{{%
  \iriePreviousDepth=\prevdepth
  \setbox\irieMeasureParagraphBox\vbox{{\hsize=\linewidth \prevdepth=\iriePreviousDepth #1\par}}%
  \irieMeasureParagraphHeight=\dimexpr\ht\irieMeasureParagraphBox+\dp\irieMeasureParagraphBox\relax
  \irieMeasureRemaining=\dimexpr\pagegoal-\pagetotal\relax
  \irieEmergencyPageExtendedfalse
  \irieMeasureProjectedTotal=\dimexpr\pagetotal+\irieMeasureParagraphHeight\relax
  \irieMaxPageTotal=\dimexpr\textheight+\footskip-\baselineskip+0.5pt\relax
  \ifdim\irieMeasureParagraphHeight>\irieMeasureRemaining
    \irieMeasureShortage=\dimexpr\irieMeasureParagraphHeight-\irieMeasureRemaining\relax
    \ifdim\irieMeasureShortage<\dimexpr\baselineskip+0.5pt\relax
      \ifdim\pagegoal<\dimexpr\vsize+0.05pt\relax
        \ifdim\irieMeasureProjectedTotal>\irieMaxPageTotal\relax
        \else
          \ifdim\irieMeasureRemaining>\dimexpr\baselineskip\relax
            \enlargethispage{{\dimexpr\irieMaxPageTotal-\pagegoal\relax}}%
            \irieEmergencyPageExtendedtrue
          \else
            \ifirieAllowFullPageExtension
              \enlargethispage{{\dimexpr\irieMaxPageTotal-\pagegoal\relax}}%
              \irieEmergencyPageExtendedtrue
            \fi
          \fi
        \fi
      \fi
    \fi
  \fi
  \ifirieEmergencyPageExtended\else
    \ifirieAllowFullPageExtension
      \sbox{{\irieSingleLineMeasureBox}}{{#1}}%
      \ifdim\wd\irieSingleLineMeasureBox>\dimexpr\linewidth-\parindent\relax
      \else
        \nopagebreak
      \fi
    \fi
  \fi
  \global\irieAllowFullPageExtensionfalse
}}
\hyphenpenalty=10000
\exhyphenpenalty=10000
\tolerance=2000
\emergencystretch=2em
\clubpenalty=10000
\widowpenalty=10000
\displaywidowpenalty=10000
\pagestyle{{empty}}
\raggedbottom

\newfontfamily\iriesymbolfont{{DejaVu Sans}}

{}

\renewcommand{{\raggedchapter}}{{\centering}}
\renewcommand{{\chapterlinesformat}}[3]{{#2\MakeUppercase{{#3}}}}
\addtokomafont{{chapter}}{{\normalfont\Large\bfseries\centering}}
\renewcommand{{\chapterheadstartvskip}}{{\vspace{{0.15\textheight}}}}
\renewcommand{{\chapterheadendvskip}}{{\vspace{{4em}}}}

\addtokomafont{{section}}{{\normalfont\large\bfseries}}
\RedeclareSectionCommand[
  beforeskip=2em,
  afterskip=1em,
]{{section}}

\addtokomafont{{subsection}}{{\normalfont\normalsize\bfseries}}
\RedeclareSectionCommand[
  beforeskip=1.5em,
  afterskip=0.5em,
]{{subsection}}

\newif\ifirieMainMatterStarted
\newif\ifirieForceNextChapterRecto
\newif\ifirieInToc
\pretocmd{{\chapter}}{{%
  \ifirieInToc
  \else
    \ifirieMainMatterStarted
      \ifirieForceNextChapterRecto
        \cleardoublepage
        \global\irieForceNextChapterRectofalse
      \fi
    \else
      \cleardoublepage
      \global\irieMainMatterStartedtrue
      \global\irieForceNextChapterRectofalse
      \pagestyle{{scrheadings}}
      \thispagestyle{{scrheadings}}
    \fi
  \fi
}}{{}}{{}}

\newenvironment{{irieSubtitle}}
  {{\begin{{center}}\vspace{{-3.2em}}\itshape\large}}
  {{\par\end{{center}}\vspace{{2em}}}}

\newcommand{{\irieSceneBreak}}[1]{{%
  \par\Needspace*{{\dimexpr 5\baselineskip + 2em\relax}}%
  \vspace{{1em}}%
  \begin{{center}}{{\iriesymbolfont\Large \ifstrempty{{#1}}{{❦}}{{#1}}}}\end{{center}}%
  \vspace{{1em}}\nopagebreak\par%
}}

\newenvironment{{irieDedication}}
  {{\thispagestyle{{empty}}\vspace*{{\fill}}\begin{{center}}\itshape\large}}
  {{\end{{center}}\vspace*{{\fill}}\clearpage}}
\newcommand{{\irieDedicationBlankPage}}{{\thispagestyle{{empty}}\null\clearpage}}
\newcommand{{\irieClearToEvenPage}}{{%
  \clearpage
  \ifodd\value{{page}}%
    \thispagestyle{{empty}}\null\clearpage
  \fi
}}

\newenvironment{{irieCopyright}}
  {{\thispagestyle{{empty}}\begingroup\setlength{{\parindent}}{{0pt}}\small\vspace*{{4em}}}}
  {{\par\endgroup}}

\newenvironment{{irieCopyrightDisclaimer}}
  {{\par\small\setlength{{\parindent}}{{0pt}}\setlength{{\parskip}}{{0.75em}}}}
  {{\par}}

\makeatletter
\renewcommand{{\maketitle}}{{%
  \thispagestyle{{empty}}
  \pagestyle{{empty}}
  \begingroup
  \centering
  \vspace*{{5em}}
  \irieRenderTitlePageTopStars
  {{\irieTitlePageTitleStyle\MakeUppercase{{\@title}}\par}}
  \irieRenderTitlePageSeries
  \vspace{{2.6em}}
  {{\irieTitlePageAuthorStyle\MakeUppercase{{\@author}}\par}}
  \vfill
  \irieRenderTitlePageBottom
  \endgroup
  \pagestyle{{empty}}
}}
\makeatother

{}
"#,
        title_page_commands, cover_command
    );

    fs::write(&header_path, include).map_err(|e| IrieBookError::FileWrite {
        path: header_path.display().to_string(),
        source: e,
    })?;

    Ok(header_path)
}

fn build_pdf_cover_command(
    cover_path: &Path,
    pdf_config: &PdfConfig,
) -> Result<String, IrieBookError> {
    let (width, height) = image::ImageReader::open(cover_path)
        .map_err(|e| IrieBookError::FileRead {
            path: cover_path.display().to_string(),
            source: e,
        })?
        .with_guessed_format()
        .map_err(|e| IrieBookError::FileRead {
            path: cover_path.display().to_string(),
            source: e,
        })?
        .decode()
        .map_err(|e| IrieBookError::FileRead {
            path: cover_path.display().to_string(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
        })?
        .dimensions();

    let page_width = parse_pdf_dimension_inches(&pdf_config.page_width).unwrap_or(5.5);
    let page_height = parse_pdf_dimension_inches(&pdf_config.page_height).unwrap_or(8.5);
    let page_ratio = page_width / page_height;
    let image_ratio = f64::from(width) / f64::from(height);

    let image_options = if image_ratio > page_ratio {
        let target_width = f64::from(height) * page_ratio;
        let trim = ((f64::from(width) - target_width) / 2.0).max(0.0);
        format!(
            "height=\\paperheight,trim={:.2}bp 0bp {:.2}bp 0bp,clip",
            trim, trim
        )
    } else {
        let target_height = f64::from(width) / page_ratio;
        let trim = ((f64::from(height) - target_height) / 2.0).max(0.0);
        format!(
            "width=\\paperwidth,trim=0bp {:.2}bp 0bp {:.2}bp,clip",
            trim, trim
        )
    };

    Ok(format!(
        r#"\newcommand{{\irieCoverPage}}{{%
  \thispagestyle{{empty}}%
  \AddToShipoutPictureBG*{{%
    \AtPageLowerLeft{{\includegraphics[{}]{{{}}}}}%
  }}%
  \null
  \clearpage
  \pagestyle{{empty}}%
}}
\AtBeginDocument{{\irieCoverPage}}
"#,
        image_options,
        escape_latex_path(cover_path)
    ))
}

fn parse_pdf_dimension_inches(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    let split_at =
        trimmed.find(|character: char| !(character.is_ascii_digit() || character == '.'))?;
    let (number, unit) = trimmed.split_at(split_at);
    let number = number.parse::<f64>().ok()?;
    match unit.trim().to_ascii_lowercase().as_str() {
        "in" => Some(number),
        "cm" => Some(number / 2.54),
        "mm" => Some(number / 25.4),
        "pt" => Some(number / 72.0),
        _ => None,
    }
}

fn write_pdf_lua_filter(output_pdf: &Path) -> Result<PathBuf, IrieBookError> {
    let filter_path = output_pdf.with_extension("pdf-style.lua");
    if let Some(parent) = filter_path.parent() {
        fs::create_dir_all(parent).map_err(|e| IrieBookError::FileWrite {
            path: parent.display().to_string(),
            source: e,
        })?;
    }

    fs::write(&filter_path, PDF_STYLE_LUA_FILTER).map_err(|e| IrieBookError::FileWrite {
        path: filter_path.display().to_string(),
        source: e,
    })?;

    Ok(filter_path)
}

const PDF_STYLE_LUA_FILTER: &str = r#"
local function has_class(el, class)
  for _, value in ipairs(el.classes or {}) do
    if value == class then
      return true
    end
  end
  return false
end

local pending_content_image_slot = nil
local content_image_slot_marker_prefix = 'IRIE_CONTENT_IMAGE_SLOT:'
local slot_after_dedication_marker = '% IRIE_SLOT_AFTER_DEDICATION'

function RawBlock(el)
  if el.format:match('html') then
    local slot = el.text:match('^<!%-%-%s*' .. content_image_slot_marker_prefix .. '%s*([%w%-]+)%s*%-%->$')
    if slot == 'after-dedication' or slot == 'before-chapter' then
      pending_content_image_slot = slot
      return {}
    end
  end
  return nil
end

local content_image_page_break_class = 'page-break'
local content_image_full_page_class = 'full-page'
local content_image_full_page_fit_class = 'full-page-fit'
local content_image_printable_area_class = 'printable-area'
local page_break_figure_placement = '\\let\\irieSavedFpsFigure\\fps@figure\\def\\fps@figure{p}'
local page_break_figure_restore = '\\let\\fps@figure\\irieSavedFpsFigure'
local page_break_float_save = '\\let\\irieSavedFptop\\@fptop\\let\\irieSavedFpbot\\@fpbot'
local page_break_float_restore = '\\let\\@fptop\\irieSavedFptop\\let\\@fpbot\\irieSavedFpbot'
local page_break_anchors = {
  ['top-left'] = { horizontal = 'left', vertical = 'top' },
  ['top-center'] = { horizontal = 'center', vertical = 'top' },
  ['top-right'] = { horizontal = 'right', vertical = 'top' },
  ['middle-left'] = { horizontal = 'left', vertical = 'middle' },
  ['center'] = { horizontal = 'center', vertical = 'middle' },
  ['middle-right'] = { horizontal = 'right', vertical = 'middle' },
  ['bottom-left'] = { horizontal = 'left', vertical = 'bottom' },
  ['bottom-center'] = { horizontal = 'center', vertical = 'bottom' },
  ['bottom-right'] = { horizontal = 'right', vertical = 'bottom' },
}

local function is_page_break_image(inline)
  return inline.t == 'Image' and has_class(inline, content_image_page_break_class)
end

local function has_full_page_layout(image)
  return is_page_break_image(image) and not has_class(image, content_image_printable_area_class)
end

local function has_full_page_fit(image)
  return has_full_page_layout(image) and has_class(image, content_image_full_page_fit_class)
end

local function strip_page_break_layout(image)
  local cleaned = image:clone()
  local classes = pandoc.List()
  for _, value in ipairs(cleaned.classes or {}) do
    if value ~= content_image_page_break_class
      and value ~= content_image_full_page_class
      and value ~= content_image_full_page_fit_class
      and value ~= content_image_printable_area_class then
      classes:insert(value)
    end
  end
  cleaned.classes = classes
  local anchor = cleaned.attributes['anchor']
  if anchor ~= nil then
    cleaned.attributes['anchor'] = nil
  end
  return cleaned, anchor
end

local function page_break_position(anchor)
  return page_break_anchors[anchor] or page_break_anchors['center']
end

local function is_centered_page_break(position)
  return position.horizontal == 'center' and position.vertical == 'middle'
end

local function horizontal_override(position)
  if position.horizontal == 'left' then
    return '\\let\\irieSavedCentering\\centering\\let\\centering\\raggedright'
  elseif position.horizontal == 'right' then
    return '\\let\\irieSavedCentering\\centering\\let\\centering\\raggedleft'
  end
  return ''
end

local function horizontal_restore(position)
  if position.horizontal == 'left' or position.horizontal == 'right' then
    return '\\let\\centering\\irieSavedCentering'
  end
  return ''
end

local function caption_override(position)
  if position.horizontal == 'left' then
    return '\\let\\irieSavedCapLeft\\cap@left\\let\\irieSavedCapRight\\cap@right\\def\\cap@left{}\\let\\cap@right\\hfill'
      .. '\\ifdefined\\raggedfigurecaption\\let\\irieSavedRaggedFigureCaption\\raggedfigurecaption\\else\\let\\irieSavedRaggedFigureCaption\\relax\\fi'
      .. '\\let\\raggedfigurecaption\\raggedright'
  elseif position.horizontal == 'right' then
    return '\\let\\irieSavedCapLeft\\cap@left\\let\\irieSavedCapRight\\cap@right\\let\\cap@left\\hfill\\let\\cap@right\\relax'
      .. '\\ifdefined\\raggedfigurecaption\\let\\irieSavedRaggedFigureCaption\\raggedfigurecaption\\else\\let\\irieSavedRaggedFigureCaption\\relax\\fi'
      .. '\\let\\raggedfigurecaption\\raggedleft'
  end
  return ''
end

local function caption_restore(position)
  if position.horizontal == 'left' or position.horizontal == 'right' then
    return '\\let\\cap@left\\irieSavedCapLeft\\let\\cap@right\\irieSavedCapRight\\let\\raggedfigurecaption\\irieSavedRaggedFigureCaption'
  end
  return ''
end

local function horizontal_environment_command(position)
  if position.horizontal == 'left' then
    return '\\raggedright'
  elseif position.horizontal == 'right' then
    return '\\raggedleft'
  end
  return '\\centering'
end

local function vertical_setup(position)
  if position.vertical == 'top' then
    return page_break_float_save .. '\\def\\@fptop{0pt}\\def\\@fpbot{0pt plus 1fil}'
  elseif position.vertical == 'bottom' then
    return page_break_float_save .. '\\def\\@fptop{0pt plus 1fil}\\def\\@fpbot{0pt}'
  end
  return ''
end

local function vertical_restore(position)
  if position.vertical == 'top' or position.vertical == 'bottom' then
    return '\\makeatletter' .. page_break_float_restore .. '\\makeatother'
  end
  return ''
end

local function full_page_image_blocks(image, fit, include_leading_clear)
  local blocks = {}
  if include_leading_clear then
    table.insert(blocks, pandoc.RawBlock('latex', '\\clearpage'))
  end
  local setup = '\\begingroup'
    .. '\\setlength{\\linewidth}{\\paperwidth}'
    .. '\\setlength{\\textheight}{\\paperheight}'
    .. (fit and '\\irieFullPageFittrue' or '\\irieFullPageFitfalse')
    .. '\\let\\pandocbounded\\irieFullPageBounded'
  table.insert(blocks, pandoc.RawBlock('latex', setup))
  table.insert(blocks, pandoc.RawBlock('latex', '\\begin{lrbox}{\\irieFullPageTempBox}'))
  table.insert(blocks, pandoc.Para({ image }))
  table.insert(blocks, pandoc.RawBlock('latex', '\\end{lrbox}'))
  table.insert(blocks, pandoc.RawBlock('latex', '\\global\\setbox\\irieFullPageImageBox\\copy\\irieFullPageTempBox'))
  table.insert(blocks, pandoc.RawBlock('latex', '\\endgroup'))
  table.insert(blocks, pandoc.RawBlock('latex', '\\begingroup\\pagestyle{empty}\\thispagestyle{empty}'))
  table.insert(blocks, pandoc.RawBlock('latex', '\\irieFullPageOverlay'))
  table.insert(blocks, pandoc.RawBlock('latex', '\\null\\clearpage\\endgroup'))
  return blocks
end

local function figure_has_page_break_image(figure)
  for _, block in ipairs(figure.content) do
    if block.content ~= nil then
      for _, inline in ipairs(block.content) do
        if is_page_break_image(inline) then
          return true
        end
      end
    end
  end
  return false
end

local function strip_figure_page_break_layout(figure)
  local anchor = nil
  for _, block in ipairs(figure.content) do
    if block.content ~= nil then
      for index, inline in ipairs(block.content) do
        if is_page_break_image(inline) then
          local cleaned, image_anchor = strip_page_break_layout(inline)
          if anchor == nil then
            anchor = image_anchor
          end
          block.content[index] = cleaned
        end
      end
    end
  end
  return anchor
end

local function is_blank_inline_segment(inlines)
  for _, inline in ipairs(inlines) do
    if inline.t ~= 'Space' and inline.t ~= 'SoftBreak' and inline.t ~= 'LineBreak' then
      return false
    end
  end
  return true
end

local function page_break_paragraph(el)
  local found = false
  for _, inline in ipairs(el.content) do
    if is_page_break_image(inline) then
      found = true
      break
    end
  end
  if not found then
    return nil
  end

  local output = {}
  local segment = {}
  local function flush_segment()
    if not is_blank_inline_segment(segment) then
      table.insert(output, pandoc.Para(segment))
    end
    segment = {}
  end
  local function flush_page_break_image(image)
    flush_segment()
    local full_page = has_full_page_layout(image)
    local fit = has_full_page_fit(image)
    local cleaned, anchor = strip_page_break_layout(image)
    local position = page_break_position(anchor)
    table.insert(output, pandoc.RawBlock('latex', '\\clearpage'))
    if full_page then
      for _, block in ipairs(full_page_image_blocks(cleaned, fit, false)) do
        table.insert(output, block)
      end
      table.insert(output, pandoc.RawBlock('latex', '\\clearpage'))
      return
    end
    local vertical = vertical_setup(position)
    if vertical ~= '' then
      table.insert(output, pandoc.RawBlock('latex', '\\makeatletter' .. vertical .. '\\makeatother'))
    end
    table.insert(output, pandoc.RawBlock(
      'latex',
      '\\begin{figure}[p]' .. horizontal_environment_command(position)
    ))
    table.insert(output, pandoc.Para({ cleaned }))
    table.insert(output, pandoc.RawBlock('latex', '\\end{figure}'))
    table.insert(output, pandoc.RawBlock('latex', '\\clearpage'))
    local restore = vertical_restore(position)
    if restore ~= '' then
      table.insert(output, pandoc.RawBlock('latex', restore))
    end
  end

  for _, inline in ipairs(el.content) do
    if is_page_break_image(inline) then
      flush_page_break_image(inline)
    else
      table.insert(segment, inline)
    end
  end
  flush_segment()
  return output
end

local function escape_latex_text(text)
  local replacements = {
    ['\\'] = '\\textbackslash{}',
    ['{'] = '\\{',
    ['}'] = '\\}',
    ['&'] = '\\&',
    ['%'] = '\\%',
    ['$'] = '\\$',
    ['#'] = '\\#',
    ['_'] = '\\_',
    ['~'] = '\\textasciitilde{}',
    ['^'] = '\\textasciicircum{}',
  }
  return text:gsub('[\\{}&%%$#_~^]', function(character)
    return replacements[character]
  end)
end

local function emergency_page_line_blocks(el)
  local text = pandoc.utils.stringify(el):gsub('%s+', ' ')
  if text == '' then
    return nil
  end
  return {
    pandoc.RawBlock('latex', '\\irieEmergencyPageLine{' .. escape_latex_text(text) .. '}'),
    el,
  }
end

function Header(el)
  if has_class(el, 'previous-books-page') then
    local heading = pandoc.utils.stringify(el.content)
    if not heading:match('[:：]%s*$') then
      heading = heading .. ':'
    end
    return pandoc.Para({ pandoc.Str(heading) })
  end

  if has_class(el, 'content-image-page') then
    return {}
  end

  if has_class(el, 'dedication-page') or has_class(el, 'copyright-page') then
    return pandoc.RawBlock('latex', '\\clearpage')
  end
  return nil
end

local previous_books_start_marker = '% IRIE_PREVIOUS_BOOKS_LIST_START'
local previous_books_end_marker = '% IRIE_PREVIOUS_BOOKS_LIST_END'

local function is_latex_raw_text(block, text)
  return block ~= nil
    and block.t == 'RawBlock'
    and block.format:match('latex')
    and block.text == text
end

local function consume_pending_content_image_slot()
  local slot = pending_content_image_slot
  pending_content_image_slot = nil
  return slot
end

local function slot_image_page_blocks(inner, slot)
  local blocks = {}
  if slot == 'after-dedication' then
    table.insert(blocks, pandoc.RawBlock('latex', slot_after_dedication_marker))
  elseif slot == 'before-chapter' then
    table.insert(blocks, pandoc.RawBlock('latex', '\\irieClearToEvenPage'))
  end
  table.insert(blocks, pandoc.RawBlock('latex', '\\begingroup\\pagestyle{empty}\\thispagestyle{empty}'))
  for _, block in ipairs(inner) do
    table.insert(blocks, block)
  end
  table.insert(blocks, pandoc.RawBlock('latex', '\\endgroup'))
  if slot == 'before-chapter' then
    table.insert(blocks, pandoc.RawBlock('latex', '\\global\\irieForceNextChapterRectotrue'))
  end
  return blocks
end

local function slot_paragraph_blocks(el, slot)
  local image = nil
  for _, inline in ipairs(el.content) do
    if is_page_break_image(inline) then
      image = inline
      break
    end
  end
  if image == nil then
    return nil
  end
  local full_page = has_full_page_layout(image)
  local fit = has_full_page_fit(image)
  local cleaned, anchor = strip_page_break_layout(image)
  if full_page then
    return slot_image_page_blocks(full_page_image_blocks(cleaned, fit, false), slot)
  end
  local position = page_break_position(anchor)
  local inner = {}
  local vertical = vertical_setup(position)
  if vertical ~= '' then
    table.insert(inner, pandoc.RawBlock('latex', '\\makeatletter' .. vertical .. '\\makeatother'))
  end
  table.insert(inner, pandoc.RawBlock(
    'latex',
    '\\begin{figure}[p]' .. horizontal_environment_command(position)
  ))
  table.insert(inner, pandoc.Para({ cleaned }))
  table.insert(inner, pandoc.RawBlock('latex', '\\end{figure}'))
  table.insert(inner, pandoc.RawBlock('latex', '\\clearpage'))
  local restore = vertical_restore(position)
  if restore ~= '' then
    table.insert(inner, pandoc.RawBlock('latex', restore))
  end
  return slot_image_page_blocks(inner, slot)
end

local function figure_page_break_blocks(el, include_leading_clear)
  local anchor = strip_figure_page_break_layout(el)
  local position = page_break_position(anchor)
  if is_centered_page_break(position) then
    local blocks = {}
    if include_leading_clear then
      table.insert(blocks, pandoc.RawBlock('latex', '\\clearpage'))
    end
    table.insert(blocks, pandoc.RawBlock('latex', '\\makeatletter' .. page_break_figure_placement .. '\\makeatother'))
    table.insert(blocks, el)
    table.insert(blocks, pandoc.RawBlock('latex', '\\makeatletter' .. page_break_figure_restore .. '\\makeatother'))
    table.insert(blocks, pandoc.RawBlock('latex', '\\clearpage'))
    return blocks
  end
  local setup = '\\makeatletter' .. page_break_figure_placement .. vertical_setup(position)
    .. caption_override(position) .. '\\makeatother' .. horizontal_override(position)
  local restore = horizontal_restore(position)
    .. '\\makeatletter' .. caption_restore(position) .. page_break_figure_restore .. '\\makeatother'
  local blocks = {}
  if include_leading_clear then
    table.insert(blocks, pandoc.RawBlock('latex', '\\clearpage'))
  end
  table.insert(blocks, pandoc.RawBlock('latex', setup))
  table.insert(blocks, el)
  table.insert(blocks, pandoc.RawBlock('latex', restore))
  table.insert(blocks, pandoc.RawBlock('latex', '\\clearpage'))
  local restore_vertical = vertical_restore(position)
  if restore_vertical ~= '' then
    table.insert(blocks, pandoc.RawBlock('latex', restore_vertical))
  end
  return blocks
end

function Div(el)
  if has_class(el, 'scene-break') then
    local content = escape_latex_text(pandoc.utils.stringify(el.content))
    return pandoc.RawBlock('latex', '\\irieSceneBreak{' .. content .. '}')
  end

  if has_class(el, 'dedication') then
    local blocks = { pandoc.RawBlock('latex', '\\begin{irieDedication}') }
    for _, block in ipairs(el.content) do
      table.insert(blocks, block)
    end
    table.insert(blocks, pandoc.RawBlock('latex', '\\end{irieDedication}'))
    table.insert(blocks, pandoc.RawBlock('latex', '\\irieDedicationBlankPage'))
    return blocks
  end

  if has_class(el, 'copyright') then
    local blocks = {
      pandoc.RawBlock('latex', '\\begin{irieCopyright}'),
      pandoc.RawBlock('latex', '\\begingroup\\setlength{\\parskip}{0.75em}'),
    }
    for _, block in ipairs(el.content) do
      table.insert(blocks, block)
    end
    table.insert(blocks, pandoc.RawBlock('latex', '\\endgroup'))
    table.insert(blocks, pandoc.RawBlock('latex', '\\end{irieCopyright}'))
    return blocks
  end

  if has_class(el, 'copyright-disclaimer') then
    local blocks = { pandoc.RawBlock('latex', '\\begin{irieCopyrightDisclaimer}') }
    for _, block in ipairs(el.content) do
      table.insert(blocks, block)
    end
    table.insert(blocks, pandoc.RawBlock('latex', '\\end{irieCopyrightDisclaimer}'))
    return blocks
  end

  if has_class(el, 'previous-books-list') then
    local blocks = { pandoc.RawBlock('latex', previous_books_start_marker) }
    for _, block in ipairs(el.content) do
      table.insert(blocks, block)
    end
    table.insert(blocks, pandoc.RawBlock('latex', previous_books_end_marker))
    return blocks
  end

  return nil
end

local function figure_full_page_layout(figure)
  for _, block in ipairs(figure.content) do
    if block.content ~= nil then
      for _, inline in ipairs(block.content) do
        if has_full_page_layout(inline) then
          return true, has_full_page_fit(inline)
        end
      end
    end
  end
  return false, false
end

local function clean_figure_page_break_images(figure)
  local first_image = nil
  for _, block in ipairs(figure.content) do
    if block.content ~= nil then
      for index, inline in ipairs(block.content) do
        if is_page_break_image(inline) then
          local cleaned = strip_page_break_layout(inline)
          block.content[index] = cleaned
          if first_image == nil then
            first_image = cleaned
          end
        end
      end
    end
  end
  return first_image
end

function Figure(el)
  local full_page, fit = figure_full_page_layout(el)
  if full_page then
    local image = clean_figure_page_break_images(el)
    local slot = consume_pending_content_image_slot()
    local blocks = full_page_image_blocks(image, fit, slot == nil)
    if slot ~= nil then
      return slot_image_page_blocks(blocks, slot)
    end
    return blocks
  end
  if not figure_has_page_break_image(el) then
    return nil
  end
  local slot = consume_pending_content_image_slot()
  if slot ~= nil then
    return slot_image_page_blocks(figure_page_break_blocks(el, false), slot)
  end
  return figure_page_break_blocks(el, true)
end

function Para(el)
  local slot = consume_pending_content_image_slot()
  if slot ~= nil then
    local blocks = slot_paragraph_blocks(el, slot)
    if blocks ~= nil then
      return blocks
    end
  end
  local page_break_blocks = page_break_paragraph(el)
  if page_break_blocks ~= nil then
    return page_break_blocks
  end
  return emergency_page_line_blocks(el)
end

function Blocks(blocks)
  local next_blocks = {}
  local index = 1

  while index <= #blocks do
    local block = blocks[index]
    local next_block = blocks[index + 1]
    local close_block = blocks[index + 2]

    if is_latex_raw_text(block, '\\irieDedicationBlankPage')
      and next_block ~= nil
      and next_block.t == 'RawBlock'
      and next_block.format:match('latex')
      and next_block.text == slot_after_dedication_marker then
      index = index + 2
    elseif block.t == 'RawBlock'
      and block.format:match('html')
      and block.text:match([=[<p%s+class=["']subtitle["']]=])
      and next_block ~= nil
      and close_block ~= nil
      and close_block.t == 'RawBlock'
      and close_block.format:match('html')
      and close_block.text:match('</p>') then
      table.insert(next_blocks, pandoc.RawBlock('latex', '\\begin{irieSubtitle}'))
      table.insert(next_blocks, next_block)
      table.insert(next_blocks, pandoc.RawBlock('latex', '\\end{irieSubtitle}'))
      index = index + 3
    elseif is_latex_raw_text(block, '\\end{irieCopyright}')
      and next_block ~= nil
      and is_latex_raw_text(close_block, previous_books_start_marker) then
      table.insert(next_blocks, pandoc.RawBlock('latex', '\\par\\vspace{\\baselineskip}'))
      table.insert(next_blocks, next_block)
      index = index + 3

      while index <= #blocks and not is_latex_raw_text(blocks[index], previous_books_end_marker) do
        table.insert(next_blocks, blocks[index])
        index = index + 1
      end

      table.insert(next_blocks, block)

      if index <= #blocks then
        index = index + 1
      end
    elseif is_latex_raw_text(block, '\\end{irieCopyright}')
      and is_latex_raw_text(next_block, previous_books_start_marker) then
      table.insert(next_blocks, pandoc.RawBlock('latex', '\\par\\vspace{\\baselineskip}'))
      index = index + 2

      while index <= #blocks and not is_latex_raw_text(blocks[index], previous_books_end_marker) do
        table.insert(next_blocks, blocks[index])
        index = index + 1
      end

      table.insert(next_blocks, block)

      if index <= #blocks then
        index = index + 1
      end
    elseif is_latex_raw_text(block, previous_books_start_marker)
      or is_latex_raw_text(block, previous_books_end_marker) then
      index = index + 1
    else
      table.insert(next_blocks, block)
      index = index + 1
    end
  end

  pending_content_image_slot = nil
  return next_blocks
end

-- On an already-full page, only the last paragraph before a structural break
-- may use the emergency line, so two short paragraphs are not partly split.
local function block_starts_new_region(block)
  if block.t == 'Header' then
    return block.level == 1
  end
  if block.t ~= 'RawBlock' or not block.format:match('latex') then
    return false
  end
  return block.text:find('\\irieClearToEvenPage', 1, true) ~= nil
    or block.text:find('\\irieSceneBreak', 1, true) ~= nil
end

function Pandoc(doc)
  local out = {}
  local blocks = doc.blocks
  for i, block in ipairs(blocks) do
    local next_block = blocks[i + 1]
    local last_before_break = block.t == 'Para'
      and (next_block == nil or block_starts_new_region(next_block))
    if last_before_break then
      local prev = out[#out]
      if prev ~= nil
        and prev.t == 'RawBlock'
        and prev.format:match('latex')
        and prev.text:match('^\\irieEmergencyPageLine') then
        prev.text = '\\global\\irieAllowFullPageExtensiontrue' .. prev.text
      end
    end
    table.insert(out, block)
  end
  doc.blocks = out
  return doc
end
"#;

fn escape_latex_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace('%', "\\%")
        .replace('#', "\\#")
        .replace('&', "\\&")
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct PdfTitlePageMetadata {
    style: Option<String>,
    series_name: Option<String>,
    series_position: Option<u32>,
    series_star: Option<String>,
}

fn read_pdf_title_page_metadata(
    metadata_path: &Path,
) -> Result<PdfTitlePageMetadata, IrieBookError> {
    let style = read_title_page_style_from_metadata(metadata_path)?;
    let series = read_title_page_series_from_metadata(metadata_path)?;
    let series_star = read_title_page_series_star_from_metadata(metadata_path)?;

    let (series_name, series_position) = match series {
        Some((name, position)) => (Some(name), position),
        None => (None, None),
    };

    Ok(PdfTitlePageMetadata {
        style,
        series_name,
        series_position,
        series_star,
    })
}

fn build_pdf_title_page_commands(
    metadata: &PdfTitlePageMetadata,
    title_page: &crate::utilities::types::PdfProfileTitlePageDocument,
) -> String {
    let style = metadata.style.as_deref().unwrap_or("classic");
    let (title_style, author_style, series_style) = match style {
        "minimal" => (
            r#"\LARGE\bfseries"#,
            r#"\large\addfontfeatures{LetterSpace=12}"#,
            r#"\normalsize\addfontfeatures{LetterSpace=8}"#,
        ),
        "ornate" => (
            r#"\Huge\bfseries\addfontfeatures{LetterSpace=10}"#,
            r#"\large\addfontfeatures{LetterSpace=24}"#,
            r#"\normalsize\addfontfeatures{LetterSpace=16}"#,
        ),
        _ => (
            r#"\huge\bfseries"#,
            r#"\large\addfontfeatures{LetterSpace=20}"#,
            r#"\normalsize\addfontfeatures{LetterSpace=12}"#,
        ),
    };

    let top_stars = metadata
        .series_name
        .as_ref()
        .map(|_| build_top_star_group(metadata.series_position, metadata.series_star.as_deref()));
    let render_top_stars = if let Some(stars) = top_stars {
        format!(
            "{{\\irieTitlePageTopStarsStyle {}\\par}}\\vspace{{1.4em}}",
            escape_latex_text(&stars)
        )
    } else {
        String::new()
    };

    let render_series = if let Some(series_name) = metadata.series_name.as_deref() {
        format!(
            "\\vspace{{1.4em}}{{\\irieTitlePageSeriesStyle\\MakeUppercase{{{}}}\\par}}",
            escape_latex_text(series_name)
        )
    } else {
        String::new()
    };

    let bottom_lines = title_page
        .bottom_lines
        .iter()
        .map(|line| line.text.trim())
        .filter(|line| !line.is_empty())
        .map(|line| {
            format!(
                "{{\\irieTitlePageBottomStyle {}\\par}}",
                escape_latex_text(line)
            )
        })
        .collect::<Vec<_>>()
        .join("\\vspace{0.25em}");

    format!(
        r#"\newcommand{{\irieTitlePageTitleStyle}}{{{}}}
\newcommand{{\irieTitlePageAuthorStyle}}{{{}}}
\newcommand{{\irieTitlePageTopStarsStyle}}{{\normalsize\iriesymbolfont\addfontfeatures{{LetterSpace=18}}}}
\newcommand{{\irieTitlePageSeriesStyle}}{{{}}}
\newcommand{{\irieTitlePageBottomStyle}}{{\normalsize}}
\newcommand{{\irieRenderTitlePageTopStars}}{{{}}}
\newcommand{{\irieRenderTitlePageSeries}}{{{}}}
\newcommand{{\irieRenderTitlePageBottom}}{{{}}}
"#,
        title_style, author_style, series_style, render_top_stars, render_series, bottom_lines
    )
}

fn escape_latex_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\textbackslash{}"),
            '{' => escaped.push_str("\\{"),
            '}' => escaped.push_str("\\}"),
            '$' => escaped.push_str("\\$"),
            '&' => escaped.push_str("\\&"),
            '#' => escaped.push_str("\\#"),
            '_' => escaped.push_str("\\_"),
            '%' => escaped.push_str("\\%"),
            '~' => escaped.push_str("\\textasciitilde{}"),
            '^' => escaped.push_str("\\textasciicircum{}"),
            _ => escaped.push(character),
        }
    }
    escaped
}

fn read_title_page_series_star_from_metadata(
    metadata_path: &Path,
) -> Result<Option<String>, IrieBookError> {
    let yaml_value = read_metadata_yaml_value(metadata_path)?;

    let star = yaml_value
        .as_mapping()
        .and_then(|mapping| {
            mapping.get(serde_yaml::Value::String(
                "title-page-series-star".to_string(),
            ))
        })
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string);

    Ok(star)
}

fn read_title_page_style_from_metadata(
    metadata_path: &Path,
) -> Result<Option<String>, IrieBookError> {
    let yaml_value = read_metadata_yaml_value(metadata_path)?;

    let style = yaml_value
        .as_mapping()
        .and_then(|mapping| mapping.get(serde_yaml::Value::String("title-page-style".to_string())))
        .and_then(|value| value.as_str())
        .and_then(normalize_title_page_style)
        .map(ToString::to_string);

    Ok(style)
}

fn read_title_page_series_from_metadata(
    metadata_path: &Path,
) -> Result<Option<(String, Option<u32>)>, IrieBookError> {
    let yaml_value = read_metadata_yaml_value(metadata_path)?;

    let Some(mapping) = yaml_value.as_mapping() else {
        return Ok(None);
    };

    let series_name = mapping
        .get(serde_yaml::Value::String(
            "belongs-to-collection".to_string(),
        ))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string);

    let series_position = mapping
        .get(serde_yaml::Value::String("group-position".to_string()))
        .and_then(|value| value.as_u64())
        .and_then(|value| u32::try_from(value).ok());

    Ok(series_name.map(|name| (name, series_position)))
}

fn read_metadata_yaml_value(metadata_path: &Path) -> Result<serde_yaml::Value, IrieBookError> {
    let metadata_text = fs::read_to_string(metadata_path).map_err(|e| IrieBookError::FileRead {
        path: metadata_path.display().to_string(),
        source: e,
    })?;

    let cleaned_yaml = metadata_text
        .lines()
        .filter(|line| *line != "---")
        .collect::<Vec<_>>()
        .join("\n");

    serde_yaml::from_str(&cleaned_yaml).map_err(|e| IrieBookError::FileRead {
        path: metadata_path.display().to_string(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
    })
}

fn normalize_title_page_style(style: &str) -> Option<&'static str> {
    match style.trim().to_ascii_lowercase().as_str() {
        "classic" => Some("classic"),
        "minimal" => Some("minimal"),
        "ornate" => Some("ornate"),
        _ => None,
    }
}

fn apply_title_page_style_to_epub(epub_path: &Path, style: &str) -> Result<bool, IrieBookError> {
    let mut entries = read_epub_entries(epub_path)?;

    let Some(title_page_index) = entries
        .iter()
        .position(|entry| entry.name == "EPUB/text/title_page.xhtml")
    else {
        return Ok(false);
    };

    let title_page = String::from_utf8(entries[title_page_index].data.clone()).map_err(|e| {
        IrieBookError::FileRead {
            path: format!("{}::EPUB/text/title_page.xhtml", epub_path.display()),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
        }
    })?;

    let Some(updated_title_page) = inject_title_page_style_class(&title_page, style) else {
        return Ok(false);
    };

    entries[title_page_index].data = updated_title_page.into_bytes();
    write_epub_entries(epub_path, &entries)?;
    Ok(true)
}

fn apply_title_page_series_to_epub(
    epub_path: &Path,
    series_name: &str,
    series_position: Option<u32>,
    series_star: Option<&str>,
) -> Result<bool, IrieBookError> {
    let mut entries = read_epub_entries(epub_path)?;

    let Some(title_page_index) = entries
        .iter()
        .position(|entry| entry.name == "EPUB/text/title_page.xhtml")
    else {
        return Ok(false);
    };

    let title_page = String::from_utf8(entries[title_page_index].data.clone()).map_err(|e| {
        IrieBookError::FileRead {
            path: format!("{}::EPUB/text/title_page.xhtml", epub_path.display()),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
        }
    })?;

    let Some(updated_title_page) =
        inject_title_page_series(&title_page, series_name, series_position, series_star)
    else {
        return Ok(false);
    };

    entries[title_page_index].data = updated_title_page.into_bytes();
    write_epub_entries(epub_path, &entries)?;
    Ok(true)
}

fn inject_title_page_style_class(title_page_xhtml: &str, style: &str) -> Option<String> {
    let section_re =
        Regex::new(r#"(<section\b[^>]*epub:type="titlepage"[^>]*\bclass=")([^"]*)(")"#).ok()?;
    let captures = section_re.captures(title_page_xhtml)?;
    let full_match = captures.get(0)?;
    let prefix = captures.get(1)?.as_str();
    let classes = captures.get(2)?.as_str();
    let suffix = captures.get(3)?.as_str();

    let mut class_tokens: Vec<String> = classes
        .split_whitespace()
        .filter(|token| !token.starts_with("title-style-"))
        .map(ToString::to_string)
        .collect();
    class_tokens.push(format!("title-style-{}", style));

    let replacement = format!("{}{}{}", prefix, class_tokens.join(" "), suffix);

    let mut updated = String::new();
    updated.push_str(&title_page_xhtml[..full_match.start()]);
    updated.push_str(&replacement);
    updated.push_str(&title_page_xhtml[full_match.end()..]);

    Some(updated)
}

fn inject_title_page_series(
    title_page_xhtml: &str,
    series_name: &str,
    series_position: Option<u32>,
    series_star: Option<&str>,
) -> Option<String> {
    let title_re = Regex::new(r#"(<h1\b[^>]*\bclass="[^"]*\btitle\b[^"]*"[^>]*>.*?</h1>)"#).ok()?;
    let title_match = title_re.find(title_page_xhtml)?;
    let title_block = &title_page_xhtml[title_match.start()..title_match.end()];

    let top_stars = build_top_star_group(series_position, series_star);

    let mut top_block = String::new();
    top_block.push_str(&format!(
        "\n  <p class=\"titlepage-top-stars\">{}</p>",
        escape_xml_text(&top_stars)
    ));

    let mut series_block = String::new();
    series_block.push_str(&format!(
        "\n  <p class=\"titlepage-series\">{}</p>",
        series_name
    ));

    let mut updated = String::new();
    updated.push_str(&title_page_xhtml[..title_match.start()]);
    updated.push_str(&top_block);
    updated.push_str(title_block);
    updated.push_str(&series_block);
    updated.push_str(&title_page_xhtml[title_match.end()..]);

    add_class_to_titlepage_section(&updated, "titlepage-has-series-stars")
}

fn build_top_star_group(series_position: Option<u32>, series_star: Option<&str>) -> String {
    let count = series_position
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| *value > 0)
        .unwrap_or(1);
    let star = series_star
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_TITLE_PAGE_SERIES_STAR);

    (0..count).map(|_| star).collect::<Vec<_>>().join(" ")
}

fn escape_xml_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn add_class_to_titlepage_section(title_page_xhtml: &str, class_name: &str) -> Option<String> {
    let section_re =
        Regex::new(r#"(<section\b[^>]*epub:type="titlepage"[^>]*\bclass=")([^"]*)(")"#).ok()?;
    let captures = section_re.captures(title_page_xhtml)?;
    let full_match = captures.get(0)?;
    let prefix = captures.get(1)?.as_str();
    let classes = captures.get(2)?.as_str();
    let suffix = captures.get(3)?.as_str();

    let mut class_tokens: Vec<String> = classes
        .split_whitespace()
        .map(ToString::to_string)
        .collect();
    if !class_tokens.iter().any(|token| token == class_name) {
        class_tokens.push(class_name.to_string());
    }

    let replacement = format!("{}{}{}", prefix, class_tokens.join(" "), suffix);

    let mut updated = String::new();
    updated.push_str(&title_page_xhtml[..full_match.start()]);
    updated.push_str(&replacement);
    updated.push_str(&title_page_xhtml[full_match.end()..]);

    Some(updated)
}

#[derive(Debug, Clone)]
struct EpubEntry {
    name: String,
    data: Vec<u8>,
    compression: zip::CompressionMethod,
    unix_mode: Option<u32>,
}

pub(crate) fn reorder_epub_frontmatter_for_custom_copyright(
    epub_path: &Path,
) -> Result<bool, IrieBookError> {
    let mut entries = read_epub_entries(epub_path)?;

    let Some(opf_index) = entries.iter().position(|e| e.name == "EPUB/content.opf") else {
        return Ok(false);
    };

    let Some(frontmatter_entry) = find_frontmatter_toc_target(&entries) else {
        return Ok(false);
    };

    let opf_content = String::from_utf8(entries[opf_index].data.clone()).map_err(|e| {
        IrieBookError::FileRead {
            path: format!("{}::EPUB/content.opf", epub_path.display()),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
        }
    })?;

    let Some(updated_opf) = reorder_spine_toc_after_href(&opf_content, &frontmatter_entry) else {
        return Ok(false);
    };

    entries[opf_index].data = updated_opf.into_bytes();
    write_epub_entries(epub_path, &entries)?;

    Ok(true)
}

fn find_frontmatter_toc_target(entries: &[EpubEntry]) -> Option<String> {
    find_text_entry_containing(entries, "previous-books-page")
        .or_else(|| find_text_entry_containing(entries, "copyright-page"))
}

fn find_text_entry_containing(entries: &[EpubEntry], marker: &str) -> Option<String> {
    entries
        .iter()
        .find(|entry| {
            entry.name.starts_with("EPUB/text/")
                && entry.name.ends_with(".xhtml")
                && String::from_utf8_lossy(&entry.data).contains(marker)
        })
        .map(|entry| entry.name.trim_start_matches("EPUB/").to_string())
}

fn reorder_spine_toc_after_href(opf_content: &str, target_href: &str) -> Option<String> {
    let item_tag_re = Regex::new(r#"<item\b[^>]*>"#).ok()?;

    let mut nav_id: Option<String> = None;
    let mut target_id: Option<String> = None;

    for m in item_tag_re.find_iter(opf_content) {
        let tag = m.as_str();
        let id = extract_attr(tag, "id")?;

        if let Some(properties) = extract_attr(tag, "properties")
            && properties.split_whitespace().any(|p| p == "nav")
        {
            nav_id = Some(id.clone());
        }

        if let Some(href) = extract_attr(tag, "href")
            && href == target_href
        {
            target_id = Some(id.clone());
        }
    }

    let nav_id = nav_id?;
    let target_id = target_id?;

    let spine_re = Regex::new(r#"(?s)(<spine\b[^>]*>)(.*?)(</spine>)"#).ok()?;
    let captures = spine_re.captures(opf_content)?;

    let full_match = captures.get(0)?;
    let spine_open = captures.get(1)?.as_str();
    let spine_inner = captures.get(2)?.as_str();
    let spine_close = captures.get(3)?.as_str();

    let mut lines: Vec<String> = spine_inner.lines().map(ToString::to_string).collect();
    let nav_marker = format!("idref=\"{}\"", nav_id);
    let target_marker = format!("idref=\"{}\"", target_id);

    let nav_index = lines
        .iter()
        .position(|line| line.contains("<itemref") && line.contains(&nav_marker))?;
    let target_index = lines
        .iter()
        .position(|line| line.contains("<itemref") && line.contains(&target_marker))?;

    if nav_index == target_index + 1 {
        return None;
    }

    let nav_line = lines.remove(nav_index);
    let mut insert_after = target_index;
    if nav_index < target_index {
        insert_after -= 1;
    }
    lines.insert(insert_after + 1, nav_line);

    let rebuilt_spine = format!("{}{}{}", spine_open, lines.join("\n"), spine_close);

    let mut updated = String::new();
    updated.push_str(&opf_content[..full_match.start()]);
    updated.push_str(&rebuilt_spine);
    updated.push_str(&opf_content[full_match.end()..]);

    Some(updated)
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let attr_re = Regex::new(&format!(r#"\b{}=\"([^\"]+)\""#, attr)).ok()?;
    attr_re
        .captures(tag)
        .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
}

fn read_epub_entries(epub_path: &Path) -> Result<Vec<EpubEntry>, IrieBookError> {
    let file = File::open(epub_path).map_err(|e| IrieBookError::FileRead {
        path: epub_path.display().to_string(),
        source: e,
    })?;

    let mut archive = zip::ZipArchive::new(file).map_err(|e| IrieBookError::FileRead {
        path: epub_path.display().to_string(),
        source: std::io::Error::other(e),
    })?;

    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| IrieBookError::FileRead {
                path: epub_path.display().to_string(),
                source: std::io::Error::other(e),
            })?;

        let name = entry
            .name()
            .map_err(|e| IrieBookError::FileRead {
                path: epub_path.display().to_string(),
                source: std::io::Error::other(e),
            })?
            .into_owned();
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|e| IrieBookError::FileRead {
                path: format!("{}::{name}", epub_path.display()),
                source: e,
            })?;

        entries.push(EpubEntry {
            name,
            data,
            compression: entry.compression(),
            unix_mode: entry.unix_mode(),
        });
    }

    Ok(entries)
}

fn write_epub_entries(epub_path: &Path, entries: &[EpubEntry]) -> Result<(), IrieBookError> {
    let temp_path = PathBuf::from(format!("{}.tmp", epub_path.display()));

    let temp_file = File::create(&temp_path).map_err(|e| IrieBookError::FileWrite {
        path: temp_path.display().to_string(),
        source: e,
    })?;

    let mut writer = zip::ZipWriter::new(temp_file);

    for entry in entries {
        let mut options = FileOptions::<()>::default().compression_method(entry.compression);
        if let Some(mode) = entry.unix_mode {
            options = options.unix_permissions(mode);
        }

        writer
            .start_file(&entry.name, options)
            .map_err(|e| IrieBookError::FileWrite {
                path: format!("{}::{}", temp_path.display(), entry.name),
                source: std::io::Error::other(e),
            })?;

        writer
            .write_all(&entry.data)
            .map_err(|e| IrieBookError::FileWrite {
                path: format!("{}::{}", temp_path.display(), entry.name),
                source: e,
            })?;
    }

    writer.finish().map_err(|e| IrieBookError::FileWrite {
        path: temp_path.display().to_string(),
        source: std::io::Error::other(e),
    })?;

    std::fs::rename(&temp_path, epub_path).map_err(|e| IrieBookError::FileWrite {
        path: epub_path.display().to_string(),
        source: e,
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::io::Write;
    use tempfile::TempDir;
    use zip::ZipWriter;
    use zip::write::FileOptions;

    #[test]
    fn pandoc_converter_implements_trait() {
        let converter = PandocConverter;
        // This test just verifies the trait is implemented correctly
        // Actual pandoc execution would require pandoc to be installed
        let _ = converter;
    }

    #[test]
    fn build_pandoc_command_includes_cover_arg_when_cover_path_is_present() {
        let command = build_pandoc_command(
            Path::new("fixed.md"),
            Path::new("book.epub"),
            "default.css",
            Path::new("metadata.yaml"),
            Some(Path::new("cover.jpg")),
            Path::new("book"),
        );

        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();

        assert!(args.contains(&"--epub-cover-image".to_string()));
        assert!(args.contains(&"cover.jpg".to_string()));
        assert!(args.contains(&"--resource-path".to_string()));
        assert!(args.contains(&"book".to_string()));
    }

    #[test]
    fn build_pandoc_command_omits_cover_arg_when_cover_path_is_absent() {
        let command = build_pandoc_command(
            Path::new("fixed.md"),
            Path::new("book.epub"),
            "default.css",
            Path::new("metadata.yaml"),
            None,
            Path::new("book"),
        );

        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();

        assert!(!args.contains(&"--epub-cover-image".to_string()));
        assert!(!args.contains(&"cover.jpg".to_string()));
    }

    #[test]
    fn resource_path_for_a_bare_relative_input_is_the_current_directory() {
        assert_eq!(
            book_resource_path(Path::new("book.md")).unwrap(),
            fs::canonicalize(".").unwrap()
        );
    }

    #[test]
    fn build_pdf_pandoc_command_uses_print_settings() {
        let config = PdfConfig::default();
        let command = build_pdf_pandoc_command(
            Path::new("fixed.md"),
            Path::new("book.pdf"),
            Path::new("metadata.yaml"),
            &config,
            Path::new("pdf-style.tex"),
            Path::new("pdf-style.lua"),
            Path::new("book"),
        );

        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();

        assert!(args.contains(&"fixed.md".to_string()));
        assert!(args.contains(&"book.pdf".to_string()));
        assert!(args.contains(&"--resource-path".to_string()));
        assert!(args.contains(&"book".to_string()));
        assert!(args.contains(&"--pdf-engine".to_string()));
        assert!(!args.contains(&"--toc".to_string()));
        assert!(args.iter().any(|a| a.ends_with("xelatex")));
        assert!(args.contains(&"--metadata-file".to_string()));
        assert!(args.contains(&"metadata.yaml".to_string()));
        assert!(args.contains(&"-M".to_string()));
        assert!(args.contains(&"has-frontmatter=false".to_string()));
        assert!(args.contains(&"mainfont=Liberation Serif".to_string()));
        assert!(args.contains(&"fontsize=11pt".to_string()));
        assert!(args.contains(&"linestretch=1.2".to_string()));
        assert!(args.contains(&"geometry:paperwidth=5.5in".to_string()));
        assert!(args.contains(&"geometry:paperheight=8.5in".to_string()));
        assert!(args.contains(&"geometry:inner=2.2cm".to_string()));
        assert!(args.contains(&"geometry:outer=1.8cm".to_string()));
        assert!(args.contains(&"geometry:top=1.8cm".to_string()));
        assert!(args.contains(&"geometry:bottom=1.8cm".to_string()));
        assert!(args.contains(&"geometry:footskip=0.85cm".to_string()));
        assert!(args.contains(&"documentclass=scrbook".to_string()));
        assert!(args.contains(&"classoption=twoside".to_string()));
        assert!(args.contains(&"classoption=open=any".to_string()));
        assert!(args.contains(&"--include-in-header".to_string()));
        assert!(args.contains(&"pdf-style.tex".to_string()));
        assert!(args.contains(&"--lua-filter".to_string()));
        assert!(args.contains(&"pdf-style.lua".to_string()));
        assert!(!args.contains(&"--include-before-body".to_string()));
    }

    #[test]
    fn build_pdf_pandoc_command_removes_appimage_environment() {
        let config = PdfConfig::default();
        let command = build_pdf_pandoc_command(
            Path::new("fixed.md"),
            Path::new("book.pdf"),
            Path::new("metadata.yaml"),
            &config,
            Path::new("pdf-style.tex"),
            Path::new("pdf-style.lua"),
            Path::new("book"),
        );

        for expected in command::appimage_environment_keys() {
            assert!(
                command
                    .get_envs()
                    .any(|(key, value)| key == *expected && value.is_none()),
                "{expected} was not removed"
            );
        }
    }

    #[test]
    fn write_pdf_latex_header_references_first_page_cover() {
        let temp_dir = TempDir::new().unwrap();
        let output_pdf = temp_dir.path().join("book.pdf");
        let cover_path = temp_dir.path().join("cover.jpg");
        let image = image::ImageBuffer::<image::Rgb<u8>, Vec<u8>>::new(800, 1200);
        image.save(&cover_path).unwrap();

        let include_path = write_pdf_latex_header(
            &output_pdf,
            Some(&cover_path),
            &PdfConfig::default(),
            &PdfTitlePageMetadata::default(),
        )
        .unwrap();
        let include = std::fs::read_to_string(include_path).unwrap();

        assert!(include.contains("\\AtBeginDocument{\\irieCoverPage}"));
        assert!(!include.contains("\\clearpage\n  \\thispagestyle{empty}"));
        assert!(include.contains("\\usepackage{eso-pic}"));
        assert!(include.contains("\\AddToShipoutPictureBG*"));
        assert!(include.contains("\\AtPageLowerLeft"));
        assert!(include.contains("\\includegraphics"));
        assert!(include.contains("cover.jpg"));
        assert!(include.contains("\\thispagestyle{empty}"));
        assert!(!include.contains("\\newgeometry{margin=0pt}"));
        assert!(include.contains("clip"));
    }

    #[test]
    fn write_pdf_latex_header_contains_epub_style_mirror() {
        let temp_dir = TempDir::new().unwrap();
        let output_pdf = temp_dir.path().join("book.pdf");

        let include_path = write_pdf_latex_header(
            &output_pdf,
            None,
            &PdfConfig::default(),
            &PdfTitlePageMetadata::default(),
        )
        .unwrap();
        let include = std::fs::read_to_string(include_path).unwrap();

        assert!(include.contains("\\newenvironment{irieSubtitle}"));
        assert!(include.contains("\\newcommand{\\irieSceneBreak}"));
        assert!(include.contains("\\newcommand{\\irieSceneBreak}[1]"));
        assert!(include.contains("\\ifstrempty{#1}{❦}{#1}"));
        assert!(include.contains("\\newenvironment{irieDedication}"));
        assert!(include.contains("\\newenvironment{irieCopyright}"));
        assert!(include.contains("\\usepackage{indentfirst}"));
        assert!(include.contains("\\usepackage{scrlayer-scrpage}"));
        assert!(include.contains("\\hyphenpenalty=10000"));
        assert!(include.contains("\\exhyphenpenalty=10000"));
        assert!(include.contains("\\emergencystretch=2em"));
        assert!(include.contains("\\newcommand{\\irieCenteredPageNumber}"));
        assert!(include.contains("\\cfoot*{\\irieCenteredPageNumber}"));
        assert!(include.contains("\\ifirieMainMatterStarted"));
        assert!(include.contains("\\pretocmd{\\chapter}"));
        assert!(include.contains("\\cleardoublepage"));
        assert!(include.contains("\\addtokomafont{chapter}"));
        assert!(include.contains("\\renewcommand{\\raggedchapter}{\\centering}"));
        assert!(include.contains("\\renewcommand{\\chapterlinesformat}[3]{#2\\MakeUppercase{#3}}"));
        assert!(include.contains("\\chapterheadstartvskip"));
        assert!(include.contains("\\chapterheadendvskip"));
        assert!(include.contains("\\renewcommand{\\maketitle}"));
        assert!(!include.contains("\\setcounter{page}"));
        assert!(include.contains("\\pagestyle{scrheadings}"));
        assert!(!include.contains("\\begin{titlepage}"));
        assert!(!include.contains(
            "\\clearpage\n  \\thispagestyle{empty}\n  \\pagestyle{empty}\n  \\begingroup"
        ));
        assert!(!include.contains("\\AtBeginDocument{\\irieCoverPage}"));
    }

    #[test]
    fn write_pdf_latex_header_renders_profile_title_page_bottom_lines() {
        let temp_dir = TempDir::new().unwrap();
        let output_pdf = temp_dir.path().join("book.pdf");
        let mut config = PdfConfig::default();
        config.title_page.bottom_lines = vec![
            crate::utilities::types::PdfProfileTitlePageLine {
                text: "Editura Celestium".to_string(),
                style: None,
            },
            crate::utilities::types::PdfProfileTitlePageLine {
                text: "Oradea|2026".to_string(),
                style: None,
            },
        ];

        let include_path =
            write_pdf_latex_header(&output_pdf, None, &config, &PdfTitlePageMetadata::default())
                .unwrap();
        let include = std::fs::read_to_string(include_path).unwrap();

        assert!(include.contains("\\irieRenderTitlePageBottom"));
        assert!(include.contains("Editura Celestium"));
        assert!(include.contains("Oradea|2026"));
        assert!(include.contains("\\vfill\n  \\irieRenderTitlePageBottom"));
    }

    #[test]
    fn write_pdf_latex_header_does_not_force_extra_blank_page_after_dedication() {
        let temp_dir = TempDir::new().unwrap();
        let output_pdf = temp_dir.path().join("book.pdf");

        let include_path = write_pdf_latex_header(
            &output_pdf,
            None,
            &PdfConfig::default(),
            &PdfTitlePageMetadata::default(),
        )
        .unwrap();
        let include = std::fs::read_to_string(include_path).unwrap();

        assert!(!include.contains("\\irieBlankPage"));
        assert!(include.contains("{\\thispagestyle{empty}\\vspace*{\\fill}\\begin{center}"));
        assert!(include.contains("{\\end{center}\\vspace*{\\fill}\\clearpage}"));
        assert!(include.contains("\\newcommand{\\irieDedicationBlankPage}"));
        assert!(include.contains("\\newcommand{\\irieClearToEvenPage}"));
        assert!(include.contains("\\ifodd\\value{page}"));
        assert!(include.contains("\\newif\\ifirieForceNextChapterRecto"));
        assert!(!include.contains("\\newenvironment{irieDedication}\n  {\\clearpage"));
        assert!(!include.contains("\\irieDedicationOpening"));
    }

    #[test]
    fn write_pdf_lua_filter_maps_epub_semantics() {
        let temp_dir = TempDir::new().unwrap();
        let output_pdf = temp_dir.path().join("book.pdf");

        let filter_path = write_pdf_lua_filter(&output_pdf).unwrap();
        let filter = std::fs::read_to_string(filter_path).unwrap();

        assert!(filter.contains("irieSubtitle"));
        assert!(filter.contains("irieSceneBreak"));
        assert!(filter.contains("escape_latex_text(pandoc.utils.stringify(el.content))"));
        assert!(filter.contains("'\\\\irieSceneBreak{' .. content .. '}'"));
        assert!(filter.contains("['#'] = '\\\\#'"));
        assert!(filter.contains("irieDedication"));
        assert!(filter.contains("irieCopyright"));
        assert!(filter.contains("previous-books-page"));
        assert!(filter.contains("content-image-page"));
        assert!(filter.contains("return {}"));
        assert!(filter.contains("IRIE_CONTENT_IMAGE_SLOT"));
        assert!(filter.contains("irieClearToEvenPage"));
        assert!(filter.contains("irieDedicationBlankPage"));
        assert!(filter.contains("irieForceNextChapterRecto"));
        assert!(filter.contains("return pandoc.RawBlock('latex', '\\\\clearpage')"));
        assert!(filter.contains("heading = heading .. ':'"));
        assert!(filter.contains("pandoc.Para({ pandoc.Str(heading) })"));
        assert!(filter.contains("previous-books-list"));
        assert!(filter.contains("IRIE_PREVIOUS_BOOKS_LIST_START"));
        assert!(filter.contains("IRIE_PREVIOUS_BOOKS_LIST_END"));
        assert!(filter.contains("is_latex_raw_text(block, '\\\\end{irieCopyright}')"));
        assert!(filter.contains("baselineskip"));
    }

    #[test]
    fn resolve_cover_path_allows_missing_cover_when_embedding_disabled() {
        let temp_dir = TempDir::new().unwrap();
        let input_path = temp_dir.path().join("book.md");
        std::fs::write(&input_path, "# Book").unwrap();

        let cover_path = resolve_cover_path(&input_path, false).unwrap();

        assert!(cover_path.is_none());
    }

    #[test]
    fn resolve_cover_path_requires_cover_when_embedding_enabled() {
        let temp_dir = TempDir::new().unwrap();
        let input_path = temp_dir.path().join("book.md");
        std::fs::write(&input_path, "# Book").unwrap();

        let result = resolve_cover_path(&input_path, true);

        assert!(result.is_err());
    }

    #[test]
    fn resolve_cover_path_ignores_legacy_pdf_profile_artwork() {
        let temp_dir = TempDir::new().unwrap();
        let input_path = temp_dir.path().join("book.md");
        std::fs::write(&input_path, "# Book").unwrap();
        let root_cover = temp_dir.path().join("cover.jpg");
        std::fs::write(&root_cover, b"root").unwrap();
        let profile = crate::utilities::types::PdfPageProfile::default();
        let profile_cover = file::get_pdf_profile_file(&input_path, profile, "cover.jpg").unwrap();
        std::fs::create_dir_all(profile_cover.parent().unwrap()).unwrap();
        std::fs::write(&profile_cover, b"profile").unwrap();

        let resolved = resolve_cover_path(&input_path, true).unwrap();

        assert_eq!(resolved.as_deref(), Some(root_cover.as_path()));
    }

    #[test]
    fn reorders_toc_after_last_generated_frontmatter_page_in_epub_spine() {
        let temp_dir = TempDir::new().unwrap();
        let epub_path = temp_dir.path().join("book.epub");

        let file = std::fs::File::create(&epub_path).unwrap();
        let mut zip = ZipWriter::new(file);
        let options = FileOptions::<()>::default();

        let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="3.0" xmlns="http://www.idpf.org/2007/opf">
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav" />
    <item id="ch001_xhtml" href="text/ch001.xhtml" media-type="application/xhtml+xml" />
    <item id="ch002_xhtml" href="text/ch002.xhtml" media-type="application/xhtml+xml" />
    <item id="ch003_xhtml" href="text/ch003.xhtml" media-type="application/xhtml+xml" />
  </manifest>
  <spine>
    <itemref idref="nav" />
    <itemref idref="ch001_xhtml" />
    <itemref idref="ch002_xhtml" />
    <itemref idref="ch003_xhtml" />
  </spine>
</package>
"#;

        let copyright_page =
            r#"<html><body><section class="copyright-page"></section></body></html>"#;
        let dedication_page =
            r#"<html><body><section class="dedication-page"></section></body></html>"#;
        let previous_books_page =
            r#"<html><body><section class="previous-books-page"></section></body></html>"#;

        zip.start_file("EPUB/content.opf", options).unwrap();
        zip.write_all(opf.as_bytes()).unwrap();
        zip.start_file("EPUB/text/ch001.xhtml", options).unwrap();
        zip.write_all(copyright_page.as_bytes()).unwrap();
        zip.start_file("EPUB/text/ch002.xhtml", options).unwrap();
        zip.write_all(previous_books_page.as_bytes()).unwrap();
        zip.start_file("EPUB/text/ch003.xhtml", options).unwrap();
        zip.write_all(dedication_page.as_bytes()).unwrap();
        zip.finish().unwrap();

        let entries = read_epub_entries(&epub_path).unwrap();
        assert_eq!(
            find_frontmatter_toc_target(&entries).as_deref(),
            Some("text/ch002.xhtml")
        );

        let changed = reorder_epub_frontmatter_for_custom_copyright(&epub_path).unwrap();
        assert!(changed, "Expected EPUB spine to be reordered");

        let file = std::fs::File::open(&epub_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut updated_opf = String::new();
        archive
            .by_name("EPUB/content.opf")
            .unwrap()
            .read_to_string(&mut updated_opf)
            .unwrap();

        let nav_idx = updated_opf.find("<itemref idref=\"nav\" />").unwrap();
        let copyright_idx = updated_opf
            .find("<itemref idref=\"ch001_xhtml\" />")
            .unwrap();
        let previous_books_idx = updated_opf
            .find("<itemref idref=\"ch002_xhtml\" />")
            .unwrap();
        assert!(
            copyright_idx < previous_books_idx,
            "Expected previous-books itemref to remain after copyright itemref"
        );
        assert!(
            nav_idx > previous_books_idx,
            "Expected nav itemref to come after previous-books itemref"
        );
    }

    #[test]
    fn reorders_toc_after_copyright_when_no_previous_books_page_exists() {
        let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="3.0" xmlns="http://www.idpf.org/2007/opf">
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav" />
    <item id="ch001_xhtml" href="text/ch001.xhtml" media-type="application/xhtml+xml" />
  </manifest>
  <spine>
    <itemref idref="nav" />
    <itemref idref="ch001_xhtml" />
  </spine>
</package>
"#;

        let updated = reorder_spine_toc_after_href(opf, "text/ch001.xhtml").unwrap();

        let nav_idx = updated.find("<itemref idref=\"nav\" />").unwrap();
        let copyright_idx = updated.find("<itemref idref=\"ch001_xhtml\" />").unwrap();
        assert!(nav_idx > copyright_idx);
    }

    #[test]
    fn reads_title_page_style_from_metadata_with_frontmatter() {
        let temp_dir = TempDir::new().unwrap();
        let metadata_path = temp_dir.path().join("metadata.yaml");
        std::fs::write(
            &metadata_path,
            "---\ntitle: Test\nauthor: Jane\ntitle-page-style: ornate\n---\n",
        )
        .unwrap();

        let style = read_title_page_style_from_metadata(&metadata_path).unwrap();
        assert_eq!(style.as_deref(), Some("ornate"));
    }

    #[test]
    fn reads_title_page_series_from_metadata_with_frontmatter() {
        let temp_dir = TempDir::new().unwrap();
        let metadata_path = temp_dir.path().join("metadata.yaml");
        std::fs::write(
            &metadata_path,
            "---\ntitle: Test\nauthor: Jane\nbelongs-to-collection: Saga\ngroup-position: 3\n---\n",
        )
        .unwrap();

        let series = read_title_page_series_from_metadata(&metadata_path).unwrap();
        assert_eq!(series, Some(("Saga".to_string(), Some(3))));
    }

    #[test]
    fn reads_pdf_title_page_metadata_from_frontmatter() {
        let temp_dir = TempDir::new().unwrap();
        let metadata_path = temp_dir.path().join("metadata.yaml");
        std::fs::write(
            &metadata_path,
            "---\ntitle: Test\nauthor: Jane\ntitle-page-style: ornate\nbelongs-to-collection: Saga\ngroup-position: 3\n---\n",
        )
        .unwrap();

        let metadata = read_pdf_title_page_metadata(&metadata_path).unwrap();
        assert_eq!(
            metadata,
            PdfTitlePageMetadata {
                style: Some("ornate".to_string()),
                series_name: Some("Saga".to_string()),
                series_position: Some(3),
                series_star: None,
            }
        );
    }

    #[test]
    fn write_pdf_latex_header_includes_series_stars_and_series_name() {
        let temp_dir = TempDir::new().unwrap();
        let output_pdf = temp_dir.path().join("book.pdf");

        let include_path = write_pdf_latex_header(
            &output_pdf,
            None,
            &PdfConfig::default(),
            &PdfTitlePageMetadata {
                style: None,
                series_name: Some("Saga".to_string()),
                series_position: Some(3),
                series_star: None,
            },
        )
        .unwrap();
        let include = std::fs::read_to_string(include_path).unwrap();

        assert!(include.contains("✦ ✦ ✦"));
        assert!(include.contains("\\irieTitlePageTopStarsStyle"));
        assert!(include.contains("\\irieTitlePageSeriesStyle\\MakeUppercase{Saga}"));
    }

    #[test]
    fn write_pdf_latex_header_applies_ornate_title_page_style() {
        let temp_dir = TempDir::new().unwrap();
        let output_pdf = temp_dir.path().join("book.pdf");

        let include_path = write_pdf_latex_header(
            &output_pdf,
            None,
            &PdfConfig::default(),
            &PdfTitlePageMetadata {
                style: Some("ornate".to_string()),
                series_name: None,
                series_position: None,
                series_star: None,
            },
        )
        .unwrap();
        let include = std::fs::read_to_string(include_path).unwrap();

        assert!(include.contains("\\newcommand{\\irieTitlePageTitleStyle}{\\Huge\\bfseries\\addfontfeatures{LetterSpace=10}}"));
        assert!(include.contains(
            "\\newcommand{\\irieTitlePageAuthorStyle}{\\large\\addfontfeatures{LetterSpace=24}}"
        ));
        assert!(include.contains("\\newcommand{\\irieTitlePageSeriesStyle}{\\normalsize\\addfontfeatures{LetterSpace=16}}"));
    }

    #[test]
    fn applies_title_page_style_class_in_epub() {
        let temp_dir = TempDir::new().unwrap();
        let epub_path = temp_dir.path().join("book.epub");

        let file = std::fs::File::create(&epub_path).unwrap();
        let mut zip = ZipWriter::new(file);
        let options = FileOptions::<()>::default();

        let title_page = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body epub:type="frontmatter">
<section epub:type="titlepage" class="titlepage">
  <h1 class="title">Book</h1>
  <p class="author">Author</p>
</section>
</body>
</html>
"#;

        zip.start_file("EPUB/text/title_page.xhtml", options)
            .unwrap();
        zip.write_all(title_page.as_bytes()).unwrap();
        zip.finish().unwrap();

        let changed = apply_title_page_style_to_epub(&epub_path, "ornate").unwrap();
        assert!(changed, "Expected title page style class to be applied");

        let file = std::fs::File::open(&epub_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut updated_title_page = String::new();
        archive
            .by_name("EPUB/text/title_page.xhtml")
            .unwrap()
            .read_to_string(&mut updated_title_page)
            .unwrap();

        assert!(
            updated_title_page.contains("class=\"titlepage title-style-ornate\""),
            "Expected style class on title page section"
        );
    }

    #[test]
    fn applies_series_info_in_epub_title_page() {
        let temp_dir = TempDir::new().unwrap();
        let epub_path = temp_dir.path().join("book.epub");

        let file = std::fs::File::create(&epub_path).unwrap();
        let mut zip = ZipWriter::new(file);
        let options = FileOptions::<()>::default();

        let title_page = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body epub:type="frontmatter">
<section epub:type="titlepage" class="titlepage">
  <h1 class="title">Book</h1>
  <p class="author">Author</p>
</section>
</body>
</html>
"#;

        zip.start_file("EPUB/text/title_page.xhtml", options)
            .unwrap();
        zip.write_all(title_page.as_bytes()).unwrap();
        zip.finish().unwrap();

        let changed = apply_title_page_series_to_epub(&epub_path, "Saga", Some(3), None).unwrap();
        assert!(changed, "Expected title page series info to be injected");

        let file = std::fs::File::open(&epub_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut updated_title_page = String::new();
        archive
            .by_name("EPUB/text/title_page.xhtml")
            .unwrap()
            .read_to_string(&mut updated_title_page)
            .unwrap();

        assert!(
            updated_title_page.contains("<p class=\"titlepage-top-stars\">✦ ✦ ✦</p>"),
            "Expected top stars to match series index"
        );
        assert!(
            updated_title_page.contains("class=\"titlepage titlepage-has-series-stars\""),
            "Expected marker class when series stars are injected"
        );
        assert!(
            updated_title_page.contains("<p class=\"titlepage-series\">Saga</p>"),
            "Expected series name on title page"
        );
        assert!(
            !updated_title_page.contains("titlepage-series-index"),
            "Series index should not be rendered when stars are present"
        );
    }
}

#[cfg(test)]
#[path = "pandoc_line_breaking_tests.rs"]
mod line_breaking_tests;

#[cfg(test)]
#[path = "pandoc_copyright_tests.rs"]
mod copyright_tests;

#[cfg(test)]
#[path = "pandoc_style_tests.rs"]
mod style_tests;

#[cfg(test)]
#[path = "pandoc_page_break_tests.rs"]
mod page_break_tests;

#[cfg(test)]
#[path = "pandoc_image_scaling_tests.rs"]
mod image_scaling_tests;
