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

//! Builds resolved Rustable environments from locally installed Rust toolchains.
//!
//! The builder runs on native hosts. Its output can be used by a WebAssembly analyzer.

#![cfg(not(target_family = "wasm"))]

mod error;
mod sources;
mod sysroot;
mod target;
mod toolchain;

use rustable_environment::crate_graph::Edition;
use rustable_environment::environment::Environment;
use rustable_environment::metadata::EnvironmentMetadata;
use rustable_environment::profile::Profile;
use rustable_environment::target::TargetId;
use semver::Version;

pub use error::BuildError;
pub use toolchain::{Toolchain, ToolchainOptions};

/// The name of the user profile produced by [`build_environment`].
pub const DEFAULT_PROFILE: &str = "default";

/// Settings for the resolved environment and its user profile.
#[derive(Clone, Debug)]
pub struct BuildOptions {
    /// The name recorded in the environment metadata.
    pub name: String,
    /// The environment's version, independent of the Rust toolchain version.
    pub version: Version,
    /// The analysis target triple. Defaults to the selected toolchain's host.
    pub target: Option<String>,
    /// The user crate's edition.
    pub edition: Edition,
    /// Prevent Cargo from accessing the network while resolving the sysroot.
    pub offline: bool,
    /// Additional Cargo features for the sysroot workspace, e.g. `sysroot/backtrace`.
    pub features: Vec<String>,
    /// Optional Cargo `--message-format=json` output from a build of this sysroot
    /// and target. Matching build-script cfg, environment, and generated text
    /// files are imported; the builder does not run build scripts itself.
    pub build_script_messages: Option<camino::Utf8PathBuf>,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            name: "rust-stdlib".into(),
            version: Version::new(0, 1, 0),
            target: None,
            edition: Edition::E2024,
            offline: false,
            features: Vec::new(),
            build_script_messages: None,
        }
    }
}

/// Resolves the Rust standard library and returns a validated environment.
///
/// This loads the public sysroot libraries and their target-filtered library
/// dependencies from Cargo Metadata. It does not compile the sysroot.
///
/// # Errors
///
/// Returns an error if tool probes, dependency resolution, source loading, or
/// environment validation fails.
pub fn build_environment(
    toolchain: &Toolchain,
    options: &BuildOptions,
) -> Result<Environment, BuildError> {
    let triple = options.target.as_deref().unwrap_or(&toolchain.host);
    let target = target::query(toolchain, triple)?;
    let target_id = TargetId(0);
    let (sources, crate_graph, dependencies) =
        sysroot::load(toolchain, &target, target_id, options)?;
    let profile = Profile {
        edition: options.edition,
        target: target_id,
        dependencies,
        cfg: Default::default(),
        env: Default::default(),
    };
    let environment = Environment {
        metadata: EnvironmentMetadata {
            name: options.name.clone(),
            version: options.version.clone(),
            toolchain: toolchain.info.clone(),
        },
        sources,
        targets: [(target_id, target)].into(),
        crate_graph,
        profiles: [(DEFAULT_PROFILE.into(), profile)].into(),
    };
    environment.validate()?;
    Ok(environment)
}
