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

// wasm-bindgen-test uses `self` to detect browser and worker runtimes.
// Bun also defines it in its Node-compatible runtime.
if (typeof Bun !== "undefined") {
    delete globalThis.self;
}
