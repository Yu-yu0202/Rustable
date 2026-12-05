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

//! Provides a code analyzer for the rust code.

use ra_cfg::CfgOptions;
use ra_hir::ChangeWithProcMacros;
use ra_ide::{
    AnalysisHost, CrateGraphBuilder, Edition, FileId, FilePosition, SourceRoot, TextSize,
};
use ra_ide_db::base_db::{
    AbsPathBuf, CrateOrigin, CrateWorkspaceData, Env, FileSet, TargetKind, VfsPath,
};
use rustable_environment::environment::Environment;
use triomphe::Arc;

use crate::error::{AnalyzerError, EnvironmentLoadError};

/// Code analyzer for the rust code.
///
/// This struct is wrapper around the [`AnalysisHost`] and provides a simplified interface for analyzing Rust code.
#[derive(Debug)]
pub struct Analyzer {
    host: AnalysisHost,
    file_id: FileId,
    source: String,
}

impl Analyzer {
    /// Creates a new [`Analyzer`] instance.
    #[must_use]
    pub fn new() -> Self {
        let file_id = FileId::from_raw(0);

        let mut files = FileSet::default();
        files.insert(file_id, VfsPath::new_virtual_path("/main.rs".into()));

        let mut graph = CrateGraphBuilder::default();

        _ = graph.add_crate_root(
            file_id,
            Edition::CURRENT,
            None,
            None,
            CfgOptions::default(),
            None,
            Env::default(),
            CrateOrigin::Local {
                repo: None,
                name: None,
            },
            Vec::new(),
            TargetKind::Lib {
                is_proc_macro: false,
            },
            proc_macro_cwd(),
            Arc::new(CrateWorkspaceData {
                target: Err("target not configured".into()),
                toolchain: None,
            }),
        );

        let mut change = ChangeWithProcMacros::default();

        change.set_roots(vec![SourceRoot::new_local(files)]);
        change.set_crate_graph(graph);
        Self::from_change(change, file_id)
    }

    /// Creates an analyzer with a single editable user crate in the named profile.
    ///
    /// Environment sources are loaded as read-only inputs. Use [`Self::set_source`]
    /// to replace the initially empty user source. Multiple analyzers can load the
    /// same environment with different profiles.
    ///
    /// # Errors
    ///
    /// Returns an error if the environment is invalid, the profile is unknown, or
    /// the environment cannot be represented in rust-analyzer.
    pub fn from_environment(
        environment: &Environment,
        profile: &str,
    ) -> Result<Self, EnvironmentLoadError> {
        let (change, file_id) = crate::environment::load(environment, profile)?;
        Ok(Self::from_change(change, file_id))
    }

    fn from_change(mut change: ChangeWithProcMacros, file_id: FileId) -> Self {
        let mut host = AnalysisHost::default();
        change.change_file(file_id, Some(String::new()));
        _ = host.apply_change(change);

        Self {
            host,
            file_id,
            source: String::new(),
        }
    }

    /// Sets the source code for the analyzer.
    pub fn set_source(&mut self, source: String) {
        let mut change = ChangeWithProcMacros::default();

        change.change_file(self.file_id, Some(source.clone()));

        _ = self.host.apply_change(change);
        self.source = source;
    }

    /// Returns the current source code of the analyzer.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Returns the analysis host.
    pub(crate) const fn host(&self) -> &AnalysisHost {
        &self.host
    }

    pub(crate) fn position(&self, offset: u32) -> Result<FilePosition, AnalyzerError> {
        if !self.source.is_char_boundary(offset as usize) {
            return Err(AnalyzerError::InvalidOffset(offset));
        }

        Ok(FilePosition {
            file_id: self.file_id,
            offset: TextSize::from(offset),
        })
    }
}

pub(crate) fn proc_macro_cwd() -> Arc<AbsPathBuf> {
    // No proc-macro process is started; the graph still requires an absolute CWD.
    let root = if cfg!(windows) { "C:/" } else { "/" };
    Arc::new(
        #[expect(
            clippy::unwrap_used,
            reason = "The platform root is absolute, including with the submodule's WASM path handling"
        )]
        AbsPathBuf::try_from(root).unwrap(),
    )
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}
