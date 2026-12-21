"""Writes the Windows resources of Noctur.exe as a .res file: its icon and its version information, which
Windows shows in the file's properties and 1.5's update helper reads to tell that an update was installed.

There is no resource compiler on macOS (rc.exe and llvm-rc are not in Rust's or Xcode's tools), and the
format is small, so this writes it with the standard library. The linker (lld-link) takes the .res file as it
is. Run by scripts/package-windows.sh:

    python3 scripts/windows-resources.py out.res --version 1.6.0 --build 154 --icon icon.ico
"""

import argparse
import struct

RT_ICON, RT_GROUP_ICON, RT_VERSION = 3, 14, 16
LANGUAGE = 0x0409  # English (United States)
CODE_PAGE = 0x04B0  # Unicode


def resource(kind, name, data, flags=0x1030):
    """One entry of a .res file: a header with a numeric type and name, then the data, both padded to 4."""
    header = struct.pack("<HHHH", 0xFFFF, kind, 0xFFFF, name)
    header += struct.pack("<IHHII", 0, flags, LANGUAGE, 0, 0)
    entry = struct.pack("<II", len(data), 8 + len(header)) + header + data
    return entry + b"\0" * (-len(entry) % 4)


def icons(path):
    """The images of an .ico file as RT_ICON entries, and the RT_GROUP_ICON entry that lists them."""
    with open(path, "rb") as file:
        ico = file.read()
    reserved, kind, count = struct.unpack_from("<HHH", ico, 0)
    if reserved != 0 or kind != 1:
        raise SystemExit(f"{path} is not an icon file")
    entries, group = [], struct.pack("<HHH", 0, 1, count)
    for i in range(count):
        width, height, colours, _, planes, bits, size, offset = struct.unpack_from("<BBBBHHII", ico, 6 + 16 * i)
        entries.append(resource(RT_ICON, i + 1, ico[offset : offset + size], flags=0x1010))
        group += struct.pack("<BBBBHHIH", width, height, colours, 0, planes, bits, size, i + 1)
    entries.append(resource(RT_GROUP_ICON, 1, group))
    return entries


def text(value):
    return (value + "\0").encode("utf-16-le")


def block(key, value=b"", children=b"", is_text=False, value_length=None):
    """A VS_VERSIONINFO node: length, value length, type, key, padding, value, padding, children."""
    head_len = 6 + len(text(key))
    pad1 = -head_len % 4
    body = value + b"\0" * (-len(value) % 4) if children else value
    length = head_len + pad1 + len(body) + len(children)
    if value_length is None:
        value_length = len(value) // 2 if is_text else len(value)
    node = struct.pack("<HHH", length, value_length, 1 if is_text else 0) + text(key) + b"\0" * pad1
    node += body + children
    return node + b"\0" * (-len(node) % 4)


def version_info(version, build, strings):
    major, minor, patch = (int(part) for part in version.split("-")[0].split("."))
    ms, ls = (major << 16) | minor, (patch << 16) | build
    fixed = struct.pack("<13I", 0xFEEF04BD, 0x00010000, ms, ls, ms, ls, 0x3F, 0, 0x00040004, 1, 0, 0, 0)
    table = b"".join(block(key, text(value), is_text=True) for key, value in strings)
    table = block(f"{LANGUAGE:04X}{CODE_PAGE:04X}", children=table, is_text=True)
    string_info = block("StringFileInfo", children=table, is_text=True)
    translation = block("Translation", struct.pack("<HH", LANGUAGE, CODE_PAGE))
    var_info = block("VarFileInfo", children=translation, is_text=True)
    return block("VS_VERSION_INFO", fixed, string_info + var_info)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out")
    parser.add_argument("--version", required=True, help="major.minor.patch, or a beta: 1.6.0-beta.1")
    parser.add_argument("--build", type=int, default=0)
    parser.add_argument("--icon", required=True)
    args = parser.parse_args()
    # The file version holds numbers only, so a beta's carries its numbers and the build; the product
    # version, which Windows shows as written, carries the beta's name.
    numbers = args.version.split("-")[0]
    full = f"{numbers}.{args.build}"
    product = full if numbers == args.version else f"{args.version} ({args.build})"
    strings = [
        ("CompanyName", "Noctur"),
        ("FileDescription", "Noctur"),
        ("FileVersion", full),
        ("InternalName", "Noctur"),
        (
            "LegalCopyright",
            "Copyright \u00a9 2026 Noctur. Based on Koala Clash by coolcoala, which builds on Sparkle by "
            "xishang0128 and Mihomo Party by pompurin404. GPL-3.0.",
        ),
        ("OriginalFilename", "Noctur.exe"),
        ("ProductName", "Noctur"),
        ("ProductVersion", product),
    ]
    # The empty entry a .res file starts with.
    data = struct.pack("<II", 0, 32) + struct.pack("<HHHH", 0xFFFF, 0, 0xFFFF, 0) + struct.pack("<IHHII", 0, 0, 0, 0, 0)
    for entry in icons(args.icon):
        data += entry
    data += resource(RT_VERSION, 1, version_info(args.version, args.build, strings))
    with open(args.out, "wb") as file:
        file.write(data)


if __name__ == "__main__":
    main()
