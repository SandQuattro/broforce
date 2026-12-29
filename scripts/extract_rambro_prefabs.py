#!/usr/bin/env python3
"""
Extract the original Rambro hero sprite sheets and friendly bullet texture
from the locally installed Broforce.app into the git-ignored `assets/local/`.

The frame rectangles used at runtime are not baked into separate images:
`src/player.rs` slices the original 32x32 grid using the same row/column rules
as `TestVanDammeAnim.Animate*Frames` / `SetGunSprite` (reversed via REA).

Usage:
    uv run --with UnityPy --with Pillow python3 scripts/extract_rambro_prefabs.py
"""

from __future__ import annotations

import struct
from pathlib import Path

import UnityPy

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "local"
STREAMING = Path("/Applications/Broforce.app/Contents/Resources/Data/StreamingAssets")

# Texture2D name -> output path (relative to assets/local).
TEXTURES = {
    "RAMBO_anim": "bros/rambro_body.rgba",
    "RAMBRO_gun_anim": "bros/rambro_gun.rgba",
    "Bullet Friendly": "bros/rambro_bullet.rgba",
    # Level 1 gameplay doodads: Satan (PureEvil) and standard Mook Trooper.
    "BROVIL_anim": "enemies/satan_body.rgba",
    "mook2_anim": "enemies/mook_body.rgba",
    "mook_gun_anim": "enemies/mook_gun.rgba",
    # Extraction helicopter prefab sheets and Area Liberated victory screen UI.
    "Helicopter_spin": "props/heli_spin_sheet.rgba",
    "Helicopter_Rotor_Spin": "props/heli_rotor_sheet.rgba",
    "Helicopter_Rotor_Spin_Bloody": "props/heli_rotor_bloody.rgba",
    "Mookcopter_SideBlade": "props/heli_tail_blade.rgba",
    "helicopter_ropeladder": "props/heli_ladder_rung.rgba",
    "areaLiberated": "props/area_liberated.rgba",
    "VictoryScreenTearTop": "props/victory_tear_top.rgba",
    "VictoryScreenTearBottom": "props/victory_tear_bottom.rgba",
    "MenuSelectBarWhiteFilled": "props/victory_panel.rgba",
    "flagUSBright": "props/victory_flag_bright.rgba",
    "pixelFlag": "props/pixel_flag.rgba",
    # Combat VFX sheets: explosions, smoke, muzzle flash, blood, gibs, debris, the marks over the heads.
    "ExplosionBallLarge": "vfx/explosion_large.rgba",
    "ExplosionSmallBall": "vfx/explosion_small.rgba",
    "smoke1": "vfx/smoke.rgba",
    "BloodSprayExplode1": "vfx/blood_explode.rgba",
    "BloodRed": "vfx/blood_drop.rgba",
    "FleshBitSmall3": "vfx/flesh_bit.rgba",
    "DirtShrapnel": "vfx/dirt_shrapnel.rgba",
    "GrassShrapnell1": "vfx/grass_shrapnel.rgba",
    "WoodShrpnell": "vfx/wood_shrapnel.rgba",
    "Metal Shapnel": "vfx/metal_shrapnel.rgba",
    "Muzzle Flash Medium": "vfx/muzzle_flash.rgba",
    "ExclamationMark2": "vfx/exclamation.rgba",
    "QuestionMark2": "vfx/question.rgba",
}

MAGIC = b"BRGA"


def save_rgba(rel: str, img) -> None:
    rgba = img.convert("RGBA")
    w, h = rgba.size
    path = OUT / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "wb") as f:
        f.write(MAGIC)
        f.write(struct.pack("<II", w, h))
        f.write(rgba.tobytes("raw", "RGBA"))


def composite_area_liberated(base_img, mask_img, flag_img):
    """Apply the original Unity `areaLiberated` material shader:
    `_ImageTex = areaLiberated`, `_MaskTex = areaLiberatedMask` (alpha channel),
    `_MainTex2 = flagUSBright` with UV scale=(0.90, 0.25), offset=(0.10, 0.54).
    Fills the 3D letter faces with the bright US flag while preserving the dark
    navy extruded shadow bevel.
    """
    from PIL import Image

    img = base_img.convert("RGBA")
    mask = mask_img.convert("RGBA")
    flag = flag_img.convert("RGBA")
    w, h = img.size
    fw, fh = flag.size
    out = Image.new("RGBA", (w, h))
    ip = img.load()
    mp = mask.load()
    fp = flag.load()
    op = out.load()
    for y in range(h):
        v = 1.0 - (y + 0.5) / h
        fv = (v * 0.25 + 0.54) % 1.0
        fy = min(fh - 1, max(0, int((1.0 - fv) * fh)))
        for x in range(w):
            u = (x + 0.5) / w
            fu = (u * 0.90 + 0.10) % 1.0
            fx = min(fw - 1, max(0, int(fu * fw)))
            r, g, b, a = ip[x, y]
            ma = mp[x, y][3] / 255.0
            if ma > 0.0 and a > 0:
                fr, fg, fb, _ = fp[fx, fy]
                nr = int(r * (1.0 - ma) + (r * fr / 255.0) * ma)
                ng = int(g * (1.0 - ma) + (g * fg / 255.0) * ma)
                nb = int(b * (1.0 - ma) + (b * fb / 255.0) * ma)
                op[x, y] = (nr, ng, nb, a)
            else:
                op[x, y] = (r, g, b, a)
    return out


def main() -> None:
    env = UnityPy.load(str(STREAMING))
    want = set(TEXTURES) | {"areaLiberatedMask"}
    found: dict[str, object] = {}
    for obj in env.objects:
        if obj.type.name != "Texture2D":
            continue
        try:
            data = obj.read()
            name = str(getattr(data, "m_Name", ""))
        except Exception:
            continue
        if name in want and name not in found:
            found[name] = data

    missing = sorted(want - set(found))
    if missing:
        raise SystemExit(f"ERROR: textures not found in Broforce.app: {missing}")

    for name, rel in TEXTURES.items():
        if name == "areaLiberated":
            img = composite_area_liberated(
                found["areaLiberated"].image,
                found["areaLiberatedMask"].image,
                found["flagUSBright"].image,
            )
        else:
            img = found[name].image
        save_rgba(rel, img)
        print(f"Wrote {rel} ({img.width}x{img.height})")


if __name__ == "__main__":
    main()
