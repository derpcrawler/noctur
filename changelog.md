## 1.6.0-beta.3

### Improved

- A subscription can't open a TUN or ports of its own, reach your files, replace the core's config or web panel, hide settings from Noctur, freeze it, or fill your memory or disk.
- The question before importing a subscription always shows the whole server, warns about addresses without encryption, and can't be replaced by another link.
- If another app has the proxy port, Noctur says so and stays disconnected.
- PAC mode: while the core restarts, browsers stop loading instead of going around the proxy.
- An IP address typed without a range, such as 192.168.1.5, works everywhere. Fields for addresses, Sniffer ports and custom hosts turn red while something in them can't be read.
- With Allow LAN Connection on, only the ports shown in Settings are open to other devices, not extra ones a profile opens.
- An external controller that other devices can reach gets a password when it has none, and a new proxy password works right away.
- A subscription that can't be updated is tried less and less often, and its secret address stays out of the log.
- macOS and Linux: Revoke Authorization takes the rights from every core at once.
- Windows: programs without administrator rights can't control the core, replace it, or change an update.
- Windows: links and files open with your ordinary rights, not as administrator.
- Windows: an update that another program blocks leaves the old version working.
- Windows: Use System Core takes only a mihomo that other programs can't change, such as one in C:\Program Files. With any other, Noctur says so and uses the built-in core.
- Windows: Trusted Paths work only for folders you can write to without administrator rights, and a Noctur without those rights opens the download page for updates.

### Fixed

- A core that can't restart leaves you with internet: the running one goes on, or the system proxy goes off.
- Disconnecting always turns off the TUN and the system proxy, also while the core restarts or when it refuses the profile.
- Home says Connected only while the connection works.
- Restarting the core turns the system proxy back on after another app turned it off.
- Separate Work Directory per Profile: adding and switching profiles works.
- A rule you delete and add somewhere else stays.
- Take Over DNS Settings and Take Over Sniffing Settings work after a TUN connection.
- DNS servers can go through a group with any name, emoji included.
- A shortcut that can't be set leaves the old one working.
- A downloaded core that refuses your profile isn't shown as the one in use.
- macOS: the system proxy is set even if one network service refuses it.
- Linux: logging out while connected turns the system proxy off.
- Windows: the desktop shortcut stays after an update from 1.5.
- Windows: two accounts can have Noctur open at the same time.
- Windows: Noctur opens with the "Server" service turned off, and a link isn't lost when Windows asks for administrator rights.
- Small bug fixes in the editors.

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
