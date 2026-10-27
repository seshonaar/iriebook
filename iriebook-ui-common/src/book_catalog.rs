//! Stable edition classification, lineage diagnostics, and presentation-only views.

use crate::ui_state::BookInfo;
use anyhow::{Context, Result, bail, ensure};
use iriebook::{
    resource_access::translation_store::TranslationStore, utilities::translation::LanguageTag,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LineageIssue {
    MissingSource,
    AmbiguousSource,
    DuplicateEditionId,
    DuplicateSourceId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BookIdentity {
    Original {
        source_id: Option<String>,
        issues: Vec<LineageIssue>,
    },
    Translation {
        edition_id: String,
        source_id: String,
        name: String,
        source_language: String,
        target_language: String,
        source_path: Option<PathBuf>,
        issues: Vec<LineageIssue>,
    },
}

impl Default for BookIdentity {
    fn default() -> Self {
        Self::Original {
            source_id: None,
            issues: Vec::new(),
        }
    }
}

pub(crate) fn classify(books: &mut [BookInfo]) -> Result<()> {
    let mut sources: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut editions: HashMap<String, usize> = HashMap::new();
    for book in books.iter_mut() {
        let folder = book.path.as_path().parent().context("Book has no folder")?;
        book.identity = if let Some(edition) = TranslationStore::load_edition(folder)? {
            ensure!(
                TranslationStore::load_source(folder)?.is_none(),
                "Conflicting source and edition manifests in {}; resolve the folder's role before continuing",
                folder.display()
            );
            let id = edition.edition_id.to_string();
            *editions.entry(id.clone()).or_default() += 1;
            book.google_docs_sync_info = None;
            BookIdentity::Translation {
                edition_id: id,
                source_id: edition.source_id.to_string(),
                name: edition.name,
                source_language: edition.source_language.as_str().into(),
                target_language: edition.target_language.as_str().into(),
                source_path: None,
                issues: Vec::new(),
            }
        } else {
            let source_id = TranslationStore::load_source(folder)?.map(|s| s.source_id.to_string());
            if let Some(id) = &source_id {
                sources
                    .entry(id.clone())
                    .or_default()
                    .push(book.path.as_path().to_path_buf());
            }
            BookIdentity::Original {
                source_id,
                issues: Vec::new(),
            }
        };
    }
    for book in books {
        match &mut book.identity {
            BookIdentity::Original {
                source_id: Some(id),
                issues,
            } if sources[id].len() > 1 => issues.push(LineageIssue::DuplicateSourceId),
            BookIdentity::Translation {
                edition_id,
                source_id,
                source_path,
                issues,
                ..
            } => {
                match sources.get(source_id) {
                    Some(paths) if paths.len() == 1 => *source_path = Some(paths[0].clone()),
                    Some(_) => issues.push(LineageIssue::AmbiguousSource),
                    None => issues.push(LineageIssue::MissingSource),
                }
                if editions[edition_id] > 1 {
                    issues.push(LineageIssue::DuplicateEditionId);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BookListView {
    pub indices: Vec<u32>,
    pub languages: Vec<String>,
}

/// Returns indices into the *unchanged full list*, never a replacement selection list.
pub fn book_list_view(books: &[BookInfo], filter: &str) -> Result<BookListView> {
    let language = filter
        .strip_prefix("language:")
        .map(LanguageTag::parse)
        .transpose()?;
    if language.is_none() && !matches!(filter, "all" | "originals" | "translations") {
        bail!("Unknown book filter");
    }
    let mut languages = BTreeSet::new();
    if let Some(language) = &language {
        // Keep the selected language visible even when its last edition was removed.
        languages.insert(language.as_str().to_owned());
    }
    let mut indices = Vec::new();
    for (index, book) in books.iter().enumerate() {
        let translation = match &book.identity {
            BookIdentity::Translation {
                target_language, ..
            } => {
                languages.insert(target_language.clone());
                Some(target_language)
            }
            _ => None,
        };
        let visible = if let Some(language) = &language {
            translation.is_some_and(|t| t.eq_ignore_ascii_case(language.as_str()))
        } else {
            match filter {
                "originals" => translation.is_none(),
                "translations" => translation.is_some(),
                _ => true,
            }
        };
        if visible {
            indices.push(u32::try_from(index).context("Book index exceeds supported size")?);
        }
    }
    Ok(BookListView {
        indices,
        languages: languages.into_iter().collect(),
    })
}
