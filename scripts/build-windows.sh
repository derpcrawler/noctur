#!/bin/sh
# Builds the Windows program on the Mac: target/x86_64-pc-windows-msvc/release/noctur.exe, and the launcher and
# update helper noctur-run.exe beside it.
# cargo-xwin downloads Microsoft's C runtime and Windows SDK once, under Microsoft's licence, into
# the folder XWIN_CACHE_DIR names below, with its links for clang-cl and lld-link. llvm-ar comes from Rust's
# llvm-tools component.
set -eu
cd "$(dirname "$0")/.."
# Cargo from PATH, else rustup's own setup in CARGO_HOME (by default ~/.cargo). cargo-xwin keeps its
# download in XWIN_CACHE_DIR when that is set, else in its own cache folder.
if ! command -v cargo >/dev/null; then
  . "${CARGO_HOME:-$HOME/.cargo}/env"
fi
export XWIN_ARCH=x86_64
PATH="$(rustc --print sysroot)/lib/rustlib/aarch64-apple-darwin/bin:$PATH"
export PATH
cargo xwin build --release --target x86_64-pc-windows-msvc -p noctur-app -p noctur-run "$@"
