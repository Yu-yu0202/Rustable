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

//! Defines project configurations for a resolved environment.

use crate::cfg::Cfg;
use crate::crate_graph::{Dependency, Edition};
use crate::target::TargetId;
use std::collections::{BTreeMap, BTreeSet};

/// A named configuration for a user project in an environment.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Profile {
    /// The edition of the project.
    pub edition: Edition,
    /// The target of this project configuration, independent of Rustable's host.
    pub target: TargetId,
    /// The direct dependencies that this configuration exposes to the project.
    pub dependencies: Vec<Dependency>,
    /// The set of configuration options for the build profile.
    pub cfg: BTreeSet<Cfg>,
    /// The environment variables for the build profile.
    pub env: BTreeMap<String, String>,
}
