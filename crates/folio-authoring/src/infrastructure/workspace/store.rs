use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use folio_kernel::{
    CoreError, DocumentFormat, DocumentId, DocumentSnapshot, WorkspaceFileResolver,
};

use super::{DocumentBuffer, WorkspaceError};

/// Directories skipped during recursive workspace discovery.
const IGNORED_DIRS: &[&str] = &[".git", "target", "node_modules"];

/// Supported image asset extensions shown in the project explorer and image viewer.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "svg"];

/// Returns `true` when `path` has a supported image asset extension.
#[must_use]
pub fn is_image_asset_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Metadata for a discovered file inside a [`Workspace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentEntry {
    id: DocumentId,
    relative_path: PathBuf,
    format: DocumentFormat,
}

impl DocumentEntry {
    /// Returns the stable document identifier (workspace-relative path).
    #[must_use]
    pub const fn id(&self) -> &DocumentId {
        &self.id
    }

    /// Returns the path relative to the workspace root.
    #[must_use]
    pub fn relative_path(&self) -> &Path {
        &self.relative_path
    }

    /// Returns the detected document format.
    #[must_use]
    pub const fn format(&self) -> &DocumentFormat {
        &self.format
    }
}

/// Manages a documentation workspace root, discovered files, and open rope buffers.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    entries: BTreeMap<DocumentId, DocumentEntry>,
    assets: BTreeSet<PathBuf>,
    other_files: BTreeSet<PathBuf>,
    directories: BTreeSet<PathBuf>,
    buffers: BTreeMap<DocumentId, DocumentBuffer>,
}

impl Workspace {
    /// Opens an existing directory as a workspace and indexes supported documents.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::InvalidRoot`] if `root` does not exist or is not a directory.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, WorkspaceError> {
        let root_path = root.as_ref();
        if !root_path.is_dir() {
            return Err(WorkspaceError::InvalidRoot(root_path.to_path_buf()));
        }

        let canonical_root = folio_kernel::strip_windows_verbatim_prefix(fs::canonicalize(root_path)?);
        let mut workspace = Self {
            root: canonical_root,
            entries: BTreeMap::new(),
            assets: BTreeSet::new(),
            other_files: BTreeSet::new(),
            directories: BTreeSet::new(),
            buffers: BTreeMap::new(),
        };
        workspace.refresh_index()?;
        Ok(workspace)
    }

    /// Returns the canonical workspace root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Rescans the workspace directory tree for supported documentation files.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::Io`] if directory traversal fails.
    pub fn refresh_index(&mut self) -> Result<(), WorkspaceError> {
        let mut discovered = BTreeMap::new();
        let mut assets = BTreeSet::new();
        let mut other_files = BTreeSet::new();
        let mut directories = BTreeSet::new();
        self.walk_dir(
            &self.root.clone(),
            &mut discovered,
            &mut assets,
            &mut other_files,
            &mut directories,
        )?;
        self.entries = discovered;
        self.assets = assets;
        self.other_files = other_files;
        self.directories = directories;
        Ok(())
    }

    fn walk_dir(
        &self,
        dir: &Path,
        discovered: &mut BTreeMap<DocumentId, DocumentEntry>,
        assets: &mut BTreeSet<PathBuf>,
        other_files: &mut BTreeSet<PathBuf>,
        directories: &mut BTreeSet<PathBuf>,
    ) -> Result<(), WorkspaceError> {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let path = item.path();
            let file_type = item.file_type()?;

            if file_type.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && IGNORED_DIRS.contains(&name)
                {
                    continue;
                }
                if let Ok(relative) = path.strip_prefix(&self.root) {
                    directories.insert(relative.to_path_buf());
                }
                self.walk_dir(&path, discovered, assets, other_files, directories)?;
            } else if file_type.is_file() {
                if path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(".folio-tmp-"))
                {
                    continue;
                }
                let format = DocumentFormat::from_path(&path);
                if !format.is_unknown() {
                    if let Ok(relative) = path.strip_prefix(&self.root) {
                        let id = DocumentId::from_path(relative);
                        discovered.insert(
                            id.clone(),
                            DocumentEntry {
                                id,
                                relative_path: relative.to_path_buf(),
                                format,
                            },
                        );
                    }
                } else if is_image_asset_path(&path) {
                    if let Ok(relative) = path.strip_prefix(&self.root) {
                        assets.insert(relative.to_path_buf());
                    }
                } else if let Ok(relative) = path.strip_prefix(&self.root) {
                    other_files.insert(relative.to_path_buf());
                }
            }
        }
        Ok(())
    }

    /// Returns all discovered documentation entries in deterministic path order.
    pub fn entries(&self) -> impl Iterator<Item = &DocumentEntry> {
        self.entries.values()
    }

    /// Returns all discovered image asset relative paths in deterministic order.
    pub fn asset_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.assets.iter()
    }

    /// Returns all other non-ignored workspace file paths (configs, PDFs, dotfiles, etc.).
    pub fn other_file_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.other_files.iter()
    }

    /// Returns all non-ignored directory paths in the workspace (including empty folders).
    pub fn directory_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.directories.iter()
    }

    /// Opens a document from disk into an in-memory [`DocumentBuffer`], returning its id.
    ///
    /// If the buffer is already open, returns its identifier without discarding unsaved edits.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::PathOutsideWorkspace`] if `path` escapes the workspace root,
    /// or [`WorkspaceError::Io`] if reading the file fails.
    pub fn open_document(&mut self, path: &Path) -> Result<DocumentId, WorkspaceError> {
        let (id, absolute) = self.resolve_existing_path(path)?;
        if self.buffers.contains_key(&id) {
            return Ok(id);
        }

        let content = fs::read_to_string(&absolute)?;
        let format = DocumentFormat::from_path(&absolute);
        let relative = absolute
            .strip_prefix(&self.root)
            .unwrap_or(&absolute)
            .to_path_buf();
        let buffer = DocumentBuffer::new(id.clone(), relative, format, &content);
        self.buffers.insert(id.clone(), buffer);
        Ok(id)
    }

    /// Returns an immutable reference to an open buffer.
    #[must_use]
    pub fn buffer(&self, id: &DocumentId) -> Option<&DocumentBuffer> {
        self.buffers.get(id)
    }

    /// Returns the identifiers of all open buffers with unsaved modifications.
    #[must_use]
    pub fn dirty_document_ids(&self) -> Vec<DocumentId> {
        self.buffers
            .iter()
            .filter(|(_, buffer)| buffer.is_dirty())
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Returns a mutable reference to an open buffer.
    pub fn buffer_mut(&mut self, id: &DocumentId) -> Option<&mut DocumentBuffer> {
        self.buffers.get_mut(id)
    }

    /// Returns an immutable [`DocumentSnapshot`] for an open buffer.
    #[must_use]
    pub fn snapshot(&self, id: &DocumentId) -> Option<DocumentSnapshot> {
        self.buffers.get(id).map(DocumentBuffer::snapshot)
    }

    /// Writes an open buffer's contents back to disk and clears its dirty flag.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError::BufferNotFound`] if the buffer is not open, or
    /// [`WorkspaceError::Io`] if writing fails.
    pub fn save_document(&mut self, id: &DocumentId) -> Result<(), WorkspaceError> {
        let buffer = self
            .buffers
            .get_mut(id)
            .ok_or_else(|| WorkspaceError::BufferNotFound(id.clone()))?;
        let target = self.root.join(buffer.path());
        fs::write(target, buffer.text())?;
        buffer.mark_saved();
        Ok(())
    }

    /// Closes an open buffer, discarding any unsaved changes.
    pub fn close_document(&mut self, id: &DocumentId) -> Option<DocumentBuffer> {
        self.buffers.remove(id)
    }

    /// Reloads an open, unmodified buffer from disk if its contents changed externally.
    ///
    /// Returns `true` when the buffer was clean and its text actually changed on disk.
    /// Buffers with unsaved edits (`is_dirty()`) are never overwritten.
    pub fn reload_clean_buffer(&mut self, id: &DocumentId) -> bool {
        let Some(buffer) = self.buffers.get(id) else {
            return false;
        };
        if buffer.is_dirty() {
            return false;
        }
        let target = self.root.join(buffer.path());
        let Ok(disk_text) = fs::read_to_string(target) else {
            return false;
        };
        if disk_text == buffer.text() {
            return false;
        }
        if let Some(buffer) = self.buffers.get_mut(id) {
            buffer.set_text(&disk_text);
            buffer.mark_saved();
            return true;
        }
        false
    }

    /// Reloads all open, unmodified buffers whose on-disk contents changed externally.
    pub fn reload_all_clean_buffers(&mut self) -> Vec<DocumentId> {
        let ids: Vec<DocumentId> = self.buffers.keys().cloned().collect();
        let mut reloaded = Vec::new();
        for id in ids {
            if self.reload_clean_buffer(&id) {
                reloaded.push(id);
            }
        }
        reloaded
    }

    fn validate_relative_target(&self, rel_path: &Path) -> Result<PathBuf, WorkspaceError> {
        if rel_path.is_absolute()
            || rel_path.as_os_str().is_empty()
            || rel_path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir))
        {
            return Err(WorkspaceError::PathOutsideWorkspace(rel_path.to_path_buf()));
        }
        Ok(self.root.join(rel_path))
    }

    /// Creates a new empty file inside the workspace and refreshes the index.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError`] if the path escapes the workspace, already exists, or fails I/O.
    pub fn create_file(&mut self, rel_path: &Path) -> Result<DocumentId, WorkspaceError> {
        let abs = self.validate_relative_target(rel_path)?;
        if abs.exists() {
            return Err(WorkspaceError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("{} already exists", rel_path.display()),
            )));
        }
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&abs, "")?;
        self.refresh_index()?;
        Ok(DocumentId::from_path(rel_path))
    }

    /// Creates a new directory inside the workspace and refreshes the index.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError`] if the path escapes the workspace or fails I/O.
    pub fn create_dir(&mut self, rel_dir: &Path) -> Result<(), WorkspaceError> {
        let abs = self.validate_relative_target(rel_dir)?;
        fs::create_dir_all(abs)?;
        self.refresh_index()?;
        Ok(())
    }

    /// Renames or moves a file or directory inside the workspace and updates open buffers.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError`] if either path escapes the workspace, target exists, or I/O fails.
    pub fn rename_path(&mut self, from_rel: &Path, to_rel: &Path) -> Result<(), WorkspaceError> {
        let from_abs = self.validate_relative_target(from_rel)?;
        let to_abs = self.validate_relative_target(to_rel)?;
        if !from_abs.exists() {
            return Err(WorkspaceError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("{} does not exist", from_rel.display()),
            )));
        }
        if to_abs.exists() {
            return Err(WorkspaceError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("{} already exists", to_rel.display()),
            )));
        }
        if let Some(parent) = to_abs.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&from_abs, &to_abs)?;
        self.buffers.remove(&DocumentId::from_path(from_rel));
        self.refresh_index()?;
        Ok(())
    }

    /// Deletes a file or directory inside the workspace and closes any open buffers inside it.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceError`] if the path escapes the workspace or fails I/O.
    pub fn delete_path(&mut self, rel_path: &Path) -> Result<(), WorkspaceError> {
        let abs = self.validate_relative_target(rel_path)?;
        if abs.is_dir() {
            fs::remove_dir_all(&abs)?;
            let prefix = rel_path.to_path_buf();
            self.buffers
                .retain(|_, buf| !buf.path().starts_with(&prefix));
        } else if abs.exists() {
            fs::remove_file(&abs)?;
            self.buffers.remove(&DocumentId::from_path(rel_path));
        }
        self.refresh_index()?;
        Ok(())
    }

    fn resolve_existing_path(&self, path: &Path) -> Result<(DocumentId, PathBuf), WorkspaceError> {
        let candidate = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        let canonical = folio_kernel::strip_windows_verbatim_prefix(fs::canonicalize(&candidate)?);
        let relative = canonical
            .strip_prefix(&self.root)
            .map_err(|_| WorkspaceError::PathOutsideWorkspace(candidate.clone()))?;
        Ok((DocumentId::from_path(relative), canonical))
    }

    fn lookup_open_buffer(&self, path: &Path) -> Option<&DocumentBuffer> {
        let id = if path.is_absolute() {
            path.strip_prefix(&self.root)
                .ok()
                .map(DocumentId::from_path)?
        } else {
            DocumentId::from_path(path)
        };
        self.buffers.get(&id)
    }
}

impl WorkspaceFileResolver for Workspace {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, CoreError> {
        if let Some(buffer) = self.lookup_open_buffer(path) {
            return Ok(buffer.text().into_bytes());
        }

        let (_, absolute) = self
            .resolve_existing_path(path)
            .map_err(|_| CoreError::DocumentNotFound(DocumentId::from_path(path)))?;
        let bytes = fs::read(absolute)?;
        Ok(bytes)
    }

    fn exists(&self, path: &Path) -> bool {
        if self.lookup_open_buffer(path).is_some() {
            return true;
        }
        self.resolve_existing_path(path).is_ok()
    }
}
