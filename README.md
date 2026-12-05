# Rustable

Rustable is a portable/embeddable Rust toolchain powered by WebAssembly.

## Standard library environments

Use `rustable-environment-builder` on a native host with an installed Rust
toolchain and its standard library source component (`rust-src` for rustup).

```rust
use rustable_analyzer::analyzer::Analyzer;
use rustable_environment_builder::{
    BuildOptions, DEFAULT_PROFILE, Toolchain, ToolchainOptions, build_environment,
};

let toolchain = Toolchain::detect(&ToolchainOptions::default())?;
let environment = build_environment(&toolchain, &BuildOptions {
    target: Some("x86_64-unknown-linux-gnu".into()),
    ..BuildOptions::default()
})?;
let mut analyzer = Analyzer::from_environment(&environment, DEFAULT_PROFILE)?;
analyzer.set_source("fn main() { let v = vec![1, 2, 3]; v. }".into());
```

`ToolchainOptions` can override `rustc`, Cargo, the sysroot, and the source
directory. The builder uses locked Cargo Metadata for the selected target
and returns an error if Cargo cannot resolve the graph. `BuildOptions::offline`
disables network access. Use `BuildOptions::build_script_messages` to import
cfg, environment variables, and generated text files from a matching sysroot
build's `--message-format=json` output. Building an environment does not run
build scripts or compile the standard library.

## Tests

Run the native tests with `cargo nextest run --workspace`. For the analyzer's
WASM tests, install `wasm-bindgen-test-runner` from the `wasm-bindgen-cli`
version matching `Cargo.lock` and run it with Bun as its Node-compatible runtime:

```sh
bun_node_dir="$(mktemp -d)"
ln -s "$(command -v bun)" "$bun_node_dir/node"
PATH="$bun_node_dir:$PATH" NODE_ARGS="--require,$PWD/crates/analyzer/tests/bun-compat.cjs" \
    CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_STRIP=debuginfo WASM_BINDGEN_NO_DEBUG=1 \
    cargo nextest run --target wasm32-unknown-unknown -p rustable-analyzer \
    --test completion --test-threads 1
```

Stripping debug information and running one test at a time limits the
WASM test runner's peak memory usage.

To verify real standard library completion on both hosts, use the same fixture
for the native test and the WASM test. The JSON fixture is a test transport.

```sh
export RUSTABLE_SYSROOT_FIXTURE="$(mktemp)"
RUSTABLE_SYSROOT_TARGET=x86_64-unknown-linux-gnu cargo nextest run \
    -p rustable-environment-builder --test stdlib --run-ignored ignored-only --no-capture
PATH="$bun_node_dir:$PATH" NODE_ARGS="--require,$PWD/crates/analyzer/tests/bun-compat.cjs" \
    CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_STRIP=debuginfo WASM_BINDGEN_NO_DEBUG=1 \
    cargo nextest run --target wasm32-unknown-unknown -p rustable-environment-builder \
    --test stdlib --no-capture
```

## License

This project licensed under the Mozilla Public License 2.0 (MPL-2.0). \
See [LICENSE](LICENSE) for details.
