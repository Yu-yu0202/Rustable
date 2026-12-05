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

//! Validation tests for environments and resolved graphs.

use rustable_environment::cfg::Cfg;
use rustable_environment::crate_graph::{
    Crate, CrateGraph, CrateGraphError, CrateId, CrateKind, CrateOrigin, Dependency,
    DependencyError, Edition,
};
use rustable_environment::environment::{Environment, EnvironmentError};
use rustable_environment::metadata::{Channel, EnvironmentMetadata, ToolchainInfo};
use rustable_environment::profile::Profile;
use rustable_environment::source::{FileId, SourceFile, SourceRoot, SourceRootId, SourceStore};
use rustable_environment::target::{Endian, Target, TargetId};

const JUDGE: TargetId = TargetId(0);
const BROWSER: TargetId = TargetId(1);

fn fixture() -> Result<(Environment, Crate), Box<dyn std::error::Error>> {
    let mut sources = SourceStore::new();
    let root_file = sources.insert_file(SourceFile {
        path: "/lib.rs".into(),
        content: "".into(),
    })?;
    let source_root = sources.insert_root(SourceRoot {
        files: vec![root_file],
    })?;
    let krate = Crate {
        name: "example".into(),
        version: Some(semver::Version::new(1, 0, 0)),
        edition: Edition::E2024,
        root_file,
        source_root,
        origin: CrateOrigin::External,
        kind: CrateKind::Library,
        target: JUDGE,
        dependencies: Vec::new(),
        cfg: Default::default(),
        env: Default::default(),
    };
    let environment = Environment {
        metadata: EnvironmentMetadata {
            name: "example".into(),
            version: semver::Version::new(0, 1, 0),
            toolchain: ToolchainInfo {
                version: semver::Version::new(1, 100, 0),
                commit_hash: None,
                channel: Channel::Stable,
            },
        },
        sources,
        targets: [
            (JUDGE, target("x86_64-unknown-linux-gnu", 64)),
            (BROWSER, target("wasm32-wasip1", 32)),
        ]
        .into(),
        crate_graph: CrateGraph::new(),
        profiles: Default::default(),
    };
    Ok((environment, krate))
}

fn target(triple: &str, pointer_width: u8) -> Target {
    Target {
        triple: triple.into(),
        pointer_width,
        endian: Endian::Little,
        data_layout: None,
        cfg: Default::default(),
    }
}

fn dependency(name: &str, crate_id: CrateId) -> Dependency {
    Dependency {
        name: name.into(),
        crate_id,
        prelude: true,
    }
}

fn profile(target: TargetId, dependencies: Vec<Dependency>) -> Profile {
    Profile {
        edition: Edition::E2024,
        target,
        dependencies,
        cfg: Default::default(),
        env: Default::default(),
    }
}

#[test]
fn accepts_variants_forward_dependencies_and_multiple_profiles()
-> Result<(), Box<dyn std::error::Error>> {
    let (mut env, mut krate) = fixture()?;
    let first = env.crate_graph.insert_crate(krate.clone())?;
    krate.version = Some(semver::Version::new(2, 0, 0));
    krate.cfg = [Cfg::KeyValue {
        key: "feature".into(),
        value: "browser".into(),
    }]
    .into();
    krate.target = BROWSER;
    let second = env.crate_graph.insert_crate(krate.clone())?;

    krate.dependencies = vec![dependency("next", CrateId(3))];
    let third = env.crate_graph.insert_crate(krate.clone())?;
    krate.dependencies = vec![dependency("renamed", second)];
    let fourth = env.crate_graph.insert_crate(krate)?;
    assert_eq!(
        [first, second, third, fourth],
        [CrateId(0), CrateId(1), CrateId(2), CrateId(3)]
    );

    _ = env.profiles.insert(
        "judge".into(),
        profile(JUDGE, vec![dependency("example", first)]),
    );
    _ = env.profiles.insert(
        "browser".into(),
        profile(BROWSER, vec![dependency("example", third)]),
    );
    env.validate()?;
    assert_eq!(env.crate_graph.crates().len(), 4);
    assert!(env.crate_graph.krate(third).is_some());
    Ok(())
}

#[test]
fn rejects_unknown_dependency_duplicate_names_and_cycles() -> Result<(), Box<dyn std::error::Error>>
{
    let (env, mut krate) = fixture()?;
    let mut graph = env.crate_graph;
    krate.dependencies = vec![dependency("next", CrateId(1))];
    let first = graph.insert_crate(krate.clone())?;
    assert_eq!(
        graph.validate(),
        Err(CrateGraphError::InvalidDependency {
            krate: first,
            error: DependencyError::UnknownCrate(CrateId(1)),
        })
    );

    let mut duplicate = graph.clone();
    krate.dependencies = vec![dependency("same", first), dependency("same", first)];
    let second = duplicate.insert_crate(krate.clone())?;
    assert_eq!(
        duplicate.validate(),
        Err(CrateGraphError::InvalidDependency {
            krate: second,
            error: DependencyError::DuplicateName("same".into()),
        })
    );

    krate.dependencies = vec![dependency("back", first)];
    _ = graph.insert_crate(krate.clone())?;
    assert_eq!(graph.validate(), Err(CrateGraphError::DependencyCycle));
    let mut self_cycle = CrateGraph::new();
    _ = self_cycle.insert_crate(krate)?;
    assert_eq!(self_cycle.validate(), Err(CrateGraphError::DependencyCycle));
    Ok(())
}

#[test]
fn rejects_invalid_crate_root_and_target_references() -> Result<(), Box<dyn std::error::Error>> {
    let (mut env, krate) = fixture()?;
    let another_root = env.sources.insert_root(SourceRoot { files: vec![] })?;
    let missing_file = FileId(99);
    let missing_root = SourceRootId(99);
    let missing_target = TargetId(99);
    let id = CrateId(0);
    for (candidate, error) in [
        (
            Crate {
                root_file: missing_file,
                ..krate.clone()
            },
            EnvironmentError::UnknownRootFile {
                krate: id,
                file: missing_file,
            },
        ),
        (
            Crate {
                source_root: missing_root,
                ..krate.clone()
            },
            EnvironmentError::UnknownSourceRoot {
                krate: id,
                root: missing_root,
            },
        ),
        (
            Crate {
                source_root: another_root,
                ..krate.clone()
            },
            EnvironmentError::RootFileOutsideSourceRoot {
                krate: id,
                file: krate.root_file,
                root: another_root,
            },
        ),
        (
            Crate {
                target: missing_target,
                ..krate
            },
            EnvironmentError::UnknownCrateTarget {
                krate: id,
                target: missing_target,
            },
        ),
    ] {
        env.crate_graph = CrateGraph::new();
        assert_eq!(env.crate_graph.insert_crate(candidate)?, id);
        assert_eq!(env.validate(), Err(error));
    }
    Ok(())
}

#[test]
fn rejects_invalid_profile_references() -> Result<(), Box<dyn std::error::Error>> {
    let (mut env, _) = fixture()?;
    let missing_target = TargetId(99);
    _ = env
        .profiles
        .insert("judge".into(), profile(missing_target, vec![]));
    assert_eq!(
        env.validate(),
        Err(EnvironmentError::UnknownProfileTarget {
            profile: "judge".into(),
            target: missing_target,
        })
    );
    let missing_crate = CrateId(99);
    _ = env.profiles.insert(
        "judge".into(),
        profile(JUDGE, vec![dependency("missing", missing_crate)]),
    );
    assert_eq!(
        env.validate(),
        Err(EnvironmentError::InvalidProfileDependency {
            profile: "judge".into(),
            error: DependencyError::UnknownCrate(missing_crate),
        })
    );
    Ok(())
}
