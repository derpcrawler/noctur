# Sourced by the package scripts from the repo root. Rust keeps the paths of the source files in the program
# for its error messages; these flags write them as /noctur, /cargo and /home instead of folders of the
# computer that built it. The last matching prefix applies, so the wider one comes first.
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
CARGO_ENCODED_RUSTFLAGS="$(printf '%s\037%s\037%s' \
  "--remap-path-prefix=$HOME=/home" \
  "--remap-path-prefix=$cargo_home=/cargo" \
  "--remap-path-prefix=$(pwd)=/noctur")"
export CARGO_ENCODED_RUSTFLAGS
