#!/bin/sh
# Builds the Linux packages on the Mac, x64, into dist/linux: Noctur_<version>_amd64.deb, _x86_64.rpm and
# _x64.pkg.tar.xz (Arch). Each holds the packaged app (cargo feature `release`), mihomo for Linux of the version
# Noctur 1.5's built-in core has and the geo files, in /opt/Noctur as 1.5's. Needs cargo-zigbuild with Zig,
# rpmbuild (Homebrew: rpm) and jq.
set -eu
cd "$(dirname "$0")/.."
# Cargo from PATH, else rustup's own setup in CARGO_HOME (by default ~/.cargo).
if ! command -v cargo >/dev/null; then
  . "${CARGO_HOME:-$HOME/.cargo}/env"
fi
sh scripts/attributions.sh
. scripts/build-paths.sh
# The same for C code that libraries build.
TARGET_CFLAGS="-ffile-prefix-map=$HOME=/home -ffile-prefix-map=$cargo_home=/cargo"
export TARGET_CFLAGS
projects="$(cd "$(git rev-parse --git-common-dir)/../.." && pwd)"
desktop="$projects/noctur-desktop"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
build=$(git rev-list --count HEAD)
commit=$(git rev-parse --short HEAD)
if [ -n "$(git status --porcelain)" ]; then commit="$commit+"; fi
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)
export SOURCE_DATE_EPOCH

out=dist/linux
cache="$out/downloads"
stage="$out/stage"
rm -rf "$stage"
app="$stage/opt/Noctur"
mkdir -p "$cache" "$app/resources/sidecar" "$app/resources/files"

# mihomo of the same version as the Mac's built-in core, checked against the SHA-256 GitHub publishes.
core_version=$("$desktop/extra/sidecar/mihomo" -v | sed -n 's/.* \(v[0-9][0-9.]*\) .*/\1/p' | head -n 1)
asset="mihomo-linux-amd64-v1-$core_version.gz"
digest=$(curl -fsSL "https://api.github.com/repos/MetaCubeX/mihomo/releases/tags/$core_version" |
  jq -r --arg name "$asset" '.assets[] | select(.name == $name) | .digest' | sed 's/^sha256://')
[ -n "$digest" ] && [ "$digest" != null ] || { echo "no SHA-256 for $asset" >&2; exit 1; }
if [ "$(shasum -a 256 "$cache/$asset" 2>/dev/null | cut -d' ' -f1)" != "$digest" ]; then
  curl -fsSL -o "$cache/$asset" "https://github.com/MetaCubeX/mihomo/releases/download/$core_version/$asset"
  actual=$(shasum -a 256 "$cache/$asset" | cut -d' ' -f1)
  if [ "$actual" != "$digest" ]; then echo "$asset: SHA-256 $actual, expected $digest" >&2; exit 1; fi
fi
gunzip -c "$cache/$asset" > "$app/resources/sidecar/mihomo"
chmod 755 "$app/resources/sidecar/mihomo"
for name in country.mmdb geoip.metadb geoip.dat geosite.dat ASN.mmdb; do
  cp "$desktop/extra/files/$name" "$app/resources/files/$name"
  chmod 644 "$app/resources/files/$name"
done

# glibc 2.31 is that of Debian 11 and Ubuntu 20.04.
NOCTUR_BUILD="$build, $commit" cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.31 -p noctur-app \
  --bin noctur --features release
install -m 755 target/x86_64-unknown-linux-gnu/release/noctur "$app/noctur"

mkdir -p "$stage/usr/share/applications" "$stage/usr/share/doc/noctur"
install -m 644 packaging/linux/noctur.desktop "$stage/usr/share/applications/noctur.desktop"
mkdir -p "$stage/usr/share/polkit-1/rules.d"
install -m 644 packaging/linux/noctur.rules "$stage/usr/share/polkit-1/rules.d/noctur.rules"
install -m 644 LICENSE "$stage/usr/share/doc/noctur/copyright"
install -m 644 ATTRIBUTIONS.md "$stage/usr/share/doc/noctur/ATTRIBUTIONS.md"
for size in 16 24 32 48 64 128 256 512; do
  folder="$stage/usr/share/icons/hicolor/${size}x$size/apps"
  mkdir -p "$folder"
  sips -s format png -z $size $size "$desktop/build/icon.png" --out "$folder/noctur.png" >/dev/null
  chmod 644 "$folder/noctur.png"
done

rm -f "$out"/Noctur_"$version"_*
python3 scripts/linux-packages.py "$stage" "$out" "$version"
echo "build $build, $commit, mihomo $core_version"
