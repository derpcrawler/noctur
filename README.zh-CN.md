<p align="center">
  <img src="./docs/icon.png" alt="Noctur" width="112" />
</p>

<h1 align="center">Noctur</h1>

<p align="center">用 Rust 编写的原生 <a href="https://github.com/MetaCubeX/mihomo">mihomo</a> 客户端，快如闪电</p>

<p align="center"><a href="./README.md">English</a> | <a href="./README.ru.md">Русский</a> | <b>简体中文</b></p>

<p align="center"><sub>本项目的中文翻译由 AI 辅助完成，如有错误，敬请谅解。欢迎<a href="https://github.com/derpcrawler/noctur/issues">提交 issue</a> 帮助我们改进翻译。</sub></p>

<p align="center">
  <a href="https://github.com/derpcrawler/noctur/releases/latest"><img src="https://img.shields.io/github/v/release/derpcrawler/noctur?label=latest"></a>
  <a href="./Cargo.toml"><img src="https://img.shields.io/badge/written%20in-Rust-b7410e?logo=rust"></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue"></a>
</p>

<p align="center"><img src="./docs/screenshots/zh-CN/home.webp" alt="Noctur 首页" width="800" /></p>

## 功能

- 精美界面，支持浅色和深色主题，可自定义项丰富
- 液态玻璃效果，通过 Metal 和 Vulkan 由 GPU 渲染
- 可自定义的首页，带流量和 IP 小组件
- TUN 模式和系统代理
- 代理组（支持延迟测试）、规则、连接和日志
- TUN、DNS 和嗅探设置
- 带校验的配置编辑器
- 支持通过 `noctur://`、`clash://` 和 `mihomo://` 链接导入订阅
- 支持 [Remnawave](https://github.com/remnawave/panel) 订阅和设备数量限制（[将 Noctur 添加到订阅页面](./docs/remnawave/README.md)）
- mihomo 内核可单独更新，无需等待应用更新
- macOS 和 Windows 支持应用内更新
- 支持简体中文、英语和俄语

## 用 Rust 重写

许多 mihomo 客户端基于 Electron 或其他 Web 技术，Noctur 1.5 也是如此。Noctur 1.6 已用 Rust 完全重写，采用由 GPU 渲染的原生界面。

| | Noctur 1.5，Electron | Noctur 1.6，Rust | |
|---|---:|---:|---|
| 启动时间 | 1.9 秒 | **0.4 秒** | 快约 5 倍 |
| 内存，窗口打开 | 501 MB | **102 MB** | 约为 1/5 |
| 内存，macOS 菜单栏 | 122 MB | **24 MB** | 约为 1/5 |
| 内存，Windows 托盘 | 134 MB | **9 MB** | 约为 1/15 |
| CPU，窗口打开 | 73% | **18%** | 约为 1/4 |
| 应用大小 | 380 MB | **120 MB** | 约为 1/3 |

## 下载

从 [Releases](https://github.com/derpcrawler/noctur/releases/latest) 获取最新版本。

| 系统 | 文件 |
|---|---|
| macOS 13 或更高版本，Apple 芯片 | `Noctur_<version>_arm64.pkg` |
| Windows 10 或 11，x64 | `Noctur_<version>_x64-setup.exe` |
| Debian 11、Ubuntu 20.04 或更高版本，x64 | `Noctur_<version>_amd64.deb` |
| Fedora 及其他 RPM 系统，x64 | `Noctur_<version>_x86_64.rpm` |
| Arch，x64 | `Noctur_<version>_x64.pkg.tar.xz` |

从 1.5 更新会保留设置、订阅和开机自启。

### 首次启动

安装包没有 Apple 或 Microsoft 证书签名，系统会要求确认：

- **macOS：** 打开“系统设置”→“隐私与安全性”，点击“仍要打开”，然后重新运行安装程序。
- **Windows：** 在 SmartScreen 提示中点击“更多信息”，再点击“仍要运行”。

### Linux

- 安装：`sudo apt install ./<file>`、`sudo dnf install ./<file>` 或 `sudo pacman -U <file>`。
- 更新：直接安装新包覆盖旧版本，然后在托盘菜单中选择“重启应用”。
- 内核无需 root 即可运行，安装包会授予它 TUN 所需的权限（capabilities）。
- GNOME 需要 AppIndicator 扩展才能显示托盘图标。
- 全局快捷键仅支持 X11。

发现问题？请[提交 issue](https://github.com/derpcrawler/noctur/issues)。

## 从源码构建

需要 Git 和通过 [rustup](https://rustup.rs) 安装的稳定版 Rust。

```bash
git clone https://github.com/derpcrawler/noctur.git
cd noctur
sh scripts/fetch.sh                 # mihomo 内核和 geo 数据
cargo run --release -p noctur-app   # 开发版本，使用独立的数据目录
```

| 命令 | 结果 |
|---|---|
| `sh scripts/check.sh` | 格式检查、lint 和测试 |
| `sh scripts/package-mac.sh` | macOS 安装包，位于 `dist/macos/` |
| `sh scripts/package-windows.sh` | Windows 安装程序，位于 `dist/windows/`，在 macOS 上用 cargo-xwin 和 makensis 构建 |
| `sh scripts/package-linux.sh` | Linux 安装包，位于 `dist/linux/`，在 macOS 上用 cargo-zigbuild 和 rpmbuild 构建 |

## 截图

| | |
|---|---|
| ![首页，深色](./docs/screenshots/zh-CN/home.webp) | ![首页，浅色](./docs/screenshots/zh-CN/light.webp) |
| ![简洁首页，深色](./docs/screenshots/zh-CN/minimal.webp) | ![简洁首页，浅色](./docs/screenshots/zh-CN/minimal-light.webp) |
| ![代理组](./docs/screenshots/zh-CN/proxies.webp) | ![连接](./docs/screenshots/zh-CN/connections.webp) |
| ![设置](./docs/screenshots/zh-CN/settings.webp) | |

## 致谢

Noctur 基于 [mihomo](https://github.com/MetaCubeX/mihomo) 内核。第三方项目及其许可证见 [ATTRIBUTIONS.md](./ATTRIBUTIONS.md)。

## 许可证

GPL-3.0，详见 [LICENSE](./LICENSE)。
