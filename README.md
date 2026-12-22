<p align="center">
  <img src="./docs/icon.png" alt="Noctur" width="112" />
</p>

<h1 align="center">Noctur</h1>

<p align="center">A modern client for the <a href="https://github.com/MetaCubeX/mihomo">mihomo</a> core with the full feature set, native on macOS, Windows and Linux</p>

<p align="center">
  <a href="https://github.com/derpcrawler/noctur/releases"><img src="https://img.shields.io/github/v/release/derpcrawler/noctur?include_prereleases&label=beta"></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue"></a>
</p>

<p align="center"><img src="./docs/screenshots/home.png" alt="Home: the plan, the connection and its route, IP addresses, traffic and proxy groups" width="800" /></p>

Noctur 1.6 is a beta for macOS, Windows and Linux, rebuilt in Rust as a native app.

## Features

- Beautiful design with light and dark modes, plus plenty of customization
- Home at a glance: connection, traffic and IP addresses
- TUN mode and system proxy
- Subscription usage and expiry (Remnawave and similar panels)
- Proxy groups with latency tests, rules, connections and logs
- TUN, DNS and sniffer settings
- Profile editor with validation
- Profile import from `clash://` links
- mihomo core updates from Settings, independent of app updates
- In-app updates on macOS and Windows
- English, Russian, Chinese

## Download

Get the beta from [Releases](https://github.com/derpcrawler/noctur/releases).

| System | File |
|---|---|
| macOS 13 or later, Apple Silicon | `Noctur_<version>_arm64.pkg` |
| Windows 10 or 11, x64 | `Noctur_<version>_x64-setup.exe` |
| Debian 11, Ubuntu 20.04 or later, x64 | `Noctur_<version>_amd64.deb` |
| Fedora and other RPM systems, x64 | `Noctur_<version>_x86_64.rpm` |
| Arch, x64 | `Noctur_<version>_x64.pkg.tar.xz` |

### First launch

The builds are not signed with an Apple or Microsoft certificate, so macOS and Windows ask for confirmation once:

- **macOS:** open System Settings, Privacy & Security, click Open Anyway next to the message about the installer, and run it again.
- **Windows:** in the "Windows protected your PC" message, click More info, then Run anyway.

On Linux nothing asks. Install the package with `sudo apt install ./<file>`, `sudo dnf install ./<file>` or `sudo pacman -U <file>`.

Install it over Noctur 1.5: your settings, profiles and autostart carry over.

### On Linux

- The core runs as you, not as root. The package gives it the two rights TUN needs; you can take them back in Settings, Core.
- GNOME shows tray icons only with the AppIndicator extension. Without it, closing the window asks whether to quit.
- System-wide shortcuts work in X11 sessions only, as Wayland has none for apps.
- For a new version, Noctur opens the release page. Install the package over the old one, then choose Restart App in the tray menu.

Found a bug? [Open an issue](https://github.com/derpcrawler/noctur/issues).

## Build from source

You need Rust (stable, through [rustup](https://rustup.rs)) and Git. The packages take mihomo, the geo data and the icon from Noctur 1.5, so clone its tag `v1.5.5` beside this one as `noctur-desktop` and run its `pnpm install` once (Node.js 22.12 or later, pnpm 10).

```bash
git clone -b v1.5.5 https://github.com/derpcrawler/noctur.git noctur-desktop
(cd noctur-desktop && pnpm install)
git clone -b beta https://github.com/derpcrawler/noctur.git
cd noctur
cargo run --release -p noctur-app   # a development build with its own data, which changes no system settings
```

| Command | What it does |
|---|---|
| `sh scripts/check.sh` | Formatting, lints and tests, and the Windows and Linux code checked |
| `sh scripts/package-mac.sh` | The macOS package, in `dist/macos/` |
| `sh scripts/package-windows.sh` | The Windows installer, built on macOS with cargo-xwin and makensis, in `dist/windows/` |
| `sh scripts/package-linux.sh` | The Linux packages, built on macOS with cargo-zigbuild and rpmbuild, in `dist/linux/` |

## Screenshots

| | |
|---|---|
| ![Home, dark](./docs/screenshots/home.png) | ![Home, light](./docs/screenshots/light.png) |
| ![Minimal Home, dark](./docs/screenshots/minimal.png) | ![Minimal Home, light](./docs/screenshots/minimal-light.png) |
| ![Proxy groups](./docs/screenshots/proxies.png) | ![Connections](./docs/screenshots/connections.png) |
| ![Settings](./docs/screenshots/settings.png) | |

## Credits

Based on [Koala Clash](https://github.com/coolcoala/koala-clash) by coolcoala, which builds on [Sparkle](https://github.com/xishang0128/sparkle) and [Mihomo Party](https://github.com/mihomo-party-org/mihomo-party). The proxy core is [mihomo](https://github.com/MetaCubeX/mihomo). The libraries Noctur uses and their licences are listed in [ATTRIBUTIONS.md](./ATTRIBUTIONS.md).

## License

GPL-3.0. See [LICENSE](./LICENSE).
