# Cargo output in this checkout, including when a parent shell has a shared target.
export CARGO_TARGET_DIR := justfile_directory() / "target"

default:
    @just --list

setup:
    rustc --version
    cargo --version
    cargo clippy --version
    rustfmt --version
    python3 --version
    cargo metadata --format-version 1 --locked --no-deps > /dev/null

run:
    cargo run --release --locked

check-local:
    cargo check --workspace --release --locked --all-targets

test-local:
    cargo test --workspace --release --locked

headroom-local:
    cargo test --release --locked --no-default-features audio::headroom -- --nocapture

test-player:
    cargo test --release --locked --no-default-features

# Each package alone, so that none of them leans on what another one switches on.
test-packages:
    cargo test --release --locked -p skarnfall-core
    cargo test --release --locked -p skarnfall-sim
    cargo test --release --locked -p skarnfall
    cargo build --release --locked -p skarnfall-core
    python3 tools/check_packages.py

properties-local:
    cargo test --workspace --release --locked properties::

coverage-local:
    python3 tools/line_coverage.py

clippy-local:
    cargo clippy --workspace --release --locked --all-targets -- -D warnings

alias check := check-local
alias test := test-local
alias clippy := clippy-local

reference_python := "uv run --python '>=3.10' --with-requirements tools/reference/requirements.txt python"

reference:
    {{reference_python}} tools/build_reference.py

check-reference:
    {{reference_python}} tools/build_reference.py --check

test-reference:
    {{reference_python}} tools/test_reference.py

validate:
    python3 tools/check_docs.py
    python3 tools/test_replay.py
    python3 tools/test_mac_frames.py
    python3 tools/check_assets.py
    python3 tools/test_release.py
    python3 tools/test_line_coverage.py
    python3 tools/test_check_packages.py
    rustfmt --edition 2024 --check crates/core/src/bugs/encounters.rs crates/core/src/combat/aiming.rs crates/core/src/combat/encounters.rs crates/core/src/combat/snapshot.rs crates/core/src/cues.rs crates/core/src/garrison.rs crates/core/src/properties.rs crates/core/src/regression.rs crates/core/src/regression/trace.rs crates/core/src/replay.rs crates/core/src/replay/tests.rs crates/core/src/snapshot.rs crates/sim/src/main.rs src/audio/headroom.rs src/ui/accessibility.rs src/ui/settings.rs src/bugs/encounters.rs src/combat/tests.rs src/fx/tests.rs src/guide.rs src/properties.rs src/game/harness.rs src/game/regression.rs src/game/regression/attached.rs src/game/regression/transitions.rs src/save/storage.rs src/garrison.rs src/motion.rs src/motion/tests.rs src/dev/settings.rs src/dev/replay.rs

check-player:
    cargo clippy --release --locked --no-default-features --all-targets -- -D warnings

verify: validate clippy-local check-player test-local test-packages

mac-frames:
    python3 tools/mac_frames.py

balance $repeats="1":
    ./tools/balance.sh "$repeats"

mix_python := "uv run --python 3.12 --with numpy==2.5.5 python"

test-mix:
    {{mix_python}} tools/test_mix_audio.py

review-mix $log $start="0" $seconds="30": test-mix
    mkdir -p "$CARGO_TARGET_DIR/audio-review"
    {{mix_python}} tools/mix_audio.py "$log" assets/audio "$CARGO_TARGET_DIR/audio-review/comparison.wav" "$start" "$seconds" --compare

replay-local:
    cargo build --release --locked -p skarnfall-sim
    cargo build --release --locked --features developer
    python3 tools/replay.py --bin "$CARGO_TARGET_DIR/release/skarnfall" --sim "$CARGO_TARGET_DIR/release/skarnfall-sim"

trace-local:
    mkdir -p "$CARGO_TARGET_DIR"
    SKARN_PRINT_TRACE=1 cargo test --release --locked -p skarnfall-core scripted_wave_agrees_at_every_tick -- --nocapture > "$CARGO_TARGET_DIR/trace-test.log"
    grep '^tick ' "$CARGO_TARGET_DIR/trace-test.log" > "$CARGO_TARGET_DIR/encounter.txt"
    test "$(grep -c '^tick ' "$CARGO_TARGET_DIR/encounter.txt")" -eq 360

package:
    ./tools/package.sh

check-accessibility: verify-package
    swift -module-cache-path "$CARGO_TARGET_DIR/voiceover-modules" tools/check_accessibility.swift

verify-package:
    python3 tools/release.py verify

audit:
    cargo audit --file Cargo.lock

snapshot:
    python3 tools/release.py snapshot

archive-local:
    python3 tools/release.py archive

check-notices:
    python3 tools/release.py notices

release-check: verify test-player audit package check-notices archive-local
    python3 tools/release.py source
