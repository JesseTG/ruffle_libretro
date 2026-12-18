use std::path::{Component, Path, PathBuf};

use libretro::{VfsFileAccess, VfsFileAccessHints, VfsInterface, VfsStatFlag};
use log::{debug, error, warn};
use ruffle_core::backend::storage::StorageBackend;
use thiserror::Error as ThisError;

#[derive(ThisError, Debug)]
pub enum StorageError {
    #[error("Failed to get VFS interface v{0}")]
    FailedToGetInterface(u32),

    #[error("Save data path is invalid Unicode")]
    InvalidUnicodePath,

    #[error("Error in calling vfs_mkdir({0})")]
    MkdirError(PathBuf),
}

pub struct RetroVfsStorageBackend {
    base_path: PathBuf,
    shared_objects_path: PathBuf,
    vfs: VfsInterface,
}

impl RetroVfsStorageBackend {
    pub fn new(base_path: &Path, vfs: VfsInterface) -> anyhow::Result<Self> {
        let shared_objects_path = base_path.join("SharedObjects");

        let result = Self {
            base_path: PathBuf::from(base_path),
            shared_objects_path,
            vfs,
        };

        match result.ensure_storage_dir(&result.shared_objects_path) {
            Ok(_) => Ok(result),
            Err(e) => Err(e),
        }
    }

    /// Verifies that the path contains no `..` components to prevent accessing files outside of the Ruffle directory.
    fn is_path_allowed(path: &Path) -> bool {
        path.components().all(|c| c != Component::ParentDir)
    }

    fn get_shared_object_path(&self, name: &str) -> PathBuf {
        self.shared_objects_path.join(format!("{name}.sol"))
    }

    fn get_back_compat_shared_object_path(&self, name: &str) -> PathBuf {
        // Backwards compatibility with pre-05/09/2021:
        // Search for data in old location, without .sol extension and # prefix.
        // Remove this code eventually.
        self.base_path.join(name.replacen("/#", "/", 1))
    }

    fn ensure_storage_dir(&self, path: &Path) -> anyhow::Result<()> {
        let path_str = path.to_str().ok_or(StorageError::InvalidUnicodePath)?;

        // `create_dir` also fails if the directory exists.
        let exists = self
            .vfs
            .stat(path_str)
            .is_some_and(|metadata| metadata.flags.contains(VfsStatFlag::Directory));

        if exists || self.vfs.create_dir(path_str) {
            debug!("Created or using existing storage dir {path:?}");
            Ok(())
        } else {
            Err(StorageError::MkdirError(path.to_path_buf()))?
        }
    }
}

impl StorageBackend for RetroVfsStorageBackend {
    fn get(&self, name: &str) -> Option<Vec<u8>> {
        let path = self.get_shared_object_path(name);
        if !Self::is_path_allowed(&path) {
            return None;
        }

        let file = self
            .vfs
            .open_file(path.to_str()?, VfsFileAccess::Read.into(), VfsFileAccessHints::empty());
        let Some(mut file) = file else {
            // The file doesn't exist or its path is invalid
            error!("Failed to open {path:?}");
            return None;
        };

        // An unclosed file is closed when dropped;
        // if that fails, not much we can do about it
        let Some(size) = file.size().and_then(|size| usize::try_from(size).ok()) else {
            error!("Failed to get size of {path:?}");
            return None;
        };

        let mut buffer = vec![0u8; size];
        match file.read(&mut buffer) {
            None => {
                error!("Failed to read from {size}-byte file {path:?}");
                return None;
            }
            Some(bytes_read) if bytes_read != size => {
                warn!("Expected to read {size} bytes from {path:?}, got {bytes_read}");
                buffer.truncate(bytes_read);
            }
            Some(_) => {} // Success, no action needed
        };

        if !file.close() {
            warn!("Failed to close file handle for {path:?}");
        }

        Some(buffer)
    }

    fn put(&mut self, name: &str, value: &[u8]) -> bool {
        let path = self.get_shared_object_path(name);
        if !Self::is_path_allowed(&path) {
            return false;
        }

        if let Some(parent_dir) = path.parent() {
            if self.ensure_storage_dir(parent_dir).is_err() {
                return false;
            }
        }

        let Some(path_str) = path.to_str() else {
            return false;
        };

        let file = self
            .vfs
            .open_file(path_str, VfsFileAccess::Write.into(), VfsFileAccessHints::empty());
        let Some(mut file) = file else {
            // The path is invalid, or the file can't be written
            error!("Failed to open {path:?}");
            return false;
        };

        match file.write(value) {
            None => {
                error!("Failed to write {} bytes to {path:?}", value.len());
                false
                // The file is closed when dropped;
                // if that fails, not much we can do about it
            }
            Some(_) => {
                if !file.close() {
                    warn!("Failed to close file handle for {path:?}");
                }
                true
            }
        }
    }

    fn get_size(&self, name: &str) -> Option<usize> {
        // If the file was found and its size successfully queried...
        let size = self.vfs.stat(name)?.size?;

        Some(size as usize)
    }

    fn remove_key(&mut self, name: &str) {
        let path = self.get_shared_object_path(name);
        if !Self::is_path_allowed(&path) {
            return;
        }

        let Some(path_str) = path.to_str() else {
            return;
        };

        if !self.vfs.remove_file(path_str) {
            error!("Failed to remove {path:?}");
        }
    }
}
