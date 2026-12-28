<p align="center">
  <img src="./docs/icon.png" alt="Noctur" width="112" />
</p>

<h1 align="center">Noctur</h1>

<p align="center">Lightning fast native <a href="https://github.com/MetaCubeX/mihomo">mihomo</a> client written in Rust</p>

<p align="center"><b>English</b> | <a href="./README.ru.md">Русский</a> | <a href="./README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="https://github.com/derpcrawler/noctur/releases/latest"><img src="https://img.shields.io/github/v/release/derpcrawler/noctur?label=latest"></a>
  <a href="./Cargo.toml"><img src="https://img.shields.io/badge/written%20in-Rust-b7410e?logo=rust"></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue"></a>
</p>

<p align="center"><img src="./docs/screenshots/home.png" alt="Noctur home page" width="800" /></p>

## Features

- Beautiful design with light and dark modes, plus plenty of customization
- Liquid Glass interface rendered on the GPU with Metal and Vulkan
- Customizable home page with usage and IP widgets
- TUN mode and system proxy
- Proxy groups with latency tests, rules, connections and logs
- TUN, DNS and sniffer settings
- Profile editor with validation
- Profile import from `noctur://`, `clash://` and `mihomo://` links
- Works with [Remnawave](https://github.com/remnawave/panel) subscriptions and device limits ([add Noctur to your subscription page](./docs/remnawave/README.md))
- Standalone mihomo core updates, independent of app updates
- In-app updates on macOS and Windows
- English, Russian, Chinese

## Rewritten in Rust

Many mihomo clients are built with Electron or other web technologies, and so was Noctur 1.5. Noctur 1.6 is a full rewrite in Rust with a native, GPU-rendered interface.

| | Noctur 1.5, Electron | Noctur 1.6, Rust | |
|---|---:|---:|---|
| Startup time | 1.9 s | **0.4 s** | 5x faster |
| Memory, window open | 501 MB | **102 MB** | 5x less |
| Memory, macOS menu bar | 122 MB | **24 MB** | 5x less |
| Memory, Windows tray | 134 MB | **9 MB** | 15x less |
| CPU, window open | 73% | **18%** | 4x less |
| App size | 380 MB | **120 MB** | 3x smaller |

## Download

Get the latest version from [Releases](https://github.com/derpcrawler/noctur/releases/latest).

| System | File |
|---|---|
| macOS 13 or later, Apple Silicon | `Noctur_<version>_arm64.pkg` |
| Windows 10 or 11, x64 | `Noctur_<version>_x64-setup.exe` |
| Debian 11, Ubuntu 20.04 or later, x64 | `Noctur_<version>_amd64.deb` |
| Fedora and other RPM systems, x64 | `Noctur_<version>_x86_64.rpm` |
| Arch, x64 | `Noctur_<version>_x64.pkg.tar.xz` |

Updating from 1.5 keeps your settings, profiles and autostart.

### First launch

The builds are not signed with an Apple or Microsoft certificate:

- **macOS:** open System Settings, Privacy & Security, click Open Anyway, and run the installer again.
- **Windows:** in the SmartScreen message, click More info, then Run anyway.

### Linux

- Install with `sudo apt install ./<file>`, `sudo dnf install ./<file>` or `sudo pacman -U <file>`.
- To update, install the new package over the old one and choose Restart App in the tray menu.
- The core runs without root. The package grants it the capabilities TUN needs.
- GNOME needs the AppIndicator extension to show the tray icon.
- Global shortcuts work on X11 only.

Found a bug? [Open an issue](https://github.com/derpcrawler/noctur/issues).

## Build from source

Requires Git and stable Rust from [rustup](https://rustup.rs).

```bash
git clone https://github.com/derpcrawler/noctur.git
cd noctur
sh scripts/fetch.sh                 # mihomo core and geo data
cargo run --release -p noctur-app   # development build with a separate data folder
```

| Command | Result |
|---|---|
| `sh scripts/check.sh` | Format, lint and tests |
| `sh scripts/package-mac.sh` | macOS package in `dist/macos/` |
| `sh scripts/package-windows.sh` | Windows installer in `dist/windows/`, built on macOS with cargo-xwin and makensis |
| `sh scripts/package-linux.sh` | Linux packages in `dist/linux/`, built on macOS with cargo-zigbuild and rpmbuild |

## Screenshots

| | |
|---|---|
| ![Home, dark](./docs/screenshots/home.png) | ![Home, light](./docs/screenshots/light.png) |
| ![Minimal Home, dark](./docs/screenshots/minimal.png) | ![Minimal Home, light](./docs/screenshots/minimal-light.png) |
| ![Proxy groups](./docs/screenshots/proxies.png) | ![Connections](./docs/screenshots/connections.png) |
| ![Settings](./docs/screenshots/settings.png) | |

## Credits

Powered by [mihomo](https://github.com/MetaCubeX/mihomo). Third-party projects and licenses are listed in [ATTRIBUTIONS.md](./ATTRIBUTIONS.md).

## License

GPL-3.0. See [LICENSE](./LICENSE).
