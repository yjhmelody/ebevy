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

# Dependency boundary guard (cargo tree):
# - shared crates and the plain hosts must stay Bevy-free;
# - ebevy_integration may pull bevy_app, bevy_ecs, bevy_input and their small
#   math/platform/utility dependencies, but must not pull bevy_ui/bevy_render/
#   wgpu/bevy_winit/naga, nor the desktop-only Bevy stacks (text, sprite,
#   asset, window, ...). A windowed cursor feed is the host's job (0005).
deps:
    @echo "checking shared crates and plain hosts are Bevy-free..."
    @for crate in ebevy_core ebevy_render ebevy_widgets ebevy_shared_view ebevy_dashboard ebevy_mcu_sim ebevy_interactive; do \
        if cargo tree -p "$crate" -e normal --prefix none | grep -Eq '^bevy_[a-z_]+ v'; then \
            echo "error: $crate depends on a Bevy crate"; \
            cargo tree -p "$crate" -e normal --prefix none | grep -E '^bevy_'; \
            exit 1; \
        fi; \
    done
    @echo "checking ebevy_integration has no render/window/UI-stack dependency..."
    @if cargo tree -p ebevy_integration -e normal --prefix none | grep -Eq '^(bevy_ui|bevy_ui_render|bevy_render|bevy_render_macros|bevy_core_pipeline|bevy_sprite|bevy_sprite_render|bevy_text|bevy_asset|bevy_window|bevy_camera|bevy_image|bevy_pbr|bevy_mesh|bevy_shader|bevy_winit|wgpu|wgpu-core|wgpu-hal|naga) v'; then \
        echo "error: forbidden render/window/UI dependency in the Bevy adapter"; \
        cargo tree -p ebevy_integration -e normal --prefix none | grep -E '^(bevy_ui|bevy_ui_render|bevy_render|bevy_winit|wgpu|naga|bevy_text|bevy_sprite|bevy_asset|bevy_window|bevy_core_pipeline) '; \
        exit 1; \
    fi
    @echo "dependency boundaries ok"

# Check the no_std/alloc path for the shared crates and the shared view on a
# bare-metal target. The Bevy layer is host-only and not checked here.
# Requires: rustup target add riscv32imac-unknown-none-elf
no-std:
    cargo check -p ebevy_core --no-default-features --target riscv32imac-unknown-none-elf
    cargo check -p ebevy_core --target riscv32imac-unknown-none-elf
    cargo check -p ebevy_render --target riscv32imac-unknown-none-elf
    cargo check -p ebevy_widgets --target riscv32imac-unknown-none-elf
    cargo check -p ebevy_shared_view --target riscv32imac-unknown-none-elf

check: fmt-check clippy test no-std deps

# Build the 320x240 desktop headless snapshot and write target/ebevy/dashboard/*.ppm
demo:
    cargo run -p ebevy_dashboard

# Build the 240x240 RGB565 MCU simulator snapshots (PPM + raw RGB565).
mcu-demo:
    cargo run -p ebevy_mcu_sim

# Build the 320x240 headless interactive settings demo: scripted pointer/key
# events, PPM snapshots and printed damage/flush/layout stats.
interactive-demo:
    cargo run -p ebevy_interactive
