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
    "backgroundwindowsStone": ("STONE_WINDOWS", ALL, "`DoodadType.BackgroundWindowStone`."),
    # Both are the same, and so are those of the forest and the burning jungle.
    "treeBushesForeground": ("LONG_GRASS", ALL, "`DoodadType.TreeBushForeground`."),
    # The same in every theme.
    "backgroundwindowsFactory": (
        "FACTORY_WINDOWS",
        ALL,
        "`DoodadType.BackgroundWindowFactory`.",
    ),
}
# Those that the burning jungle and the forest have of their own. Their other lists are those of
# the jungle or of the City. The last one outdoors in the forest is a well that no level has.
BURNING_LISTS = {
    "indoorDoodads": ("BURNING_INDOOR", ALL, "`DoodadType.IndoorDoodad` of the burning jungle."),
    "treeBushes": ("BURNING_BUSHES", ALL, "`DoodadType.TreeBushes` of the burning jungle."),
    "pureEvilDecor": ("BURNING_EVIL", ALL, "`DoodadType.PureEvilDecor` of the burning jungle."),
}
FOREST_LISTS = {
    "outdoorDoodads": ("FOREST_OUTDOOR", slice(11), "`DoodadType.OutdoorDoodad` of the forest."),
    "indoorDoodads": ("FOREST_INDOOR", ALL, "`DoodadType.IndoorDoodad` of the forest."),
    "treeBushes": ("FOREST_BUSHES", ALL, "`DoodadType.TreeBushes` of the forest."),
}
# Those that Hell has of its own. Its bushes are those of the jungle.
HELL_LISTS = {
    "fenceDoodads": ("HELL_FENCES", ALL, "`DoodadType.Fence` of Hell."),
    "backgroundwindowsStone": (
        "HELL_WINDOWS",
        ALL,
        "`DoodadType.BackgroundWindowStone` of Hell.",
    ),
}
# Those that the City has of its own.
CITY_LISTS = {
    "outdoorDoodads": ("CITY_OUTDOOR", ALL, "`DoodadType.OutdoorDoodad` of the City."),
    "indoorDoodads": ("CITY_INDOOR", ALL, "`DoodadType.IndoorDoodad` of the City."),
    "fenceDoodads": ("CITY_FENCES", ALL, "`DoodadType.Fence` of the City."),
    # The other two are pools of sewage.
    "treeBushesForeground": ("CITY_GRASS", slice(2), "`DoodadType.TreeBushForeground` of the City."),
    # The same in every theme.
    "decorationAlienTerrain": ("WEBS", slice(9, 12, 2), "The webs of `DoodadType.AlienTerrainDecoration`."),
}
# Those that America (`Themeholder America`, White House) has of its own.
AMERICA_LISTS = {
    "outdoorDoodads": ("AMERICA_OUTDOOR", ALL, "`DoodadType.OutdoorDoodad` of America."),
    "indoorDoodads": ("AMERICA_INDOOR", ALL, "`DoodadType.IndoorDoodad` of America."),
    "fenceDoodads": ("AMERICA_FENCES", ALL, "`DoodadType.Fence` of America."),
}
# Those that Desert (`Themeholder Desert`, Muscle Temples) has of its own.
DESERT_LISTS = {
    "outdoorDoodads": ("DESERT_OUTDOOR", ALL, "`DoodadType.OutdoorDoodad` of Desert."),
    "indoorDoodads": ("DESERT_INDOOR", ALL, "`DoodadType.IndoorDoodad` of Desert."),
    "fenceDoodads": ("DESERT_FENCES", ALL, "`DoodadType.Fence` of Desert."),
    "scaffoldingBackgroundDoodads": (
        "DESERT_SCAFFOLDS_BEHIND",
        ALL,
        "`DoodadType.ScaffoldingBackground` of Desert.",
    ),
    "treeBushesForeground": ("DESERT_GRASS", ALL, "`DoodadType.TreeBushForeground` of Desert."),
}
# Those of `sharedObjectsReference`: they are the same everywhere.
SHARED_LISTS = {
    "backgroundwindowsVault": ("VAULT_WINDOWS", ALL, "`DoodadType.BackgroundWindowVault`."),
    "backgroundwindowsCity": ("CITY_WINDOWS", ALL, "`DoodadType.BackgroundWindowCity`."),
    # The first three and the last one are tents that no level has.
    "refugeeProps": ("REFUGEE_PROPS", slice(3, 39), "`DoodadType.RefugeeProps` from the third on."),
    "ventDoodads": ("VENTS", ALL, "`DoodadType.VentDoodad`."),
    "backgroundPiecesAlien": ("ALIEN_PIECES", ALL, "`DoodadType.BackgroundPiecesAlien`."),
    "backgroundTemple": ("TEMPLE_BACKGROUNDS", ALL, "`DoodadType.BackgroundTemple`."),
    "backgroundTrench": ("TRENCH_BACKGROUNDS", ALL, "`DoodadType.BackgroundTrench`."),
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
# The bits with paper among them.
PAPER = ("FileCabinet", "RubbishBin", "Cardboard")
# What a roof and a hut leave (`RoofBlock`).
ROOFS = {
    "Tiles": "blockRoof",
    "Planks": "blockPrefabHutScaffolding",
    "Thatch": "blockPrefabThatchRoof",
    "Tin": "blockPrefabFactoryRoof",
}
# `DoodadFloorGrating`, `CobWebDoodad` and `JigglySlimeDoodad`.
FITS = {
    "autoRotate": "Shaft",
    "rotateToFitCorner": "Corner",
    "useSpriteFrameToFitCorner": "Picture",
}
# `DoodadType` of the doodads that lose leaves: `TreeBushes`, `Tree`.
LEAFY = (13, 14)

# The layer of what is solid, that of the colliders on which one only stands, and that of
# the glass.
GROUND = 8
PLATFORM = 15
FRAGILE = 16

# What is no part of a doodad: its falling pieces, the lights of the night, the bubbles, what
# `GibHolder.Awake` hides, and the waterfalls of blood.
ALONE = ("damageMooks", "flickerRate", "animatedRestFrame", "rotateFrames", "splashFrameRate")

# The values of a `DecorDef` that most of them share.
PLAIN = {
    "mirrored": "[false, false]",
    "frames": "1",
    "in_row": "1",
    "frame_time": "1.0000",
    "flip": "None",
    "fits": "None",
    "strip": "None",
    "grass": "None",
    "layers": "&[]",
    "gulls": "&[]",
    "hides": "[0, 0]",
    "holds": "[true, false, false]",
    "toughness": "None",
    "scaffold": "None",
    "body": "None",
    "car": "None",
    "ledges": "&[]",
    "panes": "&[]",
    "pieces": "&[]",
    "gibs": "None",
}

# `GeneratePole`: a piece of the pole, and its foot.
POLE_PARTS = ("poleMid", "poleBase")
# `ZiplineFlip.Awake`: the cable leaves the post of a washing line on this side.
WASHING_ANCHOR = 7.0
# The shader of the cables shows nothing fainter.
FAINT = 0.2 * 255

sheets: dict[str, Image.Image] = {}
files: dict[tuple[str, int], str] = {}
leaves: dict[str, dict] = {}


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
    names = [name(owner(R.resolve(gib, ptr))) for ptr in tree["shrapnels"]]
    first = names[0]
    if first.startswith("Bamboo"):
        return "Bamboo"
    if "CardBoardBit1" in names:
        return "Cardboard"
    if "filecabinetBit1" in names:
        return "FileCabinet" if first.startswith("paperBit") else "RubbishBin"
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


def ledges(go, x: float = 0.0, y: float = 0.0, w: float = 1.0, h: float = 1.0):
    """Where one can stand on `go` and the active objects below it: the ends and the top."""
    transform, tree = part(go, "Transform")
    for box in components(go):
        found = box.read_typetree() if box.type.name == "BoxCollider" else {}
        if go.read_typetree()["m_Layer"] == PLATFORM and found.get("m_Enabled"):
            center, size = found["m_Center"], found["m_Size"]
            left, half = x + w * center["x"], abs(w) * size["x"] / 2
            top = y + h * (center["y"] + size["y"] / 2)
            yield f"[{left - half:.1f}, {left + half:.1f}, {top:.1f}]"
    for child in tree["m_Children"]:
        sub = R.resolve(transform, child)
        place, found = sub.read_typetree(), owner(sub)
        # The windscreens are steep.
        is_level = abs(place["m_LocalRotation"]["z"]) < 0.1
        if is_level and found.read_typetree()["m_IsActive"]:
            at, scale = place["m_LocalPosition"], place["m_LocalScale"]
            at = (x + w * at["x"], y + h * at["y"])
            yield from ledges(found, *at, w * scale["x"], h * scale["y"])


def pane(go, x: float, y: float, kind: int = FRAGILE) -> str | None:
    """What breaks on `go` as soon as it is touched: its left, lower, right, and upper edge."""
    found = (c for c in components(go) if c.type.name == "BoxCollider")
    box = next(found, None) if go.read_typetree()["m_Layer"] == kind else None
    if not box:
        return None
    tree = box.read_typetree()
    center, size = tree["m_Center"], tree["m_Size"]
    x, y = x + center["x"], y + center["y"]
    w, h = size["x"] / 2, size["y"] / 2
    return f"[{x - w:.1f}, {y - h:.1f}, {x + w:.1f}, {y + h:.1f}]"


def gibs(holder, ptr, bits: str, shrapnels: dict) -> str:
    """What flies out of a `GibHolder`: every picture once."""
    parts = [go for go, *_ in walk(owner(R.resolve(holder, ptr))) if script(go, "rotateFrames")[0]]
    parts = {tuple(script(go, "pixelDimensions")[1]["lowerLeftPixel"].values()): go for go in parts}
    shrapnels.setdefault(bits, list(parts.values()))
    return f"Bits::{bits}"


def fits(tree) -> str | None:
    found = (kind for field, kind in FITS.items() if tree and tree.get(field))
    return next((f"Fits::{kind}" for kind in found), None)


def holding(tree) -> list[bool]:
    return [tree[k] for k in ("attatchToTerrain", "attachToTopAsWell", "attachToSides")]


def told(root, values: dict[str, str]) -> str:
    fields = [f"{field}: {value}" for field, value in values.items() if value != PLAIN.get(field)]
    return f"// {name(root)}\nDecorDef {{ {', '.join(fields)}, ..PLAIN }}"


def slime(root, shrapnels: dict) -> str:
    """`JigglySlimeDoodad`: its picture is cut into rows."""
    doodad, tree = script(root, "startAmplitude")
    rows = [go for go, *_ in below(root, 0.0, 0.0, 0.0) if script(go, "pixelDimensions")[0]]
    looks = [script(go, "pixelDimensions")[1] for go in rows]
    left, w = looks[0]["lowerLeftPixel"]["x"], looks[0]["pixelDimensions"]["x"]
    low = max(look["lowerLeftPixel"]["y"] for look in looks)
    h = sum(look["pixelDimensions"]["y"] for look in looks)
    used = gibs(doodad, tree["gibHolderPrefab"], "Slime", shrapnels)

    def fullness(go) -> int:
        corner = script(go, "pixelDimensions")[1]["lowerLeftPixel"]
        x, y = int(corner["x"]), int(corner["y"])
        cell = sheets[sheet_of(go)].crop((x, y - 4, x + 8, y))
        return sum(cell.getchannel("A").tobytes())

    file = sheet_of(rows[0])
    # Seven of each make about as many as there are.
    shrapnels["Slime"] = sorted(shrapnels["Slime"], key=fullness, reverse=True)[:4]
    return told(
        root,
        {
            "sheet": text(file),
            "cell": f"Piece {{ rect: [{left:.1f}, {low - h:.1f}, {w:.1f}, {h:.1f}], at: [0.0, 0.0] }}",
            "depth": f"{DOODAD_DEPTH:.1f}",
            "fits": maybe(fits(tree)),
            "holds": f"[{', '.join(map(flag, holding(tree)))}]",
            "gibs": maybe(used),
        },
    )


def car(root, doodad, tree, side: float) -> str:
    """A `DoodadDestroyable` that falls. All but the wreck of the helicopter explode."""
    is_fragile = tree["willExplode"]
    if any(tree[key] != is_fragile for key in ("changeSpriteToShowDamage", "takeDamageOnFall")):
        raise RuntimeError(f"{name(root)}: damage of another kind")
    fields = ("collidersPristine", "collidersDamaged", "collidersDestroyed")
    groups = [R.resolve(doodad, tree[field]) for field in fields]
    every = list(ledges(root, w=side))
    # Those of the van are the same after every blow.
    looks = [list(ledges(group, w=side)) if group else every for group in groups]
    if None in groups and any(set(look) != set(every) for look in looks):
        raise RuntimeError(f"{name(root)}: its colliders change")
    looks = [f"&[{', '.join(dict.fromkeys(look))}]" for look in looks]
    return (
        f"CarDef {{ health: {tree['health']}, is_fragile: {flag(is_fragile)}, "
        f"half: [{tree['width'] / 2:.1f}, {tree['height'] / 2:.1f}], "
        f"ledges: [{', '.join(looks)}] }}"
    )


def strip(root) -> str | None:
    """How a doodad chooses its picture from those in a row."""
    if tree := script(root, "uVCollumns")[1]:
        return f"Strip::Random({tree['uVCollumns']})"
    if tree := script(root, "collumnsTiling")[1]:
        return f"Strip::Column({tree['collumnsTiling']})"
    return None


def grass(root, shrapnels: dict) -> tuple[str, str] | None:
    """`DoodadGrass` with its four blades, and its `GibHolder`."""
    if not script(root, "wobbleSprite")[0]:
        return None
    parts = [script(go, "grassColor") for go, *_ in walk(root) if script(go, "grassColor")[0]]
    if len(parts) < 2:
        return None
    bloody = ", ".join(text(sheet(doodad, tree["bloodyMaterial"])) for doodad, tree in parts)
    (backing, tree), (_, blade) = parts[:2]
    kind = "" if blade["CreateLeavesOnDeath"] else "Dry"
    # The leaves of `CreateLeafBurst` have the colour of the blades.
    leaves[f"{kind}GrassLeaf"] = blade["grassColor"]
    looks = (
        f"GrassDef {{ bloody: [{bloody}], is_leafy: {flag(blade['CreateLeavesOnDeath'])}, "
        f"leaf: Bits::{kind}GrassLeaf }}"
    )
    return looks, gibs(backing, tree["gibHolderPrefab"], f"{kind}Grass", shrapnels)


def layer(go, x: float, y: float, z: float) -> str:
    _, sprite = script(go, "pixelDimensions")
    file = sheet_of(go)
    return (
        f"Layer {{ sheet: {text(file)}, cell: Piece {{ {piece(go, x, y, sheets[file].height)} }}, "
        f"depth: {z + sprite['offset']['z']:.1f} }}"
    )


def decor(
    root,
    shrapnels: dict,
    x: float = 0.0,
    y: float = 0.0,
    z: float = 0.0,
    is_whole: bool = False,
    side: float = 1.0,
) -> str:
    """`is_whole`: together with the pictures and the seagulls below it. `side`: -1 for a car
    that is mirrored."""
    doodad, tree = script(root, "damageStateMaterial")
    _, sprite = script(root, "pixelDimensions")
    _, moves = script(root, "frameSpacingWidth")
    _, hides = script(root, "rows")
    toughness = flips = scaffold = wheels = scraps = None
    holds = [False] * 3
    pieces: list[str] = []
    if doodad:
        holds = holding(tree)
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
        # `RAYS` of `src/cars.rs`.
        if tree.get("crushUnitsAndTerrain") and tree["widthInBlocks"] == 4:
            wheels = car(root, doodad, tree, side)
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
        if fits(tree) == "Fits::Corner":
            scraps = gibs(doodad, tree["gibHolderPrefab"], "Web", shrapnels)
    looks_of_grass = grass(root, shrapnels)
    if looks_of_grass:
        looks_of_grass, scraps = looks_of_grass
    bag, trash = script(root, "trashSound")
    if bag:
        # The first blow and the first fall break it. `TrashBag.Start` moves it down.
        half = f"[{trash['size']:.1f}, {trash['size']:.1f}]"
        toughness = (
            f"Toughness {{ health: 1, half: {half}, delay: 0.0, damaged: None, skeleton: None, "
            f"is_leafy: false }}"
        )
        holds[0] = True
        scraps = gibs(bag, trash["gibHolder"], "Trash", shrapnels)
        y -= 3.0
    file = sheet_of(root)
    frames, pace, in_row = 1, 1.0, 1
    if moves:
        frames, pace = moves["frames"], moves["frameRate"]
        in_row = sheets[file].width // int(sprite["pixelDimensions"]["x"])
    layers, gulls = [], []
    glass = [pane(root, x, y)]
    dead = body(root)
    # `GeneratePole.Awake` hides the pieces of its pole.
    post, stakes = script(root, "poleMid")
    pieces_of_pole = [R.resolve(post, stakes[part]).path_id for part in POLE_PARTS] if post else []
    more = below(root, x, y, DOODAD_DEPTH + z) if is_whole and not dead else ()
    for go, left, up, away in more:
        _, look = script(go, "pixelDimensions")
        if not look or any(script(go, key)[0] for key in ALONE):
            continue
        if go.path_id in pieces_of_pole or is_transformer(go):
            continue
        if script(go, "chanceToSpawn")[0]:
            gulls.append(f"({perch(go, left, up)}, {away + look['offset']['z']:.1f})")
            continue
        layers.append(layer(go, left, up, away))
        glass.append(pane(go, left, up))
    panes = [f"({i}, {box})" for i, box in enumerate(glass) if box]
    values = {
        "sheet": text(file),
        "cell": f"Piece {{ {piece(root, x, y, sheets[file].height)} }}",
        "mirrored": f"[{flag(sprite['width'] * side < 0)}, {flag(sprite['height'] < 0)}]",
        "depth": f"{DOODAD_DEPTH + z + sprite['offset']['z']:.1f}",
        "frames": str(frames),
        "in_row": str(in_row),
        "frame_time": f"{pace:.4f}",
        "flip": maybe(flips),
        "fits": maybe(fits(tree)),
        "strip": maybe(strip(root)),
        "grass": maybe(looks_of_grass),
        "layers": f"&[{', '.join(layers)}]",
        "gulls": f"&[{', '.join(gulls)}]",
        "hides": f"[{hides['collumns']}, {hides['rows']}]" if hides else "[0, 0]",
        "holds": f"[{', '.join(map(flag, holds))}]",
        "toughness": maybe(toughness),
        "scaffold": maybe(scaffold),
        "body": maybe(dead),
        "car": maybe(wheels),
        "ledges": f"&[{', '.join(ledges(root) if is_whole and not (dead or wheels) else ())}]",
        "panes": f"&[{', '.join(panes)}]",
        "pieces": f"&[{', '.join(pieces)}]",
        "gibs": maybe(scraps),
    }
    return told(root, values)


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
        parts.append(decor(go, {}, x, y, place["m_LocalPosition"]["z"]))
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


def alien_door(theme, ptr) -> str:
    """One of `alienDoorPrefabs` (`DoodadType.AlienDoor`)."""
    root = root_of(theme, ptr)
    door, tree = script(root, "maxMookCount")
    parts = {}
    for go, x, y, _ in walk(root):
        if not script(go, "pixelDimensions")[0]:
            continue
        _, place = part(go, "Transform")
        # `MookDoor.Start` puts the door at depth 0.
        depth = place["m_LocalPosition"]["z"] - DOODAD_DEPTH if go is not root else -DOODAD_DEPTH
        parts[name(go)] = decor(go, {}, x, y, depth).split("\n", 1)[1]
    mook = name(owner(R.resolve(door, tree["mookPrefab"])))
    kind = {
        "ZAlienXenomorph": "0",
        "ZAlienMelter": "1",
        "ZAlienMosquito": "2",
    }[mook]
    hide = R.resolve(door, tree["hideOnCollapse"])
    show = R.resolve(door, tree["showOnCollapse"])
    middle = parts.get(name(hide)) if hide else None
    middle_collapsed = parts.get(name(show)) if show else None
    return (
        f"// {name(root)}\n"
        f"AlienDoorDef {{ front: {parts[name(root)]}, behind: {parts['Door Behind']}, "
        f"middle: {maybe(middle)}, middle_collapsed: {maybe(middle_collapsed)}, "
        f"kind: {kind}, "
        f"max_after_collapse: {tree['maxMookCountAfterCollapse']}, "
        f"max_on_collapse: {tree['maxMooksOnCollapse']}, "
        f"spawning_rate: {tree['spawningRate']:.1f}, "
        f"wobble_frames: {tree['wobbleFrames']}, "
        f"collapse_offset: {tree['collapseFrameCollumnOffset']}, "
        f"collapse_frames: {tree['collapseFrames']}, "
        f"suspicious: {flag(tree['mooksStartSuspicious'])} }}"
    )


def alien_doors(theme) -> list[str]:
    """`DoodadType.AlienDoor`: identical across all themes."""
    ptrs = theme.read_typetree()["alienDoorPrefabs"]
    rows = ",\n".join(alien_door(theme, ptr) for ptr in ptrs)
    return [
        "",
        "/// `DoodadType.AlienDoor`: Xenomorph, Melter, Mosquito Normal, and Mosquito Eternal.",
        f"pub const ALIEN_DOORS: [AlienDoorDef; {len(ptrs)}] = [\n{rows}\n];",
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


def alien_cage(theme, shrapnels: dict) -> list[str]:
    root = root_of(theme, theme.read_typetree()["blockPrefabAlienCage"])
    cage, tree = script(root, "openedAlienCage")
    rest = R.resolve(cage, tree["openedAlienCage"])
    gibs(rest, rest.read_typetree()["gibHolderPrefab"], "AlienCage", shrapnels)
    place = part(owner(rest), "Transform")[1]["m_LocalPosition"]
    # Without the comment with its name.
    look = decor(owner(rest), {}, place["x"], place["y"], place["z"]).split("\n", 1)[1]
    return [
        "",
        "/// `openedAlienCage` of an `AlienCage`. Its first frame is the whole cage.",
        f"pub const ALIEN_CAGE: DecorDef = {look};",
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
            if script(root, "startAmplitude")[0]:
                defs.append(slime(root, shrapnels))
                continue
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
            trash.append(layer(go, x, y, z))
    return [
        "",
        "/// `DoodadBloodPool` of the City, and its `floatingObjects`.",
        f"pub const SEWAGE: &str = {text(water)};",
        f"pub const FLOTSAM: &[Layer] = &[{', '.join(trash)}];",
    ]


def bit(drawn: list, cut: Image.Image, half: float, life: float, gravity: float, spin: float) -> str:
    """Puts a picture into `decor/bits.rgba`."""
    drawn.append(cut)
    return (
        f"Bit {{ rect: [{8 * (len(drawn) - 1)}.0, 0.0, {cut.width}.0, {cut.height}.0], half: {half:.1f}, "
        f"life: {life:.1f}, gravity: {gravity:.1f}, spin: {spin:.1f} }}"
    )


def shards(drawn: list) -> list[str]:
    """`CreateGlassShards`."""
    holder, emitters = find_script("particlesGlassShards")
    emitter = R.resolve(holder, emitters["particlesGlassShards"]).read_typetree()
    white = Image.new("RGBA", (8, 8), "white")
    sizes = range(int(emitter["minSize"]), int(emitter["maxSize"]) + 1)
    # They live for 3 to 5 seconds.
    return [bit(drawn, white.crop((0, 0, n, n)), n / 2, 1.6, 600.0, 0.0) for n in sizes]


def wire(drawn: list) -> list[str]:
    """`CreateBarbedWireParticles`."""
    holder, emitters = find_script("shinyMetalParticles1")
    rows = []
    # The dots live for 3 to 4.5 seconds, and the metal for 2 to 3.
    kinds = (("particlesDirtSmallerWhite", 0.8, 1.5), ("shinyMetalParticles1", 1.0, 1.0))
    for field, grey, life in (*kinds, ("shinyMetalParticles2", 1.0, 1.0)):
        found = R.resolve(holder, emitters[field])
        renderer, tree = part(owner(found), "ParticleRenderer")
        image = picture(renderer, tree["m_Materials"][0]).read().image.convert("RGBA")
        size = int(found.read_typetree()["maxSize"])
        cut = tinted(image.crop((0, 0, size, size)), dict.fromkeys("rgb", grey) | {"a": 1.0})
        rows.append(bit(drawn, cut, size / 2, life, 600.0, 0.0))
    return rows


def bloody_wire(city) -> list[str]:
    root = root_of(city, city.read_typetree()["fenceDoodads"][1])
    spikes, tree = script(root, "spikeTrapHeight")
    return [
        "",
        "/// The barbed wire that has cut the hero.",
        f"pub const BLOODY_WIRE: &str = {text(sheet(spikes, tree['bloodyMaterial']))};",
    ]


def rubble(drawn: list, theme, bits: str) -> dict[str, list[str]]:
    """`CreateDirtWhiteParticles` in the two colours of the boulders."""
    _, block = script(root_of(theme, theme.read_typetree()["boulders"][0]), "particleColor1")
    holder, emitters = find_script("particlesDirtSmallWhite")
    rows = []
    # The dots live for 1 to 2 seconds, and the dirt for 3 to 4.5.
    kinds = (("particlesDirtDots", 1, 2, 0.6), ("particlesDirtSmallWhite", 4, 4, 1.5))
    for field, tiles, size, life in kinds:
        emitter = owner(R.resolve(holder, emitters[field]))
        renderer, tree = part(emitter, "ParticleRenderer")
        image = picture(renderer, tree["m_Materials"][0]).read().image.convert("RGBA")
        side = image.width // tiles
        for i, color in enumerate(("particleColor1", "particleColor2")):
            cut = image.crop((i * side, 0, (i + 1) * side, side)) if tiles > 1 else image
            cut = tinted(cut.crop((0, 0, size, size)), block[color])
            rows.append(bit(drawn, cut, size / 2, life, 600.0, 0.0))
    return {bits: rows}


def skull_pile(hell) -> tuple[list[str], list]:
    """`Skull Pile` with its four heaps, and the kinds of its skulls."""
    root = root_of(hell, hell.read_typetree()["treeBushesForeground"][3])
    heaps, kinds, looks = [], [], []
    for go, x, y, z in below(root, 0.0, 0.0, DOODAD_DEPTH):
        _, sprite = script(go, "pixelDimensions")
        if not sprite:
            continue
        depth = z + sprite["offset"]["z"]
        if script(go, "skullShrapnel")[0]:
            heaps.append((f"Piece {{ {piece(go, x, y)} }}", depth, []))
            continue
        look = [sprite[key][axis] for key in ("lowerLeftPixel", "pixelDimensions") for axis in "xy"]
        if look not in looks:
            looks.append(look)
            kinds.append(go)
        scale = part(go, "Transform")[1]["m_LocalScale"]["x"]
        heaps[-1][2].append(
            f"HeapSkull {{ cell: Piece {{ {piece(go, x, y)} }}, "
            f"is_mirrored: {flag(scale < 0)}, bit: {looks.index(look)} }}"
        )
        sheet_name, above = sheet_of(go), depth
    rows = [
        f"Heap {{ cell: {cell}, depth: {depth:.1f}, skulls: &[{', '.join(skulls)}] }}"
        for cell, depth, skulls in heaps
    ]
    consts = [
        "",
        "/// `Skull Pile` of Hell: a heap for each of its cells.",
        f"pub const SKULL_PILE: &str = {text(sheet_name)};",
        f"pub const SKULL_HEAPS: &[Heap] = &[{', '.join(rows)}];",
        f"pub const HEAP_SKULL_DEPTH: f32 = {above:.1f};",
    ]
    return consts, kinds


def blood_fall(hell) -> list[str]:
    """`BloodWaterfallSource` of a window. On the left of its sheet is the stream, which
    repeats after 128 rows, on the right the `apex` with four rows for a pixel."""
    fine = 4
    root = root_of(hell, hell.read_typetree()["backgroundwindowsStone"][2])
    slices = []
    for go, x, y, z in below(root, 0.0, 0.0, DOODAD_DEPTH):
        fall = script(go, "splashFrameRate")[1]
        # The other one is the piece of the stream.
        if fall and not fall["m_Enabled"]:
            _, sprite = script(go, "pixelDimensions")
            low, high = sprite["lowerLeftPixel"]["y"], sprite["pixelDimensions"]["y"]
            slices.append((y, low, high, sprite["height"]))
            of_apex = go, x, z
    slices.sort(reverse=True)
    go, x, z = of_apex
    texture = sheet_of(go, picture).read().image.convert("RGBA")
    renderer, tree = part(go, "MeshRenderer")
    material = R.resolve(renderer, tree["m_Materials"][0]).read_typetree()
    offset = dict(material["m_SavedProperties"]["m_TexEnvs"])["_MainTex"]["m_Offset"]["y"]
    shift = offset * texture.height
    rows = []
    for _, low, high, tall in slices:
        count = int(tall * fine)
        rows += [low - high + high * (i + 0.5) / count - shift for i in range(count)]
    image = Image.new("RGBA", (32, len(rows)))
    for i, row in enumerate(rows):
        for left, line in ((0, i - shift), (16, row)):
            line = int(line // 1) % texture.height
            image.paste(texture.crop((0, line, 16, line + 1)), (left, i))
    file = "decor/blood_waterfall.rgba"
    sheets[file] = image
    middle = (slices[0][0] + slices[-1][0]) / 2
    cell = f"Piece {{ rect: [16.0, 0.0, 16.0, {len(rows)}.0], at: [{x:.2f}, {middle:.2f}] }}"
    return [
        "",
        "/// The `apex` of `Blood Waterfall Source 1` under the third of `HELL_WINDOWS`: four",
        "/// rows for a pixel. On its left is the stream, which repeats after 128 rows.",
        f"pub const BLOOD_FALL: Layer = Layer {{ sheet: {text(file)}, cell: {cell}, depth: {z:.1f} }};",
    ]


def cable(point, ptr) -> str:
    """`ZipLine`: its picture is the same all along."""
    line, tree = script(owner(R.resolve(point, ptr)), "zipSpeed")
    renderer, look = part(owner(line), "LineRenderer")
    texture = picture(line, tree["ziplineRightMaterial"])
    image = texture.read().image.convert("RGBA")
    rows = [y for y in range(image.height) if image.getpixel((0, y))[3] > FAINT]
    slug = re.sub(r"[^a-z0-9]+", "_", texture.peek_name().lower())
    file = f"decor/{slug}.rgba"
    sheets[file] = image.crop((0, rows[0], 1, rows[-1] + 1))
    width = look["m_Parameters"]["widthMultiplier"] * len(rows) / image.height
    # Those of the clothes are instantiated at depth 2.
    clothes = (owner(R.resolve(line, item)) for item in tree["hangingObjects"])
    clothes = ", ".join(layer(go, 0.0, 0.0, 2.0) for go in clothes)
    return (
        f"Cable {{ sheet: {text(file)}, width: {width:.2f}, speed: {tree['zipSpeed']:.1f}, "
        f"is_guts: {flag(tree['isGuts'])}, clothes: &[{clothes}] }}"
    )


def is_transformer(go) -> bool:
    """`TelephoneTransfomerBox`."""
    _, tree = script(go, "shootPlasmaBoltsOnGroundImpact")
    return bool(tree and tree["shootPlasmaBoltsOnGroundImpact"])


def transformer(root) -> str | None:
    """What hangs on a telephone pole."""
    for go, x, y, z in below(root, 0.0, 0.0, DOODAD_DEPTH):
        if is_transformer(go):
            _, tree = script(go, "willExplode")
            return (
                f"TransformerDef {{ look: {layer(go, x, y, z)}, health: {tree['health']}, "
                f"half: {tree['width'] / 2:.1f}, shell: {pane(go, 0.0, 0.0, GROUND)} }}"
            )
    return None


def zipline(root) -> str:
    """`ZiplinePoint` without its picture."""
    point, tree = script(root, "zipLinePrefab")
    pole = None
    if post := script(root, "poleMid")[0]:
        stakes = script(root, "poleMid")[1]
        parts = (R.resolve(post, stakes[part]) for part in POLE_PARTS)
        pole = f"[{', '.join(layer(go, 0.0, 0.0, DOODAD_DEPTH) for go in parts)}]"
    is_washing = tree["makeGroundAtSidesSteel"]
    x = WASHING_ANCHOR if is_washing else tree["anchorXOffet"]
    drop = f"{tree['flippedYOffet']:.1f}" if tree["flipEndPoint"] else None
    return (
        f"// {name(root)}\n"
        f"ZiplineDef {{ pole: {maybe(pole)}, anchor: [{x:.1f}, {tree['anchorYOffet']:.1f}], "
        f"flipped: {maybe(drop)}, is_telephone: {flag(tree['isTelephonePole'])}, "
        f"steel_below: {flag(tree['makeGroundUnderneathSteel'])}, is_washing: {flag(is_washing)}, "
        f"transformer: {maybe(transformer(root))}, "
        f"cable: {cable(point, tree['zipLinePrefab'])} }}"
    )


def ziplines(theme, const: str, whose: str) -> list[str]:
    """`DoodadType.Zipline`: the posts, and what they hold."""
    roots = [root_of(theme, ptr) for ptr in theme.read_typetree()["ziplineDoodads"]]
    posts = ",\n".join(decor(root, {}, is_whole=True) for root in roots)
    lines = ",\n".join(zipline(root) for root in roots)
    return [
        "",
        f"/// `DoodadType.Zipline`{whose}.",
        f"pub const {const}ZIPLINE_POSTS: &[DecorDef] = &[\n{posts}\n];",
        f"pub const {const}ZIPLINES: &[ZiplineDef] = &[\n{lines}\n];",
    ]


def helicopter_wreck(shared) -> list[str]:
    root = root_of(shared, shared.read_typetree()["tutorialObjects"][15])
    smoke = []
    for go, x, y, _ in walk(root):
        _, fire = script(go, "hellSmoke")
        if fire and fire["hellSmoke"]:
            at = f"[{x + fire['xOffset']:.2f}, {y + fire['yOffset']:.2f}]"
            smoke.append(f"({at}, {fire['frequency']:.3f}, {fire['fireZ']:.1f})")
    # Without the comment with its name.
    wreck = decor(root, {}).split("\n", 1)[1]
    return [
        "",
        "/// `Crashed Helicopter Doodad` of `DoodadType.TutorialObject`.",
        f"pub const HELICOPTER_WRECK: DecorDef = {wreck};",
        "/// Its smoke, the time between two puffs, and their depth.",
        f"pub const WRECK_SMOKE: &[([f32; 2], f32, f32)] = &[{', '.join(smoke)}];",
    ]


def tutorial_arrows(shared) -> list[str]:
    """`Tutorial Arrow Sign` prefabs (`DoodadType.TutorialObject`, vars 1..=12 and 21..=22)."""
    objs = shared.read_typetree()["tutorialObjects"]
    roots = [root_of(shared, ptr) for ptr in objs[1:13]]
    rows = ",\n".join(decor(root, {}) for root in roots)
    extra_roots = [root_of(shared, ptr) for ptr in objs[21:23]]
    extra_rows = ",\n".join(decor(root, {}) for root in extra_roots)
    return [
        "",
        "/// `Tutorial Arrow Sign` prefabs (`DoodadType.TutorialObject`, vars 1..=12).",
        f"pub const TUTORIAL_ARROWS: &[DecorDef] = &[\n{rows}\n];",
        "",
        "/// Diagonal `Tutorial Arrow Sign` prefabs (`DoodadType.TutorialObject`, vars 21..=22).",
        f"pub const TUTORIAL_ARROWS_DIAGONAL: &[DecorDef] = &[\n{extra_rows}\n];",
    ]


def ashes_car() -> list[str]:
    """What falls out of the portal to Hell together with Ash."""
    portal, tree = find_script("ashesCar")
    root = root_of(portal, tree["ashesCar"])
    # It is no child of the level, as all the other cars are.
    look = decor(root, {}, z=-DOODAD_DEPTH, side=-1.0).split("\n", 1)[1]
    return [
        "",
        "/// `HeroLevelEnterPortal.ashesCar`, which looks to the other side.",
        f"pub const ASHES_CAR: DecorDef = {look};",
    ]


def tree_gulls(theme) -> tuple[str, object]:
    """The seagulls in every tree of a theme, and one of them."""
    trees = []
    for ptr in theme.read_typetree()["trees"]:
        birds = [p[:3] for p in walk(R.resolve(theme, ptr)) if name(p[0]) == "Seagull"]
        trees.append(f"&[{', '.join(perch(*bird) for bird in birds)}],")
    return f"&[{' '.join(trees)}]", birds[0][0]


def grains(drawn: list, field: str) -> list[str]:
    """Particles of 2 to 8 pixels, which live for 2.5 to 4.5 seconds."""
    holder, emitters = find_script(field)
    found = R.resolve(holder, emitters[field])
    renderer, tree = part(owner(found), "ParticleRenderer")
    image = picture(renderer, tree["m_Materials"][0]).read().image.convert("RGBA")
    size = int(found.read_typetree()["maxSize"])
    return [bit(drawn, image.crop((0, 0, size, size)), size / 2, 1.5, 600.0, 0.0)]


def flesh(drawn: list) -> list[str]:
    """`CreateFleshParticles`: two dots between `fleshColor1` and `fleshColor2`, and
    the bits."""
    white = Image.new("RGBA", (2, 2), "white")
    colour = {"r": 0.36, "g": 0.245, "b": 0.275, "a": 1.0}
    dots = (tinted(white.crop((0, 0, n, n)), colour) for n in (1, 2))
    rows = [bit(drawn, dot, dot.width / 2, 0.75, 600.0, 0.0) for dot in dots]
    for kind in ("Medium1", "Small1", "Small2", "Small3"):
        rows += grains(drawn, f"particlesFlesh{kind}")
    return rows


def of_hell() -> dict[str, list]:
    """`skullsGibs` of `SkullsBlock`, and the shrapnel of `SmallCageBlock`."""
    shared, refs = find_script("skullsBlock")
    block, tree = script(root_of(shared, refs["skullsBlock"]), "skullsGibs")
    skulls = walk(root_of(block, tree["skullsGibs"][0]))
    hell = find_themeholder(THEMEHOLDERS["hell"])
    cage, tree = script(root_of(hell, hell.read_typetree()["smallCage"]), "shrapnelBitPrefab3")
    kinds = ("shrapnelPrefab", "shrapnelBitPrefab", "shrapnelBitPrefab3")
    return {
        # They are all the same.
        "Skull": [next(go for go, *_ in skulls if script(go, "lifeM")[0])],
        "Metal": [root_of(cage, tree[kind]) for kind in kinds],
    }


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
    consts += bloody_wire(city)
    shared = find_script("cityBackgroundProps")[0]
    consts += listed(shared, SHARED_LISTS, shrapnels)
    hell = find_themeholder(THEMEHOLDERS["hell"])
    consts += listed(hell, HELL_LISTS, shrapnels)
    for whose, names in (
        ("burning_jungle", BURNING_LISTS),
        ("forest", FOREST_LISTS),
        ("america", AMERICA_LISTS),
        ("desert", DESERT_LISTS),
    ):
        consts += listed(find_themeholder(THEMEHOLDERS[whose]), names, shrapnels)
    pile, pile_skulls = skull_pile(hell)
    consts += pile
    consts += blood_fall(hell)
    consts += helicopter_wreck(shared)
    consts += tutorial_arrows(shared)
    consts += ashes_car()
    consts += ziplines(theme, "", "")
    consts += ziplines(hell, "HELL_", " of Hell")

    consts += poles(shrapnels)
    consts += alien_cage(theme, shrapnels)

    effects, tree = find_script("leaf1Prefab")
    shrapnels["Leaf"] = [root_of(effects, tree[f"leaf{i}Prefab"]) for i in (1, 2)]
    shrapnels["Glass"] = shrapnels["Pot"]
    for bits, field in ROOFS.items():
        block, tree = script(root_of(theme, lists[field]), "collapseHealthPoint")
        kinds = ("shrapnelPrefab", "shrapnelBitPrefab", "shrapnelBitPrefab3")
        shrapnels[bits] = [root_of(block, tree[kind]) for kind in kinds]
    for bits, i in (("BlueMetal", 16), ("RedMetal", 17)):
        container = root_of(city, city.read_typetree()["indoorDoodads"][i])
        block, tree = script(container, "shrapnelPrefab3")
        shrapnels[bits] = [root_of(block, tree[f"shrapnelPrefab{n}"]) for n in (1, 2, 3)]
    drawn = []

    def cut_out(go, tint: dict | None = None) -> str:
        _, sprite = script(go, "pixelDimensions")
        corner, size = sprite["lowerLeftPixel"], sprite["pixelDimensions"]
        left, w, h = int(corner["x"]), int(size["x"]), int(size["y"])
        low = int(corner["y"])
        image = sheet_of(go, picture).read().image.convert("RGBA")
        cut = image.crop((left, low - h, left + w, low))
        if go in shrapnels["Leaf"]:
            tint = tint or lists["leafColor"]
        cut = tinted(cut, tint or sprite["color"])
        _, tree = script(go, "lifeM")
        fall, spin = 500 * tree["gravityM"], tree["rotationSpeedMultiplier"]
        return bit(drawn, cut, tree["size"] / 2, tree["lifeM"], fall, spin)

    # The new ones come last, for the strip is shared with older builds.
    late = {bits: shrapnels.pop(bits) for bits in ("Trash", "Web", "Slime")}
    paper = {bits: shrapnels.pop(bits) for bits in PAPER}
    tufts = {bits: shrapnels.pop(bits) for bits in ("Grass", "DryGrass")}
    scraps = shrapnels.pop("AlienCage")
    parts = {go.path_id: go for found in shrapnels.values() for go in found}
    cells = {path_id: cut_out(go) for path_id, go in parts.items()}
    found = {bits: [cells[go.path_id] for go in found] for bits, found in shrapnels.items()}
    found |= rubble(drawn, theme, "Rubble")
    found |= rubble(drawn, hell, "HellRubble")
    found["Shards"] = shards(drawn)
    found["Wire"] = wire(drawn)
    late |= of_hell()
    found |= {bits: [cut_out(go) for go in gibs] for bits, gibs in late.items()}
    # The larger bits of `CreateBoneParticles`.
    found["SmallBone"] = grains(drawn, "particlesBoneSmall")
    found["HeapSkull"] = [cut_out(go) for go in pile_skulls]
    # `CreateAlienParticles`.
    found["AlienDirt"] = grains(drawn, "particlesAlienEarthDots")
    found["Flesh"] = flesh(drawn)
    parts = {go.path_id: go for gibs in paper.values() for go in gibs}
    cells = {path_id: cut_out(go) for path_id, go in parts.items()}
    found |= {bits: [cells[go.path_id] for go in gibs] for bits, gibs in paper.items()}
    found |= {bits: [cut_out(go) for go in gibs] for bits, gibs in tufts.items()}
    for bits, tint in leaves.items():
        found[bits] = [cut_out(go, tint) for go in shrapnels["Leaf"]]
    found["AlienCage"] = [cut_out(go) for go in scraps]
    strip = Image.new("RGBA", (8 * len(drawn), max(cut.height for cut in drawn)))
    for i, cut in enumerate(drawn):
        strip.paste(cut, (8 * i, 0))
    arms = [f"Self::{bits} => &[{', '.join(rows)}]," for bits, rows in found.items()]

    consts += [
        "",
        "/// The seagulls of every tree of the jungle.",
        f"pub const TREE_GULLS: &[&[Perch]] = {tree_gulls(theme)[0]};",
    ]
    hell_gulls, gull = tree_gulls(hell)
    consts += [
        "",
        "/// The seagulls of every tree of Hell.",
        f"pub const HELL_TREE_GULLS: &[&[Perch]] = {hell_gulls};",
        f"pub const HELL_GULL: &str = {text(sheet_of(gull))};",
    ]
    consts += towers()
    consts += mook_doors()
    consts += alien_doors(theme)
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
        "pub fits: Option<Fits>,",
        "pub strip: Option<Strip>,",
        "pub grass: Option<GrassDef>,",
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
        "pub car: Option<CarDef>,",
        "/// Where one can stand on it: the left and the right end, and the top.",
        "pub ledges: &'static [[f32; 3]],",
        "/// Its glass (`DoodadDestroyable`): which of the pictures it is, the first one or a layer,",
        "/// and the left, the lower, the right, and the upper edge.",
        "pub panes: &'static [(usize, [f32; 4])],",
        "/// What falls down when it loses its support.",
        "pub pieces: &'static [DecorPiece],",
        "/// `GibHolder`: what flies out of it.",
        "pub gibs: Option<Bits>,",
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
        "/// How it finds its place among the blocks.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub enum Fits {",
        "/// `autoRotate`: it turns to the shaft that it closes.",
        "Shaft,",
        "/// `rotateToFitCorner`: it turns to the corner.",
        "Corner,",
        "/// `useSpriteFrameToFitCorner`: it has a picture for every corner.",
        "Picture,",
        "}",
        "",
        "/// Which of the pictures in a row it takes.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub enum Strip {",
        "/// `RandomLowerLeftPixel`: any of so many.",
        "Random(i32),",
        "/// `SetLowerLeftBasedOnCollumn`: it goes on from cell to cell.",
        "Column(i32),",
        "}",
        "",
        "/// `DoodadGrass`: its layers are the four blades.",
        "pub struct GrassDef {",
        "/// The sheets of the backing and of the blades when they are bloody.",
        "pub bloody: [&'static str; 5],",
        "/// `CreateLeavesOnDeath` of the blades.",
        "pub is_leafy: bool,",
        "/// The leaves in the colour of the blades.",
        "pub leaf: Bits,",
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
        "/// `DoodadDestroyable`: a car. Its looks are side by side in the sheet: whole, damaged,",
        "/// and the wreck.",
        "pub struct CarDef {",
        "pub health: i32,",
        "/// Blows change its look, a hard fall wrecks it, and then it explodes.",
        "pub is_fragile: bool,",
        "/// Half of its size for the shots.",
        "pub half: [f32; 2],",
        "/// The ledges of every look.",
        "pub ledges: [&'static [[f32; 3]]; 3],",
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
        "/// `DoodadType.AlienDoor`: a `MookDoor` that wobbles and bursts open when a hero nears.",
        "pub struct AlienDoorDef {",
        "pub front: DecorDef,",
        "pub behind: DecorDef,",
        "/// `hideOnCollapse`: middle layer shown before collapse.",
        "pub middle: Option<DecorDef>,",
        "/// `showOnCollapse`: middle layer shown after collapse.",
        "pub middle_collapsed: Option<DecorDef>,",
        "/// 0 = Xenomorph, 1 = Melter, 2 = Mosquito.",
        "pub kind: u8,",
        "pub max_after_collapse: usize,",
        "pub max_on_collapse: usize,",
        "pub spawning_rate: f32,",
        "pub wobble_frames: usize,",
        "pub collapse_offset: usize,",
        "pub collapse_frames: usize,",
        "pub suspicious: bool,",
        "}",
        "",
        "/// `DoodadSkullPile`: a heap of bones with skulls on it.",
        "pub struct Heap {",
        "pub cell: Piece,",
        "pub depth: f32,",
        "pub skulls: &'static [HeapSkull],",
        "}",
        "",
        "pub struct HeapSkull {",
        "pub cell: Piece,",
        "pub is_mirrored: bool,",
        "/// Which of `Bits::HeapSkull` it is when it flies.",
        "pub bit: usize,",
        "}",
        "",
        "/// `ZiplinePoint`: what is below a post, and the cable that it holds.",
        "pub struct ZiplineDef {",
        "/// `GeneratePole`: a piece of the pole, 16 px high, and its foot.",
        "pub pole: Option<[Layer; 2]>,",
        "/// Where the cable leaves the post: so far towards the other one, and so high.",
        "pub anchor: [f32; 2],",
        "/// `flipEndPoint`: the lower one is mirrored, and holds the cable so much higher.",
        "pub flipped: Option<f32>,",
        "/// `isTelephonePole`: it throws the hero up at its end.",
        "pub is_telephone: bool,",
        "/// The block below it turns to steel when it breaks.",
        "pub steel_below: bool,",
        "/// It hangs on a wall, and turns to it. Those beside it turn to steel.",
        "pub is_washing: bool,",
        "pub transformer: Option<TransformerDef>,",
        "pub cable: Cable,",
        "}",
        "",
        "/// `TelephoneTransfomerBox` on a `DoodadDestroyable`.",
        "pub struct TransformerDef {",
        "/// The damaged look and the dead one are to its right.",
        "pub look: Layer,",
        "pub health: i32,",
        "/// Half of its `width`.",
        "pub half: f32,",
        "/// Its collider from the middle of its picture: the left, the lower, the right, and",
        "/// the upper edge.",
        "pub shell: [f32; 4],",
        "}",
        "",
        "/// `ZipLine`.",
        "pub struct Cable {",
        "pub sheet: &'static str,",
        "pub width: f32,",
        "/// How fast the hero slides down.",
        "pub speed: f32,",
        "pub is_guts: bool,",
        "/// `hangingObjects`.",
        "pub clothes: &'static [Layer],",
        "}",
        "",
        "/// What flies away from a broken piece.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub enum Bits {",
        *(f"{bits}," for bits in found),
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
