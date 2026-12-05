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

//! Provides code completion function.

use crate::{analyzer::Analyzer, error::AnalyzerError};
use ra_hir::PrefixKind;
use ra_ide::{CallableSnippets, CompletionConfig, CompletionFieldsToResolve, RaFixtureConfig};
use ra_ide_db::imports::insert_use::{ImportGranularity, InsertUseConfig};
use serde::Serialize;

/// Represents a text edit operation.
#[derive(Debug, Clone, Serialize)]
pub struct TextEdit {
    /// The start byte offset of the text to be replaced.
    pub start: u32,
    /// The end byte offset of the text to be replaced.
    pub end: u32,
    /// The text to be inserted in place of the replaced text.
    pub insert: String,
}

/// Represents a completion item returned by the analyzer.
#[derive(Debug, Clone, Serialize)]
pub struct CompletionItem {
    /// The label of the completion item.
    pub label: String,
    /// An optional detail message providing additional information about the completion item.
    pub detail: Option<String>,
    /// A list of text edits associated with the completion item.
    pub edits: Vec<TextEdit>,
}

impl Analyzer {
    /// Returns a list of completion items at the given byte offset.
    ///
    /// # Errors
    ///
    /// Returns an [`AnalyzerError`] if the analysis is cancelled or if the provided offset is invalid.
    /// - [`AnalyzerError::Cancelled`]:  the analysis is cancelled.
    /// - [`AnalyzerError::InvalidOffset`]: the provided byte offset is invalid.
    pub fn completions(&self, offset: u32) -> Result<Vec<CompletionItem>, AnalyzerError> {
        let position = self.position(offset)?;
        let analysis = self.host().analysis();

        let items = analysis
            .completions(&completion_config(), position, None)
            .map_err(|_| AnalyzerError::Cancelled)?
            .unwrap_or_default();

        Ok(items
            .into_iter()
            .map(|item| CompletionItem {
                label: item.label.primary.to_string(),
                detail: item.detail,
                edits: item
                    .text_edit
                    .into_iter()
                    .map(|edit| TextEdit {
                        start: edit.delete.start().into(),
                        end: edit.delete.end().into(),
                        insert: edit.insert,
                    })
                    .collect(),
            })
            .collect())
    }
}

const fn completion_config() -> CompletionConfig<'static> {
    CompletionConfig {
        enable_postfix_completions: false,
        enable_imports_on_the_fly: false,
        enable_self_on_the_fly: true,
        enable_auto_iter: false,
        enable_auto_await: false,
        enable_auto_dyn: false,
        enable_private_editable: false,
        enable_term_search: false,
        enable_turbofish: false,
        term_search_fuel: 0,
        full_function_signatures: false,
        callable: Some(CallableSnippets::AddParentheses),
        add_colons_to_module: true,
        add_semicolon_to_unit: true,
        snippet_cap: None,

        insert_use: InsertUseConfig {
            granularity: ImportGranularity::Crate,
            prefix_kind: PrefixKind::Plain,
            enforce_granularity: true,
            group: true,
            skip_glob_imports: true,
        },

        prefer_no_std: false,
        prefer_prelude: true,
        prefer_absolute: false,
        snippets: Vec::new(),
        limit: None,
        fields_to_resolve: CompletionFieldsToResolve::empty(),
        exclude_flyimport: Vec::new(),
        exclude_traits: &[],
        ra_fixture: RaFixtureConfig::default(),
    }
}
