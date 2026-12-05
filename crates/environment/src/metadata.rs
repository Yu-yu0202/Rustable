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

//! Defines the metadata structures for an environment.

/// Represents the metadata of an environment, including its name, version, and toolchain information.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EnvironmentMetadata {
    /// The name of the environment.
    pub name: String,
    /// The version of the environment.
    pub version: semver::Version,
    /// The toolchain information associated with the environment.
    pub toolchain: ToolchainInfo,
}

/// Represents the toolchain information, including its version, commit hash, and channel.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ToolchainInfo {
    /// The version of the toolchain.
    pub version: semver::Version,
    /// The commit hash of the toolchain, if available.
    pub commit_hash: Option<String>,
    /// The channel of the toolchain.
    pub channel: Channel,
}
/// Represents the channel of the toolchain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Channel {
    /// The stable channel of the toolchain.
    Stable,
    /// The beta channel of the toolchain.
    Beta,
    /// The nightly channel of the toolchain.
    Nightly,
    /// A custom channel of the toolchain.
    Custom,
}
