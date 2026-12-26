#!/usr/bin/env python3
"""Extract playable bro definitions from the original hero prefabs.

For every slot in `BRO_SHEETS` (the original 48 BroType order) this locates the
hero prefab by its body animation texture, reads the TestVanDammeAnim/BroBase
serialized stats, copies the full body/gun sprite sheets into `assets/local/bros/`
and writes the generated table `src/assets/bro_defs.rs`.
"""

from __future__ import annotations

import io
import re
import struct
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, str(Path(__file__).resolve().parent))
import extract_level1_prefabs as E  # noqa: E402
import extract_broforce_assets as A  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "local"
MAGIC = b"BRGA"


def save_rgba(rel: str, img) -> None:
    rgba = img.convert("RGBA")
    path = OUT / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "wb") as f:
        f.write(MAGIC)
        f.write(struct.pack("<II", rgba.width, rgba.height))
        f.write(rgba.tobytes("raw", "RGBA"))



AVATAR_TEXTURES = [
    "avatar_rambo 1", "avatar_commando", "avatar_mrT", "avatar_chuck",
    "avatar_brucewillis", "avatar_mcgyver", "avatar_blade", "avatar_dredd",
    "avatar_willsmith", "avatar_snake", "avatar_brominator", "avatar_brobocop",
    "avatar_indiannabrones", "avatar_AshBrolliams", "avatar_Nebro",
    "avatar_boondockbro1", "avatar_Brochete", "avatar_Bronan_The_Brobarian",
    "avatar_Ellen_Ripbro", "avatar_Time Bro Van Damme", "avatar_Boniversal Soldier",
    "avatar_Col James Broddock", "avatar_CherryBroling", "avatar_Mad_Bro",
    "avatar_Brotrix_Kiddo", "avatar_jamesbrond", "avatar_Predabro",
    "avatar_brocketeer", "avatar_Broveheart", "avatar_TheBrofessional",
    "avatar_Broden", "avatar_TheBrolander", "avatar_dirty_harry",
    "avatar_tankbro", "avatar_brolee", "avatar_Xebro", "avatar_DemolitionBro",
    "avatar_BroGummer", "avatar_BrondleFly", "avatar_Broffy",
    "avatar_Desperabro", "avatar_BroneyRoss", "avatar_LeeBroxmass",
    "avatar_BronnarJensen", "avatar_HaleTheBro", "avatar_Broc",
    "avatar_TollBroad", "avatar_TrentBroser",
]
ICON_TEXTURES = [
    "Rambro", "Brommando", "BABroracus", "BrodelWalker", "BroHard",
    "McBrover", "BroBlade", "BroDredd", "BroInBlack", "SnakeHoloGrenade",
    "Brominator", "BroboCop", "IndianaBronesBigBullet", "AshBrolliams", "neBro",
    "BoonDockBros", "Brochete", "BronanAlternative", "ElenRipBro",
    "TimeBroVanDammeAlternative", "BroniversalSoldier", "ColJamesBroddock",
    "CherryBroling", "MadMaxBrotansky", "TheBrode", "007MartiniGlass", "Predabro Special Icon",
    "007Jetpack", "AmericanFlagTiny", "brofessional_ammo", "BrodenPush",
    "BrolanderLightning", "SnakeBroskin", "TankBroSpecial2", "BroLeeSpecial",
    "Xebro_Chakram_Ammo_Icon", "DemolitionBro", "BroGummer", "Brondle Fly",
    "Broffy", "Desperabro", "BroneyRoss", "LeeBroxmas", "BronarJensen",
    "HaleTheBro", "Broc", "BABroracus", "BrodelWalker",
]

# Extra per-bro sprite sheets extracted alongside the base body/gun sheets:
# `bro_id -> [(source_texture_name, output_rel_path), ...]`.
# Must stay in the same order as `extra_sheets(id)` in `src/assets/mod.rs`.
EXTRA_SHEETS: dict[int, list[tuple[str, str]]] = {
    12: [("indiannabrones_Armless_anim", "bros/12_armless.rgba")],
    20: [("Broniversal Soldier Gun Disarmed Anim", "bros/20_gun_disarmed.rgba")],
    21: [("Col James Broddock gun_anim_cooking", "bros/21_gun_cooking.rgba")],
    25: [("00Bro7_Balaclava_anim", "bros/25_balaclava.rgba")],
    26: [
        ("PredabroShoulderCannon", "bros/26_cannon.rgba"),
        ("Predabro Search Ring", "bros/26_ring.rgba"),
        ("Predabro_anim glitch 2", "bros/26_glitch.rgba"),
        ("PredabroTarget", "bros/26_target.rgba"),
        ("PredabroSymbols", "bros/26_symbols.rgba"),
    ],
    28: [("BROVEHEART_gun_anim_disarmed", "bros/28_gun_disarmed.rgba")],
    33: [
        ("TANKBRO_TANK", "bros/33_tank.rgba"),
        ("TankBroTank_Gun_Anim", "bros/33_tank_gun.rgba"),
    ],
    38: [
        ("BrondleFly_anim Bloody", "bros/38_bloody.rgba"),
        ("BrondleFly_anim_mouth", "bros/38_mouth.rgba"),
        ("BrondleFly_anim_mouth Bloody", "bros/38_mouth_bloody.rgba"),
        ("BrondleFly_mouth_anim", "bros/38_mouth_gun.rgba"),
        ("BrondleFly_teleport In", "bros/38_teleport_in.rgba"),
    ],
    39: [
        ("BroffyHalo", "bros/39_halo.rgba"),
        ("Viscera", "bros/39_viscera.rgba"),
    ],
    40: [
        ("Desperabro_guitar_anim", "bros/40_guitar.rgba"),
        ("DesperabroSpecial1_anim", "bros/40_campa.rgba"),
        ("DesperabroSpecial1_guitar_anim", "bros/40_campa_guitar.rgba"),
        ("DesperabroSpecial2_anim", "bros/40_quino.rgba"),
        ("DesperabroSpecial2_guitar_anim", "bros/40_quino_guitar.rgba"),
    ],
}


def display_names() -> dict[int, str]:
    text = (ROOT / "scripts" / "extract_broforce_assets.py").read_text()
    start = text.find("BRO_SHEETS:")
    eq = text.find("= [", start) if start != -1 else -1
    end = text.find("\n]", eq) if eq != -1 else -1
    block = text[eq:end] if eq != -1 and end != -1 else text
    names: dict[int, str] = {}
    for m in re.finditer(r'#\s*(\d+)\s+([A-Za-z0-9_]+)', block):
        idx = int(m.group(1))
        if idx < 48:
            names[idx] = m.group(2)
    return names


def root_texture(go) -> str | None:
    for c in E.go_components(go):
        if c.type.name != "MeshRenderer":
            continue
        tt = c.read_typetree()
        for mp in tt.get("m_Materials", []):
            tex = E.material_texture(c, mp)
            if tex:
                return tex[1]
    return None


def find_prefabs() -> dict[str, tuple[object, dict]]:
    by_tex: dict[str, tuple[object, dict]] = {}
    non_hero_classes = {"Mook", "MookTrooper", "Citizen", "BroshipTrooper", "TestVanDammeAnim"}
    for obj in E.R.env.objects:
        if obj.type.name != "MonoBehaviour":
            continue
        try:
            ct = obj.read_typetree()
        except Exception:
            continue
        if not all(k in ct for k in ("speed", "_jumpForce", "fireRate", "originalSpecialAmmo")):
            continue
        go = E.R.resolve(obj, ct.get("m_GameObject"))
        if go is None or go.type.name != "GameObject":
            continue
        tex = root_texture(go)
        if not tex:
            continue
        cname = script_class_name(ct, obj)
        if tex not in by_tex:
            by_tex[tex] = (obj, ct)
        else:
            prev_cname = script_class_name(by_tex[tex][1], by_tex[tex][0])
            if prev_cname in non_hero_classes and cname not in non_hero_classes:
                by_tex[tex] = (obj, ct)
    return by_tex


def texture_images() -> dict[str, object]:
    out: dict[str, object] = {}
    for obj in E.R.env.objects:
        if obj.type.name != "Texture2D":
            continue
        try:
            d = obj.read()
            out.setdefault(str(getattr(d, "m_Name", "")), d.image)
        except Exception:
            continue
    return out


def script_class_name(mb, obj) -> str:
    try:
        scr = E.R.resolve(obj, mb.get("m_Script"))
        if scr is None:
            return "None"
        d = scr.read()
        return str(getattr(d, "m_ClassName", None) or "None")
    except Exception:
        return "None"


def projectile_info(src, ct, idx, textures) -> dict:
    """Reads the bro prefab's `projectile` reference and its sprite/stats."""
    info = dict(
        pclass="None",
        sprite=None,
        frame_w=16.0,
        frame_h=16.0,
        frames=1,
        draw_w=16.0,
        draw_h=16.0,
        damage=1,
        life=0.45,
        size=8.0,
        affect_scenery=True,
        wide=False,
        horizontal=True,
        explode_range=0.0,
        gravity=0.0,
        bounce_x=0.0,
        bounce_y=0.0,
        friction=0.0,
        max_penetrations=0,
    )
    proj_field = "primaryGrenade" if idx == 21 else "projectile"
    pobj = E.R.resolve(src, ct.get(proj_field))
    if pobj is None or pobj.type.name != "MonoBehaviour":
        # Xebro has no projectile prefab: his primary is a sword slash
        # (`Xebro.SwingSwordEnemies`: enemySwordDamage 5, range 21x16 at +8).
        info.update(
            damage=5,
            life=0.09,
            size=21.0,
            affect_scenery=False,
            wide=True,
            max_penetrations=8,
        )
        return info
    try:
        pc = pobj.read_typetree()
    except Exception:
        return info
    info["pclass"] = script_class_name(pc, pobj)
    info["damage"] = int(pc.get("damage", 1))
    info["life"] = float(pc.get("life", 0.45))
    info["size"] = float(pc.get("projectileSize", 8.0))
    info["affect_scenery"] = bool(pc.get("affectScenery", 1))
    info["wide"] = bool(pc.get("isWideProjectile", 0))
    info["horizontal"] = bool(pc.get("horizontalProjectile", 1))
    rng = pc.get("range", 0.0)
    info["explode_range"] = float(rng) if isinstance(rng, (int, float)) and rng > 0 else 0.0
    info["gravity"] = float(pc.get("gravityM", 0.0) or 0.0)
    if info["pclass"] in ("SachelPack", "DemolitionBroBomb"):
        # `SachelPack.ApplyGravity`: yI -= 600 * t.
        info["gravity"] = info["gravity"] or 600.0
        info["bounce_x"] = float(pc.get("bounceXM", 0.0) or 0.0)
        info["bounce_y"] = float(pc.get("bounceYM", 0.0) or 0.0)
        info["friction"] = float(pc.get("frictionM", 0.0) or 0.0)
    elif info["pclass"] == "GrenadeStickyPrimary":
        # `GrenadeStickyPrimary.ApplyGravity` (`GrenadeStickyPrimary.cs:29-32`): yI -= 500 * t.
        info["gravity"] = info["gravity"] or 500.0
        info["bounce_x"] = float(pc.get("bounceXM", 0.0) or 0.0)
        info["bounce_y"] = float(pc.get("bounceYM", 0.0) or 0.0)
        info["friction"] = float(pc.get("frictionM", 0.0) or 0.0)
    elif info["pclass"] == "GrenadePrimaryFire":
        # `ColJamesBrodock.prefab primaryGrenade` (`GrenadePrimaryFire.cs`, `Grenade.cs`):
        # upper-bound fuse `(2 + 1) * lifeM (0.5) = 1.5 s`, gravity 600,
        # wall/floor bounce 0.6/0.4, serialized `frictionM = 0.6`.
        info["life"] = 1.5
        info["size"] = float(pc.get("size", 4.0) or 4.0)
        info["gravity"] = 600.0
        info["bounce_x"] = 0.6
        info["bounce_y"] = 0.4
        info["friction"] = float(pc.get("frictionM", 0.6) or 0.6)
    info["max_penetrations"] = int(pc.get("maxPenetrations", 0) or 0)

    tex_name = None
    frame_w = 16.0
    frame_h = 16.0
    draw_w = 16.0
    draw_h = 16.0
    pgo = E.R.resolve(pobj, pc.get("m_GameObject"))
    if pgo is not None and pgo.type.name == "GameObject":
        for comp in E.go_components(pgo):
            if comp.type.name == "MonoBehaviour":
                try:
                    cc = comp.read_typetree()
                except Exception:
                    continue
                if "pixelDimensions" in cc:
                    frame_w = abs(float(cc["pixelDimensions"]["x"]) or 16.0)
                    frame_h = abs(float(cc["pixelDimensions"]["y"]) or 16.0)
                    draw_w = abs(float(cc.get("width") or frame_w))
                    draw_h = abs(float(cc.get("height") or frame_h))
            elif comp.type.name == "MeshRenderer":
                try:
                    cc = comp.read_typetree()
                except Exception:
                    continue
                for mp in cc.get("m_Materials", []):
                    tex = E.material_texture(comp, mp)
                    if tex:
                        tex_name = tex[1]
                        break
    if tex_name is None and info["pclass"] in (
        "FlameBullet",
        "FlameShotgunProjectile",
    ):
        tex_name = "flamethrower_bullet1"
        frame_w, frame_h, draw_w, draw_h = 32.0, 32.0, 32.0, 32.0
    if tex_name and tex_name in textures:
        im = textures[tex_name].convert("RGBA")
        rel = f"proj/{idx}.rgba"
        save_rgba(rel, im)
        info["sprite"] = rel
        info["frame_w"] = frame_w
        info["frame_h"] = frame_h
        info["draw_w"] = draw_w
        info["draw_h"] = draw_h
        total = max(1, int(im.width // max(1, int(frame_w))))
        fw, fh = max(1, int(frame_w)), max(1, int(frame_h))
        frames = 1
        for i in range(total):
            if im.crop((i * fw, 0, (i + 1) * fw, fh)).getbbox():
                frames = i + 1
        info["frames"] = frames
    return info


def _extract_special_ref(src, ref, idx, textures, rel_path: str | None = None) -> dict | None:
    """Resolve a prefab/SpriteSM MonoBehaviour reference and extract its sprite & stats."""
    obj = E.R.resolve(src, ref)
    if obj is None or obj.type.name != "MonoBehaviour":
        return None
    try:
        mc = obj.read_typetree()
    except Exception:
        return None
    sclass = script_class_name(mc, obj)
    damage = int(mc.get("damage", 0) or 0)
    rng = mc.get("range", 0.0)
    srange = float(rng) if isinstance(rng, (int, float)) and rng > 0 else 0.0
    tex_name = None
    frame_w = frame_h = draw_w = draw_h = 16.0
    go = E.R.resolve(obj, mc.get("m_GameObject"))
    if go is not None and go.type.name == "GameObject":
        for comp in E.go_components(go):
            if comp.type.name == "MonoBehaviour":
                try:
                    cc = comp.read_typetree()
                except Exception:
                    continue
                if "pixelDimensions" in cc:
                    frame_w = abs(float(cc["pixelDimensions"]["x"]) or 16.0)
                    frame_h = abs(float(cc["pixelDimensions"]["y"]) or 16.0)
                    draw_w = abs(float(cc.get("width") or frame_w))
                    draw_h = abs(float(cc.get("height") or frame_h))
            elif comp.type.name == "MeshRenderer":
                try:
                    cc = comp.read_typetree()
                except Exception:
                    continue
                for mp in cc.get("m_Materials", []):
                    tex = E.material_texture(comp, mp)
                    if tex:
                        tex_name = tex[1]
                        break
    sprite = None
    frames = 1
    if tex_name and tex_name in textures:
        im = textures[tex_name].convert("RGBA")
        rel = rel_path or f"special/{idx}.rgba"
        save_rgba(rel, im)
        sprite = rel
        fw, fh = max(1, int(frame_w)), max(1, int(frame_h))
        # Count non-empty frames along the top row (or down columns if single-column vertical strip like BrondleFly_teleport).
        if im.width >= fw * 2:
            total = max(1, im.width // fw)
            for i in range(total):
                if im.crop((i * fw, 0, (i + 1) * fw, min(fh, im.height))).getbbox():
                    frames = i + 1
        elif im.height >= fh * 2:
            total = max(1, im.height // fh)
            for i in range(total):
                if im.crop((0, i * fh, min(fw, im.width), (i + 1) * fh)).getbbox():
                    frames = i + 1
    return dict(
        sclass=sclass,
        sprite=sprite,
        frame_w=frame_w,
        frame_h=frame_h,
        frames=frames,
        draw_w=draw_w,
        draw_h=draw_h,
        damage=damage,
        range=srange,
    )


# Per-bro ground-truth special prefab field overrides from Assembly-CSharp.dll.
# Without this table, `specialGrenade` returns the inherited `BroBase` default
# grenade instead of the hero's real `UseSpecial()`/`PressSpecial()` prefab.
CUSTOM_SPECIAL_REFS: dict[int, tuple[str | None, str, int | None, float | None]] = {
    # idx: (prefab_field_or_None, canonical_special_class, dmg_override, range_override)
    1: ("barageProjectile", "DrunkRocket", None, None),
    5: ("turkeyProjectile", "SachelPackTurkey", None, None),
    6: ("throwingKnife", "BladeDash", 14, 48.0),
    7: ("specialRocketPrefab", "RemoteRocket", None, None),
    8: ("neuraliserPrefab", "Neuraliser", 0, 120.0),
    10: (None, "BrominatorMetal", 0, 0.0),
    11: (None, "LockOnVolley", 4, 0.0),
    12: ("whipSprite", "IndianaRevolver", 15, 64.0),
    13: (None, "ChainsawRampage", 14, 44.0),
    14: ("returnZonePrefab", "ProjectileReturnZone", 0, 96.0),
    15: ("billyConnollyPrefab", "SummonBillyConnolly", 3, 0.0),
    16: ("macheteSprayProjectile", "BrocheteMachete", None, 0.0),
    17: (None, "ExplosionGroundWave", 0, 0.0),
    18: (None, "FlameWallExplosion", 3, 0.0),
    19: (None, "TimeBroVanDamme", 0, 0.0),
    20: (None, "ReviveBlast", 0, 0.0),
    22: ("rocketGrenade", "Rocket", None, None),
    23: ("boomerang", "Boomerang", None, 0.0),
    24: ("throwingKnife", "TheBrode", None, 0.0),
    25: ("martiniGlass", "MartiniGlass", None, None),
    26: ("shoulderCannonBullet", "BulletPredabroShoulderCannon", None, 0.0),
    27: (None, "TheBrocketeer", 0, 0.0),
    28: ("swordPrefab", "BroveheartSword", None, 0.0),
    29: (None, "MatildaTargettingWave", 0, 0.0),
    30: (None, "Broden", 0, 0.0),
    31: (None, "ElectricZap", 0, 0.0),
    33: ("specialGrenade", "GrenadeAirstrike", None, None),
    34: (None, "BroLee", 0, 0.0),
    35: ("chakramPrefab", "Chakram", None, 0.0),
    37: ("specialSniperBulletPrefab", "BulletGuidedRobrocop", None, 0.0),
    38: ("teleportOutAnimation", "BrondleFly", 0, 0.0),
    39: ("specialGrenade", "GrenadeTearGas", None, None),
    40: ("guitarGunSprite", "Desperabro", 0, 0.0),
    41: ("specialGrenade", "GrenadeSticky", None, None),
    42: ("macheteSprayProjectile", "BroxmasSpecialKnife", None, 0.0),
    43: ("remoteControlVehiclePrefab", "RemoteControlExplosiveCar", 50, 50.0),
    44: (None, "BroCeasar", 0, 0.0),
    45: (None, "BrocSnipes", 0, 0.0),
}


def special_info(src, ct, idx, textures) -> dict:
    """Reads the bro prefab's authentic special prefab/texture & stats."""
    # Extract auxiliary special textures used by multi-form / multi-gadget bros.
    if idx == 10:
        if "brominator_anim Metal" in textures:
            save_rgba("bros/10_metal_body.rgba", textures["brominator_anim Metal"])
        if "brominator_gun_anim Metal" in textures:
            save_rgba("bros/10_metal_gun.rgba", textures["brominator_gun_anim Metal"])
        if "avatar_brominator_ulti" in textures:
            av = textures["avatar_brominator_ulti"].convert("RGBA")
            save_rgba("props/avatar_10_metal.rgba", av.crop((0, 0, 32, 64)))
    elif idx == 13:
        if "avatar_AshBrolliamsBloody" in textures:
            av = textures["avatar_AshBrolliamsBloody"].convert("RGBA")
            save_rgba("props/avatar_13_bloody.rgba", av.crop((0, 0, 32, 64)))
    elif idx == 25:
        _extract_special_ref(src, ct.get("tearGasGrenade"), idx, textures, "special/25_teargas.rgba")
    elif idx == 26:
        if "Predabro_Stealth_anim" in textures:
            save_rgba("bros/26_stealth_body.rgba", textures["Predabro_Stealth_anim"])
        if "Predabro_Stealth_gun_anim" in textures:
            save_rgba("bros/26_stealth_gun.rgba", textures["Predabro_Stealth_gun_anim"])

    info = dict(
        sclass="None",
        sprite=None,
        frame_w=16.0,
        frame_h=16.0,
        frames=1,
        draw_w=16.0,
        draw_h=16.0,
        damage=0,
        range=0.0,
    )
    if idx in CUSTOM_SPECIAL_REFS:
        field, canonical_class, dmg_ov, rng_ov = CUSTOM_SPECIAL_REFS[idx]
        if field is not None:
            res = _extract_special_ref(src, ct.get(field), idx, textures)
            if res is not None:
                info.update(res)
        info["sclass"] = canonical_class
        if dmg_ov is not None:
            info["damage"] = dmg_ov
        if rng_ov is not None:
            info["range"] = rng_ov
        return info

    res = _extract_special_ref(src, ct.get("specialGrenade"), idx, textures)
    if res is not None:
        if res["damage"] == 0:
            res["damage"] = 25
        if res["range"] == 0.0:
            res["range"] = 48.0
        info.update(res)
    return info


def main() -> None:
    names = display_names()
    prefabs = find_prefabs()
    textures = texture_images()

    entries = []
    missing = []
    for idx, (body_name, gun_name, _avatar) in enumerate(A.BRO_SHEETS):
        pref = prefabs.get(body_name)
        ct = pref[1] if pref else None
        if ct is None or body_name not in textures:
            missing.append((idx, body_name))
            continue
        save_rgba(f"bros/{idx}_body.rgba", textures[body_name])
        gun_rel = None
        if gun_name and gun_name in textures:
            gun_rel = f"bros/{idx}_gun.rgba"
            save_rgba(gun_rel, textures[gun_name])
        av_tex = AVATAR_TEXTURES[idx] if idx < len(AVATAR_TEXTURES) else None
        ic_tex = ICON_TEXTURES[idx] if idx < len(ICON_TEXTURES) else None
        if av_tex in textures:
            av_img = textures[av_tex].convert("RGBA")
            save_rgba(f"props/avatar_{idx}.rgba", av_img.crop((0, 0, 32, 64)))
            if av_img.width >= 96:
                save_rgba(f"props/avatar_{idx}_fire1.rgba", av_img.crop((32, 0, 64, 64)))
                save_rgba(f"props/avatar_{idx}_fire2.rgba", av_img.crop((64, 0, 96, 64)))
            save_rgba(
                f"props/avatar_{idx}_dead.rgba", av_img.crop((96, 0, 128, 64))
            )
        else:
            missing.append((idx, f"avatar:{av_tex}"))
        if ic_tex in textures:
            save_rgba(f"props/icon_{idx}.rgba", textures[ic_tex].convert("RGBA").crop((0, 0, 16, 16)))
        else:
            missing.append((idx, f"icon:{ic_tex}"))
        entries.append(
            dict(
                idx=idx,
                name=names.get(idx, body_name),
                body=f"bros/{idx}_body.rgba",
                gun=gun_rel,
                avatar=f"props/avatar_{idx}.rgba",
                dead_avatar=f"props/avatar_{idx}_dead.rgba",
                icon=f"props/icon_{idx}.rgba",
                speed=float(ct.get("speed", 110.0)),
                jump_force=float(ct.get("_jumpForce", 260.0)),
                fire_rate=float(ct.get("fireRate", 0.1)),
                max_fall_speed=float(ct.get("maxFallSpeed", -400.0)),
                can_wall_climb=bool(ct.get("canWallClimb", 1)),
                can_duck=bool(ct.get("canDuck", 1)),
                roll_on_land=bool(ct.get("doRollOnLand", 0)),
                use_new_frames=bool(ct.get("useNewFrames", 1)),
                use_new_ducking_frames=bool(ct.get("useNewDuckingFrames", 1)),
                use_ducking_frames=bool(ct.get("useDuckingFrames", 1)),
                use_new_ladder_climbing_frames=bool(ct.get("useNewLadderClimbingFrames", 0)),
                use_new_knife_climbing_frames=bool(ct.get("useNewKnifeClimbingFrames", 1)),
                special_ammo=int(ct.get("originalSpecialAmmo", 3)),
                jump_time=float(ct.get("JUMP_TIME", 0.123)),
                knife_climb_stab_height=float(ct.get("knifeClimbStabHeight", 18.0)),
                gun_sprite_hanging_frame=int(ct.get("gunSpriteHangingFrame", 6)),
                projectile=projectile_info(pref[0], ct, idx, textures),
                special=special_info(pref[0], ct, idx, textures),
            )
        )

    for idx, pairs in EXTRA_SHEETS.items():
        for tex_name, rel_path in pairs:
            if tex_name not in textures:
                sys.exit(
                    f"ERROR: missing EXTRA_SHEETS texture {tex_name!r} for bro {idx}"
                )
            save_rgba(rel_path, textures[tex_name])

    if missing:
        print("WARNING missing prefabs:", missing)

    lines = [
        "//! Generated by `scripts/extract_bro_defs.py`. Do not edit by hand.",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct ProjectileDef {",
        "    pub class: &'static str,",
        "    pub sprite: Option<&'static str>,",
        "    pub frame_w: f32,",
        "    pub frame_h: f32,",
        "    pub frames: u32,",
        "    pub draw_w: f32,",
        "    pub draw_h: f32,",
        "    pub damage: i32,",
        "    pub life: f32,",
        "    pub size: f32,",
        "    pub affect_scenery: bool,",
        "    pub wide: bool,",
        "    pub horizontal: bool,",
        "    pub explode_range: f32,",
        "    pub gravity: f32,",
        "    pub bounce_x: f32,",
        "    pub bounce_y: f32,",
        "    pub friction: f32,",
        "    pub max_penetrations: u32,",
        "}",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct SpecialDef {",
        "    pub class: &'static str,",
        "    pub sprite: Option<&'static str>,",
        "    pub frame_w: f32,",
        "    pub frame_h: f32,",
        "    pub frames: u32,",
        "    pub draw_w: f32,",
        "    pub draw_h: f32,",
        "    pub damage: i32,",
        "    pub range: f32,",
        "}",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct BroDef {",
        "    pub id: usize,",
        "    pub name: &'static str,",
        "    pub body: &'static str,",
        "    pub gun: Option<&'static str>,",
        "    pub projectile: ProjectileDef,",
        "    pub special: SpecialDef,",
        "    pub avatar: &'static str,",
        "    pub dead_avatar: &'static str,",
        "    pub icon: &'static str,",
        "    pub speed: f32,",
        "    pub jump_force: f32,",
        "    pub fire_rate: f32,",
        "    pub max_fall_speed: f32,",
        "    pub can_wall_climb: bool,",
        "    pub can_duck: bool,",
        "    pub roll_on_land: bool,",
        "    pub use_new_frames: bool,",
        "    pub use_new_ducking_frames: bool,",
        "    pub use_ducking_frames: bool,",
        "    pub use_new_ladder_climbing_frames: bool,",
        "    pub use_new_knife_climbing_frames: bool,",
        "    pub special_ammo: u8,",
        "    pub jump_time: f32,",
        "    pub knife_climb_stab_height: f32,",
        "    pub gun_sprite_hanging_frame: u8,",
        "}",
        "",
        "pub const BROS: &[BroDef] = &[",
    ]
    for e in entries:
        gun = f'Some("{e["gun"]}")' if e["gun"] else "None"
        lines.append("    BroDef {")
        lines.append(f'        id: {e["idx"]},')
        lines.append(f'        name: "{e["name"]}",')
        lines.append(f'        body: "{e["body"]}",')
        lines.append(f"        gun: {gun},")
        pj = e["projectile"]
        spr = f'Some("{pj["sprite"]}")' if pj["sprite"] else "None"
        lines.append("        projectile: ProjectileDef {")
        lines.append(f'            class: "{pj["pclass"]}",')
        lines.append(f"            sprite: {spr},")
        lines.append(f'            frame_w: {pj["frame_w"]:.1f},')
        lines.append(f'            frame_h: {pj["frame_h"]:.1f},')
        lines.append(f'            frames: {pj["frames"]},')
        lines.append(f'            draw_w: {pj["draw_w"]:.1f},')
        lines.append(f'            draw_h: {pj["draw_h"]:.1f},')
        lines.append(f'            damage: {pj["damage"]},')
        lines.append(f'            life: {pj["life"]:.4f},')
        lines.append(f'            size: {pj["size"]:.1f},')
        lines.append(f'            affect_scenery: {str(pj["affect_scenery"]).lower()},')
        lines.append(f'            wide: {str(pj["wide"]).lower()},')
        lines.append(f'            horizontal: {str(pj["horizontal"]).lower()},')
        lines.append(f'            explode_range: {pj["explode_range"]:.1f},')
        lines.append(f'            gravity: {pj["gravity"]:.1f},')
        lines.append(f'            bounce_x: {pj["bounce_x"]:.3f},')
        lines.append(f'            bounce_y: {pj["bounce_y"]:.3f},')
        lines.append(f'            friction: {pj["friction"]:.3f},')
        lines.append(f'            max_penetrations: {pj["max_penetrations"]},')
        lines.append("        },")
        sp = e["special"]
        sspr = f'Some("{sp["sprite"]}")' if sp["sprite"] else "None"
        lines.append("        special: SpecialDef {")
        lines.append(f'            class: "{sp["sclass"]}",')
        lines.append(f"            sprite: {sspr},")
        lines.append(f'            frame_w: {sp["frame_w"]:.1f},')
        lines.append(f'            frame_h: {sp["frame_h"]:.1f},')
        lines.append(f'            frames: {sp["frames"]},')
        lines.append(f'            draw_w: {sp["draw_w"]:.1f},')
        lines.append(f'            draw_h: {sp["draw_h"]:.1f},')
        lines.append(f'            damage: {sp["damage"]},')
        lines.append(f'            range: {sp["range"]:.1f},')
        lines.append("        },")
        lines.append(f'        avatar: "{e["avatar"]}",')
        lines.append(f'        dead_avatar: "{e["dead_avatar"]}",')
        lines.append(f'        icon: "{e["icon"]}",')
        lines.append(f'        speed: {e["speed"]:.1f},')
        lines.append(f'        jump_force: {e["jump_force"]:.1f},')
        lines.append(f'        fire_rate: {e["fire_rate"]:.6f},')
        lines.append(f'        max_fall_speed: {e["max_fall_speed"]:.1f},')
        lines.append(f'        can_wall_climb: {str(e["can_wall_climb"]).lower()},')
        lines.append(f'        can_duck: {str(e["can_duck"]).lower()},')
        lines.append(f'        roll_on_land: {str(e["roll_on_land"]).lower()},')
        lines.append(f'        use_new_frames: {str(e["use_new_frames"]).lower()},')
        lines.append(f'        use_new_ducking_frames: {str(e["use_new_ducking_frames"]).lower()},')
        lines.append(f'        use_ducking_frames: {str(e["use_ducking_frames"]).lower()},')
        lines.append(
            f'        use_new_ladder_climbing_frames: {str(e["use_new_ladder_climbing_frames"]).lower()},'
        )
        lines.append(
            f'        use_new_knife_climbing_frames: {str(e["use_new_knife_climbing_frames"]).lower()},'
        )
        lines.append(f'        special_ammo: {e["special_ammo"]},')
        lines.append(f'        jump_time: {e["jump_time"]:.6f},')
        lines.append(f'        knife_climb_stab_height: {e["knife_climb_stab_height"]:.1f},')
        lines.append(f'        gun_sprite_hanging_frame: {e["gun_sprite_hanging_frame"]},')
        lines.append("    },")
    lines.append("];")
    lines.append("")
    lines.append("pub fn by_id(id: usize) -> Option<&'static BroDef> {")
    lines.append("    BROS.iter().find(|b| b.id == id)")
    lines.append("}")
    lines.append("")

    # Announcer.PlayGo clips: SoundHolderAnnouncer.go array.
    go_clips = ["go", "lets go", "lets go 2", "go go go", "go go go 2"]
    found_audio = {}
    for obj in E.R.env.objects:
        if obj.type.name != "AudioClip":
            continue
        try:
            d = obj.read()
            nm = str(getattr(d, "m_Name", ""))
        except Exception:
            continue
        if nm in go_clips and nm not in found_audio:
            samples = d.samples
            if samples:
                found_audio[nm] = next(iter(samples.values()))
    for i, nm in enumerate(go_clips):
        wav = found_audio.get(nm)
        if wav is None:
            print("WARNING missing announcer clip", nm)
            continue
        out_audio = OUT / "audio" / f"announcer_go_{i}.wav"
        out_audio.parent.mkdir(parents=True, exist_ok=True)
        out_audio.write_bytes(wav)

    # Fonts for cutscene title/subtitle textures.
    cur_font = None
    cur_title_font = None
    cur_font_bytes = None
    for obj in E.R.env.objects:
        if obj.type.name != "Font":
            continue
        try:
            fd = obj.read()
            fn = str(getattr(fd, "m_Name", ""))
            tt_f = obj.read_typetree() if fn == "akzidenz-grotesk-be-extra-bold-condensed" else None
            if fn == "akzidenz-grotesk-be-extra-bold-condensed" and tt_f:
                cur_font_bytes = bytes(tt_f["m_FontData"])
                cur_font = ImageFont.truetype(io.BytesIO(cur_font_bytes), 64)
                cur_title_font = ImageFont.truetype(io.BytesIO(cur_font_bytes), 44)
                break
        except Exception:
            continue
    # "MISSION FAILED" fail-screen texture (akzidenz extra-bold condensed,
    # rendered at 2x logical size like the original capture).
    if cur_font_bytes is not None:
        big = ImageFont.truetype(io.BytesIO(cur_font_bytes), 132)
        mask = Image.new("L", (1400, 200), 0)
        ImageDraw.Draw(mask).text((4, 4), "MISSION FAILED", font=big, fill=255)
        bb = mask.getbbox()
        if bb:
            m = mask.crop(bb)
            rgba = Image.new("RGBA", m.size, (255, 255, 255, 0))
            rgba.putalpha(m)
            save_rgba("props/mission_failed.rgba", rgba)
            print("mission_failed", m.size)

    # --- Per-bro rescue intro cutscene data (`cutscenes.assetbundle`) ---
    cut_mbs: dict[str, object] = {}
    for obj in E.R.env.objects:
        if obj.type.name != "MonoBehaviour":
            continue
        try:
            ct = obj.read_typetree()
        except Exception:
            continue
        nm = str(ct.get("m_Name", ""))
        if nm.startswith("Intro_Bro_"):
            cut_mbs[nm[len("Intro_Bro_"):]] = (obj, ct)

    def norm_key(s: str) -> str:
        return re.sub(r"[^a-z0-9]", "", s.lower())

    extra_aliases = {6: "Brade", 3: "BrodellWalker", 2: "BABroracus"}
    used = set()
    intros = []
    for idx in range(48):
        nm = names.get(idx, str(idx))
        key = None
        if idx in extra_aliases and extra_aliases[idx] in cut_mbs:
            key = extra_aliases[idx]
        else:
            n = norm_key(nm)
            for ck in cut_mbs:
                nk = norm_key(ck)
                hd = norm_key(cut_mbs[ck][1].get("heading", ""))
                if n == nk or n == hd or n.endswith(nk) or nk.endswith(n) or hd.startswith(n):
                    key = ck
                    break
        if key is None or key in used:
            continue
        used.add(key)
        mb, ct = cut_mbs[key]
        tex_obj = E.R.resolve(mb, ct.get("spriteTexture"))
        fig_rel = None
        if tex_obj is not None and tex_obj.type.name == "Texture2D":
            im = tex_obj.read().image.convert("RGBA")
            fig_rel = f"props/intro_fig_{idx}.rgba"
            save_rgba(fig_rel, im)
        heading = str(ct.get("heading", "")).upper()
        title_rel = None
        if heading and cur_font is not None:
            mask = Image.new("L", (900, 140), 0)
            ImageDraw.Draw(mask).text((4, 4), heading, font=cur_font, fill=255)
            bb = mask.getbbox()
            if bb:
                m = mask.crop(bb)
                rgba = Image.new("RGBA", m.size, (255, 255, 255, 0))
                rgba.putalpha(m)
                title_rel = f"props/intro_title_{idx}.rgba"
                save_rgba(title_rel, rgba)
        bark_rel = None
        bark = E.R.resolve(mb, ct.get("bark"))
        if bark is not None and bark.type.name == "AudioClip":
            samples = bark.read().samples
            if samples:
                wav = next(iter(samples.values()))
                bark_rel = f"audio/intro_bark_{idx}.wav"
                out_b = OUT / bark_rel
                out_b.parent.mkdir(parents=True, exist_ok=True)
                out_b.write_bytes(wav)
        if fig_rel and title_rel:
            intros.append((idx, fig_rel, title_rel, bark_rel))

    # Shared flag background and subtitle texture.
    flag_rel = None
    for obj in E.R.env.objects:
        if obj.type.name == "Material":
            try:
                nm = str(obj.read().m_Name)
            except Exception:
                continue
            if nm == "flagUS":
                tt = obj.read_typetree()
                for k, v in tt.get("m_SavedProperties", {}).get("m_TexEnvs", []):
                    if k == "_MainTex":
                        tex = E.R.resolve(obj, v.get("m_Texture"))
                        if tex and tex.type.name == "Texture2D":
                            flag_rel = "props/cutscene_flag.rgba"
                            save_rgba(flag_rel, tex.read().image.convert("RGBA"))
                break
    if flag_rel and cur_title_font is not None:
        sub = Image.new("L", (900, 100), 0)
        ImageDraw.Draw(sub).text((2, 2), "JOINS THE BATTLE!", font=cur_title_font, fill=255)
        bb = sub.getbbox()
        if bb:
            m = sub.crop(bb)
            rgba = Image.new("RGBA", m.size, (255, 255, 255, 0))
            rgba.putalpha(m)
            save_rgba("props/intro_sub.rgba", rgba)

    intro_lines = [
        "//! Generated by `scripts/extract_bro_defs.py`. Do not edit by hand.",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct BroIntro {",
        "    pub id: usize,",
        "    pub figure: &'static str,",
        "    pub title: &'static str,",
        "    pub bark: Option<&'static str>,",
        "}",
        "",
        f'pub const CUTSCENE_FLAG: Option<&str> = {"Some(\"" + flag_rel + "\")" if flag_rel else "None"};',
        f'pub const CUTSCENE_SUBTITLE: Option<&str> = {"Some(\"props/intro_sub.rgba\")" if flag_rel and cur_title_font is not None else "None"};',
        "pub const INTROS: &[BroIntro] = &[",
    ]
    for idx, fig, title, bark in intros:
        b = f'Some("{bark}")' if bark else "None"
        intro_lines.append(
            f'    BroIntro {{ id: {idx}, figure: "{fig}", title: "{title}", bark: {b} }},'
        )
    intro_lines += [
        "];",
        "",
        "pub fn by_id(id: usize) -> Option<&'static BroIntro> {",
        "    INTROS.iter().find(|b| b.id == id)",
        "}",
        "",
    ]
    (ROOT / "src" / "assets" / "bro_intros.rs").write_text("\n".join(intro_lines))

    out_path = ROOT / "src" / "assets" / "bro_defs.rs"
    out_path.write_text("\n".join(lines))
    print(f"Wrote {out_path} ({len(entries)} bros, {len(missing)} missing)")


if __name__ == "__main__":
    main()
