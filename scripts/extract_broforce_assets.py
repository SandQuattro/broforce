#!/usr/bin/env python3
"""
Extracts original Broforce pixel-art tilesets, sprites, backgrounds, portraits,
and VFX from a user's locally installed copy of Broforce.app into `assets/local/`.

`assets/local/` is gitignored so copyrighted original assets are never committed
to the repository.

Usage:
    uv run --with UnityPy --with Pillow python3 scripts/extract_broforce_assets.py
    uv run --with UnityPy --with Pillow python3 scripts/extract_broforce_assets.py --app /Applications/Broforce.app
"""

from __future__ import annotations

import argparse
import os
import struct
import sys
from pathlib import Path
from typing import Callable

import UnityPy
from PIL import Image, ImageChops, ImageEnhance

DEFAULT_APP = "/Applications/Broforce.app"
OUT_ROOT = Path(__file__).resolve().parent.parent / "assets" / "local"
MAGIC = b"BRGA"

# Exact 48 BroType slots in enum order (`src/entities/bro.rs`) ->
# (body_anim_texture, gun_anim_texture_or_None, avatar_texture_or_None)
BRO_SHEETS: list[tuple[str, str | None, str | None]] = [
    ("RAMBO_anim", "RAMBRO_gun_anim", "avatar_rambo 1"),                      # 0  Rambro
    ("BROMMANDO_anim", "BROMMANDO_gun_anim", "avatar_commando"),              # 1  Brommando
    ("BABROACUS_anim", "BABROACUS_gun_anim", None),                           # 2  Broracus
    ("CHUCKBRO_anim", "CHUCKBRO_gun_anim", None),                             # 3  Brodell
    ("BROCEWILLIS_anim", "BROCEWILLIS_gun_anim", None),                       # 4  BroHard
    ("MCBROVER_anim", "MCBROVER_gun_anim", None),                             # 5  MacBrover
    ("BLADE_anim", "BLADE_gun_anim", None),                                   # 6  Brade
    ("BRODREAD_anim", "BRODREAD_gun_anim", None),                             # 7  BroDredd
    ("BRONONAMOUS_anim", "BRONONAMOUS_gun_anim", "avatar_willsmith"),         # 8  BroInBlack
    ("SNAKEBROSKIN_anim", "SNAKEBROSKIN_gun_anim", None),                     # 9  Snake
    ("brominator_anim", "brominator_gun_anim", "avatar_brominator"),          # 10 Brominator
    ("BROBOCOP_anim", "BROBOCOP_gun_anim", None),                             # 11 Brobocop
    ("indiannabrones_anim", "indiannabrones_gun_anim", None),                 # 12 Indiana
    ("ash_brolliams_anim", "ash_brolliams_gun_anim", None),                   # 13 Ash
    ("neobro_anim", "neobro_gun_anim", None),                                 # 14 Anderbro
    ("boondockbro_connor_anim", "boondockbro_leeroy_gun_anim", "avatar_boondockbro1"),  # 15 Boondock
    ("Brochete_anim", "Brochete_Gun_anim", None),                             # 16 Brochete
    ("BRONAN_anim", "BRONAN_gun_anim 1", None),                               # 17 Bronan
    ("Ripbro_Anim", "Ellen Ripbro Gun Anim", None),                           # 18 Ripbro
    ("Time Bro Van Damme Anim", "Time Bro Van Damme Gun Anim", None),         # 19 TimeBro
    ("Broniversal Soldier Anim", "Broniversal Soldier Gun Anim", None),       # 20 Broniversal
    ("Col James Brodock anim", "Col James Broddock gun_anim", None),          # 21 Broddock
    ("CherryBroling Anim", "CherryBroling Gun Anim", None),                   # 22 Cherry
    ("BroMax_anim", "BroMax_gun_anim", None),                                 # 23 BroMax
    ("TheBrode_anim", "TheBrode_gun_anim", None),                             # 24 TheBrode
    ("00Bro7_anim", "00Bro7_Gun_anim", None),                                 # 25 DoubleBroSeven
    ("Predabro_anim", "Predabro_gun_anim", None),                             # 26 Brodator
    ("Brocketeer_anim", "Brocketeer_gun_anim", None),                         # 27 Brocketeer
    ("BROVEHEART_anim", "BROVEHEART_gun_anim", None),                         # 28 Broheart
    ("The Brofessional_anim", "The Brofessional gun_anim", None),             # 29 Brofessional
    ("Broden_anim", "Broden_gun_anim", None),                                 # 30 Broden
    ("The Brolander_anim", "The Brolander_gun_anim", None),                   # 31 Brolander
    ("DirtyHarry_anim", "DirtyHarry_Gun_anim", None),                         # 32 DirtyBrory
    ("TANKBRO_ANIM", "TankBro_gun_anim", None),                               # 33 TankBro
    ("BroLee_anim", "BroLee_gun_anim", None),                                 # 34 BroLee
    ("Xebro_anim", "Xebro_gun_anim", None),                                   # 35 Xebro
    ("DemolitionBro_anim", "DemolitionBro_gun_anim", "avatar_DemolitionBro"), # 36 DemolitionBro
    ("BroGummer_anim", "BroGummer_gun_anim", "avatar_BroGummer"),             # 37 BurtBrommer
    ("BrondleFly_anim", "BrondleFly_gun_anim", None),                         # 38 SethBrondle
    ("Broffy_animFlex", "Broffy_gun_anim", "avatar_Broffy"),                  # 39 Broffy
    ("Desperabro_anim", "Desperabro_gun_anim", "avatar_Desperabro"),          # 40 Desperabro
    ("BroneyRoss_anim", "BroneyRoss_gun_anim", None),                         # 41 BroneyRoss
    ("LeeBroxmass_anim", "LeeBroxmass_gun_anim", None),                       # 42 LeeBroxmas
    ("BronnarJensen_anim", "BronnarJensen_gun_anim", None),                   # 43 BronnarJensen
    ("HaleTheBro_anim", "HaleTheBro_gun_anim", None),                         # 44 BroCaesar
    ("Broc_anim", "Broc_gun_anim", None),                                     # 45 BroctorDeath
    ("TollBroad_anim", "TollBroad_gun_anim", None),                           # 46 TollBroad
    ("TrentBroser_anim", "TrentBroser_gun_anim", None),                       # 47 TrentBroser
]


def save_rgba(rel_path: str, img: Image.Image) -> None:
    rgba = img.convert("RGBA")
    w, h = rgba.size
    out = OUT_ROOT / rel_path
    out.parent.mkdir(parents=True, exist_ok=True)
    with open(out, "wb") as f:
        f.write(MAGIC)
        f.write(struct.pack("<II", w, h))
        f.write(rgba.tobytes("raw", "RGBA"))


def avg_rgb(img: Image.Image) -> tuple[float, float, float]:
    rgba = img.convert("RGBA")
    raw = rgba.tobytes("raw", "RGBA")
    r_s = g_s = b_s = cnt = 0
    for i in range(0, len(raw), 4):
        if raw[i + 3] > 128:
            r_s += raw[i]
            g_s += raw[i + 1]
            b_s += raw[i + 2]
            cnt += 1
    if cnt == 0:
        return (0.0, 0.0, 0.0)
    return (r_s / cnt, g_s / cnt, b_s / cnt)


def pick_variant(
    candidates: list[Image.Image],
    scorer: Callable[[Image.Image], float] | None = None,
) -> Image.Image:
    if len(candidates) == 1 or scorer is None:
        return candidates[0]
    return max(candidates, key=scorer)


def load_textures(app_path: Path) -> tuple[dict[str, list[Image.Image]], dict[int, Image.Image]]:
    bundle = app_path / "Contents" / "Resources" / "Data" / "StreamingAssets" / "sharedtextures.assetbundle"
    if not bundle.exists():
        sys.exit(f"ERROR: Could not find Broforce bundle at {bundle}")

    print(f"Loading {bundle} ...")
    env = UnityPy.load(str(bundle))
    bank: dict[str, list[Image.Image]] = {}
    by_id: dict[int, Image.Image] = {}
    for obj in env.objects:
        if obj.type.name == "Texture2D":
            d = obj.read()
            name = getattr(d, "m_Name", None)
            if not name:
                continue
            try:
                img = d.image.convert("RGBA")
                bank.setdefault(name, []).append(img)
                by_id[obj.path_id] = img
            except Exception:
                continue
    print(f"Loaded {sum(len(v) for v in bank.values())} Texture2D objects ({len(bank)} unique names).")
    return bank, by_id


def slice_cell(sheet: Image.Image, col: int, row: int, cw: int = 32, ch: int = 32) -> Image.Image:
    x0 = col * cw
    y0 = row * ch
    if x0 + cw > sheet.width or y0 + ch > sheet.height:
        return Image.new("RGBA", (cw, ch), (0, 0, 0, 0))
    return sheet.crop((x0, y0, x0 + cw, y0 + ch))


def align_cell_32(cell_img: Image.Image, dy: int) -> Image.Image:
    """Shifts a 32x32 (or wider centered) original Broforce cell vertically by `dy` onto 32x32."""
    out = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
    if cell_img.width > 32:
        # Wide sword/weapon sheets (63x32 or 64x32 like Bronan, Broheart, Xebro):
        # keep character-aligned center-right region so blade arcs stay unclipped.
        x0 = (cell_img.width - 32) // 2
        cell_img = cell_img.crop((x0, 0, x0 + 32, min(32, cell_img.height)))
    elif cell_img.size != (32, 32):
        cell_img = cell_img.resize((32, 32), Image.Resampling.NEAREST)
    # Shift vertically by dy (positive moves down toward row 23 where boots meet grass)
    src_y0 = max(0, -dy)
    dst_y0 = max(0, dy)
    copy_h = min(32 - src_y0, 32 - dst_y0)
    if copy_h > 0:
        out.alpha_composite(cell_img.crop((0, src_y0, 32, src_y0 + copy_h)), (0, dst_y0))
    return out


def extract_body_and_gun_frames(
    body_sheet: Image.Image,
    gun_sheet: Image.Image | None,
    cell: int = 32,
) -> dict[str, Image.Image]:
    """
    Extracts authentic 2-layer original Broforce 32x32 animations:
      - Body: idle, run_0..3 (real Row 1 run cycle), jump (Row 3), climb (Row 5)
      - Gun:  gun_idle (col 0, row 0), gun_fire_0..2 (real firing/slash/muzzle-flash frames!)
    Both body and gun share the exact same vertical boot-alignment shift `dy` so
    hands, weapons, muzzle flashes, and sword arcs stay 100% pixel-aligned.
    """
    max_row = (body_sheet.height // cell) - 1
    idle_raw = slice_cell(body_sheet, 0, 0, cell, cell)
    bb = idle_raw.getbbox()
    # Align bottom boot pixel to row 23 of 32x32 (center=16 -> 23-16 = 7.0 == PLAYER_HALF_H!)
    boot_y = bb[3] if bb else 30
    dy = 23 - boot_y

    def get_body(c: int, r: int) -> Image.Image:
        raw = slice_cell(body_sheet, c, r, cell, cell)
        if raw.getbbox() is None:
            raw = idle_raw
        return align_cell_32(raw, dy)

    run_row = 1 if max_row >= 1 else 0
    run_cols = [0, 2, 4, 6] if run_row == 1 else [0, 1, 2, 1]
    runs = [get_body(c, run_row) for c in run_cols]

    jump_raw = slice_cell(body_sheet, 2, min(3, max_row), cell, cell)
    if jump_raw.getbbox() is None:
        jump_raw = slice_cell(body_sheet, 0, min(4, max_row), cell, cell)
    if jump_raw.getbbox() is None:
        jump_raw = idle_raw
    jump = align_cell_32(jump_raw, dy)

    climb_raw = slice_cell(body_sheet, 1, min(5, max_row), cell, cell)
    if climb_raw.getbbox() is None:
        climb_raw = slice_cell(body_sheet, 0, min(5, max_row), cell, cell)
    if climb_raw.getbbox() is None:
        climb_raw = jump_raw
    climb = align_cell_32(climb_raw, dy)

    # Extract authentic multi-frame gun firing / slash animation from *_gun_anim!
    empty_32 = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
    if gun_sheet is not None:
        # Handle 32x32 (1024/512 wide), 63x32 (2016 wide: Bronan/Xebro), and 64x32 (2048 wide: Broheart)
        if gun_sheet.width == 2016:
            gw, gh = 63, 32
        elif gun_sheet.width == 2048:
            gw, gh = 64, 32
        else:
            gw, gh = 32, min(32, gun_sheet.height)
        g_idle_raw = slice_cell(gun_sheet, 0, 0, gw, gh)
        gun_idle = align_cell_32(g_idle_raw, dy)
        # Collect populated firing/slash frames from row 0 cols 1..7
        fire_raws: list[Image.Image] = []
        max_cols = min(8, gun_sheet.width // gw)
        for c in range(1, max_cols):
            cell_g = slice_cell(gun_sheet, c, 0, gw, gh)
            if cell_g.getbbox() is not None:
                fire_raws.append(align_cell_32(cell_g, dy))
        if not fire_raws:
            fire_raws = [gun_idle]
        if len(fire_raws) >= 4:
            # Spread across early/mid/peak frames (e.g. Brominator spin-up -> huge fireball, Blade full katana arc!)
            gun_fires = [fire_raws[0], fire_raws[len(fire_raws) // 2], fire_raws[-1]]
        else:
            while len(fire_raws) < 3:
                fire_raws.append(fire_raws[-1])
            gun_fires = fire_raws[:3]
    else:
        gun_idle = empty_32
        gun_fires = [empty_32, empty_32, empty_32]

    return {
        "idle": align_cell_32(idle_raw, dy),
        "run_0": runs[0],
        "run_1": runs[1],
        "run_2": runs[2],
        "run_3": runs[3],
        "jump": jump,
        "climb": climb,
        "gun_idle": gun_idle,
        "gun_fire_0": gun_fires[0],
        "gun_fire_1": gun_fires[1],
        "gun_fire_2": gun_fires[2],
    }


def make_portrait_26(
    body_sheet: Image.Image,
    avatar_sheet: Image.Image | None,
    firing: bool = False,
) -> Image.Image:
    """Produces a crisp 26x26 transparent-background HUD portrait (calm or gritting-teeth firing)."""
    if avatar_sheet is not None:
        # Broforce avatar_* (128x64): cell 0 (0,32) = calm, cell 1 (32,32) = screaming firing face!
        x0 = 32 if firing else 0
        src = avatar_sheet.crop((x0, 32, x0 + 32, 64))
        if src.getbbox() is None:
            src = avatar_sheet.crop((0, 32, 32, 64))
        if src.getbbox() is None:
            src = avatar_sheet.crop((0, 0, 32, 32))
        bb = src.getbbox()
        if bb is not None:
            cropped = src.crop(
                (max(0, bb[0] - 1), max(0, bb[1] - 1), min(32, bb[2] + 1), min(32, bb[3]))
            )
            return cropped.resize((26, 26), Image.Resampling.NEAREST)

    # Fallback for bros without standalone avatar_*: crop crisp 2x head/shoulders from original *_anim
    cell = slice_cell(body_sheet, 0, 0, 32, 32)
    bb = cell.getbbox()
    bg = Image.new("RGBA", (26, 26), (0, 0, 0, 0))
    if bb is None:
        return bg
    cx = (bb[0] + bb[2]) // 2
    x0 = max(0, cx - 6)
    y0 = max(0, bb[1] - 1)
    head = cell.crop((x0, y0, x0 + 13, y0 + 13)).resize((26, 26), Image.Resampling.NEAREST)
    if firing:
        # Warm golden muzzle-flash jaw lift + 1px battle recoil!
        head = ImageEnhance.Brightness(head).enhance(1.18)
        bg.alpha_composite(head, (0, 1))
    else:
        bg.alpha_composite(head)
    return bg


def extract_parallax(bank: dict[str, list[Image.Image]]) -> None:
    p = bank["parallax_Jungle_Daylight"][0]

    # 1. Bright Broforce tropical sky gradient + soft stylized pixel clouds (512x512)
    sky = Image.new("RGBA", (512, 512))
    grad = p.crop((390, 0, 500, 256)).resize((512, 512), Image.Resampling.NEAREST)
    sky.alpha_composite(grad)
    cloud_strip = p.crop((0, 64, 192, 160))
    for cx, cy in [(14, 152), (176, 174), (332, 144)]:
        sky.alpha_composite(cloud_strip, (cx, cy))
    save_rgba("env/bg_sky.rgba", sky)

    # 2. Far hazy pale-blue & mid-blue jungle silhouettes rising behind cliffs (512x300)
    mtns = Image.new("RGBA", (512, 300), (0, 0, 0, 0))
    far_1 = p.crop((512, 148, 622, 356))
    far_2 = p.crop((634, 148, 742, 356))
    far_3 = p.crop((754, 148, 862, 356))
    for img_part, x, y in [(far_1, 0, 12), (far_2, 136, 4), (far_3, 272, 14), (far_1, 396, 8)]:
        mtns.alpha_composite(img_part, (x, y))
    mid_hill_a = p.crop((516, 356, 766, 486))
    mid_hill_b = p.crop((772, 356, 1020, 486))
    mtns.alpha_composite(mid_hill_a, (0, 118))
    mtns.alpha_composite(mid_hill_b, (256, 118))
    # Solid hazy blue valley base below distant hills
    mid_fill = Image.new("RGBA", (512, 64), (82, 136, 186, 255))
    mtns.alpha_composite(mid_fill, (0, 236))
    save_rgba("env/bg_mountains.rgba", mtns)

    # 3. Near dark teal-blue tropical jungle canopy & dense palm treeline (512x288)
    trees = Image.new("RGBA", (512, 288), (0, 0, 0, 0))
    dark_1 = p.crop((0, 360, 138, 514))
    dark_2 = p.crop((140, 360, 276, 514))
    dark_3 = p.crop((280, 360, 412, 514))
    # Upper horizon treeline rising behind truck, palms, and cliffs
    trees.alpha_composite(dark_1, (0, 18))
    trees.alpha_composite(dark_2, (124, 12))
    trees.alpha_composite(dark_3, (252, 20))
    trees.alpha_composite(dark_1, (376, 14))
    # Midground palm silhouettes along the treeline
    palm_row = p.crop((190, 566, 444, 672))
    trees.alpha_composite(palm_row, (28, 76))
    trees.alpha_composite(palm_row, (268, 80))
    # Deep chasm foliage beneath bridges (lush layered canopies — ZERO flat horizontal bar!)
    deep_1 = ImageEnhance.Brightness(dark_2).enhance(0.76)
    deep_2 = ImageEnhance.Brightness(dark_3).enhance(0.74)
    deep_3 = ImageEnhance.Brightness(dark_1).enhance(0.72)
    trees.alpha_composite(deep_1, (0, 138))
    trees.alpha_composite(deep_2, (132, 134))
    trees.alpha_composite(deep_3, (260, 142))
    trees.alpha_composite(deep_1, (382, 136))
    save_rgba("env/bg_trees.rgba", trees)


def extract_terrain_and_decor(
    bank: dict[str, list[Image.Image]],
    by_id: dict[int, Image.Image],
) -> None:
    jd = bank["jungle_dirt"][0]  # 128x128 (8x8 of 16x16)
    # Sunlit warm khaki-olive temple stone sheet (NOT the dark variant!)
    tb = by_id.get(1866454214263770877) or pick_variant(
        bank["temple_bricks"], lambda im: sum(avg_rgb(im))
    )
    tbe = bank["temple_bricks_Edges"][0]  # 128x128

    # Seamless 4x3 (12-cell) interior earth block from jungle_dirt (0..64, 0..48)!
    # Indexing by (2 - y % 3) * 4 + (x % 4) matches original Broforce's continuous rock surface
    # including the authentic embedded skulls & pebbles on row 2!
    earth_variants = []
    for row in range(3):
        for col in range(4):
            cell = ImageEnhance.Brightness(
                jd.crop((col * 16, row * 16, (col + 1) * 16, (row + 1) * 16))
            ).enhance(1.14)
            earth_variants.append(cell)
    for i, ev in enumerate(earth_variants):
        save_rgba(f"env/dirt_inner_{i}.rgba", ev)

    # Real Broforce overhanging grass strips from jungle_dirt top-right (16x8)
    grass_overlays = [
        jd.crop((80, 0, 96, 8)),
        jd.crop((96, 0, 112, 8)),
        jd.crop((112, 0, 128, 8)),
        jd.crop((80, 16, 96, 24)),
    ]

    # Real Broforce chunky bumpy dirt crust edge strips from jungle_dirt row 3 & 4!
    # In jungle_dirt, y=48..57 has the warm bumpy rock/dirt crust whose scalloped outer rim points DOWN;
    # rotating/flipping it onto exposed W, E, N, S faces eliminates all sharp 90-degree tile edges!
    crust_strips = [
        ImageEnhance.Brightness(jd.crop((0, 48, 16, 56))).enhance(1.16),
        ImageEnhance.Brightness(jd.crop((16, 48, 32, 56))).enhance(1.16),
        ImageEnhance.Brightness(jd.crop((32, 48, 48, 56))).enhance(1.16),
        ImageEnhance.Brightness(jd.crop((48, 48, 64, 56))).enhance(1.16),
    ]
    under_strips = [
        ImageEnhance.Brightness(jd.crop((0, 58, 16, 66))).enhance(1.12),
        ImageEnhance.Brightness(jd.crop((16, 58, 32, 66))).enhance(1.12),
    ]

    # Build 20x20 organic auto-tiles (16x16 core at 2..18 + 2px rocky/grass bleed on exposed faces
    # and rounded outer corners — ZERO razor-sharp square corners!)
    def round_corner(px_acc, cx: int, cy: int, dx: int, dy: int) -> None:
        # Softly bevel a 3px rounded corner at (cx, cy) stepping inward along (dx, dy)
        for ox, oy in [(0, 0), (dx, 0), (0, dy), (dx * 2, 0), (0, dy * 2), (dx, dy)]:
            px_acc[cx + ox, cy + oy] = (0, 0, 0, 0)

    for mask in range(16):
        has_n = (mask & 1) != 0
        has_e = (mask & 2) != 0
        has_s = (mask & 4) != 0
        has_w = (mask & 8) != 0

        crust_base = crust_strips[mask % len(crust_strips)]
        under_base = under_strips[mask % len(under_strips)]
        # Vertical crusts: bumpy scalloped edge points outward (left for W, right for E)
        crust_w = crust_base.transpose(Image.Transpose.ROTATE_270)
        crust_e = crust_base.transpose(Image.Transpose.ROTATE_90)
        crust_n = crust_base.transpose(Image.Transpose.FLIP_TOP_BOTTOM)

        for is_grass in (False, True):
            tile = Image.new("RGBA", (20, 20), (0, 0, 0, 0))
            core = earth_variants[mask % 4].copy()
            tile.paste(core, (2, 2))
            px = tile.load()

            # 1. Round off exposed outer corners on the 16x16 core BEFORE crust layering
            if not has_n and not has_w:
                round_corner(px, 2, 2, 1, 1)
            if not has_n and not has_e:
                round_corner(px, 17, 2, -1, 1)
            if not has_s and not has_w:
                round_corner(px, 2, 17, 1, -1)
            if not has_s and not has_e:
                round_corner(px, 17, 17, -1, -1)

            # 2. Layer real organic rocky/earthy crusts onto every exposed side (bulging 1-2px out!)
            if not has_s:
                # Carve irregular bumpy underside + attach dark overhanging earth lip
                u_crop = under_base.copy()
                if not has_w:
                    upx = u_crop.load()
                    for uy in range(8):
                        upx[0, uy] = (0, 0, 0, 0)
                        if uy >= 4:
                            upx[1, uy] = (0, 0, 0, 0)
                if not has_e:
                    upx = u_crop.load()
                    for uy in range(8):
                        upx[15, uy] = (0, 0, 0, 0)
                        if uy >= 4:
                            upx[14, uy] = (0, 0, 0, 0)
                tile.alpha_composite(u_crop, (2, 12))

            if not has_w:
                cw = crust_w.copy()
                cpx = cw.load()
                if not has_n:
                    for cx in range(8):
                        cpx[cx, 0] = (0, 0, 0, 0)
                        if cx < 4:
                            cpx[cx, 1] = (0, 0, 0, 0)
                if not has_s:
                    for cx in range(8):
                        cpx[cx, 15] = (0, 0, 0, 0)
                        if cx < 4:
                            cpx[cx, 14] = (0, 0, 0, 0)
                tile.alpha_composite(cw, (0, 2))

            if not has_e:
                ce = crust_e.copy()
                cpx = ce.load()
                if not has_n:
                    for cx in range(8):
                        cpx[cx, 0] = (0, 0, 0, 0)
                        if cx >= 4:
                            cpx[cx, 1] = (0, 0, 0, 0)
                if not has_s:
                    for cx in range(8):
                        cpx[cx, 15] = (0, 0, 0, 0)
                        if cx >= 4:
                            cpx[cx, 14] = (0, 0, 0, 0)
                tile.alpha_composite(ce, (12, 2))

            if not has_n:
                if is_grass:
                    g = grass_overlays[mask % len(grass_overlays)]
                    tile.alpha_composite(g, (2, 1))
                    # Wrap overhanging vivid green grass blades softly around exposed cliff corners!
                    gpx = tile.load()
                    if not has_w:
                        for gy, col in [(2, (98, 178, 52, 255)), (3, (74, 142, 38, 255)), (4, (54, 108, 28, 255))]:
                            gpx[1, gy] = col
                            gpx[2, gy + 1] = col
                    if not has_e:
                        for gy, col in [(2, (98, 178, 52, 255)), (3, (74, 142, 38, 255)), (4, (54, 108, 28, 255))]:
                            gpx[18, gy] = col
                            gpx[17, gy + 1] = col
                else:
                    cn = crust_n.copy()
                    cpx = cn.load()
                    if not has_w:
                        for cy in range(8):
                            cpx[0, cy] = (0, 0, 0, 0)
                            if cy < 4:
                                cpx[1, cy] = (0, 0, 0, 0)
                    if not has_e:
                        for cy in range(8):
                            cpx[15, cy] = (0, 0, 0, 0)
                            if cy < 4:
                                cpx[14, cy] = (0, 0, 0, 0)
                    tile.alpha_composite(cn, (2, 0))

            save_rgba(f"env/{'grass' if is_grass else 'dirt'}_{mask}.rgba", tile)

    # Cracked dirt (darkened earth with jagged fracture)
    dirt_cracked = ImageEnhance.Brightness(earth_variants[1]).enhance(0.75)
    dc_px = dirt_cracked.load()
    for x, y in [(3, 3), (4, 4), (5, 5), (6, 6), (7, 7), (8, 8), (9, 9), (10, 10), (6, 7), (5, 8), (10, 6)]:
        dc_px[x, y] = (14, 14, 10, 255)
    save_rgba("env/dirt_cracked.rgba", dirt_cracked)

    # Real Broforce sunlit khaki-olive temple/fortress stone 16-mask auto-tiles!
    # Matches ref_2.jpg & ref_3.jpg: bright beveled khaki slabs, carved temple masonry, mossy roof/underside.
    stone_center = ImageEnhance.Brightness(tb.crop((16, 48, 32, 64))).enhance(1.18)
    stone_center_alt = ImageEnhance.Brightness(tb.crop((64, 48, 80, 64))).enhance(1.18)
    stone_top = ImageEnhance.Brightness(tb.crop((32, 0, 48, 16))).enhance(1.16)
    stone_tl = ImageEnhance.Brightness(tb.crop((0, 0, 16, 16))).enhance(1.16)
    stone_tr = ImageEnhance.Brightness(tb.crop((96, 0, 112, 16))).enhance(1.16)
    stone_left = ImageEnhance.Brightness(tb.crop((0, 16, 16, 32))).enhance(1.16)
    stone_right = ImageEnhance.Brightness(tb.crop((96, 16, 112, 32))).enhance(1.16)
    stone_bottom = ImageEnhance.Brightness(tb.crop((32, 80, 48, 96))).enhance(1.14)
    stone_moss = tbe.crop((80, 0, 96, 16))
    for mask in range(16):
        has_n = (mask & 1) != 0
        has_e = (mask & 2) != 0
        has_s = (mask & 4) != 0
        has_w = (mask & 8) != 0
        if not has_n and not has_w:
            tile = stone_tl.copy()
        elif not has_n and not has_e:
            tile = stone_tr.copy()
        elif not has_n:
            tile = stone_top.copy()
        elif not has_s:
            tile = stone_bottom.copy()
        elif not has_w:
            tile = stone_left.copy()
        elif not has_e:
            tile = stone_right.copy()
        else:
            tile = (stone_center if mask % 2 == 0 else stone_center_alt).copy()
        px = tile.load()
        if not has_w:
            for y in range(16):
                px[0, y] = (30, 32, 22, 255)
        if not has_e:
            for y in range(16):
                px[15, y] = (30, 32, 22, 255)
        # Gently chisel exposed outer stone corners so blocks never read as harsh raw rectangles
        if not has_n and not has_w:
            px[0, 0] = (0, 0, 0, 0)
            px[1, 0] = (0, 0, 0, 0)
            px[0, 1] = (0, 0, 0, 0)
        if not has_n and not has_e:
            px[15, 0] = (0, 0, 0, 0)
            px[14, 0] = (0, 0, 0, 0)
            px[15, 1] = (0, 0, 0, 0)
        if not has_s and not has_w:
            px[0, 15] = (0, 0, 0, 0)
            px[1, 15] = (0, 0, 0, 0)
            px[0, 14] = (0, 0, 0, 0)
        if not has_s and not has_e:
            px[15, 15] = (0, 0, 0, 0)
            px[14, 15] = (0, 0, 0, 0)
            px[15, 14] = (0, 0, 0, 0)
        if not has_n and has_e and has_w:
            tile.alpha_composite(stone_moss)
        save_rgba(f"env/stone_{mask}.rgba", tile)

    stone_cracked = ImageEnhance.Brightness(tb.crop((160, 32, 176, 48))).enhance(0.9)
    save_rgba("env/stone_cracked.rgba", stone_cracked)

    # Bedrock (dark deep jungle rock)
    bedrock = ImageEnhance.Brightness(earth_variants[0]).enhance(0.55)
    save_rgba("env/bedrock.rgba", bedrock)

    # Recessed cave earth backwalls directly from original jungle_destroyeddirt!
    jdd = bank["jungle_destroyeddirt"][0]
    bw_earth_0 = Image.new("RGBA", (16, 16), (20, 20, 13, 255))
    bw_earth_0.alpha_composite(ImageEnhance.Brightness(jdd.crop((16, 16, 32, 32))).enhance(0.82))
    bw_earth_1 = Image.new("RGBA", (16, 16), (20, 20, 13, 255))
    bw_earth_1.alpha_composite(ImageEnhance.Brightness(jdd.crop((112, 16, 128, 32))).enhance(0.82))
    save_rgba("env/backwall_earth_0.rgba", bw_earth_0)
    save_rgba("env/backwall_earth_1.rgba", bw_earth_1)

    tbd_dark = by_id.get(2701584331463573518) or tb
    bw_base_0 = Image.new("RGBA", (16, 16), (18, 20, 14, 255))
    bw_base_0.alpha_composite(ImageEnhance.Brightness(tbd_dark.crop((16, 48, 32, 64))).enhance(0.72))
    bw_base_1 = Image.new("RGBA", (16, 16), (18, 20, 14, 255))
    bw_base_1.alpha_composite(ImageEnhance.Brightness(tbd_dark.crop((48, 48, 64, 64))).enhance(0.68))
    bw_window = bw_base_0.copy()
    w_px = bw_window.load()
    for y in range(4, 11):
        for x in range(3, 13):
            if x in (6, 9):
                w_px[x, y] = (18, 20, 14, 255)
            else:
                w_px[x, y] = (54, 96, 126, 255)
    save_rgba("env/backwall_bunker_0.rgba", bw_base_0)
    save_rgba("env/backwall_bunker_1.rgba", bw_base_1)
    save_rgba("env/backwall_window.rgba", bw_window)

    # Open wooden X-truss bridge from bridge_B (path_id=5504173490031875079, cell (0, 176, 16, 192))!
    br_sheet = by_id.get(5504173490031875079) or pick_variant(
        bank["bridge"], lambda im: 1000.0 if im.size == (256, 256) else 0.0
    )
    wood_bridge = br_sheet.crop((0, 176, 16, 192))
    save_rgba("env/wood_bridge.rgba", wood_bridge)

    # Matching wooden bridge top handrail (horizontal beam + fence posts sitting above the deck!)
    rail = Image.new("RGBA", (16, 8), (0, 0, 0, 0))
    deck_strip = wood_bridge.crop((0, 0, 16, 3))
    rail.alpha_composite(deck_strip, (0, 2))
    rpx = rail.load()
    for px_x in (2, 3, 12, 13):
        for py_y in range(1, 8):
            rpx[px_x, py_y] = (138, 102, 66, 255) if px_x in (2, 12) else (78, 52, 32, 255)
    save_rgba("env/wood_bridge_rail.rgba", rail)

    wood_crate = bank["crate"][0].crop((0, 0, 16, 16))
    save_rgba("env/wood_crate.rgba", wood_crate)
    save_rgba("env/wood_cracked.rgba", ImageEnhance.Brightness(wood_crate).enhance(0.72))

    ladder = bank["woodenladder"][0].crop((0, 0, 16, 16))
    save_rgba("env/ladder.rgba", ladder)

    spikes = bank["Spikes Infront"][0].crop((0, 16, 16, 32))
    save_rgba("env/tile_spikes.rgba", spikes)

    # Ice tile (tinted crisp crystalline block from temple stone)
    ice = Image.new("RGBA", (16, 16), (176, 224, 248, 255))
    ice_tex = ImageEnhance.Brightness(stone_center).enhance(1.5)
    ice = ImageChops.multiply(ice_tex, ice)
    save_rgba("env/tile_ice.rgba", ice)

    # Lush emerald jungle bush: crossed double-frond cluster from daylight jungle_lush_fern001!
    fern = by_id.get(-1878635286661971261) or pick_variant(
        bank["jungle_lush_fern001"], lambda im: avg_rgb(im)[1] - avg_rgb(im)[0]
    )
    fbb = fern.getbbox() or (2, 10, 30, 32)
    f_one = fern.crop(fbb).resize((18, 14), Image.Resampling.NEAREST)
    bush_cluster = Image.new("RGBA", (28, 16), (0, 0, 0, 0))
    bush_cluster.alpha_composite(f_one.transpose(Image.Transpose.FLIP_LEFT_RIGHT), (0, 2))
    bush_cluster.alpha_composite(f_one, (10, 2))
    bush_cluster.alpha_composite(f_one.resize((16, 14), Image.Resampling.NEAREST), (6, 0))
    save_rgba("env/bush.rgba", bush_cluster)

    # Damaged/shredded jungle bush from original jungle_lush_fern001_Damaged!
    fern_dmg = by_id.get(-6666983808862270402) or bank["jungle_lush_fern001_Damaged"][0]
    fdbb = fern_dmg.getbbox() or (2, 12, 30, 32)
    fd_one = fern_dmg.crop(fdbb).resize((16, 12), Image.Resampling.NEAREST)
    bush_dmg = Image.new("RGBA", (28, 16), (0, 0, 0, 0))
    bush_dmg.alpha_composite(fd_one.transpose(Image.Transpose.FLIP_LEFT_RIGHT), (1, 4))
    bush_dmg.alpha_composite(fd_one, (11, 4))
    save_rgba("env/bush_damaged.rgba", bush_dmg)

    # Iconic vertical hanging green cliff vines & U-loop vine directly from jungle_dirt!
    vine_long = jd.crop((88, 32, 104, 48))
    vine_short = jd.crop((100, 16, 120, 28)).resize((16, 10), Image.Resampling.NEAREST)
    save_rgba("env/vine_long.rgba", vine_long)
    save_rgba("env/vine_short.rgba", vine_short)

    # Real Broforce grey oil drum stack (two drums side-by-side from oilbarrel 16x32!)
    oil = bank["oilbarrel"][0].crop((0, 16, 16, 32))
    drums = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    oil_half = oil.resize((8, 14), Image.Resampling.NEAREST)
    drums.alpha_composite(oil_half, (0, 2))
    drums.alpha_composite(oil_half, (8, 2))
    save_rgba("env/bg_drums.rgba", drums)

    # Warm wooden supply crate stack from Forest Doodads / crate
    bg_crate = ImageEnhance.Brightness(wood_crate).enhance(0.78)
    save_rgba("env/bg_crate.rgba", bg_crate)

    # Wooden tutorial signpost directly from original SignPost (256x32 -> cell 0) + skullspike2!
    sign_raw = bank["SignPost"][0].crop((0, 0, 16, 32))
    sbb = sign_raw.getbbox() or (0, 6, 16, 32)
    save_rgba("env/sign_post.rgba", sign_raw.crop(sbb).resize((16, 20), Image.Resampling.NEAREST))

    # Iconic skull-on-stick with crimson ribbon directly from skullspike2 (16x32, OutdoorDoodad before bridge!)
    spike_raw = bank["skullspike2"][0]
    save_rgba("env/skull_spike.rgba", spike_raw)

    # Iconic crimson devil-horns rooftop banner directly from SatanFlag (7928764716123365178)!
    satan_flag = by_id.get(7928764716123365178) or bank["SatanFlag"][0]
    sf_cell = satan_flag.crop((0, 0, 32, 32))
    sf_bb = sf_cell.getbbox() or (4, 0, 28, 32)
    save_rgba("env/outpost_banner.rgba", sf_cell.crop(sf_bb).resize((20, 26), Image.Resampling.NEAREST))

    # Authentic friendly US-flag Broforce delivery truck directly from `Truck` (1113x128)!
    # Frame 10 (963..1054) is the pristine opening-cliff truck; frame 0 (2..93) is the battle-bloodied state!
    bro_truck = bank["Truck"][0]
    truck_clean = bro_truck.crop((963, 0, 1054, 64))
    tc_bb = truck_clean.getbbox() or (0, 8, 91, 64)
    save_rgba("env/spawn_truck.rgba", truck_clean.crop(tc_bb).resize((72, 48), Image.Resampling.NEAREST))

    truck_wreck = bro_truck.crop((2, 0, 93, 64))
    tw_bb = truck_wreck.getbbox() or (0, 8, 91, 64)
    save_rgba("env/spawn_truck_wrecked.rgba", truck_wreck.crop(tw_bb).resize((72, 48), Image.Resampling.NEAREST))

    # Native 1:1 pixel-aligned Broforce tropical palm stacks (zero distortion, exact hanging skull vine!):
    # 1. Foreground tall curved palm with hanging skull (`Tree_Trunk_1` + `Tree_Top_1_Front` + `Tree_Top_1_Extra`)
    trunk_fg = by_id.get(-5644770934143263926) or pick_variant(
        bank["Tree_Trunk_1"], lambda im: avg_rgb(im)[1]
    )
    crown_fg = by_id.get(4389525835998088141) or pick_variant(
        bank["Tree_Top_1_Front"], lambda im: avg_rgb(im)[1]
    )
    extra_skull = by_id.get(-5754913417468179053) or bank["Tree_Top_1_Extra"][0]

    palm_tall_full = Image.new("RGBA", (128, 128), (0, 0, 0, 0))
    palm_tall_full.alpha_composite(trunk_fg)
    palm_tall_full.alpha_composite(crown_fg)
    palm_tall_full.alpha_composite(extra_skull)
    pt_bb = palm_tall_full.getbbox() or (40, 24, 96, 128)
    save_rgba("env/palm_tall.rgba", palm_tall_full.crop(pt_bb))

    # 2. Atmospheric background palm (`TreeBackground = 19`): slightly shorter + cooler jungle-teal haze!
    trunk_bg = by_id.get(-6446222694794343039) or trunk_fg
    palm_bg_full = Image.new("RGBA", (128, 128), (0, 0, 0, 0))
    palm_bg_full.alpha_composite(trunk_bg)
    palm_bg_full.alpha_composite(crown_fg)
    palm_bg_full.alpha_composite(extra_skull)
    pb_bb = palm_bg_full.getbbox() or (44, 28, 94, 128)
    palm_bg_crop = palm_bg_full.crop(pb_bb)
    # Apply subtle atmospheric blue-teal depth tint matching original TreeBackground layer
    haze = Image.new("RGBA", palm_bg_crop.size, (150, 194, 224, 255))
    palm_bg_tinted = ImageChops.multiply(palm_bg_crop, haze)
    save_rgba("env/palm_short.rgba", palm_bg_tinted)

    # Charred leafless palm trunk after gunfire/explosion (Tree_Trunk_1 Burning)!
    trunk_burn = by_id.get(4066337874373330128) or bank["Tree_Trunk_1 Burning"][0]
    tb_bb = trunk_burn.getbbox() or (32, 36, 96, 128)
    tb_crop = trunk_burn.crop(tb_bb)
    burnt_canvas = Image.new("RGBA", (48, 68), (0, 0, 0, 0))
    bth = 54
    btw = max(12, int(tb_crop.width * bth / max(1, tb_crop.height)))
    burnt_canvas.alpha_composite(tb_crop.resize((btw, bth), Image.Resampling.NEAREST), ((48 - btw) // 2, 68 - bth))
    save_rgba("env/palm_burnt.rgba", burnt_canvas)


def extract_props_and_bosses(bank: dict[str, list[Image.Image]]) -> None:
    # Red skull explosive barrel (16x16 bottom half of 16x32)
    save_rgba("props/barrel.rgba", bank["explodingbarrel"][0].crop((0, 16, 16, 32)))
    save_rgba("props/barrel_lit.rgba", bank["explodingbarrel Warning"][0].crop((0, 16, 16, 32)))

    # Bro cage (left 32x32 intact, broken = top/bottom sheared bars)
    cage_sheet = pick_variant(bank["cage"], lambda im: 1000.0 if im.size == (64, 32) else 0.0)
    cage_closed = cage_sheet.crop((0, 0, 32, 32)).resize((18, 18), Image.Resampling.NEAREST)
    cage_broken = cage_closed.copy()
    cb_px = cage_broken.load()
    for y in range(4, 14):
        for x in range(3, 15):
            cb_px[x, y] = (0, 0, 0, 0)
    save_rgba("props/cage_closed.rgba", cage_closed)
    save_rgba("props/cage_broken.rgba", cage_broken)

    # Checkpoint Flag (from SuperCheckpoint / AmericanFlagTiny!)
    usa_flag = bank["AmericanFlagTiny"][0].crop((0, 0, 16, 16))
    flag_down = Image.new("RGBA", (16, 24), (0, 0, 0, 0))
    fd_px = flag_down.load()
    for y in range(2, 24):
        fd_px[3, y] = (140, 148, 158, 255)
        fd_px[4, y] = (72, 78, 88, 255)
    flag_up = flag_down.copy()
    flag_up.alpha_composite(usa_flag.resize((11, 8), Image.Resampling.NEAREST), (5, 3))
    save_rgba("props/flag_down.rgba", flag_down)
    save_rgba("props/flag_up.rgba", flag_up)

    # Rescue Helicopter (side profile frame 5 of Helicopter_spin 2048x64 -> 128x64 cells!)
    heli_sheet = bank["Helicopter_spin"][0]
    heli_cell = heli_sheet.crop((5 * 128, 0, 6 * 128, 64))
    hbb = heli_cell.getbbox() or (16, 12, 112, 56)
    heli = heli_cell.crop(hbb).resize((56, 28), Image.Resampling.NEAREST)
    save_rgba("props/helicopter.rgba", heli)

    rotor_raw = bank["Helicopter_Rotor_Spin"][0].crop((0, 0, 64, 16))
    rbb = rotor_raw.getbbox() or (0, 6, 64, 10)
    save_rgba("props/rotor.rgba", rotor_raw.crop(rbb).resize((48, 4), Image.Resampling.NEAREST))

    rope_seg = bank["helicopter_ropeladder"][0]
    rope = Image.new("RGBA", (12, 48), (0, 0, 0, 0))
    for ry in range(0, 48, 8):
        rope.alpha_composite(rope_seg, (2, ry))
    save_rgba("props/rope_ladder.rgba", rope)

    # Power Generator (from Forest Doodads electrical generator unit at y=132..156!)
    fd = bank["Forest Doodads"][0]
    gen_ok = fd.crop((4, 134, 30, 154)).resize((16, 16), Image.Resampling.NEAREST)
    gen_bad = fd.crop((68, 134, 94, 154)).resize((16, 16), Image.Resampling.NEAREST)
    # Add cyan power glow indicator pixels on live generator
    gpx = gen_ok.load()
    for y in range(5, 9):
        for x in range(6, 10):
            gpx[x, y] = (72, 236, 255, 255)
    save_rgba("props/generator_active.rgba", gen_ok)
    save_rgba("props/generator_broken.rgba", gen_bad)

    # Boss 1: Iron Rhino APC (from real MookAPC 1024x128 -> 64x64 cells!)
    apc = bank["MookAPC"][0]
    apc_armored = apc.crop((0, 0, 64, 64))
    abb = apc_armored.getbbox() or (0, 12, 64, 64)
    save_rgba("props/boss_apc_armored.rgba", apc_armored.crop(abb).resize((48, 32), Image.Resampling.NEAREST))
    apc_damaged = apc.crop((8 * 64, 0, 9 * 64, 64))
    dbb = apc_damaged.getbbox() or (0, 12, 64, 64)
    save_rgba("props/boss_apc_exposed.rgba", apc_damaged.crop(dbb).resize((48, 32), Image.Resampling.NEAREST))

    # Boss 2: Sky Fortress Gunship (from real HelicopterBoss + HelicopterBossDamageStates 256x256!)
    hb = bank["HelicopterBoss"][0]
    hb_hull = hb.crop((24, 118, 206, 240))
    save_rgba("props/boss_sky_armored.rgba", hb_hull.resize((60, 32), Image.Resampling.NEAREST))
    hbd = bank["HelicopterBossDamageStates"][0]
    hbd_hull = hbd.crop((24, 118, 206, 240))
    if hbd_hull.getbbox() is None:
        hbd_hull = ImageEnhance.Color(hb_hull).enhance(1.6)
    save_rgba("props/boss_sky_exposed.rgba", hbd_hull.resize((60, 32), Image.Resampling.NEAREST))

    # Boss warning telegraph strip
    tele = Image.new("RGBA", (16, 8), (0, 0, 0, 0))
    tpx = tele.load()
    for x in range(16):
        for y in range(1, 7):
            tpx[x, y] = (255, 224, 68, 220) if 3 <= y <= 4 else (255, 58, 42, 165)
    save_rgba("props/boss_telegraph.rgba", tele)


def extract_vfx_and_projectiles(bank: dict[str, list[Image.Image]]) -> None:
    # Real Broforce speech bubbles (! and ?) from ExclamationMark2 & QuestionMark2 (32x32 cells!)
    excl = bank["ExclamationMark2"][0].crop((7 * 32, 0, 8 * 32, 32))
    ebb = excl.getbbox() or (8, 6, 24, 26)
    save_rgba("vfx/bubble_alert.rgba", excl.crop(ebb).resize((16, 18), Image.Resampling.NEAREST))

    ques = bank["QuestionMark2"][0].crop((9 * 32, 0, 10 * 32, 32))
    qbb = ques.getbbox() or (8, 6, 24, 26)
    save_rgba("vfx/bubble_question.rgba", ques.crop(qbb).resize((16, 18), Image.Resampling.NEAREST))

    # Iconic floating P1 speech bubble over the hero at mission start (`p1` cell 11)!
    p1_cell = bank["p1"][0].crop((11 * 32, 0, 12 * 32, 32))
    p1_bb = p1_cell.getbbox() or (6, 6, 26, 26)
    save_rgba("vfx/bubble_p1.rgba", p1_cell.crop(p1_bb).resize((18, 18), Image.Resampling.NEAREST))

    # Real Broforce 12-frame ExplosionBallFlame (1024x64 -> exact 64x64 golden-orange fireball -> ember smoke!)
    # Frame 0 is converted to pure white silhouette flash just like Unity's additive blast shader.
    def make_pure_white_silhouette(im: Image.Image) -> Image.Image:
        out = im.copy()
        px = out.load()
        for y in range(out.height):
            for x in range(out.width):
                a = px[x, y][3]
                if a > 0:
                    px[x, y] = (255, 255, 255, a)
        return out

    ebf = bank["ExplosionBallFlame"][0]
    for idx, col in enumerate([0, 1, 2, 3, 5, 7, 9, 10, 11, 12, 13, 14]):
        cell = ebf.crop((col * 64, 0, (col + 1) * 64, 64))
        if col == 0:
            cell = make_pure_white_silhouette(cell)
        save_rgba(f"vfx/fireball_{idx}.rgba", cell)

    # Blinding white circular blast flash from centered ExplosionBallFlame cell 0 (64x64, zero edge clipping!)
    save_rgba("vfx/blast_flash.rgba", make_pure_white_silhouette(ebf.crop((0, 0, 64, 64))))

    # Crisp fiery pixel spark directly from SparkBitFire (2x2)!
    save_rgba("vfx/spark_fire.rgba", bank["SparkBitFire"][0])

    # 6-frame smoke1 (512x32 -> exact 32x32 sequential billowing grey smoke frames!)
    sm = bank["smoke1"][0]
    for idx, col in enumerate([0, 1, 2, 4, 6, 8]):
        cell = sm.crop((col * 32, 0, (col + 1) * 32, 32))
        save_rgba(f"vfx/smoke_{idx}.rgba", cell)

    # Real shockwave rings from DisappearPuffRing (256x32 -> 32x32 cells)
    ring_sheet = bank["DisappearPuffRing"][0]
    for idx, col in enumerate([1, 3, 5]):
        cell = ring_sheet.crop((col * 32, 0, (col + 1) * 32, 32))
        # Tint bright Broforce explosion yellow!
        r_img = Image.new("RGBA", (32, 32), (255, 226, 62, 255))
        cell = ImageChops.multiply(cell, r_img)
        save_rgba(f"vfx/ring_{idx}.rgba", cell)

    # Fire tongues from real firePuff0 & firePuff1
    save_rgba("vfx/flame_tongue_0.rgba", bank["firePuff0"][0])
    save_rgba("vfx/flame_tongue_1.rgba", bank["firePuff1"][0])

    # Debris, shrapnel, brass shell casings, leaf bits, blood & mook gibs from original Broforce!
    save_rgba("vfx/debris_dirt.rgba", bank["DirtShrapnel"][0].resize((6, 6), Image.Resampling.NEAREST))
    save_rgba("vfx/debris_stone.rgba", bank["MetalShrpnell_Square 1"][0].resize((6, 6), Image.Resampling.NEAREST))
    save_rgba("vfx/debris_wood.rgba", bank["WoodShrpnellBridge"][0].resize((8, 4), Image.Resampling.NEAREST))
    save_rgba("vfx/shrapnel_dirt.rgba", bank["DirtShrapnel"][0])
    save_rgba("vfx/shrapnel_grass.rgba", bank["GrassShrapnell1"][0])
    save_rgba("vfx/shrapnel_wood_0.rgba", bank["WoodShrpnellBridge"][0])
    save_rgba("vfx/shrapnel_wood_1.rgba", bank["WoodShrpnell2"][0])
    save_rgba("vfx/shrapnel_stone.rgba", bank["MetalShrpnell_Square 1"][0])
    save_rgba("vfx/shrapnel_metal.rgba", bank["MetalShrpnell_Shiny 1"][0])
    save_rgba("vfx/leaf_bit.rgba", bank["LeafBit2"][0])
    shell_raw = bank["MachineGunShell"][0]
    sbb = shell_raw.getbbox() or (2, 3, 6, 5)
    save_rgba("vfx/shell_casing.rgba", shell_raw.crop(sbb))
    save_rgba("vfx/blood_drop.rgba", bank["BloodRed"][0])

    # Original severed Mook body-part gibs directly from mook2_anim cell (10, 0)!
    mook_gibs_cell = bank["mook2_anim"][0].crop((320, 0, 352, 32))
    save_rgba("vfx/gib_head.rgba", mook_gibs_cell.crop((5, 4, 12, 12)))
    save_rgba("vfx/gib_torso.rgba", mook_gibs_cell.crop((3, 18, 15, 28)))

    # Additional authentic HUD +1 cage indicator, ceiling boulder gibs, and
    # Bro in Black (`Brononymous`) Noisy Cricket beam/ball/blue-flame/sparks!
    extra_sprites = {
        "props/hud_savelife_plus1.rgba": "HuD_savelife+1",
        "props/hud_savelife_circle.rgba": "HUD_savelifecircle",
        "props/hud_arrow_white.rgba": "ArrowWhite",
        "vfx/boulder_gibs.rgba": "Boulder Large Gibs",
        "vfx/noisy_beam.rgba": "Noisy Cricket Beam",
        "vfx/noisy_ball.rgba": "Noisy Cricket Ball",
        "vfx/flame_blue.rgba": "flame_blue",
        "vfx/spark_blue_1.rgba": "SparkBitBlueFire",
        "vfx/spark_blue_2.rgba": "SparkBitBlueFire 2",
        "vfx/brobocop_targeting.rgba": "brobocop_targeting",
    }
    for rel, tex_name in extra_sprites.items():
        if tex_name in bank:
            save_rgba(rel, bank[tex_name][0])
        else:
            print(f"WARNING: missing texture {tex_name} for {rel}")
    save_rgba("vfx/gib_arm.rgba", mook_gibs_cell.crop((23, 4, 27, 12)))
    save_rgba("vfx/gib_leg.rgba", mook_gibs_cell.crop((20, 22, 26, 27)))

    # Persistent battlefield decals (scorch & 3 distinct BloodSpray decals!)
    scorch = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    spx = scorch.load()
    for y in range(16):
        for x in range(16):
            d2 = (x - 7.5) ** 2 + (y - 7.5) ** 2
            if d2 < 36:
                spx[x, y] = (14, 14, 12, 140 if d2 < 18 else 80)
    save_rgba("vfx/decal_scorch.rgba", scorch)

    for idx, bname in enumerate(("BloodSpray1", "BloodSpray2", "BloodSpray3")):
        bs = bank[bname][0].resize((14, 8), Image.Resampling.NEAREST)
        save_rgba(f"vfx/decal_blood_{idx}.rgba", bs)
    save_rgba("vfx/decal_blood.rgba", bank["BloodSpray1"][0].resize((14, 10), Image.Resampling.NEAREST))

    # Real original Broforce projectiles (ZERO generic circles!)
    def crop_tight(img: Image.Image, fallback: tuple[int, int, int, int]) -> Image.Image:
        bb = img.getbbox()
        return img.crop(bb) if bb else img.crop(fallback)

    # Golden rifle/M60/SMG stretched tracer round from original Bullet4 (32x16)!
    save_rgba("proj/bullet.rgba", crop_tight(bank["Bullet4"][0], (0, 4, 24, 12)))
    # Bright shotgun pellet from original Bullet Friendly (128x16 cell 0)!
    save_rgba("proj/pellet.rgba", crop_tight(bank["Bullet Friendly"][0].crop((0, 0, 16, 16)), (2, 4, 14, 12)))
    # Heavy fiery orange magnum / sniper slug from Bullet Large Friendly (128x16 cell 0)!
    save_rgba("proj/slug.rgba", crop_tight(bank["Bullet Large Friendly"][0].crop((0, 0, 16, 16)), (1, 3, 15, 13)))
    # Blazing cyan plasma / laser / Lawgiver / Auto-9 / pulse bolt from Bullet4blue (32x16)!
    save_rgba("proj/plasma.rgba", crop_tight(bank["Bullet4blue"][0], (0, 3, 24, 13)))
    # Acid spit projectile from Spit Ball Acid (512x32 cell 4 = full bright green blob!)
    save_rgba("proj/acid.rgba", crop_tight(bank["Spit Ball Acid"][0].crop((128, 0, 160, 32)), (6, 8, 26, 24)))
    # Original enemy bullet from Bullet Enemy (128x16 cell 0)!
    save_rgba("proj/enemy_bullet.rgba", crop_tight(bank["Bullet Enemy"][0].crop((0, 0, 16, 16)), (2, 4, 14, 12)))

    rocket = crop_tight(bank["rocket_dredd"][0].crop((0, 0, 16, 16)), (0, 4, 16, 12))
    save_rgba("proj/rocket.rgba", rocket)
    save_rgba("proj/grenade.rgba", bank["grenade"][0].crop((2, 2, 14, 14)))
    save_rgba("proj/fire_grenade.rgba", bank["grenade Molotov"][0].crop((2, 2, 14, 14)))
    save_rgba("proj/enemy_grenade.rgba", bank["grenadeEvilSmall"][0].crop((2, 2, 14, 14)))
    save_rgba("proj/flame.rgba", bank["flamethrower_bullet1"][0].crop((32, 0, 64, 32)).resize((20, 20), Image.Resampling.NEAREST))
    save_rgba("proj/tnt.rgba", bank["grenadeSticky"][0].crop((2, 2, 14, 14)))
    save_rgba("proj/turkey.rgba", bank["cratePiggy"][0].crop((2, 3, 14, 13)))
    save_rgba("proj/knife.rgba", bank["BrocheteMachete"][0].crop((0, 4, 12, 12)))
    save_rgba("proj/machete.rgba", bank["BrocheteMachete"][0].crop((0, 2, 14, 14)))
    save_rgba("proj/bomerang.rgba", bank["ThrowingGlaiveBlade"][0].crop((2, 2, 14, 14)))
    # Real crescent shockwave / melee slash arc from Projectile Shock Wave (NOT a circle!)
    crescent = crop_tight(bank["Projectile Shock Wave"][0].crop((0, 0, 16, 16)), (2, 0, 14, 16))
    save_rgba("proj/shockwave.rgba", crescent)
    save_rgba("proj/slash.rgba", crescent)
    save_rgba("proj/beacon.rgba", bank["crateAirstrike"][0].crop((3, 3, 13, 13)))
    save_rgba("proj/muzzle_flash.rgba", bank["firePuff0_white"][0].resize((14, 10), Image.Resampling.NEAREST))
    save_rgba("proj/explosion_core.rgba", bank["ExplosionSmallBall"][0].crop((2 * 32, 0, 3 * 32, 32)))
    save_rgba("proj/particle_square.rgba", Image.new("RGBA", (4, 4), (255, 255, 255, 255)))
    save_rgba("proj/rc_car.rgba", bank["crateRemoteControlCar"][0].crop((2, 4, 14, 12)))
    save_rgba("proj/chakram.rgba", bank["Xebro_Chackram"][0].crop((0, 0, 16, 16)).resize((10, 10), Image.Resampling.NEAREST))

    tank_raw = bank["TANKBRO_TANK"][0].crop((0, 0, 64, 64))
    tbb = tank_raw.getbbox() or (8, 16, 56, 56)
    save_rgba("proj/falling_tank.rgba", tank_raw.crop(tbb).resize((26, 18), Image.Resampling.NEAREST))


def extract_enemies_and_bros(bank: dict[str, list[Image.Image]]) -> None:
    empty_32 = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
    # 6 Enemy Archetypes (full 2-layer 32x32 body + gun_anim firing frames!)
    enemy_specs = [
        ("grunt", "mook2_anim", "mook_gun_anim", 32),
        ("bomber", "mookSuicide_anim", None, 32),
        ("heavy", "mookbig_anim", "mookbig_gun_anim", 64),
        ("grenadier", "mook_grenador_anim", None, 32),
        ("spotter", "mook Alarmist_anim", None, 32),
    ]
    for key, body_name, gun_name, cell in enemy_specs:
        body = bank[body_name][0]
        gun = bank[gun_name][0] if gun_name and gun_name in bank else None
        if cell == 64:
            # Heavy mookbig_anim is 64x64 cells -> scale cleanly onto 32x32 with separate gun_anim!
            def heavy_cell(sheet: Image.Image, c: int, r: int) -> Image.Image:
                im = slice_cell(sheet, c, r, 64, 64).resize((32, 32), Image.Resampling.NEAREST)
                return align_cell_32(im, 23 - (im.getbbox()[3] if im.getbbox() else 30))

            idle_b = slice_cell(body, 0, 0, 64, 64).resize((32, 32), Image.Resampling.NEAREST)
            h_dy = 23 - (idle_b.getbbox()[3] if idle_b.getbbox() else 30)
            frames = {
                "idle": align_cell_32(idle_b, h_dy),
                "run_0": align_cell_32(slice_cell(body, 0, 1, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy),
                "run_1": align_cell_32(slice_cell(body, 2, 1, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy),
                "run_2": align_cell_32(slice_cell(body, 4, 1, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy),
                "run_3": align_cell_32(slice_cell(body, 6, 1, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy),
                "jump": align_cell_32(slice_cell(body, 0, 2, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy),
                "climb": align_cell_32(slice_cell(body, 0, 1, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy),
                "gun_idle": align_cell_32(slice_cell(gun, 0, 0, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy) if gun else empty_32,
                "gun_fire_0": align_cell_32(slice_cell(gun, 1, 0, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy) if gun else empty_32,
                "gun_fire_1": align_cell_32(slice_cell(gun, 2, 0, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy) if gun else empty_32,
                "gun_fire_2": align_cell_32(slice_cell(gun, 3, 0, 64, 64).resize((32, 32), Image.Resampling.NEAREST), h_dy) if gun else empty_32,
            }
        else:
            frames = extract_body_and_gun_frames(body, gun, 32)
        for fname, img in frames.items():
            save_rgba(f"enemies/{key}_{fname}.rgba", img)

    # Turret from mook_Gun_Placement + mook_GunPlacement_Gun (firing recoil frames!)
    base = bank["mook_Gun_Placement"][0].crop((0, 0, 32, 32))
    gun_p = bank["mook_GunPlacement_Gun"][0]
    t_dy = 23 - (base.getbbox()[3] if base.getbbox() else 30)
    t_body = align_cell_32(base, t_dy)
    t_gun_0 = align_cell_32(slice_cell(gun_p, 0, 0, 32, 32), t_dy)
    t_gun_1 = align_cell_32(slice_cell(gun_p, 1, 0, 32, 32), t_dy)
    t_gun_2 = align_cell_32(slice_cell(gun_p, 2, 0, 32, 32), t_dy)
    t_gun_3 = align_cell_32(slice_cell(gun_p, 3, 0, 32, 32), t_dy)
    for fname in ("idle", "run_0", "run_1", "run_2", "run_3", "jump", "climb"):
        save_rgba(f"enemies/turret_{fname}.rgba", t_body)
    save_rgba("enemies/turret_gun_idle.rgba", t_gun_0)
    save_rgba("enemies/turret_gun_fire_0.rgba", t_gun_1 if t_gun_1.getbbox() else t_gun_0)
    save_rgba("enemies/turret_gun_fire_1.rgba", t_gun_2 if t_gun_2.getbbox() else t_gun_0)
    save_rgba("enemies/turret_gun_fire_2.rgba", t_gun_3 if t_gun_3.getbbox() else t_gun_0)

    # Rooftop PureEvil Devil/General target directly from original mookGeneral_anim!
    gen_body = bank["mookGeneral_anim"][0]
    g_idle_raw = slice_cell(gen_body, 0, 0, 32, 32)
    g_dy = 23 - (g_idle_raw.getbbox()[3] if g_idle_raw.getbbox() else 30)
    save_rgba("enemies/pure_evil_idle.rgba", align_cell_32(g_idle_raw, g_dy))
    save_rgba("enemies/pure_evil_taunt.rgba", align_cell_32(slice_cell(gen_body, 6, 0, 32, 32), g_dy))

    # All 48 Playable Bros (2-layer 32x32 body + gun_anim firing frames + 26x26 HUD portrait!)
    missing = []
    for idx, (body_name, gun_name, avatar_name) in enumerate(BRO_SHEETS):
        if body_name not in bank:
            missing.append(body_name)
            continue
        body = bank[body_name][0]
        gun = bank[gun_name][0] if gun_name and gun_name in bank else None
        avatar = bank[avatar_name][0] if avatar_name and avatar_name in bank else None

        frames = extract_body_and_gun_frames(body, gun, 32)
        for fname, img in frames.items():
            save_rgba(f"bros/{idx}_{fname}.rgba", img)
        save_rgba(f"portraits/{idx}.rgba", make_portrait_26(body, avatar, firing=False))
        save_rgba(f"portraits/{idx}_fire.rgba", make_portrait_26(body, avatar, firing=True))

    # Original Broforce LIVES 0 dead skull portrait from avatar_rambo 1 cell 3 (96..128, 32..64)!
    rambo_av = bank["avatar_rambo 1"][0]
    skull_cell = rambo_av.crop((96, 32, 128, 64))
    sbb = skull_cell.getbbox() or (0, 0, 32, 32)
    save_rgba("portraits/skull.rgba", skull_cell.crop(sbb).resize((26, 26), Image.Resampling.NEAREST))

    if missing:
        print("WARNING: missing bro sheets:", missing)
    else:
        print("Extracted all 48/48 playable Bros + portraits!")


ORIGINAL_CAMPAIGN_LEVELS: list[tuple[str, str, str]] = [
    ("WM_Intro(mouse)", "Level1a", "levels/level1a.map"),
    ("WM_Intro(mouse)", "Level1", "levels/level1.map"),
    ("WM_Intro(mouse)", "Level2b", "levels/level2b.map"),
    ("WM_Intro(mouse)", "Level2", "levels/level2.map"),
    ("WM_Mission1(mouse)", "Level3b", "levels/level3b.map"),
    ("WM_Mission1(mouse)", "LevelTrucks", "levels/level_trucks.map"),
]


def extract_original_levels(app_path: Path) -> None:
    """
    Extracts 6 consecutive original Broforce campaign missions (`WM_Intro` + `WM_Mission1`)
    terrain, background walls, spawn coordinates, and doodads into gitignored `assets/local/levels/`.
    Also writes `assets/local/level1a.map` for backwards compatibility.
    """
    import re

    bundle = app_path / "Contents" / "Resources" / "Data" / "StreamingAssets" / "levels.assetbundle"
    if not bundle.exists():
        print(f"WARNING: {bundle} not found; skipping original level extraction")
        return

    env = UnityPy.load(str(bundle))
    raw_by_name: dict[str, bytes] = {}
    for obj in env.objects:
        if obj.type.name == "TextAsset":
            d = obj.read()
            name = getattr(d, "m_Name", None)
            if name in ("WM_Intro(mouse)", "WM_Mission1(mouse)"):
                raw_by_name[name] = d.m_Script.encode("utf-8", "surrogateescape")

    fg_map = {
        0: ".",
        1: "#",   # Earth
        2: "S",   # Stone
        3: "S",   # Bunker
        4: "=",   # Bridge
        5: "=",   # Bridge2
        6: "H",   # Ladder
        8: "S",   # BigBlock (2x2 stone balcony)
        12: "W",  # FallingBlock
        13: "S",  # Steel
        16: "O",  # Explosive Barrel
        17: "O",  # PropaneBarrel
        18: "W",  # Wood crate
        20: "S",  # Roof
        21: "S",  # CaveRock
        43: "#",  # CaveEarth
    }
    bg_map = {
        7: "e",   # BackgroundEarth
        9: "b",   # BackgroundStone
        10: "b",  # BackgroundFactory
        11: "b",  # BackgroundBunker
    }

    written = 0
    for asset_name, level_name, rel_out in ORIGINAL_CAMPAIGN_LEVELS:
        raw = raw_by_name.get(asset_name)
        if raw is None:
            print(f"WARNING: {asset_name} not found in levels.assetbundle")
            continue

        matches = list(re.finditer(rb'Level[0-9A-Za-z_ -]{1,24}', raw))
        hit_idx = None
        for i, m in enumerate(matches):
            if m.group().decode(errors="ignore") == level_name:
                hit_idx = i
                break
        if hit_idx is None:
            print(f"WARNING: {level_name} not found in {asset_name}")
            continue

        pos = matches[hit_idx].start()
        nxt = matches[hit_idx + 1].start() if hit_idx + 1 < len(matches) else len(raw)

        # Locate (width, height) header and grid offset
        w = h = g_off = 0
        for delta in range(len(level_name), 64):
            if pos + delta + 8 > nxt:
                break
            cw, ch = struct.unpack_from("<II", raw, pos + delta)
            if 30 <= cw <= 350 and 20 <= ch <= 160:
                cg = pos + delta + 8
                if cg + cw * ch * 2 + 16 <= nxt:
                    w, h, g_off = cw, ch, cg
                    break
        if w == 0:
            print(f"WARNING: could not locate grid for {level_name}")
            continue

        fg = [[0] * w for _ in range(h)]
        bg = [[0] * w for _ in range(h)]
        max_x = max_y = 0
        off = g_off
        for x in range(w):
            for y in range(h):
                f, b = raw[off], raw[off + 1]
                fg[y][x] = f
                bg[y][x] = b
                if f != 0 or b != 0:
                    if x > max_x:
                        max_x = x
                    if y > max_y:
                        max_y = y
                off += 2

        # Locate DoodadList after grid (skipping any serialized triggers/entities)
        end_grid = g_off + w * h * 2
        doodads: list[tuple[int, int, int, int]] = []
        for p in range(end_grid, nxt - 20):
            cnt = struct.unpack_from("<I", raw, p)[0]
            if 20 <= cnt <= 1500 and p + 4 + cnt * 16 <= nxt:
                ok = True
                for k in range(min(cnt, 8)):
                    dx, dy, _var, fl, dt = struct.unpack_from("<iiiHH", raw, p + 4 + k * 16)
                    if not (-80 <= dx <= w + 80 and -40 <= dy <= h + 40 and 1 <= dt <= 105 and fl < 16):
                        ok = False
                        break
                if ok:
                    q = p + 4
                    for _ in range(cnt):
                        dx, dy, var, _fl, dtype = struct.unpack_from("<iiiHH", raw, q)
                        q += 16
                        doodads.append((dx, dy, dtype, var))
                        if 0 <= dx < w and 0 <= dy < h and dtype in (1, 3, 4, 5, 14, 40):
                            if dx > max_x:
                                max_x = dx
                            if dy > max_y:
                                max_y = dy
                    break

        # Trim empty right margin and excess upper sky (keep generous 11 rows above highest roof for helicopter!)
        if level_name == "Level1a":
            out_w, out_h = 76, 38
        else:
            out_w = min(w, max_x + 12)
            out_h = min(h, max_y + 12)

        # Find safe player spawn on leftmost solid cliff surface (x=6 preferred for Level1a)
        spawn_x, spawn_y = 6, 11
        if level_name != "Level1a":
            found_spawn = False
            for sx in range(4, min(14, out_w)):
                for sy in range(out_h - 3, 1, -1):
                    if fg[sy][sx] == 0 and fg[sy + 1][sx] == 0 and fg[sy - 1][sx] in (1, 2, 3, 4, 8, 18):
                        spawn_x, spawn_y = sx, sy
                        found_spawn = True
                        break
                if found_spawn:
                    break

        lines = [f"{out_w} {out_h}", f"SPAWN {spawn_x} {spawn_y}"]
        for y in range(out_h - 1, -1, -1):
            lines.append("".join(fg_map.get(fg[y][x], ".") for x in range(out_w)))
        for y in range(out_h - 1, -1, -1):
            lines.append("".join(bg_map.get(bg[y][x], ".") for x in range(out_w)))
        for dx, dy, dtype, var in doodads:
            if 0 <= dx < out_w and 0 <= dy < out_h:
                lines.append(f"DOODAD {dx} {dy} {dtype} {var}")

        content = "\n".join(lines) + "\n"
        out = OUT_ROOT / rel_out
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(content, encoding="utf-8")
        if level_name == "Level1a":
            (OUT_ROOT / "level1a.map").write_text(content, encoding="utf-8")
        written += 1
        print(f"  Extracted {level_name:14s} -> {rel_out:26s} ({out_w}x{out_h}, spawn=({spawn_x},{spawn_y}), doodads={len(doodads)})")

    print(f"Extracted {written}/{len(ORIGINAL_CAMPAIGN_LEVELS)} original Broforce campaign maps!")


AUDIO_FROM_SHAREDSOUNDS: dict[str, str] = {
    "audio/rifle.wav": "Assault_Rifle_Super_Quick1",
    "audio/shotgun.wav": "Shotgun_Shot01_ShortLoudLow",
    "audio/rocket.wav": "RocketLauncher_Shot35_Short_Punchy",
    "audio/noisy_cricket.wav": "Gun_AssaultRifle_PowerShot1_BASS2_Cricket",
    "audio/minigun_windup.wav": "MinigunWindup2",
    "audio/minigun_winddown.wav": "MiniGunWindown",
    "audio/brobocop_charge.wav": "AmmoLoading9",
    "audio/brobocop_charge_ready.wav": "AmmoLoadingFinish1",
    "audio/target_beep.wav": "beep",
    "audio/target_lock.wav": "beepTriple",
    "audio/whip.wav": "WhipCrackOnly5_Big",
    "audio/magnum.wav": "Magnum44_1",
    "audio/chainsaw.wav": "chainsaw_fulltilt",
    "audio/reload.wav": "Gun_Reload_Weapon02_Short_delay",
    "audio/sword_slash.wav": "Sword Whip 01",
    "audio/electric.wav": "Electricity_Hit1_Short",
    "audio/cannon.wav": "Cannon1",
    "audio/sniper.wav": "Gun_SniperRifle_Shot01_Deep",
    "audio/jetpack.wav": "FlameThrower_Shot_Jetpack",
    "audio/flame.wav": "FlameThrower_ShotBurst3_Shorter",
    "audio/explosion.wav": "ExplosionBig1_Slow_Short_Violent",
    "audio/jump.wav": "Foot_Dirt2_BootJump3_short",
    "audio/melee.wav": "DM Stab1",
    "audio/alert.wav": "Medium Mook Huh",
    "audio/rescue.wav": "Yeah",
    "audio/checkpoint.wav": "BF_Checkpoint",
    "audio/hurt.wav": "ARNIE_PAIN",
    "audio/victory.wav": "End Level Sting FINAL HQ",
    "audio/mook_death.wav": "Medium Mook Death",
    "audio/gib_splat.wav": "Blood_Splat_Gib01_Short",
    "audio/tile_break_dirt.wav": "SandBreak6_Puff_Short",
    "audio/tile_break_wood.wav": "Hit_SwordStabWood_Rumble1_Short",
    "audio/tile_break_stone.wav": "BrounceStone3_Metal2_Short",
    "audio/satan_laugh.wav": "Beefy Satan Laugh2",
    "audio/satan_death.wav": "Beefy Satan Death1",
    "audio/heli_loop.wav": "Helicopter_Loop04_fat",
    "audio/music_action.wav": "Blue Sky Level Music (High Intensity)",
    "audio/music_boss.wav": "ExpendaBros - Level Music (High Intensity)",
}

AUDIO_FROM_MENUS: dict[str, str] = {
    "audio/music_menu.wav": "Broforce Menu Music",
}


def extract_audio_from_bundle(bundle_path: Path, mapping: dict[str, str]) -> int:
    if not bundle_path.exists():
        print(f"WARNING: {bundle_path} not found; skipping audio extraction")
        return 0
    wanted = {clip_name: rel_path for rel_path, clip_name in mapping.items()}
    env = UnityPy.load(str(bundle_path))
    written = 0
    for obj in env.objects:
        if obj.type.name != "AudioClip":
            continue
        d = obj.read()
        name = getattr(d, "m_Name", None)
        if name not in wanted:
            continue
        rel_path = wanted.pop(name)
        samples = d.samples
        if not samples:
            print(f"WARNING: AudioClip {name} decoded to empty samples")
            continue
        wav_bytes = next(iter(samples.values()))
        out = OUT_ROOT / rel_path
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(wav_bytes)
        written += 1
        if not wanted:
            break
    if wanted:
        print(f"WARNING: Missing AudioClips in {bundle_path.name}: {sorted(wanted.keys())}")
    return written


def extract_audio(app_path: Path) -> None:
    sa = app_path / "Contents" / "Resources" / "Data" / "StreamingAssets"
    n1 = extract_audio_from_bundle(sa / "sharedsounds.assetbundle", AUDIO_FROM_SHAREDSOUNDS)
    n2 = extract_audio_from_bundle(sa / "scenesmenus.assetbundle", AUDIO_FROM_MENUS)
    print(f"Extracted {n1 + n2}/{len(AUDIO_FROM_SHAREDSOUNDS) + len(AUDIO_FROM_MENUS)} original Broforce WAVs -> {OUT_ROOT / 'audio'}")


def extract_extra_scene_vfx(app_path: Path) -> None:
    """Extract flame, spark, and extra gib sheets held in scenesmain/scenesother."""
    sa = app_path / "Contents" / "Resources" / "Data" / "StreamingAssets"
    bundles = [
        (
            sa / "scenesmain.assetbundle",
            {
                "FlamePuff1": "vfx/flame_puff.rgba",
                "FleshBitSmall1": "vfx/flesh_bit_1.rgba",
                "FleshBitSmall2": "vfx/flesh_bit_2.rgba",
                "FleshBitMedium1": "vfx/flesh_bit_med.rgba",
            },
        ),
        (
            sa / "scenesother.assetbundle",
            {"sparkParticle": "vfx/spark_particle.rgba"},
        ),
        (
            sa / "scenesshared.assetbundle",
            {
                "flagShadows": "cutscenes/flag_shadows.rgba",
                "letterbox": "cutscenes/letterbox.rgba",
            },
        ),
        (
            sa / "sharedtextures.assetbundle",
            {"BlackTriangleSwipeHorizontal": "props/swipe_horizontal.rgba"},
        ),
        (
            sa / "scenesmenus.assetbundle",
            {"flagUSSprite": "props/menu_flag.rgba"},
        ),
    ]
    for bundle_path, mapping in bundles:
        if not bundle_path.exists():
            continue
        pending = dict(mapping)
        env = UnityPy.load(str(bundle_path))
        for obj in env.objects:
            if obj.type.name != "Texture2D":
                continue
            d = obj.read()
            nm = str(getattr(d, "m_Name", ""))
            if nm in pending:
                save_rgba(pending.pop(nm), d.image)
                if not pending:
                    break
        if pending:
            print(f"WARNING: missing scene VFX in {bundle_path.name}: {sorted(pending)}")

    # Extract final crisp BROFORCE logo frame from `MenuLogoAnimation` (2048x2048).
    menus_bundle = sa / "scenesmenus.assetbundle"
    if menus_bundle.exists():
        env = UnityPy.load(str(menus_bundle))
        for obj in env.objects:
            if obj.type.name == "Texture2D" and obj.peek_name() == "MenuLogoAnimation":
                img = obj.read().image.convert("RGBA")
                save_rgba("props/menu_logo.rgba", img.crop((984, 1704, 1250, 1842)))
                break

    # Extract multi-level campaign enemy/terrain sprites (MookSuicide, MookBigGuy,
    # Parachute, FallingBlock, PropaneBarrel, Gazibo Roof, Steel) directly from StreamingAssets.
    want = {
        "mookSuicide_anim": ("props/mook_suicide.rgba", None),
        "mookbig_anim": ("props/mook_big.rgba", None),
        "Parachute": ("props/mook_parachute.rgba", None),
        "fallingblock": ("props/falling_block.rgba", None),
        "propaneTankl": ("props/propane_barrel.rgba", (0, 32, 16, 64)),
        "Gazibo": ("props/roof_block.rgba", (64, 16, 80, 32)),
        "Steel": ("props/steel_block.rgba", (0, 0, 16, 16)),
    }
    env_all = UnityPy.load(str(sa))
    for obj in env_all.objects:
        if obj.type.name != "Texture2D":
            continue
        nm = obj.peek_name()
        if nm in want:
            rel, box = want.pop(nm)
            img = obj.read().image.convert("RGBA")
            if box is not None:
                img = img.crop(box)
            save_rgba(rel, img)
            if not want:
                break
    if want:
        print(f"WARNING: missing campaign extras: {sorted(want)}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract local Broforce assets into assets/local/")
    parser.add_argument("--app", default=DEFAULT_APP, help="Path to Broforce.app")
    args = parser.parse_args()

    app_path = Path(args.app)
    bank, by_id = load_textures(app_path)
    extract_parallax(bank)
    extract_terrain_and_decor(bank, by_id)
    extract_props_and_bosses(bank)
    extract_vfx_and_projectiles(bank)
    extract_extra_scene_vfx(app_path)
    extract_enemies_and_bros(bank)
    extract_original_levels(app_path)
    extract_audio(app_path)

    total = sum(1 for _ in OUT_ROOT.rglob("*.rgba"))
    wavs = sum(1 for _ in (OUT_ROOT / "audio").glob("*.wav")) if (OUT_ROOT / "audio").exists() else 0
    print(f"Done! Wrote {total} sprites and {wavs} audio WAVs into {OUT_ROOT}")


if __name__ == "__main__":
    main()
