#!/usr/bin/env python3
"""Extracts what `src/weather.rs` needs into gitignored `assets/local/weather/`:

- `luts.rgba`: the colour tables of `ColorShiftController` and
  `FullScreenFlashEffect`, one below the other in the order of `LUTS`;
- `<theme>/<weather>/<file>`: the backdrop prefabs of a theme with the materials
  that their `ParallaxWeatherShifter` has for this weather. The files have the
  names of the ordinary pictures; a prefab without such a script has none;
- `forest/lightning/<file>`: the clouds in the texture of their `LightningObject`.

Usage:
    uv run --with UnityPy --with Pillow python3 scripts/extract_weather.py
"""

from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import extract_level1_prefabs as el1  # noqa: E402
from extract_biome_assets import (  # noqa: E402
    BG_FIELDS,
    THEMEHOLDERS,
    as_it_hangs,
    chains,
    city_props,
    denizen_strip,
    denizens,
    find_texture,
    find_themeholder,
    fogs,
)
from extract_hanging import components, owner, walk  # noqa: E402

R = el1.R
# In the order of `Lut` in `src/weather.rs`.
LUTS = [
    "Preset_Blank",
    "Preset_Rainy",
    "Preset_Burning_Jungle",
    "Preset_Burning_City",
    "Preset_DampCave",
    "Preset_Chernobyl",
    "Preset_ForestNight Original",
    "Preset_Hell Daylight",
    "Preset_Hell Burning",
    "Preset_Hell Night",
    "Preset_Hot",
    "Preset_Lightning",
    "Preset_DampCave City",
    "Preset_Factory",
    "Preset_CityNight",
    "Preset_TimeSlow",
]
LUT_SIZE = (1024, 32)
JUNGLE = -2817327561457268070
# The weathers that the levels of the campaign have beside the ordinary pictures.
# Those of the burning jungle are the ordinary ones of `extract_biome_assets.py`.
WEATHERS = {
    "jungle": ("overcast",),
    "city": ("burning", "damp_cave", "night"),
    "forest": ("overcast", "night", "burning", "damp_cave"),
    "hell": ("overcast", "burning", "night"),
}


def swaps(root, weather: str) -> dict[str, Image.Image]:
    """The textures below `root` by the names of those they take the place of."""
    out = {}
    for go, *_ in walk(root if root.type.name == "GameObject" else owner(root)):
        for comp in components(go):
            if comp.type.name != "MonoBehaviour":
                continue
            tree = comp.read_typetree()
            if weather == "lightning" and "lighntingTexture" in tree:
                renderer = next(c for c in components(go) if c.type.name == "MeshRenderer")
                material = renderer.read_typetree()["m_Materials"][0]
                usual = el1.material_texture(renderer, material)
                lit = R.resolve(comp, tree["lighntingTexture"])
                out[usual[1]] = lit.read().image.convert("RGBA")
            elif weather != "lightning" and "dampCaveMaterial" in tree:
                usual = el1.material_texture(comp, tree["normalMaterial"])
                # `TransitionToWeather`: no overcast/dampCave material means the ordinary one.
                field = "dampCaveMaterial" if weather == "damp_cave" else f"{weather}Material"
                other = el1.material_texture(comp, tree[field])
                if usual and other:
                    out[usual[1]] = other[0]
    return out


def pieces_with(root, textures: dict[str, Image.Image], skip: tuple[str, ...] = ()):
    ordinary = el1.material_texture

    def swapped(comp, material):
        found = ordinary(comp, material)
        return (textures.get(found[1], found[0]), found[1]) if found else None

    el1.material_texture = swapped
    try:
        return el1.collect_prefab(root, skip_names=skip)
    finally:
        el1.material_texture = ordinary


def size_of(rel: str) -> tuple[int, int]:
    data = (el1.ROOT / "assets/local" / rel).read_bytes()[4:12]
    return int.from_bytes(data[:4], "little"), int.from_bytes(data[4:], "little")


def main() -> None:
    sheet = Image.new("RGBA", (LUT_SIZE[0], LUT_SIZE[1] * len(LUTS)))
    for row, name in enumerate(LUTS):
        lut = find_texture(name)
        assert lut is not None and lut.size == LUT_SIZE, name
        sheet.paste(lut.convert("RGB").convert("RGBA"), (0, row * LUT_SIZE[1]))
    el1.save_rgba("weather/luts.rgba", sheet)

    for theme, pid in {"jungle": JUNGLE, **THEMEHOLDERS}.items():
        weathers = WEATHERS.get(theme, ())
        holder = find_themeholder(pid)
        tree = holder.read_typetree()
        count = 0
        for field, tag in (("sky", "sky"), *BG_FIELDS):
            # The trees in front. Only those of the jungle get another weather.
            if tag == "trees" and theme != "jungle":
                continue
            skip = ("Seagull",) if tag == "trees" else ()
            pointers = [tree["sky"]] if field == "sky" else tree.get(field) or []
            for i, pointer in enumerate(pointers):
                root = R.resolve(holder, pointer)
                if root is None:
                    continue
                if theme == "jungle":
                    usual = f"env/l1/{field.lower()}_{i}.rgba"
                else:
                    usual = f"biomes/{theme}/bg/{tag}_{i}.rgba"
                extra = ("lightning",) if theme == "forest" else ()
                for weather in (*weathers, *extra):
                    textures = swaps(root, weather)
                    if not textures:
                        continue
                    picture, *_ = el1.composite(pieces_with(root, textures, skip))
                    assert picture.size == size_of(usual), (usual, picture.size)
                    name = usual.rsplit("/", 1)[1]
                    el1.save_rgba(f"weather/{theme}/{weather}/{name}", picture)
                    count += 1
        for tag, _, root in fogs(theme) if weathers else ():
            for weather in weathers:
                [piece] = pieces_with(root, swaps(root, weather))
                picture = as_it_hangs(root, piece["crop"])
                el1.save_rgba(f"weather/{theme}/{weather}/{tag}.rgba", picture)
                count += 1
        for tag, _, obj, _, skip in chains(holder) if theme == "hell" else ():
            for weather in weathers:
                textures = swaps(obj, weather)
                if not textures:
                    continue
                [piece] = pieces_with(obj, textures, skip)
                el1.save_rgba(f"weather/{theme}/{weather}/{tag}.rgba", piece["crop"])
                count += 1
        for tag, _, child, frames in denizens(holder) if theme == "hell" else ():
            for weather in weathers:
                strip = denizen_strip(child, frames, swaps(child, weather))
                el1.save_rgba(f"weather/{theme}/{weather}/{tag}.rgba", strip)
                count += 1
        for i, root in enumerate(city_props() if theme == "city" else []):
            for weather in weathers:
                textures = swaps(root, weather)
                if not textures:
                    continue
                [piece] = pieces_with(root, textures)
                assert piece["crop"].size == size_of(f"biomes/city/bg/prop_{i}.rgba")
                el1.save_rgba(f"weather/city/{weather}/prop_{i}.rgba", piece["crop"])
                count += 1
        print(f"{theme}: {count} pictures")


if __name__ == "__main__":
    main()
