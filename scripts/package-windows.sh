#!/bin/sh
# Builds the Windows installer on the Mac: dist/windows/Noctur_<version>_x64-setup.exe, the packaged app (cargo
# feature `release`) with its icon and version in the file's properties, the launcher and update helper
# noctur-run.exe, mihomo for Windows of the version Noctur 1.5's built-in core has, the geo files and
# enableLoopback.exe, as 1.5 ships them, and Microsoft's shader compiler DXC. Needs makensis (Homebrew) and cargo-xwin. Unsigned, as 1.5's.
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

sh scripts/attributions.sh
. scripts/build-paths.sh
# The same for C code that libraries build with clang-cl. cargo-xwin sets the target's own CFLAGS, so this
# goes in TARGET_CFLAGS, which the cc crate adds to them.
TARGET_CFLAGS="/clang:-ffile-prefix-map=$HOME=/home /clang:-ffile-prefix-map=$cargo_home=/cargo"
export TARGET_CFLAGS
projects="$(cd "$(git rev-parse --git-common-dir)/../.." && pwd)"
desktop="$projects/noctur-desktop"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
# For update tests only: NOCTUR_TEST_VERSION gives the installer and the file's properties a higher version,
# which the update helper reads; the app inside keeps the version of Cargo.toml.
version=${NOCTUR_TEST_VERSION:-$version}
# NOCTUR_TEST_FEATURES=test-update-server makes an app that takes its updates from NOCTUR_UPDATE_API. A package
# built with it is never published.
build=$(git rev-list --count HEAD)
commit=$(git rev-parse --short HEAD)
if [ -n "$(git status --porcelain)" ]; then commit="$commit+"; fi

out=dist/windows
cache="$out/downloads"
stage="$out/stage"
rm -rf "$stage"
mkdir -p "$cache" "$stage/resources/sidecar" "$stage/resources/files"

# A download checked against its SHA-256 before use: $1 the address, $2 the file, $3 the SHA-256.
fetch() {
  if [ ! -f "$2" ] || [ "$(shasum -a 256 "$2" | cut -d' ' -f1)" != "$3" ]; then
    curl -fsSL -o "$2.part" "$1"
    mv "$2.part" "$2"
  fi
  actual=$(shasum -a 256 "$2" | cut -d' ' -f1)
  if [ "$actual" != "$3" ]; then echo "$2: SHA-256 $actual, expected $3" >&2; exit 1; fi
}

# mihomo of the same version as the Mac's built-in core, checked against the SHA-256 GitHub publishes.
core_version=$("$desktop/extra/sidecar/mihomo" -v | sed -n 's/.* \(v[0-9][0-9.]*\) .*/\1/p' | head -n 1)
asset="mihomo-windows-amd64-v1-$core_version.zip"
digest=$(curl -fsSL "https://api.github.com/repos/MetaCubeX/mihomo/releases/tags/$core_version" |
  jq -r --arg name "$asset" '.assets[] | select(.name == $name) | .digest' | sed 's/^sha256://')
[ -n "$digest" ] && [ "$digest" != null ] || { echo "no SHA-256 for $asset" >&2; exit 1; }
fetch "https://github.com/MetaCubeX/mihomo/releases/download/$core_version/$asset" "$cache/$asset" "$digest"
unzip -p "$cache/$asset" 'mihomo-windows-amd64-v1.exe' > "$stage/resources/sidecar/mihomo.exe"
# The tool for Store apps' access to the proxy, pinned as in 1.5.
fetch https://github.com/Kuingsmile/uwp-tool/releases/download/latest/enableLoopback.exe \
  "$cache/enableLoopback.exe" f0c328376bd5ae0ef3b0eb19ac1f343c24a9abfe7bc1008d3b2f6ef3573d04d1
cp "$cache/enableLoopback.exe" "$stage/resources/files/"
# Microsoft's DirectX Shader Compiler, for PCs that draw through Direct3D 12. dxcompiler.dll looks for dxil.dll
# beside the program. The archive's paths have backslashes, which unzip counts as an error.
fetch https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.10.2611/dxc_2026_11_26.zip \
  "$cache/dxc_2026_11_26.zip" c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113
for name in dxcompiler.dll dxil.dll; do
  python3 -c 'import sys, zipfile; sys.stdout.buffer.write(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]))' \
    "$cache/dxc_2026_11_26.zip" "bin\\x64\\$name" > "$stage/$name"
done
for name in country.mmdb geoip.metadb geoip.dat geosite.dat ASN.mmdb; do
  cp "$desktop/extra/files/$name" "$stage/resources/files/$name"
done

# The app, with its icon and version information linked in, and the launcher.
python3 scripts/windows-resources.py "$out/noctur.res" --version "$version" --build "$build" \
  --icon "$desktop/build/icon.ico"
NOCTUR_BUILD="$build, $commit" cargo xwin rustc --release --target x86_64-pc-windows-msvc -p noctur-app \
  --bin noctur --features "release${NOCTUR_TEST_FEATURES:+,$NOCTUR_TEST_FEATURES}" -- -C "link-arg=$(pwd)/$out/noctur.res"
cargo xwin build --release --target x86_64-pc-windows-msvc -p noctur-run
built=target/x86_64-pc-windows-msvc/release
cp "$built/noctur.exe" "$stage/Noctur.exe"
cp "$built/noctur-run.exe" "$stage/noctur-run.exe"

# Every file the installer replaces, its uninstaller included, for noctur.nsi.
{
  echo '!macro EachFile Do'
  (cd "$stage" && find . -type f | sort) | sed 's|^\./||; s|/|\\|g; s|.*|  !insertmacro ${Do} "&"|'
  echo '  !insertmacro ${Do} "${UNINSTALLER}"'
  echo '!macroend'
} > "$out/files.nsh"

installer="$out/Noctur_${version}_x64-setup.exe"
# makensis stops with "bad_alloc" when no locale is set, as in a shell started without one.
LC_ALL=en_US.UTF-8 makensis -V2 -DVERSION="$version" -DNUMBERS="${version%%-*}" -DBUILD="$build" -DSTAGE="$(pwd)/$stage" \
  -DICON="$desktop/build/icon.ico" -DFILES="$(pwd)/$out/files.nsh" \
  -DOUT="$(pwd)/$installer" packaging/windows/noctur.nsi
echo "$installer (build $build, $commit, mihomo $core_version)"
shasum -a 256 "$installer"
