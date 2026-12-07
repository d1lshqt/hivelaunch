"""Generates the HivePixel display font by rasterising Noto Sans Bold (OFL) to a pixel grid.
Why: we need a pixel display face with Cyrillic that we own and can ship offline."""
import sys
from PIL import Image, ImageDraw, ImageFont
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

SRC = "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf"
PX = int(sys.argv[1]) if len(sys.argv) > 1 else 13   # raster size in px
OUT = sys.argv[2] if len(sys.argv) > 2 else "HivePixel.ttf"
ITALIC = len(sys.argv) > 3 and sys.argv[3] == "italic"  # pixel-step shear keeps edges crisp
UNIT = 80                    # font units per pixel
ASC_PX = 12; DESC_PX = 4
chars = [chr(c) for c in range(0x20, 0x7F)] + [chr(c) for c in range(0x410, 0x450)] + ["Ё", "ё", "№", "«", "»", "…", "→", "×", "·", "—", "–"]
font = ImageFont.truetype(SRC, PX)
asc, desc = font.getmetrics()
names = [".notdef"]; glyphs = {}; adv = {}; cmap = {}
def blank():
    p = TTGlyphPen(None); return p.glyph()
glyphs[".notdef"] = blank(); adv[".notdef"] = (UNIT * 6, 0)
for ch in chars:
    name = "u%04X" % ord(ch)
    w = max(1, int(round(font.getlength(ch))))
    img = Image.new("L", (w + 4, asc + desc + 2), 0)
    ImageDraw.Draw(img).text((1, 0), ch, font=font, fill=255)
    bw = img.point(lambda v: 255 if v > 110 else 0)
    pen = TTGlyphPen(None)
    bbox = bw.getbbox()
    if bbox:
        x0 = bbox[0]
        for y in range(bw.height):
            row = asc - 1 - y
            # Shear in whole pixels around the baseline: rows above lean right.
            shift = (row // 5) if ITALIC else 0
            x = 0
            while x < bw.width:
                if not bw.getpixel((x, y)):
                    x += 1; continue
                start = x
                while x < bw.width and bw.getpixel((x, y)): x += 1
                # One contour per horizontal run, extended 2 units down so rows overlap and no seam shows when scaled.
                gx0 = (start - x0 + shift) * UNIT; gx1 = (x - x0 + shift) * UNIT; gy = row * UNIT
                pen.moveTo((gx0, gy - 2)); pen.lineTo((gx0, gy + UNIT)); pen.lineTo((gx1, gy + UNIT)); pen.lineTo((gx1, gy - 2)); pen.closePath()
        width = (bbox[2] - bbox[0] + 1) * UNIT  # +1px gap; italic needs room for the shear
    else:
        width = max(3, w) * UNIT
    glyphs[name] = pen.glyph(); adv[name] = (width, 0); cmap[ord(ch)] = name; names.append(name)
fb = FontBuilder(UNIT * (ASC_PX + DESC_PX), isTTF=True)
fb.setupGlyphOrder(names); fb.setupCharacterMap(cmap); fb.setupGlyf(glyphs)
fb.setupHorizontalMetrics(adv)
fb.setupHorizontalHeader(ascent=UNIT * ASC_PX, descent=-UNIT * DESC_PX)
fb.setupNameTable({"familyName": "HivePixel", "styleName": "Italic" if ITALIC else "Regular", "copyright": "Derived from Noto Sans (SIL OFL 1.1)", "licenseDescription": "SIL Open Font License 1.1"})
fb.setupOS2(sTypoAscender=UNIT * ASC_PX, sTypoDescender=-UNIT * DESC_PX, usWinAscent=UNIT * ASC_PX, usWinDescent=UNIT * DESC_PX)
fb.setupPost(); fb.save(OUT)
print("saved", OUT, len(names), "glyphs")
