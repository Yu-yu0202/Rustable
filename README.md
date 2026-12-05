# Rustable

Rustable is a portable/embeddable Rust toolchain powered by WebAssembly.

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

## License

This project licensed under the Mozilla Public License 2.0 (MPL-2.0). \
See [LICENSE](LICENSE) for details.
