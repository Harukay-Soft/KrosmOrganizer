"""Writes the "your turn" banner, one SVG per language, and its chime, all our
own: `python draw.py` (needs fonttools and numpy). The words are outlined with
Lilita One, as the app's SVG renderer draws no text."""
import re
import wave
from pathlib import Path

import numpy as np
from fontTools.misc.transform import Transform
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

HERE = Path(__file__).parent
WORDS = {
    "fr": "C'est à votre tour !",
    "en": "It's your turn!",
    "es": "¡Es tu turno!",
}
# The picture, and the banner inside it: the rest is for its shadow.
WIDTH, HEIGHT = 600, 140
X, Y, W, H = 20, 14, 560, 104
SIZE = 47  # of the letters
ICON = 52
GAP = 18


def words(text):
    font = TTFont(HERE.parent / "fonts" / "LilitaOne-Regular.ttf")
    glyphs, names = font.getGlyphSet(), font.getBestCmap()
    scale = SIZE / font["head"].unitsPerEm
    width = sum(glyphs[names[ord(c)]].width for c in text) * scale
    x = (WIDTH - width + ICON + GAP) / 2
    left = x - ICON - GAP
    y = Y + H / 2 + font["OS/2"].sCapHeight * scale / 2
    pen = SVGPathPen(glyphs, ntos=lambda v: f"{v:.1f}".rstrip("0").rstrip("."))
    for c in text:
        glyph = glyphs[names[ord(c)]]
        glyph.draw(TransformPen(pen, Transform(scale, 0, 0, -scale, x, y)))
        x += glyph.width * scale
    return pen.getCommands(), left


def swords(left):
    svg = (HERE.parent / "glyphs" / "combat.svg").read_text()
    body = re.search(r'<g fill="url\(#g\)">(.*)</g></svg>', svg, re.S).group(1)
    scale = ICON / 64
    return f'<g fill="url(#i)" transform="translate({left:.1f} {Y + H / 2 - ICON / 2}) scale({scale})">{body}</g>'


def diamond(x, y, r):
    return f"M{x} {y - r}L{x + r} {y}L{x} {y + r}L{x - r} {y}Z"


def banner(text):
    path, left = words(text)
    middle = Y + H / 2
    box = f'x="{X}" y="{Y}" width="{W}" height="{H}" rx="28"'
    inner = f'x="{X + 1.75}" y="{Y + 1.75}" width="{W - 3.5}" height="{H - 3.5}" rx="26.25"'
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}"><defs>
<linearGradient id="r" x1="{X}" y1="{Y}" x2="{X + W}" y2="{Y + H}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#5fd6f5"/><stop offset=".5" stop-color="#8a7be0"/><stop offset="1" stop-color="#d24fbb"/></linearGradient>
<linearGradient id="f" x1="0" y1="{Y}" x2="0" y2="{Y + H}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#2b2450"/><stop offset="1" stop-color="#140e28"/></linearGradient>
<linearGradient id="i" x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#8fe9ff"/><stop offset="1" stop-color="#d24fbb"/></linearGradient>
<linearGradient id="s" x1="{X}" y1="0" x2="{X + W}" y2="0" gradientUnits="userSpaceOnUse"><stop offset=".15" stop-color="#fff" stop-opacity="0"/><stop offset=".5" stop-color="#fff" stop-opacity=".55"/><stop offset=".85" stop-color="#fff" stop-opacity="0"/></linearGradient>
<filter id="b" x="-10%" y="-40%" width="120%" height="190%"><feGaussianBlur stdDeviation="6"/></filter>
<filter id="t" x="-5%" y="-30%" width="110%" height="170%"><feGaussianBlur stdDeviation="1.6"/></filter></defs>
<rect {box} transform="translate(0 4)" fill="#000" fill-opacity=".4" filter="url(#b)"/>
<rect {box} fill="url(#f)" fill-opacity=".72"/>
<rect {inner} fill="none" stroke="url(#r)" stroke-width="3.5"/>
<rect x="{X}" y="{Y + 4}" width="{W}" height="1.5" fill="url(#s)"/>
<path d="{diamond(X + 1.75, middle, 8)}{diamond(X + W - 1.75, middle, 8)}" fill="url(#r)"/>
{swords(left)}
<path d="{path}" transform="translate(0 2.5)" fill="#000" fill-opacity=".65" filter="url(#t)"/>
<path d="{path}" fill="#f6f7ff"/>
</svg>
"""


def chime():
    """Two pure notes a minor third apart that swell together, then fade, with
    two specks of light as they do: nothing strikes, as it may come every few
    seconds. About a fifth of a second is heard."""
    rate = 44100
    t = np.arange(int(rate * 0.45)) / rate

    def swell(top, sharp, fall):
        rise = np.sin(np.pi / 2 * np.minimum(t / top, 1)) ** sharp
        return np.where(t < top, rise, np.exp(-np.clip(t - top, 0, None) * fall))

    def speck(start, note, level, fall):
        at = np.clip(t - start, 0, None)
        return level * (t >= start) * (1 - np.exp(-at * 800)) * np.exp(-at * fall) * np.sin(2 * np.pi * note * at)

    sound = swell(0.115, 2.2, 17) * np.sin(2 * np.pi * 739.99 * t)
    sound += 0.42 * swell(0.13, 3.5, 24) * np.sin(2 * np.pi * 622.25 * t)
    sound += speck(0, 640, 0.14, 60) + speck(0.155, 4186, 0.045, 45) + speck(0.2, 7459, 0.03, 60)
    # A long, faint tail.
    sound += 0.07 * swell(0.13, 2, 4.5) * np.sin(2 * np.pi * 738.2 * t)
    sound *= np.minimum(1, (t[-1] - t) / 0.12)
    sound *= 0.34 / np.abs(sound).max()
    with wave.open(str(HERE / "chime.wav"), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(rate)
        out.writeframes((sound * 32767).astype("<i2").tobytes())


for lang, text in WORDS.items():
    (HERE / f"{lang}.svg").write_text(banner(text), encoding="utf-8")
chime()
