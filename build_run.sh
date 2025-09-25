#!/bin/bash

# Define the projects
PROJECTS=("hello-wasm" "runner")

# Define the WASM file
WASM_FILE="my.wasm"

# Define the runner binary
RUNNER_BIN="runnerx"

HOST_TUPLE=$(rustc --print host-tuple)

# Build the hello-wasm project
cargo build --target wasm32v1-none --manifest-path "${PROJECTS[0]}/Cargo.toml"
#cargo build --target wasm32v1-none --release --manifest-path "${PROJECTS[0]}/Cargo.toml"
cp "${PROJECTS[0]}/target/wasm32v1-none/debug/hello_wasm.wasm" "$WASM_FILE"
#cp "${PROJECTS[0]}/target/wasm32v1-none/release/hello_wasm.wasm" "$WASM_FILE"

# Build the wasm-runner project
cargo build --manifest-path "${PROJECTS[1]}/Cargo.toml"
#cargo build --release --manifest-path "${PROJECTS[1]}/Cargo.toml"
cp "${PROJECTS[1]}/target/debug/runner" "$RUNNER_BIN"

# Run the wasm-runner with the generated wasm file
echo "Running $RUNNER_BIN with $WASM_FILE..."
./"$RUNNER_BIN" "$WASM_FILE"

