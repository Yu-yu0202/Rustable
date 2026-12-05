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

//! Defines the `CrateGraph` struct, which represents the relationships between crates in a Rust project.

use crate::cfg::Cfg;
use crate::source::{FileId, SourceRootId};
use crate::target::TargetId;
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// Represents a unique identifier for a crate in the crate graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CrateId(pub u32);

/// Represents collection of crates and their relationships in a Rust project.
#[derive(Clone, Debug, Default)]
pub struct CrateGraph {
    crates: Vec<Crate>,
}

impl CrateGraph {
    /// Creates an empty crate graph.
    #[must_use]
    pub const fn new() -> Self {
        Self { crates: Vec::new() }
    }

    /// Adds a resolved crate node and returns its stable ID.
    ///
    /// Dependencies may refer to nodes that will be added later. Call [`Self::validate`]
    /// after building the graph. Each insertion creates a separate node.
    ///
    /// # Errors
    ///
    /// Returns an error if no crate IDs remain.
    pub fn insert_crate(&mut self, krate: Crate) -> Result<CrateId, CrateGraphError> {
        let id =
            CrateId(u32::try_from(self.crates.len()).map_err(|_| CrateGraphError::TooManyCrates)?);
        self.crates.push(krate);
        Ok(id)
    }

    /// Returns the crate with the given ID.
    #[must_use]
    pub fn krate(&self, id: CrateId) -> Option<&Crate> {
        self.crates.get(id.0 as usize)
    }

    /// Iterates over graph nodes and their IDs in registration order.
    pub fn crates(&self) -> impl ExactSizeIterator<Item = (CrateId, &Crate)> {
        self.crates
            .iter()
            .enumerate()
            .map(|(index, krate)| (CrateId(index as u32), krate))
    }

    /// Checks dependency names, crate references, and acyclicity.
    ///
    /// # Errors
    ///
    /// Returns an error if a dependency is invalid or the graph contains a cycle.
    pub fn validate(&self) -> Result<(), CrateGraphError> {
        let mut dependents = vec![Vec::new(); self.crates.len()];
        let mut remaining_deps = Vec::with_capacity(self.crates.len());
        let mut ready = Vec::new();
        for (id, krate) in self.crates() {
            self.validate_dependencies(&krate.dependencies)
                .map_err(|error| CrateGraphError::InvalidDependency { krate: id, error })?;
            remaining_deps.push(krate.dependencies.len());
            if krate.dependencies.is_empty() {
                ready.push(id);
            }
            for dependency in &krate.dependencies {
                dependents[dependency.crate_id.0 as usize].push(id);
            }
        }

        // Remove dependency-free nodes until there are no more, without recursing
        // through potentially long dependency chains.
        let mut visited = 0;
        while let Some(id) = ready.pop() {
            visited += 1;
            for &dependent in &dependents[id.0 as usize] {
                let remaining = &mut remaining_deps[dependent.0 as usize];
                *remaining -= 1;
                if *remaining == 0 {
                    ready.push(dependent);
                }
            }
        }
        if visited != self.crates.len() {
            return Err(CrateGraphError::DependencyCycle);
        }
        Ok(())
    }

    pub(crate) fn validate_dependencies(
        &self,
        dependencies: &[Dependency],
    ) -> Result<(), DependencyError> {
        let mut names = BTreeSet::new();
        for dependency in dependencies {
            let name = dependency.name.as_str();
            if name.is_empty() || name.contains('-') {
                return Err(DependencyError::InvalidName(name.to_owned()));
            }
            if !names.insert(name) {
                return Err(DependencyError::DuplicateName(name.to_owned()));
            }
            if self.krate(dependency.crate_id).is_none() {
                return Err(DependencyError::UnknownCrate(dependency.crate_id));
            }
        }
        Ok(())
    }
}

/// An error in the resolved crate graph.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum CrateGraphError {
    /// No more crate IDs are available.
    #[error("crate ID space exhausted")]
    TooManyCrates,
    /// A crate has an invalid dependency.
    #[error("invalid dependency of {krate:?}: {error}")]
    InvalidDependency {
        /// The crate declaring the dependency.
        krate: CrateId,
        /// The reason the dependency is invalid.
        #[source]
        error: DependencyError,
    },
    /// The graph contains a dependency cycle.
    #[error("crate graph contains a dependency cycle")]
    DependencyCycle,
}

/// An error in a crate or profile dependency.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DependencyError {
    /// The resolved dependency name is empty or contains a dash.
    #[error("invalid resolved dependency name: {0:?}")]
    InvalidName(String),
    /// The same dependency name is used more than once in a dependency list.
    #[error("duplicate dependency name: {0:?}")]
    DuplicateName(String),
    /// The dependency points at an unregistered crate ID.
    #[error("unknown dependency crate: {0:?}")]
    UnknownCrate(CrateId),
}

/// Represents a crate in the crate graph.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Crate {
    /// The name of the crate.
    pub name: String,
    /// The version of the crate, if available.
    pub version: Option<semver::Version>,
    /// The Rust edition of the crate.
    pub edition: Edition,

    /// The root file of the crate.
    pub root_file: FileId,
    /// The source root of the crate.
    pub source_root: SourceRootId,

    /// The origin of the crate.
    pub origin: CrateOrigin,
    /// The kind of the crate.
    pub kind: CrateKind,
    /// The target for which this crate node was resolved.
    pub target: TargetId,

    /// The dependencies of the crate.
    pub dependencies: Vec<Dependency>,
    /// The configuration options for conditional compilation.
    pub cfg: BTreeSet<Cfg>,
    /// The environment variables for the crate.
    pub env: BTreeMap<String, String>,
}

/// Represents a dependency of a crate in the crate graph.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Dependency {
    /// The resolved name by which the depending crate refers to this dependency.
    ///
    /// This can differ from the dependency's crate name. Use underscores in place of
    /// any dashes in the original package or dependency name.
    pub name: String,
    /// The unique identifier of the crate that this dependency points to.
    pub crate_id: CrateId,
    /// Indicates whether this dependency is a prelude dependency.
    pub prelude: bool,
}

/// Represents the origin of a Rust crate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CrateOrigin {
    /// The crate is part of the Rust sysroot (e.g., `std`, `core`).
    Sysroot,
    /// The crate is an external dependency (e.g., from crates.io).
    External,
    /// The crate is part of the current workspace.
    Workspace,
}

/// Represents the kind of a Rust crate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CrateKind {
    /// The crate is a library crate.
    Library,
    /// The crate is a binary crate.
    Binary,
    /// The crate is a proc-macro crate.
    ProcMacro,
}

/// Represents the edition of a Rust crate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Edition {
    /// The 2015 edition of Rust.
    E2015,
    /// The 2018 edition of Rust.
    E2018,
    /// The 2021 edition of Rust.
    E2021,
    /// The 2024 edition of Rust.
    E2024,
}
