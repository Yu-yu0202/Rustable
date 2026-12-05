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

use std::{io, process::ExitStatus};

use camino::Utf8PathBuf;
use rustable_environment::{
    crate_graph::CrateGraphError, environment::EnvironmentError, source::SourceStoreError,
};
use thiserror::Error;

/// A failure to discover a toolchain or construct an environment.
#[derive(Debug, Error)]
pub enum BuildError {
    /// An operation failed while preparing or running a compiler or Cargo probe.
    #[error("could not run {command}: {source}")]
    Run {
        /// The command being run.
        command: String,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// A compiler or Cargo probe returned an error status.
    #[error("{command} exited with {status}: {stderr}")]
    CommandFailed {
        /// The command being run.
        command: String,
        /// The exit status from the tool.
        status: ExitStatus,
        /// Diagnostic output from the tool.
        stderr: String,
    },
    /// A tool returned incomplete or invalid data.
    #[error("invalid {probe} output: {detail}")]
    ToolOutput {
        /// The name of the probe.
        probe: &'static str,
        /// The specific problem in its output.
        detail: String,
    },
    /// No readable standard library sources were found at the selected location.
    #[error(
        "rust-src not found at {0}; install the toolchain's sources or set rust_src explicitly"
    )]
    MissingRustSrc(Utf8PathBuf),
    /// The standard library sources lack the manifests needed for Cargo resolution.
    #[error("missing rust-src workspace manifest: {0}")]
    MissingManifest(Utf8PathBuf),
    /// A filesystem operation failed.
    #[error("could not access {path}: {source}")]
    File {
        /// The affected path.
        path: Utf8PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// Walking a source directory failed.
    #[error("could not walk source files: {0}")]
    Walk(#[from] walkdir::Error),
    /// A filesystem path cannot be mapped to a UTF-8 virtual path.
    #[error("cannot map source path {0:?} to a UTF-8 virtual path")]
    SourcePath(std::path::PathBuf),
    /// The metadata did not contain a usable standard library graph.
    #[error("invalid sysroot crate graph: {0}")]
    SysrootGraph(String),
    /// The collected files could not be registered.
    #[error(transparent)]
    Sources(#[from] SourceStoreError),
    /// The resolved crate nodes could not be registered.
    #[error(transparent)]
    CrateGraph(#[from] CrateGraphError),
    /// The constructed environment is inconsistent.
    #[error(transparent)]
    Environment(#[from] EnvironmentError),
}
