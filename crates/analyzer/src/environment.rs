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

//! Lowers a resolved Rustable environment to rust-analyzer inputs.

use std::collections::{BTreeMap, HashMap, HashSet};

use ra_base_db::target::{Arch, TargetData, TargetLoadResult};
use ra_base_db::{
    CrateBuilderId, CrateDisplayName, CrateGraphBuilder, CrateName, CrateOrigin,
    CrateWorkspaceData, DependencyBuilder, FileId, FileSet, LangCrateOrigin, SourceRoot,
    TargetKind, VfsPath,
};
use ra_cfg::CfgOptions;
use ra_hir::ChangeWithProcMacros;
use ra_ide::Edition;
use ra_intern::Symbol;
use rustable_environment::cfg::Cfg;
use rustable_environment::crate_graph::{
    CrateId, CrateKind, CrateOrigin as EnvironmentOrigin, Dependency, Edition as EnvironmentEdition,
};
use rustable_environment::environment::Environment;
use rustable_environment::source::{FileId as EnvironmentFileId, SourceFile};
use rustable_environment::target::{Endian, Target};
use triomphe::Arc;

use crate::analyzer::proc_macro_cwd;
use crate::error::EnvironmentLoadError;

pub(super) fn load(
    environment: &Environment,
    profile_name: &str,
) -> Result<(ChangeWithProcMacros, FileId), EnvironmentLoadError> {
    environment.validate()?;
    let profile = environment
        .profiles
        .get(profile_name)
        .ok_or_else(|| EnvironmentLoadError::UnknownProfile(profile_name.to_owned()))?;

    let mut files_by_root = vec![Vec::new(); environment.sources.roots().len()];
    let mut unassigned = Vec::new();
    for (id, file) in environment.sources.files() {
        let files = match environment.sources.root_for_file(id) {
            Some(root) => &mut files_by_root[root.0 as usize],
            None => &mut unassigned,
        };
        files.push((id, file));
    }

    let mut change = ChangeWithProcMacros::default();
    let mut roots = Vec::new();
    let mut file_ids = HashMap::new();
    // Rust-analyzer requires a source root for every registered file. Keep
    // unassigned files separate so crates cannot resolve modules into them.
    for files in files_by_root
        .iter()
        .chain((!unassigned.is_empty()).then_some(&unassigned))
    {
        roots.push(register_root(&mut change, files, &mut file_ids)?);
    }

    let workspace_data: BTreeMap<_, _> = environment
        .targets
        .iter()
        .map(|(&id, target)| {
            let data = CrateWorkspaceData {
                target: target_data(target),
                toolchain: Some(environment.metadata.toolchain.version.clone()),
            };
            (id, Arc::new(data))
        })
        .collect();
    let cwd = proc_macro_cwd();
    let mut graph = CrateGraphBuilder::default();
    let mut crate_ids = HashMap::new();
    let mut used_root_files = HashSet::new();
    for (id, krate) in environment.crate_graph.crates() {
        let root_file = if used_root_files.insert(krate.root_file) {
            file_ids[&krate.root_file]
        } else {
            // RA may merge crates sharing a root file if only their version,
            // environment variables, or target layout differ. Give each variant
            // its own file IDs, retaining its relative module paths.
            let mut variant_ids = HashMap::new();
            roots.push(register_root(
                &mut change,
                &files_by_root[krate.source_root.0 as usize],
                &mut variant_ids,
            )?);
            variant_ids[&krate.root_file]
        };

        let name = CrateDisplayName::from_canonical_name(&krate.name);
        let origin = match krate.origin {
            EnvironmentOrigin::External => CrateOrigin::Library {
                repo: None,
                name: name.canonical_name().clone(),
            },
            EnvironmentOrigin::Workspace => CrateOrigin::Local {
                repo: None,
                name: Some(name.canonical_name().clone()),
            },
            EnvironmentOrigin::Sysroot => {
                let origin = match LangCrateOrigin::from(krate.name.as_str()) {
                    LangCrateOrigin::Other => LangCrateOrigin::Dependency,
                    origin => origin,
                };
                CrateOrigin::Lang(origin)
            }
        };
        let target_kind = match krate.kind {
            CrateKind::Binary => TargetKind::Bin,
            CrateKind::Library => TargetKind::Lib {
                is_proc_macro: false,
            },
            CrateKind::ProcMacro => TargetKind::Lib {
                is_proc_macro: true,
            },
        };
        let crate_id = graph.add_crate_root(
            root_file,
            edition(krate.edition),
            Some(name),
            krate.version.as_ref().map(ToString::to_string),
            cfg_options(&environment.targets[&krate.target], &krate.cfg),
            None,
            krate.env.clone().into_iter().collect(),
            origin,
            Vec::new(),
            target_kind,
            cwd.clone(),
            workspace_data[&krate.target].clone(),
        );
        _ = crate_ids.insert(id, (crate_id, krate.origin));
    }
    for (id, krate) in environment.crate_graph.crates() {
        add_dependencies(
            &mut graph,
            crate_ids[&id].0,
            &krate.dependencies,
            &crate_ids,
            krate.origin != EnvironmentOrigin::Sysroot,
        )?;
    }

    let user_file = next_file_id(&change)?;
    let mut files = FileSet::default();
    files.insert(user_file, VfsPath::new_virtual_path("/main.rs".into()));
    roots.push(SourceRoot::new_local(files));
    let user_crate = graph.add_crate_root(
        user_file,
        edition(profile.edition),
        None,
        None,
        cfg_options(&environment.targets[&profile.target], &profile.cfg),
        None,
        profile.env.clone().into_iter().collect(),
        CrateOrigin::Local {
            repo: None,
            name: None,
        },
        Vec::new(),
        TargetKind::Bin,
        cwd,
        workspace_data[&profile.target].clone(),
    );
    add_dependencies(
        &mut graph,
        user_crate,
        &profile.dependencies,
        &crate_ids,
        true,
    )?;

    change.set_roots(roots);
    change.set_crate_graph(graph);
    Ok((change, user_file))
}

fn register_root(
    change: &mut ChangeWithProcMacros,
    files: &[(EnvironmentFileId, &SourceFile)],
    ids: &mut HashMap<EnvironmentFileId, FileId>,
) -> Result<SourceRoot, EnvironmentLoadError> {
    let mut file_set = FileSet::default();
    for &(id, file) in files {
        let file_id = next_file_id(change)?;
        file_set.insert(file_id, VfsPath::new_virtual_path(file.path.to_string()));
        change.change_file(file_id, Some(file.content.to_string()));
        _ = ids.insert(id, file_id);
    }
    Ok(SourceRoot::new_library(file_set))
}

const fn next_file_id(change: &ChangeWithProcMacros) -> Result<FileId, EnvironmentLoadError> {
    // In the submodule VFS, FileId::from_raw accepts only the low 31 bits.
    const MAX_FILE_ID: usize = 0x7fff_ffff;
    let index = change.source_change.files_changed.len();
    if index > MAX_FILE_ID {
        return Err(EnvironmentLoadError::TooManyFiles);
    }
    Ok(FileId::from_raw(index as u32))
}

fn add_dependencies(
    graph: &mut CrateGraphBuilder,
    from: CrateBuilderId,
    dependencies: &[Dependency],
    ids: &HashMap<CrateId, (CrateBuilderId, EnvironmentOrigin)>,
    inject_sysroot: bool,
) -> Result<(), EnvironmentLoadError> {
    for dep in dependencies {
        let (to, origin) = ids[&dep.crate_id];
        let name = CrateName::normalize_dashes(&dep.name);
        // rust-analyzer's sysroot bit controls implicit extern-prelude
        // filtering (e.g. `#![no_std]`), not the origin of explicit edges
        // between the standard libraries.
        let is_sysroot = inject_sysroot && origin == EnvironmentOrigin::Sysroot;
        graph
            .add_dep(
                from,
                DependencyBuilder::with_prelude(name, to, dep.prelude, is_sysroot),
            )
            .map_err(|error| EnvironmentLoadError::DependencyCycle(error.to_string()))?;
    }
    Ok(())
}

const fn edition(edition: EnvironmentEdition) -> Edition {
    match edition {
        EnvironmentEdition::E2015 => Edition::Edition2015,
        EnvironmentEdition::E2018 => Edition::Edition2018,
        EnvironmentEdition::E2021 => Edition::Edition2021,
        EnvironmentEdition::E2024 => Edition::Edition2024,
    }
}

fn cfg_options<'a>(target: &'a Target, extra: impl IntoIterator<Item = &'a Cfg>) -> CfgOptions {
    let mut options = CfgOptions::default();
    for cfg in target.cfg.iter().chain(extra) {
        match cfg {
            Cfg::Flag(flag) => options.insert_atom(Symbol::intern(flag)),
            Cfg::KeyValue { key, value } => {
                options.insert_key_value(Symbol::intern(key), Symbol::intern(value));
            }
        }
    }
    options.insert_key_value(
        Symbol::intern("target_pointer_width"),
        Symbol::intern(&target.pointer_width.to_string()),
    );
    options.insert_key_value(
        Symbol::intern("target_endian"),
        Symbol::intern(match target.endian {
            Endian::Little => "little",
            Endian::Big => "big",
        }),
    );
    options
}

fn target_data(target: &Target) -> TargetLoadResult {
    let arch = match target.triple.split('-').next() {
        Some("wasm32") => Arch::Wasm32,
        Some("wasm64") => Arch::Wasm64,
        _ => Arch::Other,
    };
    let data_layout = target
        .data_layout
        .as_deref()
        .ok_or("target data layout not configured")?
        .into();
    Ok(TargetData { data_layout, arch })
}
