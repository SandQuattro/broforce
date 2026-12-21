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
    ("Agent_Anim", "Agent_Gun_Anim", None),                                   # 8  BroInBlack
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


def load_textures(app_path: Path) -> dict[str, list[Image.Image]]:
    bundle = app_path / "Contents" / "Resources" / "Data" / "StreamingAssets" / "sharedtextures.assetbundle"
    if not bundle.exists():
        sys.exit(f"ERROR: Could not find Broforce bundle at {bundle}")

    print(f"Loading {bundle} ...")
    env = UnityPy.load(str(bundle))
    bank: dict[str, list[Image.Image]] = {}
    for obj in env.objects:
        if obj.type.name == "Texture2D":
            d = obj.read()
            name = getattr(d, "m_Name", None)
            if not name:
                continue
            try:
                img = d.image.convert("RGBA")
                bank.setdefault(name, []).append(img)
            except Exception:
                continue
    print(f"Loaded {sum(len(v) for v in bank.values())} Texture2D objects ({len(bank)} unique names).")
    return bank


def slice_cell(sheet: Image.Image, col: int, row: int, cw: int = 32, ch: int = 32) -> Image.Image:
    x0 = col * cw
    y0 = row * ch
    if x0 + cw > sheet.width or y0 + ch > sheet.height:
        return Image.new("RGBA", (cw, ch), (0, 0, 0, 0))
    return sheet.crop((x0, y0, x0 + cw, y0 + ch))


def composite_character_frame(
    body_sheet: Image.Image,
    gun_sheet: Image.Image | None,
    body_col: int,
    body_row: int,
    gun_col: int = 0,
    gun_row: int = 0,
    cell: int = 32,
) -> Image.Image:
    """
    Crops a Broforce 32x32 character cell (+ optional gun overlay) into a crisp
    24x22 1:1 sprite with the boots aligned cleanly on row 18 (ground_top = -7.0).
    """
    frame = slice_cell(body_sheet, body_col, body_row, cell, cell).copy()
    if gun_sheet is not None:
        # Gun sheet cell width/height is usually 32x32 (or 63x32 for swords like Bronan/Xebro)
        gw = 32 if gun_sheet.width % 32 == 0 else max(32, gun_sheet.width // 32)
        gh = 32 if gun_sheet.height >= 32 else gun_sheet.height
        gcell = slice_cell(gun_sheet, gun_col, gun_row, min(gw, 32), min(gh, 32))
        if gcell.size != (cell, cell):
            padded = Image.new("RGBA", (cell, cell), (0, 0, 0, 0))
            padded.alpha_composite(gcell, (0, cell - gcell.height))
            gcell = padded
        frame.alpha_composite(gcell)

    # Align boots cleanly onto row 18 of a 24x22 canvas (1:1 pixel ratio!)
    bb = frame.getbbox()
    out = Image.new("RGBA", (24, 22), (0, 0, 0, 0))
    if bb is None:
        return out
    # Center horizontally around body (col ~14..16), align bottom pixel to row 19 (0..18)
    cx = (bb[0] + bb[2]) // 2
    src_x0 = cx - 12
    src_y1 = bb[3]
    src_y0 = src_y1 - 19
    crop = frame.crop((src_x0, src_y0, src_x0 + 24, src_y1))
    out.alpha_composite(crop, (0, 0))
    return out


def extract_5_frames(
    body_sheet: Image.Image,
    gun_sheet: Image.Image | None,
    cell: int = 32,
) -> dict[str, Image.Image]:
    """Extracts (idle, run_a, run_b, jump, climb) frames from a Broforce character sheet."""
    # Verify row availability (some 1024x256 Expendabros sheets have 8 rows, 1024x512 have 16)
    max_row = (body_sheet.height // cell) - 1
    idle = composite_character_frame(body_sheet, gun_sheet, 0, 0, 0, 0, cell)
    # Row 0 cols 1 & 2 (or row 3 cols 1 & 4 if populated) hold crisp run strides
    run_a = composite_character_frame(body_sheet, gun_sheet, 1, 0, 0, 0, cell)
    run_b = composite_character_frame(body_sheet, gun_sheet, 2, 0, 0, 0, cell)
    jump_row = min(4, max_row)
    jump = composite_character_frame(body_sheet, gun_sheet, 0, jump_row, 0, 0, cell)
    climb_row = min(5, max_row)
    climb = composite_character_frame(body_sheet, None, 0, climb_row, 0, 0, cell)
    if climb.getbbox() is None:
        climb = jump
    return {
        "idle": idle,
        "run_a": run_a,
        "run_b": run_b,
        "jump": jump,
        "climb": climb,
    }


def make_portrait_26(
    body_sheet: Image.Image,
    avatar_sheet: Image.Image | None,
) -> Image.Image:
    """Produces a crisp 26x26 HUD portrait from original avatar_* or zoomed head of *_anim."""
    if avatar_sheet is not None:
        # Broforce avatar_* (128x64) places the iconic 32x32 portrait at (0, 32..64)
        src = avatar_sheet.crop((0, 32, 32, 64))
        if src.getbbox() is None:
            src = avatar_sheet.crop((0, 0, 32, 32))
        bb = src.getbbox()
        if bb is not None:
            # Crop tight around face/shoulders and scale cleanly to 26x26 nearest-neighbor
            cropped = src.crop((max(0, bb[0] - 1), max(0, bb[1] - 1), min(32, bb[2] + 1), min(32, bb[3])))
            return cropped.resize((26, 26), Image.Resampling.NEAREST)

    # Fallback for bros without standalone avatar_*: crop crisp head/torso from original *_anim cell (0,0)
    cell = slice_cell(body_sheet, 0, 0, 32, 32)
    bb = cell.getbbox()
    bg = Image.new("RGBA", (26, 26), (34, 42, 54, 255))
    if bb is None:
        return bg
    # Take upper 13x13 head/chest region and 2x pixel-zoom to 26x26!
    cx = (bb[0] + bb[2]) // 2
    x0 = max(0, cx - 6)
    y0 = max(0, bb[1] - 1)
    head = cell.crop((x0, y0, x0 + 13, y0 + 13)).resize((26, 26), Image.Resampling.NEAREST)
    bg.alpha_composite(head)
    return bg


def extract_parallax(bank: dict[str, list[Image.Image]]) -> None:
    p = bank["parallax_Jungle_Daylight"][0]

    # 1. Sky gradient + original billowing cumulus clouds (512x512)
    sky = Image.new("RGBA", (512, 512))
    grad = p.crop((390, 0, 500, 256)).resize((512, 512), Image.Resampling.NEAREST)
    sky.alpha_composite(grad)
    cloud_strip = p.crop((0, 64, 192, 160))
    for cx, cy in [(18, 224), (174, 246), (326, 214)]:
        sky.alpha_composite(cloud_strip, (cx, cy))
    save_rgba("env/bg_sky.rgba", sky)

    # 2. Far misty light-blue & mid-blue jungle islands + distant towers (512x256)
    mtns = Image.new("RGBA", (512, 256), (0, 0, 0, 0))
    far_1 = p.crop((512, 148, 622, 356))
    far_2 = p.crop((634, 148, 742, 356))
    far_3 = p.crop((754, 148, 862, 356))
    for img_part, x, y in [(far_1, 6, 48), (far_2, 178, 36), (far_3, 352, 46)]:
        mtns.alpha_composite(img_part, (x, y))
    mid_hill_a = p.crop((516, 356, 766, 486))
    mid_hill_b = p.crop((772, 356, 1020, 486))
    mtns.alpha_composite(mid_hill_a, (0, 126))
    mtns.alpha_composite(mid_hill_b, (256, 126))
    # Distant misty watchtowers from bottom-right of parallax_Jungle_Daylight
    far_tower = p.crop((820, 710, 912, 850))
    mtns.alpha_composite(far_tower, (132, 116))
    mtns.alpha_composite(far_tower, (404, 120))
    save_rgba("env/bg_mountains.rgba", mtns)

    # 3. Near dark-blue misty jungle canopy, ruins, palms & outpost towers (512x192)
    trees = Image.new("RGBA", (512, 192), (0, 0, 0, 0))
    dark_1 = p.crop((0, 360, 138, 514))
    dark_2 = p.crop((140, 360, 276, 514))
    dark_3 = p.crop((280, 360, 412, 514))
    # Anchor dense jungle foliage cleanly along the lower horizon so no island base floats in sky
    trees.alpha_composite(dark_1, (0, 62))
    trees.alpha_composite(dark_2, (132, 56))
    trees.alpha_composite(dark_3, (264, 64))
    trees.alpha_composite(dark_1, (382, 58))
    # Fill lower base solid deep jungle blue so chasm bottoms stay rich and grounded
    base_fill = Image.new("RGBA", (512, 54), (24, 58, 90, 255))
    trees.alpha_composite(base_fill, (0, 138))
    # Midground palms & watchtowers from sheet
    palm_row = p.crop((190, 566, 444, 672))
    trees.alpha_composite(palm_row, (44, 92))
    trees.alpha_composite(palm_row, (282, 94))
    tower_dark = p.crop((568, 704, 646, 850))
    trees.alpha_composite(tower_dark, (238, 52))
    save_rgba("env/bg_trees.rgba", trees)


def extract_terrain_and_decor(bank: dict[str, list[Image.Image]]) -> None:
    jd = bank["jungle_dirt"][0]  # 128x128 (8x8 of 16x16)
    tb = bank["temple_bricks"][0]  # 256x256
    tbe = bank["temple_bricks_Edges"][0]  # 128x128
    tbd = bank["temple_destroyedbricks"][0]  # 256x256

    # Interior earth tile variants from jungle_dirt top-left 4x3 block
    earth_variants = [
        jd.crop((0, 0, 16, 16)),
        jd.crop((16, 0, 32, 16)),
        jd.crop((32, 0, 48, 16)),
        jd.crop((16, 16, 32, 32)),
    ]
    for i, ev in enumerate(earth_variants):
        save_rgba(f"env/dirt_inner_{i}.rgba", ev)

    # Real Broforce overhanging grass strip from jungle_dirt top-right (cols 5..7, row 0)
    grass_overlays = [
        jd.crop((80, 0, 96, 16)),
        jd.crop((96, 0, 112, 16)),
        jd.crop((112, 0, 128, 16)),
    ]
    # Real Broforce rocky overhang edge from jungle_dirt row 3
    bottom_rock = jd.crop((0, 48, 16, 64))

    # Build 16-mask earth & grass auto-tiles directly from real jungle_dirt pixels
    dark_edge = (22, 24, 16, 255)
    for mask in range(16):
        has_n = (mask & 1) != 0
        has_e = (mask & 2) != 0
        has_s = (mask & 4) != 0
        has_w = (mask & 8) != 0

        for is_grass in (False, True):
            tile = earth_variants[mask % len(earth_variants)].copy()
            px = tile.load()
            if not has_w:
                for y in range(16):
                    if y % 5 == 0:
                        px[0, y] = (0, 0, 0, 0)
                        px[1, y] = dark_edge
                    else:
                        px[0, y] = dark_edge
            if not has_e:
                for y in range(16):
                    if (y + 2) % 5 == 0:
                        px[15, y] = (0, 0, 0, 0)
                        px[14, y] = dark_edge
                    else:
                        px[15, y] = dark_edge
            if not has_s:
                # Carve jagged Broforce overhang underside
                for x in range(16):
                    if (x * 7 + 3) % 5 == 0:
                        px[x, 15] = (0, 0, 0, 0)
                        px[x, 14] = dark_edge
                    else:
                        px[x, 15] = dark_edge
            if not has_n:
                if is_grass:
                    tile.alpha_composite(grass_overlays[mask % len(grass_overlays)])
                else:
                    for x in range(16):
                        px[x, 0] = (68, 66, 46, 255)
                        px[x, 1] = (48, 48, 34, 255)
            save_rgba(f"env/{'grass' if is_grass else 'dirt'}_{mask}.rgba", tile)

    # Cracked dirt (darkened earth with jagged fracture)
    dirt_cracked = ImageEnhance.Brightness(earth_variants[1]).enhance(0.75)
    dc_px = dirt_cracked.load()
    for x, y in [(3, 3), (4, 4), (5, 5), (6, 6), (7, 7), (8, 8), (9, 9), (10, 10), (6, 7), (5, 8), (10, 6)]:
        dc_px[x, y] = (14, 14, 10, 255)
    save_rgba("env/dirt_cracked.rgba", dirt_cracked)

    # Real Broforce temple/bunker stone 16-mask tiles from temple_bricks + temple_bricks_Edges!
    stone_center = tb.crop((64, 32, 80, 48))
    stone_top = tb.crop((0, 0, 16, 16))
    stone_moss = tbe.crop((80, 0, 96, 16))
    stone_trim = tb.crop((16, 48, 32, 64))
    for mask in range(16):
        has_n = (mask & 1) != 0
        has_e = (mask & 2) != 0
        has_s = (mask & 4) != 0
        has_w = (mask & 8) != 0
        tile = (stone_top if not has_n else stone_trim if not has_s else stone_center).copy()
        px = tile.load()
        if not has_w:
            for y in range(16):
                px[0, y] = (24, 24, 18, 255)
        if not has_e:
            for y in range(16):
                px[15, y] = (24, 24, 18, 255)
        if not has_n:
            tile.alpha_composite(stone_moss)
        save_rgba(f"env/stone_{mask}.rgba", tile)

    stone_cracked = ImageEnhance.Brightness(tb.crop((160, 32, 176, 48))).enhance(0.8)
    save_rgba("env/stone_cracked.rgba", stone_cracked)

    # Bedrock (dark deep jungle rock)
    bedrock = ImageEnhance.Brightness(earth_variants[0]).enhance(0.55)
    save_rgba("env/bedrock.rgba", bedrock)

    # Recessed backwalls directly from real Broforce dark earth & bunker sheets!
    bw_earth_0 = ImageEnhance.Brightness(earth_variants[0]).enhance(0.58)
    bw_earth_1 = ImageEnhance.Brightness(earth_variants[2]).enhance(0.58)
    save_rgba("env/backwall_earth_0.rgba", bw_earth_0)
    save_rgba("env/backwall_earth_1.rgba", bw_earth_1)

    # Solid dark interior bunker backwalls (guaranteed opaque from temple_bricks interior courses!)
    bw_base_0 = Image.new("RGBA", (16, 16), (26, 28, 20, 255))
    bw_base_0.alpha_composite(ImageEnhance.Brightness(tb.crop((0, 96, 16, 112))).enhance(0.65))
    bw_base_1 = Image.new("RGBA", (16, 16), (26, 28, 20, 255))
    bw_base_1.alpha_composite(ImageEnhance.Brightness(tb.crop((16, 96, 32, 112))).enhance(0.62))
    # Framed bunker window slit over opaque dark wall
    bw_window = bw_base_0.copy()
    w_px = bw_window.load()
    for y in range(4, 11):
        for x in range(3, 13):
            if x in (6, 9):
                w_px[x, y] = (20, 22, 16, 255)
            else:
                w_px[x, y] = (54, 96, 126, 255)
    save_rgba("env/backwall_bunker_0.rgba", bw_base_0)
    save_rgba("env/backwall_bunker_1.rgba", bw_base_1)
    save_rgba("env/backwall_window.rgba", bw_window)

    # Wood bridge (real Broforce truss from bridge 256x256!), crate, ladder, spikes, ice
    br_sheet = pick_variant(bank["bridge"], lambda im: 1000.0 if im.size == (256, 256) else 0.0)
    wood_bridge = br_sheet.crop((16, 16, 32, 32))
    if wood_bridge.getbbox() is None:
        wood_bridge = br_sheet.crop((0, 16, 16, 32))
    save_rgba("env/wood_bridge.rgba", wood_bridge)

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

    # Decor: real Broforce jungle fern, hanging vines, grey oil drums, wooden crates, red skull banner, palms!
    fern = pick_variant(bank["jungle_lush_fern001"], lambda im: avg_rgb(im)[1] - avg_rgb(im)[0])
    save_rgba("env/bush.rgba", fern.crop((4, 14, 28, 32)).resize((18, 12), Image.Resampling.NEAREST))

    vine_long = jd.crop((32, 72, 48, 86))
    vine_short = jd.crop((48, 72, 64, 81))
    save_rgba("env/vine_long.rgba", vine_long)
    save_rgba("env/vine_short.rgba", vine_short)

    # Real Broforce grey oil drum stack (two drums side-by-side from oilbarrel 16x32!)
    oil = bank["oilbarrel"][0].crop((0, 16, 16, 32))
    drums = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    oil_half = oil.resize((8, 14), Image.Resampling.NEAREST)
    drums.alpha_composite(oil_half, (0, 2))
    drums.alpha_composite(oil_half, (8, 2))
    save_rgba("env/bg_drums.rgba", drums)

    bg_crate = ImageEnhance.Brightness(wood_crate).enhance(0.72)
    save_rgba("env/bg_crate.rgba", bg_crate)

    banner = bank["Flag"][0].crop((0, 0, 32, 96)).resize((12, 22), Image.Resampling.NEAREST)
    save_rgba("env/outpost_banner.rgba", banner)

    # Real Broforce foreground tropical palms: thick textured bark trunk from woodenladder/crate + real Tree_Top_1_Front fronds!
    crown_raw = pick_variant(bank["Tree_Top_1_Front"], lambda im: avg_rgb(im)[1])
    crown_bb = crown_raw.getbbox() or (44, 24, 96, 72)
    crown = crown_raw.crop(crown_bb)
    cr_px = crown.load()
    for y in range(crown.height):
        for x in range(crown.width):
            r, g, b, a = cr_px[x, y]
            if a > 0:
                cr_px[x, y] = (min(255, int(r * 1.18 + 20)), min(255, int(g * 1.18 + 14)), int(b * 0.55), a)

    # Sturdy segmented bark trunk sourced from original wood texture (wood_crate vertical plank)
    bark_tile = wood_crate.crop((1, 1, 7, 15))
    for tall, fname, (pw, ph) in [(True, "env/palm_tall.rgba", (46, 56)), (False, "env/palm_short.rgba", (36, 42))]:
        palm = Image.new("RGBA", (pw, ph), (0, 0, 0, 0))
        tw = 6 if tall else 5
        cx = pw // 2
        for ty in range(12, ph):
            frac = (ty - 12) / max(1, ph - 12)
            lean = int(((1.0 - frac) ** 2) * (3.0 if tall else -2.0))
            row_img = bark_tile.crop((0, (ty % 14), 6, (ty % 14) + 1)).resize((tw, 1), Image.Resampling.NEAREST)
            palm.alpha_composite(row_img, (cx - tw // 2 + lean, ty))
        c_img = crown.resize((pw - 2, int(ph * 0.56)), Image.Resampling.NEAREST)
        palm.alpha_composite(c_img, ((pw - c_img.width) // 2 + (3 if tall else -2), 0))
        save_rgba(fname, palm)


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

    # Real Broforce ExplosionBallFlame (1024x64 -> 32x32/64x64 frames!)
    eb = bank["ExplosionBallFlame"][0]
    # 32 frames of 32x64 or 16 frames of 64x64 — cells are 32px wide centered vertically!
    for idx, col in enumerate([2, 5, 9, 13]):
        cell = eb.crop((col * 32, 16, (col + 1) * 32, 48))
        save_rgba(f"vfx/fireball_{idx}.rgba", cell)
    for idx, col in enumerate([16, 19, 22]):
        cell = eb.crop((col * 32, 16, (col + 1) * 32, 48))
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

    # Debris & blood from real DirtShrapnel, WoodShrpnellBridge, BloodRed, BloodSpray1
    save_rgba("vfx/debris_dirt.rgba", bank["DirtShrapnel"][0].resize((6, 6), Image.Resampling.NEAREST))
    save_rgba("vfx/debris_stone.rgba", bank["MetalShrpnell_Square 1"][0].resize((6, 6), Image.Resampling.NEAREST))
    save_rgba("vfx/debris_wood.rgba", bank["WoodShrpnellBridge"][0].resize((8, 4), Image.Resampling.NEAREST))
    save_rgba("vfx/blood_drop.rgba", bank["BloodRed"][0])

    # Persistent battlefield decals (scorch & blood)
    scorch = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    spx = scorch.load()
    for y in range(16):
        for x in range(16):
            d2 = (x - 7.5) ** 2 + (y - 7.5) ** 2
            if d2 < 36:
                spx[x, y] = (14, 14, 12, 140 if d2 < 18 else 80)
    save_rgba("vfx/decal_scorch.rgba", scorch)

    blood_decal = bank["BloodSpray1"][0].resize((14, 10), Image.Resampling.NEAREST)
    save_rgba("vfx/decal_blood.rgba", blood_decal)

    # Projectiles from real Broforce projectile sheets!
    def solid_box(w: int, h: int, col: tuple[int, int, int, int]) -> Image.Image:
        return Image.new("RGBA", (w, h), col)

    bullet = bank["bulletShockwave"][0].crop((0, 0, 16, 16))
    bb = bullet.getbbox()
    save_rgba("proj/bullet.rgba", bullet.crop(bb).resize((10, 4), Image.Resampling.NEAREST) if bb else solid_box(10, 4, (255, 245, 160, 255)))
    save_rgba("proj/enemy_bullet.rgba", solid_box(6, 4, (255, 86, 56, 255)))

    rocket = bank["rocket_dredd"][0].crop((0, 0, 16, 16))
    save_rgba("proj/rocket.rgba", rocket.resize((12, 6), Image.Resampling.NEAREST))
    save_rgba("proj/grenade.rgba", bank["FlashBang"][0].crop((4, 4, 12, 12)))
    save_rgba("proj/fire_grenade.rgba", bank["HelicopterEvilGranade"][0].crop((4, 4, 12, 12)))
    save_rgba("proj/enemy_grenade.rgba", bank["HelicopterEvilGranade"][0].crop((4, 4, 12, 12)))
    save_rgba("proj/flame.rgba", bank["firePuff2"][0])
    save_rgba("proj/tnt.rgba", bank["explodingbarrel"][0].crop((4, 18, 12, 28)))
    save_rgba("proj/turkey.rgba", bank["cratePiggy"][0].crop((2, 3, 14, 13)))
    save_rgba("proj/knife.rgba", bank["BrocheteMachete"][0].crop((0, 4, 12, 12)))
    save_rgba("proj/machete.rgba", bank["BrocheteMachete"][0].crop((0, 2, 14, 14)))
    save_rgba("proj/bomerang.rgba", bank["ThrowingGlaiveBlade"][0].crop((2, 2, 14, 14)))
    save_rgba("proj/shockwave.rgba", bank["Fireball2"][0].crop((0, 8, 24, 24)))
    save_rgba("proj/beacon.rgba", bank["crateAirstrike"][0].crop((3, 3, 13, 13)))
    save_rgba("proj/slash.rgba", bank["DisappearPuffRing"][0].crop((32, 0, 64, 32)).resize((20, 20), Image.Resampling.NEAREST))
    save_rgba("proj/muzzle_flash.rgba", bank["firePuff0_white"][0].resize((14, 10), Image.Resampling.NEAREST))
    save_rgba("proj/explosion_core.rgba", eb.crop((64, 16, 96, 48)))
    save_rgba("proj/particle_square.rgba", solid_box(4, 4, (255, 255, 255, 255)))
    save_rgba("proj/rc_car.rgba", bank["crateRemoteControlCar"][0].crop((2, 4, 14, 12)))
    save_rgba("proj/chakram.rgba", bank["Xebro_Chackram"][0].crop((0, 0, 16, 16)).resize((10, 10), Image.Resampling.NEAREST))

    tank_raw = bank["TANKBRO_TANK"][0].crop((0, 0, 64, 64))
    tbb = tank_raw.getbbox() or (8, 16, 56, 56)
    save_rgba("proj/falling_tank.rgba", tank_raw.crop(tbb).resize((26, 18), Image.Resampling.NEAREST))


def extract_enemies_and_bros(bank: dict[str, list[Image.Image]]) -> None:
    # 6 Enemy Archetypes (5 real animation frames each!)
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
            # Heavy mookbig_anim is 64x64 cells -> resize cleanly to 24x22
            frames = {}
            for fname, (c, r) in [("idle", (0, 0)), ("run_a", (1, 0)), ("run_b", (2, 0)), ("jump", (0, 2)), ("climb", (0, 1))]:
                im = slice_cell(body, c, r, 64, 64).copy()
                if gun is not None:
                    im.alpha_composite(slice_cell(gun, 0, 0, 64, 64))
                bb = im.getbbox() or (16, 16, 48, 62)
                cropped = im.crop(bb).resize((22, 20), Image.Resampling.NEAREST)
                out = Image.new("RGBA", (24, 22), (0, 0, 0, 0))
                out.alpha_composite(cropped, (1, 0))
                frames[fname] = out
        else:
            frames = extract_5_frames(body, gun, 32)
        for fname, img in frames.items():
            save_rgba(f"enemies/{key}_{fname}.rgba", img)

    # Turret from mook_Gun_Placement + mook_GunPlacement_Gun
    base = bank["mook_Gun_Placement"][0].crop((0, 0, 32, 32))
    gun_p = bank["mook_GunPlacement_Gun"][0].crop((0, 0, 32, 32))
    turret = base.copy()
    turret.alpha_composite(gun_p)
    tbb = turret.getbbox() or (4, 8, 28, 32)
    t_crop = turret.crop(tbb).resize((22, 19), Image.Resampling.NEAREST)
    t_out = Image.new("RGBA", (24, 22), (0, 0, 0, 0))
    t_out.alpha_composite(t_crop, (1, 0))
    for fname in ("idle", "run_a", "run_b", "jump", "climb"):
        save_rgba(f"enemies/turret_{fname}.rgba", t_out)

    # All 48 Playable Bros (5 real animation frames + 26x26 HUD portrait each!)
    missing = []
    for idx, (body_name, gun_name, avatar_name) in enumerate(BRO_SHEETS):
        if body_name not in bank:
            missing.append(body_name)
            continue
        body = bank[body_name][0]
        gun = bank[gun_name][0] if gun_name and gun_name in bank else None
        avatar = bank[avatar_name][0] if avatar_name and avatar_name in bank else None

        frames = extract_5_frames(body, gun, 32)
        for fname, img in frames.items():
            save_rgba(f"bros/{idx}_{fname}.rgba", img)
        save_rgba(f"portraits/{idx}.rgba", make_portrait_26(body, avatar))

    if missing:
        print("WARNING: missing bro sheets:", missing)
    else:
        print("Extracted all 48/48 playable Bros + portraits!")


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract local Broforce assets into assets/local/")
    parser.add_argument("--app", default=DEFAULT_APP, help="Path to Broforce.app")
    args = parser.parse_args()

    bank = load_textures(Path(args.app))
    extract_parallax(bank)
    extract_terrain_and_decor(bank)
    extract_props_and_bosses(bank)
    extract_vfx_and_projectiles(bank)
    extract_enemies_and_bros(bank)

    total = sum(1 for _ in OUT_ROOT.rglob("*.rgba"))
    print(f"Done! Wrote {total} sprites into {OUT_ROOT}")


if __name__ == "__main__":
    main()
