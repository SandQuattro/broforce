#!/usr/bin/env python3
"""
REA-driven extraction of the remaining original terrain block prefabs for
Mission 1 (`Level1a`): brick/stone foreground & background masks, cave rock,
cave earth, big block, wooden crates and barrels.

Outputs composed RGBA sprites into git-ignored `assets/local/env/l1/terrain/`
and `src/assets/terrain_prefabs.rs` metadata.

Usage:
    uv run --with UnityPy --with Pillow python3 scripts/extract_terrain_prefabs.py
"""

from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))

from extract_hanging import find_script  # noqa: E402
from extract_level1_prefabs import (  # noqa: E402
    R,
    collect_prefab,
    composite,
    save_rgba,
)

THEMEHOLDER_JUNGLE = -2817327561457268070
THEMEHOLDER_CITY = -7929249493625210574
THEMEHOLDER_HELL = -6087027985247222328
# The shapes that a hut (`HutScaffoldingBlock`) takes: the floor and its posts.
HUT_FIELDS = [
    "topLeftCornerSingle",
    "topBottomEdges",
    "topRightCornerSingle",
    "leftRightEdges",
    "bottomLeftRightEdges",
]

FG_FIELDS = [
    "solidDeeps",
    "solidShallows",
    "solidDeepDecorations",
    "topDecorations",
    "topDecorationsLarge",
    "topEdgesOpen",
    "topEdges",
    "bottomEdges",
    "bottomDecorations",
    "leftEdgesOpen",
    "leftEdges",
    "rightEdgesOpen",
    "rightEdges",
]

BG_FIELDS = [
    "errorPieces",
    "solidDeeps",
    "solidShallows",
    "solidDecorations",
    "topEdges",
    "bottomEdges",
    "leftEdges",
    "rightEdges",
    "topLeftCorner",
    "topRightCorner",
    "bottomLeftCorner",
    "bottomRightCorner",
    "topLeftInnerCorner",
    "topRightInnerCorner",
    "bottomLeftInnerCorner",
    "bottomRightInnerCorner",
    "topBottomEdges",
    "leftRightEdges",
    "topBottomLeftEdges",
    "topBottomRightEdges",
    "topLeftRightEdges",
    "bottomLeftRightEdges",
    "allAloneEdges",
    "topLeftCornerSingle",
    "topRightCornerSingle",
    "bottomLeftCornerSingle",
    "bottomRightCornerSingle",
    "tJunctionTop",
    "tJunctionLeft",
    "tJunctionRight",
    "tJunctionBottom",
    "tJunctionSolidTop",
    "tJunctionSolidBottom",
    "tJunctionSolidLeft",
    "tJunctionSolidRight",
    "lIntersectionLeft_TopLeft",
    "lIntersectionLeft_BottomLeft",
    "lIntersectionTop_TopLeft",
    "lIntersectionTop_TopRight",
    "lIntersectionBottom_BottomLeft",
    "lIntersectionBottom_BottomRight",
    "lIntersectionRight_TopRight",
    "lIntersectionRight_BottomRight",
    "FourWayJunction",
    "solidTwoByTwos",
    "solidOneByTwos",
]


# The edges that blood reddens.
BLOOD_FIELDS = [
    "topEdgesOpen",
    "topEdges",
    "bottomEdges",
    "bottomDecorations",
    "leftEdges",
    "rightEdges",
]
# `BloodSeepage`: `_SliceAmount` falls from 0.96 to 0.
BLOOD_STAGES = 49


def go_of(obj):
    if obj is None:
        return None
    if obj.type.name == "GameObject":
        return obj
    try:
        rt = obj.read_typetree()
        return R.resolve(obj, rt.get("m_GameObject"))
    except Exception:
        return None


def root_go(ptr_owner, pptr):
    return go_of(R.resolve(ptr_owner, pptr))


def components(go):
    out = []
    for c in go.read().m_Component:
        o = R.resolve(go, c.component if hasattr(c, "component") else c)
        if o is not None:
            out.append(o)
    return out


def script_name(obj):
    ct = obj.read_typetree()
    sc = R.resolve(obj, ct.get("m_Script"))
    return (sc.read().m_Name if sc else "?"), ct


def find_block_script(ptr_owner, pptr, names):
    go = root_go(ptr_owner, pptr)
    for c in components(go):
        if c.type.name != "MonoBehaviour":
            continue
        sn, ct = script_name(c)
        if sn in names:
            return c, ct
    return None, None


def prefab_image(obj):
    """Return (image, offset_x, offset_y, world_width, world_height).

    A single-piece prefab keeps its source texture at native resolution and
    stretches it over the mesh world bounds in the renderer, exactly like the
    original Unity quad (e.g. 128x128 dirt edges on a 16x16 quad). Multi-piece
    prefabs (ladders, barrels) are composed at 1x world pixels as before.
    """
    pieces = collect_prefab(obj)
    if len(pieces) == 1:
        p = pieces[0]
        w = p["maxx"] - p["minx"]
        h = p["maxy"] - p["miny"]
        return p["crop"], p["minx"], p["miny"], w, h
    res = composite(pieces)
    if res is None:
        return None
    img, ox, oy = res
    return img, float(ox), float(oy), float(img.width), float(img.height)


def extract_list(name, arr_owner, arr, prefix):
    defs.setdefault(name, [])
    for i, ptr in enumerate(arr or []):
        obj = R.resolve(arr_owner, ptr)
        res = prefab_image(obj)
        if res is None:
            continue
        img, ox, oy, w, h = res
        rel = f"env/l1/terrain/{prefix}_{i}.rgba"
        save_rgba(rel, img)
        defs.setdefault(name, []).append((rel, float(ox), float(oy), float(w), float(h)))


def extract_fg_set(prefix, ptr):
    mb, ct = find_block_script(th, ptr, ("DirtBlock", "BrickBlock", "BrickBlockBig"))
    if mb is None:
        print(f"WARNING: no foreground block prefab for {prefix}")
        return
    fg = R.resolve(mb, ct.get("foregroundPrefabs"))
    if fg is None:
        print(f"WARNING: no foregroundPrefabs in {prefix}")
        return
    fg_tt = fg.read_typetree()
    for fld in FG_FIELDS:
        extract_list(f"{prefix}_{fld.upper()}", fg, fg_tt.get(fld), f"{prefix.lower()}_{fld.lower()}")


def extract_bg_set(prefix, ptr, field="backgroundPrefabs"):
    mb, ct = find_block_script(th, ptr, ("DirtBlock", "BrickBlock", "BrickBlockBig"))
    if mb is None:
        print(f"WARNING: no background block prefab for {prefix}")
        return
    bg = R.resolve(mb, ct.get(field))
    if bg is None:
        print(f"WARNING: no {field} in {prefix}")
        return
    bg_tt = bg.read_typetree()
    for fld in BG_FIELDS:
        extract_list(f"{prefix}_{fld.upper()}", bg, bg_tt.get(fld), f"{prefix.lower()}_{fld.lower()}")


def material_textures(material):
    """The pictures of a material, and its floats."""
    props = material.read_typetree()["m_SavedProperties"]
    textures = {}
    for name, env in dict(props["m_TexEnvs"]).items():
        texture = R.resolve(material, env["m_Texture"])
        if texture is not None:
            textures[name] = texture.read().image.convert("RGBA")
    return textures, dict(props["m_Floats"])


def stages(size, texel):
    """The growing stain, all stages in a row. `texel(x, y)` gives the colour of
    a texel and the value of the mask, at which it appears."""
    width, height = size
    strip = Image.new("RGBA", (width * BLOOD_STAGES, height))
    for x in range(width):
        for y in range(height):
            colour, mask = texel(x, y)
            for stage in range(BLOOD_STAGES):
                if colour is not None and mask / 255 > 0.96 - 0.02 * stage:
                    strip.putpixel((stage * width + x, y), colour)
    return strip


def seepage_strip(obj, material):
    """The shader `Two Texture Mask` on an edge of earth, without its colour."""
    textures, floats = material_textures(material)
    names = ("_MainTex", "_MainTexOther", "_SliceGuide")
    pieces = [collect_prefab(obj, paint=(textures[name], name))[0] for name in names]
    main, other, mask = (piece["crop"] for piece in pieces)
    least = min(floats["_Cutoff"], 1.0) * 255

    def texel(x, y):
        plain, bloody = main.getpixel((x, y)), other.getpixel((x, y))
        if plain[3] < least or bloody[3] == 0:
            return None, 0
        colour = [round(b * 0.9 + p * 0.1) for b, p in zip(bloody[:3], plain[:3])]
        return (*colour, 255), mask.getpixel((x, y))[0]

    piece = pieces[0]
    box = [piece["minx"], piece["miny"], piece["maxx"] - piece["minx"], piece["maxy"] - piece["miny"]]
    return stages(main.size, texel), box


def extract_edge_blood(prefix, holder, field):
    mb, ct = find_block_script(holder, holder.read_typetree()[field], ("DirtBlock", "AlienFleshBlock"))
    fg = R.resolve(mb, ct["foregroundPrefabs"])
    forced = R.resolve(mb, ct["forceEdgeBloodSeepageForegroundMaterial"])
    fg_tt = fg.read_typetree()
    for fld in BLOOD_FIELDS:
        name = f"{prefix}_{fld.upper()}_BLOOD"
        defs[name] = []
        for i, ptr in enumerate(fg_tt[fld]):
            seepage, st = find_block_script(fg, ptr, ("BloodSeepage",))
            if seepage is None:
                continue
            material = forced or R.resolve(seepage, st["bloodyMaterial"])
            strip, box = seepage_strip(R.resolve(fg, ptr), material)
            rel = f"env/l1/terrain/{prefix.lower()}_{fld.lower()}_{i}_blood.rgba"
            save_rgba(rel, strip)
            defs[name].append((rel, *box))


def extract_brick_blood():
    """`BloodySpray...` of the blocks that have no earth: the shader `Alpha
    Masked Seperate`, a picture of 16x6 on each side."""
    materials = {
        o.read_typetree()["m_Name"]: o for o in R.env.objects if o.type.name == "Material"
    }
    for side, number, turn, box in (
        ("TOP", 3, 0, (-8, 2, 16, 6)),
        ("BOTTOM", 3, 180, (-8, -8, 16, 6)),
        ("LEFT", 1, 90, (-8, -8, 6, 16)),
        ("RIGHT", 2, -90, (2, -8, 6, 16)),
    ):
        textures, _ = material_textures(materials[f"BloodSpray{number}Grow"])
        spray, mask = (
            textures[name].crop((0, 0, 16, 6)).rotate(turn, expand=True)
            for name in ("_MainTex", "_SliceGuide")
        )

        def texel(x, y):
            *colour, alpha = spray.getpixel((x, y))
            # The original blends encoded colours: 0.7 there is 0.93 here.
            alpha = round((1 - (1 - alpha / 255) ** 2.2) * 255)
            return (*colour, alpha), mask.getpixel((x, y))[0]

        rel = f"env/l1/terrain/spray_{side.lower()}_blood.rgba"
        save_rgba(rel, stages(spray.size, texel))
        defs[f"SPRAY_{side}_BLOOD"] = [(rel, *box)]


def theme_holder(path_id):
    return next(
        o for o in R.env.objects if o.path_id == path_id and o.type.name == "MonoBehaviour"
    )


th = theme_holder(THEMEHOLDER_JUNGLE)
tt = th.read_typetree()

defs: dict[str, list[tuple[str, float, float, float, float]]] = {}

# Earth foreground (DirtBlock foregroundPrefabs) - includes solid border edge sets.
extract_fg_set("EARTH", tt["blockPrefabEarthTop"])
# Cave rock / cave earth foreground sets.
extract_fg_set("CAVE_ROCK", tt["blockPrefabCaveRock"])
extract_fg_set("CAVE_EARTH", tt["blockPrefabCaveEarth"])
# Brick/stone: surface foreground decorations and the 256-mask brick body set.
extract_fg_set("BRICK_SURF", tt["blockPrefabBrickTop"])
# Big block (2 wide): body mask set; surface set shares BRICK_SURF pointers.
big_mb, big_ct = find_block_script(th, tt["blockPrefabBigBlock"], ("BrickBlockBig",))
extract_bg_set("BIG_FG", tt["blockPrefabBigBlock"], field="foregroundBrickPrefabs")

# BrickBlock.foregroundBrickPrefabs lives under the BrickBlock; extract via custom call.
brick_mb, brick_ct = find_block_script(th, tt["blockPrefabBrickTop"], ("BrickBlock",))
brick_fg = R.resolve(brick_mb, brick_ct.get("foregroundBrickPrefabs"))
brick_fg_tt = brick_fg.read_typetree()
for fld in BG_FIELDS:
    extract_list(
        f"BRICK_FG_{fld.upper()}",
        brick_fg,
        brick_fg_tt.get(fld),
        f"brick_fg_{fld.lower()}",
    )

# Backwalls: EarthBehind shares DirtBlock.backgroundPrefabs; BrickBehind has its own.
extract_bg_set("EARTH_BG", tt["blockPrefabEarthBehind"], field="backgroundPrefabs")
extract_bg_set("BRICK_BEHIND_BG", tt["blockPrefabBrickBehind"], field="backgroundPrefabs")

# Ladder top prefabs (Map.PlaceGround): `ladderPrefabTopLeft` and `TopRight` show
# the same picture as `TopMiddle`.
for label, field in (
    ("LADDER_TOP_MIDDLE", "ladderPrefabTopMiddle"),
    ("LADDER_TOP_ALONE", "ladderPrefabTopAlone"),
):
    obj = R.resolve(th, tt[field])
    res = prefab_image(obj)
    if res is not None:
        img, ox, oy, w, h = res
        rel = f"env/l1/terrain/{label.lower()}.rgba"
        save_rgba(rel, img)
        defs.setdefault(label, []).append((rel, float(ox), float(oy), float(w), float(h)))

# Single-sprite wood crates and barrels. The last barrel is the one with acid.
shared, assets = find_script("acidBarrel")
barrels = [(th, ptr) for ptr in tt["blockPrefabBarrels"]] + [(shared, assets["acidBarrel"])]
for label, prefabs in (("WOOD", [(th, ptr) for ptr in tt["blockPrefabWood"]]), ("BARREL", barrels)):
    for i, (holder, ptr) in enumerate(prefabs):
        img, ox, oy, w, h = prefab_image(R.resolve(holder, ptr))
        rel = f"env/l1/terrain/{label.lower()}_{i}.rgba"
        save_rgba(rel, img)
        defs.setdefault(label, []).append((rel, float(ox), float(oy), float(w), float(h)))

# `BarrelBlock.warningMaterial` in place of the body.
for i, (holder, ptr) in enumerate(barrels):
    barrel = R.resolve(holder, ptr)
    script, fields = find_block_script(holder, ptr, ("BarrelBlock", "BarrelAcidBlock", "PropaneBlock"))
    textures, _ = material_textures(R.resolve(script, fields["warningMaterial"]))
    body = collect_prefab(barrel, paint=(textures["_MainTex"], "warning"))[0]
    rel = f"env/l1/terrain/barrel_warning_{i}.rgba"
    save_rgba(rel, body["crop"])
    box = (body["minx"], body["miny"], body["maxx"] - body["minx"], body["maxy"] - body["miny"])
    defs.setdefault("BARREL_WARNING", []).append((rel, *map(float, box)))

# The hut, and what is left of its post under a broken floor.
hut_mb, hut_ct = find_block_script(th, tt["blockPrefabHutScaffolding"], ("HutScaffoldingBlock",))
hut_fg = R.resolve(hut_mb, hut_ct["foregroundBrickPrefabs"])
for fld in HUT_FIELDS:
    pieces = hut_fg.read_typetree()[fld]
    extract_list(f"HUT_{fld.upper()}", hut_fg, pieces, f"hut_{fld.lower()}")


def save_sheet(slug, holder, ptr, box=None):
    """The whole picture of a prefab, or the part in the `box`."""
    root = go_of(R.resolve(holder, ptr))
    renderer = next(c for c in components(root) if c.type.name == "MeshRenderer")
    material = R.resolve(renderer, renderer.read_typetree()["m_Materials"][0])
    image = material_textures(material)[0]["_MainTex"]
    save_rgba(f"env/l1/terrain/{slug}.rgba", image.crop(box) if box else image)


# `ThatchRoofBlock` and `WoodenBackgroundBlock` choose their cells of these.
city = theme_holder(THEMEHOLDER_CITY)
for slug, holder, field in (
    ("roof_thatch", th, "blockPrefabThatchRoof"),
    ("roof_factory", th, "blockPrefabFactoryRoof"),
    ("boards_wood", th, "blockPrefabWoodenBackground"),
    ("boards_metal", city, "blockPrefabWoodenBackground"),
):
    script, fields = find_block_script(
        holder, holder.read_typetree()[field], ("ThatchRoofBlock", "WoodenBackgroundBlock")
    )
    save_sheet(slug, script, fields["blockPiecePrefabs"][0])
# `RoofBlock.roofTileDecoration`: 6 of them. `shatteredTopPrefab`: 4 of them.
save_sheet("roof_grass", th, tt["blockRoof"], (0, 96, 96, 128))
save_sheet("hut_broken_top", hut_mb, hut_ct["shatteredTopPrefab"], (0, 240, 64, 256))

# Blood on the edges: of the pieces above, and of the earth that our game draws
# as plain tiles.
extract_edge_blood("EARTH", th, "blockPrefabEarthTop")
extract_edge_blood("CAVE_ROCK", th, "blockPrefabCaveRock")
extract_edge_blood("CAVE_EARTH", th, "blockPrefabCaveEarth")
extract_edge_blood("FLESH", th, "blockPrefabAlienFlesh")
extract_edge_blood("CITY", theme_holder(THEMEHOLDER_CITY), "blockPrefabEarthTop")
extract_edge_blood("HELL", theme_holder(THEMEHOLDER_HELL), "blockPrefabCaveEarth")
extract_brick_blood()

lines = [
    "// @generated by scripts/extract_terrain_prefabs.py - do not edit manually.",
    "// Terrain prefab arrays from Broforce themeholders.assetbundle.",
    "",
    "use crate::assets::level1_prefabs::PieceDef;",
    "",
]
for name in sorted(defs):
    lines.append(f"pub const {name}: &[PieceDef] = &[")
    for f, ox, oy, w, h in defs[name]:
        lines.append(
            f'    PieceDef {{ file: "{f}", offset_x: {float(ox):.3f}, offset_y: {float(oy):.3f}, '
            f"width: {float(w):.3f}, height: {float(h):.3f}, parallax_x: 0.0, parallax_y: 0.0 }},"
        )
    lines.append("];")
    lines.append("")

(ROOT / "src" / "assets" / "terrain_prefabs.rs").write_text("\n".join(lines), encoding="utf-8")
print(f"Extracted {sum(len(v) for v in defs.values())} terrain prefab sprites in {len(defs)} sets")
