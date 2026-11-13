//! One local composition root for companion-text view, generation, apply and rejection.
//!
//! The owner edition manifest is loaded here once. The source is found by identity through the
//! injected locator, never by title or a caller path, and the store/title/blurb resources must
//! agree on the same owner edition before the context is exposed.

use crate::{
    resource_access::{
        companion_proposal_store::{
            CompanionProposalStore, CompanionStoreError, LocalCompanionProposalStore,
        },
        companion_target::{
            CompanionSourceError, CompanionSourceReader, CompanionTargetError,
            CompanionTargetResource, LocalBlurbTarget, LocalCompanionSourceReader,
            LocalTitleTarget,
        },
        source_locator::{SourceFolderLocator, SourceLocatorError, SourceLocatorKey},
        translation_store::TranslationStore,
    },
    utilities::{
        companion_apply::{CompanionOwnerScope, CompanionOwnerScopeError},
        companion_proposal::CompanionSourceIdentity,
        translation::{EditionId, LanguageTag},
    },
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// The narrow companion port consumed by `CompanionTextManager`.
///
/// It contains only explicit trait-object resources and stable values; it has no book paths or
/// local adapter types. `LocalCompanionBookContext` is the local factory that produces it.
#[derive(Debug)]
pub struct CompanionTextContext {
    pub owner_edition: EditionId,
    pub source_identity: CompanionSourceIdentity,
    pub source_language: LanguageTag,
    pub target_language: LanguageTag,
    pub store: Arc<dyn CompanionProposalStore>,
    pub title_target: Arc<dyn CompanionTargetResource>,
    pub blurb_target: Arc<dyn CompanionTargetResource>,
    pub source: Arc<dyn CompanionSourceReader>,
}

/// Local composition root. It resolves the owner manifest and source identity, then returns
/// the narrow `CompanionTextContext`; the manager never names this type.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalCompanionBookContext;

#[derive(Debug, thiserror::Error)]
pub enum CompanionContextError {
    #[error("the book has no translation edition manifest")]
    OwnerEditionMissing,
    #[error("the owner edition manifest is unreadable at {path}")]
    OwnerManifestUnreadable { path: PathBuf },
    #[error(transparent)]
    Locator(#[from] SourceLocatorError),
    #[error(transparent)]
    Source(#[from] CompanionSourceError),
    #[error(transparent)]
    Target(#[from] CompanionTargetError),
    #[error(transparent)]
    Store(#[from] CompanionStoreError),
    #[error(transparent)]
    OwnerScope(#[from] CompanionOwnerScopeError),
}

impl LocalCompanionBookContext {
    pub fn open(
        owner_folder: impl AsRef<Path>,
        workspace_root: &Path,
        locator: &dyn SourceFolderLocator,
    ) -> Result<CompanionTextContext, CompanionContextError> {
        let owner_folder = owner_folder.as_ref();
        let owner_path = owner_folder.join(".iriebook/translation/edition.json");
        let owner = TranslationStore::load_edition(owner_folder)
            .map_err(|_| CompanionContextError::OwnerManifestUnreadable {
                path: owner_path.clone(),
            })?
            .ok_or(CompanionContextError::OwnerEditionMissing)?;

        let source_location =
            locator.locate(workspace_root, SourceLocatorKey::Original(owner.source_id))?;
        let source = Arc::new(LocalCompanionSourceReader::from_location(&source_location)?);
        let source_identity = source.source_identity();
        let source_language = source_location
            .source_language
            .clone()
            .unwrap_or_else(|| owner.source_language.clone());

        let store: Arc<dyn CompanionProposalStore> =
            Arc::new(LocalCompanionProposalStore::new(owner_folder));
        let title_target: Arc<dyn CompanionTargetResource> =
            Arc::new(LocalTitleTarget::new(owner_folder));
        let blurb_target: Arc<dyn CompanionTargetResource> =
            Arc::new(LocalBlurbTarget::new(owner_folder));

        let scope = CompanionOwnerScope {
            owner: owner.edition_id,
            store: store.owner_edition()?,
            title_target: title_target.edition_id()?,
            blurb_target: blurb_target.edition_id()?,
        };
        scope.verify()?;

        Ok(CompanionTextContext {
            owner_edition: owner.edition_id,
            source_identity,
            source_language,
            target_language: owner.target_language,
            store,
            title_target,
            blurb_target,
            source,
        })
    }
}

#[cfg(test)]
#[path = "companion_book_context_tests.rs"]
mod tests;
