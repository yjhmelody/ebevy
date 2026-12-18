# Local development entry point for ebevy. Run `just` to list commands.

set shell := ["bash", "-euo", "pipefail", "-c"]

# Prefer an explicit CARGO_HOME, then a repository-local cache, then the user's.
export CARGO_HOME := if env("CARGO_HOME", "") != "" { env("CARGO_HOME", "") } else if path_exists(justfile_directory() / ".cache/cargo-home") == "true" { justfile_directory() / ".cache/cargo-home" } else { home_directory() / ".cargo" }

default:
    @just --list --unsorted

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

clippy:
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo test --workspace

# Check the no_std/alloc path for the shared crates on a bare-metal target.
# Requires: rustup target add riscv32imac-unknown-none-elf
no-std:
    cargo check -p embedded_ui_core --no-default-features --target riscv32imac-unknown-none-elf
    cargo check -p embedded_ui_core --target riscv32imac-unknown-none-elf
    cargo check -p embedded_ui_render --target riscv32imac-unknown-none-elf
    cargo check -p embedded_ui_widgets --target riscv32imac-unknown-none-elf

check: fmt-check clippy test no-std

# Build the 320x240 dashboard and write target/ebevy/dashboard/*.ppm
demo:
    cargo run -p dashboard
