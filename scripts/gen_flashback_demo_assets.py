#!/usr/bin/env python3
"""Generate the original pixel art and sound effects of the platformer demo.

    uv run --with Pillow==13.0.0 python3 scripts/gen_flashback_demo_assets.py

Writes into assets/demos/flashback/. The output is deterministic: every pixel
and sample comes from the constants below or from a fixed-seed hash, and the
Pillow pin keeps the PNG encoding stable.

tileset.png, 16x16 cells, 8 columns x 2 rows, row-major:
     0 empty (transparent)        8 cavern backwall
     1 mossy jungle earth         9 station panel backwall
     2 jungle stone terrace      10 glowing conduit
     3 steel bulkhead            11 vine trim
     4 one-way catwalk grating   12 duct ceiling
     5 ladder                    13 duct floor
     6 plasma hazard strip       14 beacon pedestal
     7 destructible crate        15 doorway frame

explorer.png, 24x32 cells, 8 columns x 2 rows, facing right, feet on the bottom
row and centered on x = 12:
     0 idle       4 run 3        8 climb 0      12 roll 1
     1 run 0      5 jump         9 climb 1      13 ladder 0
     2 run 1      6 fall        10 crouch       14 ladder 1
     3 run 2      7 hang        11 roll 0       15 idle breath
The hang pose puts the hands on a ledge corner 6 px ahead and 22 px above the
feet, matching PhysicsConfig::ledge_hang_offset.

props.png, 16x16 cells, 8 columns x 1 row:
     0 memory prism (item "holocube")   4 security door, closed
     1 access keycard                   5 elevator deck
     2 console switch, off              6 sector 2 beacon
     3 console switch, on               7 teleporter pad
The door is meant to be drawn at 16x32 and the deck at 32x8.
"""

import math
import random
import struct
import wave
from pathlib import Path

from PIL import Image

OUT = Path(__file__).resolve().parents[1] / "assets" / "demos" / "flashback"

CLEAR = (0, 0, 0, 0)


def rgb(hex_color, alpha=255):
    return (*bytes.fromhex(hex_color), alpha)


def noise(x, y, seed=0):
    """A stable pseudo-random byte for a pixel."""
    n = (x * 374761393 + y * 668265263 + seed * 2246822519) & 0xFFFFFFFF
    n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFFFFFF
    return (n ^ (n >> 16)) & 0xFF


def put(img, x, y, color):
    if 0 <= x < img.width and 0 <= y < img.height:
        img.putpixel((x, y), color)


def rect(img, x0, y0, x1, y1, color):
    """Fill the inclusive rectangle."""
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            put(img, x, y, color)


def stamp(img, rows, palette, x, y):
    """Draw character art; '.' leaves the pixel untouched."""
    for dy, row in enumerate(rows):
        for dx, key in enumerate(row):
            if key != ".":
                put(img, x + dx, y + dy, palette[key])


def outline(img, color):
    """Surround every opaque shape with a 1 px border."""
    source = img.copy()
    for y in range(img.height):
        for x in range(img.width):
            if source.getpixel((x, y))[3]:
                continue
            for nx, ny in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
                if (
                    0 <= nx < img.width
                    and 0 <= ny < img.height
                    and source.getpixel((nx, ny))[3] == 255
                ):
                    img.putpixel((x, y), color)
                    break


def sheet(cells, size, columns):
    rows = math.ceil(len(cells) / columns)
    out = Image.new("RGBA", (size[0] * columns, size[1] * rows), CLEAR)
    for i, cell in enumerate(cells):
        out.paste(cell, ((i % columns) * size[0], (i // columns) * size[1]))
    return out


# Tiles


def tile():
    return Image.new("RGBA", (16, 16), CLEAR)


def speckle(img, base, dark, light, seed, x0=0, y0=0, x1=15, y1=15):
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            n = noise(x, y, seed)
            put(img, x, y, dark if n < 44 else light if n > 226 else base)


def mossy_earth():
    img = tile()
    speckle(img, rgb("5a3d2b"), rgb("432c22"), rgb("70503a"), 1)
    for x, y in ((2, 8), (9, 7), (13, 11), (5, 13)):
        rect(img, x, y, x + 2, y + 1, rgb("8a7058"))
        rect(img, x, y + 2, x + 2, y + 2, rgb("33211b"))
        put(img, x, y, rgb("a68d70"))
    depth = (5, 6, 5, 4, 4, 7, 5, 4, 5, 6, 8, 5, 4, 4, 6, 5)
    for x, d in enumerate(depth):
        for y in range(d):
            shade = "8fce4e" if y == 0 else "5c9c3a" if y < 3 else "3d7030"
            put(img, x, y, rgb(shade))
        if noise(x, 0, 2) > 170:
            put(img, x, 1, rgb("b4e066"))
        put(img, x, d, rgb("2c2a1c"))
    return img


def stone_terrace():
    img = tile()
    speckle(img, rgb("7d7f6c"), rgb("696b5b"), rgb("918f7a"), 3)
    rect(img, 0, 0, 15, 0, rgb("c0c09c"))
    rect(img, 0, 1, 15, 2, rgb("9c9e82"))
    mortar = rgb("34372e")
    rect(img, 0, 7, 15, 7, mortar)
    rect(img, 0, 15, 15, 15, mortar)
    rect(img, 4, 0, 4, 6, mortar)
    rect(img, 12, 8, 12, 14, mortar)
    rect(img, 0, 8, 11, 8, rgb("a4a58a"))
    rect(img, 13, 8, 15, 8, rgb("a4a58a"))
    for x, y in ((1, 0), (2, 0), (2, 1), (8, 0), (9, 0), (10, 0), (9, 1), (14, 0)):
        put(img, x, y, rgb("6fae42"))
    for x, y in ((3, 8), (3, 9), (10, 8), (5, 2)):
        put(img, x, y, rgb("4c8236"))
    return img


def steel_bulkhead():
    img = tile()
    speckle(img, rgb("5c6c84"), rgb("566479"), rgb("64758e"), 4)
    rect(img, 0, 0, 15, 0, rgb("a8bcd2"))
    rect(img, 0, 1, 0, 14, rgb("8499b2"))
    rect(img, 15, 1, 15, 15, rgb("323c50"))
    rect(img, 0, 15, 15, 15, rgb("283042"))
    rect(img, 1, 7, 14, 7, rgb("36415a"))
    rect(img, 1, 8, 14, 8, rgb("8499b2"))
    for x, y in ((2, 2), (12, 2), (2, 11), (12, 11)):
        rect(img, x, y, x + 1, y + 1, rgb("36415a"))
        put(img, x, y, rgb("c2d4e6"))
    return img


def catwalk():
    img = tile()
    rect(img, 0, 0, 15, 0, rgb("eef2d0"))
    rect(img, 0, 1, 15, 1, rgb("d6b648"))
    for x in range(16):
        for y in (2, 3):
            if x % 4 in (0, 1):
                put(img, x, y, rgb("8c98a8" if x % 4 == 0 else "5a6478"))
    rect(img, 0, 4, 15, 4, rgb("7c8798"))
    rect(img, 0, 5, 15, 5, rgb("262c3a"))
    for i in range(5):
        put(img, 2 + i, 6 + i, rgb("47516a"))
        put(img, 13 - i, 6 + i, rgb("47516a"))
    return img


def ladder():
    img = tile()
    for y in range(16):
        for x, color in ((3, "b8d0da"), (4, "56707e"), (11, "b8d0da"), (12, "56707e")):
            put(img, x, y, rgb(color))
        for x in (2, 13):
            put(img, x, y, rgb("18202c"))
    for y in range(1, 16, 5):
        rect(img, 5, y, 10, y, rgb("f0c85a"))
        rect(img, 5, y + 1, 10, y + 1, rgb("8a6424"))
    return img


def plasma_strip():
    img = tile()
    heights = (4, 6, 9, 7, 5, 8, 11, 8, 4, 6, 10, 8, 5, 9, 7, 5)
    for x, h in enumerate(heights):
        for y in range(12 - h, 12):
            t = (y - (12 - h)) / h
            if t < 0.3:
                color = rgb("c0207a", 170)
            elif t < 0.6:
                color = rgb("ff3c8c")
            elif t < 0.85:
                color = rgb("ff9a50")
            else:
                color = rgb("fff2b0")
            put(img, x, y, color)
    rect(img, 0, 12, 15, 15, rgb("2e2634"))
    rect(img, 0, 12, 15, 12, rgb("6c5a70"))
    for x in range(16):
        if x % 4 in (1, 2):
            put(img, x, 12, rgb("ffe070"))
            put(img, x, 14, rgb("d0662c"))
    return img


def crate():
    img = tile()
    speckle(img, rgb("a8702e"), rgb("96602a"), rgb("bc8438"), 7)
    edge = rgb("3c2414")
    rect(img, 0, 0, 15, 15, edge)
    speckle(img, rgb("a8702e"), rgb("96602a"), rgb("bc8438"), 7, 1, 1, 14, 14)
    rect(img, 1, 1, 14, 2, rgb("d8a44c"))
    rect(img, 1, 13, 14, 14, rgb("74481f"))
    rect(img, 3, 3, 12, 12, rgb("82531f"))
    for i in range(10):
        for x in (3 + i, 12 - i):
            put(img, x, 3 + i, rgb("e0b054"))
            if i < 9:
                put(img, x, 4 + i, rgb("5a3818"))
    for x, y in ((8, 1), (9, 2), (8, 3), (9, 4), (10, 4), (2, 10), (3, 11)):
        put(img, x, y, edge)
    for x, y in ((1, 1), (13, 1), (1, 13), (13, 13)):
        rect(img, x, y, x + 1, y + 1, rgb("cfd6de"))
        put(img, x + 1, y + 1, rgb("667080"))
    return img


def cavern_backwall():
    img = tile()
    speckle(img, rgb("1b1a22"), rgb("18171f"), rgb("1f1e27"), 8)
    for x0, y0, w in ((1, 2, 5), (9, 5, 6), (3, 10, 4), (12, 13, 5), (7, 0, 3)):
        for dx in range(w):
            put(img, (x0 + dx) % 16, y0, rgb("23222c"))
            put(img, (x0 + dx) % 16, (y0 + 1) % 16, rgb("16151c"))
    return img


def panel_backwall():
    img = tile()
    speckle(img, rgb("1c2638"), rgb("1a2334"), rgb("1e293d"), 9)
    rect(img, 0, 0, 15, 0, rgb("161e2e"))
    rect(img, 0, 0, 0, 15, rgb("161e2e"))
    rect(img, 1, 1, 15, 1, rgb("212c42"))
    rect(img, 1, 1, 1, 15, rgb("202a40"))
    for x, y in ((3, 3), (13, 3), (3, 13), (13, 13)):
        put(img, x, y, rgb("2a3854"))
    return img


def conduit():
    img = tile()
    for y, color, alpha in (
        (3, "2ce0e8", 40),
        (4, "2ce0e8", 90),
        (5, "1a2a3c", 255),
        (6, "2c8ea4", 255),
        (7, "d8ffff", 255),
        (8, "5cf0f4", 255),
        (9, "22607c", 255),
        (10, "101a28", 255),
        (11, "2ce0e8", 90),
        (12, "2ce0e8", 40),
    ):
        rect(img, 0, y, 15, y, rgb(color, alpha))
    rect(img, 2, 4, 3, 11, rgb("66768e"))
    rect(img, 2, 4, 3, 4, rgb("aabace"))
    rect(img, 2, 11, 3, 11, rgb("333c4e"))
    rect(img, 10, 7, 11, 7, rgb("ffffff"))
    return img


def vine_trim():
    img = tile()
    depth = (3, 2, 3, 2, 1, 2, 3, 2, 2, 3, 2, 1, 2, 3, 2, 2)
    for x, d in enumerate(depth):
        for y in range(d):
            put(img, x, y, rgb("2e5a2c" if (x + y) % 3 else "467c38"))
    for x, length in ((2, 11), (6, 6), (9, 14), (13, 8)):
        for y in range(2, length):
            sway = 1 if (y // 3) % 2 else 0
            put(img, x + sway, y, rgb("3a6a30"))
            if y % 3 == 1:
                put(img, x + sway - 1, y, rgb("66a844"))
            if y % 4 == 2:
                put(img, x + sway + 1, y, rgb("528c3a"))
        put(img, x + (1 if ((length - 1) // 3) % 2 else 0), length - 1, rgb("9ad65a"))
    return img


def duct_ceiling():
    img = tile()
    speckle(img, rgb("556278"), rgb("4f5b70"), rgb("5d6a82"), 12)
    rect(img, 0, 0, 15, 0, rgb("7d8ea8"))
    for y in (3, 6):
        rect(img, 2, y, 13, y, rgb("262d3c"))
        rect(img, 2, y + 1, 13, y + 1, rgb("7d8ea8"))
    rect(img, 0, 10, 15, 10, rgb("2a3040"))
    for x in range(16):
        stripe = "f0bc34" if (x % 8) < 4 else "2a2420"
        put(img, x, 11, rgb(stripe))
        put(img, x, 12, rgb("f0bc34" if ((x + 1) % 8) < 4 else "2a2420"))
    rect(img, 0, 13, 15, 14, rgb("39435a"))
    rect(img, 0, 15, 15, 15, rgb("a2b2c8"))
    return img


def duct_floor():
    img = tile()
    speckle(img, rgb("47526a"), rgb("414b61"), rgb("4f5b74"), 13)
    rect(img, 0, 0, 15, 0, rgb("b4c4d8"))
    rect(img, 0, 1, 15, 1, rgb("7484a0"))
    for x in range(1, 16, 4):
        rect(img, x, 2, x + 1, 5, rgb("1a202c"))
        rect(img, x, 6, x + 1, 6, rgb("8494ae"))
    rect(img, 0, 9, 15, 9, rgb("2a3040"))
    rect(img, 0, 10, 15, 10, rgb("66748e"))
    rect(img, 0, 15, 15, 15, rgb("262c3a"))
    return img


def pedestal():
    img = tile()
    for y, inset in ((11, 4), (12, 3), (13, 2), (14, 2), (15, 1)):
        rect(img, inset, y, 15 - inset, y, rgb("5a6680"))
        put(img, inset, y, rgb("93a4c0"))
        put(img, 15 - inset, y, rgb("2e364a"))
    rect(img, 4, 11, 11, 11, rgb("aabbd4"))
    rect(img, 5, 13, 10, 13, rgb("ffb43c"))
    rect(img, 1, 15, 14, 15, rgb("2e364a"))
    return img


def doorway_frame():
    img = tile()
    for y in range(16):
        for x0 in (0, 13):
            for x in range(x0, x0 + 3):
                put(img, x, y, rgb("e8b030" if ((x + y) % 8) < 4 else "262028"))
        put(img, 3, y, rgb("6a7890"))
        put(img, 12, y, rgb("2c3448"))
    return img


def tileset():
    tiles = [
        tile(),
        mossy_earth(),
        stone_terrace(),
        steel_bulkhead(),
        catwalk(),
        ladder(),
        plasma_strip(),
        crate(),
        cavern_backwall(),
        panel_backwall(),
        conduit(),
        vine_trim(),
        duct_ceiling(),
        duct_floor(),
        pedestal(),
        doorway_frame(),
    ]
    return sheet(tiles, (16, 16), 8)


# Explorer: a station surveyor in a coral pressure suit.

PALETTE = {
    "O": rgb("140e1a"),
    "H": rgb("ece4d0"),
    "h": rgb("a49e96"),
    "V": rgb("3cd6ce"),
    "v": rgb("1c6e82"),
    "w": rgb("e6fffa"),
    "S": rgb("e4683a"),
    "s": rgb("9c3c30"),
    "L": rgb("ff9a58"),
    "P": rgb("586884"),
    "p": rgb("343e58"),
    "G": rgb("96ff8c"),
    "g": rgb("3c9a58"),
    "B": rgb("3a3248"),
    "b": rgb("6c5c70"),
    "M": rgb("c8c0b4"),
}

HEAD = (
    "..HHHHH..",
    ".HHHHHHh.",
    "HHHHvvvvv",
    "HHHvVVwVv",
    "HHHvVVVVv",
    "hHHHvvvv.",
    ".hHHHHHh.",
    "..hMMMh..",
)
TORSO = (
    ".SSSLL.",
    "sSSSSLL",
    "sSSSSSL",
    "sSSSSMM",
    "sSSSSSS",
    "BBBBbwB",
    ".sSSSs.",
)
CROUCH_TORSO = (
    ".SSSSLL.",
    "sSSSSSSL",
    "sSSSSSMM",
    "BBBBBbwB",
    ".sSSSSs.",
)
PACK = (
    ".PP",
    "PPP",
    "PGP",
    "PgP",
    "PPP",
    "pPP",
    ".pp",
)
ROLL = (
    "....PPHH....",
    "..PPPPHHHH..",
    ".PPGPHHvvvv.",
    ".PPPSHHvVwv.",
    "PPSSSSHvvvv.",
    "pSSSSSSHHHh.",
    "sSSSBBSSSSLL",
    "sSSBBBBSSSSL",
    ".sSSSBBSSSS.",
    ".bBsSSSsSSb.",
    "..BBssssBB..",
    "....BBBB....",
)


def brush_line(img, points, color):
    """Draw a 2 px thick polyline; points are the top left of the brush."""
    for (x0, y0), (x1, y1) in zip(points, points[1:]):
        steps = max(abs(x1 - x0), abs(y1 - y0), 1)
        for i in range(steps + 1):
            x = round(x0 + (x1 - x0) * i / steps)
            y = round(y0 + (y1 - y0) * i / steps)
            rect(img, x, y, x + 1, y + 1, color)


def leg(img, hip, knee, ankle, far):
    """`ankle` is the top left of the boot, which is two rows high."""
    brush_line(
        img, [hip, knee, (ankle[0], ankle[1] - 1)], PALETTE["s" if far else "S"]
    )
    x, y = ankle
    boot = ("BB..", "BBBB") if far else ("Bbb.", "BBBB")
    stamp(img, boot, PALETTE, x, y)


def arm(img, shoulder, elbow, hand, far):
    layer = Image.new("RGBA", img.size, CLEAR)
    brush_line(layer, [shoulder, elbow, hand], PALETTE["s" if far else "S"])
    x, y = hand
    rect(layer, x, y, x + 1, y + 1, PALETTE["B" if far else "b"])
    if not far:
        # Separates the near arm from the torso behind it.
        outline(layer, PALETTE["s"])
    img.alpha_composite(layer)


def pose(head, torso, pack, near_leg, far_leg, near_arm, far_arm, crouched=False):
    img = Image.new("RGBA", (24, 32), CLEAR)
    arm(img, *far_arm, far=True)
    leg(img, *far_leg, far=True)
    stamp(img, PACK[1:6] if crouched else PACK, PALETTE, *pack)
    stamp(img, CROUCH_TORSO if crouched else TORSO, PALETTE, *torso)
    leg(img, *near_leg, far=False)
    stamp(img, HEAD, PALETTE, *head)
    arm(img, *near_arm, far=False)
    outline(img, PALETTE["O"])
    return img


def upright(near_leg, far_leg, near_arm, far_arm, dy=0):
    """A standing body; `dy` lowers the upper body."""
    return pose(
        (8, 7 + dy),
        (9, 15 + dy),
        (6, 15 + dy),
        near_leg,
        far_leg,
        near_arm,
        far_arm,
    )


def roll(turned):
    img = Image.new("RGBA", (24, 32), CLEAR)
    stamp(img, ROLL, PALETTE, 6, 19)
    if turned:
        ball = img.crop((6, 19, 18, 31)).transpose(Image.Transpose.ROTATE_180)
        img.paste(ball, (6, 19))
    outline(img, PALETTE["O"])
    return img


def ladder_pose():
    """Back view, left hand high and right knee raised."""
    img = Image.new("RGBA", (24, 32), CLEAR)
    brush_line(img, [(9, 16), (6, 13), (6, 9)], PALETTE["S"])
    rect(img, 6, 7, 7, 8, PALETTE["b"])
    brush_line(img, [(13, 17), (16, 18), (16, 15)], PALETTE["S"])
    rect(img, 16, 13, 17, 14, PALETTE["b"])
    brush_line(img, [(9, 22), (9, 25), (9, 28)], PALETTE["S"])
    stamp(img, ("BBB", "BBB"), PALETTE, 8, 29)
    brush_line(img, [(13, 22), (15, 23), (13, 25)], PALETTE["s"])
    stamp(img, ("BBB", "BBB"), PALETTE, 12, 26)
    stamp(
        img,
        (
            "sSSSSSSs",
            "SSSSSSSS",
            "sSSSSSSs",
            "sSSSSSSs",
            "sSSSSSSs",
            "BBBBBBBB",
            "sSSssSSs",
        ),
        PALETTE,
        8,
        15,
    )
    stamp(
        img,
        ("PPPPPP", "PGPPgP", "PPPPPP", "PppppP", "pppppp"),
        PALETTE,
        9,
        16,
    )
    stamp(
        img,
        (
            "..HHHH..",
            ".HHHHHH.",
            "HHHHHHHH",
            "hHHHHHHh",
            "hPPPPPPh",
            "hHHHHHHh",
            ".hHHHHh.",
            "..hMMh..",
        ),
        PALETTE,
        8,
        7,
    )
    outline(img, PALETTE["O"])
    return img


def explorer():
    stand_near = ((13, 22), (13, 25), (13, 29))
    stand_far = ((10, 22), (10, 25), (9, 29))
    idle = upright(
        stand_near,
        stand_far,
        ((11, 17), (11, 20), (12, 23)),
        ((13, 17), (14, 20), (15, 22)),
    )
    breath = upright(
        stand_near,
        stand_far,
        ((11, 17), (10, 20), (11, 23)),
        ((13, 17), (15, 20), (15, 21)),
    )
    run = [
        # Contact, near leg leading.
        upright(
            ((12, 22), (15, 25), (16, 29)),
            ((11, 22), (9, 26), (5, 27)),
            ((11, 17), (8, 19), (7, 22)),
            ((13, 17), (15, 20), (17, 18)),
            dy=1,
        ),
        # Passing, far leg swinging through.
        upright(
            ((12, 22), (12, 25), (11, 29)),
            ((11, 22), (15, 24), (11, 26)),
            ((11, 17), (10, 20), (11, 22)),
            ((13, 17), (14, 20), (15, 21)),
        ),
        # Contact, far leg leading.
        upright(
            ((11, 22), (9, 26), (5, 27)),
            ((12, 22), (15, 25), (16, 29)),
            ((11, 17), (15, 20), (17, 18)),
            ((13, 17), (8, 19), (7, 22)),
            dy=1,
        ),
        # Passing, near leg swinging through.
        upright(
            ((11, 22), (15, 24), (11, 26)),
            ((12, 22), (12, 25), (11, 29)),
            ((11, 17), (12, 20), (14, 21)),
            ((13, 17), (11, 20), (10, 22)),
        ),
    ]
    jump = upright(
        ((13, 22), (16, 23), (14, 27)),
        ((10, 22), (10, 26), (6, 28)),
        ((11, 17), (16, 17), (17, 13)),
        ((13, 17), (7, 18), (5, 20)),
    )
    fall = upright(
        ((13, 22), (15, 25), (15, 29)),
        ((10, 22), (8, 25), (6, 27)),
        ((11, 17), (16, 15), (17, 11)),
        ((10, 17), (6, 15), (4, 12)),
    )
    hang = pose(
        (6, 11),
        (8, 18),
        (5, 18),
        ((12, 24), (12, 27), (12, 29)),
        ((10, 24), (10, 26), (9, 28)),
        ((12, 19), (16, 16), (16, 9)),
        ((10, 19), (15, 15), (15, 10)),
    )
    climb_pull = pose(
        (9, 11),
        (9, 18),
        (6, 18),
        ((13, 24), (17, 25), (14, 28)),
        ((11, 24), (10, 27), (9, 29)),
        ((12, 20), (16, 21), (16, 24)),
        ((14, 20), (17, 22), (17, 24)),
    )
    climb_knee = pose(
        (10, 17),
        (8, 24),
        (5, 24),
        ((13, 27), (17, 26), (16, 29)),
        ((10, 27), (8, 29), (5, 29)),
        ((12, 25), (15, 27), (17, 29)),
        ((14, 25), (17, 27), (18, 28)),
        crouched=True,
    )
    crouch = pose(
        (9, 19),
        (8, 24),
        (5, 24),
        ((12, 27), (16, 26), (15, 29)),
        ((10, 27), (8, 29), (6, 29)),
        ((12, 26), (15, 28), (17, 27)),
        ((13, 26), (15, 27), (16, 27)),
        crouched=True,
    )
    climbing = ladder_pose()
    frames = [
        idle,
        *run,
        jump,
        fall,
        hang,
        climb_pull,
        climb_knee,
        crouch,
        roll(False),
        roll(True),
        climbing,
        climbing.transpose(Image.Transpose.FLIP_LEFT_RIGHT),
        breath,
    ]
    return sheet(frames, (24, 32), 8)


# Props

PROP_PALETTE = {
    "O": rgb("140e1a"),
    "W": rgb("f4ffff"),
    "C": rgb("66ecf2"),
    "c": rgb("2c9cc0"),
    "M": rgb("b47cff"),
    "m": rgb("6c40b8"),
    "Y": rgb("f2c04c"),
    "y": rgb("a87428"),
    "K": rgb("e8e0cc"),
    "k": rgb("a89e8c"),
    "D": rgb("2c3448"),
    "d": rgb("46526c"),
    "E": rgb("6c7c98"),
    "F": rgb("a8bcd2"),
    "R": rgb("ff4c54"),
    "r": rgb("8c2430"),
    "G": rgb("7cff84"),
    "g": rgb("2c8c4c"),
}


def prop(rows, outlined=True, glow=()):
    """`glow` rows are drawn from the top after the outline, without one."""
    img = Image.new("RGBA", (16, 16), CLEAR)
    stamp(img, rows, PROP_PALETTE, 0, 16 - len(rows))
    if outlined:
        outline(img, PROP_PALETTE["O"])
    stamp(img, glow, PROP_PALETTE, 0, 0)
    return img


def props():
    # A tall violet and cyan crystal held by two brass claws.
    prism = prop(
        (
            ".......W........",
            "......WCM.......",
            ".....WCCMM......",
            ".....CCCMm......",
            ".....CWCMm......",
            ".....CCcmm......",
            "...Y.cCcmm.Y....",
            "...Y..cmm..Y....",
            "...yY..m..Yy....",
            "....yYYYYYy.....",
            "......yYy.......",
            "....yYYYYYy.....",
            "................",
        )
    )
    keycard = prop(
        (
            "..KKKKKKKKKKK...",
            "..KRRRRRRRRRK...",
            "..KKKKKKKKKKk...",
            "..KYYYKKddKKk...",
            "..KYyYKKKKKKk...",
            "..KYYYKddddKk...",
            "..KKKKKKKKKKk...",
            "..kkkkkkkkkkk...",
            "................",
            "................",
        )
    )

    def switch(lamp, lamp_dark, lever):
        rows = (
            "...dddddddddd...",
            "...dDDDDDDDDd...",
            f"...dD{lamp * 2}DD{lamp_dark * 2}Dd...",
            f"...dD{lamp * 2}DDDDDd...",
            "...dDDDDDDDDd...",
            "..FFFFFFFFFFFF..",
            "..EEEEEEEEEEEE..",
            "....dEEEEEEd....",
            "....dEYYYYEd....",
            "....dEEEEEEd....",
            "...ddddddddddd..",
        )
        return prop(lever + rows)

    switch_off = switch(
        "R", "r", ("..RR............", "...F............", "....F...........")
    )
    switch_on = switch(
        "G", "g", ("............GG..", "............F...", "...........F....")
    )

    # Drawn for a 1:2 vertical stretch.
    door = prop(
        (
            "dFFFFFFddFFFFFFd",
            "dEEEEEEDDEEEEEEd",
            "dEddddEDDEddddEd",
            "dEEEEEEDDEEEEEEd",
            "dYYDDYYDDYYDDYYd",
            "dEEEEEEDDEEEEEEd",
            "dEddddEDDERRddEd",
            "dEddddEDDERRddEd",
            "dEEEEEEDDEYYddEd",
            "dEEEEEEDDEEEEEEd",
            "dYYDDYYDDYYDDYYd",
            "dEEEEEEDDEEEEEEd",
            "dEddddEDDEddddEd",
            "dEddddEDDEddddEd",
            "dEEEEEEDDEEEEEEd",
            "DDDDDDDDDDDDDDDD",
        ),
        outlined=False,
    )
    # Drawn for a 32x8 quad: every second row is kept.
    deck_rows = (
        "FFFFFFFFFFFFFFFF",
        "YDEEEEEEEEEEEEYD",
        "DYEdEdEddEdEdEDY",
        "YDEEEEEEEEEEEEYD",
        "dddddddddddddddd",
        "DDCCDDDDDDDDCCDD",
        "DDddddddddddddDD",
        "DDDDDDDDDDDDDDDD",
    )
    deck = prop(tuple(row for row in deck_rows for _ in range(2)), outlined=False)
    beacon = prop(
        (
            ".......WW.......",
            "......YWWY......",
            "......YYYY......",
            ".......yy.......",
            ".......FF.......",
            "......CddC......",
            ".......FE.......",
            ".......FE.......",
            "......FEEd......",
            "......FccE......",
            ".....FEEEEd.....",
            "....FEEEEEEd....",
            "...ddddddddddd..",
            "................",
        ),
        glow=(
            "................",
            "................",
            "................",
            "................",
            "................",
            "..c..........c..",
            ".c..C......C..c.",
            ".c..C......C..c.",
            ".c..C......C..c.",
            "..c..........c..",
        ),
    )
    teleporter = prop(
        (
            "....CCCCCCCC....",
            "..MMmCCWWCCmMM..",
            ".FEEEEEEEEEEEEF.",
            ".dddDDddddDDddd.",
            "................",
        ),
        glow=(
            "................",
            "................",
            ".......W........",
            "...c........c...",
            "......C.........",
            "..........c.....",
            "....C..W........",
            ".........C..c...",
            "..c....C........",
            "......C...C.....",
        ),
    )
    return sheet(
        [prism, keycard, switch_off, switch_on, door, deck, beacon, teleporter],
        (16, 16),
        8,
    )


# Hologram backdrop

HORIZON = 76
EMITTER = (160, 108)


def over(dst, color, alpha):
    """Composite a translucent color over an RGBA pixel."""
    a = alpha / 255
    da = dst[3] / 255
    out = a + da * (1 - a)
    if out == 0:
        return CLEAR
    mixed = tuple(
        round((color[i] * a + dst[i] * da * (1 - a)) / out) for i in range(3)
    )
    return (*mixed, round(out * 255))


def backdrop():
    width, height = 320, 128
    cyan = (64, 232, 240)
    deep = (20, 96, 150)
    img = Image.new("RGBA", (width, height), CLEAR)

    def paint(x, y, color, alpha):
        if 0 <= x < width and 0 <= y < height and alpha > 0:
            img.putpixel((x, y), over(img.getpixel((x, y)), color, min(alpha, 255)))

    ex, ey = EMITTER
    # Ambient glow and the light cone above the emitter.
    for y in range(height):
        for x in range(width):
            glow = 1 - math.hypot((x - ex) / 150, (y - 70) / 66)
            paint(x, y, deep, int(110 * max(glow, 0)))
            if y < ey:
                spread = 14 + (ey - y) * 0.46
                edge = 1 - abs(x - ex + 0.5) / spread
                if edge > 0:
                    paint(x, y, cyan, int(46 * min(edge * 3, 1) * (0.35 + y / 200)))
    # Wall grid, fading towards the sides.
    for y in range(8, HORIZON):
        for x in range(width):
            if x % 20 == 0 or (y - 4) % 18 == 0:
                fade = 1 - abs(x - ex) / 170
                paint(x, y, cyan, int(52 * max(fade, 0)))
    # Perspective floor.
    for y in (HORIZON, 80, 85, 92, 101, 112, 126):
        for x in range(width):
            fade = 1 - abs(x - ex) / 190
            paint(x, y, cyan, int((60 + y - HORIZON) * max(fade, 0) * 1.4))
    for i in range(-9, 10):
        for y in range(HORIZON + 1, height):
            depth = (y - HORIZON) / (height - HORIZON)
            x = round(ex + i * (9 + 34 * depth))
            paint(x, y, cyan, int(30 + 70 * depth - abs(i) * 4))
    # Emitter rings.
    for rx, ry, alpha in ((56, 10, 110), (40, 7, 170), (24, 4, 235)):
        for step in range(720):
            angle = math.tau * step / 720
            x = round(ex + rx * math.cos(angle))
            y = round(ey + ry * math.sin(angle))
            img.putpixel((x, y), (*cyan, alpha))
    for y in range(ey - 2, ey + 3):
        for x in range(ex - 14, ex + 15):
            if ((x - ex) / 14) ** 2 + ((y - ey) / 2.4) ** 2 <= 1:
                img.putpixel((x, y), (210, 255, 255, 235))
    # Data columns of an unreadable script.
    glyphs = random.Random(2317)
    for x0 in (14, 30, 46, 258, 274, 290):
        for y0 in range(14, 66, 8):
            if glyphs.random() < 0.25:
                continue
            bits = glyphs.getrandbits(15)
            bright = 190 if glyphs.random() < 0.15 else 90
            for i in range(15):
                if bits >> i & 1:
                    paint(x0 + i % 3 * 2, y0 + i // 3, cyan, bright)
                    paint(x0 + i % 3 * 2 + 1, y0 + i // 3, cyan, bright)
    # Orbit diagrams.
    for cx, cy, radius in ((82, 34, 20), (238, 34, 20)):
        for r in (radius, radius - 7):
            for step in range(360):
                if (step // 15) % 4 == 3:
                    continue
                angle = math.tau * step / 360
                paint(
                    round(cx + r * math.cos(angle)),
                    round(cy + r * math.sin(angle)),
                    cyan,
                    105,
                )
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                paint(cx + dx, cy + dy, (190, 140, 255), 210)
    # Scanlines.
    for y in range(0, height, 3):
        for x in range(width):
            r, g, b, a = img.getpixel((x, y))
            img.putpixel((x, y), (r, g, b, a * 7 // 10))
    return img


# Sound

RATE = 22050
PEAK = 0.5


def envelope(t, duration, attack, decay):
    """Linear attack, exponential decay and a 10 ms release down to zero."""
    if t < 0 or t >= duration:
        return 0.0
    rise = min(t / attack, 1.0)
    release = min((duration - t) / 0.01, 1.0)
    return rise * release * math.exp(-t / decay)


def render(duration, voice):
    count = int(RATE * duration)
    samples = [voice(i / RATE) for i in range(count)]
    samples[0] = samples[-1] = 0.0
    scale = PEAK / max(abs(s) for s in samples)
    return [round(s * scale * 32767) for s in samples]


def pickup_sound():
    def voice(t):
        out = 0.0
        for start, freq in ((0.0, 660.0), (0.07, 990.0)):
            local = t - start
            level = envelope(local, 0.12, 0.004, 0.06)
            phase = math.tau * freq * local
            out += level * (math.sin(phase) + 0.25 * math.sin(3 * phase))
        return out

    return render(0.2, voice)


def chime_sound():
    notes = ((0.0, 523.25), (0.11, 783.99), (0.22, 1046.5), (0.36, 1318.5))

    def voice(t):
        out = 0.0
        for start, freq in notes:
            local = t - start
            level = envelope(local, 1.1 - start, 0.008, 0.32)
            shimmer = 1 + 0.18 * math.sin(math.tau * 7 * local)
            for ratio, gain in ((1.0, 1.0), (2.76, 0.22), (5.4, 0.06)):
                out += level * shimmer * gain * math.sin(math.tau * freq * ratio * local)
        return out

    return render(1.1, voice)


def door_sound():
    hiss = random.Random(91)
    low = 0.0

    def voice(t):
        nonlocal low
        low += 0.22 * (hiss.uniform(-1, 1) - low)
        air = low * envelope(t, 0.45, 0.02, 0.2) * 1.1
        # A motor rising from 70 to 130 Hz.
        phase = math.tau * (70 * t + 60 * t * t)
        motor = (math.sin(phase) + 0.4 * math.sin(2 * phase)) * 0.45
        motor *= envelope(t, 0.5, 0.05, 0.9)
        local = t - 0.48
        clunk = math.sin(math.tau * 62 * local) + low * 1.4
        clunk *= envelope(local, 0.16, 0.003, 0.045)
        return air + motor + clunk

    return render(0.65, voice)


def write_wav(path, samples):
    with wave.open(str(path), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(RATE)
        out.writeframes(struct.pack(f"<{len(samples)}h", *samples))


def main():
    (OUT / "sfx").mkdir(parents=True, exist_ok=True)
    images = {
        "tileset.png": tileset(),
        "explorer.png": explorer(),
        "props.png": props(),
        "holocube_bg.png": backdrop(),
    }
    for name, img in images.items():
        img.save(OUT / name, format="PNG", optimize=False, compress_level=9)
    sounds = {
        "pickup.wav": pickup_sound(),
        "holocube_chime.wav": chime_sound(),
        "door_open.wav": door_sound(),
    }
    for name, samples in sounds.items():
        write_wav(OUT / "sfx" / name, samples)


if __name__ == "__main__":
    main()
