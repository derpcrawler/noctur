"""Makes the fonts in crates/noctur-app/assets/fonts from the font packages Noctur 1.5 ships (its checkout in
the folder noctur-desktop beside this one, after its pnpm install).

1.5 loads one variable font per script; iced picks a font by family and weight, so each weight becomes one
file with all scripts. The families have names of their own ("Noctur Text", "Noctur Mono"), since iced would
otherwise take a JetBrains Mono or Onest installed on the computer. "Noctur Fixed" is Onest with digits of one width, for numbers that change in place
(iced has no setting for a font's digit style), and the colon raised as it stands between figures.

The outlines are a little heavier than their weight says, with the spacing of the real weight. Chrome, which
draws 1.5, thickens strokes on macOS and iced does not, so without this all text looks thinner than in 1.5.

Run: python scripts/make-fonts.py, with fontTools installed.
"""

import os
import tempfile
from pathlib import Path

from fontTools.merge import Merger
from fontTools.subset import Options, Subsetter
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

PACKAGES = Path(__file__).resolve().parent.parent.parent / "noctur-desktop/node_modules/@fontsource-variable"
OUT = Path(__file__).resolve().parent.parent / "crates/noctur-app/assets/fonts"
HEAVIER = 70
SCRIPTS = ("latin", "latin-ext", "cyrillic", "cyrillic-ext", "symbols", "math")


def merged(package, weight, folder):
    parts = []
    for script in SCRIPTS:
        source = PACKAGES / package / "files" / f"{package}-{script}-wght-normal.woff2"
        if not source.exists():
            continue
        axis = TTFont(source)["fvar"].axes[0]
        font = instantiateVariableFont(TTFont(source), {"wght": min(weight + HEAVIER, axis.maxValue)})
        space_as(font, instantiateVariableFont(TTFont(source), {"wght": weight}))
        font.flavor = None
        part = os.path.join(folder, f"{script}.ttf")
        font.save(part)
        parts.append(part)
    font = Merger().merge(parts)
    font["OS/2"].usWeightClass = weight
    return font


def space_as(font, model):
    """Gives every glyph the width it has in `model`, with the outline in the middle."""
    for name in font.getGlyphOrder():
        width, bearing = font["hmtx"][name]
        target, _ = model["hmtx"][name]
        shift = round((target - width) / 2)
        glyph = font["glyf"][name]
        # A glyph made of others takes their places, which have moved already.
        if glyph.numberOfContours > 0:
            glyph.coordinates.translate((shift, 0))
            glyph.recalcBounds(font["glyf"])
            bearing += shift
        font["hmtx"][name] = (target, bearing)
    for table in ("GPOS", "GDEF"):
        if table in model:
            font[table] = model[table]


def rename(font, family):
    names = font["name"]
    for record in list(names.names):
        if record.nameID in (16, 17, 21, 22, 25):
            names.removeNames(nameID=record.nameID)
    for record in names.names:
        if record.nameID == 1:
            record.string = family
        elif record.nameID in (3, 4, 6):
            record.string = f"{family}-{font['OS/2'].usWeightClass}".replace(" ", "")


def closer(font, part):
    """Letters this part of the font size closer together, as 1.5 sets its addresses."""
    units = round(font["head"].unitsPerEm * part)
    for name, (width, bearing) in font["hmtx"].metrics.items():
        if width:
            font["hmtx"][name] = (width - units, bearing)


def digits_of_one_width(font):
    """Points the digits at the glyphs the font's own "tnum" feature gives."""
    gsub = font["GSUB"].table
    swaps = {}
    for feature in gsub.FeatureList.FeatureRecord:
        if feature.FeatureTag == "tnum":
            for index in feature.Feature.LookupListIndex:
                for table in gsub.LookupList.Lookup[index].SubTable:
                    swaps.update(getattr(table, "ExtSubTable", table).mapping)
    for table in font["cmap"].tables:
        for code, glyph in table.cmap.items():
            table.cmap[code] = swaps.get(glyph, glyph)


def raised_colon(font):
    """Points the colon at the raised one, as Onest's contextual alternates ("calt") draw it between two
    figures, which Chrome applies and iced does not get here. Noctur Fixed sets numbers and times, where a
    colon always stands between figures."""
    if "colon.case.tf" in font.getGlyphOrder():
        for table in font["cmap"].tables:
            if ord(":") in table.cmap:
                table.cmap[ord(":")] = "colon.case.tf"


def keep(font, text):
    options = Options()
    options.layout_features = ["kern", "ccmp"]
    options.name_IDs = ["*"]
    subsetter = Subsetter(options)
    subsetter.populate(text=text)
    subsetter.subset(font)


OUT.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory() as folder:
    for weight in (400, 500, 600, 700):
        font = merged("onest", weight, folder)
        rename(font, "Noctur Text")
        font.save(OUT / f"onest-{weight}.ttf")
        if weight <= 500:
            digits_of_one_width(font)
            raised_colon(font)
            rename(font, "Noctur Fixed")
            latin = "".join(map(chr, range(0x20, 0x7F)))
            cyrillic = "".join(map(chr, range(0x400, 0x460)))
            keep(font, latin + cyrillic + "↓↑∞·…–—")
            font.save(OUT / f"onest-fixed-{weight}.ttf")
    for weight in (400, 500):
        font = merged("jetbrains-mono", weight, folder)
        if weight == 500:
            closer(font, 0.01)
        rename(font, "Noctur Mono")
        font.save(OUT / f"jetbrains-mono-{weight}.ttf")
for file in sorted(OUT.glob("*.ttf")):
    font = TTFont(file)
    widths = {font["hmtx"][font.getBestCmap()[ord(d)]][0] for d in "0123456789"}
    print(file.name, file.stat().st_size, font["name"].getDebugName(1), font["OS/2"].usWeightClass, "digit widths", sorted(widths))
