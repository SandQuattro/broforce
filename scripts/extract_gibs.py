#!/usr/bin/env python3
"""Extract what enemies (`TestVanDammeAnim.gibs`) and doodads fly apart into, and
what acid leaves of the units, into `src/assets/gib_prefabs.rs`, and the sheets of
their blood into `assets/local/vfx/`.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from extract_hanging import components, find_script, name, owner, piece, script, walk  # noqa: E402
from extract_level1_prefabs import ROOT, R, save_rgba  # noqa: E402

RS_OUT = ROOT / "src" / "assets" / "gib_prefabs.rs"
# The prefabs of the `GibHolder` and our names. `GibHolderBrute` is not here: the
# brute never flies apart (`canGib`).
HOLDERS = {
    "GibHolderBro": ("SOLDIER_GIBS", "Soldiers of every kind, dogs and the undead."),
    "GibHolderBigMook": ("HEAVY_GIBS", "`MookBigGuy` and `MookHellBoomer`."),
    "GibHolderBro Decapitation": ("SOLDIER_HEAD", "The head of a soldier."),
    "GibHolderBigMook Decapitation": ("BIG_HEAD", "The head of a `MookBigGuy`."),
    "GibHolderGrenadier Decapitation": ("GRENADIER_HEAD", "The head of a `MookGrenadier`."),
    "GibHolderMegaDog": ("MEGA_DOG_GIBS", "`MookDog` after a big meal."),
    "GibHolderXenomorph": ("XENOMORPH_GIBS", "`AlienXenomorph`."),
    "GibHolderFaceHugger": ("FACE_HUGGER_GIBS", "The small aliens."),
    "AlienEggGibHolder": ("EGG_GIBS", "`AlienEggBlock`."),
    "OpenedAlienEggGibHolder": ("OPEN_EGG_GIBS", "The egg after its alien has left it."),
    "OpenedAlienEggGibHolderOnSide": ("OPEN_EGG_RIGHT_GIBS", "The same, lying to the right."),
    "OpenedAlienEggGibHolderOnSide Flipped": (
        "OPEN_EGG_LEFT_GIBS",
        "The same, lying to the left.",
    ),
    "GibHolderSawBlade": ("SAW_BLADE_GIBS", "`SawBlade` and its holder."),
    "GibHolderSlidingDoor": ("DOOR_LEAF_GIBS", "`MookDoorSliding`."),
    "DoodadBeehive Gibs": ("BEEHIVE_GIBS", "`DoodadBeehive`."),
    "Torture cross X": ("CROSS_GIBS", "The cross of Hell."),
    "AssMouth Gib Holder": ("MOUTH_GIBS", "`AssMouthOrifice`."),
    "GibHolderSpikes": ("BONE_GIBS", "`ProctolSpike`."),
    "GibHolderHelicopter": ("HELICOPTER_GIBS", "`Helicopter`."),
}
# Its head holds a mirrored `GibHolder`.
WORM = "Hell MiniBoss BoneWorm"
# `TestVanDammeAnim.Melt` and `CreateSkeleton`: the fields of `EffectsController`
# with the puddle and the skeleton.
REMAINS = {
    "MELTED_SOLDIER": ("unitMeltingPrefab", "unitSkeletonPrefab", "Heroes and soldiers."),
    "MELTED_CORPSE": ("meltingCorpsePrefab", "corpseSkeletonPrefab", "Their bodies."),
    "MELTED_BIG_GUY": ("bigMookMeltingPrefab", "bigMookSkeletonPrefab", "`MookBigGuy`."),
    "MELTED_BIG_CORPSE": ("meltingBigMookCorpsePrefab", "deadBigMookSkeletonPrefab", "His body."),
    "MELTED_GRENADIER": ("acidMeltGrenadier", "grenadierSkeletonPrefab", "`MookGrenadier`."),
    "MELTED_DEAD_GRENADIER": (
        "meltingGrenadierCorpsePrefab",
        "deadGrenadierSkeletonPrefab",
        "His body.",
    ),
    "MELTED_DOG": ("acidMeltDog", "dogSkeletonPrefab", "`MookDog`."),
    "MELTED_DEAD_DOG": ("acidMeltDeadDog", "deadDogSkeletonPrefab", "His body."),
    "MELTED_MEGA_DOG": ("acidMeltBigDog", "bigDogSkeletonPrefab", "`MookDog` after a big meal."),
    "MELTED_DEAD_MEGA_DOG": ("acidMeltDeadBigDog", "deadBigDogSkeletonPrefab", "His body."),
    "MELTED_LOST_SOUL": (None, "lostSoulSkeletonPrefab", "`HellLostSoul`: he leaves no puddle."),
}
SHEETS = {
    "BloodGreen": "blood_drop_green",
    **{f"BloodSprayGush{n}": f"blood_gush_{n}" for n in (1, 2, 3)},
    **{f"BloodSprayGlob{n}": f"blood_glob_{n}" for n in (1, 2, 3)},
    **{f"BloodSplasSmall{n}": f"blood_splash_{n}" for n in (1, 2)},
    "BloodSplat Decal 12X12": "blood_splat",
    "AssMouth Gibs": "mouth_gibs",
    "SpikeGibs": "bone_gibs",
    "SpikeGibsRed": "bone_gibs_red",
    "SpikeGibGreen": "bone_gibs_green",
    "helicoptergibs": "helicopter_gibs",
    # `plumePuffParticleBlack1` and 2.
    "BlackSmokePuff3": "black_smoke_1",
    "BlackSmokePuff2": "black_smoke_2",
}


def part(go, x, y) -> str | None:
    _, gib = script(go, "lifeM")
    if not gib:
        return None
    return (
        f"GibPart {{ sprite: Piece {{ {piece(go, x, y)} }}, size: {gib['size']:.1f}, "
        f"life: {gib['lifeM']:.1f}, "
        f"shrinks: {str(bool(gib['shrink'])).lower()}, "
        f"bleeds: {str(bool(gib['hasBloodTrail'])).lower()} }}"
    )


def anchored(go, x, y) -> str:
    """`piece` with regard to `SpriteBase.anchor`: 4 is the centre, 7 the middle of
    the lower edge."""
    _, sprite = script(go, "anchor")
    return piece(go, x, y + {4: 0.0, 7: sprite["height"] / 2}[sprite["anchor"]])


def remains(effects, tree, puddle: str | None, skeleton: str) -> str:
    def root(field):
        prefab = R.resolve(effects, tree[field])
        return prefab if prefab.type.name == "GameObject" else owner(prefab)

    drawn = "None"
    if puddle:
        go, x, y, _ = next(w for w in walk(root(puddle)) if script(w[0], "frameRate")[1])
        frames = script(go, "frameRate")[1]["frames"]
        drawn = f"Some((Piece {{ {anchored(go, x, y)} }}, {frames}))"

    holder = root(skeleton)
    _, order = script(holder, "boneCollapseOrder")
    fallen = [R.resolve(holder, ptr) for ptr in order["boneCollapseOrder"]]
    fallen = [owner(gib).path_id if gib else None for gib in fallen]
    bones = []
    for go, x, y, _ in walk(holder):
        _, gib = script(go, "lifeM")
        if not gib:
            continue
        # `SkeletonGibs.Update`: a second, and one bone after another.
        falls = "None"
        if go.path_id in fallen:
            number = fallen.index(go.path_id) + 1
            falls = f"Some({1.0 + number * order['collapseInterval']:.2f})"
        placed = next(c for c in components(go) if c.type.name == "Transform").read_typetree()
        way, scale = placed["m_LocalRotation"], placed["m_LocalScale"]
        turns = round(2 * math.atan2(way["z"], way["w"]) / (math.pi / 2))
        # A picture upside down is a mirrored one after two turns.
        turns += 2 * (scale["y"] < 0)
        mirrored = scale["x"] * scale["y"] < 0
        bones.append(
            f"Bone {{ sprite: Piece {{ {anchored(go, x, y)} }}, turns: {turns % 4}, "
            f"mirrored: {str(mirrored).lower()}, spin: {gib['rI']:.1f}, falls: {falls} }}"
        )
    _, force = script(holder, "explosionForce")
    return (
        f"Remains {{ puddle: {drawn}, force: {force['explosionForce']:.1f}, "
        f"bones: &[{', '.join(bones)}] }}"
    )


def main() -> None:
    holders = {}
    for obj in R.env.objects:
        if obj.type.name == "Texture2D" and obj.peek_name() in SHEETS:
            image = obj.read().image.convert("RGBA")
            if obj.peek_name() == "BloodSplat Decal 12X12":
                # `_Cutoff` of its material.
                image.putalpha(image.getchannel("A").point(lambda a: a if a > 51 else 0))
            save_rgba(f"vfx/{SHEETS[obj.peek_name()]}.rgba", image)
        elif obj.type.name == "GameObject" and name(obj) in HOLDERS:
            holders[name(obj)] = [p for go, x, y, _ in walk(obj) if (p := part(go, x, y))]
        elif obj.type.name == "GameObject" and name(obj) == WORM:
            holder = next(go for go, *_ in walk(obj) if name(go) == "SandwormHeadGibHolder")
            holders[WORM] = [p for go, x, y, _ in walk(holder) if (p := part(go, x, -y))]

    lines = [
        "// @generated by scripts/extract_gibs.py - do not edit manually.",
        "",
        "use super::hanging_prefabs::Piece;",
        "",
        "/// A cell of the sheet of the enemy or the doodad; its centre is relative to",
        "/// his feet or to the centre of the doodad.",
        "pub struct GibPart {",
        "pub sprite: Piece,",
        "/// Its half size for the walls and the spread of its blood.",
        "pub size: f32,",
        "/// `lifeM`.",
        "pub life: f32,",
        "pub shrinks: bool,",
        "pub bleeds: bool,",
        "}",
    ]
    worm = ("WORM_HEAD_GIBS", "The head of the bone worm, relative to its joint.")
    for holder, (const, doc) in {**HOLDERS, WORM: worm}.items():
        parts = holders[holder]
        lines += [
            "",
            f"/// {doc}",
            f"pub const {const}: [GibPart; {len(parts)}] = [{', '.join(parts)}];",
        ]
    lines += [
        "",
        "/// What acid leaves of a unit, relative to his feet.",
        "pub struct Remains {",
        "/// The first frame, and the number of frames.",
        "pub puddle: Option<(Piece, usize)>,",
        "/// `GibHolder.explosionForce`.",
        "pub force: f32,",
        "pub bones: &'static [Bone],",
        "}",
        "",
        "pub struct Bone {",
        "pub sprite: Piece,",
        "/// Quarter turns to the left, after the picture is mirrored.",
        "pub turns: i32,",
        "pub mirrored: bool,",
        "/// Degrees per second.",
        "pub spin: f32,",
        "/// `boneCollapseOrder`: seconds up to its fall. Some stand for ever.",
        "pub falls: Option<f32>,",
        "}",
    ]
    effects, tree = find_script("unitMeltingPrefab")
    for const, (puddle, skeleton, doc) in REMAINS.items():
        what = remains(effects, tree, puddle, skeleton)
        lines += ["", f"/// {doc}", f"pub const {const}: Remains = {what};"]
    RS_OUT.write_text("\n".join([*lines, ""]), encoding="utf-8")
    print(f"Wrote {RS_OUT.relative_to(ROOT)} and {len(SHEETS)} sheets to assets/local/vfx")


if __name__ == "__main__":
    main()
