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

//! Tests a real rust-src environment on both the native and WASM analyzer.

use std::{collections::BTreeMap, error::Error};

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

use rustable_analyzer::{analyzer::Analyzer, completion::CompletionItem};
use rustable_environment::{
    crate_graph::Crate,
    environment::Environment,
    metadata::EnvironmentMetadata,
    profile::Profile,
    source::{SourceFile, SourceRoot},
    target::{Target, TargetId},
};
#[cfg(target_arch = "wasm32")]
use rustable_environment::{crate_graph::CrateGraph, source::SourceStore};
use serde::{Deserialize, Serialize};

// This is test transport only. Rebuild the model through its normal APIs on
// WASM so path, ID, and graph validation also run there.
#[derive(Serialize, Deserialize)]
struct Fixture {
    metadata: EnvironmentMetadata,
    files: Vec<SourceFile>,
    roots: Vec<SourceRoot>,
    crates: Vec<Crate>,
    targets: BTreeMap<TargetId, Target>,
    profiles: BTreeMap<String, Profile>,
}

#[cfg(not(target_arch = "wasm32"))]
fn load_environment() -> Result<Environment, Box<dyn Error>> {
    use rustable_environment_builder::{
        BuildError, BuildOptions, Toolchain, ToolchainOptions, build_environment,
    };
    use std::io::Write as _;

    let discovery = Instant::now();
    let toolchain = Toolchain::detect(&ToolchainOptions::default())?;
    let discovery_time = discovery.elapsed();
    assert!(toolchain.sysroot.is_absolute());
    assert!(toolchain.rust_src.is_absolute());
    assert!(toolchain.rust_src.join("core/src/lib.rs").is_file());
    assert!(!toolchain.host.is_empty());
    let absent = Toolchain::detect(&ToolchainOptions {
        rustc: Some(toolchain.rustc.clone()),
        rust_src: Some(toolchain.rust_src.join("__rustable_missing_rust_src__")),
        ..ToolchainOptions::default()
    });
    assert!(matches!(absent, Err(BuildError::MissingRustSrc(_))));

    let build_messages = std::env::var("RUSTABLE_SYSROOT_BUILD_MESSAGES").ok();
    let started = Instant::now();
    let environment = build_environment(
        &toolchain,
        &BuildOptions {
            target: std::env::var("RUSTABLE_SYSROOT_TARGET").ok(),
            offline: std::env::var_os("RUSTABLE_SYSROOT_OFFLINE").is_some(),
            build_script_messages: build_messages.as_deref().map(Into::into),
            ..BuildOptions::default()
        },
    )?;
    println!(
        "toolchain {} ({}); discovery {:?}, generation {:?}",
        toolchain.info.version,
        toolchain.host,
        discovery_time,
        started.elapsed()
    );
    if build_messages.is_some() {
        assert!(environment.crate_graph.crates().any(|(_, krate)| {
            krate
                .env
                .get("OUT_DIR")
                .is_some_and(|path| path.starts_with("/sysroot/build/"))
        }));
    }
    if let Some(path) = std::env::var_os("RUSTABLE_SYSROOT_FIXTURE") {
        let fixture = Fixture {
            metadata: environment.metadata.clone(),
            files: environment
                .sources
                .files()
                .map(|(_, file)| file.clone())
                .collect(),
            roots: environment
                .sources
                .roots()
                .map(|(_, root)| root.clone())
                .collect(),
            crates: environment
                .crate_graph
                .crates()
                .map(|(_, krate)| krate.clone())
                .collect(),
            targets: environment.targets.clone(),
            profiles: environment.profiles.clone(),
        };
        let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
        serde_json::to_writer(&mut file, &fixture)?;
        file.flush()?;
    }
    Ok(environment)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = r#"
    import { readFileSync } from "node:fs";
    export function read_fixture() {
        const path = process.env.RUSTABLE_SYSROOT_FIXTURE;
        if (!path) throw new Error("Set RUSTABLE_SYSROOT_FIXTURE to a native test fixture");
        return readFileSync(path);
    }
    export function wasm_memory_bytes(memory) {
        return memory.buffer.byteLength;
    }
"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    fn read_fixture() -> Result<Vec<u8>, wasm_bindgen::JsValue>;
    fn wasm_memory_bytes(memory: wasm_bindgen::JsValue) -> f64;
}

#[cfg(target_arch = "wasm32")]
fn load_environment() -> Result<Environment, Box<dyn Error>> {
    let started = Instant::now();
    let bytes = read_fixture().map_err(|error| format!("{error:?}"))?;
    let fixture: Fixture = serde_json::from_slice(&bytes)?;
    drop(bytes);
    let mut sources = SourceStore::new();
    for file in fixture.files {
        _ = sources.insert_file(file)?;
    }
    for root in fixture.roots {
        _ = sources.insert_root(root)?;
    }
    let mut crate_graph = CrateGraph::new();
    for krate in fixture.crates {
        _ = crate_graph.insert_crate(krate)?;
    }
    wasm_bindgen_test::console_log!("WASM fixture load {:?}", started.elapsed());
    Ok(Environment {
        metadata: fixture.metadata,
        sources,
        targets: fixture.targets,
        crate_graph,
        profiles: fixture.profiles,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn log(line: std::fmt::Arguments<'_>) {
    println!("{line}");
}

#[cfg(target_arch = "wasm32")]
fn log(line: std::fmt::Arguments<'_>) {
    wasm_bindgen_test::console_log!("{line}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), ignore = "requires installed rust-src")]
fn standard_library_completions() -> Result<(), Box<dyn Error>> {
    let environment = load_environment()?;
    environment.validate()?;
    assert!(
        environment
            .sources
            .file_id("/sysroot/library/core/src/lib.rs".as_ref())
            .is_some()
    );
    assert!(
        environment
            .sources
            .files()
            .any(|(_, file)| file.path.extension() == Some("md"))
    );
    assert!(
        environment
            .crate_graph
            .crates()
            .any(|(_, krate)| krate.name == "alloc")
    );
    assert!(
        environment
            .crate_graph
            .crates()
            .any(|(_, krate)| krate.name == "std")
    );
    let target = &environment.targets[&environment.profiles["default"].target];
    assert!(target.pointer_width > 0);
    assert!(
        target
            .data_layout
            .as_deref()
            .is_some_and(|data| !data.is_empty())
    );
    log(format_args!(
        "analysis target {}; {} crates, {} files, {} source bytes",
        target.triple,
        environment.crate_graph.crates().len(),
        environment.sources.files().len(),
        environment
            .sources
            .files()
            .map(|(_, file)| file.content.len())
            .sum::<usize>(),
    ));

    let started = Instant::now();
    let mut analyzer = Analyzer::from_environment(&environment, "default")?;
    drop(environment);
    log(format_args!(
        "analyzer initialization {:?}",
        started.elapsed()
    ));

    let first = "fn main() { Option::| }";
    let started = Instant::now();
    assert_completions(&complete(&mut analyzer, first)?, &["Some", "None"]);
    log(format_args!("first completion {:?}", started.elapsed()));
    let started = Instant::now();
    assert_completions(
        &analyzer.completions(u32::try_from(first.find('|').ok_or("marker")?)?)?,
        &["Some", "None"],
    );
    log(format_args!("repeated completion {:?}", started.elapsed()));

    for (source, expected) in [
        (
            "fn main() { let n = 1u64; n.| }",
            &["count_ones", "pow"][..],
        ),
        (
            "fn main() { let mut s = String::new(); s.| }",
            &["push_str", "len"],
        ),
        (
            "fn main() { let mut v = Vec::<i32>::new(); v.| }",
            &["push", "iter", "len"],
        ),
        (
            "fn main() { let mut v = vec![1, 2, 3]; v.| }",
            &["push", "iter", "len"],
        ),
        (
            "fn main() { let values = [1, 2, 3]; values.iter().| }",
            &["map", "filter", "collect"],
        ),
        ("use std::collections::|", &["HashMap", "BTreeMap"]),
        (
            "fn main() { let values: Vec<String> = Vec::new(); if let Some(value) = values.first() { value.| } }",
            &["as_str", "capacity"],
        ),
        (
            "fn main() { let r: Result<u8, ()> = Ok(0); r.| }",
            &["is_ok", "map_err"],
        ),
        (
            "#![no_std]\nfn main() { let n = 1u64; n.| }",
            &["count_ones", "pow"],
        ),
    ] {
        let started = Instant::now();
        let items = complete(&mut analyzer, source)?;
        log(format_args!(
            "after edit ({}) {:?}",
            expected.join(", "),
            started.elapsed()
        ));
        assert_completions(&items, expected);
    }
    #[cfg(target_arch = "wasm32")]
    log(format_args!(
        "WASM linear memory after completions: {:.0} bytes",
        wasm_memory_bytes(wasm_bindgen::memory())
    ));
    Ok(())
}

fn complete(analyzer: &mut Analyzer, source: &str) -> Result<Vec<CompletionItem>, Box<dyn Error>> {
    let (before, after) = source.split_once('|').ok_or("missing completion marker")?;
    analyzer.set_source(format!("{before}{after}"));
    Ok(analyzer.completions(u32::try_from(before.len())?)?)
}

fn assert_completions(items: &[CompletionItem], expected: &[&str]) {
    let labels: Vec<_> = items.iter().map(|item| item.label.as_str()).collect();
    for candidate in expected {
        assert!(
            labels.iter().any(|label| label == candidate
                || label
                    .strip_prefix(candidate)
                    .is_some_and(|rest| rest.starts_with('('))),
            "missing {candidate} in {labels:?}"
        );
    }
}
