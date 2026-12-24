#!/bin/sh
# Builds the macOS package: dist/macos/Noctur_<version>_arm64.pkg, the packaged app (cargo feature `release`)
# as /Applications/Noctur.app, with 1.5's bundle id, the core and geo files of Noctur 1.5's extra/ folder,
# and packaging/macos/scripts. It installs nothing; installing it changes the Mac's Noctur and network.
#
# Signed as 1.5's: ad hoc, then with the self-signed "Noctur Local" from the login keychain when it is
# there, which keeps the code requirement the same from build to build. Never an Apple certificate: those
# carry a personal name.
set -eu
cd "$(dirname "$0")/.."
# Cargo from PATH, else rustup's own setup in CARGO_HOME (by default ~/.cargo).
if ! command -v cargo >/dev/null; then
  . "${CARGO_HOME:-$HOME/.cargo}/env"
fi
# The list of Rust libraries in ATTRIBUTIONS.md follows Cargo.lock; a change shows as an uncommitted file.
sh scripts/attributions.sh
. scripts/build-paths.sh
projects="$(cd "$(git rev-parse --git-common-dir)/../.." && pwd)"
extra="$projects/noctur-desktop/extra"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
# The bundle's and the package's versions take numbers only: a beta's ("1.6.0-beta.1") carry 1.6.0, and
# the build number tells builds apart. The beta's name is in the file's name and the app's own version.
numbers=${version%%-*}
# The build number counts the commits; About shows it with the commit.
build=$(git rev-list --count HEAD)
commit=$(git rev-parse --short HEAD)
if [ -n "$(git status --porcelain)" ]; then commit="$commit+"; fi

core="$extra/sidecar/mihomo"
case "$(file -b "$core")" in
  *"Mach-O 64-bit executable arm64"*) ;;
  *) echo "$core is not the macOS arm64 core; run noctur-desktop's prepare.mjs --arm64 --mac" >&2; exit 1 ;;
esac

NOCTUR_BUILD="$build, $commit" cargo build --release -p noctur-app \
  --features "release${NOCTUR_TEST_FEATURES:+,$NOCTUR_TEST_FEATURES}"

out=dist/macos
rm -rf "$out"
root="$out/root"
app="$root/Noctur.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/sidecar" "$app/Contents/Resources/files"
cp target/release/noctur "$app/Contents/MacOS/Noctur"
cp "$core" "$app/Contents/Resources/sidecar/mihomo"
for name in country.mmdb geoip.metadb geoip.dat geosite.dat ASN.mmdb; do
  cp "$extra/files/$name" "$app/Contents/Resources/files/$name"
done
cp "$projects/noctur-desktop/build/icon.icns" "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>app.noctur.desktop</string>
  <key>CFBundleName</key><string>Noctur</string>
  <key>CFBundleDisplayName</key><string>Noctur</string>
  <key>CFBundleExecutable</key><string>Noctur</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$numbers</string>
  <key>CFBundleVersion</key><string>$numbers.$build</string>
  <key>CFBundleURLTypes</key>
  <array><dict>
    <key>CFBundleURLName</key><string>Noctur URI Scheme</string>
    <key>CFBundleURLSchemes</key><array><string>noctur</string><string>clash</string><string>mihomo</string></array>
  </dict></array>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>Copyright © 2026 Noctur. Based on Koala Clash by coolcoala, which builds on Sparkle by xishang0128 and Mihomo Party by pompurin404. GPL-3.0.</string>
</dict>
</plist>
PLIST

# No quarantine from a downloaded core goes into the app. What attributes stay (macOS's provenance) go into
# the package as ._ entries, which the installer puts back as attributes, as with 1.5's packages.
xattr -cr "$app"

identity="-"
if security find-identity -p codesigning | grep -q '"Noctur Local"'; then identity="Noctur Local"; fi
codesign --force --timestamp=none --sign "$identity" "$app/Contents/Resources/sidecar/mihomo"
codesign --force --timestamp=none --sign "$identity" --identifier app.noctur.desktop "$app"
codesign --verify --deep --strict "$app"

# The component: always /Applications/Noctur.app, replacing what is there as a whole at any version, and
# only an app with this id.
pkgbuild --analyze --root "$root" "$out/component.plist" >/dev/null
for key in BundleIsRelocatable BundleIsVersionChecked; do
  plutil -replace "0.$key" -bool NO "$out/component.plist"
done
plutil -replace 0.BundleHasStrictIdentifier -bool YES "$out/component.plist"
plutil -replace 0.BundleOverwriteAction -string upgrade "$out/component.plist"
pkgbuild --root "$root" --component-plist "$out/component.plist" --identifier app.noctur.desktop \
  --version "$numbers" --install-location /Applications --scripts packaging/macos/scripts \
  "$out/app.noctur.desktop.pkg" >/dev/null
cat > "$out/distribution.xml" <<XML
<?xml version="1.0" encoding="utf-8" standalone="yes"?>
<installer-gui-script minSpecVersion="2">
    <title>Noctur</title>
    <options customize="never" require-scripts="false" hostArchitectures="arm64"/>
    <volume-check>
        <allowed-os-versions>
            <os-version min="13.0"/>
        </allowed-os-versions>
    </volume-check>
    <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
    <choices-outline>
        <line choice="default">
            <line choice="app.noctur.desktop"/>
        </line>
    </choices-outline>
    <choice id="default" title="Noctur" versStr="$version"/>
    <choice id="app.noctur.desktop" title="Noctur" visible="false">
        <pkg-ref id="app.noctur.desktop"/>
    </choice>
    <pkg-ref id="app.noctur.desktop" version="$numbers" onConclusion="none">app.noctur.desktop.pkg</pkg-ref>
    <product id="app.noctur.desktop" version="$numbers"/>
</installer-gui-script>
XML
package="$out/Noctur_${version}_arm64.pkg"
productbuild --distribution "$out/distribution.xml" --package-path "$out" "$out/product.pkg" >/dev/null
# productbuild notes the name of the account that built the package beside each part. Packed again without owners
# and times; the installer takes the owners of the app's files from the Bom, where they are root's.
mkdir "$out/parts"
xar -x -f "$out/product.pkg" -C "$out/parts"
(cd "$out/parts" && xar --distribution --compression none -c -f ../package.pkg -- *)
mv "$out/package.pkg" "$package"
if xar --dump-toc=- -f "$package" | grep -qE '<(user|group|uid|gid)>'; then
  echo "$package names the account that built it" >&2
  exit 1
fi
rm -rf "$root" "$out/parts" "$out/product.pkg" "$out/app.noctur.desktop.pkg"
echo "$package (build $build, $commit, signed by $identity)"
shasum -a 256 "$package"
