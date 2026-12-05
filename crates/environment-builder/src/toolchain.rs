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

use std::{env, process::Command};

use camino::{Utf8Path, Utf8PathBuf};
use rustable_environment::metadata::{Channel, ToolchainInfo};

use crate::BuildError;

/// Overrides for discovering a Rust toolchain.
#[derive(Clone, Debug, Default)]
pub struct ToolchainOptions {
    /// Rust compiler executable. Defaults to `RUSTC` or `rustc` on `PATH`.
    pub rustc: Option<Utf8PathBuf>,
    /// Cargo executable. Defaults to the sysroot's Cargo, then `CARGO` or `PATH`.
    pub cargo: Option<Utf8PathBuf>,
    /// Sysroot to use instead of the result of `rustc --print sysroot`.
    pub sysroot: Option<Utf8PathBuf>,
    /// Directory containing the standard library sources, such as `rust/library`.
    /// Defaults to `RUST_SRC_PATH` or the source directory in the sysroot.
    pub rust_src: Option<Utf8PathBuf>,
}

/// A discovered native toolchain and its source installation.
#[derive(Clone, Debug)]
pub struct Toolchain {
    /// Rust compiler executable used for probes.
    pub rustc: Utf8PathBuf,
    /// Cargo executable used for sysroot resolution.
    pub cargo: Utf8PathBuf,
    /// The compiler's host target triple.
    pub host: String,
    /// The selected system root.
    pub sysroot: Utf8PathBuf,
    /// The directory containing the standard library sources.
    pub rust_src: Utf8PathBuf,
    /// The Rust version, commit hash, and channel.
    pub info: ToolchainInfo,
}

impl Toolchain {
    /// Discovers the selected compiler, Cargo, and standard library sources.
    ///
    /// This does not require `rustup` or install any components.
    ///
    /// # Errors
    ///
    /// Returns an error if either executable cannot be run, the compiler's output
    /// is invalid, or the standard library sources cannot be found.
    pub fn detect(options: &ToolchainOptions) -> Result<Self, BuildError> {
        let rustc = executable(options.rustc.clone(), "RUSTC", "rustc")?;
        let version = run(Command::new(&rustc).arg("-vV"))?;
        let (info, host) = parse_version(&version)?;
        let sysroot = match &options.sysroot {
            Some(path) => absolute(path)?,
            None => {
                let output = run(Command::new(&rustc).args(["--print", "sysroot"]))?;
                let path = Utf8PathBuf::from(output.trim());
                if !path.is_absolute() {
                    return Err(invalid("rustc --print sysroot", output));
                }
                path
            }
        };

        let rust_src_override = match &options.rust_src {
            Some(path) => Some(path.clone()),
            None => env_path("RUST_SRC_PATH")?,
        };
        let rust_src = match rust_src_override {
            Some(path) => absolute(&path)?,
            None => sysroot.join("lib/rustlib/src/rust/library"),
        };
        // Some distributions expose the rust-src directory one level above `library`.
        let rust_src = if rust_src.join("core/src/lib.rs").is_file() {
            rust_src
        } else if rust_src.join("library/core/src/lib.rs").is_file() {
            rust_src.join("library")
        } else {
            return Err(BuildError::MissingRustSrc(rust_src));
        };

        let bundled_cargo = sysroot
            .join("bin")
            .join(format!("cargo{}", env::consts::EXE_SUFFIX));
        let cargo = executable(
            options
                .cargo
                .clone()
                .or_else(|| bundled_cargo.is_file().then_some(bundled_cargo)),
            "CARGO",
            "cargo",
        )?;
        _ = run(Command::new(&cargo).arg("--version"))?;

        Ok(Self {
            rustc,
            cargo,
            host,
            sysroot,
            rust_src,
            info,
        })
    }

    pub(crate) fn rustc_command(&self) -> Command {
        let mut cmd = Command::new(&self.rustc);
        _ = cmd.arg("--sysroot").arg(&self.sysroot);
        cmd
    }
}

fn env_path(key: &str) -> Result<Option<Utf8PathBuf>, BuildError> {
    env::var_os(key)
        .map(|value| Utf8PathBuf::from_path_buf(value.into()).map_err(BuildError::SourcePath))
        .transpose()
}

fn executable(
    override_path: Option<Utf8PathBuf>,
    env_key: &str,
    default: &str,
) -> Result<Utf8PathBuf, BuildError> {
    let path = match override_path {
        Some(path) => path,
        None => env_path(env_key)?.unwrap_or_else(|| default.into()),
    };
    // Keep bare commands on PATH, but resolve relative file paths before changing
    // Cargo's working directory. Do not canonicalize a rustup proxy symlink.
    if path.as_str().contains(std::path::is_separator) || path.has_root() {
        absolute(&path)
    } else {
        Ok(path)
    }
}

fn absolute(path: &Utf8Path) -> Result<Utf8PathBuf, BuildError> {
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    let cwd = env::current_dir().map_err(|source| BuildError::File {
        path: ".".into(),
        source,
    })?;
    let cwd = Utf8PathBuf::try_from(cwd)
        .map_err(|error| BuildError::SourcePath(error.into_path_buf()))?;
    Ok(cwd.join(path))
}

pub(crate) fn run(cmd: &mut Command) -> Result<String, BuildError> {
    let command = format!("{cmd:?}");
    let output = cmd.output().map_err(|source| BuildError::Run {
        command: command.clone(),
        source,
    })?;
    if output.status.success() {
        String::from_utf8(output.stdout).map_err(|error| invalid("tool stdout", error))
    } else {
        Err(BuildError::CommandFailed {
            command,
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

pub(crate) fn invalid(probe: &'static str, detail: impl ToString) -> BuildError {
    BuildError::ToolOutput {
        probe,
        detail: detail.to_string(),
    }
}

fn parse_version(output: &str) -> Result<(ToolchainInfo, String), BuildError> {
    let field = |prefix| {
        output
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .map(str::trim)
    };
    let version: semver::Version = field("release:")
        .ok_or_else(|| invalid("rustc -vV", "missing release"))?
        .parse()
        .map_err(|error: semver::Error| invalid("rustc -vV", error))?;
    let host = field("host:")
        .filter(|host| !host.is_empty())
        .ok_or_else(|| invalid("rustc -vV", "missing host triple"))?
        .to_owned();
    let commit_hash = field("commit-hash:")
        .filter(|hash| !hash.is_empty() && *hash != "unknown")
        .map(str::to_owned);
    let channel = match version.pre.as_str().split('.').next() {
        Some("") => Channel::Stable,
        Some("beta") => Channel::Beta,
        Some("nightly") => Channel::Nightly,
        _ => Channel::Custom,
    };
    Ok((
        ToolchainInfo {
            version,
            commit_hash,
            channel,
        },
        host,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_host_and_channel() -> Result<(), BuildError> {
        let (info, host) = parse_version(
            "rustc 1.100.0-beta.1\ncommit-hash: abc123\nhost: aarch64-unknown-linux-gnu\nrelease: 1.100.0-beta.1\n",
        )?;
        assert_eq!(info.version.to_string(), "1.100.0-beta.1");
        assert_eq!(info.commit_hash.as_deref(), Some("abc123"));
        assert_eq!(info.channel, Channel::Beta);
        assert_eq!(host, "aarch64-unknown-linux-gnu");
        assert!(parse_version("release: 1.100.0").is_err());
        Ok(())
    }

    #[test]
    fn reports_unavailable_compiler() {
        let error = Toolchain::detect(&ToolchainOptions {
            rustc: Some("./__rustable_missing_rustc__".into()),
            ..ToolchainOptions::default()
        });
        assert!(
            matches!(error, Err(BuildError::Run { source, .. }) if source.kind() == std::io::ErrorKind::NotFound)
        );
    }
}
