#!/usr/bin/env python3
"""Makes the Linux packages from a folder with the installed files (scripts/package-linux.sh):

    linux-packages.py <stage> <out> <version>

writes Noctur_<version>_amd64.deb, _x86_64.rpm and _x64.pkg.tar.xz, the names of Noctur 1.5's, into <out>.
The .deb and the Arch package are plain archives made here; the .rpm needs rpmbuild (Homebrew: rpm)."""
import hashlib
import io
import multiprocessing
import os
import subprocess
import sys
import tarfile
import tempfile
import time

stage, out, version = sys.argv[1:]
packaging = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "packaging", "linux")
SUMMARY = "A client for the mihomo core"
HOMEPAGE = "https://github.com/derpcrawler/noctur"
# The same for every file, so that the same commit gives the same packages.
WHEN = int(os.environ.get("SOURCE_DATE_EPOCH", time.time()))


def script(name):
    with open(os.path.join(packaging, name)) as file:
        return file.read()


def files():
    """Every folder and file under the stage, folders first, as (path in the system, path here)."""
    for folder, folders, names in os.walk(stage):
        folders.sort()
        inside = os.path.relpath(folder, stage)
        if inside != ".":
            yield inside, folder
        for name in sorted(names):
            yield os.path.normpath(os.path.join(inside, name)), os.path.join(folder, name)


def entry(name, size=0, mode=0o644, folder=False):
    info = tarfile.TarInfo(name)
    info.size, info.mode, info.mtime = size, 0o755 if folder else mode, WHEN
    info.type = tarfile.DIRTYPE if folder else tarfile.REGTYPE
    info.uname = info.gname = "root"
    return info


def add_text(archive, name, text, mode=0o644):
    data = text.encode()
    archive.addfile(entry(name, len(data), mode), io.BytesIO(data))


def add_files(archive, prefix=""):
    for path, here in files():
        if os.path.isdir(here):
            archive.addfile(entry(prefix + path, folder=True))
        else:
            mode = 0o755 if os.access(here, os.X_OK) else 0o644
            with open(here, "rb") as file:
                archive.addfile(entry(prefix + path, os.path.getsize(here), mode), file)


def archive(fill):
    made = io.BytesIO()
    with tarfile.open(fileobj=made, mode="w:xz", format=tarfile.GNU_FORMAT, preset=6) as tar:
        fill(tar)
    return made.getvalue()


size = sum(os.path.getsize(here) for _, here in files() if os.path.isfile(here))


def deb():
    # "~" sorts a beta before its final version.
    control = f"""Package: noctur
Version: {version.replace("-", "~", 1)}
Architecture: amd64
Maintainer: Noctur <noreply@noctur.app>
Installed-Size: {size // 1024}
Depends: libc6 (>= 2.31), libcap2-bin, libvulkan1, libwayland-client0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, xdg-utils
Recommends: fonts-noto-cjk, mesa-vulkan-drivers, pkexec | policykit-1, xdg-desktop-portal
Conflicts: astra-clash
Replaces: astra-clash
Section: net
Priority: optional
Homepage: {HOMEPAGE}
Description: {SUMMARY}
 Connections through a TUN or the system proxy, proxy groups, rules, profiles
 and logs in a native window.
"""

    def fill_control(tar):
        add_text(tar, "./control", control)
        add_text(tar, "./postinst", script("postinst"), 0o755)
        add_text(tar, "./postrm", script("postrm"), 0o755)

    def fill_data(tar):
        add_files(tar, "./")
        # Where the older polkit of some Debian and Ubuntu versions reads its rules.
        folder = "./var/lib/polkit-1/localauthority/10-vendor.d"
        parents = folder.split("/")
        for depth in range(2, len(parents) + 1):
            tar.addfile(entry("/".join(parents[:depth]), folder=True))
        add_text(tar, f"{folder}/noctur.pkla", script("noctur.pkla"))

    parts = [
        ("debian-binary", b"2.0\n"),
        ("control.tar.xz", archive(fill_control)),
        ("data.tar.xz", archive(fill_data)),
    ]
    with open(os.path.join(out, f"Noctur_{version}_amd64.deb"), "wb") as file:
        file.write(b"!<arch>\n")
        for name, data in parts:
            file.write(f"{name:<16}{WHEN:<12}{0:<6}{0:<6}{100644:<8}{len(data):<10}`\n".encode())
            file.write(data + b"\n" * (len(data) % 2))


def arch():
    # Arch allows no "-" in a version, and counts letters after a number as an earlier version.
    number = version.replace("-", "", 1)
    depends = ["gcc-libs", "glibc", "hicolor-icon-theme", "libcap", "libx11", "libxcursor", "libxi", "libxkbcommon",
               "libxkbcommon-x11", "vulkan-icd-loader", "wayland", "xdg-utils"]
    optional = ["noto-fonts-cjk: Chinese text", "polkit: rights for TUN given from Settings",
                "vulkan-driver: drawing on the graphics card", "xdg-desktop-portal: choosing a file"]
    info = [("pkgname", "noctur"), ("pkgbase", "noctur"), ("pkgver", f"{number}-1"), ("pkgdesc", SUMMARY),
            ("url", HOMEPAGE), ("builddate", WHEN), ("packager", "Noctur"), ("size", size), ("arch", "x86_64"),
            ("license", "GPL-3.0-only"), ("conflict", "astra-clash"), ("replaces", "astra-clash")]
    info += [("depend", name) for name in depends] + [("optdepend", text) for text in optional]
    install = "".join(f"{name}() {{\n{body}}}\n\n" for name, body in [
        ("post_install", "(\n" + script("postinst") + ")\n"),
        ("post_upgrade", "post_install\n"),
        ("post_remove", "(\n" + script("postrm") + ")\n"),
    ])

    def fill(tar):
        add_text(tar, ".PKGINFO", "".join(f"{key} = {value}\n" for key, value in info))
        add_text(tar, ".INSTALL", install)
        add_files(tar)

    with open(os.path.join(out, f"Noctur_{version}_x64.pkg.tar.xz"), "wb") as file:
        file.write(archive(fill))


def rpm():
    listed = []
    for path, here in files():
        if os.path.isfile(here):
            listed.append(f'%attr({"0755" if os.access(here, os.X_OK) else "0644"},root,root) "/{path}"')
    listed.append("%dir /opt/Noctur")
    listed += [f"%dir /opt/Noctur/{name}" for name in ("resources", "resources/files", "resources/sidecar")]
    body = lambda name: script(name).replace("%", "%%")
    spec = f"""
Name: noctur
Version: {version.replace("-", "~", 1)}
Release: 1
Summary: {SUMMARY}
License: GPL-3.0-only
URL: {HOMEPAGE}
Vendor: Noctur
Conflicts: astra-clash
Obsoletes: astra-clash
AutoReqProv: no
Requires: glibc >= 2.31
Requires: (libcap or libcap-progs)
Requires: (vulkan-loader or libvulkan1)
Requires: (libwayland-client or libwayland-client0)
Requires: (libX11 or libX11-6)
Requires: (libX11-xcb or libX11-xcb1)
Requires: (libXcursor or libXcursor1)
Requires: (libXi or libXi6)
Requires: (libxkbcommon or libxkbcommon0)
Requires: (libxkbcommon-x11 or libxkbcommon-x11-0)
Requires: xdg-utils
Recommends: (mesa-vulkan-drivers or Mesa-vulkan-device-select)
Recommends: xdg-desktop-portal

%description
Connections through a TUN or the system proxy, proxy groups, rules, profiles and logs in a native window.

%install
mkdir -p %{{buildroot}}
cp -R '{os.path.abspath(stage)}/.' %{{buildroot}}/

%post
{body("postinst")}
%postun
{body("postrm")}
%files
{chr(10).join(listed)}
"""
    with tempfile.TemporaryDirectory() as work:
        with open(os.path.join(work, "noctur.spec"), "w") as file:
            file.write(spec)
        subprocess.run(
            ["rpmbuild", "-bb", "--quiet", "--target", "x86_64-linux", "--buildroot", os.path.join(work, "root"),
             "--define", f"_topdir {work}", "--define", f"_rpmdir {work}/out", "--define", "_build_id_links none",
             "--define", "_binary_payload w6.xzdio", "--define", "__os_install_post %{nil}",
             "--define", "_buildhost noctur", "--define", "_rpmfilename noctur.rpm",
             os.path.join(work, "noctur.spec")],
            check=True,
        )
        with open(os.path.join(work, "out", "noctur.rpm"), "rb") as made:
            with open(os.path.join(out, f"Noctur_{version}_x86_64.rpm"), "wb") as file:
                file.write(made.read())


# At the same time, as compressing takes most of a minute for each.
fork = multiprocessing.get_context("fork")
jobs = [fork.Process(target=make) for make in (deb, arch, rpm)]
for job in jobs:
    job.start()
for job in jobs:
    job.join()
if any(job.exitcode for job in jobs):
    sys.exit("a package failed")
for name in sorted(os.listdir(out)):
    if name.startswith(f"Noctur_{version}_"):
        with open(os.path.join(out, name), "rb") as file:
            print(hashlib.sha256(file.read()).hexdigest(), f"{os.path.getsize(os.path.join(out, name)):>10}", name)
