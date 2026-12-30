"""Writes the "KrosmOrganizer" title as SVG paths from a font: cyan "Krosm",
a blend for "O", magenta "rganizer". Usage: make.py font.ttf out.svg [weight]"""
import sys

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

font = TTFont(sys.argv[1])
if len(sys.argv) > 3 and "fvar" in font:
    from fontTools.varLib.instancer import instantiateVariableFont
    font = instantiateVariableFont(font, {"wght": float(sys.argv[3])})
glyphs, cmap = font.getGlyphSet(), font.getBestCmap()

x, parts, box = 0, [], None
for word, fill in (("Krosm", "k"), ("O", "o"), ("rganizer", "r")):
    start, paths = x, []
    for char in word:
        name = cmap[ord(char)]
        pen, bounds = SVGPathPen(glyphs), BoundsPen(glyphs)
        # Placed in the path itself: the gradients are in the drawing's units.
        glyphs[name].draw(TransformPen(pen, (1, 0, 0, -1, x, 0)))
        glyphs[name].draw(bounds)
        x0, y0, x1, y1 = bounds.bounds
        now = (x + x0, y0, x + x1, y1)
        box = now if box is None else (
            min(box[0], now[0]), min(box[1], now[1]), max(box[2], now[2]), max(box[3], now[3]))
        paths.append(f'<path d="{pen.getCommands()}"/>')
        x += glyphs[name].width
    parts.append((fill, start, x, "".join(paths)))

unit = font["head"].unitsPerEm
drop = round(unit * 0.05)
left, bottom, right, top = box
view = (left - 10, -top - 10, right - left + 20, top - bottom + 20 + drop)
colours = {"k": ("#a8f0ff", "#3f9dff"), "o": ("#3f9dff", "#d24fbb"), "r": ("#ee6fd2", "#b02c96")}
defs = "".join(
    f'<linearGradient id="{k}" gradientUnits="userSpaceOnUse" x1="{a}" y1="0" x2="{b}" y2="0">'
    f'<stop offset="0" stop-color="{colours[k][0]}"/><stop offset="1" stop-color="{colours[k][1]}"/>'
    "</linearGradient>"
    for k, a, b, _ in parts)
shade = "".join(p for *_, p in parts)
body = "".join(f'<g fill="url(#{k})">{p}</g>' for k, _, _, p in parts)
with open(sys.argv[2], "w") as out:
    out.write(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view[0]} {view[1]} {view[2]} {view[3]}" '
        f'width="{view[2] / 10:.0f}" height="{view[3] / 10:.0f}"><defs>{defs}</defs>'
        f'<g transform="translate(0 {drop})" fill="#05030d" fill-opacity="0.75">{shade}</g>{body}</svg>\n')
print(view[2] / view[3])
