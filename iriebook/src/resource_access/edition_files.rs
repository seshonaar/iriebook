//! Independent publication inputs for an edition. No recursive copy of a book folder:
//! repository data, Google sync links, credentials, outputs and other editions stay out.

use crate::utilities::{
    translation::{EditionManifest, LanguageTag},
    types::BookConfig,
};
use anyhow::{Context, Result, bail, ensure};
use serde_yaml::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path, PathBuf},
};

pub struct EditionSeed {
    source_folder: PathBuf,
    folder_stem: String,
    automatic_folder: bool,
    metadata: String,
    blurb: Option<String>,
    copyright: Option<String>,
    cover_fields: Option<String>,
    assets: BTreeSet<PathBuf>,
}

impl EditionSeed {
    pub fn prepare(
        source: &Path,
        folder_name: Option<&str>,
        language: &LanguageTag,
    ) -> Result<Self> {
        let folder_stem = match folder_name {
            Some(name) => {
                validate_folder(name)?;
                name.to_owned()
            }
            None => automatic_folder_stem(language),
        };
        ensure!(
            fs::symlink_metadata(source)?.file_type().is_file(),
            "Original manuscript must be a regular file"
        );
        let folder = source
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        ensure!(
            fs::symlink_metadata(folder)?.file_type().is_dir(),
            "Source folder must not be a symlink"
        );
        let metadata_path = folder.join("metadata.yaml");
        let mut metadata = match fs::symlink_metadata(&metadata_path) {
            Ok(m) => {
                ensure!(m.file_type().is_file(), "Metadata must not be a symlink");
                let text = fs::read_to_string(&metadata_path)?;
                let text = text
                    .trim_start_matches('\u{feff}')
                    .lines()
                    .filter(|l| *l != "---")
                    .collect::<Vec<_>>()
                    .join("\n");
                serde_yaml::from_str::<Value>(&text).context("Invalid source metadata")?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Value::Mapping(Default::default())
            }
            Err(e) => return Err(e.into()),
        };
        let map = metadata
            .as_mapping_mut()
            .context("Source metadata must be a YAML mapping")?;
        map.insert(
            Value::String("language".into()),
            Value::String(language.as_str().into()),
        );
        let mut assets = BTreeSet::new();
        if let Some(cover) = map.get(Value::String("cover-image".into())) {
            match cover {
                Value::Null => {}
                Value::String(path) => {
                    let relative = safe_asset_path(path)?;
                    ensure!(
                        is_image(&relative),
                        "Cover reference must name an image asset"
                    );
                    validate_asset(folder, &relative)?;
                    assets.insert(relative);
                }
                _ => bail!("cover-image must be a relative image filename"),
            }
        }
        // Preserve asset-relative paths, including artwork outside conventional images/.
        // Only supported publication asset types are copied, not arbitrary book files.
        collect_assets(folder, Path::new(""), &mut assets)?;
        Ok(Self {
            source_folder: folder.to_path_buf(),
            folder_stem,
            automatic_folder: folder_name.is_none(),
            metadata: serde_yaml::to_string(&metadata)?,
            blurb: read_optional_text(folder, "blurb.md")?,
            copyright: read_optional_text(folder, "copyright.txt")?,
            cover_fields: read_optional_text(folder, "cover.yaml")?,
            assets,
        })
    }

    pub fn reserve(&self) -> Result<PathBuf> {
        let root = self.source_folder.join("translations");
        match fs::create_dir(&root) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                ensure!(
                    fs::symlink_metadata(&root)?.file_type().is_dir(),
                    "Translations root must be a directory, not a symlink"
                );
            }
            Err(e) => return Err(e.into()),
        }
        for suffix in 1..=u64::MAX {
            let destination = if suffix == 1 {
                root.join(&self.folder_stem)
            } else {
                root.join(format!("{}-{suffix}", self.folder_stem))
            };
            match fs::create_dir(&destination) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        fs::File::open(&self.source_folder)?.sync_all()?;
                        fs::File::open(&root)?.sync_all()?;
                    }
                    return Ok(destination);
                }
                Err(e)
                    if self.automatic_folder && e.kind() == std::io::ErrorKind::AlreadyExists =>
                {
                    continue;
                }
                Err(e) => {
                    return Err(e).with_context(|| {
                        format!(
                            "Edition destination already exists or cannot be created: {}",
                            destination.display()
                        )
                    });
                }
            }
        }
        bail!("No edition directory available under {}", root.display())
    }

    pub fn write(&self, folder: &Path, manifest: &EditionManifest) -> Result<()> {
        let state = folder.join(".iriebook/translation");
        fs::create_dir_all(&state)?;
        write_synced(
            &state.join("pending.json"),
            &serde_json::to_vec_pretty(manifest)?,
        )?;
        write_synced(&folder.join("metadata.yaml"), self.metadata.as_bytes())?;
        if let Some(blurb) = &self.blurb {
            write_synced(&folder.join("blurb.md"), blurb.as_bytes())?;
        }
        if let Some(copyright) = &self.copyright {
            write_synced(&folder.join("copyright.txt"), copyright.as_bytes())?;
        }
        if let Some(cover_fields) = &self.cover_fields {
            write_synced(&folder.join("cover.yaml"), cover_fields.as_bytes())?;
        }
        // Language-specific source replacement rules are intentionally not inherited.
        write_synced(
            &folder.join("config.json"),
            &serde_json::to_vec_pretty(&BookConfig::default())?,
        )?;
        for relative in &self.assets {
            validate_asset(&self.source_folder, relative)?;
            let destination = folder.join(relative);
            fs::create_dir_all(destination.parent().unwrap())?;
            fs::copy(self.source_folder.join(relative), &destination)?;
            fs::File::open(destination)?.sync_all()?;
        }
        write_synced(&folder.join(&manifest.manuscript), b"")?;
        sync_directories(folder)?;
        Ok(())
    }

    pub fn finish(&self, folder: &Path) {
        // The complete manifest is authoritative even if cleanup is interrupted.
        if let Err(error) = fs::remove_file(folder.join(".iriebook/translation/pending.json")) {
            tracing::warn!(%error, "Completed edition retains an obsolete pending marker");
        }
    }
}

/// Backfill companions that older editions never copied. Missing edition files
/// are seeded from the original book folder; existing files are never
/// overwritten, so translated values survive. Used when an existing edition
/// gains the metadata chapter on open.
pub fn copy_missing_companions(source_folder: &Path, edition: &Path) -> Result<()> {
    for file in ["blurb.md", "copyright.txt", "cover.yaml"] {
        if edition.join(file).exists() {
            continue;
        }
        if let Some(text) = read_optional_text(source_folder, file)? {
            write_synced(&edition.join(file), text.as_bytes())?;
        }
    }
    Ok(())
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// Copy one optional companion text file. A missing file is simply absent; a
/// symlink or non-regular file is refused rather than followed into the edition.
fn read_optional_text(folder: &Path, file: &str) -> Result<Option<String>> {
    let path = folder.join(file);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            bail!("{file} must not be a symlink")
        }
        Ok(metadata) if metadata.file_type().is_file() => Ok(Some(fs::read_to_string(&path)?)),
        Ok(_) => bail!("{file} must be a regular file"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn automatic_folder_stem(language: &LanguageTag) -> String {
    // Long tags fall back to their primary subtag to leave room for a numeric suffix.
    let stem = if language.as_str().len() <= 80 {
        language.as_str()
    } else {
        language.primary()
    };
    if validate_folder(stem).is_ok() {
        stem.to_owned()
    } else {
        format!("edition-{stem}")
    }
}

fn validate_folder(name: &str) -> Result<()> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "IRIE" | "YARD"
    ) || (stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    ensure!(
        !name.is_empty()
            && !name.starts_with('.')
            && !name.ends_with(['.', ' '])
            && !name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
            && !name.chars().any(char::is_control)
            && !reserved,
        "Edition folder must be a portable, non-hidden directory name"
    );
    Ok(())
}

fn safe_asset_path(value: &str) -> Result<PathBuf> {
    let path = Path::new(value);
    ensure!(
        !value.is_empty()
            && !value.contains(['\\', ':'])
            && path.components().all(
                |c| matches!(c, Component::Normal(n) if !n.to_string_lossy().starts_with('.'))
            ),
        "Asset references must remain inside the source book"
    );
    Ok(path.to_path_buf())
}

fn validate_asset(root: &Path, relative: &Path) -> Result<()> {
    let mut path = root.to_path_buf();
    for component in relative.components() {
        ensure!(
            matches!(component, Component::Normal(_)),
            "Unsafe asset path"
        );
        path.push(component);
        ensure!(
            !fs::symlink_metadata(&path)?.file_type().is_symlink(),
            "Symlinked publication assets are not copied"
        );
    }
    ensure!(
        fs::symlink_metadata(path)?.file_type().is_file(),
        "Publication asset is not a regular file"
    );
    Ok(())
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "svg"
            )
        })
}

fn collect_assets(root: &Path, relative: &Path, result: &mut BTreeSet<PathBuf>) -> Result<()> {
    let path = root.join(relative);
    let kind = fs::symlink_metadata(&path)?.file_type();
    ensure!(
        !kind.is_symlink(),
        "Symlinked publication assets are not copied"
    );
    if kind.is_dir() {
        for entry in fs::read_dir(&path)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with('.') && !matches!(name.as_ref(), "translations" | "irie" | "yard")
            {
                collect_assets(root, &relative.join(entry.file_name()), result)?;
            }
        }
    } else if kind.is_file()
        && (is_image(relative)
            || relative
                .extension()
                .and_then(|v| v.to_str())
                .is_some_and(|ext| matches!(ext, "css" | "ttf" | "otf" | "woff" | "woff2")))
    {
        result.insert(relative.to_path_buf());
    }
    Ok(())
}

fn sync_directories(folder: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                sync_directories(&entry.path())?;
            }
        }
        fs::File::open(folder)?.sync_all()?;
        if let Some(parent) = folder.parent() {
            fs::File::open(parent)?.sync_all()?;
        }
    }
    Ok(())
}
