#!/usr/bin/env python3
"""Extract the breakable decorations of the levels (`Doodad`, `DoodadScaffolding`)
with their looks, health, and falling pieces (`DoodadPiece`) into
`src/assets/decor_prefabs.rs`, and their sheets into `assets/local/decor/`.
"""

from __future__ import annotations

import math
import re
import sys
from pathlib import Path

from PIL import Image, ImageChops

sys.path.insert(0, str(Path(__file__).resolve().parent))
from extract_hanging import (  # noqa: E402
    components,
    find_script,
    name,
    owner,
    piece,
    script,
    walk,
)
from extract_biome_assets import THEMEHOLDERS, find_themeholder  # noqa: E402
from extract_level1_prefabs import ROOT, THEMEHOLDER_JUNGLE, R, save_rgba  # noqa: E402

RS_OUT = ROOT / "src" / "assets" / "decor_prefabs.rs"
ALL = slice(None)
# The lists of `ThemeHolder`, their names, and which of them there are. The last
# scaffold in front is a chain that no level has.
LISTS = {
    "outdoorDoodads": ("OUTDOOR", ALL, "`DoodadType.OutdoorDoodad`."),
    "indoorDoodads": ("INDOOR", ALL, "`DoodadType.IndoorDoodad`."),
    "treeBushes": ("BUSHES", ALL, "`DoodadType.TreeBushes`."),
    "fenceDoodads": ("FENCES", ALL, "`DoodadType.Fence`."),
    "scaffoldingForegroundDoodads": ("SCAFFOLDS", slice(6), "`DoodadType.Scaffolding`."),
    "scaffoldingBackgroundDoodads": (
        "SCAFFOLDS_BEHIND",
        ALL,
        "`DoodadType.ScaffoldingBackground`.",
    ),
    "pureEvilDecor": ("EVIL", ALL, "`DoodadType.PureEvilDecor`."),
}
# Those that the City has of its own.
CITY_LISTS = {
    "outdoorDoodads": ("CITY_OUTDOOR", ALL, "`DoodadType.OutdoorDoodad` of the City."),
    "indoorDoodads": ("CITY_INDOOR", ALL, "`DoodadType.IndoorDoodad` of the City."),
    "fenceDoodads": ("CITY_FENCES", ALL, "`DoodadType.Fence` of the City."),
    # The other two are pools of sewage.
    "treeBushesForeground": ("CITY_GRASS", slice(2), "`DoodadType.TreeBushForeground` of the City."),
}
# Those of `sharedObjectsReference`: they are the same everywhere.
SHARED_LISTS = {
    "backgroundwindowsVault": ("VAULT_WINDOWS", ALL, "`DoodadType.BackgroundWindowVault`."),
    "backgroundwindowsCity": ("CITY_WINDOWS", ALL, "`DoodadType.BackgroundWindowCity`."),
    # The first three and the last one are tents that no level has.
    "refugeeProps": ("REFUGEE_PROPS", slice(3, 39), "`DoodadType.RefugeeProps` from the third on."),
    "ventDoodads": ("VENTS", ALL, "`DoodadType.VentDoodad`."),
}
# `SpriteBase.ANCHOR_METHOD`.
BOTTOM_CENTER = 7
# `Map.PlaceDoodad`: the depth of a doodad.
DOODAD_DEPTH = 5.0
# The depth of the first `outdoorDoodads` of the City.
VENT_DEPTH = 8.0
# What a piece leaves: the sound tells the pots from the bottles.
BITS = {
    "SoundHolder Skull": "Bone",
    "SoundHolder Pot": "Pot",
    "SoundHolder Glass Small": "Glass",
}
# What a roof and a hut leave (`RoofBlock`).
ROOFS = {
    "Tiles": "blockRoof",
    "Planks": "blockPrefabHutScaffolding",
    "Thatch": "blockPrefabThatchRoof",
    "Tin": "blockPrefabFactoryRoof",
}
# `DoodadType` of the doodads that lose leaves: `TreeBushes`, `Tree`.
LEAFY = (13, 14)

# What is no part of a doodad: its falling pieces, the lights of the night, the bubbles.
ALONE = ("damageMooks", "flickerRate", "animatedRestFrame")

# The values of a `DecorDef` that most of them share.
PLAIN = {
    "mirrored": "[false, false]",
    "frames": "1",
    "in_row": "1",
    "frame_time": "1.0000",
    "flip": "None",
    "strip": "None",
    "layers": "&[]",
    "gulls": "&[]",
    "hides": "[0, 0]",
    "holds": "[true, false, false]",
    "toughness": "None",
    "scaffold": "None",
    "body": "None",
    "pieces": "&[]",
}

sheets: dict[str, Image.Image] = {}
files: dict[tuple[str, int], str] = {}


def picture(holder, material):
    """The texture of a material."""
    mat = R.resolve(holder, material)
    entries = mat.read_typetree()["m_SavedProperties"]["m_TexEnvs"]
    pairs = (e if isinstance(e, (tuple, list)) else (e["first"], e["second"]) for e in entries)
    return R.resolve(mat, next(v for k, v in pairs if k == "_MainTex")["m_Texture"])


def sheet(holder, material) -> str:
    """The file with the picture of a material."""
    texture = picture(holder, material)
    key = (texture.assets_file.name, texture.path_id)
    if key not in files:
        slug = re.sub(r"[^a-z0-9]+", "_", texture.peek_name().lower()).strip("_")
        image = texture.read().image.convert("RGBA")
        # Different pictures may have the same name.
        same = [file for file in sheets if re.fullmatch(rf"decor/{slug}(_v\d+)?\.rgba", file)]
        twin = (file for file in same if sheets[file].tobytes() == image.tobytes())
        version = f"_v{len(same) + 1}" if same else ""
        files[key] = next(twin, f"decor/{slug}{version}.rgba")
        sheets[files[key]] = image
    return files[key]


def part(go, kind: str):
    return next((c, c.read_typetree()) for c in components(go) if c.type.name == kind)


def sheet_of(go, take=sheet):
    renderer, tree = part(go, "MeshRenderer")
    return take(renderer, tree["m_Materials"][0])


def root_of(holder, ptr):
    """The game object of a prefab."""
    root = R.resolve(holder, ptr)
    return root if root.type.name == "GameObject" else owner(root)


def flag(value) -> str:
    return str(bool(value)).lower()


def maybe(value) -> str:
    return "None" if value is None else f"Some({value})"


def text(value: str) -> str:
    return f'"{value}"'


def bits_of(gib, tree) -> str:
    if (holder := R.resolve(gib, tree["soundHolder"])) and name(owner(holder)) in BITS:
        return BITS[name(owner(holder))]
    first = name(owner(R.resolve(gib, tree["shrapnels"][0])))
    if first.startswith("Bamboo"):
        return "Bamboo"
    return "DarkWood" if first.endswith("_Dark") else "Wood"


def falling(root, gib, shrapnels: dict) -> str:
    go = owner(gib)
    tree = gib.read_typetree()
    _, place = part(go, "Transform")
    at, way = place["m_LocalPosition"], place["m_LocalRotation"]
    _, sprite = script(go, "pixelDimensions")
    turns = round(2 * math.atan2(way["z"], way["w"]) / (math.pi / 2))
    # A picture upside down is a mirrored one after two turns.
    turns += 2 * (sprite["height"] < 0)
    bits = bits_of(gib, tree)
    found = [R.resolve(gib, ptr) for ptr in tree["shrapnels"]]
    shrapnels.setdefault(bits, [owner(s) for s in found if s])
    return (
        f"DecorPiece {{ sheet: {text(sheet_of(go))}, cell: Piece {{ {piece(go, 0.0, 0.0)} }}, "
        f"from: [{at['x']:.2f}, {at['y']:.2f}], turns: {turns % 4}, "
        f"mirrored: {flag(sprite['height'] < 0)}, size: {tree['size']:.1f}, "
        f"delay: {tree['delay']:.1f}, stuns: {flag(tree['damageMooks'])}, bits: Bits::{bits} }}"
    )


def below(go, x: float, y: float, z: float):
    """The active objects below `go` with their places and depths."""
    transform, tree = part(go, "Transform")
    for child in tree["m_Children"]:
        sub = R.resolve(transform, child)
        at, found = sub.read_typetree()["m_LocalPosition"], owner(sub)
        if found.read_typetree()["m_IsActive"]:
            place = (x + at["x"], y + at["y"], z + at["z"])
            yield found, *place
            yield from below(found, *place)


def strip(root) -> str | None:
    """How a doodad chooses its picture from those in a row."""
    if tree := script(root, "uVCollumns")[1]:
        return f"Strip::Random({tree['uVCollumns']})"
    if tree := script(root, "collumnsTiling")[1]:
        return f"Strip::Column({tree['collumnsTiling']})"
    # `DoodadGrass`.
    return "Strip::Edges" if script(root, "wobbleSprite")[0] else None


def decor(
    root,
    shrapnels: dict,
    x: float = 0.0,
    y: float = 0.0,
    z: float = 0.0,
    is_whole: bool = False,
) -> str:
    """`is_whole`: together with the pictures and the seagulls below it."""
    doodad, tree = script(root, "damageStateMaterial")
    _, sprite = script(root, "pixelDimensions")
    _, moves = script(root, "frameSpacingWidth")
    _, hides = script(root, "rows")
    toughness = flips = scaffold = None
    holds = [False] * 3
    pieces: list[str] = []
    if doodad:
        holds = [tree[k] for k in ("attatchToTerrain", "attachToTopAsWell", "attachToSides")]
        # A `DoodadDestroyable` has blows of its own.
        if tree["isDamageable"] and "willExplode" not in tree:
            looks = [
                text(sheet(doodad, tree[field])) if R.resolve(doodad, tree[field]) else None
                for field in ("damageStateMaterial", "skeletonMaterial")
            ]
            toughness = (
                f"Toughness {{ health: {tree['health']}, "
                f"half: [{tree['width'] / 2:.1f}, {tree['height'] / 2:.1f}], "
                f"delay: {tree['damageDelay']:.2f}, damaged: {maybe(looks[0])}, "
                f"skeleton: {maybe(looks[1])}, is_leafy: {flag(tree['doodadType'] in LEAFY)} }}"
            )
        if "collumnSize" in tree:
            scaffold = (
                f"Scaffold {{ cols: {tree['collumnSize']}, rows: {tree['rowSize']}, "
                f"is_tall: {flag(tree['isTall'])}, "
                f"holds_sides: {flag(tree['isHorizontalSupport'])}, "
                f"holds_roof: {flag(tree['offerRoofSupport'])} }}"
            )
        if tree["flipXRandom"]:
            flips = "Flip::Lower" if scaffold else "Flip::Mirror"
        found = [gib for ptr in tree["gibs"] if (gib := R.resolve(doodad, ptr))]
        # The tyres of the refugees leave one without a picture.
        found = [gib for gib in found if script(owner(gib), "pixelDimensions")[0]]
        pieces = [falling(root, gib, shrapnels) for gib in found]
    file = sheet_of(root)
    frames, pace, in_row = 1, 1.0, 1
    if moves:
        frames, pace = moves["frames"], moves["frameRate"]
        in_row = sheets[file].width // int(sprite["pixelDimensions"]["x"])
    layers, gulls = [], []
    dead = body(root)
    more = below(root, x, y, DOODAD_DEPTH + z) if is_whole and not dead else ()
    for go, left, up, away in more:
        _, look = script(go, "pixelDimensions")
        if not look or any(script(go, key)[0] for key in ALONE):
            continue
        if script(go, "chanceToSpawn")[0]:
            gulls.append(f"({perch(go, left, up)}, {away + look['offset']['z']:.1f})")
            continue
        layers.append(
            f"Layer {{ sheet: {text(sheet_of(go))}, cell: Piece {{ {piece(go, left, up)} }}, "
            f"depth: {away + look['offset']['z']:.1f} }}"
        )
    values = {
        "sheet": text(file),
        "cell": f"Piece {{ {piece(root, x, y)} }}",
        "mirrored": f"[{flag(sprite['width'] < 0)}, {flag(sprite['height'] < 0)}]",
        "depth": f"{DOODAD_DEPTH + z + sprite['offset']['z']:.1f}",
        "frames": str(frames),
        "in_row": str(in_row),
        "frame_time": f"{pace:.4f}",
        "flip": maybe(flips),
        "strip": maybe(strip(root)),
        "layers": f"&[{', '.join(layers)}]",
        "gulls": f"&[{', '.join(gulls)}]",
        "hides": f"[{hides['collumns']}, {hides['rows']}]" if hides else "[0, 0]",
        "holds": f"[{', '.join(map(flag, holds))}]",
        "toughness": maybe(toughness),
        "scaffold": maybe(scaffold),
        "body": maybe(dead),
        "pieces": f"&[{', '.join(pieces)}]",
    }
    told = [f"{field}: {value}" for field, value in values.items() if value != PLAIN.get(field)]
    return f"// {name(root)}\nDecorDef {{ {', '.join(told)}, ..PLAIN }}"


def perch(go, x: float, y: float) -> str:
    _, bird = script(go, "chanceToSpawn")
    _, sprite = script(go, "pixelDimensions")
    return (
        f"Perch {{ at: [{x:.2f}, {y:.2f}], lift: {sprite['offset']['y']:.1f}, "
        f"chance: {bird['chanceToSpawn']:.2f} }}"
    )


def body(root) -> str | None:
    """The mook of `DoodadDeadMook2` with its flies and its seagull."""
    parts = list(walk(root))
    stand = next((go for go, *_ in parts if script(go, "dragFactor")[0]), None)
    if not stand:
        return None
    _, box = part(stand, "BoxCollider")
    _, slide = script(stand, "dragFactor")
    go, x, y = next(p[:3] for p in parts if script(p[0], "frameSpacingWidth")[0])
    _, moves = script(go, "frameSpacingWidth")
    flies = [f"[{x:.2f}, {y:.2f}]" for go, x, y, _ in parts if name(go) == "FlyBuzz"]
    gull = next(perch(*p[:3]) for p in parts if name(p[0]) == "Seagull")
    top = box["m_Center"]["y"] + box["m_Size"]["y"] / 2
    return (
        f"Body {{ cell: Piece {{ {piece(go, x, y)} }}, frames: {moves['frames']}, "
        f"frame_time: {moves['frameRate']:.4f}, top: {top:.2f}, "
        f"half: {box['m_Size']['x'] / 2:.2f}, slide: {slide['speedM']:.1f}, "
        f"drag: {slide['dragFactor']:.1f}, flies: &[{', '.join(flies)}], gull: {gull} }}"
    )


def tower(theme, field: str) -> tuple[list[str], list[str], list[str]]:
    """The parts of a `SuperCheckpoint`, its ledges, and the place of its flag."""
    root = R.resolve(theme, theme.read_typetree()[field])
    root = root if root.type.name == "GameObject" else owner(root)
    parts, ledges, flags = [], [], []
    # The picture of the root itself is switched off.
    for go, x, y, _ in list(walk(root))[1:]:
        if script(go, "flagHeight")[0]:
            _, sprite = script(go, "pixelDimensions")
            flags.append(f"[{x + sprite['offset']['x']:.1f}, {y + sprite['offset']['y']:.1f}]")
            continue
        _, place = part(go, "Transform")
        _, sprite = script(go, "pixelDimensions")
        low = y + (sprite["height"] / 2 if sprite["anchor"] == BOTTOM_CENTER else 0.0)
        parts.append(decor(go, {}, x, low, place["m_LocalPosition"]["z"]))
        if any(comp.type.name == "BoxCollider" for comp in components(go)):
            _, box = part(go, "BoxCollider")
            center, size = box["m_Center"], box["m_Size"]
            top = y + center["y"] + size["y"] / 2
            half = size["x"] / 2
            ledges.append(f"[{x + center['x'] - half:.1f}, {x + center['x'] + half:.1f}, {top:.1f}]")
    return parts, ledges, flags


def towers() -> list[str]:
    field = "horizontalCheckpointPrefab"
    themes = [THEMEHOLDER_JUNGLE, THEMEHOLDERS["city"], THEMEHOLDERS["burning_jungle"]]
    found = [tower(find_themeholder(theme), field) for theme in themes]
    looks, ledges, flags = zip(*found, strict=True)
    if any(row != rows[0] for rows in (ledges, flags) for row in rows):
        raise RuntimeError("the towers have different ledges or flags")
    rows = ",\n".join(f"&[\n{',\n'.join(parts)}\n]" for parts in looks)
    return [
        "",
        "/// `SuperCheckpoint` of the jungle, the city, and the burning jungle.",
        f"pub const TOWERS: [&[DecorDef]; {len(looks)}] = [\n{rows}\n];",
        "",
        "/// Where one can stand on a tower: the left and the right end, and the top.",
        f"pub const TOWER_LEDGES: &[[f32; 3]] = &[{', '.join(ledges[0])}];",
        "",
        "/// The centre of the raised flag of a tower.",
        f"pub const TOWER_FLAG: [f32; 2] = {flags[0][0]};",
    ]


def mook_door(theme) -> str:
    """The parts of a `MookDoor` and the pictures that its ruins take."""
    root = R.resolve(theme, theme.read_typetree()["mookDoorPrefabs"][0])
    root = root if root.type.name == "GameObject" else owner(root)
    door, tree = script(root, "maxMookCount")
    parts = {}
    for go, x, y, _ in walk(root):
        _, place = part(go, "Transform")
        # `MookDoor.Start` puts the door at depth 0.
        depth = place["m_LocalPosition"]["z"] - DOODAD_DEPTH if go is not root else -DOODAD_DEPTH
        # Without the comment with its name.
        parts[name(go)] = decor(go, {}, x, y, depth).split("\n", 1)[1]
    ruins = (sheet(door, tree[f]) for f in ("destroyedMaterial", "backgroundDestroyedMaterial"))
    return (
        f"MookDoorDef {{ front: {parts[name(root)]}, behind: {parts['Door Behind']}, "
        f"leaf: {maybe(parts.get('Door'))}, ruins: [{', '.join(map(text, ruins))}] }}"
    )


def mook_doors() -> list[str]:
    themes = [THEMEHOLDER_JUNGLE, THEMEHOLDERS["city"]]
    rows = ",\n".join(mook_door(find_themeholder(theme)) for theme in themes)
    return [
        "",
        "/// The `MookDoor` of the jungle and of Hell, and the one of the city and the forest.",
        f"pub const MOOK_DOORS: [MookDoorDef; {len(themes)}] = [\n{rows}\n];",
    ]


def alarm_tower(theme) -> list[str]:
    """`Alarm Tower`: the only one of `alarmDoodads` that the levels have."""
    root = R.resolve(theme, theme.read_typetree()["alarmDoodads"][1])
    root = root if root.type.name == "GameObject" else owner(root)
    # Without the comment with its name.
    tower = decor(root, {}).split("\n", 1)[1]
    return [
        "",
        "/// The `Alarm Tower` without its megaphones and its button.",
        f"pub const ALARM_TOWER: DecorDef = {tower};",
    ]


def pole(theme, slug: str, shrapnels: dict) -> str:
    """A pole below a roof (`poleDoodads`): two pictures, one before the other."""
    root = root_of(theme, theme.read_typetree()["poleDoodads"][0])
    whole = decor(root, shrapnels)
    looks = []
    for go, *_ in walk(root):
        found, sprite = script(go, "pixelDimensions")
        # Without its falling piece.
        if not found or script(go, "damageMooks")[0]:
            continue
        corner, size = sprite["lowerLeftPixel"], sprite["pixelDimensions"]
        left, low, w, h = (int(v) for v in (corner["x"], corner["y"], size["x"], size["y"]))
        looks.append(sheets[sheet_of(go)].crop((left, low - h, left + w, low)))
    behind, front = looks
    file = f"decor/pole_{slug}.rgba"
    sheets[file] = Image.alpha_composite(behind, front)
    return whole.replace(text(sheet_of(root)), text(file), 1)


def poles(shrapnels: dict) -> list[str]:
    themes = {"jungle": THEMEHOLDER_JUNGLE, "city": THEMEHOLDERS["city"]}
    rows = ",\n".join(pole(find_themeholder(at), slug, shrapnels) for slug, at in themes.items())
    return [
        "",
        "/// `DoodadType.Pole` of the jungle and of the city.",
        f"pub const POLES: &[DecorDef] = &[\n{rows}\n];",
    ]


def tinted(image: Image.Image, color: dict) -> Image.Image:
    tint = tuple(round(color[k] * 255) for k in "rgba")
    return ImageChops.multiply(image, Image.new("RGBA", image.size, tint))


def listed(holder, names: dict, shrapnels: dict) -> list[str]:
    """The lists of a `ThemeHolder` or of `sharedObjectsReference`."""
    lists, consts = holder.read_typetree(), []
    for field, (const, which, doc) in names.items():
        defs = []
        for ptr in lists[field][which]:
            root = root_of(holder, ptr)
            z = 0.0
            # `Map.PlaceDoodad` gives them the depth of the prefab. The vents get that of
            # the outdoor doodads.
            if field == "outdoorDoodads":
                z = part(root, "Transform")[1]["m_LocalPosition"]["z"] - DOODAD_DEPTH
            elif field == "ventDoodads":
                z = VENT_DEPTH - DOODAD_DEPTH
            defs.append(decor(root, shrapnels, z=z, is_whole=True))
        rows = ",\n".join(defs)
        consts += ["", f"/// {doc}", f"pub const {const}: &[DecorDef] = &[\n{rows}\n];"]
    return consts


def sewage(holder) -> list[str]:
    """The pool of the City with the trash that floats in its pieces."""
    root = root_of(holder, holder.read_typetree()["treeBushesForeground"][3])
    water, trash = "", []
    for go, x, y, z in below(root, 0.0, 0.0, DOODAD_DEPTH):
        _, sprite = script(go, "pixelDimensions")
        if script(go, "minFullness")[0]:
            water = sheet_of(go)
        elif sprite:
            trash.append(
                f"Layer {{ sheet: {text(sheet_of(go))}, cell: Piece {{ {piece(go, x, y)} }}, "
                f"depth: {z + sprite['offset']['z']:.1f} }}"
            )
    return [
        "",
        "/// `DoodadBloodPool` of the City, and its `floatingObjects`.",
        f"pub const SEWAGE: &str = {text(water)};",
        f"pub const FLOTSAM: &[Layer] = &[{', '.join(trash)}];",
    ]


def main() -> None:
    theme = next(
        o
        for o in R.env.objects
        if o.path_id == THEMEHOLDER_JUNGLE and o.type.name == "MonoBehaviour"
    )
    lists = theme.read_typetree()
    shrapnels: dict[str, list] = {}
    consts = listed(theme, LISTS, shrapnels)
    city = find_themeholder(THEMEHOLDERS["city"])
    consts += listed(city, CITY_LISTS, shrapnels)
    consts += sewage(city)
    consts += listed(find_script("cityBackgroundProps")[0], SHARED_LISTS, shrapnels)

    consts += poles(shrapnels)

    effects, tree = find_script("leaf1Prefab")
    leaves = [R.resolve(effects, tree[field]) for field in ("leaf1Prefab", "leaf2Prefab")]
    shrapnels["Leaf"] = [go if go.type.name == "GameObject" else owner(go) for go in leaves]
    shrapnels["Glass"] = shrapnels["Pot"]
    for bits, field in ROOFS.items():
        block, tree = script(root_of(theme, lists[field]), "collapseHealthPoint")
        kinds = ("shrapnelPrefab", "shrapnelBitPrefab", "shrapnelBitPrefab3")
        shrapnels[bits] = [root_of(block, tree[kind]) for kind in kinds]
    cells = {go.path_id: go for found in shrapnels.values() for go in found}
    strip = Image.new("RGBA", (8 * len(cells), 4))
    for i, go in enumerate(cells.values()):
        _, sprite = script(go, "pixelDimensions")
        corner, size = sprite["lowerLeftPixel"], sprite["pixelDimensions"]
        left, w, h = int(corner["x"]), int(size["x"]), int(size["y"])
        low = int(corner["y"])
        image = sheet_of(go, picture).read().image.convert("RGBA")
        cut = image.crop((left, low - h, left + w, low))
        is_leaf = go in shrapnels["Leaf"]
        cut = tinted(cut, lists["leafColor"] if is_leaf else sprite["color"])
        strip.paste(cut, (8 * i, 0))
        _, shrapnel = script(go, "lifeM")
        cells[go.path_id] = (
            f"Bit {{ rect: [{8 * i}.0, 0.0, {w}.0, {h}.0], half: {shrapnel['size'] / 2:.1f}, "
            f"life: {shrapnel['lifeM']:.1f}, gravity: {500 * shrapnel['gravityM']:.1f}, "
            f"spin: {shrapnel['rotationSpeedMultiplier']:.1f} }}"
        )
    arms = [
        f"Self::{bits} => &[{', '.join(cells[go.path_id] for go in found)}],"
        for bits, found in shrapnels.items()
    ]

    trees = []
    for ptr in lists["trees"]:
        birds = [p[:3] for p in walk(R.resolve(theme, ptr)) if name(p[0]) == "Seagull"]
        trees.append(f"&[{', '.join(perch(*bird) for bird in birds)}],")
    consts += [
        "",
        "/// The seagulls of every tree of the jungle.",
        f"pub const TREE_GULLS: &[&[Perch]] = &[{' '.join(trees)}];",
    ]
    consts += towers()
    consts += mook_doors()
    consts += alarm_tower(theme)

    lines = [
        "// @generated by scripts/extract_decor.py - do not edit manually.",
        "",
        "use super::hanging_prefabs::Piece;",
        "",
        "/// A decoration of a level. Its cell is relative to the centre of its place.",
        "pub struct DecorDef {",
        "pub sheet: &'static str,",
        "pub cell: Piece,",
        "/// To the other side, and upside down.",
        "pub mirrored: [bool; 2],",
        "/// Away from the viewer. The units are at 0.",
        "pub depth: f32,",
        "/// `AnimatedTexture`: the frames, and how many of them are in a row of the sheet.",
        "pub frames: usize,",
        "pub in_row: usize,",
        "pub frame_time: f32,",
        "/// `flipXRandom`.",
        "pub flip: Option<Flip>,",
        "pub strip: Option<Strip>,",
        "/// The pictures that stay with it.",
        "pub layers: &'static [Layer],",
        "/// The seagulls on it with their depths.",
        "pub gulls: &'static [(Perch, f32)],",
        "/// `HideTerrain`: the columns and the rows of the back wall that it takes the place of.",
        "pub hides: [i32; 2],",
        "/// It falls with the block below it, with the one above, and with those beside.",
        "pub holds: [bool; 3],",
        "/// `isDamageable`.",
        "pub toughness: Option<Toughness>,",
        "pub scaffold: Option<Scaffold>,",
        "pub body: Option<Body>,",
        "/// What falls down when it loses its support.",
        "pub pieces: &'static [DecorPiece],",
        "}",
        "",
        "/// What most of the decorations have in common.",
        "const PLAIN: DecorDef = DecorDef {",
        "sheet: \"\",",
        "cell: Piece { rect: [0.0; 4], at: [0.0; 2] },",
        "depth: 0.0,",
        *(f"{field}: {value}," for field, value in PLAIN.items()),
        "};",
        "",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub enum Flip {",
        "Mirror,",
        "/// Not mirrored: it takes the next picture below in the sheet.",
        "Lower,",
        "}",
        "",
        "/// Which of the pictures in a row it takes.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub enum Strip {",
        "/// `RandomLowerLeftPixel`: any of so many.",
        "Random(i32),",
        "/// `SetLowerLeftBasedOnCollumn`: it goes on from cell to cell.",
        "Column(i32),",
        "/// `DoodadGrass`: the ends are the one before and the one after.",
        "Edges,",
        "}",
        "",
        "/// A picture of a decoration beside its first one.",
        "pub struct Layer {",
        "pub sheet: &'static str,",
        "pub cell: Piece,",
        "pub depth: f32,",
        "}",
        "",
        "pub struct Toughness {",
        "pub health: i32,",
        "/// Half of its size for the shots.",
        "pub half: [f32; 2],",
        "/// `damageDelay`: how long it takes no more damage.",
        "pub delay: f32,",
        "/// Its sheet after the first blow. Without one the first blow breaks it.",
        "pub damaged: Option<&'static str>,",
        "/// Its sheet for good. Without one it goes to pieces.",
        "pub skeleton: Option<&'static str>,",
        "pub is_leafy: bool,",
        "}",
        "",
        "/// `DoodadScaffolding`. Its size is in cells.",
        "pub struct Scaffold {",
        "pub cols: i32,",
        "pub rows: i32,",
        "/// A scaffold two cells above stands on it as well.",
        "pub is_tall: bool,",
        "/// `isHorizontalSupport`.",
        "pub holds_sides: bool,",
        "/// `offerRoofSupport`: the block on top hangs on it.",
        "pub holds_roof: bool,",
        "}",
        "",
        "/// An impaled mook. One can stand on him, and he slides down at the first step.",
        "pub struct Body {",
        "/// The first one of its frames, all in the same row.",
        "pub cell: Piece,",
        "pub frames: usize,",
        "pub frame_time: f32,",
        "/// Of the place to stand on.",
        "pub top: f32,",
        "pub half: f32,",
        "/// `SlideDownOnStep`: its speed, and what is left of it after a frame.",
        "pub slide: f32,",
        "pub drag: f32,",
        "pub flies: &'static [[f32; 2]],",
        "pub gull: Perch,",
        "}",
        "",
        "/// Where a seagull sits.",
        "pub struct Perch {",
        "pub at: [f32; 2],",
        "/// How much higher one who sits is drawn.",
        "pub lift: f32,",
        "/// `chanceToSpawn`.",
        "pub chance: f32,",
        "}",
        "",
        "/// `DoodadPiece`.",
        "pub struct DecorPiece {",
        "pub sheet: &'static str,",
        "/// Relative to the piece itself.",
        "pub cell: Piece,",
        "pub from: [f32; 2],",
        "/// Quarter turns to the left, after the picture is mirrored.",
        "pub turns: i32,",
        "pub mirrored: bool,",
        "pub size: f32,",
        "/// How long it shakes before it falls.",
        "pub delay: f32,",
        "/// `damageMooks`.",
        "pub stuns: bool,",
        "pub bits: Bits,",
        "}",
        "",
        "/// `MookDoor`.",
        "pub struct MookDoorDef {",
        "pub front: DecorDef,",
        "/// The room behind it.",
        "pub behind: DecorDef,",
        "/// `MookDoorSliding`.",
        "pub leaf: Option<DecorDef>,",
        "/// The sheets of the front and of the room when it is ruined.",
        "pub ruins: [&'static str; 2],",
        "}",
        "",
        "/// What flies away from a broken piece.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub enum Bits {",
        *(f"{bits}," for bits in shrapnels),
        "}",
        "",
        "/// `Shrapnel`: a cell of `decor/bits.rgba`.",
        "pub struct Bit {",
        "pub rect: [f32; 4],",
        "pub half: f32,",
        "/// `lifeM`.",
        "pub life: f32,",
        "pub gravity: f32,",
        "/// `rotationSpeedMultiplier`.",
        "pub spin: f32,",
        "}",
        "",
        "impl Bits {",
        "pub fn cells(self) -> &'static [Bit] {",
        "match self {",
        *arms,
        "}",
        "}",
        "}",
        *consts,
        "",
    ]
    for file, image in sheets.items():
        save_rgba(file, image)
    save_rgba("decor/bits.rgba", strip)
    RS_OUT.write_text("\n".join(lines), encoding="utf-8")
    print(f"Wrote {RS_OUT.relative_to(ROOT)} and {len(sheets) + 1} sheets to assets/local/decor")


if __name__ == "__main__":
    main()
