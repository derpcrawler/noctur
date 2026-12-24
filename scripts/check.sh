#!/bin/sh
# Everything a commit has to pass: format, lints (also with the frame log), tests, and the Windows and Linux code
# compiling.
set -eu
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
# The development app's frame log is built only with its feature.
cargo clippy -p noctur-app --all-targets --features frame-log -- -D warnings
cargo clippy -p noctur-app --all-targets --features release -- -D warnings
cargo test --workspace
# The changed iced_wgpu is not a member of the workspace.
cargo test -p iced_wgpu --lib
for target in x86_64-pc-windows-msvc x86_64-unknown-linux-gnu; do
  scripts/check-target.sh "$target"
  scripts/check-target.sh "$target" --features noctur-app/release
done
