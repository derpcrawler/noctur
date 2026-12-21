#!/bin/sh
# Builds "~/Applications/Noctur Dev.app", a development build macOS treats as an app of its own: its own name and id
# beside an installed Noctur, a place in the Dock and the links noctur-dev://.
# It is there and not in target/ because macOS refuses the notifications of an app elsewhere. It also refuses
# those of an unsigned one, and remembers that for the id: after such a build the id has to change.
# Open it with: open -a "Noctur Dev" [--args --profile <link or file>]
set -eu
cd "$(dirname "$0")/.."
# The toolchain is not in the shell's startup files.
# Cargo from PATH, else rustup's own setup in CARGO_HOME (by default ~/.cargo).
if ! command -v cargo >/dev/null; then
  . "${CARGO_HOME:-$HOME/.cargo}/env"
fi
# Noctur 1.5's checkout, the folder noctur-desktop, sits beside this one; a git worktree elsewhere finds it
# through the shared .git.
projects="$(cd "$(git rev-parse --git-common-dir)/../.." && pwd)"
NOCTUR_DESKTOP_EXTRA="$projects/noctur-desktop/extra" cargo build --release -p noctur-app --features frame-log
app="$HOME/Applications/Noctur Dev.app"
mkdir -p "$HOME/Applications"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/noctur "$app/Contents/MacOS/noctur-dev"
cp "$projects/noctur-desktop/build/icon.icns" "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>app.noctur.development</string>
  <key>CFBundleName</key><string>Noctur Dev</string>
  <key>CFBundleDisplayName</key><string>Noctur Dev</string>
  <key>CFBundleExecutable</key><string>noctur-dev</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleURLTypes</key>
  <array><dict>
    <key>CFBundleURLName</key><string>Noctur Dev</string>
    <key>CFBundleURLSchemes</key><array><string>noctur-dev</string></array>
  </dict></array>
  <key>CFBundleShortVersionString</key><string>1.6.0</string>
  <key>CFBundleVersion</key><string>1.6.0</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
# The self-signed certificate of the 1.5 builds, which names nobody. Never an Apple certificate: those carry
# a personal name.
identity="-"
if security find-identity -p codesigning | grep -q '"Noctur Local"'; then identity="Noctur Local"; fi
codesign --force --timestamp=none --sign "$identity" "$app"
echo "$app"
