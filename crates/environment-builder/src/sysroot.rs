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

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::BufReader,
    process::Command,
};

use camino::{Utf8Path, Utf8PathBuf};
use cargo_metadata::{
    BuildScript, DependencyKind, Message, Metadata, Node, NodeDep, Package, PackageId,
};
use rustable_environment::{
    cfg::Cfg,
    crate_graph::{
        Crate, CrateGraph, CrateGraphError, CrateId, CrateKind, CrateOrigin, Dependency, Edition,
    },
    source::SourceStore,
    target::{Target, TargetId},
};

use crate::sources::{LIBRARY_PATH, Sources, virtual_path};
use crate::toolchain::{invalid, run};
use crate::{BuildError, BuildOptions, Toolchain, target::parse_cfg};

// These are the user-visible sysroot entries, not a list of internal crates.
const PUBLIC_CRATES: [(&str, bool); 5] = [
    ("core", true),
    ("alloc", false),
    ("std", true),
    ("test", false),
    ("proc_macro", false),
];

pub(crate) fn load(
    toolchain: &Toolchain,
    target: &Target,
    target_id: TargetId,
    options: &BuildOptions,
) -> Result<(SourceStore, CrateGraph, Vec<Dependency>), BuildError> {
    let metadata = metadata(toolchain, &target.triple, options)?;
    let build_outputs = options
        .build_script_messages
        .as_deref()
        .map(build_outputs)
        .transpose()?
        .unwrap_or_default();
    let library = &toolchain.rust_src;
    let nodes = metadata
        .resolve
        .as_ref()
        .ok_or_else(|| graph_error("missing resolved dependencies"))?;
    let nodes: BTreeMap<_, _> = nodes.nodes.iter().map(|node| (&node.id, node)).collect();
    let packages: BTreeMap<_, _> = metadata
        .packages
        .iter()
        .map(|package| (&package.id, package))
        .collect();
    let local_by_name: BTreeMap<_, _> = metadata
        .packages
        .iter()
        .filter(|pkg| pkg.source.is_none() && pkg.manifest_path.starts_with(library))
        .map(|pkg| (pkg.name.as_str(), &pkg.id))
        .collect();

    let mut public = Vec::new();
    for (name, prelude) in PUBLIC_CRATES {
        if let Some(&id) = local_by_name.get(name) {
            public.push((name, prelude, id));
        } else if matches!(name, "core" | "alloc" | "std") {
            return Err(graph_error(format!("missing {name} library in {library}")));
        }
    }
    // rustc-std-workspace-* crates are Cargo shims. rust-analyzer links
    // consumers to the actual sysroot crates so that lang items remain unique.
    let patches: BTreeMap<_, _> = metadata
        .packages
        .iter()
        .filter_map(|pkg| {
            let name = pkg.name.strip_prefix("rustc-std-workspace-")?;
            let real = local_by_name.get(name)?;
            Some((&pkg.id, *real))
        })
        .collect();
    let mut pending: Vec<_> = public.iter().map(|&(_, _, id)| id).collect();
    let mut reachable = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if reachable.insert(id) {
            let node = nodes
                .get(id)
                .ok_or_else(|| graph_error(format!("missing node {id}")))?;
            pending.extend(normal_dependencies(node).map(|dep| dependency_id(dep, &patches)));
        }
    }

    let mut sources = Sources::default();
    let library_prefix = Utf8Path::new(LIBRARY_PATH);
    // Paths in std/core import sibling source trees such as stdarch and
    // portable-simd. Keep the library tree in one root and add only the
    // vendored packages reachable for the analysis target.
    sources.collect(library, library_prefix, true)?;
    let mut entries = Vec::with_capacity(reachable.len());
    let mut ids = BTreeMap::new();
    for (index, id) in reachable.into_iter().enumerate() {
        let pkg = packages
            .get(id)
            .ok_or_else(|| graph_error(format!("missing package {id}")))?;
        let lib = pkg
            .targets
            .iter()
            .find(|t| t.is_lib() || t.is_rlib() || t.is_dylib() || t.is_proc_macro())
            .ok_or_else(|| graph_error(format!("missing library target for {id}")))?;
        let directory = pkg
            .manifest_path
            .parent()
            .ok_or_else(|| graph_error(format!("missing manifest directory for {id}")))?;
        let (base, prefix) = if directory.starts_with(library) && lib.src_path.starts_with(library)
        {
            if directory
                .strip_prefix(library)
                .is_ok_and(|path| path.starts_with("vendor"))
            {
                sources.collect(
                    directory,
                    &virtual_path(library, directory, library_prefix)?,
                    false,
                )?;
            }
            (library.as_path(), Utf8PathBuf::from(LIBRARY_PATH))
        } else {
            let prefix = Utf8PathBuf::from(format!(
                "/sysroot/dependencies/{index}-{}-{}",
                pkg.name, pkg.version
            ));
            sources.collect(directory, &prefix, false)?;
            (directory, prefix)
        };
        let source_path = virtual_path(base, &lib.src_path, &prefix)?;
        let manifest = virtual_path(base, &pkg.manifest_path, &prefix)?;
        let output = build_outputs
            .get(id)
            .map(|output| {
                let out_dir = Utf8PathBuf::from(format!("/sysroot/build/{index}"));
                sources.collect(&output.out_dir, &out_dir, false)?;
                Ok::<_, BuildError>((output, out_dir))
            })
            .transpose()?;
        let id_number = u32::try_from(index).map_err(|_| CrateGraphError::TooManyCrates)?;
        _ = ids.insert(id, CrateId(id_number));
        entries.push((pkg, lib, source_path, manifest, output));
    }
    let (sources, source_root) = sources.finish()?;

    let mut graph = CrateGraph::new();
    for (pkg, lib, source_path, manifest, output) in entries {
        let node = nodes[&pkg.id];
        let root_file = sources.file_id(&source_path).ok_or_else(|| {
            graph_error(format!(
                "library root source {source_path} was not collected"
            ))
        })?;
        let mut cfg: BTreeSet<_> = node
            .features
            .iter()
            .map(|feature| Cfg::KeyValue {
                key: "feature".into(),
                value: feature.to_string(),
            })
            .collect();
        let dependencies = normal_dependencies(node)
            .map(|dep| Dependency {
                name: dep.name.replace('-', "_"),
                crate_id: ids[dependency_id(dep, &patches)],
                prelude: true,
            })
            .collect();
        let mut env = package_env(pkg, &lib.name, &manifest);
        if let Some((output, out_dir)) = output {
            for entry in &output.cfgs {
                _ = cfg.insert(parse_cfg(entry)?);
            }
            env.extend(output.env.iter().cloned());
            _ = env.insert("OUT_DIR".into(), out_dir.into_string());
        }
        _ = graph.insert_crate(Crate {
            name: lib.name.clone(),
            version: Some(pkg.version.clone()),
            edition: match lib.edition {
                cargo_metadata::Edition::E2015 => Edition::E2015,
                cargo_metadata::Edition::E2018 => Edition::E2018,
                cargo_metadata::Edition::E2021 => Edition::E2021,
                cargo_metadata::Edition::E2024 => Edition::E2024,
                edition => {
                    return Err(graph_error(format!(
                        "unsupported edition {edition} in {}",
                        pkg.id
                    )));
                }
            },
            root_file,
            source_root,
            // Vendor dependencies also belong to the sysroot, as in rust-analyzer.
            origin: CrateOrigin::Sysroot,
            kind: if lib.is_proc_macro() {
                CrateKind::ProcMacro
            } else {
                CrateKind::Library
            },
            target: target_id,
            dependencies,
            cfg,
            env,
        })?;
    }
    let dependencies = public
        .into_iter()
        .map(|(name, prelude, id)| Dependency {
            name: name.into(),
            crate_id: ids[id],
            prelude,
        })
        .collect();
    Ok((sources, graph, dependencies))
}

fn metadata(
    toolchain: &Toolchain,
    target: &str,
    options: &BuildOptions,
) -> Result<Metadata, BuildError> {
    let manifest = toolchain.rust_src.join("Cargo.toml");
    if !manifest.is_file() {
        return Err(BuildError::MissingManifest(manifest));
    }
    let mut cmd = Command::new(&toolchain.cargo);
    _ = cmd
        .current_dir(&toolchain.rust_src)
        .env("RUSTC", &toolchain.rustc)
        .args([
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            target,
        ])
        .arg("--manifest-path")
        .arg(&manifest);
    if options.offline {
        _ = cmd.arg("--offline");
    }
    if !options.features.is_empty() {
        _ = cmd.arg("--features").arg(options.features.join(","));
    }
    let output = match run(&mut cmd) {
        Err(BuildError::CommandFailed { stderr, .. })
            if stderr.contains("requires a nightly version of Cargo") =>
        {
            // The installed sources can contain Rust's nightly-only Cargo features.
            // As in rust-analyzer, override the channel only for sysroot metadata.
            run(cmd.env("__CARGO_TEST_CHANNEL_OVERRIDE_DO_NOT_USE_THIS", "nightly"))?
        }
        result => result?,
    };
    serde_json::from_str(&output).map_err(|error| invalid("cargo metadata", error))
}

fn normal_dependencies(node: &Node) -> impl Iterator<Item = &NodeDep> {
    node.deps.iter().filter(|dep| {
        dep.dep_kinds
            .iter()
            .any(|kind| kind.kind == DependencyKind::Normal)
    })
}

fn build_outputs(path: &Utf8Path) -> Result<BTreeMap<PackageId, BuildScript>, BuildError> {
    let file_error = |source| BuildError::File {
        path: path.to_owned(),
        source,
    };
    let mut outputs = BTreeMap::new();
    for message in Message::parse_stream(BufReader::new(File::open(path).map_err(file_error)?)) {
        if let Message::BuildScriptExecuted(output) = message.map_err(file_error)? {
            let id = output.package_id.clone();
            if outputs.insert(id.clone(), output).is_some() {
                return Err(graph_error(format!(
                    "multiple build-script outputs for {id}; provide messages for one target"
                )));
            }
        }
    }
    Ok(outputs)
}

fn dependency_id<'a>(
    dep: &'a NodeDep,
    patches: &BTreeMap<&PackageId, &'a PackageId>,
) -> &'a PackageId {
    patches.get(&dep.pkg).copied().unwrap_or(&dep.pkg)
}

fn package_env(pkg: &Package, crate_name: &str, manifest: &Utf8Path) -> BTreeMap<String, String> {
    let optional = |value: &Option<String>| value.as_deref().unwrap_or_default().to_owned();
    [
        (
            "CARGO_MANIFEST_DIR",
            manifest.parent().map_or("", Utf8Path::as_str).into(),
        ),
        ("CARGO_MANIFEST_PATH", manifest.to_string()),
        ("CARGO_CRATE_NAME", crate_name.replace('-', "_")),
        ("CARGO_PKG_NAME", pkg.name.to_string()),
        ("CARGO_PKG_VERSION", pkg.version.to_string()),
        ("CARGO_PKG_VERSION_MAJOR", pkg.version.major.to_string()),
        ("CARGO_PKG_VERSION_MINOR", pkg.version.minor.to_string()),
        ("CARGO_PKG_VERSION_PATCH", pkg.version.patch.to_string()),
        ("CARGO_PKG_VERSION_PRE", pkg.version.pre.to_string()),
        ("CARGO_PKG_AUTHORS", pkg.authors.join(":")),
        ("CARGO_PKG_DESCRIPTION", optional(&pkg.description)),
        ("CARGO_PKG_HOMEPAGE", optional(&pkg.homepage)),
        ("CARGO_PKG_REPOSITORY", optional(&pkg.repository)),
        ("CARGO_PKG_LICENSE", optional(&pkg.license)),
        (
            "CARGO_PKG_LICENSE_FILE",
            pkg.license_file
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        ),
        (
            "CARGO_PKG_README",
            pkg.readme
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        ),
        (
            "CARGO_PKG_RUST_VERSION",
            pkg.rust_version
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        ),
    ]
    .into_iter()
    .map(|(key, value)| (key.into(), value))
    .collect()
}

fn graph_error(detail: impl ToString) -> BuildError {
    BuildError::SysrootGraph(detail.to_string())
}
