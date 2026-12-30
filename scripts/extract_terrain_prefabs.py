#!/usr/bin/env python3
"""
REA-driven extraction of the remaining original terrain block prefabs for
Mission 1 (`Level1a`): brick/stone foreground & background masks, cave rock,
cave earth, big block, wooden crates and barrels; of the city: its earth,
road and bricks, sewers, vaults, pipes, vents, bridges and sandbags; of Hell:
its earth, rock, bricks, skulls, statues, small cages, bridges and ladders; and
the earth of the aliens.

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
THEMEHOLDER_FOREST = -3043908484749651337
THEMEHOLDER_AMERICA = -3191530389694883849
THEMEHOLDER_DESERT = 4260694815870881765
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
]


# The scripts with the sets.
SET_SCRIPTS = (
    "DirtBlock",
    "SandBlock",
    "QuicksandBlock",
    "BrickBlock",
    "BrickBlockBig",
    "PipeBlock",
    "SkullsBlock",
    "AlienFleshBlock",
    "AlienEarthBlock",
    "AssMouthBlock",
)
# The material that a block forces on the pieces of a set.
FORCED = {
    "foregroundPrefabs": "forceEdgeForegroundMaterial",
    "backgroundEdgesPrefabs": "forceEdgeForegroundMaterial",
    "foregroundBrickPrefabs": "forceCenterTileForegroundMaterial",
    "backgroundPrefabs": "forceCenterTileBackgroundMaterial",
}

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


def prefab_image(obj, paint=None):
    """Return (image, offset_x, offset_y, world_width, world_height).

    A single-piece prefab keeps its source texture at native resolution and
    stretches it over the mesh world bounds in the renderer, exactly like the
    original Unity quad (e.g. 128x128 dirt edges on a 16x16 quad). Multi-piece
    prefabs (ladders, barrels) are composed at 1x world pixels as before.
    """
    pieces = collect_prefab(obj, paint=paint)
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


def extract_list(name, arr_owner, arr, prefix, paint=None):
    defs.setdefault(name, [])
    for i, ptr in enumerate(arr or []):
        obj = R.resolve(arr_owner, ptr)
        if obj is None:
            continue
        res = prefab_image(obj, paint)
        if res is None:
            continue
        img, ox, oy, w, h = res
        rel = f"env/l1/terrain/{prefix}_{i}.rgba"
        save_rgba(rel, img)
        defs.setdefault(name, []).append((rel, float(ox), float(oy), float(w), float(h)))


def extract_set(prefix, holder, ptr, field, fields):
    """The pieces of one set of a block, painted with the material that the block
    forces on them, and `<prefix>_SET` with all lists in the order of `fields`."""
    mb, ct = find_block_script(holder, ptr, SET_SCRIPTS)
    pieces = R.resolve(mb, ct[field])
    forced = R.resolve(mb, ct[FORCED[field]])
    paint = forced and (material_textures(forced)[0]["_MainTex"], prefix)
    lists = pieces.read_typetree()
    for fld in fields:
        name = f"{prefix}_{fld.upper()}"
        extract_list(name, pieces, lists.get(fld), f"{prefix.lower()}_{fld.lower()}", paint)
    sets[prefix] = [f"{prefix}_{fld.upper()}" for fld in fields]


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


def extract_edge_blood(prefix, holder, ptr):
    mb, ct = find_block_script(holder, ptr, SET_SCRIPTS)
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


def whole_picture(go):
    """The texture of an object, not cut."""
    renderer = next(c for c in components(go) if c.type.name == "MeshRenderer")
    material = R.resolve(renderer, renderer.read_typetree()["m_Materials"][0])
    return material_textures(material)[0]["_MainTex"]


def theme_holder(path_id):
    return next(
        o for o in R.env.objects if o.path_id == path_id and o.type.name == "MonoBehaviour"
    )


th = theme_holder(THEMEHOLDER_JUNGLE)
tt = th.read_typetree()

defs: dict[str, list[tuple[str, float, float, float, float]]] = {}

sets: dict[str, list[str]] = {}

# Earth and rock: borders, tops and insides. Bricks: their edges.
for prefix, field in (
    ("EARTH", "blockPrefabEarthTop"),
    ("CAVE_ROCK", "blockPrefabCaveRock"),
    ("CAVE_EARTH", "blockPrefabCaveEarth"),
    ("BRICK_SURF", "blockPrefabBrickTop"),
):
    extract_set(prefix, th, tt[field], "foregroundPrefabs", FG_FIELDS)
# The bodies of the bricks, and the walls behind.
for prefix, field, pieces in (
    ("BIG_FG", "blockPrefabBigBlock", "foregroundBrickPrefabs"),
    ("BRICK_FG", "blockPrefabBrickTop", "foregroundBrickPrefabs"),
    ("EARTH_BG", "blockPrefabEarthBehind", "backgroundPrefabs"),
    ("BRICK_BEHIND_BG", "blockPrefabBrickBehind", "backgroundPrefabs"),
    ("FACTORY_BEHIND", "blockPrefabFactoryBehind", "backgroundPrefabs"),
):
    extract_set(prefix, th, tt[field], pieces, BG_FIELDS)

shared, assets = find_script("acidBarrel")
city = theme_holder(THEMEHOLDER_CITY)
city_tt = city.read_typetree()
for prefix, field in (("CITY", "blockPrefabEarthTop"), ("CITY_ROAD", "CityRoad")):
    extract_set(prefix, city, city_tt[field], "foregroundPrefabs", FG_FIELDS)
america = theme_holder(THEMEHOLDER_AMERICA)
america_tt = america.read_typetree()
extract_set("AMERICA_ROAD", america, america_tt["blockPrefabCaveRock"], "foregroundPrefabs", FG_FIELDS)
extract_set("CITY_BG", city, city_tt["blockPrefabEarthBehind"], "backgroundPrefabs", BG_FIELDS)
extract_set(
    "DESERT_EARTH_BG", city, city_tt["DesertBackgroundEarth"], "backgroundPrefabs", BG_FIELDS
)
extract_set(
    "DESERT_BRICK_BG", city, city_tt["DesertBackgroundBrick"], "backgroundPrefabs", BG_FIELDS
)
# The body, the edges, and what is left of a broken one.
for prefix, holder, ptr in (
    ("CITY_BRICK", city, city_tt["CityBrick"]),
    ("SEWER", city, city_tt["blockPrefabBunker"]),
    ("VAULT", shared, assets["vaultBlock"]),
    ("MOUTH_PIPE", th, tt["blockPrefabAssMouth"]),
):
    extract_set(f"{prefix}_FG", holder, ptr, "foregroundBrickPrefabs", BG_FIELDS)
    extract_set(f"{prefix}_SURF", holder, ptr, "foregroundPrefabs", FG_FIELDS)
    extract_set(f"{prefix}_BROKEN", holder, ptr, "backgroundPrefabs", BG_FIELDS)
pipe = city_tt["blockPrefabPipe"]
extract_set("PIPE_FG", city, pipe, "foregroundBrickPrefabs", BG_FIELDS)
extract_set("PIPE_BROKEN", city, pipe, "backgroundPrefabs", BG_FIELDS)
pipe_mb, pipe_ct = find_block_script(city, pipe, ("PipeBlock",))
for i, ptr in enumerate(pipe_ct["machinePartsPrefabs"]):
    # `AnimatedTexture`: one turn of 1/30 s pictures.
    _, turning = find_block_script(pipe_mb, ptr, ("AnimatedTexture",))
    _, sprite = find_block_script(pipe_mb, ptr, ("SpriteSM",))
    order = list(range(turning["frames"]))
    if turning["pingPong"]:
        order += order[-2:0:-1]
    order = [frame for frame in order for _ in range(round(turning["frameRate"] * 30))]
    left, bottom = sprite["lowerLeftPixel"]["x"], sprite["lowerLeftPixel"]["y"]
    picture = whole_picture(root_go(pipe_mb, ptr))
    sheet = Image.new("RGBA", (16 * len(order), 16))
    for place, frame in enumerate(order):
        box = (left + frame * 16, bottom - 16, left + frame * 16 + 16, bottom)
        sheet.paste(picture.crop(tuple(map(int, box))), (place * 16, 0))
    rel = f"env/l1/terrain/pipe_machine_{i}.rgba"
    save_rgba(rel, sheet)
    defs.setdefault("PIPE_MACHINES", []).append((rel, -8.0, -8.0, 16.0, 16.0))
extract_list("PIPE_TOPS", pipe_mb, pipe_ct["aboveDecorationPrefabs"], "pipe_top")
for prefix, holder, ptr in (
    ("SEWER_BEHIND", city, city_tt["CityBackgroundBrick"]),
    ("VAULT_BEHIND", shared, assets["vaultBehindBlock"]),
):
    extract_set(prefix, holder, ptr, "backgroundPrefabs", BG_FIELDS)

hell = theme_holder(THEMEHOLDER_HELL)
hell_tt = hell.read_typetree()
for prefix, field in (("HELL", "hellDirt"), ("HELL_ROCK", "hellRock"), ("SKULLS", "skullsBlock")):
    extract_set(prefix, shared, assets[field], "foregroundPrefabs", FG_FIELDS)
    # The skulls have no `bloodyMaterial`.
    if prefix != "SKULLS":
        extract_edge_blood(prefix, shared, assets[field])
bricks = hell_tt["blockPrefabBrickTop"]
extract_set("HELL_BRICK_FG", hell, bricks, "foregroundBrickPrefabs", BG_FIELDS)
extract_set("HELL_BRICK_SURF", hell, bricks, "foregroundPrefabs", FG_FIELDS)
extract_set("HELL_BRICK_BROKEN", hell, bricks, "backgroundPrefabs", BG_FIELDS)
# The edges of a broken one.
extract_set("HELL_BRICK_DARK", hell, bricks, "backgroundEdgesPrefabs", FG_FIELDS)
extract_set("HELL_BG", hell, hell_tt["blockPrefabEarthBehind"], "backgroundPrefabs", BG_FIELDS)
extract_set("HELL_BRICK_BEHIND", hell, hell_tt["blockPrefabBrickBehind"], "backgroundPrefabs", BG_FIELDS)

alien_earth = tt["blockPrefabAlienEarth"]
extract_set("ALIEN_FG", th, alien_earth, "foregroundBrickPrefabs", BG_FIELDS)
extract_set("ALIEN_BG", th, tt["blockPrefabAlienEarthBehind"], "backgroundPrefabs", BG_FIELDS)
extract_set("FLESH", th, tt["blockPrefabAlienFlesh"], "foregroundPrefabs", FG_FIELDS)

desert = theme_holder(THEMEHOLDER_DESERT)
desert_tt = desert.read_typetree()
for prefix, field in (
    ("DESERT_EARTH", "DesertEarth"),
    ("DESERT_SAND", "DesertSand"),
    ("QUICKSAND", "Quicksand"),
):
    extract_set(prefix, desert, desert_tt[field], "foregroundPrefabs", FG_FIELDS)
extract_set("SACRED_BIG_FG", desert, desert_tt["SacredBigBlock"], "foregroundBrickPrefabs", BG_FIELDS)
for prefix, holder, ptr in (
    ("SACRED_TEMPLE", desert, desert_tt["SacredTemple"]),
    ("DESERT_BRICK", desert, desert_tt["DesertBrick"]),
    ("SACRED_TEMPLE_GOLD", shared, assets["SacredTempleGold"]),
    ("METAL", shared, assets["metalBlock"]),
):
    extract_set(f"{prefix}_FG", holder, ptr, "foregroundBrickPrefabs", BG_FIELDS)
    extract_set(f"{prefix}_SURF", holder, ptr, "foregroundPrefabs", FG_FIELDS)
    extract_set(f"{prefix}_BROKEN", holder, ptr, "backgroundPrefabs", BG_FIELDS)
oil_pipe = desert_tt["OilPipe"]
extract_set("OIL_PIPE_FG", desert, oil_pipe, "foregroundBrickPrefabs", BG_FIELDS)
extract_set("OIL_PIPE_BROKEN", desert, oil_pipe, "backgroundPrefabs", BG_FIELDS)

# Ladder top prefabs (Map.PlaceGround): `ladderPrefabTopLeft` and `TopRight` show
# the same picture as `TopMiddle`.
# Every ladder of the city shows one picture, and every ladder top of Hell.
for label, holder, ptr in (
    ("LADDER_TOP_MIDDLE", th, tt["ladderPrefabTopMiddle"]),
    ("LADDER_TOP_ALONE", th, tt["ladderPrefabTopAlone"]),
    ("CITY_LADDER", city, city_tt["ladderPrefabTopMiddle"]),
    ("HELL_LADDER_TOP", hell, hell_tt["ladderPrefabTopMiddle"]),
    ("METAL_LADDER_TOP_MIDDLE", desert, desert_tt["MetalLadderPrefabTopMiddle"]),
    ("METAL_LADDER_TOP_ALONE", desert, desert_tt["MetalLadderPrefabTopAlone"]),
    ("DESERT_LADDER_TOP_MIDDLE", desert, desert_tt["DesertLadderPrefabTopMiddle"]),
    ("DESERT_LADDER_TOP_ALONE", desert, desert_tt["DesertLadderPrefabTopAlone"]),
):
    obj = R.resolve(holder, ptr)
    res = prefab_image(obj)
    if res is not None:
        img, ox, oy, w, h = res
        rel = f"env/l1/terrain/{label.lower()}.rgba"
        save_rgba(rel, img)
        defs.setdefault(label, []).append((rel, float(ox), float(oy), float(w), float(h)))

for i, ptr in enumerate(hell_tt["ladderPrefabs"]):
    extract_list("HELL_LADDER", hell, [ptr], f"hell_ladder_{i}")
for i, ptr in enumerate(desert_tt["MetalLadderPrefabs"]):
    extract_list("METAL_LADDER", desert, [ptr], f"metal_ladder_{i}")
for i, ptr in enumerate(desert_tt["DesertLadderPrefabs"]):
    extract_list("DESERT_LADDER", desert, [ptr], f"desert_ladder_{i}")

# Single-sprite wood crates and barrels. The last barrel is the one with acid.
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
    image = whole_picture(go_of(R.resolve(holder, ptr)))
    save_rgba(f"env/l1/terrain/{slug}.rgba", image.crop(box) if box else image)


def extract_bridge(prefix, holder, ptr):
    """`BridgeWithGirders`. The deck: 3 rows (whole, without the left or the right
    neighbour) of 2. The support that a bridge below another one shows
    (`BridgeUnderPiece`): 5 rows (whole, the left or the right neighbour gone,
    the left or the right end) of 6."""
    root = go_of(R.resolve(holder, ptr))
    parts = {}

    def walk(go):
        parts.setdefault(go.read().m_Name, []).append(go)
        transform = next(c for c in components(go) if c.type.name == "Transform")
        for child in transform.read_typetree()["m_Children"]:
            walk(go_of(R.resolve(transform, child)))

    walk(root)

    def cut(name, go, count=1, step=(0, 0), at=None):
        """`count` pictures of a `SpriteSM`, each a `step` further."""
        sprite = next(
            t for c in components(go) if c.type.name == "MonoBehaviour"
            for n, t in [script_name(c)] if n == "SpriteSM"
        )
        image = whole_picture(go)
        w, h = sprite["pixelDimensions"]["x"], sprite["pixelDimensions"]["y"]
        left, bottom = at or (sprite["lowerLeftPixel"]["x"], sprite["lowerLeftPixel"]["y"])
        transform = next(c for c in components(go) if c.type.name == "Transform").read_typetree()
        place, offset = transform["m_LocalPosition"], sprite["offset"]
        if go is root:
            place = {"x": 0.0, "y": 0.0}
        x = place["x"] + offset["x"] - w / 2
        y = place["y"] + offset["y"] - h / 2
        for i in range(count):
            corner = (left + i * step[0], bottom + i * step[1])
            box = (corner[0], corner[1] - h, corner[0] + w, corner[1])
            rel = f"env/l1/terrain/{prefix.lower()}_{name.lower()}_{len(defs.get(f'{prefix}_{name}', []))}.rgba"
            save_rgba(rel, image.crop(tuple(map(int, box))))
            defs.setdefault(f"{prefix}_{name}", []).append((rel, x, y, w, h))

    for row in (192, 224, 240):
        cut("DECK", root, 2, (16, 0), at=(0, row))
    for row in (32, 64, 96, 128, 160):
        cut("SUPPORT", parts["BridgeSupport"][0], 6, (16, 0), at=(0, row))
    cut("RAILING", parts["Railing"][0], 6, (16, 0))
    for name, keys in (
        ("RAILING_RIGHT", ("Railing Right Side", "Railing Right Edge")),
        ("RAILING_LEFT", ("Railing Left Edge",)),
    ):
        defs[f"{prefix}_{name}"] = []
        for go in [go for key in keys for go in parts.get(key, [])]:
            cut(name, go)
    kinds = ("DECK", "SUPPORT", "RAILING", "RAILING_RIGHT", "RAILING_LEFT")
    sets[prefix] = [f"{prefix}_{kind}" for kind in kinds]


extract_bridge("ROPE_BRIDGE", th, tt["blockPrefabBridge"])
extract_bridge("PLANK_BRIDGE", th, tt["blockPrefabBridge2"])
forest = theme_holder(THEMEHOLDER_FOREST)
extract_bridge("FOREST_BRIDGE", forest, forest.read_typetree()["blockPrefabBridge2"])
extract_bridge("METAL_BRIDGE", city, city_tt["MetalBridge"])
extract_bridge("STONE_BRIDGE", hell, hell_tt["blockPrefabBridge2"])

# `ThatchRoofBlock` and `WoodenBackgroundBlock` choose their cells of these.
for slug, holder, field in (
    ("roof_thatch", th, "blockPrefabThatchRoof"),
    ("roof_factory", th, "blockPrefabFactoryRoof"),
    ("roof_desert", desert, "DesertRoof"),
    ("roof_desert_red", desert, "DesertRoofRed"),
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
# 8 pictures of 16x16 in a row, and 2x2 of the sandbags.
save_sheet("city_vent", city, city_tt["blockPrefabBunkerBehind"])
save_sheet("city_bathroom", city, city_tt["blockPrefabBathroomBehind"])
save_sheet("shaft", city, city_tt["blockPrefabShaftBehind"])
save_sheet("sandbag", city, city_tt["SandbagBlock"])
save_sheet("small_cage", hell, hell_tt["smallCage"])
save_sheet("tyre", th, tt["blockTyre"])
for slug, holder in (("statue", th), ("statue_hell", hell)):
    ptr = holder.read_typetree()["blockPrefabStatueBlock"]
    statue, fields = find_block_script(holder, ptr, ("StatueBlock",))
    save_sheet(slug, statue, fields["blockPiecePrefabs"][0])
alien_mb, alien_ct = find_block_script(th, alien_earth, ("AlienEarthBlock",))
centre = R.resolve(alien_mb, alien_ct["foregroundBrickPrefabs"])
# 10x6 of `BlockPieceAlienTiledCentre`.
save_sheet("alien_centre", centre, centre.read_typetree()["solidDeeps"][0])
save_sheet("alien_bones", alien_mb, alien_ct["surfaceBoneDressingPrefab"])
# The four edges beside a destroyed block, around a hole of 16x16. The prefabs
# have their rows 256 px further down: the texture of that height repeats.
save_sheet("alien_broken", alien_mb, alien_ct["topEdgeBroken"], (9, 153, 39, 183))
# 17 frames of growth by 4 sides, and the edge that appears after them.
flesh_mb, flesh_ct = find_block_script(th, tt["blockPrefabAlienFlesh"], ("AlienFleshBlock",))
save_sheet("alien_flesh_regen", flesh_mb, flesh_ct["regenSprite"])
pipe_mb, pipe_ct = find_block_script(th, tt["blockPrefabAssMouth"], ("AssMouthBlock",))
save_sheet("mouth_pipe_bulge", pipe_mb, pipe_ct["bulgeAnimHorizontal1"])
_, orifice = find_block_script(pipe_mb, pipe_ct["MouthPrefab"], ("AssMouthOrifice",))
save_sheet("mouth", pipe_mb, orifice["sprite"])

# Blood on the edges: of the pieces above, and of the earth that our game draws
# as plain tiles.
extract_edge_blood("EARTH", th, tt["blockPrefabEarthTop"])
extract_edge_blood("CAVE_ROCK", th, tt["blockPrefabCaveRock"])
extract_edge_blood("CAVE_EARTH", th, tt["blockPrefabCaveEarth"])
extract_edge_blood("FLESH", th, tt["blockPrefabAlienFlesh"])
extract_edge_blood("CITY", city, city_tt["blockPrefabEarthTop"])
extract_edge_blood("CITY_ROAD", city, city_tt["CityRoad"])
extract_edge_blood("AMERICA_ROAD", america, america_tt["blockPrefabCaveRock"])
extract_edge_blood("DESERT_EARTH", desert, desert_tt["DesertEarth"])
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

for prefix, names in sorted(sets.items()):
    lines.append(f"pub const {prefix}_SET: [&[PieceDef]; {len(names)}] = [{', '.join(names)}];")
    lines.append("")

(ROOT / "src" / "assets" / "terrain_prefabs.rs").write_text("\n".join(lines), encoding="utf-8")
print(f"Extracted {sum(len(v) for v in defs.values())} terrain prefab sprites in {len(defs)} sets")
