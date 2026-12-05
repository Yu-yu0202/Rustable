/*
 * SPDX-License-Identifier: MPL-2.0
 *
 * Copyright (c) 2026 Yu-yu0202
 *
 * This Source Code Form is subject to the terms of the
 * Mozilla Public License, v. 2.0. If a copy of the MPL
 * was not distributed with this file, You can obtain one at
 * https://mozilla.org/MPL/2.0/.
 */

//! Defines the `SourceStore` struct, which represents a store for source files and source roots.

use camino::{Utf8Path, Utf8PathBuf};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use thiserror::Error;

/// A unique identifier for a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FileId(pub u32);

/// A unique identifier for a source root, which is a collection of source files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SourceRootId(pub u32);

/// Represents a source file, including its path and content.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SourceFile {
    /// The path to the source file.
    pub path: Utf8PathBuf,
    /// The content of the source file.
    pub content: Arc<str>,
}

/// Represents a source root, which is a collection of source files.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SourceRoot {
    /// The files contained in this source root.
    pub files: Vec<FileId>,
}

/// Represents a store for source files and source roots.
#[derive(Clone, Debug, Default)]
pub struct SourceStore {
    files: Vec<SourceFile>,
    roots: Vec<SourceRoot>,
    paths: HashMap<Utf8PathBuf, FileId>,
    file_roots: Vec<Option<SourceRootId>>,
}

/// An error encountered while adding a file or source root to the store.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SourceStoreError {
    /// The path is not a canonical absolute virtual file path.
    #[error("invalid virtual file path: {0:?}")]
    InvalidPath(Utf8PathBuf),
    /// A file is already registered at the path.
    #[error("a source file is already registered at {0:?}")]
    DuplicatePath(Utf8PathBuf),
    /// The proposed source root contains an unregistered file ID.
    #[error("unknown source file: {0:?}")]
    UnknownFile(FileId),
    /// The proposed source root lists the same file more than once.
    #[error("source root lists {0:?} more than once")]
    DuplicateFile(FileId),
    /// The file already belongs to a registered source root.
    #[error("{file:?} already belongs to {root:?}")]
    FileAlreadyInRoot {
        /// The file that was already assigned to a root.
        file: FileId,
        /// The root that owns the file.
        root: SourceRootId,
    },
    /// No more file IDs are available.
    #[error("source file ID space exhausted")]
    TooManyFiles,
    /// No more source root IDs are available.
    #[error("source root ID space exhausted")]
    TooManyRoots,
}

impl SourceStore {
    /// Creates an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a source file and returns its stable ID.
    ///
    /// A virtual file path starts with `/` and contains non-empty components separated
    /// by `/`. The components `.` and `..`, backslashes, and NUL bytes are disallowed.
    ///
    /// # Errors
    ///
    /// Returns an error if the path is invalid or already registered, or no IDs remain.
    /// On error, the store is unchanged.
    pub fn insert_file(&mut self, file: SourceFile) -> Result<FileId, SourceStoreError> {
        if !is_virtual_file_path(&file.path) {
            return Err(SourceStoreError::InvalidPath(file.path));
        }
        if self.paths.contains_key(&file.path) {
            return Err(SourceStoreError::DuplicatePath(file.path));
        }

        let id =
            FileId(u32::try_from(self.files.len()).map_err(|_| SourceStoreError::TooManyFiles)?);
        _ = self.paths.insert(file.path.clone(), id);
        self.files.push(file);
        self.file_roots.push(None);
        Ok(id)
    }

    /// Registers a source root and returns its stable ID.
    ///
    /// # Errors
    ///
    /// Returns an error if a file is unknown, listed twice, or already in a root,
    /// or if no root IDs remain. On error, the store is unchanged.
    pub fn insert_root(&mut self, root: SourceRoot) -> Result<SourceRootId, SourceStoreError> {
        let mut seen = HashSet::with_capacity(root.files.len());
        for &file in &root.files {
            match self.file_roots.get(file.0 as usize) {
                None => return Err(SourceStoreError::UnknownFile(file)),
                Some(&Some(root)) => {
                    return Err(SourceStoreError::FileAlreadyInRoot { file, root });
                }
                Some(None) => {}
            }
            if !seen.insert(file) {
                return Err(SourceStoreError::DuplicateFile(file));
            }
        }

        let id = SourceRootId(
            u32::try_from(self.roots.len()).map_err(|_| SourceStoreError::TooManyRoots)?,
        );
        for &file in &root.files {
            self.file_roots[file.0 as usize] = Some(id);
        }
        self.roots.push(root);
        Ok(id)
    }

    /// Returns the source file registered with the given ID.
    #[must_use]
    pub fn file(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(id.0 as usize)
    }

    /// Returns the source root registered with the given ID.
    #[must_use]
    pub fn root(&self, id: SourceRootId) -> Option<&SourceRoot> {
        self.roots.get(id.0 as usize)
    }

    /// Returns the ID of the file at the given canonical virtual path.
    #[must_use]
    pub fn file_id(&self, path: &Utf8Path) -> Option<FileId> {
        if !is_virtual_file_path(path) {
            return None;
        }
        self.paths.get(path).copied()
    }

    /// Returns the source root containing the file, if it has been assigned to one.
    #[must_use]
    pub fn root_for_file(&self, id: FileId) -> Option<SourceRootId> {
        self.file_roots.get(id.0 as usize).copied().flatten()
    }

    /// Iterates over the source files and their IDs in registration order.
    pub fn files(&self) -> impl ExactSizeIterator<Item = (FileId, &SourceFile)> {
        self.files
            .iter()
            .enumerate()
            .map(|(index, file)| (FileId(index as u32), file))
    }

    /// Iterates over the source roots and their IDs in registration order.
    pub fn roots(&self) -> impl ExactSizeIterator<Item = (SourceRootId, &SourceRoot)> {
        self.roots
            .iter()
            .enumerate()
            .map(|(index, root)| (SourceRootId(index as u32), root))
    }
}

fn is_virtual_file_path(path: &Utf8Path) -> bool {
    // Virtual paths use a platform-independent syntax; `is_absolute` uses host rules.
    path.as_str().strip_prefix('/').is_some_and(|suffix| {
        !suffix.contains(['\\', '\0'])
            && suffix
                .split('/')
                .all(|component| !matches!(component, "" | "." | ".."))
    })
}
