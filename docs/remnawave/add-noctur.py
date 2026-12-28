"""Adds Noctur to a Remnawave subscription page config.

Usage: python3 add-noctur.py subpage-<uuid>.json

Reads the file that "Download config" gives in the panel's subpage editor and writes a copy next to it,
with "-noctur" in its name. The other apps, texts and settings stay as they are.
"""

import json
import sys
from pathlib import Path


def for_locales(value, locales):
    """Gives every text each language of the page. English stands in for the ones Noctur has no text for."""
    if isinstance(value, list):
        return [for_locales(item, locales) for item in value]
    if not isinstance(value, dict):
        return value
    if "en" in value:
        return {locale: value.get(locale, value["en"]) for locale in locales}
    return {key: for_locales(item, locales) for key, item in value.items()}


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    source = Path(sys.argv[1])
    page = json.loads(source.read_text(encoding="utf-8"))
    if not isinstance(page, dict) or not {"locales", "platforms", "svgLibrary"} <= page.keys():
        sys.exit(f"{source.name} is not a subscription page config")
    noctur = json.loads(Path(__file__).with_name("noctur.json").read_text(encoding="utf-8"))

    for key, svg in noctur["svgLibrary"].items():
        page["svgLibrary"].setdefault(key, svg)

    added = []
    for platform, app in noctur["apps"].items():
        if platform not in page["platforms"]:
            print(f"Skipped {platform}: the page does not have it")
            continue
        apps = page["platforms"][platform]["apps"]
        if any(other["name"] == app["name"] for other in apps):
            print(f"Skipped {platform}: Noctur is already there")
            continue
        apps.append(for_locales(app, page["locales"]))
        added.append(platform)
    if not added:
        sys.exit("Nothing to add")

    target = source.with_name(f"{source.stem}-noctur.json")
    target.write_text(json.dumps(page, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"Added Noctur for {', '.join(added)}: {target}")


main()
