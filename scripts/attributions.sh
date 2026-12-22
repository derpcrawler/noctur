#!/bin/sh
# Writes the list of Rust libraries in ATTRIBUTIONS.md: every library the app is built with for macOS,
# Windows and Linux (normal dependencies of noctur-app and noctur-core, not the ones used only to build or test), with
# its version, licence and repository, from Cargo's own data. Run it again when Cargo.lock changes, and
# at packaging. Everything above the marker line in ATTRIBUTIONS.md is kept as written.
set -eu
cd "$(dirname "$0")/.."
# Cargo from PATH, else rustup's own setup in CARGO_HOME (by default ~/.cargo).
if ! command -v cargo >/dev/null; then
  . "${CARGO_HOME:-$HOME/.cargo}/env"
fi
marker='<!-- The list below is made by scripts/attributions.sh. -->'
file=ATTRIBUTIONS.md
grep -qF "$marker" "$file" || { echo "$file has no marker line" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# What the app is built with: cargo tree's normal dependencies, for each target, without the workspace's own
# crates. (cargo metadata's resolve unites the features of every crate in the workspace, tests and examples
# included, and so lists libraries the app is not built with.)
for target in aarch64-apple-darwin x86_64-pc-windows-msvc x86_64-unknown-linux-gnu; do
  cargo tree --locked -q -p noctur-app -e normal --target "$target" --prefix none --format '{p}'
done | sed 's/ (.*//' | awk '$1 !~ /^noctur-/ { sub(/^v/, "", $2); print $1 "\t" $2 }' | sort -u > "$work/used.tsv"
# Each one's licence and repository, as its own Cargo.toml gives them.
cargo metadata --format-version 1 --locked > "$work/metadata.json"
jq -r '.packages[] | [.name, .version, (.license // "see its repository"), (.repository // "")] | @tsv' \
  "$work/metadata.json" | sort -u > "$work/known.tsv"
awk -F '\t' 'NR == FNR { used[$1 "\t" $2] = 1; next } ($1 "\t" $2) in used' "$work/used.tsv" "$work/known.tsv" \
  > "$work/all.tsv"

{
  sed "/$(printf '%s' "$marker" | sed 's/[][\.*^$/]/\\&/g')/q" "$file"
  echo
  echo "| Library | Version | Licence | Repository |"
  echo "|---|---|---|---|"
  sort -f -u "$work/all.tsv" | while IFS="$(printf '\t')" read -r name version licence repository; do
    if [ "$name" = iced_wgpu ]; then licence="$licence (a changed copy in vendor/iced_wgpu)"; fi
    printf '| %s | %s | %s | %s |\n' "$name" "$version" "$licence" "$repository"
  done
} > "$work/out.md"
mv "$work/out.md" "$file"
echo "$file: $(wc -l < "$work/all.tsv" | tr -d ' ') libraries, $(wc -l < "$work/used.tsv" | tr -d ' ') used"
