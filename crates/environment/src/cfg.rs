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

//! Defines the configuration structures for conditional compilation.

/// Represents a configuration option (`#[cfg(...)]`) for conditional compilation.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Cfg {
    /// A flag configuration option.
    ///
    /// example: `#[cfg(unix)]` is `Cfg::Flag("unix")`
    Flag(String),

    /// A key-value configuration option.
    ///
    /// example: `#[cfg(target_os = "linux")]` is `Cfg::KeyValue { key: "target_os", value: "linux" }`
    KeyValue {
        /// The key of the configuration option.
        key: String,
        /// The value of the configuration option.
        value: String,
    },
}
