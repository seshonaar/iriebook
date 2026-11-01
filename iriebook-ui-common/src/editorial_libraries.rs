//! Retained machine-local library owners and explicit settlement-before-switch.
//! Presentation sends one exact-buffer batch; no Git or branch replay occurs here.
use crate::{
    AppState,
    book_scanner::scan_for_books,
    editorial_git::{EditorGitInput, EditorGitOutcome},
    ui_state::BookInfo,
};
use anyhow::{Context, Result, ensure};
use iriebook::utilities::editorial_drafts::EditorialToken;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

#[derive(Debug, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorLibrarySwitchRequest {
    pub workspace_path: String,
    pub destination: String,
    pub editors: Vec<EditorGitInput>,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorLibrarySwitchResult {
    pub settlements: Vec<EditorGitOutcome>,
    pub books: Vec<BookInfo>,
    pub error: Option<String>,
}

mod status;
pub use status::{EditorLibraryAttachment, EditorLibraryStatus};

#[derive(Default)]
struct Owners {
    generation: Option<EditorialToken>,
    active: Option<PathBuf>,
    cached: HashMap<PathBuf, Arc<AppState>>,
}

#[derive(Default)]
pub struct EditorialLibraries {
    owners: Mutex<Owners>,
}

impl EditorialLibraries {
    fn lock(&self) -> Result<MutexGuard<'_, Owners>> {
        self.owners
            .lock()
            .map_err(|_| anyhow::anyhow!("Library state ownership is unavailable"))
    }

    /// Compatibility initialization is fail-closed. Retained owners can only be
    /// reattached by the explicit switch workflow, never replaced by a rescan.
    pub fn initialize(
        &self,
        path: PathBuf,
        create: impl FnOnce(PathBuf) -> AppState,
    ) -> Result<()> {
        let path = path.canonicalize().unwrap_or(path);
        let mut owners = self.lock()?;
        if owners.active.as_ref() == Some(&path) {
            return Ok(());
        }
        ensure!(
            !owners.cached.contains_key(&path),
            "Use explicit settled switching to return to a retained library"
        );
        if let Some(active) = owners.active.clone() {
            owners.cached[&active]
                .editorial_sessions()
                .retire_if_unowned()?;
            owners.cached.remove(&active);
        }
        owners
            .cached
            .insert(path.clone(), Arc::new(create(path.clone())));
        owners.active = Some(path);
        owners.generation = Some(EditorialToken::new_v4());
        Ok(())
    }

    pub fn get(&self) -> Option<Arc<AppState>> {
        let owners = self.owners.lock().ok()?;
        owners
            .active
            .as_ref()
            .and_then(|path| owners.cached.get(path))
            .cloned()
    }

    pub fn for_library(&self, path: &Path) -> Result<Arc<AppState>> {
        let path = path
            .canonicalize()
            .context("Requested library is unavailable")?;
        let owners = self.lock()?;
        ensure!(
            owners.active.as_ref() == Some(&path),
            "Editor request belongs to another library; preserve input and reconnect explicitly"
        );
        owners
            .cached
            .get(&path)
            .cloned()
            .context("App state not initialized")
    }

    pub fn switch(
        &self,
        request: EditorLibrarySwitchRequest,
        create: impl FnOnce(PathBuf) -> AppState,
    ) -> Result<EditorLibrarySwitchResult> {
        let source = Path::new(&request.workspace_path).canonicalize()?;
        let destination = Path::new(&request.destination)
            .canonicalize()
            .context("Destination library is unavailable")?;
        ensure!(
            destination.is_dir(),
            "Destination library must be a directory"
        );
        ensure!(
            source != destination,
            "The requested library is already active"
        );
        let mut owners = self.lock()?;
        ensure!(
            owners.active.as_ref() == Some(&source),
            "Library selection changed; no editor input was settled"
        );
        let current = owners
            .cached
            .get(&source)
            .cloned()
            .context("App state not initialized")?;
        // Read/catalog and construction precede any settlement; errors cannot strand
        // an owner after swapping. No standard guard survives network work: none occurs.
        let books = scan_for_books(&destination)?;
        let next = owners
            .cached
            .get(&destination)
            .cloned()
            .unwrap_or_else(|| Arc::new(create(destination.clone())));
        let sessions = current.editorial_sessions();
        let lease = sessions.reserve_settlement(&source, &request.editors)?;
        let (settlements, failed) = lease.settle_all(request.editors);
        if failed {
            return Ok(EditorLibrarySwitchResult { settlements, books: vec![], error: Some("Editor settlement failed; library was not switched. Preserved input requires explicit review or retry.".into()) });
        }
        if let Err(error) = lease.suspend() {
            return Ok(EditorLibrarySwitchResult {
                settlements,
                books: vec![],
                error: Some(format!("{error:#}")),
            });
        }
        if let Err(error) = next.editorial_sessions().reactivate() {
            let restore = lease.restore_attachment();
            let message = match restore {
                Ok(()) => format!("{error:#}"),
                Err(restore) => format!("{error:#}; owner reattachment also failed: {restore:#}"),
            };
            return Ok(EditorLibrarySwitchResult {
                settlements,
                books: vec![],
                error: Some(message),
            });
        }
        owners.cached.insert(destination.clone(), next);
        owners.active = Some(destination);
        owners.generation = Some(EditorialToken::new_v4());
        Ok(EditorLibrarySwitchResult {
            settlements,
            books,
            error: None,
        })
    }
}
