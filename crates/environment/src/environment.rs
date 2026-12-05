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

//! Defines the `Environment` struct, which represents the environment of a Rust project.

use crate::crate_graph::{CrateGraph, CrateGraphError, CrateId, DependencyError};
use crate::metadata::EnvironmentMetadata;
use crate::profile::Profile;
use crate::source::{FileId, SourceRootId, SourceStore};
use crate::target::{Target, TargetId};
use std::collections::BTreeMap;
use thiserror::Error;

/// Represents the environment of a Rust project, including metadata, sources, targets, crate graph, and profiles.
#[derive(Clone, Debug)]
pub struct Environment {
    /// The metadata of the environment.
    pub metadata: EnvironmentMetadata,
    /// The sources associated with the environment.
    pub sources: SourceStore,
    /// The targets associated with the environment.
    pub targets: BTreeMap<TargetId, Target>,
    /// The crate graph representing the relationships between crates in the environment.
    pub crate_graph: CrateGraph,
    /// The profiles associated with the environment.
    pub profiles: BTreeMap<String, Profile>,
}

impl Environment {
    /// Checks that the crate graph, source roots, targets, and profiles agree.
    ///
    /// Files without a source root are allowed, but a crate root must belong to the
    /// source root specified by its crate node.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid graph, a dangling reference, or a crate root
    /// that does not belong to its declared source root.
    pub fn validate(&self) -> Result<(), EnvironmentError> {
        self.crate_graph.validate()?;

        for (id, krate) in self.crate_graph.crates() {
            let file = krate.root_file;
            let root = krate.source_root;
            let target = krate.target;
            if self.sources.file(file).is_none() {
                return Err(EnvironmentError::UnknownRootFile { krate: id, file });
            }
            if self.sources.root(root).is_none() {
                return Err(EnvironmentError::UnknownSourceRoot { krate: id, root });
            }
            if self.sources.root_for_file(file) != Some(root) {
                return Err(EnvironmentError::RootFileOutsideSourceRoot {
                    krate: id,
                    file,
                    root,
                });
            }
            if !self.targets.contains_key(&target) {
                return Err(EnvironmentError::UnknownCrateTarget { krate: id, target });
            }
        }

        for (name, profile) in &self.profiles {
            if !self.targets.contains_key(&profile.target) {
                return Err(EnvironmentError::UnknownProfileTarget {
                    profile: name.clone(),
                    target: profile.target,
                });
            }
            self.crate_graph
                .validate_dependencies(&profile.dependencies)
                .map_err(|error| EnvironmentError::InvalidProfileDependency {
                    profile: name.clone(),
                    error,
                })?;
        }
        Ok(())
    }
}

/// An error in a resolved environment.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EnvironmentError {
    /// The crate graph is invalid.
    #[error(transparent)]
    CrateGraph(#[from] CrateGraphError),
    /// A crate refers to an unregistered root file.
    #[error("{krate:?} refers to unknown root file {file:?}")]
    UnknownRootFile {
        /// The crate declaring the root file.
        krate: CrateId,
        /// The missing root file.
        file: FileId,
    },
    /// A crate refers to an unregistered source root.
    #[error("{krate:?} refers to unknown source root {root:?}")]
    UnknownSourceRoot {
        /// The crate declaring the source root.
        krate: CrateId,
        /// The missing source root.
        root: SourceRootId,
    },
    /// The crate root file is outside its declared source root.
    #[error("root file {file:?} of {krate:?} does not belong to {root:?}")]
    RootFileOutsideSourceRoot {
        /// The crate declaring the root file and source root.
        krate: CrateId,
        /// The crate's root file.
        file: FileId,
        /// The crate's declared source root.
        root: SourceRootId,
    },
    /// A crate refers to an unregistered target.
    #[error("{krate:?} refers to unknown target {target:?}")]
    UnknownCrateTarget {
        /// The crate declaring the target.
        krate: CrateId,
        /// The missing target.
        target: TargetId,
    },
    /// A profile refers to an unregistered target.
    #[error("profile {profile:?} refers to unknown target {target:?}")]
    UnknownProfileTarget {
        /// The name of the profile declaring the target.
        profile: String,
        /// The missing target.
        target: TargetId,
    },
    /// A profile has an invalid dependency.
    #[error("invalid dependency of profile {profile:?}: {error}")]
    InvalidProfileDependency {
        /// The name of the profile declaring the dependency.
        profile: String,
        /// The reason the dependency is invalid.
        #[source]
        error: DependencyError,
    },
}
