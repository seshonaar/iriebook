//! Diff Manager - Orchestrates diff workflow
//!
//! Coordinates DiffSourceAccess and DifferEngine to produce diff results.
//! Follows Righting Software Method - zero business logic, pure orchestration.

use crate::engines::traits::DifferEngine;
use crate::engines::translation::virtual_book::{
    self as vb, VirtualBookInputs, compose_virtual_book,
};
use crate::resource_access::diff_source::DiffSourceAccess;
use crate::utilities::diff_trimmer::{ContextConfig, trim_segments_with_context};
use crate::utilities::editorial::EditorialState;
use crate::utilities::error::IrieBookError;
use crate::utilities::translation::{EditionManifest, SourceProject};
use crate::utilities::types::{
    DiffComparison, DiffRequest, DiffSourceId, DisplayName, RevisionDiff, SegmentType,
    WordChangeStats,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One side of a change comparison: a git revision, a working tree, or nothing.
#[derive(Clone)]
enum ChangeSide {
    Revision(String),
    Worktree(PathBuf),
    Absent,
}

impl ChangeSide {
    async fn read(
        &self,
        source: &dyn DiffSourceAccess,
        path: &str,
    ) -> Result<Option<String>, IrieBookError> {
        match self {
            Self::Absent => Ok(None),
            Self::Revision(revision) => {
                source
                    .get_content_optional(&DiffSourceId(revision.clone()), Path::new(path))
                    .await
            }
            Self::Worktree(root) => {
                let absolute = root.join(path);
                source
                    .get_content_optional(
                        &DiffSourceId(absolute.to_string_lossy().into_owned()),
                        Path::new(""),
                    )
                    .await
            }
        }
    }

    async fn exists(
        &self,
        source: &dyn DiffSourceAccess,
        path: &str,
    ) -> Result<bool, IrieBookError> {
        match self {
            Self::Absent => Ok(false),
            Self::Revision(revision) => {
                source
                    .path_exists(&DiffSourceId(revision.clone()), Path::new(path))
                    .await
            }
            Self::Worktree(root) => {
                let absolute = root.join(path);
                source
                    .path_exists(
                        &DiffSourceId(absolute.to_string_lossy().into_owned()),
                        Path::new(""),
                    )
                    .await
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct OriginalTarget {
    folder: String,
    manuscript: String,
}

#[derive(Default)]
struct DiscoveredBooks {
    editions: BTreeSet<String>,
    originals: BTreeSet<OriginalTarget>,
}

#[derive(Default)]
struct CompanionTexts {
    metadata: Option<String>,
    cover: Option<String>,
    blurb: Option<String>,
    copyright: Option<String>,
    content_images: Option<String>,
    config: Option<String>,
}

struct PreparedBook {
    file_path: String,
    display_name: Option<String>,
    inputs: VirtualBookInputs,
}

impl PreparedBook {
    fn text(&self) -> String {
        compose_virtual_book(&self.inputs)
    }
}

/// Manager for orchestrating diff operations
///
/// Coordinates fetching content from sources and computing diffs.
/// Follows the Manager pattern: orchestrates workflow, delegates logic to engines.
#[derive(Clone)]
pub struct DiffManager {
    source_access: Arc<dyn DiffSourceAccess>,
    differ: Arc<dyn DifferEngine>,
}

impl DiffManager {
    /// Create new DiffManager with injected dependencies
    pub fn new(source_access: Arc<dyn DiffSourceAccess>, differ: Arc<dyn DifferEngine>) -> Self {
        Self {
            source_access,
            differ,
        }
    }

    /// Compare two sources and produce diff result
    pub async fn compare(&self, request: &DiffRequest) -> Result<DiffComparison, IrieBookError> {
        let relative_path = Path::new(&request.relative_path);

        let left_content = self
            .source_access
            .get_content(&request.left_source, relative_path)
            .await?;
        let right_content = self
            .source_access
            .get_content(&request.right_source, relative_path)
            .await?;

        self.build_diff(
            left_content,
            right_content,
            &request.left_display_name,
            &request.right_display_name,
        )
        .await
    }

    async fn build_diff(
        &self,
        left: String,
        right: String,
        left_display_name: &DisplayName,
        right_display_name: &DisplayName,
    ) -> Result<DiffComparison, IrieBookError> {
        let differ = self.differ.clone();
        let diff = tokio::task::spawn_blocking(move || differ.diff(&left, &right))
            .await
            .map_err(|e| IrieBookError::Diff(format!("Join error: {}", e)))??;
        Ok(DiffComparison {
            left_display_name: left_display_name.clone(),
            right_display_name: right_display_name.clone(),
            diff,
        })
    }

    /// Compares two sources and returns a diff with trimmed context
    pub async fn compare_with_context(
        &self,
        request: &DiffRequest,
        context_config: ContextConfig,
    ) -> Result<DiffComparison, IrieBookError> {
        let comparison = self.compare(request).await?;
        Ok(trimmed_comparison(comparison, context_config))
    }

    async fn compare_file_sides(
        &self,
        left: &ChangeSide,
        right: &ChangeSide,
        file_path: &str,
        left_display_name: &DisplayName,
        right_display_name: &DisplayName,
        context_config: ContextConfig,
    ) -> Result<DiffComparison, IrieBookError> {
        let source = self.source_access.as_ref();
        let left_text = left.read(source, file_path).await?.unwrap_or_default();
        let right_text = right.read(source, file_path).await?.unwrap_or_default();
        let comparison = self
            .build_diff(left_text, right_text, left_display_name, right_display_name)
            .await?;
        Ok(trimmed_comparison(comparison, context_config))
    }

    /// Get all changed files in a git revision with their diffs
    ///
    /// Low-level extension-filtered file comparison; missing sides compare as empty.
    pub async fn get_revision_changes(
        &self,
        revision: &str,
        filter_extension: Option<&str>,
    ) -> Result<Vec<(String, DiffComparison)>, IrieBookError> {
        let changed_files = self.source_access.get_changed_files(revision).await?;
        let files_to_diff: Vec<String> = if let Some(ext) = filter_extension {
            changed_files
                .into_iter()
                .filter(|f| f.ends_with(ext))
                .collect()
        } else {
            changed_files
        };

        let left = match self
            .source_access
            .resolve_revision(&format!("{revision}~1"))
            .await?
        {
            Some(parent) => ChangeSide::Revision(parent),
            None => ChangeSide::Absent,
        };
        let right = ChangeSide::Revision(revision.to_string());
        let short_hash = if revision.len() >= 7 {
            &revision[..7]
        } else {
            revision
        };
        let left_name = DisplayName(format!("Previous ({})", short_hash));
        let right_name = DisplayName(format!("Current ({})", short_hash));
        let context_config = ContextConfig::default();
        let mut results = Vec::new();
        for file_path in files_to_diff {
            let comparison = self
                .compare_file_sides(
                    &left,
                    &right,
                    &file_path,
                    &left_name,
                    &right_name,
                    context_config,
                )
                .await?;
            results.push((file_path, comparison));
        }
        Ok(results)
    }

    /// Get all uncommitted files with their diffs (working directory vs HEAD)
    ///
    /// Low-level extension-filtered file comparison; missing sides compare as empty.
    pub async fn get_local_changes(
        &self,
        filter_extension: Option<&str>,
    ) -> Result<Vec<(String, DiffComparison)>, IrieBookError> {
        let changed_files = self.source_access.get_uncommitted_files().await?;
        let files_to_diff: Vec<(String, String)> = if let Some(ext) = filter_extension {
            changed_files
                .into_iter()
                .filter(|(_, rel_path)| rel_path.ends_with(ext))
                .collect()
        } else {
            changed_files
        };

        let left = match self.source_access.resolve_revision("HEAD").await? {
            Some(head) => ChangeSide::Revision(head),
            None => ChangeSide::Absent,
        };
        let right = ChangeSide::Worktree(self.source_access.worktree_root());
        let left_name = DisplayName("HEAD".to_string());
        let right_name = DisplayName("Working Directory".to_string());
        let context_config = ContextConfig::default();
        let mut results = Vec::new();
        for (_abs_path, rel_path) in files_to_diff {
            let comparison = self
                .compare_file_sides(
                    &left,
                    &right,
                    &rel_path,
                    &left_name,
                    &right_name,
                    context_config,
                )
                .await?;
            results.push((rel_path, comparison));
        }
        Ok(results)
    }

    /// Get one virtual-book or file diff per affected book/edition in a revision.
    pub async fn get_revision_diffs(
        &self,
        revision: &str,
    ) -> Result<Vec<RevisionDiff>, IrieBookError> {
        let source = self.source_access.as_ref();
        let changed = sorted_unique(source.get_changed_files(revision).await?);
        let left = match source.resolve_revision(&format!("{revision}~1")).await? {
            Some(parent) => ChangeSide::Revision(parent),
            None => ChangeSide::Absent,
        };
        let right = ChangeSide::Revision(revision.to_string());
        let right_files = source
            .list_files(&DiffSourceId(revision.to_string()))
            .await?;
        let left_files = match &left {
            ChangeSide::Revision(parent) => {
                source.list_files(&DiffSourceId(parent.clone())).await?
            }
            _ => Vec::new(),
        };
        let books = self
            .discover_books(&left, &right, &left_files, &right_files)
            .await?;
        let short_hash = if revision.len() >= 7 {
            &revision[..7]
        } else {
            revision
        };
        let left_name = DisplayName(format!("Previous ({})", short_hash));
        let right_name = DisplayName(format!("Current ({})", short_hash));
        let mut diffs = self
            .compare_book_targets(&left, &right, &books, &changed, &left_name, &right_name)
            .await?;
        self.append_loose_file_diffs(
            &left,
            &right,
            &books,
            &changed,
            (&left_name, &right_name),
            &mut diffs,
        )
        .await?;
        Ok(diffs)
    }

    /// Get one virtual-book or file diff per affected book/edition in the working tree.
    pub async fn get_local_diffs(&self) -> Result<Vec<RevisionDiff>, IrieBookError> {
        let source = self.source_access.as_ref();
        let changed = sorted_unique(
            source
                .get_uncommitted_files()
                .await?
                .into_iter()
                .map(|(_, relative)| relative)
                .collect(),
        );
        let left = match source.resolve_revision("HEAD").await? {
            Some(head) => ChangeSide::Revision(head),
            None => ChangeSide::Absent,
        };
        let root = source.worktree_root();
        let right = ChangeSide::Worktree(root.clone());
        let right_files = source
            .list_files(&DiffSourceId(root.to_string_lossy().into_owned()))
            .await?;
        let left_files = match &left {
            ChangeSide::Revision(head) => source.list_files(&DiffSourceId(head.clone())).await?,
            _ => Vec::new(),
        };
        let books = self
            .discover_books(&left, &right, &left_files, &right_files)
            .await?;
        let left_name = DisplayName("HEAD".to_string());
        let right_name = DisplayName("Working Directory".to_string());
        let mut diffs = self
            .compare_book_targets(&left, &right, &books, &changed, &left_name, &right_name)
            .await?;
        self.append_loose_file_diffs(
            &left,
            &right,
            &books,
            &changed,
            (&left_name, &right_name),
            &mut diffs,
        )
        .await?;
        Ok(diffs)
    }

    async fn discover_books(
        &self,
        left: &ChangeSide,
        right: &ChangeSide,
        left_files: &[String],
        right_files: &[String],
    ) -> Result<DiscoveredBooks, IrieBookError> {
        let union: BTreeSet<String> = left_files.iter().chain(right_files).cloned().collect();
        let files: Vec<String> = union.into_iter().collect();
        let editions = vb::edition_folders_from_files(&files);
        let registered = vb::source_project_folders_from_files(&files);
        let source = self.source_access.as_ref();
        let mut originals = BTreeSet::new();
        for folder in &registered {
            let project_path = vb::join_folder(folder, vb::SOURCE_PROJECT_PATH);
            let project_text = match right.read(source, &project_path).await? {
                Some(text) => Some(text),
                None => left.read(source, &project_path).await?,
            };
            let Some(project_text) = project_text else {
                continue;
            };
            let project: SourceProject = serde_json::from_str(&project_text).map_err(|error| {
                IrieBookError::Validation(format!(
                    "Invalid source project manifest {project_path}: {error}"
                ))
            })?;
            project.validate().map_err(|error| {
                IrieBookError::Validation(format!(
                    "Invalid source project manifest {project_path}: {error:#}"
                ))
            })?;
            originals.insert(OriginalTarget {
                folder: folder.clone(),
                manuscript: vb::join_folder(folder, &project.manuscript),
            });
        }
        for manuscript in vb::original_manuscript_candidates(&files, &editions, &registered) {
            if let Some(folder) = vb::book_folder(&manuscript) {
                originals.insert(OriginalTarget { folder, manuscript });
            }
        }
        Ok(DiscoveredBooks {
            editions,
            originals,
        })
    }

    async fn compare_book_targets(
        &self,
        left: &ChangeSide,
        right: &ChangeSide,
        books: &DiscoveredBooks,
        changed: &[String],
        left_name: &DisplayName,
        right_name: &DisplayName,
    ) -> Result<Vec<RevisionDiff>, IrieBookError> {
        let context_config = ContextConfig::default();
        let mut diffs = Vec::new();

        let affected_editions = vb::affected_edition_folders(changed, &books.editions);
        for edition in affected_editions {
            let mut left_book = self.prepare_edition_book(left, &edition).await?;
            let mut right_book = self.prepare_edition_book(right, &edition).await?;
            let Some(file_path) = right_book
                .as_ref()
                .or(left_book.as_ref())
                .map(|book| book.file_path.clone())
            else {
                continue;
            };
            let display_name = right_book
                .as_ref()
                .or(left_book.as_ref())
                .and_then(|book| book.display_name.clone());
            let mut consumed: BTreeSet<String> =
                vb::companion_paths(&edition).into_iter().collect();
            consumed.insert(file_path.clone());
            if let Some(book) = &left_book {
                consumed.insert(book.file_path.clone());
            }
            if let Some(book) = &right_book {
                consumed.insert(book.file_path.clone());
            }
            let owned: Vec<String> = changed
                .iter()
                .filter(|path| vb::path_in_edition(path, &edition))
                .cloned()
                .collect();
            let (left_assets, right_assets) = self
                .asset_notes(left, right, &owned, &edition, &consumed)
                .await?;
            if let Some(book) = &mut left_book {
                book.inputs.asset_changes = left_assets;
            }
            if let Some(book) = &mut right_book {
                book.inputs.asset_changes = right_assets;
            }
            let left_text = left_book
                .as_ref()
                .map(PreparedBook::text)
                .unwrap_or_default();
            let right_text = right_book
                .as_ref()
                .map(PreparedBook::text)
                .unwrap_or_default();
            if left_text == right_text {
                continue;
            }
            let comparison = self
                .build_diff(left_text, right_text, left_name, right_name)
                .await?;
            diffs.push(RevisionDiff {
                file_path,
                display_name,
                comparison: trimmed_comparison(comparison, context_config),
            });
        }

        for target in &books.originals {
            let owned: Vec<String> = changed
                .iter()
                .filter(|path| {
                    if books
                        .editions
                        .iter()
                        .any(|edition| vb::path_in_edition(path, edition))
                    {
                        return false;
                    }
                    if books.originals.iter().any(|other| {
                        other != target
                            && other.folder != target.folder
                            && vb::path_in_folder(path, &other.folder)
                    }) {
                        return false;
                    }
                    vb::path_in_folder(path, &target.folder)
                        || vb::book_guidance_source_folder(path).as_deref()
                            == Some(target.folder.as_str())
                })
                .cloned()
                .collect();
            if owned.is_empty() {
                continue;
            }
            let mut left_book = self.prepare_original_book(left, target).await?;
            let mut right_book = self.prepare_original_book(right, target).await?;
            if left_book.is_none() && right_book.is_none() {
                continue;
            }
            let mut consumed: BTreeSet<String> =
                vb::companion_paths(&target.folder).into_iter().collect();
            consumed.insert(target.manuscript.clone());
            let (left_assets, right_assets) = self
                .asset_notes(left, right, &owned, &target.folder, &consumed)
                .await?;
            if let Some(book) = &mut left_book {
                book.inputs.asset_changes = left_assets;
            }
            if let Some(book) = &mut right_book {
                book.inputs.asset_changes = right_assets;
            }
            let left_text = left_book
                .as_ref()
                .map(PreparedBook::text)
                .unwrap_or_default();
            let right_text = right_book
                .as_ref()
                .map(PreparedBook::text)
                .unwrap_or_default();
            if left_text == right_text {
                continue;
            }
            let comparison = self
                .build_diff(left_text, right_text, left_name, right_name)
                .await?;
            diffs.push(RevisionDiff {
                file_path: target.manuscript.clone(),
                display_name: None,
                comparison: trimmed_comparison(comparison, context_config),
            });
        }
        Ok(diffs)
    }

    async fn append_loose_file_diffs(
        &self,
        left: &ChangeSide,
        right: &ChangeSide,
        books: &DiscoveredBooks,
        changed: &[String],
        labels: (&DisplayName, &DisplayName),
        diffs: &mut Vec<RevisionDiff>,
    ) -> Result<(), IrieBookError> {
        let context_config = ContextConfig::default();
        let (left_name, right_name) = labels;
        for path in changed {
            if books
                .editions
                .iter()
                .any(|edition| vb::path_in_edition(path, edition))
            {
                continue;
            }
            if books
                .originals
                .iter()
                .any(|target| vb::path_in_folder(path, &target.folder))
            {
                continue;
            }
            if vb::is_translation_internal_path(path) || !vb::is_diffable_text_path(path) {
                continue;
            }
            let comparison = self
                .compare_file_sides(left, right, path, left_name, right_name, context_config)
                .await?;
            diffs.push(RevisionDiff {
                file_path: path.clone(),
                display_name: None,
                comparison,
            });
        }
        Ok(())
    }

    async fn prepare_original_book(
        &self,
        side: &ChangeSide,
        target: &OriginalTarget,
    ) -> Result<Option<PreparedBook>, IrieBookError> {
        let source = self.source_access.as_ref();
        let manuscript = side.read(source, &target.manuscript).await?;
        let companions = self.read_companions(side, &target.folder).await?;
        if manuscript.is_none()
            && companions.metadata.is_none()
            && companions.cover.is_none()
            && companions.blurb.is_none()
            && companions.copyright.is_none()
            && companions.content_images.is_none()
            && companions.config.is_none()
        {
            return Ok(None);
        }
        let book_guidance = side
            .read(
                source,
                &vb::join_folder(&target.folder, vb::BOOK_INSTRUCTIONS_PATH),
            )
            .await?;
        let inputs = VirtualBookInputs {
            metadata: companions.metadata,
            cover: companions.cover,
            blurb: companions.blurb,
            copyright: companions.copyright,
            content_images: companions.content_images,
            config: companions.config,
            manuscript: manuscript.unwrap_or_default(),
            book_guidance,
            edition_guidance: None,
            asset_changes: Vec::new(),
        };
        Ok(Some(PreparedBook {
            file_path: target.manuscript.clone(),
            display_name: None,
            inputs,
        }))
    }

    async fn prepare_edition_book(
        &self,
        side: &ChangeSide,
        edition: &str,
    ) -> Result<Option<PreparedBook>, IrieBookError> {
        let source = self.source_access.as_ref();
        let manifest_path = vb::join_folder(edition, vb::EDITION_MANIFEST_PATH);
        let Some(manifest_text) = side.read(source, &manifest_path).await? else {
            return Ok(None);
        };
        let manifest: EditionManifest = serde_json::from_str(&manifest_text).map_err(|error| {
            IrieBookError::Validation(format!("Invalid edition manifest {manifest_path}: {error}"))
        })?;
        manifest.validate().map_err(|error| {
            IrieBookError::Validation(format!(
                "Invalid edition manifest {manifest_path}: {error:#}"
            ))
        })?;
        let state_path = vb::join_folder(edition, vb::EDITORIAL_STATE_PATH);
        let manuscript_text = match side.read(source, &state_path).await? {
            Some(state_text) => {
                let state: EditorialState = serde_json::from_str(&state_text).map_err(|error| {
                    IrieBookError::Validation(format!(
                        "Invalid editorial state {state_path}: {error}"
                    ))
                })?;
                let mut text = String::new();
                for chapter in state
                    .chapters
                    .iter()
                    .filter(|chapter| chapter.is_published())
                {
                    let snapshot_path = vb::join_folder(
                        edition,
                        &format!(
                            "{}/{}.md",
                            vb::EDITION_SNAPSHOTS_PATH,
                            chapter.working.as_str()
                        ),
                    );
                    let snapshot = match side.read(source, &snapshot_path).await? {
                        Some(snapshot) => Some(snapshot),
                        None => {
                            self.read_local_snapshot(side, edition, chapter.working.as_str())
                                .await?
                        }
                    };
                    let Some(snapshot) = snapshot else {
                        return Err(IrieBookError::Validation(format!(
                            "Editorial snapshot is missing for {}: {}",
                            state_path, snapshot_path
                        )));
                    };
                    text.push_str(&snapshot);
                }
                text
            }
            None => side
                .read(source, &vb::join_folder(edition, &manifest.manuscript))
                .await?
                .unwrap_or_default(),
        };
        let companions = self.read_companions(side, edition).await?;
        let book_guidance = match vb::source_folder_for_edition(edition) {
            Some(folder) => {
                side.read(
                    source,
                    &vb::join_folder(&folder, vb::BOOK_INSTRUCTIONS_PATH),
                )
                .await?
            }
            None => None,
        };
        let edition_guidance = side
            .read(
                source,
                &vb::join_folder(edition, vb::EDITION_INSTRUCTIONS_PATH),
            )
            .await?;
        let inputs = VirtualBookInputs {
            metadata: companions.metadata,
            cover: companions.cover,
            blurb: companions.blurb,
            copyright: companions.copyright,
            content_images: companions.content_images,
            config: companions.config,
            manuscript: manuscript_text,
            book_guidance,
            edition_guidance,
            asset_changes: Vec::new(),
        };
        Ok(Some(PreparedBook {
            file_path: vb::join_folder(edition, &manifest.manuscript),
            display_name: Some(manifest.name),
            inputs,
        }))
    }

    async fn read_local_snapshot(
        &self,
        side: &ChangeSide,
        edition: &str,
        snapshot: &str,
    ) -> Result<Option<String>, IrieBookError> {
        let ChangeSide::Worktree(_) = side else {
            return Ok(None);
        };
        side.read(
            self.source_access.as_ref(),
            &vb::join_folder(
                edition,
                &format!(".iriebook/local/translation/snapshots/{snapshot}.md"),
            ),
        )
        .await
    }

    async fn read_companions(
        &self,
        side: &ChangeSide,
        folder: &str,
    ) -> Result<CompanionTexts, IrieBookError> {
        let source = self.source_access.as_ref();
        let read = |file: &str| {
            let path = vb::join_folder(folder, file);
            async move { side.read(source, &path).await }
        };
        Ok(CompanionTexts {
            metadata: read(vb::METADATA_FILE).await?,
            cover: read(vb::COVER_FILE).await?,
            blurb: read(vb::BLURB_FILE).await?,
            copyright: read(vb::COPYRIGHT_FILE).await?,
            content_images: read(vb::CONTENT_IMAGES_FILE).await?,
            config: read(vb::CONFIG_FILE).await?,
        })
    }

    async fn asset_notes(
        &self,
        left: &ChangeSide,
        right: &ChangeSide,
        owned_changed: &[String],
        folder: &str,
        consumed: &BTreeSet<String>,
    ) -> Result<(Vec<String>, Vec<String>), IrieBookError> {
        let source = self.source_access.as_ref();
        let prefix = if folder.is_empty() {
            String::new()
        } else {
            format!("{folder}/")
        };
        let mut left_notes = Vec::new();
        let mut right_notes = Vec::new();
        for path in owned_changed {
            if vb::is_translation_internal_path(path) || consumed.contains(path) {
                continue;
            }
            let relative = path.strip_prefix(&prefix).unwrap_or(path);
            let left_exists = left.exists(source, path).await?;
            let right_exists = right.exists(source, path).await?;
            match (left_exists, right_exists) {
                (false, false) => {}
                (true, false) => left_notes.push(format!("{relative} removed")),
                (false, true) => right_notes.push(format!("{relative} added")),
                (true, true) => right_notes.push(format!("{relative} changed")),
            }
        }
        left_notes.sort();
        right_notes.sort();
        Ok((left_notes, right_notes))
    }
}

fn trimmed_comparison(
    mut comparison: DiffComparison,
    context_config: ContextConfig,
) -> DiffComparison {
    comparison.diff.segments = trim_segments_with_context(comparison.diff.segments, context_config);
    let mut stats = WordChangeStats {
        added: 0,
        removed: 0,
        unchanged: 0,
    };
    for segment in &comparison.diff.segments {
        match segment.segment_type {
            SegmentType::Added => stats.added += 1,
            SegmentType::Removed => stats.removed += 1,
            SegmentType::Unchanged => stats.unchanged += 1,
        }
    }
    comparison.diff.stats = stats;
    comparison
}

fn sorted_unique(files: Vec<String>) -> Vec<String> {
    files
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::comparison::differ::Differ;
    use crate::resource_access::diff_source::DiffSource;
    use crate::utilities::types::{DiffSourceId, DisplayName};
    use std::fs;
    use std::process::Command;
    use tempfile::TempDir;

    // Helper to create test files
    fn create_test_file(dir: &std::path::Path, name: &str, content: &str) -> std::path::PathBuf {
        let file_path = dir.join(name);
        fs::write(&file_path, content).unwrap();
        file_path
    }

    // Helper to init git repo
    fn init_git_repo_with_file(dir: &std::path::Path, file_name: &str, content: &str) {
        Command::new("git")
            .args(["init"])
            .current_dir(dir)
            .output()
            .expect("Failed to init git");

        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(dir)
            .output()
            .unwrap();

        Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(dir)
            .output()
            .unwrap();

        create_test_file(dir, file_name, content);

        Command::new("git")
            .args(["add", file_name])
            .current_dir(dir)
            .output()
            .unwrap();

        Command::new("git")
            .args(["commit", "-m", "Initial commit"])
            .current_dir(dir)
            .output()
            .unwrap();
    }

    #[tokio::test]
    async fn diff_manager_preserves_display_names() {
        let temp = TempDir::new().unwrap();
        let left_path = create_test_file(temp.path(), "left.txt", "hello");
        let right_path = create_test_file(temp.path(), "right.txt", "world");

        let source = Arc::new(DiffSource::new(temp.path().to_path_buf()));
        let differ = Arc::new(Differ);
        let manager = DiffManager::new(source, differ);

        let request = DiffRequest {
            left_source: DiffSourceId(left_path.display().to_string()),
            left_display_name: DisplayName("Left Side".to_string()),
            right_source: DiffSourceId(right_path.display().to_string()),
            right_display_name: DisplayName("Right Side".to_string()),
            relative_path: String::new(),
        };

        let result = manager.compare(&request).await.unwrap();

        assert_eq!(result.left_display_name.0, "Left Side");
        assert_eq!(result.right_display_name.0, "Right Side");
    }

    #[tokio::test]
    async fn diff_manager_file_to_file() {
        let temp = TempDir::new().unwrap();
        let left_path = create_test_file(temp.path(), "left.txt", "original text");
        let right_path = create_test_file(temp.path(), "right.txt", "modified text");

        let source = Arc::new(DiffSource::new(temp.path().to_path_buf()));
        let differ = Arc::new(Differ);
        let manager = DiffManager::new(source, differ);

        let request = DiffRequest {
            left_source: DiffSourceId(left_path.display().to_string()),
            left_display_name: DisplayName("Original".to_string()),
            right_source: DiffSourceId(right_path.display().to_string()),
            right_display_name: DisplayName("Modified".to_string()),
            relative_path: String::new(),
        };

        let result = manager.compare(&request).await.unwrap();

        // Should detect changes
        assert!(result.diff.stats.added > 0 || result.diff.stats.removed > 0);
        assert!(result.diff.segments.len() > 0);
    }

    #[tokio::test]
    async fn diff_manager_git_revision_to_git_revision() {
        let temp = TempDir::new().unwrap();

        // Create git history with two commits
        Command::new("git")
            .args(["init"])
            .current_dir(temp.path())
            .output()
            .unwrap();

        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(temp.path())
            .output()
            .unwrap();

        Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(temp.path())
            .output()
            .unwrap();

        // First commit
        create_test_file(temp.path(), "test.txt", "old content");
        Command::new("git")
            .args(["add", "test.txt"])
            .current_dir(temp.path())
            .output()
            .unwrap();
        Command::new("git")
            .args(["commit", "-m", "First commit"])
            .current_dir(temp.path())
            .output()
            .unwrap();

        // Second commit with changed content
        fs::write(temp.path().join("test.txt"), "new content").unwrap();
        Command::new("git")
            .args(["add", "test.txt"])
            .current_dir(temp.path())
            .output()
            .unwrap();
        Command::new("git")
            .args(["commit", "-m", "Second commit"])
            .current_dir(temp.path())
            .output()
            .unwrap();

        let source = Arc::new(DiffSource::new(temp.path().to_path_buf()));
        let differ = Arc::new(Differ);
        let manager = DiffManager::new(source, differ);

        let request = DiffRequest {
            left_source: DiffSourceId("HEAD~1".to_string()),
            left_display_name: DisplayName("Previous Commit".to_string()),
            right_source: DiffSourceId("HEAD".to_string()),
            right_display_name: DisplayName("Current Commit".to_string()),
            relative_path: "test.txt".to_string(),
        };

        let result = manager.compare(&request).await.unwrap();

        // Should detect changes between HEAD~1 and HEAD
        assert!(result.diff.stats.added > 0 || result.diff.stats.removed > 0);
    }

    #[tokio::test]
    async fn diff_manager_errors_on_missing_file() {
        let temp = TempDir::new().unwrap();
        let source = Arc::new(DiffSource::new(temp.path().to_path_buf()));
        let differ = Arc::new(Differ);
        let manager = DiffManager::new(source, differ);

        let request = DiffRequest {
            left_source: DiffSourceId("/nonexistent/left.txt".to_string()),
            left_display_name: DisplayName("Left".to_string()),
            right_source: DiffSourceId("/nonexistent/right.txt".to_string()),
            right_display_name: DisplayName("Right".to_string()),
            relative_path: String::new(),
        };

        let result = manager.compare(&request).await;

        assert!(matches!(result, Err(IrieBookError::FileRead { .. })));
    }

    #[tokio::test]
    async fn diff_manager_identical_files_no_changes() {
        let temp = TempDir::new().unwrap();
        let content = "identical content";
        let left_path = create_test_file(temp.path(), "left.txt", content);
        let right_path = create_test_file(temp.path(), "right.txt", content);

        let source = Arc::new(DiffSource::new(temp.path().to_path_buf()));
        let differ = Arc::new(Differ);
        let manager = DiffManager::new(source, differ);

        let request = DiffRequest {
            left_source: DiffSourceId(left_path.display().to_string()),
            left_display_name: DisplayName("Left".to_string()),
            right_source: DiffSourceId(right_path.display().to_string()),
            right_display_name: DisplayName("Right".to_string()),
            relative_path: String::new(),
        };

        let result = manager.compare(&request).await.unwrap();

        // Should have no additions or removals
        assert_eq!(result.diff.stats.added, 0);
        assert_eq!(result.diff.stats.removed, 0);
        assert!(result.diff.stats.unchanged > 0);
    }

    #[tokio::test]
    async fn diff_manager_respects_relative_path_for_git() {
        let temp = TempDir::new().unwrap();
        init_git_repo_with_file(temp.path(), "manuscript.md", "chapter one");

        let source = Arc::new(DiffSource::new(temp.path().to_path_buf()));
        let differ = Arc::new(Differ);
        let manager = DiffManager::new(source, differ);

        let request = DiffRequest {
            left_source: DiffSourceId("HEAD".to_string()),
            left_display_name: DisplayName("HEAD".to_string()),
            right_source: DiffSourceId("HEAD".to_string()),
            right_display_name: DisplayName("HEAD (again)".to_string()),
            relative_path: "manuscript.md".to_string(),
        };

        let result = manager.compare(&request).await.unwrap();

        // Same commit, same file - should be identical
        assert_eq!(result.diff.stats.added, 0);
        assert_eq!(result.diff.stats.removed, 0);
    }

    #[tokio::test]
    async fn diff_manager_git_to_file() {
        // CRITICAL TEST: Compare committed version (HEAD) to working directory (uncommitted)
        // This is the MOST common use case for diff view!
        let temp = TempDir::new().unwrap();

        // Create git repo with committed file
        init_git_repo_with_file(temp.path(), "manuscript.md", "Chapter one\n\nOld content");

        // Modify file in working directory (uncommitted changes)
        fs::write(
            temp.path().join("manuscript.md"),
            "Chapter one\n\nNew content with edits",
        )
        .unwrap();

        // DiffSource can handle BOTH git revisions and file paths
        let source = Arc::new(DiffSource::new(temp.path().to_path_buf()));
        let differ = Arc::new(Differ);
        let manager = DiffManager::new(source, differ);

        let request = DiffRequest {
            left_source: DiffSourceId("HEAD".to_string()), // Git revision
            left_display_name: DisplayName("Last Commit".to_string()),
            right_source: DiffSourceId(temp.path().join("manuscript.md").display().to_string()), // File path
            right_display_name: DisplayName("Working Directory".to_string()),
            relative_path: "manuscript.md".to_string(),
        };

        let result = manager.compare(&request).await.unwrap();

        // Should detect changes between committed and uncommitted versions
        assert!(result.diff.stats.added > 0 || result.diff.stats.removed > 0);
        assert!(result.diff.segments.len() > 0);

        // Display names should be preserved
        assert_eq!(result.left_display_name.0, "Last Commit");
        assert_eq!(result.right_display_name.0, "Working Directory");
    }

    #[tokio::test]
    async fn diff_manager_get_local_changes() {
        let temp = TempDir::new().unwrap();

        // Create git repo with committed files
        init_git_repo_with_file(temp.path(), "committed.md", "Original content");

        // Add another file and commit it
        create_test_file(temp.path(), "another.md", "Another file");
        Command::new("git")
            .args(["add", "another.md"])
            .current_dir(temp.path())
            .output()
            .unwrap();
        Command::new("git")
            .args(["commit", "-m", "Add another file"])
            .current_dir(temp.path())
            .output()
            .unwrap();

        // Modify the first file (uncommitted change)
        fs::write(
            temp.path().join("committed.md"),
            "Modified content with local changes",
        )
        .unwrap();

        let source = Arc::new(DiffSource::new(temp.path().to_path_buf()));
        let differ = Arc::new(Differ);
        let manager = DiffManager::new(source, differ);

        // Get local changes - should find the modified .md file
        let changes = manager.get_local_changes(Some(".md")).await.unwrap();

        // Should find committed.md with uncommitted changes
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0, "committed.md");

        // Verify the diff shows changes
        let comparison = &changes[0].1;
        assert!(comparison.diff.stats.added > 0 || comparison.diff.stats.removed > 0);
        assert_eq!(comparison.left_display_name.0, "HEAD");
        assert_eq!(comparison.right_display_name.0, "Working Directory");
    }
}

#[cfg(test)]
#[path = "diff_manager_changes_tests.rs"]
mod changes_tests;
