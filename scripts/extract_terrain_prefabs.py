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

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))

from extract_level1_prefabs import (  # noqa: E402
    R,
    collect_prefab,
    composite,
    save_rgba,
)

THEMEHOLDER_JUNGLE = -2817327561457268070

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


th = next(
    o for o in R.env.objects if o.path_id == THEMEHOLDER_JUNGLE and o.type.name == "MonoBehaviour"
)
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

# Ladder top prefabs (Map.PlaceGround gt16 selects these next to floors).
for label, field in (
    ("LADDER_TOP_MIDDLE", "ladderPrefabTopMiddle"),
    ("LADDER_TOP_LEFT", "ladderPrefabTopLeft"),
    ("LADDER_TOP_RIGHT", "ladderPrefabTopRight"),
    ("LADDER_TOP_ALONE", "ladderPrefabTopAlone"),
):
    obj = R.resolve(th, tt[field])
    res = prefab_image(obj)
    if res is not None:
        img, ox, oy, w, h = res
        rel = f"env/l1/terrain/{label.lower()}.rgba"
        save_rgba(rel, img)
        defs.setdefault(label, []).append((rel, float(ox), float(oy), float(w), float(h)))

# Door doodads (DoodadType.Door = 26).
extract_list("DOOR", th, tt.get("doorDoodads") or [], "door")

# Single-sprite wood crates and barrels.
for label, field in (("WOOD", "blockPrefabWood"), ("BARREL", "blockPrefabBarrels")):
    for i, ptr in enumerate(tt.get(field) or []):
        obj = R.resolve(th, ptr)
        res = prefab_image(obj)
        if res is None:
            continue
        img, ox, oy, w, h = res
        rel = f"env/l1/terrain/{label.lower()}_{i}.rgba"
        save_rgba(rel, img)
        defs.setdefault(label, []).append((rel, float(ox), float(oy), float(w), float(h)))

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
