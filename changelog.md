## 1.6.1

### New

- Check for Updates in the menu bar and tray.
- macOS: native About and update windows.
- macOS: option to show the Dock icon only while the window is open.

### Improved

- Core Settings and Allow LAN are now in Advanced.
- Dark theme is easier to read.
- Cleaner Rules and Logs pages.

### Fixed

- Crash on proxy groups with hundreds of servers.
- Missing latency for load-balance groups.
- macOS: window hiding behind other apps after a Dock click.
- Chinese translation fixes.

## 1.6.0

### New

- Full rewrite in Rust, no more Electron: up to 5x faster startup, 5x less memory, 4x less CPU and a 3x smaller download.
- Liquid Glass is rendered on the GPU and stays smooth on large screens.

### Improved

- Security fixes for subscriptions, the core and updates.
- Mihomo core 1.19.36 ships by default.
- Noctur tells you when another app is using the proxy port.
- Small interface improvements and tweaks.

### Fixed

- Disconnect always turns off TUN and the system proxy.
- TUN, system proxy and DNS fixes.
- Bug fixes.

## 1.6.0-beta.3

### Improved

- Security fixes for subscriptions, the core and updates.
- Noctur tells you when another app is using the proxy port.
- Small interface improvements and tweaks.

### Fixed

- Disconnect always turns off TUN and the system proxy.
- You keep your internet if the core can't restart.
- Windows: a failed update keeps the old version.
- TUN, system proxy and DNS fixes.
- Bug fixes.

## 1.6.0-beta.2

### New

- Linux: .deb, .rpm and Arch packages for x64, drawn through Vulkan on Wayland and X11. They are under a third of 1.5's size.
- Linux: the core runs as your user with only the two rights TUN needs, and connecting asks for no password.

### Fixed

- Authorizing the core takes effect right away, without restarting Noctur.
- Cancelling the password prompt keeps the core's status as it was.
- One space after an emoji in a group's name looks like one space.
- A malicious subscription can't fill your memory with repeated references.

## 1.6.0-beta.1

### New

- Noctur is rewritten in Rust as a native app for macOS and Windows, with no Electron and no built-in browser. It starts faster and uses less memory.
- Liquid Glass is drawn by Noctur's own GPU shaders, through Metal on macOS and Vulkan on Windows, in place of a browser's CSS effects. It stays smooth even on large screens.
- The window opens instantly, and closing it frees its memory right away.
- Windows: the installer sets up the rights for TUN, so the first start needs no administrator prompt.
- Betas update to newer betas and to the final release.

### Improved

- Subscription updates give up after a minute instead of hanging.
- Core downloads fall back to a direct connection when the proxy can't reach GitHub.
- Small interface improvements and tweaks.

### Fixed

- Noctur turns off the system proxy only if it set it, so a company proxy stays in place.
- A failed Connect shows the connection as off, with the reason.
- You can switch away from a profile the core refuses without restarting Noctur.
- Updating a subscription keeps the changes you made to it in the meantime.
- Bug fixes.

## 1.5.5

### New

- Updated default skin, featuring enhanced design and UI.
- On slower computers, you can turn off the new design for a simpler, lighter look: Settings, Appearance, Liquid Glass.
- Pick a server right from Home: click a proxy group, or the server under the connection status.
- Profiles is a compact list, one row per profile.

### Improved

- Mihomo core 1.19.35 ships by default.
- Electron 44.12.2 with the latest security fixes.
- Small interface improvements and tweaks.

### Fixed

- When TUN cannot start, Noctur tries once more, then turns it off and tells you why, instead of showing Connected without a working tunnel.
- Core and connection errors show on every page, and as a system notification while the window is closed.
- Your IP on Home shows on networks that block the usual lookup service.
- macOS: in System Proxy mode, DNS follows your profile.
- macOS: when the core has no permission to start TUN, Noctur tells you instead of turning TUN off silently.
- Bug fixes.

## 1.5.1

### Fixed

- macOS: additional fixes and improvements to DNS behavior.

## 1.5.0

### New

- Redesigned interface with a new Home page: your plan, the connection and the server it goes through, your proxy groups as tiles or a list, and the busiest apps.
- Your IP and the proxy's IP on Home, IPv4 and IPv6, with the provider and location. Click an address to copy it. Noctur asks before looking them up.
- Live traffic on Home, with a speed graph.
- Minimal Home: your plan, the connection, and your IP addresses and traffic below it. Choose it in Settings, Appearance.
- Connect, TUN or Proxy, and the live speed in the sidebar on every page.
- A moving gradient background, or a plain one, with live previews of the Noctur and Void skins in Settings, Appearance. The gradient can also be drawn with a dot matrix shader.
- Lightweight mode frees memory while the window is closed. It is on by default and can be turned off in Settings, General.

### Improved

- Server delays are tested after you connect and colored by speed, with timeouts clearly marked.
- Background frame rate in Settings, Appearance.
- Electron 44.10.2 with the latest security fixes.
- Small interface improvements and tweaks.

### Fixed

- macOS: Wi-Fi login pages open while connected.
- macOS: IPv6 sites work through the tunnel when your subscription turns IPv6 on.
- Bug fixes.

## 1.1.6

### Fixed

- Windows: rewrote the self-update logic and moved it from PowerShell to Go.
- Windows: if updating from inside the app does not work, download the installer from the release page and install it manually.

## 1.1.5

### New

- Proxy ports follow your subscription, unless you set them yourself in Settings.

### Improved

- Clear messages when the core file is missing or the subscription's configuration is rejected, with a link to your provider's support.
- Electron 44.9.3 with the latest security fixes.
- Smaller download and installed size.

### Fixed

- Bug fixes

## 1.1.2

### Fixed

- Windows: updating from inside the app installs the new version and opens Noctur again.

## 1.1.1

### Fixed

- macOS: in TUN mode, DNS lookups now go through Noctur instead of your network's DNS server. Sites that the network's DNS blocks or answers slowly load normally, which is most noticeable with a corporate VPN client such as Check Point running. Your DNS settings are restored when you disconnect or quit.

## 1.1.0

### New

- Astra Clash is now Noctur, with a new icon. Settings, profiles and autostart move over on first start.
- New interface and design.
- Calm look: a simple power switch on a still sky. Pick a look on first start or any time in Settings.
- Choose TUN or System Proxy right from Home.
- Usage bar for subscriptions with a traffic limit.
- Two palettes: Noctur and Void.
- Updates in one click: Noctur tells you on Home when a new version is out and installs it (macOS and Windows).
- New menu bar icon on macOS.

### Improved

- Better compatibility with different subscription panels.
- Easier-to-read secondary text on Profiles, Proxy Groups and Connections.
- Small interface improvements and tweaks.

### Fixed

- Bug fixes.

## 1.0.6

### Improved

- Electron 44.7.0 with the latest security fixes.
- Updated helper service.

### Fixed

- Choosing a server in the menu bar closes only the connections of its group.

## 1.0.5

### New

- Linux support: .deb, .rpm and Arch packages for x64.
- MIPS TUN stack (experimental). Mixed stays the default.

### Improved

- Small interface improvements and tweaks.

### Fixed

- Bug fixes.

## 1.0.2

- Starting or restarting the core no longer hangs when the core stays silent or fails to launch. The app checks whether the core responds and reports a failure if it does not.
- Proxy groups and rules refresh after switching profiles or saving rules, also when several of these overlap.
- Cancelling the Quit prompt no longer turns off reconnecting after the computer wakes from sleep.
- Quitting while the app reconnects after sleep no longer starts the core again.

## 1.0.1

- Downloading a newer core in Settings installs exactly the file that was checked. A file changed during the password prompt is refused, and the current core stays.
- Downloading a core also works while disconnected.
- Stopping, restarting or quitting no longer hangs when the core does not stop or does not report that it started.
- A damaged settings file is recovered from its backup instead of resetting all settings. Settings files are readable only by your user account.
- After the computer wakes from sleep, the app no longer turns the system proxy back on if you disconnected in the meantime.
- TUN mode stays on across restarts when "Take over TUN settings" is off.

## 1.0.0

First release, for macOS (Apple Silicon) and Windows (x64).
