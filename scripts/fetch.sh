#!/bin/sh
# Downloads what Noctur needs besides its own code into extra/, which Git ignores: the mihomo core and the geo data.
#   sh scripts/fetch.sh                      for this computer, enough for `cargo run`
#   sh scripts/fetch.sh macos|windows|linux  for a package; the package scripts call it themselves
# What is there is kept; delete extra/files for newer geo data. Every file is checked against a SHA-256: the core's are
# written here with its version, the geo data's are published beside it.
set -eu
cd "$(dirname "$0")/.."

core_version=v1.19.36
macos_sha256=49ef7ee8877093f645c1c3b233af7846411591fca2c02c95e9626ae558536acb
windows_sha256=a8d1ed596cf647bcc6075a4b277c75b5a11335e4c8d894efc3d663c412f99da1
linux_sha256=5777e4707c64d3b49767509e052783345353d676df04652c50ac4795526f2f0d

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

# $1 the address, $2 the file, $3 the SHA-256.
fetch() {
  if [ -f "$2" ] && [ "$(sha256 "$2")" = "$3" ]; then return; fi
  curl -fsSL --retry 3 -o "$2.part" "$1"
  actual=$(sha256 "$2.part")
  if [ "$actual" != "$3" ]; then echo "$1: SHA-256 $actual, expected $3" >&2; exit 1; fi
  mv "$2.part" "$2"
}

system=${1:-}
if [ -z "$system" ]; then
  case "$(uname -s) $(uname -m)" in
    "Darwin arm64") system=macos ;;
    "Linux x86_64") system=linux ;;
    *) echo "There is no build for $(uname -s) $(uname -m)." >&2; exit 1 ;;
  esac
fi

mkdir -p extra/downloads extra/files "extra/$system"
releases=https://github.com/MetaCubeX/mihomo/releases/download/$core_version
case "$system" in
  macos) asset=mihomo-darwin-arm64-$core_version.gz digest=$macos_sha256 ;;
  linux) asset=mihomo-linux-amd64-v1-$core_version.gz digest=$linux_sha256 ;;
  windows) asset=mihomo-windows-amd64-v1-$core_version.zip digest=$windows_sha256 ;;
  *) echo "macos, windows or linux" >&2; exit 1 ;;
esac
fetch "$releases/$asset" "extra/downloads/$asset" "$digest"
if [ "$system" = windows ]; then
  unzip -p "extra/downloads/$asset" mihomo-windows-amd64-v1.exe > extra/windows/mihomo.exe
else
  gunzip -c "extra/downloads/$asset" > "extra/$system/mihomo"
  chmod 755 "extra/$system/mihomo"
fi

geo=https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest
# The name in the package, and the published one.
for pair in country.mmdb=country-lite.mmdb geoip.metadb=geoip.metadb geoip.dat=geoip.dat geosite.dat=geosite.dat \
  ASN.mmdb=GeoLite2-ASN.mmdb; do
  file="extra/files/${pair%%=*}"
  if [ ! -f "$file" ]; then
    fetch "$geo/${pair#*=}" "$file" "$(curl -fsSL --retry 3 "$geo/${pair#*=}.sha256sum" | cut -d' ' -f1)"
  fi
done

if [ -z "${1:-}" ]; then
  # Where a development build looks for the core.
  mkdir -p extra/sidecar
  cp "extra/$system/mihomo" extra/sidecar/mihomo.new
  mv extra/sidecar/mihomo.new extra/sidecar/mihomo
fi
echo "mihomo $core_version for $system and the geo data are in extra/"
