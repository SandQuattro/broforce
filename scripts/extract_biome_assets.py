#!/usr/bin/env python3
"""
Extracts authentic multi-biome backgrounds (City, BurningJungle, Forest, Hell),
biome-specific terrain tiles (City, Hell, Alien), and Alien/Hell enemy sheets
from `/Applications/Broforce.app` into gitignored `assets/local/biomes/`.

Reuses the exact Unity prefab composition pipeline from
`scripts/extract_level1_prefabs.py` without touching `level1_prefabs.rs` or
`Level1a` outputs so Mission 1 stays 100% byte-for-byte intact.

Usage:
    uv run --with UnityPy --with Pillow python3 scripts/extract_biome_assets.py
"""

from __future__ import annotations

import math
import struct
from pathlib import Path

from PIL import Image, ImageChops, ImageOps
from UnityPy.helpers.MeshHelper import MeshHandler

import extract_level1_prefabs as el1
from extract_hanging import components, find_script, owner, script

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "local" / "biomes"

THEMEHOLDERS = {
    "city": el1.THEMEHOLDER_CITY,
    "burning_jungle": 5537550319809204922,
    "forest": -3043908484749651337,
    "hell": el1.THEMEHOLDER_HELL,
    "america": -3191530389694883849,
    "desert": 4260694815870881765,
}

# `Map.PlaceDoodad`: the depth of a doodad.
PROP_DEPTH = 5.0

BG_FIELDS = [
    ("parallaxClouds", "parallax_clouds"),
    ("parallax1", "parallax1"),
    ("parallax2", "parallax2"),
    ("parallax3", "parallax3"),
    ("parallaxCloudDoodads", "clouds"),
    ("treesBackground", "trees_background"),
    ("treeBushesBackground", "tree_bushes_background"),
    ("foliageBackground", "foliage_background"),
    ("trees", "trees"),
]


def save_brga(path: Path, img: Image.Image) -> None:
    im = img.convert("RGBA")
    path.parent.mkdir(parents=True, exist_ok=True)
    header = struct.pack("<4sII", b"BRGA", im.width, im.height)
    path.write_bytes(header + im.tobytes())


def find_texture(name: str) -> Image.Image | None:
    for obj in el1.R.env.objects:
        if obj.type.name == "Texture2D":
            d = obj.read()
            if getattr(d, "m_Name", None) == name:
                try:
                    return d.image.convert("RGBA")
                except Exception:
                    return None
    return None


def find_themeholder(pid: int):
    for objs in el1.R.by_file.values():
        if pid in objs:
            return objs[pid]
    return None


def follow(comp, pointer):
    """The `GameObject` that a field of `comp` points at."""
    found = el1.R.resolve(comp, pointer)
    return found if found.type.name == "GameObject" else owner(found)


def city_props() -> list:
    """`cityBackgroundProps`: the crowds, houses, and palms behind the streets."""
    shared, tree = find_script("cityBackgroundProps")
    return [follow(shared, pointer) for pointer in tree["cityBackgroundProps"]]


def extract_city_props() -> list[str]:
    """Their lines of the manifest: the tag ends with the depth."""
    lines = []
    for i, root in enumerate(city_props()):
        [piece] = el1.collect_prefab(root)
        # Some are drawn smaller than their pictures.
        rel = f"biomes/city/bg/prop_{i}.rgba"
        save_brga(OUT.parent / rel, piece["crop"])
        px, py = el1.prefab_parallax(root)
        x, y = piece["minx"], piece["miny"]
        w, h = piece["maxx"] - x, piece["maxy"] - y
        depth = PROP_DEPTH + script(root, "pixelDimensions")[1]["offset"]["z"]
        lines.append(
            f"prop_{depth:.1f} {rel} {x:.1f} {y:.1f} {w:.1f} {h:.1f} {px:.3f} {py:.3f}"
        )
    return lines


# The backdrop of the caves: list and `DoodadType`. It is the same in every theme.
CAVES = {"caveParallax1": 60, "caveParallax2": 61, "caveParallax3": 62}


def extract_caves() -> int:
    """Their manifest: the tag holds the type, the variation, and the depth."""
    holder = find_themeholder(el1.THEMEHOLDER_JUNGLE)
    lists = holder.read_typetree()
    lines = []
    for field, dtype in CAVES.items():
        for i, pointer in enumerate(lists[field]):
            root = follow(holder, pointer)
            [piece] = el1.collect_prefab(root)
            tag = f"cave_{dtype}_{i}"
            rel = f"biomes/caves/bg/{tag}.rgba"
            save_brga(OUT.parent / rel, piece["crop"])
            px, py = el1.prefab_parallax(root)
            x, y = piece["minx"], piece["miny"]
            w, h = piece["maxx"] - x, piece["maxy"] - y
            depth = PROP_DEPTH + script(root, "pixelDimensions")[1]["offset"]["z"]
            lines.append(
                f"{tag}_{depth:.1f} {rel} {x:.1f} {y:.1f} {w:.1f} {h:.1f} {px:.3f} {py:.3f}"
            )
    manifest = OUT / "caves" / "bg" / "manifest.txt"
    manifest.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return len(lines)


# The fog that the levels of a theme have: list, `DoodadType`, and variations.
FOGS = {
    "burning_jungle": (("caveFog", 79, (0, 1, 2, 3, 4, 5)),),
    "hell": (("caveFog", 79, (2, 4, 5, 6, 8)), ("hellFog", 83, (4, 6, 7, 12))),
    "america": (("caveFog", 79, (1, 2, 8)),),
    "desert": (("desertFog", 102, tuple(range(13))),),
}
# `parallaxDecorations` of Hell with a `BackgroundChain` (`near`, `mid`).
CHAINS = (0, 1)
# `parallaxDecorations` of Hell with a `RainingDenizen`, and the pictures that the near
# one shows one after another (`AnimateDenizen`).
DENIZENS = {4: 1, 5: 1, 6: 3}


def fogs(slug: str):
    """The fog of a theme: the name, the depth, and the root of each piece."""
    for field, dtype, variations in FOGS.get(slug, ()):
        shared, tree = find_script(field)
        for i in variations:
            root = follow(shared, tree[field][i])
            depth = PROP_DEPTH + script(root, "pixelDimensions")[1]["offset"]["z"]
            yield f"fog_{dtype}_{i}", depth, root


def as_it_hangs(root, picture: Image.Image) -> Image.Image:
    """`collect_prefab` leaves out the scale of the root and `SpriteSM.color.a`."""
    transform = next(c for c in components(root) if c.type.name == "Transform")
    is_mirrored = transform.read_typetree()["m_LocalScale"]["x"] < 0
    out = ImageOps.mirror(picture) if is_mirrored else picture
    alpha = script(root, "pixelDimensions")[1].get("color", {}).get("a", 1.0)
    if alpha < 0.999:
        r, g, b, a = out.convert("RGBA").split()
        a = a.point(lambda v: int(round(v * alpha)))
        out = Image.merge("RGBA", (r, g, b, a))
    return out


def chains(holder):
    """`BackgroundChain` of Hell: anchor, link1, and link2 sprites."""
    for i in CHAINS:
        root = follow(holder, holder.read_typetree()["parallaxDecorations"][i])
        comp, chain = script(root, "link1")
        parts = (
            ("anchor", root, ("Link 1 Prefab", "Link 2 Prefab")),
            ("link1", follow(comp, chain["link1"]), ()),
            ("link2", follow(comp, chain["link2"]), ()),
        )
        for part, obj, skip in parts:
            depth = PROP_DEPTH + script(obj, "pixelDimensions")[1]["offset"]["z"]
            yield f"chain_{i}_{part}", root, obj, depth, skip


def denizens(holder):
    """The falling sinners of Hell: the name, the root, the child, and its pictures."""
    for i, frames in DENIZENS.items():
        root = follow(holder, holder.read_typetree()["parallaxDecorations"][i])
        comp, fall = script(root, "denizen1")
        for kind in (0, 1):
            child = follow(comp, fall[f"denizen{kind + 1}"])
            yield f"denizen_{i}_{kind}", root, child, frames


def denizen_strip(child, frames: int, textures: dict[str, Image.Image]) -> Image.Image:
    sprite = script(child, "pixelDimensions")[1]
    renderer = next(c for c in components(child) if c.type.name == "MeshRenderer")
    usual = el1.material_texture(renderer, renderer.read_typetree()["m_Materials"][0])
    atlas = textures.get(usual[1], usual[0])
    x, bottom = (int(sprite["lowerLeftPixel"][k]) for k in "xy")
    w, h = (int(sprite["pixelDimensions"][k]) for k in "xy")
    strip = Image.new("RGBA", (w * frames, h))
    for frame in range(frames):
        top = bottom - h - 16 * frame
        strip.paste(atlas.crop((x, top, x + w, top + h)), (w * frame, 0))
    return strip


def extract_sky_things(slug: str, holder) -> list[str]:
    """The lines of the manifest for the fog, chains, and falling sinners."""
    lines = []
    for tag, depth, root in fogs(slug):
        [piece] = el1.collect_prefab(root)
        rel = f"biomes/{slug}/bg/{tag}.rgba"
        save_brga(OUT.parent / rel, as_it_hangs(root, piece["crop"]))
        w, h = piece["maxx"] - piece["minx"], piece["maxy"] - piece["miny"]
        lines.append(
            f"{tag}_{depth:.1f} {rel} {-w / 2:.1f} {-h / 2:.1f} {w:.1f} {h:.1f} 0.000 0.000"
        )
    for tag, root, obj, depth, skip in chains(holder) if slug == "hell" else ():
        [piece] = el1.collect_prefab(obj, skip_names=skip)
        rel = f"biomes/{slug}/bg/{tag}.rgba"
        save_brga(OUT.parent / rel, piece["crop"])
        w, h = piece["maxx"] - piece["minx"], piece["maxy"] - piece["miny"]
        chain_tt = script(root, "link1")[1]
        px, py = float(chain_tt["parallaxXM"]), float(chain_tt["parallaxYM"])
        lines.append(
            f"{tag}_{depth:.1f} {rel} {-w / 2:.1f} {-h / 2:.1f} {w:.1f} {h:.1f} {px:.3f} {py:.3f}"
        )
    for tag, root, child, frames in denizens(holder) if slug == "hell" else ():
        strip = denizen_strip(child, frames, {})
        rel = f"biomes/{slug}/bg/{tag}.rgba"
        save_brga(OUT.parent / rel, strip)
        transform = next(c for c in components(child) if c.type.name == "Transform")
        at = transform.read_typetree()["m_LocalPosition"]
        w, h = strip.width // frames, strip.height
        depth = PROP_DEPTH + script(child, "pixelDimensions")[1]["offset"]["z"]
        px, py = el1.prefab_parallax(root)
        lines.append(
            f"{tag}_{depth:.1f} {rel} {at['x'] - w / 2:.1f} {at['y'] - h / 2:.1f}"
            f" {w:.1f} {h:.1f} {px:.3f} {py:.3f}"
        )
    return lines


def extract_theme_bg(
    slug: str,
    pid: int,
    tex_overrides: dict[str, Image.Image] | None = None,
) -> int:
    th = find_themeholder(pid)
    if th is None:
        raise RuntimeError(f"ThemeHolder {slug} (pid={pid}) not found")
    tt = th.read_typetree()

    # Temporarily patch material_texture when a biome swaps its parallax atlas
    # at runtime (e.g. BurningJungle swaps `parallax_Jungle_Daylight` ->
    # `parallax_Jungle_Burning`, which shares the exact 1024x1024 UV layout).
    orig_mat_tex = el1.material_texture
    if tex_overrides:

        def patched_mat_tex(owner, mat_ptr):
            res = orig_mat_tex(owner, mat_ptr)
            if res is not None:
                img, nm = res
                if nm in tex_overrides:
                    return tex_overrides[nm], nm
            return res

        el1.material_texture = patched_mat_tex

    manifest_lines: list[str] = []
    count = 0
    bg_dir = OUT / slug / "bg"
    try:
        # Sky (uses scaled composition just like Level1a).
        sky_root = el1.R.resolve(th, tt["sky"])
        if sky_root is not None:
            px, py = el1.prefab_parallax(sky_root)
            pieces = el1.collect_prefab(sky_root)
            res = el1.composite(pieces)
            if res is not None:
                img, ox, oy = res
                # Sky prefabs apply root Transform localScale in Unity (e.g. 2x/4x).
                s_go = sky_root
                if s_go.type.name != "GameObject":
                    s_go = el1.R.resolve(s_go, s_go.read_typetree().get("m_GameObject"))
                sx, sy = 1.0, 1.0
                if s_go is not None:
                    for c in el1.go_components(s_go):
                        if c.type.name == "Transform":
                            sc = c.read_typetree().get("m_LocalScale", {})
                            sx = abs(float(sc.get("x", 1.0)))
                            sy = abs(float(sc.get("y", 1.0)))
                            break
                rel = f"biomes/{slug}/bg/sky_0.rgba"
                save_brga(bg_dir / "sky_0.rgba", img)
                manifest_lines.append(
                    f"sky {rel} {ox * sx:.1f} {oy * sy:.1f} {img.width * sx:.1f} {img.height * sy:.1f} {px:.3f} {py:.3f}"
                )
                count += 1

        for fld, tag in BG_FIELDS:
            arr = tt.get(fld) or []
            for i, ptr in enumerate(arr):
                root = el1.R.resolve(th, ptr)
                if root is None:
                    continue
                skip = ("Seagull",) if fld == "trees" else ()
                pieces = el1.collect_prefab(root, skip_names=skip)
                res = el1.composite(pieces)
                if res is None:
                    continue
                img, ox, oy = res
                px, py = el1.prefab_parallax(root)
                fname = f"{tag}_{i}.rgba"
                rel = f"biomes/{slug}/bg/{fname}"
                save_brga(bg_dir / fname, img)
                manifest_lines.append(
                    f"{tag} {rel} {float(ox):.1f} {float(oy):.1f} {float(img.width):.1f} {float(img.height):.1f} {px:.3f} {py:.3f}"
                )
                count += 1
        extra = extract_sky_things(slug, th)
        manifest_lines += extra
        count += len(extra)
    finally:
        el1.material_texture = orig_mat_tex

    if slug == "city":
        props = extract_city_props()
        manifest_lines += props
        count += len(props)
    if slug == "desert":
        shared, tree = find_script("desertParallax")
        for field, prefix in (("desertParallax", "desert_parallax"), ("desertParallaxFiller", "desert_filler")):
            for i, pointer in enumerate(tree[field]):
                root = follow(shared, pointer)
                [piece] = el1.collect_prefab(root)
                rel = f"biomes/desert/bg/{prefix}_{i}.rgba"
                save_brga(OUT.parent / rel, piece["crop"])
                px, py = el1.prefab_parallax(root)
                x, y = piece["minx"], piece["miny"]
                w, h = piece["maxx"] - x, piece["maxy"] - y
                depth = PROP_DEPTH + script(root, "pixelDimensions")[1]["offset"]["z"]
                manifest_lines.append(
                    f"{prefix}_{depth:.1f} {rel} {x:.1f} {y:.1f} {w:.1f} {h:.1f} {px:.3f} {py:.3f}"
                )
                count += 1
    (bg_dir / "manifest.txt").write_text("\n".join(manifest_lines) + "\n", encoding="utf-8")
    return count


def crop_tile(tex: Image.Image, x: int, y: int, w: int = 16, h: int = 16) -> Image.Image:
    x = max(0, min(x, tex.width - w))
    y = max(0, min(y, tex.height - h))
    return tex.crop((x, y, x + w, y + h))


def find_opaque_16(tex: Image.Image, prefer_y: int = 0) -> Image.Image:
    """Find a clean, subtle, opaque 16x16 interior tile (avoiding bright skull/prop decor tiles)."""
    candidates = []
    for y in range(prefer_y, tex.height - 15, 16):
        for x in range(0, tex.width - 15, 16):
            tile = tex.crop((x, y, x + 16, y + 16))
            alpha = list(tile.getchannel("A").get_flattened_data())
            if min(alpha) <= 200:
                continue
            rgb = list(tile.get_flattened_data())
            uniq = len(set(rgb))
            if uniq < 3:
                continue
            lums = [0.3 * r + 0.6 * g + 0.1 * b for (r, g, b, _) in rgb]
            spread = max(lums) - min(lums)
            # Clean interior dirt/brick has gentle grain (spread ~15..65) rather
            # than stark white skull/bone decals (spread > 90).
            candidates.append((abs(spread - 35.0), -min(uniq, 16), tile))
    if candidates:
        candidates.sort(key=lambda item: (item[0], item[1]))
        return candidates[0][2]
    return crop_tile(tex, 0, 0, 16, 16)


def find_top_edge_16(tex: Image.Image) -> Image.Image:
    """Pick the first visible 16x16 surface/top tile from row 0..3."""
    for y in range(0, min(64, tex.height - 15), 16):
        for x in range(0, tex.width - 15, 16):
            tile = tex.crop((x, y, x + 16, y + 16))
            alpha = list(tile.getchannel("A").get_flattened_data())
            opaque = sum(1 for a in alpha if a > 180)
            if opaque >= 180:
                return tile
    return find_opaque_16(tex)


def extract_biome_tiles_and_enemies() -> int:
    count = 0
    tiles_dir = OUT / "tiles"
    enemies_dir = OUT / "enemies"

    # Authentic 16x16 tile crops directly from original Broforce biome atlases.
    tile_specs = [
        # Hell tiles
        ("hell_falling", "Hell FallingBlock", "top"),
        ("hell_spikes", "SpikesHellInfront", "top"),
        # Alien Hive tiles
        ("alien_dirt", "AlienDirt", "opaque"),
        ("alien_flesh", "Alien Flesh Block", "opaque"),
        ("alien_ladder", "Alien Ladder", "top"),
    ]
    for out_name, tex_name, mode in tile_specs:
        tex = find_texture(tex_name)
        if tex is None:
            print(f"  WARN: missing texture {tex_name!r}")
            continue
        tile = find_top_edge_16(tex) if mode == "top" else find_opaque_16(tex)
        save_brga(tiles_dir / f"{out_name}.rgba", tile)
        count += 1

    # Authentic full enemy animation sheets for Hell & Alien biomes.
    enemy_sheets = [
        ("mook_skinless", "mook2_anim_skinless"),
        ("mook_skinless_gun", "SkinnlessMook_gun_anim"),
        ("mook_undead", "mookUndead_anim"),
        ("mook_undead_gun", "mookundead_gun_anim"),
        # `decapitatedMaterial`.
        ("headless_trooper", "mook2_anim_decapitated"),
        ("headless_jetpack", "mook_Jetpack_anim_decapitated"),
        ("headless_bomber", "mookSuicide_Decapitated_anim"),
        ("headless_big_guy", "mookbig_anim Headless"),
        ("headless_hell_brute", "mookhellbig_anim Headless"),
        ("headless_grenadier", "mook_grenador2_headless"),
        ("headless_undead", "mookUndead2_anim"),
        # `MookDog.upgradedMaterial`.
        ("mega_dog", "mookDog_big_anim"),
        # `UndeadTrooper.undeadSelfRevivePrefab` and `HellDog.babyPrefab`.
        ("undead_revive_puff", "Undead Revive Warning Puff"),
        ("hell_dog", "mookHellDog_anim"),
        ("hell_dog_egg", "HellDogEgg"),
        ("hell_boomer", "mookHellBoomer_anim"),
        ("soul_catcher", "mookHellSoulCatcher_anim"),
        ("hell_brute", "mookhellbig_anim"),
        ("hell_brute_gun", "mookhellbig_gun_anim"),
        ("vomit", "Slime Vomit"),
        ("slime_drop", "Slime Drop"),
        # `slimeTrailPuffParticle1` and `2`, `slimeExplosionSmall`.
        ("slime_trail_1", "AcidPuffAnim"),
        ("slime_trail_2", "AcidPuffAnim2"),
        ("slime_pop", "ExplosionAcidBallSmall"),
        # `slimeExplosion`.
        ("slime_blast", "ExplosionAcidBallLarge"),
        # `slimeCoverPrefab` and `slimeCoverSidesPrefab` with their child.
        ("slime_cover", "SlimeCovering2"),
        ("slime_cover_side", "SlimeCovering2_Side"),
        ("slime_bite", "AcidEatingIn"),
        # `flameSheetBackgroundParticle1` to `4`.
        ("back_flame_1", "FlameParticleSheet1"),
        ("back_flame_2", "FlameParticleSheet2"),
        ("back_flame_3", "FlameParticleSheet3"),
        ("back_flame_4", "FlameParticleSheet4"),
        ("maggot", "MaggotAnim"),
        ("maggot_small", "MaggotAnim Small"),
        ("worm", "Worm_Anim_01"),
        ("pig", "pig_anim"),
        ("undead_bomber", "mookUndeadSuicide_anim"),
        ("warlock", "mookWarlock_anim"),
        ("warlock_spell", "WarlockPortalProjectile"),
        ("warlock_portal", "mookUndead_Portal_anim"),
        ("summon_magic", "SummonMagicParticle"),
        # `broCoveredInAcidMaterial` and `unitMeltingPrefab`.
        ("bro_in_acid", "Bro_Covered_In_Acid"),
        ("bro_melting", "Acid_Bro_Anim"),
        # `mookCoveredInAcidMaterial` and those of the other enemies.
        ("acid_trooper", "Acid_Mook_Anim"),
        ("acid_big_guy", "Acid_BigMook_Anim"),
        ("acid_grenadier", "Acid_mook_grenador2_anim"),
        ("acid_dog", "Acid_Dog_Anim"),
        ("acid_mega_dog", "Acid_Big_Dog_Anim"),
        ("acid_soul_catcher", "AcidmookHellBoomer_anim"),
        ("hell_lost_soul", "Hell_LostSoul_Anim"),
        # `Hell BoneWorm` and `Hell MiniBoss BoneWorm`.
        ("flame_worm_head", "flame_wurmface_anim"),
        ("flame_worm", "flame_wurm_sheet"),
        ("bone_worm_head", "BoneWorm_face_anim"),
        ("bone_worm", "BoneWorm_sheet"),
        ("bone_worm_1", "BoneWorm_sheet LukeWarm"),
        ("bone_worm_2", "BoneWorm_sheet Warm"),
        ("bone_worm_3", "BoneWorm_sheet Hot"),
        ("bone_worm_destroyed", "BoneWorm_sheet_Destroyed"),
        ("worm_fireball", "Fireball2"),
        ("alien_facehugger", "Face Hugger_anim"),
        ("alien_xenomorph", "alien_xenomorph_med_anim"),
        ("alien_brute", "Brute_Alien_Anim"),
        ("alien_melter", "Alien Melter Anim"),
        ("alien_mosquito", "Alien Mosquito Anim"),
        # `AlienEggBlock` and `AlienEggExplosive` with its `flashMaterial`.
        ("alien_egg", "alien_egg_anim 1"),
        ("alien_egg_explosive", "alien_egg_explosive_anim"),
        ("alien_egg_warning", "alien_egg_explosive_anim_warning"),
    ]
    for out_name, tex_name in enemy_sheets:
        tex = find_texture(tex_name)
        if tex is None:
            print(f"  WARN: missing enemy sheet {tex_name!r}")
            continue
        save_brga(enemies_dir / f"{out_name}.rgba", tex)
        count += 1

    portal_dir = OUT / "portal"
    extract_exit_portal(portal_dir)
    extract_sky_portal(portal_dir)

    # Interactive level gadgets, pilotable MookMech, Sandworm & Mammoth bosses.
    inter_dir = OUT / "interactive"
    interactive_textures = [
        ("mook_armoured", "ArmouredMook_Anim"),
        ("city_elevator", "CityElevator"),
        ("giant_elevator", "GiantElevator"),
        ("elevator_wires", "ElevatorWires"),
        ("up_bubble", "Bubble Up"),
        ("down_bubble", "Bubble Down"),
        ("alarm_pulse", "RedAlarmExplosion6"),
        ("alarm_bubble", "Bubble Alarm"),
        ("wall_of_guns", "WallOfGunsSimple"),
        ("wall_of_guns_destroyed", "WallOfGuns Destroiyed 2"),
        ("sandworm_face", "alien_wurmface_anim"),
        ("sandworm_body", "wurm_sheet"),
        ("brood_worm_head", "alien_Wurm_Facehugger_face_anim"),
        ("brood_worm_body", "alien_Wurm_Facehugger_sheet"),
        ("brood_worm_destroyed", "alien_Wurm_Facehugger_sheet_Destroyed"),
        ("sandworm_body_destroyed", "wurm_sheet Destroyed"),
        ("mammoth_tank", "mook_tank_mammoth_chassis"),
        # `DolphLundrenSoldier` (`DoodadType.Miniboss = 9`, variation 2).
        ("dolf_body", "Universal erk anim"),
        ("dolf_gun", "universal_jerk_gun_rocket_anim"),
        ("dolf_glow", "FlareRedLight"),
        # Remaining iconic campaign bosses (Goliath Mech, Alien Queen, Beefy Satan, Mega Satan)
        ("goliath_mech", "mechMook_turn_anim_new"),
        ("goliath_gun", "mechMook_chaingun_front_anim"),
        ("alien_queen_pristine", "AlienSlugBoss_Pristine"),
        ("alien_queen_damaged", "AlienSlugBoss_Damaged"),
        ("alien_queen_arm", "Alien_slugboss_arm_anime"),
        # `Elevator Stack Alien Heart` (`DoodadType.AlienBoss = 67`, variation 1)
        # and `activeTheme.alienTurrets` (`DoodadType.AlienTurrets = 65`, vars 1..4).
        ("alien_heart_elevator", "Alien Heart Elevator"),
        ("alien_heart_elevator_damaged", "Alien Heart Elevator Damaged"),
        ("alien_heart_bottom", "Alien_Heart_Anime_Bottom"),
        ("alien_heart_bottom_death", "Alien_Heart_Damage_Anime_Bottom"),
        ("alien_heart_pipes", "Heart_ForegroundPipes"),
        ("alien_hive_top", "Alien Hive Turret Top"),
        ("alien_hive_extra", "Alien Hive Extra"),
        ("alien_hive_downward", "Alien Hive Turret Downward"),
        ("alien_hive_extra_downward", "Alien Hive Extra Downward"),
        ("alien_mouth_large", "Alien Mouth Concertina Large"),
        ("alien_mouth_large_damaged", "Alien Mouth Concertina Large Damaged"),
        ("alien_mouth_small", "Alien Mouth Concertina Small"),
        ("alien_mouth_small_damaged", "Alien Mouth Concertina Small Damaged"),
        ("satan_stage1", "Satan Miniboss Stage1"),
        ("satan_stage2", "Satan Miniboss Stage2"),
        ("mega_satan_head", "SatanHead"),
        ("mega_satan_head_damaged", "SatanHead Damaged"),
        ("mega_satan_body", "SatanBody"),
        ("mega_satan_arms", "SatanArms"),
        ("satan_laser", "Laser Satan Ray"),
        # `SatanForceField`, and the mark of a `FireballBombardment`.
        ("field_pattern", "forceFieldPattern"),
        ("field_mask", "forceFieldMask"),
        ("field_fresnel", "forceFieldFresnel"),
        ("bombardment_cross", "Cross_Shape_Animated"),
        # `ShellBombardment`.
        ("heavy_shell", "Shell Heavy"),
        # `SawBlade`, its `GibHolderSawBlade`, and `DoodadBeehive` with its rope.
        ("saw_blade", "SawBlades"),
        ("saw_blade_hell", "SawBlades Hell"),
        ("saw_blade_broken", "SawBlades Broken"),
        ("beehive", "jungle_destructables"),
        ("beehive_rope", "jungle_Beehive_Rope"),
        ("bone_trap", "ProctolSpike"),
        # `MookMotorBike`, `MookDrillCarrier`, `MookBlimpAuto`, and `MookArtilleryTruck`.
        ("motorbike", "MookMotorBike"),
        ("artillery_truck", "Artillery_truck"),
        ("drill_carrier", "MookDrillCarrier"),
        ("drill_top", "MookDrillTop"),
        ("drill_top_bloody", "MookDrillTopBloody"),
        ("blimp", "mook_Blimp2"),
        ("blimp_balloon", "mook_Blimp Balloon"),
        # `Hell Turret - Single Up - Lost Soul`: the skull, the motor, and the wall.
        ("soul_turret", "ExperimentalRocketCannonBattery 1"),
        ("soul_turret_motor", "WallOfGunsMotor 1"),
        ("soul_turret_wall", "WallOfGuns Background 1"),
        # `Villager` and `TorturedVillager` of the City with their `MobileSwitch`.
        *(
            (f"villager{look}_{part}", f"CitizenDesert_{sheet}_anim-{look}")
            for look in (1, 3, 6, 7, 8, 9)
            for part, sheet in (("armed", "Armed"), ("unarmed", "Disarmed"), ("gun", "Gun"))
        ),
        ("villager_man_armed", "villagerArmed_anim"),
        ("villager_man_unarmed", "villagerDisarmed_anim"),
        ("villager_woman_armed", "GirlVillagerArmed_anim"),
        ("villager_woman_unarmed", "GirlVillagerDisarmed_anim"),
        ("villager_gun", "villagerGun_anim"),
        ("villager_gun_upgraded", "villagerGunUpgrade_anim"),
        ("villager_bullet_upgraded", "Bullet Friendly Villager Upgrade"),
        ("villager_hanging", "Villager Hanging"),
        ("villager_crucified", "Crucified_Vilager"),
        ("villager_heads", "VillagerHeadLooking"),
        ("villager_bubble", "Bubble Gun Villager"),
        ("promoted_bubble", "Promoted Bubble 2"),
        ("puff_ring", "DisappearPuffRing"),
        ("puff_disappear", "DisappearPuff"),
        # `AmmoBox Picup`, its `Ammo Full Bubble`, `AmmoBonus`, and Covert/Muscle Temple supply drops.
        ("ammo_box", "AmmoBox"),
        ("ammo_box_timeslow", "Ammobox Timeslow"),
        ("ammo_box_rccar", "Ammobox RCCar"),
        ("ammo_box_airstrike", "Ammobox Airstrike"),
        ("ammo_box_mechdrop", "Ammobox MechDrop"),
        ("ammo_box_pheromones", "Ammobox AlienPheromones"),
        ("ammo_box_steroids", "Ammobox Steroids"),
        ("grenade_pheromones", "Grenade Alien Pheromones"),
        ("crate_timeslow", "crateTimeCop"),
        ("crate_rccar", "crateRemoteControlCar"),
        ("crate_airstrike", "crateAirstrike"),
        ("crate_mechdrop", "crateMechDrop"),
        ("crate_pheromones", "crateAlienPheromones"),
        ("crate_steroids", "crateSteroids"),
        ("hud_airstrike", "BrodelWalker"),
        ("hud_rccar", "BronarJensen"),
        ("hud_timeslow", "TimeBroVanDammeAlternative"),
        ("hud_mechdrop", "MechDrop"),
        ("hud_pheromones", "Alien Pheromones"),
        ("hud_steroids", "Steroids"),
        ("golden_prize", "Golden Prize Rotate"),
        ("flex_power_icon", "Flex Power Icon"),
        ("golden_light", "Bullet Friendly Glow"),
        ("teleport_target", "Teleport Target"),
        ("ammo_full_bubble", "AmmoFullBubble"),
        ("ammo_bubble", "AmmoText1"),
        # Decorations of the burning jungle and of Hell: the noise of the heat haze,
        # `CreateHellPlumeParticle`, and `BoneTorch1` with `BoneTorch5`.
        ("heat_noise", "forceFieldDistort"),
        ("hell_smoke", "PitchBlackSmokePuff4"),
        ("bone_torches", "Hell PureEvil"),
        # `Hell Blood Pool` and `Torture cross X` with its `Denizen1` and seagulls.
        ("blood_pool", "BloodPool"),
        ("torture_devices", "Torture Devices"),
        ("denizen_tied", "Bondage Denizen"),
        ("denizen_heads", "Denizen Head Looking"),
        ("villager_denizen_armed", "DenizenArmed_anim"),
        ("villager_denizen_unarmed", "denizenDisarmed_anim"),
        ("villager_denizen_gun", "denizenGun_anim"),
        ("seagull", "SeaGull"),
        # `HellCrushingWall` (`DoodadType.Trap` var 6) and `Blood Altar` (`DoodadType.Switch` var 1).
        ("crushing_wall", "CrushingBlocks"),
        ("blood_altar_base", "Blood Altar Base_Blood_Anim"),
        ("blood_altar_skull", "AltarSkull"),
        ("blood_altar_progress", "AltarSkull_BloodRitual_Progress_Anim"),
        ("blood_altar_anim", "AltarSkull_Blood_Anim_long"),
        # `Vertical Boss Machine` (`ExperimentalTerrainBoss`, 54/0) & `Expendabros Boss Rail Vertical` (49/4).
        ("boss_rail_vertical", "BossRail Vertical"),
        ("boss_rail_circles", "Boss_RailCircles"),
        ("rail_boss_blocks", "FinalBoss_Temp"),
        ("rail_boss_blocks_destroyed", "FinalBossDestroyed_Temp"),
        ("rail_boss_sheathed", "sheathedBlock"),
        ("rail_boss_sheathed_destroyed", "sheathedBlock Destroyed"),
        ("rail_boss_rocket_battery", "ExperimentalRocketCannonBattery"),
        ("rail_boss_brovil_tv", "Brovil_TV_01"),
        ("rail_boss_screen", "televisions2"),
        # `Themeholder America`: cheering citizens, Bill Clinton, Secret Service agents, and Oval Office TV.
        *(
            (f"america_citizen_{i}", f"CitizenMERICA_Disarmed_anim-{i}")
            for i in range(1, 9)
        ),
        ("america_president", "PresidantMERICA_Clinton_anim"),
        ("america_agent", "Agent_Anim"),
        ("america_agent_gun", "Agent_Gun_Anim"),
        ("america_tv_screen", "America_TV"),
        ("oval_office_props", "OvalOfficeProps"),
    ]
    for out_name, tex_name in interactive_textures:
        tex = find_texture(tex_name)
        if tex is None:
            print(f"  WARN: missing interactive texture {tex_name!r}")
            continue
        save_brga(inter_dir / f"{out_name}.rgba", tex)
        count += 1
    extract_force_field(inter_dir)
    extract_stun_stars(inter_dir)
    extract_boss_tank(inter_dir)
    extract_body_flames(OUT.parent / "vfx")

    return count


BOSS_TANK_MB_PID = -8035259738534238943


def extract_boss_tank(out_dir: Path) -> None:
    """Rasterizes the `Boss/Boss_Tank` (GR666 / Swiss Army Tank) prefab meshes into
    seven 3-frame `[pristine | damaged | dead]` sprite strips (`center`, `left_side`,
    `right_side`, `left_cannon`, `right_cannon`, `tread_left`, `tread_right`)."""
    boss_mb = find_themeholder(BOSS_TANK_MB_PID)
    if boss_mb is None:
        print("  WARN: Boss_Tank prefab MonoBehaviour not found")
        return
    tt = boss_mb.read_typetree()
    root_go = el1.R.resolve(boss_mb, tt["m_GameObject"])

    tex_names = (
        "boss_tank",
        "boss_tank_Damaged",
        "boss_tank_Dead",
        "boss_tank_spritesheet",
        "boss_tank_spritesheet_Damaged",
        "boss_tank_spritesheet_Dead",
    )
    tex_map = {}
    for name in tex_names:
        img = find_texture(name)
        if img is None:
            print(f"  WARN: missing Boss_Tank texture {name!r}")
            return
        tex_map[name] = img

    def quat_z(q: dict) -> float:
        return 2.0 * math.atan2(float(q["z"]), float(q["w"]))

    # Extend cannon barrels to their open firing pose so the rotating cannon parts
    # show the full barrel length when sliding out of the hull.
    barrel_overrides = {
        "cannon_barrel_01_left_mesh": (12.0, -10.0),
        "cannon_barrel_02_left_mesh": (10.0, 3.0),
        "cannon_barrel_01_right_mesh": (12.0, -20.0),
        "cannon_barrel_02_right_mesh": (10.0, 3.0),
    }

    meshes: list[dict] = []
    pivots: dict[str, tuple[float, float]] = {}

    def walk(go, px: float, py: float, pz: float, rot: float, group: str) -> None:
        gt = go.read_typetree()
        name = gt["m_Name"]
        tr = mf = mr = None
        for ref in gt["m_Component"]:
            c = el1.R.resolve(go, ref["component"])
            if c is None:
                continue
            if c.type.name == "Transform":
                tr = c
            elif c.type.name == "MeshFilter":
                mf = c
            elif c.type.name == "MeshRenderer":
                mr = c
        ttr = tr.read_typetree()
        lp = ttr["m_LocalPosition"]
        lx, ly, lz = float(lp["x"]), float(lp["y"]), float(lp["z"])
        if name in barrel_overrides:
            lx, ly = barrel_overrides[name]
        lrot = quat_z(ttr["m_LocalRotation"])
        if name == "Boss_Tank":
            wx, wy, wz, wrot = 0.0, 0.0, 0.0, 0.0
        else:
            ca, sa = math.cos(rot), math.sin(rot)
            wx = px + lx * ca - ly * sa
            wy = py + lx * sa + ly * ca
            wz = pz + lz
            wrot = rot + lrot

        g = group
        if name == "left_side":
            g = "left_side"
        elif name == "cannon_left":
            g = "left_cannon"
        elif name == "right_side":
            g = "right_side"
        elif name == "cannon_right":
            g = "right_cannon"
        elif name == "tread_left_mesh":
            g = "tread_left"
        elif name == "tread_right_mesh":
            g = "tread_right"

        if name == "cannon_base_left_mesh":
            pivots["left_cannon"] = (wx, wy)
        elif name == "cannon_base_right_mesh":
            pivots["right_cannon"] = (wx, wy)

        if mf is not None and mr is not None:
            mesh = el1.R.resolve(mf, mf.read_typetree()["m_Mesh"])
            mat = el1.R.resolve(mr, mr.read_typetree()["m_Materials"][0])
            tex_name = None
            for pair in mat.read_typetree().get("m_SavedProperties", {}).get("m_TexEnvs", []):
                if pair[0] == "_MainTex":
                    to = el1.R.resolve(mat, pair[1]["m_Texture"])
                    if to is not None:
                        tex_name = to.read().m_Name
            mh = MeshHandler(mesh.read())
            mh.process()
            ca, sa = math.cos(wrot), math.sin(wrot)
            verts = [
                (wx + v[0] * ca - v[1] * sa, wy + v[0] * sa + v[1] * ca)
                for v in mh.m_Vertices
            ]
            tris = [t for part in mh.get_triangles() for t in part]
            meshes.append(
                {
                    "name": name,
                    "group": g,
                    "z": wz,
                    "tex": tex_name,
                    "verts": verts,
                    "uvs": mh.m_UV0,
                    "tris": tris,
                }
            )
        for ch in ttr.get("m_Children", []):
            ch_tr = el1.R.resolve(tr, ch)
            ch_go = el1.R.resolve(ch_tr, ch_tr.read_typetree()["m_GameObject"])
            walk(ch_go, wx, wy, wz, wrot, g)

    walk(root_go, 0.0, 0.0, 0.0, 0.0, "center")

    def rasterize(mlist: list[dict], bounds: tuple[int, int, int, int], suffix: str) -> Image.Image:
        minx, miny, maxx, maxy = bounds
        w, h = maxx - minx, maxy - miny
        canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        pxs = canvas.load()
        for m in sorted(mlist, key=lambda x: -x["z"]):
            tex = tex_map[m["tex"] + suffix]
            tw, th = tex.size
            tpx = tex.load()
            for i0, i1, i2 in m["tris"]:
                x0, y0 = m["verts"][i0]
                x1, y1 = m["verts"][i1]
                x2, y2 = m["verts"][i2]
                u0, v0 = m["uvs"][i0]
                u1, v1 = m["uvs"][i1]
                u2, v2 = m["uvs"][i2]
                denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2)
                if abs(denom) < 1e-6:
                    continue
                bx0 = max(minx, math.floor(min(x0, x1, x2)))
                bx1 = min(maxx - 1, math.ceil(max(x0, x1, x2)))
                by0 = max(miny, math.floor(min(y0, y1, y2)))
                by1 = min(maxy - 1, math.ceil(max(y0, y1, y2)))
                for iy in range(by0, by1 + 1):
                    py = iy + 0.5
                    cy = maxy - 1 - iy
                    for ix in range(bx0, bx1 + 1):
                        px = ix + 0.5
                        l0 = ((y1 - y2) * (px - x2) + (x2 - x1) * (py - y2)) / denom
                        l1 = ((y2 - y0) * (px - x2) + (x0 - x2) * (py - y2)) / denom
                        l2 = 1.0 - l0 - l1
                        if l0 >= -1e-4 and l1 >= -1e-4 and l2 >= -1e-4:
                            u = l0 * u0 + l1 * u1 + l2 * u2
                            v = l0 * v0 + l1 * v1 + l2 * v2
                            tx = min(tw - 1, max(0, int(math.floor(u * tw))))
                            ty = min(th - 1, max(0, int(math.floor((1.0 - v) * th))))
                            sr, sg, sb, sa = tpx[tx, ty]
                            if sa > 0:
                                cx = ix - minx
                                if sa == 255:
                                    pxs[cx, cy] = (sr, sg, sb, sa)
                                else:
                                    dr, dg, db, da = pxs[cx, cy]
                                    a_out = sa + da * (255 - sa) // 255
                                    if a_out > 0:
                                        pxs[cx, cy] = (
                                            (sr * sa + dr * da * (255 - sa) // 255) // a_out,
                                            (sg * sa + dg * da * (255 - sa) // 255) // a_out,
                                            (sb * sa + db * da * (255 - sa) // 255) // a_out,
                                            a_out,
                                        )
        return canvas

    parts = (
        "center",
        "left_side",
        "right_side",
        "left_cannon",
        "right_cannon",
        "tread_left",
        "tread_right",
    )
    for part in parts:
        sub = [m for m in meshes if m["group"] == part]
        all_x = [v[0] for m in sub for v in m["verts"]]
        all_y = [v[1] for m in sub for v in m["verts"]]
        if part in pivots:
            # Symmetrize around the cannon hinge pivot so rotating the sprite in Bevy
            # turns directly around `cannon_base_{left,right}_mesh`.
            px, py = pivots[part]
            rx = max(math.ceil(abs(x - px)) for x in all_x) + 1
            ry = max(math.ceil(abs(y - py)) for y in all_y) + 1
            bounds = (round(px) - rx, round(py) - ry, round(px) + rx, round(py) + ry)
        else:
            bounds = (
                math.floor(min(all_x)) - 1,
                math.floor(min(all_y)) - 1,
                math.ceil(max(all_x)) + 1,
                math.ceil(max(all_y)) + 1,
            )
        fw, fh = bounds[2] - bounds[0], bounds[3] - bounds[1]
        strip = Image.new("RGBA", (fw * 3, fh), (0, 0, 0, 0))
        for idx, suffix in enumerate(("", "_Damaged", "_Dead")):
            frame = rasterize(sub, bounds, suffix)
            strip.paste(frame, (idx * fw, 0))
        save_brga(out_dir / f"boss_tank_{part}.rgba", strip)
        cx = (bounds[0] + bounds[2]) * 0.5
        cy = (bounds[1] + bounds[3]) * 0.5
        print(f"  boss_tank_{part}: frame={fw}x{fh} center=({cx:.1f}, {cy:.1f}) bounds={bounds}")


def extract_stun_stars(out_dir: Path) -> None:
    """`stunnedStars1Prefab` to `3`: a `PuffTwoLayer` that plays its frames three times.
    One strip with both layers and all the rounds."""
    cell, rounds = 32, 3
    for i, frames in enumerate((7, 7, 6), 1):
        sheet = find_texture(f"stars sprite sheet{i} stun Blinded").convert("RGBA")
        width = frames * cell
        stars = sheet.crop((0, cell, width, 2 * cell))
        stars.alpha_composite(sheet.crop((0, 0, width, cell)))
        strip = Image.new("RGBA", (width * rounds, cell))
        for turn in range(rounds):
            strip.paste(stars, (turn * width, 0))
        save_brga(out_dir / f"stun_stars{i}.rgba", strip)


def extract_body_flames(out_dir: Path) -> None:
    """`Mook.flames`: `Flame3`, `Flame2` and `Flame1`, a `FlickerFader` with a texture
    for each frame. One strip each."""
    right = [f"FlameLuke_right{i}" for i in (1, 2, 3, 5, 6, 7, 8, 9, 10)]
    left = [f"FlameLuke_left{i}" for i in range(1, 11)]
    plain = [f"Flame{i}" for i in range(1, 11)]
    wanted = {*right, *left, *plain}
    pictures = {
        obj.peek_name(): obj.read().image.convert("RGBA")
        for obj in el1.R.env.objects
        if obj.type.name == "Texture2D" and obj.peek_name() in wanted
    }
    for number, names in enumerate((right, left, plain), 1):
        strip = Image.new("RGBA", (32 * len(names), 32))
        for i, name in enumerate(names):
            strip.paste(pictures[name], (32 * i, 0))
        save_brga(out_dir / f"body_flame_{number}.rgba", strip)


def find_mesh(name: str) -> MeshHandler:
    mesh = next(
        obj.read()
        for obj in el1.R.env.objects
        if obj.type.name == "Mesh" and obj.peek_name() == name
    )
    data = MeshHandler(mesh)
    data.process()
    return data


def save_mesh(path: Path, places, normals, data: MeshHandler, indices: list[int]) -> None:
    """The numbers of the vertices and the indices, 9 numbers a vertex, and the indices."""
    vertices = zip(places, normals, data.m_UV0, data.m_UV1)
    raw = [value for p, n, a, b in vertices for value in (*p[:2], *n, *a[:2], *b[:2])]
    header = struct.pack("<II", len(places), len(indices))
    path.write_bytes(header + struct.pack(f"<{len(raw)}f{len(indices)}I", *raw, *indices))


def extract_force_field(out_dir: Path) -> None:
    """The parts of the `ForceField Prefab` that need more than a copy."""
    # `circularGlow` is additive: black shows nothing.
    glow = find_texture("forceFieldGlow")
    red, green, blue, _ = glow.split()
    light = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    pixels = zip(red.tobytes(), green.tobytes(), blue.tobytes(), light.tobytes())
    glow.putdata([tuple(c * 255 // max(a, 1) for c in rgb) + (a,) for *rgb, a in pixels])
    save_brga(out_dir / "field_glow.rgba", glow)

    # `ForcefieldElectricity` is multiplied: white shows nothing. A row for each of
    # the two flashes: three frames of the left half and three of the right one.
    electric = find_texture("electric").convert("L")
    flashes = Image.new("RGBA", (6 * 128, 2 * 136))
    for row, (bottom, right) in enumerate(((234, 384), (478, 512))):
        for half, left in enumerate((0, right)):
            cells = ImageChops.invert(electric.crop((left, bottom - 136, left + 384, bottom)))
            black = Image.new("L", cells.size)
            flash = Image.merge("RGBA", (black, black, black, cells))
            flashes.paste(flash, (half * 384, row * 136))
    save_brga(out_dir / "field_lightning.rgba", flashes)

    # The sphere is flat: `Forcefield` scales it by 0.005 along the view, and the
    # shader turns the normals with that very matrix. Only the front half shows.
    data = find_mesh("forcefield")
    scale = (-2.5 * 0.49, 2.5 * 0.49, -2.5 * 0.005)
    world = [[a * b for a, b in zip(p, scale)] for p in data.m_Vertices]
    normals = []
    for normal in data.m_Normals:
        turned = [a * b for a, b in zip(normal, scale)]
        length = math.sqrt(sum(a * a for a in turned))
        normals.append([a / length for a in turned])
    # The camera looks along +z.
    is_front = lambda triangle: sum(normals[i][2] for i in triangle) < 0  # noqa: E731
    front = [i for part in data.get_triangles() for t in part if is_front(t) for i in t]
    save_mesh(out_dir / "force_field.mesh", world, normals, data, front)
    print(f"  force field: {len(world)} vertices, {len(front) // 3} triangles in front")


def extract_exit_portal(out_dir: Path) -> None:
    """The parts of the `Exit Level Portal Heros` prefab (`HellEndPortal`)."""
    # `portalBackground`: four frames of 150 px.
    save_brga(out_dir / "exit_disc.rgba", find_texture("PortalBackground").crop((0, 0, 600, 150)))
    # `portalBackground` of `PortalGrowing`, and `shockWave`.
    parts = find_texture("PortalTextures")
    save_brga(out_dir / "exit_dot.rgba", parts.crop((52, 0, 180, 128)))
    save_brga(out_dir / "exit_ring.rgba", parts.crop((1, 51, 49, 99)))
    # `buildup`, `whiteFlash`, and the three textures of `PortalTendrilsSoft`.
    for out_name, tex_name in (
        ("exit_zap", "growLightningBlue"),
        ("exit_flash", "whiteCircle"),
        ("exit_tendrils", "portalTendrilsSoft"),
        ("exit_bumps", "portalTendrilsNormal"),
        ("exit_mask", "portalTendrilsMaskSoft"),
    ):
        save_brga(out_dir / f"{out_name}.rgba", find_texture(tex_name))

    data = find_mesh("absorbTendrils")
    triangles = [i for part in data.get_triangles() for t in part for i in t]
    normals = [(0.0, 0.0, 1.0)] * len(data.m_Vertices)
    save_mesh(out_dir / "exit_tendrils.mesh", data.m_Vertices, normals, data, triangles)

    # `debris` and `ping`, which only `Enter Level Portal Heros` shows. Both are white:
    # the first one is premultiplied, and black shows nothing on the second one.
    for out_name, tex_name in (("enter_crumb", "Default-Particle"), ("enter_star", "ping")):
        light = find_texture(tex_name).getchannel("R")
        white = Image.new("L", light.size, 255)
        save_brga(out_dir / f"{out_name}.rgba", Image.merge("RGBA", (white, white, white, light)))


def extract_sky_portal(out_dir: Path) -> None:
    """The parts of the `HellBackgroundPortal` prefab, whose bumps are `exit_bumps`."""
    for out_name, tex_name in (
        ("sky_spiral", "HellBackgroundSpiral"),
        ("sky_light", "HellBackgroundSpiralLight"),
        ("sky_mask", "HellBackgroundMask"),
        ("sky_glow", "HellBackgroundGlow"),
    ):
        save_brga(out_dir / f"{out_name}.rgba", find_texture(tex_name))
    # The lightnings are grey and additive: black shows nothing.
    light = find_texture("HellBackgroundLightning").getchannel("R")
    white = Image.new("L", light.size, 255)
    save_brga(out_dir / "sky_bolts.rgba", Image.merge("RGBA", (white, white, white, light)))

    # `HellBackgroundSpiral` is turned by 180 degrees about y and almost flat. The shader
    # turns the normals with that very matrix, and takes only the green of the colours.
    data = find_mesh("HellBackgroundSpiral")
    scale = (-1.0, 1.0, -0.05)
    world = [[a * b for a, b in zip(p, scale)] for p in data.m_Vertices]
    normals = []
    for normal in data.m_Normals:
        turned = [a * b for a, b in zip(normal, scale)]
        length = math.sqrt(sum(a * a for a in turned))
        normals.append([a / length for a in turned])
    data.m_UV1 = [(color[1] / 255, 0.0) for color in data.m_Colors]
    # The camera looks along +z. In this order the nearest triangles cover the others.
    triangles = [t for part in data.get_triangles() for t in part]
    triangles.sort(key=lambda triangle: -sum(world[i][2] for i in triangle))
    indices = [i for triangle in triangles for i in triangle]
    save_mesh(out_dir / "sky_spiral.mesh", world, normals, data, indices)
    print(f"  sky portal: {len(world)} vertices, {len(triangles)} triangles")


def main() -> None:
    burning_atlas = find_texture("parallax_Jungle_Burning")
    overrides_by_biome = {
        "burning_jungle": (
            {
                "parallax_Jungle_Daylight": burning_atlas,
                "FogCave": find_texture("FogBurning"),
            }
            if burning_atlas is not None
            else None
        ),
    }
    total = 0
    for slug, pid in THEMEHOLDERS.items():
        n = extract_theme_bg(slug, pid, overrides_by_biome.get(slug))
        print(f"Biome {slug:16s}: extracted {n} composed background/tree prefabs")
        total += n
    n = extract_caves()
    print(f"Biome {'caves':16s}: extracted {n} background prefabs")
    total += n
    n_tiles = extract_biome_tiles_and_enemies()
    print(f"Biome tiles & enemies: extracted {n_tiles} sprites")
    print(f"Total biome assets written under {OUT}: {total + n_tiles}")


if __name__ == "__main__":
    main()
