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

//! Defines the `Target` struct, which represents a target platform for which code can be compiled.

use crate::cfg::Cfg;
use std::collections::BTreeSet;

/// A unique identifier for a target platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TargetId(pub u32);

/// Represents a target platform for which code can be compiled.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Target {
    /// The target triple.
    pub triple: String,
    /// The pointer width of the target platform (in bits).
    pub pointer_width: u8,
    /// The endianness of the target platform.
    pub endian: Endian,
    /// The LLVM data layout string of the target platform, if specified.
    pub data_layout: Option<String>,
    /// The set of configuration options for the target platform.
    pub cfg: BTreeSet<Cfg>,
}

/// Represents the endianness of a target platform.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Endian {
    /// The Little-endian.
    Little,
    /// The Big-endian.
    Big,
}
