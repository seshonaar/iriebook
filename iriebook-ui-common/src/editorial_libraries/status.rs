//! Explicit presentation reattachment to an already active owner. Never switches,
//! settles, opens a branch or clears any editor's reconnect/recovery gates.
use super::*;

#[derive(Debug, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct EditorLibraryStatus {
    pub library_path: String,
    #[specta(type = String)]
    pub generation: EditorialToken,
}

#[derive(Debug, Serialize, Type)]
pub struct EditorLibraryAttachment {
    pub status: EditorLibraryStatus,
    pub presentation_path: String,
    pub books: Vec<BookInfo>,
}

impl EditorialLibraries {
    pub fn inspect_status(&self) -> Result<EditorLibraryStatus> {
        let owners = self.lock()?;
        owner_status(&owners)
    }

    pub fn confirm_status(
        &self,
        inspected: EditorLibraryStatus,
    ) -> Result<EditorLibraryAttachment> {
        self.confirm_presentation(inspected, None)
    }

    pub fn confirm_presentation(
        &self,
        inspected: EditorLibraryStatus,
        displayed: Option<&Path>,
    ) -> Result<EditorLibraryAttachment> {
        let owners = self.lock()?;
        let current = owner_status(&owners)?;
        ensure!(
            current.library_path == inspected.library_path
                && current.generation == inspected.generation,
            "Library ownership changed after inspection; inspect again before confirming"
        );
        // Preserve an equivalent supported displayed spelling (e.g. trailing /.) so retained
        // widget registrations/book paths are not accidentally duplicated.
        let path = displayed
            .filter(|path| {
                path.canonicalize().ok().as_deref() == Some(Path::new(&current.library_path))
            })
            .unwrap_or_else(|| Path::new(&current.library_path));
        let books = scan_for_books(path)?;
        let presentation_path = path.to_string_lossy().into();
        Ok(EditorLibraryAttachment {
            status: current,
            presentation_path,
            books,
        })
    }
}

fn owner_status(owners: &Owners) -> Result<EditorLibraryStatus> {
    Ok(EditorLibraryStatus {
        library_path: owners
            .active
            .as_ref()
            .context("App state not initialized")?
            .to_string_lossy()
            .into(),
        generation: owners
            .generation
            .context("Library generation is unavailable")?,
    })
}
