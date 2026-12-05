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

use std::{collections::BTreeMap, fs};

use camino::{Utf8Component, Utf8Path, Utf8PathBuf};
use rustable_environment::source::{SourceFile, SourceRoot, SourceRootId, SourceStore};
use walkdir::WalkDir;

use crate::BuildError;

pub(crate) const LIBRARY_PATH: &str = "/sysroot/library";

#[derive(Default)]
pub(crate) struct Sources {
    files: BTreeMap<Utf8PathBuf, Utf8PathBuf>,
}

impl Sources {
    pub(crate) fn collect(
        &mut self,
        directory: &Utf8Path,
        prefix: &Utf8Path,
        skip_vendor: bool,
    ) -> Result<(), BuildError> {
        let entries = WalkDir::new(directory)
            .follow_links(true)
            .into_iter()
            .filter_entry(|entry| {
                !entry.file_type().is_dir()
                    || !(entry.file_name() == ".git"
                        || (entry.depth() == 1
                            && (entry.file_name() == "target"
                                || (skip_vendor && entry.file_name() == "vendor"))))
            });
        for entry in entries {
            let entry = entry?;
            if entry.file_type().is_file() {
                let path = Utf8PathBuf::try_from(entry.into_path())
                    .map_err(|error| BuildError::SourcePath(error.into_path_buf()))?;
                let virtual_path = virtual_path(directory, &path, prefix)?;
                _ = self.files.entry(virtual_path).or_insert(path);
            }
        }
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<(SourceStore, SourceRootId), BuildError> {
        let mut store = SourceStore::new();
        let mut files = Vec::new();
        for (virtual_path, path) in self.files {
            let bytes = fs::read(&path).map_err(|source| BuildError::File {
                path: path.clone(),
                source,
            })?;
            // Rust files must be valid UTF-8. Include other textual inputs as well
            // (for instance `include_str!` documentation), but omit binary assets.
            let is_rust = path.extension() == Some("rs");
            if !is_rust && bytes.contains(&0) {
                continue;
            }
            let text = match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(error) if is_rust => {
                    return Err(BuildError::File {
                        path,
                        source: std::io::Error::new(std::io::ErrorKind::InvalidData, error),
                    });
                }
                Err(_) => continue,
            };
            files.push(store.insert_file(SourceFile {
                path: virtual_path,
                content: text.into(),
            })?);
        }
        let root = store.insert_root(SourceRoot { files })?;
        Ok((store, root))
    }
}

pub(crate) fn virtual_path(
    base: &Utf8Path,
    path: &Utf8Path,
    prefix: &Utf8Path,
) -> Result<Utf8PathBuf, BuildError> {
    let relative = path
        .strip_prefix(base)
        .map_err(|_| BuildError::SourcePath(path.into()))?;
    let mut virtual_path = prefix.as_str().to_owned();
    for component in relative.components() {
        let Utf8Component::Normal(component) = component else {
            return Err(BuildError::SourcePath(path.into()));
        };
        virtual_path.push('/');
        virtual_path.push_str(component);
    }
    Ok(virtual_path.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_paths_preserve_relative_components() -> Result<(), BuildError> {
        let base = Utf8Path::new("toolchain/library");
        let prefix = Utf8Path::new(LIBRARY_PATH);
        assert_eq!(
            virtual_path(
                base,
                Utf8Path::new("toolchain/library/core/src/lib.rs"),
                prefix
            )?,
            "/sysroot/library/core/src/lib.rs"
        );
        assert!(virtual_path(base, Utf8Path::new("other/core/src/lib.rs"), prefix).is_err());
        assert!(virtual_path(base, Utf8Path::new("toolchain/library/../lib.rs"), prefix).is_err());
        Ok(())
    }
}
