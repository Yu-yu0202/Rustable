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

//! Provides a WebAssembly interface for the [Rustable Analyzer](rustable_analyzer).

use rustable_analyzer::analyzer::Analyzer;
use wasm_bindgen::prelude::*;

/// A WebAssembly interface for the [`Analyzer`].
#[derive(Debug)]
#[wasm_bindgen]
pub struct WasmAnalyzer {
    inner: Analyzer,
}

#[wasm_bindgen]
impl WasmAnalyzer {
    /// Creates a new instance of the `WasmAnalyzer`.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        console_error_panic_hook::set_once();

        Self {
            inner: Analyzer::new(),
        }
    }

    /// Sets the source code for the analyzer.
    #[wasm_bindgen(js_name = setSource)]
    pub fn set_source(&mut self, source: String) {
        self.inner.set_source(source);
    }

    /// Returns the completions for the given offset in the source code.
    ///
    /// # Errors
    /// Returns [`JsValue`](wasm_bindgen::JsValue) serialized [`AnalyzerError`](rustable_analyzer::error::AnalyzerError) if the completion process fails.
    pub fn completions(&self, offset: u32) -> Result<JsValue, JsValue> {
        let items = self
            .inner
            .completions(offset)
            .map_err(|e| JsError::new(&e.to_string()))?;

        Ok(serde_wasm_bindgen::to_value(&items)?)
    }
}

impl Default for WasmAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}
