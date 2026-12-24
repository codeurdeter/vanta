"""Makes bar/parts/icons.ttf and bar/parts/Signs.qml from Lucide (https://lucide.dev, ISC licence).

    npm pack lucide-static && tar -xzf lucide-static-*.tgz
    python tools/icons.py package        # needs fonttools

To add an icon: write its Lucide name in the list, run this again and restart the bar
(one that runs keeps the font it has read).
"""
import json, pathlib, shutil, sys
from fontTools import subset
from fontTools.ttLib import TTFont

NAMES = """
arrow-left arrow-right battery battery-charging bed bell bell-off bluetooth calculator camera chevron-down chevron-left chevron-up chevrons-left
chevrons-right circle clipboard clock cloud code copy crop download eye eye-off file folder-open gamepad-2 globe
headphones history key-round keyboard laptop layers lock message-circle mic mic-off minimize-2 minus monitor moon mouse
music network pause picture-in-picture-2 play plug plus power puzzle rotate-ccw rotate-cw scan-text search settings
skip-back skip-forward sliders-horizontal smartphone snowflake square sun tablet terminal trash-2 undo-2 video volume volume-1 volume-2 volume-x
wifi x zap
""".split()

source = pathlib.Path(sys.argv[1])
parts = pathlib.Path(__file__).resolve().parent.parent / "bar/parts"
points = json.loads((source / "font/codepoints.json").read_text())
missing = [n for n in NAMES if n not in points]
if missing:
    sys.exit("Not in Lucide: " + " ".join(missing))

font = TTFont(source / "font/lucide.ttf")
for table in ("GSUB", "GPOS", "GDEF"):  # words written as icons: not used
    if table in font.reader.tables:
        del font[table]
options = subset.Options(layout_features=[], name_IDs=["*"], notdef_outline=True)
cut = subset.Subsetter(options)
cut.populate(unicodes=[points[n] for n in NAMES])
cut.subset(font)
for record in font["name"].names:
    if record.nameID in (1, 4, 16):
        record.string = "Vanta Icons"
    elif record.nameID == 6:
        record.string = "VantaIcons"
font.save(parts / "icons.ttf")
shutil.copyfile(source / "LICENSE", parts / "icons.LICENSE.txt")
lines = ",\n        ".join('"%s": "\\u%04x"' % (n, points[n]) for n in NAMES)
(parts / "Signs.qml").write_text("""pragma Singleton
import QtQuick
import Quickshell

// The icons, by name. Written by tools/icons.py: add one there.
Singleton {
    readonly property string family: file.name
    FontLoader { id: file; source: "icons.ttf" }
    readonly property var at: ({
        %s
    })
}
""" % lines)
print(len(NAMES), "icons,", (parts / "icons.ttf").stat().st_size, "bytes")
