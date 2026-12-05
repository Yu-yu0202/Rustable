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

//! Tests [`Analyzer::completions`] works as expected.

use std::error::Error;

use rustable_analyzer::{
    analyzer::Analyzer, completion::CompletionItem, error::EnvironmentLoadError,
};
use rustable_environment::cfg::Cfg;
use rustable_environment::crate_graph::{
    Crate, CrateGraph, CrateKind, CrateOrigin, Dependency, Edition,
};
use rustable_environment::environment::Environment;
use rustable_environment::metadata::{Channel, EnvironmentMetadata, ToolchainInfo};
use rustable_environment::profile::Profile;
use rustable_environment::source::{SourceFile, SourceRoot, SourceStore};
use rustable_environment::target::{Endian, Target, TargetId};

const LINUX: TargetId = TargetId(0);
const WASI: TargetId = TargetId(1);

const SOURCE: &str = r#"
struct Point {
    x: i64,
    y: i64,
}

impl Point {
    fn norm(&self) -> i64 {
        self.x * self.x + self.y * self.y
    }
}

fn main() {
    let p = Point { x: 1, y: 2 };
    p.
}
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn struct_field_completion() -> Result<(), Box<dyn Error>> {
    let mut analyzer = Analyzer::new();
    let items = complete(&mut analyzer, SOURCE)?;

    assert_field(&items, "x", "i64");
    assert_field(&items, "y", "i64");
    assert!(items.iter().any(|i| i.label.starts_with("norm")));

    let edited = SOURCE.replace("y: i64", "y: u32");
    let items = complete(&mut analyzer, &edited)?;
    assert_field(&items, "y", "u32");
    Ok(())
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn external_crate_completion() -> Result<(), Box<dyn Error>> {
    let (mut environment, krate) =
        fixture(&[("lib.rs", "pub struct Point { pub x: i64, pub y: u32 }")])?;
    let crate_id = environment.crate_graph.insert_crate(krate)?;
    _ = environment.profiles.insert(
        "judge".into(),
        Profile {
            edition: Edition::E2024,
            target: LINUX,
            dependencies: vec![Dependency {
                name: "my_lib".into(),
                crate_id,
                prelude: true,
            }],
            cfg: Default::default(),
            env: Default::default(),
        },
    );
    assert!(matches!(
        Analyzer::from_environment(&environment, "unknown"),
        Err(EnvironmentLoadError::UnknownProfile(name)) if name == "unknown"
    ));
    let mut analyzer = Analyzer::from_environment(&environment, "judge")?;
    assert!(analyzer.source().is_empty());
    let items = complete(
        &mut analyzer,
        r#"
use my_lib::Point;

fn main() {
    let p = Point { x: 1, y: 2 };
    p.
}
"#,
    )?;
    assert_field(&items, "x", "i64");
    assert_field(&items, "y", "u32");
    Ok(())
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn renamed_dependencies_keep_separate_crate_configurations() -> Result<(), Box<dyn Error>> {
    let (mut environment, mut krate) = fixture(&[
        (
            "lib.rs",
            r#"
#[rustc_builtin_macro]
macro_rules! include { () => {} }
#[rustc_builtin_macro]
macro_rules! env { () => {} }

#[cfg(all(target_os = "linux", target_pointer_width = "64", target_endian = "little", feature = "point"))]
include!(env!("POINT_FILE"));
"#,
        ),
        ("first.rs", "pub struct Point { pub x: i64 }"),
        ("second.rs", "pub struct Point { pub x: u32 }"),
        ("facade.rs", "pub use aliased_dep::Point;"),
    ])?;
    krate.cfg = [Cfg::KeyValue {
        key: "feature".into(),
        value: "point".into(),
    }]
    .into();
    // These nodes share a source root and cfg; their environment variables select different files.
    krate.env = [("POINT_FILE".into(), "first.rs".into())].into();
    let original = environment.crate_graph.insert_crate(krate.clone())?;
    let first = environment.crate_graph.insert_crate(krate.clone())?;
    krate.env = [("POINT_FILE".into(), "/my_lib/src/second.rs".into())].into();
    let second = environment.crate_graph.insert_crate(krate.clone())?;
    let facade = environment.crate_graph.insert_crate(Crate {
        name: "facade".into(),
        root_file: environment
            .sources
            .file_id("/my_lib/src/facade.rs".as_ref())
            .ok_or("missing facade source")?,
        dependencies: vec![Dependency {
            name: "aliased_dep".into(),
            crate_id: second,
            prelude: true,
        }],
        ..krate
    })?;
    _ = environment.profiles.insert(
        "browser".into(),
        Profile {
            edition: Edition::E2024,
            target: WASI,
            dependencies: vec![
                Dependency {
                    name: "original".into(),
                    crate_id: original,
                    prelude: false,
                },
                Dependency {
                    name: "first".into(),
                    crate_id: first,
                    prelude: true,
                },
                Dependency {
                    name: "second".into(),
                    crate_id: facade,
                    prelude: true,
                },
            ],
            cfg: [Cfg::Flag("browser_profile".into())].into(),
            env: Default::default(),
        },
    );
    let mut analyzer = Analyzer::from_environment(&environment, "browser")?;
    let source = r#"
#[cfg(all(browser_profile, target_os = "wasi", target_pointer_width = "32"))]
fn main() {
    let p = first::Point { x: 1 };
    p.
}
"#;
    assert_field(&complete(&mut analyzer, source)?, "x", "i64");
    assert_field(
        &complete(&mut analyzer, &source.replace("first::", "second::"))?,
        "x",
        "u32",
    );
    Ok(())
}

fn fixture(files: &[(&str, &str)]) -> Result<(Environment, Crate), Box<dyn Error>> {
    let mut sources = SourceStore::new();
    let files = files
        .iter()
        .map(|(path, content)| {
            sources.insert_file(SourceFile {
                path: format!("/my_lib/src/{path}").into(),
                content: (*content).into(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let root_file = sources
        .file_id("/my_lib/src/lib.rs".as_ref())
        .ok_or("missing library root")?;
    let source_root = sources.insert_root(SourceRoot { files })?;
    let krate = Crate {
        name: "my_lib".into(),
        version: Some("1.0.0".parse()?),
        edition: Edition::E2024,
        root_file,
        source_root,
        origin: CrateOrigin::External,
        kind: CrateKind::Library,
        target: LINUX,
        dependencies: Vec::new(),
        cfg: Default::default(),
        env: Default::default(),
    };
    let environment = Environment {
        metadata: EnvironmentMetadata {
            name: "sample".into(),
            version: "1.0.0".parse()?,
            toolchain: ToolchainInfo {
                version: "1.100.0".parse()?,
                commit_hash: None,
                channel: Channel::Stable,
            },
        },
        sources,
        targets: [
            (LINUX, target("x86_64-unknown-linux-gnu", 64, "linux")),
            (WASI, target("wasm32-wasip1", 32, "wasi")),
        ]
        .into(),
        crate_graph: CrateGraph::new(),
        profiles: Default::default(),
    };
    Ok((environment, krate))
}

fn target(triple: &str, pointer_width: u8, os: &str) -> Target {
    Target {
        triple: triple.into(),
        pointer_width,
        endian: Endian::Little,
        data_layout: None,
        cfg: [Cfg::KeyValue {
            key: "target_os".into(),
            value: os.into(),
        }]
        .into(),
    }
}

fn complete(analyzer: &mut Analyzer, source: &str) -> Result<Vec<CompletionItem>, Box<dyn Error>> {
    let offset = source.rfind("p.").ok_or("missing completion marker")? + 2;
    analyzer.set_source(source.to_owned());
    Ok(analyzer.completions(u32::try_from(offset)?)?)
}

fn assert_field(items: &[CompletionItem], name: &str, ty: &str) {
    assert!(
        items
            .iter()
            .any(|i| i.label == name && i.detail.as_deref() == Some(ty)),
        "missing field {name}: {ty} in {items:?}",
    );
}
