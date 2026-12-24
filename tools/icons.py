"""Makes src/screen/icons.ttf and src/screen/signs.rs from Lucide (https://lucide.dev, ISC licence).

    npm pack lucide-static && tar -xzf lucide-static-*.tgz
    python tools/icons.py package        # needs fonttools

To add an icon: write its Lucide name in the list, run this again and build.
"""
import json, pathlib, shutil, sys
from fontTools import subset
from fontTools.ttLib import TTFont

NAMES = """
arrow-left arrow-right battery battery-charging bed bell bell-off bluetooth calculator camera chevron-down chevron-left chevron-up chevrons-left
chevrons-right circle clipboard clock cloud code copy crop download eye eye-off file folder-open gamepad-2 globe
headphones history key-round keyboard laptop layers lock message-circle mic mic-off minimize-2 minus monitor moon mouse
music network pause picture-in-picture-2 play plug plus power puzzle rotate-ccw rotate-cw router scan-text search settings
skip-back skip-forward sliders-horizontal smartphone snowflake square sun tablet terminal trash-2 undo-2 video volume volume-1 volume-2 volume-x
wifi x zap
""".split()

source = pathlib.Path(sys.argv[1])
parts = pathlib.Path(__file__).resolve().parent.parent / "src/screen"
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
# Lucide leaves every margin at zero: the drawings would stick to the left of their square.
for name in font.getGlyphOrder():
    font["glyf"][name].recalcBounds(font["glyf"])
    font["hmtx"][name] = (font["hmtx"][name][0], font["glyf"][name].xMin)
for record in font["name"].names:
    if record.nameID in (1, 4, 16):
        record.string = "Vanta Icons"
    elif record.nameID == 6:
        record.string = "VantaIcons"
font.save(parts / "icons.ttf")
shutil.copyfile(source / "LICENSE", parts / "icons.LICENSE.txt")
rows = "".join('    ("%s", \'\\u{%x}\'),\n' % (n, points[n]) for n in sorted(NAMES))
(parts / "signs.rs").write_text("""//! The icons, by name. Written by tools/icons.py: add one there.
const SIGNS: [(&str, char); %d] = [
%s];
pub fn at(name: &str) -> Option<char> {
    SIGNS.binary_search_by_key(&name, |s| s.0).ok().map(|n| SIGNS[n].1)
}
""" % (len(NAMES), rows))
print(len(NAMES), "icons,", (parts / "icons.ttf").stat().st_size, "bytes")
