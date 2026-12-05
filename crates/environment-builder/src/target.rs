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

use std::collections::BTreeSet;
use std::io::Write;
use std::process::Stdio;

use rustable_environment::cfg::Cfg;
use rustable_environment::target::{Endian, Target};
use serde::Deserialize;

use crate::toolchain::{invalid, run};
use crate::{BuildError, Toolchain};

pub(crate) fn query(toolchain: &Toolchain, triple: &str) -> Result<Target, BuildError> {
    let cfg = run(toolchain
        .rustc_command()
        .args(["--print", "cfg", "--target", triple]))?;
    let mut target = parse_target(triple, &cfg)?;
    target.data_layout = Some(layout_from_ir(toolchain, triple).or_else(|ir_error| {
        layout_from_spec(toolchain, triple).map_err(|spec_error| {
            invalid(
                "target data layout",
                format!("{ir_error}; fallback failed: {spec_error}"),
            )
        })
    })?);
    Ok(target)
}

pub(crate) fn parse_cfg(line: &str) -> Result<Cfg, BuildError> {
    let line = line.trim();
    if let Some((key, value)) = line.split_once('=') {
        let value: String = serde_json::from_str(value.trim())
            .map_err(|error| invalid("rustc cfg", format!("{line:?}: {error}")))?;
        Ok(Cfg::KeyValue {
            key: cfg_name(key.trim())?,
            value,
        })
    } else {
        Ok(Cfg::Flag(cfg_name(line)?))
    }
}

fn cfg_name(name: &str) -> Result<String, BuildError> {
    if name.is_empty() || name.chars().any(|ch| !(ch.is_alphanumeric() || ch == '_')) {
        return Err(invalid("rustc cfg", format!("invalid cfg name: {name:?}")));
    }
    Ok(name.into())
}

fn parse_target(triple: &str, output: &str) -> Result<Target, BuildError> {
    let cfg = output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(parse_cfg)
        .collect::<Result<BTreeSet<_>, _>>()?;
    let property = |name| {
        let mut values = cfg.iter().filter_map(|cfg| match cfg {
            Cfg::KeyValue { key, value } if key == name => Some(value.as_str()),
            _ => None,
        });
        match (values.next(), values.next()) {
            (Some(value), None) => Ok(value),
            _ => Err(invalid(
                "rustc --print cfg",
                format!("expected one {name} value"),
            )),
        }
    };
    let pointer_width = property("target_pointer_width")?
        .parse()
        .map_err(|error: std::num::ParseIntError| invalid("target_pointer_width", error))?;
    let endian = match property("target_endian")? {
        "little" => Endian::Little,
        "big" => Endian::Big,
        other => return Err(invalid("target_endian", other)),
    };
    Ok(Target {
        triple: triple.into(),
        pointer_width,
        endian,
        data_layout: None,
        cfg,
    })
}

fn layout_from_ir(toolchain: &Toolchain, triple: &str) -> Result<String, BuildError> {
    // A stable compiler can emit the actual layout from a tiny library when the
    // target's core component is installed. Nothing is written to the filesystem.
    let mut cmd = toolchain.rustc_command();
    _ = cmd
        .args([
            "--crate-type",
            "lib",
            "--crate-name",
            "rustable_target_probe",
            "--emit",
            "llvm-ir=-",
            "--target",
            triple,
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let probe = "rustc --emit llvm-ir";
    let io_error = |source| BuildError::Run {
        command: probe.into(),
        source,
    };
    let mut child = cmd.spawn().map_err(io_error)?;
    let input = child
        .stdin
        .take()
        .ok_or_else(|| invalid(probe, "stdin was not piped"));
    let write = input.and_then(|mut stdin| stdin.write_all(b"#![no_std]\n").map_err(io_error));
    let output = child.wait_with_output().map_err(io_error)?;
    if !output.status.success() {
        return Err(invalid(probe, String::from_utf8_lossy(&output.stderr)));
    }
    write?;
    let output = String::from_utf8(output.stdout).map_err(|error| invalid(probe, error))?;
    output
        .lines()
        .find_map(|line| {
            line.strip_prefix("target datalayout = \"")?
                .strip_suffix('"')
        })
        .filter(|layout| !layout.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| invalid(probe, "missing target datalayout"))
}

fn layout_from_spec(toolchain: &Toolchain, triple: &str) -> Result<String, BuildError> {
    #[derive(Deserialize)]
    struct Spec {
        #[serde(rename = "data-layout")]
        data_layout: String,
    }

    // This is the same read-only fallback used by rust-analyzer, and works
    // without a target core component. Scope bootstrap to this subprocess.
    let mut cmd = toolchain.rustc_command();
    _ = cmd.args([
        "-Z",
        "unstable-options",
        "--print",
        "target-spec-json",
        "--target",
        triple,
    ]);
    let output = run(&mut cmd).or_else(|_| run(cmd.env("RUSTC_BOOTSTRAP", "1")))?;
    let spec: Spec =
        serde_json::from_str(&output).map_err(|error| invalid("target-spec-json", error))?;
    if spec.data_layout.is_empty() {
        return Err(invalid("target-spec-json", "empty data-layout"));
    }
    Ok(spec.data_layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_actual_target_properties_and_cfg_values() -> Result<(), BuildError> {
        let target = parse_target(
            "sample",
            "target_pointer_width=\"32\"\ntarget_endian=\"big\"\nunix\ntarget_abi=\"\"\n",
        )?;
        assert_eq!(target.pointer_width, 32);
        assert_eq!(target.endian, Endian::Big);
        assert!(target.cfg.contains(&Cfg::Flag("unix".into())));
        assert!(target.cfg.contains(&Cfg::KeyValue {
            key: "target_abi".into(),
            value: "".into()
        }));
        assert!(parse_target("sample", "target_pointer_width=\"32\"").is_err());
        assert!(parse_cfg("target_arch=bad").is_err());
        Ok(())
    }
}
