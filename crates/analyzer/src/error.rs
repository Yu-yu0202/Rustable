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

//! Defines the error types for the [`Analyzer`](crate::analyzer::Analyzer).

use rustable_environment::environment::EnvironmentError;
use thiserror::Error;

/// An error that can occur when constructing an analyzer from an environment.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum EnvironmentLoadError {
    /// The environment failed validation.
    #[error(transparent)]
    InvalidEnvironment(#[from] EnvironmentError),
    /// The selected profile does not exist.
    #[error("unknown environment profile: {0:?}")]
    UnknownProfile(String),
    /// The inputs exceed rust-analyzer's file ID space.
    #[error("too many input files for rust-analyzer")]
    TooManyFiles,
    /// Rust-analyzer rejected a dependency because it would introduce a cycle.
    #[error("rust-analyzer rejected a dependency: {0}")]
    DependencyCycle(String),
}

/// An error that can occur during analysis.
#[derive(Copy, Clone, PartialEq, Eq, Error, Debug)]
pub enum AnalyzerError {
    /// The analysis is cancelled.
    #[error("analysis was cancelled")]
    Cancelled,

    /// An invalid byte offset to the analyzer.
    #[error("invalid byte offset: {0}")]
    InvalidOffset(u32),
}
