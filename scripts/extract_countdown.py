#!/usr/bin/env python3
"""Extracts the pictures of `src/countdown.rs` into `assets/local/props/`:

- `countdown_<i>.rgba`: the texts of `HeroController.DoCountDown` in the font and
  the colour of the `TextMesh` of `InfoBar`, in the order of `WORDS`;
- `info_bar.rgba`: one column of its bar;
- `info_beam.rgba`: one row of its streaks (`raysOfLight`).

Usage:
    uv run --with UnityPy --with Pillow python3 scripts/extract_countdown.py
"""

from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image, ImageChops

sys.path.insert(0, str(Path(__file__).resolve().parent))
from extract_decor import part, picture  # noqa: E402
from extract_hanging import find_script, owner  # noqa: E402
from extract_level1_prefabs import R, save_rgba  # noqa: E402

# In the order of `Word` in `src/countdown.rs`.
WORDS = ("3", "2", "1", "GO!", "LET'S GO!", "GO GO GO!")
# The height of a glyph in units of the font, where most of them begin, and the room for the ink that sticks
# out on both sides of a text.
HEIGHT = 45
TOP = 0.2
SIDE = 8
# `_TintColor` of the bar times `HeroController.infoBarColor`, and that of the
# streaks times the colour of their particles. The shader doubles both.
BAR_ALPHA = 2 * 0.2 * 0.4039
BEAM_ALPHA = 2 * 0.3
# The sky, the hills, and the trees of the jungle behind the bar.
BACKGROUNDS = [
    value / 255 for colour in ((103, 191, 231), (62, 120, 178), (38, 84, 107)) for value in colour
]
GAMMA = 2.2


def in_linear_space(value: float, alpha: float) -> tuple[int, int, int, int]:
    """The grey that Bevy blends in linear space to nearly what the original
    gets from `value` and `alpha` in gamma space."""
    wanted = [(back, back * (1 - alpha) + value * alpha) for back in BACKGROUNDS]

    def error(grey: float, share: float) -> float:
        shown = (((back**GAMMA) * (1 - share) + grey**GAMMA * share) for back, _ in wanted)
        return sum((new ** (1 / GAMMA) - old) ** 2 for new, (_, old) in zip(shown, wanted))

    greys = (value, value / 2, 0.0) if value < 1 else (1.0,)
    _, grey, share = min((error(g, s / 255), g, s) for g in greys for s in range(256))
    grey = round(grey * 255)
    return grey, grey, grey, share


def word(text: str, font: dict, atlas: Image.Image, colour: tuple) -> Image.Image:
    """The glyphs side by side. The middle of the canvas is that of their advances,
    which is what the anchor of a `TextMesh` counts."""
    glyphs = {chr(rect["index"]): rect for rect in font["m_CharacterRects"]}
    texels = glyphs["2"]["uv"]["height"] * atlas.height / HEIGHT
    width = sum(glyphs[c]["advance"] for c in text) + 2 * SIDE
    out = Image.new("RGBA", (round(width * texels), round(HEIGHT * texels)))
    pen = SIDE
    for char in text:
        uv, vert = glyphs[char]["uv"], glyphs[char]["vert"]
        # The atlas has no space and no apostrophe: the game shows "LET S GO!".
        if uv["height"] > 0:
            left, bottom = uv["x"] * atlas.width, (1 - uv["y"]) * atlas.height
            right, top = left + uv["width"] * atlas.width, bottom - uv["height"] * atlas.height
            cut = atlas.crop([round(v) for v in (left, top, right, bottom)])
            size = (round(vert["width"] * texels), round(-vert["height"] * texels))
            layer = Image.new("RGBA", out.size)
            at = (round((pen + vert["x"]) * texels), round((TOP - vert["y"]) * texels))
            layer.paste(cut.resize(size, Image.Resampling.BILINEAR), at)
            out = Image.alpha_composite(out, layer)
        pen += glyphs[char]["advance"]
    return ImageChops.multiply(out, Image.new("RGBA", out.size, colour))


def main() -> None:
    script, tree = find_script("raysOfLight")

    mesh = R.resolve(script, tree["textMesh"])
    text = mesh.read_typetree()
    font = R.resolve(mesh, text["m_Font"]).read_typetree()
    renderer, look = part(owner(mesh), "MeshRenderer")
    atlas = picture(renderer, look["m_Materials"][0]).read().image.convert("RGBA")
    colour = tuple(text["m_Color"]["rgba"].to_bytes(4, "little"))
    for i, line in enumerate(WORDS):
        save_rgba(f"props/countdown_{i}.rgba", word(line, font, atlas, colour))

    renderer, look = part(owner(script), "MeshRenderer")
    bar = picture(renderer, look["m_Materials"][0]).read().image.convert("RGBA")
    column = Image.new("RGBA", (1, bar.height))
    for y in range(bar.height):
        column.putpixel((0, y), in_linear_space(bar.getpixel((0, y))[0] / 255, BAR_ALPHA))
    save_rgba("props/info_bar.rgba", column)

    rays = R.resolve(script, tree["raysOfLight"])
    renderer, look = part(owner(rays), "ParticleRenderer")
    beam = picture(renderer, look["m_Materials"][0]).read().image.convert("RGBA")
    row = Image.new("RGBA", (beam.width, 1))
    for x in range(beam.width):
        row.putpixel((x, 0), in_linear_space(1.0, BEAM_ALPHA * beam.getpixel((x, 0))[3] / 255))
    save_rgba("props/info_beam.rgba", row)


if __name__ == "__main__":
    main()
