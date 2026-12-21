#!/bin/sh
# Everything a commit has to pass: format, lints (also with the frame log), tests, and the Windows code compiling.
set -eu
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
# The development app's frame log is built only with its feature.
cargo clippy -p noctur-app --all-targets --features frame-log -- -D warnings
cargo clippy -p noctur-app --all-targets --features release -- -D warnings
cargo test --workspace
scripts/check-windows.sh
scripts/check-windows.sh --features noctur-app/release
