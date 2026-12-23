#!/usr/bin/env python3
"""
Byte-for-byte verification of the extracted Level1a world against the original
`WM_Intro(mouse)` TextAsset in the locally installed Broforce.app.

Checks:
  1. `assets/local/levels/level1a.full` RAWFG/RAWBG cells match the original
     serialized TerrainType grid byte-for-byte (and all non-zero cells lie
     inside the playable 76x38 window).
  2. Every DOODAD row matches the original DoodadList entry-for-entry in order.
  3. Every prefab BRGA file referenced by the generated Rust tables exists and
     has a valid header with non-zero dimensions.
  4. Reports how many level doodads are static-rendered vs gameplay-only.

Usage:
    uv run --with UnityPy python3 scripts/verify_level1a.py
"""

from __future__ import annotations

import re
import struct
import sys
from pathlib import Path

import UnityPy

ROOT = Path(__file__).resolve().parent.parent
LOCAL = ROOT / "assets" / "local"
LEVEL_FILE = LOCAL / "levels" / "level1a.full"
TEXTURES = Path(
    "/Applications/Broforce.app/Contents/Resources/Data/StreamingAssets/levels.assetbundle"
)

PLAY_W, PLAY_H = 76, 38

# DoodadType values whose prefab visuals are spawned by src/parallax.rs,
# src/terrain.rs and src/doodads.rs.
HANDLED_TYPES = {
    1, 3, 4, 5, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 26, 28, 40, 41, 46,
}
DOODAD_NAMES = {1: "Cage", 3: "CheckPoint", 4: "PureEvil", 5: "Mook"}


def load_original_level():
    env = UnityPy.load(str(TEXTURES))
    raw = None
    for obj in env.objects:
        if obj.type.name != "TextAsset":
            continue
        data = obj.read()
        if getattr(data, "m_Name", None) == "WM_Intro(mouse)":
            raw = data.m_Script.encode("utf-8", "surrogateescape")
            break
    if raw is None:
        raise SystemExit("WM_Intro(mouse) TextAsset not found")

    matches = list(re.finditer(rb"Level[0-9A-Za-z_ -]{1,24}", raw))
    hit = next(m for m in matches if m.group() == b"Level1a")
    pos = hit.start()
    nxt = matches[matches.index(hit) + 1].start()

    width = height = 0
    for delta in range(len("Level1a"), 64):
        cw, ch = struct.unpack_from("<II", raw, pos + delta)
        if 30 <= cw <= 350 and 20 <= ch <= 160:
            width, height = cw, ch
            grid_off = pos + delta + 8
            break
    assert width and pos + 43 + width * height * 2 <= nxt

    fg = [[0] * width for _ in range(height)]
    bg = [[0] * width for _ in range(height)]
    off = grid_off
    for x in range(width):
        for y in range(height):
            fg[y][x], bg[y][x] = raw[off], raw[off + 1]
            off += 2

    trig = struct.unpack_from("<i", raw, off)[0]
    off += 4
    assert trig == 0, "unexpected TriggerInfo in Level1a"
    count = struct.unpack_from("<i", raw, off)[0]
    off += 4
    rows = []
    for _ in range(count):
        x, y, var = struct.unpack_from("<iii", raw, off)
        off += 12
        off += 1  # onlyInHardMode
        if raw[off] == 0:
            off += 1
        else:
            n = raw[off]
            off += 1 + n
        dtype = raw[off]
        off += 1
        has_trigger = raw[off]
        off += 1
        assert has_trigger == 0, "unexpected doodad trigger in Level1a"
        rows.append((x, y, dtype, var))
    return width, height, fg, bg, rows


def load_extracted_level():
    lines = LEVEL_FILE.read_text().splitlines()
    w, h = map(int, lines[0].split())
    off = 1
    if lines[off].startswith("SPAWN "):
        off += 1
    off += 2 * h  # ASCII fg, bg
    assert lines[off] == "RAWFG"
    off += 1
    fg_rows = lines[off : off + h]
    off += h
    assert lines[off] == "RAWBG"
    off += 1
    bg_rows = lines[off : off + h]
    off += h
    fg = [[int(r[x * 2 : x * 2 + 2], 16) for x in range(w)] for r in reversed(fg_rows)]
    bg = [[int(r[x * 2 : x * 2 + 2], 16) for x in range(w)] for r in reversed(bg_rows)]
    doodads = []
    for line in lines[off:]:
        if not line.startswith("DOODAD "):
            continue
        _, x, y, dtype, var = line.split()
        doodads.append((int(x), int(y), int(dtype), int(var)))
    return w, h, fg, bg, doodads


def check_raw_grids():
    ow, oh, ofg, obg, odoodads = load_original_level()
    w, h, fg, bg, doodads = load_extracted_level()
    assert (w, h) == (PLAY_W, PLAY_H), f"playable size {w}x{h} != {PLAY_W}x{PLAY_H}"
    assert ow >= w and oh >= h
    outside = 0
    for x in range(ow):
        for y in range(oh):
            if x >= w or y >= h:
                if ofg[y][x] or obg[y][x]:
                    outside += 1
                continue
            assert fg[y][x] == ofg[y][x], f"RAWFG mismatch at ({x},{y})"
            assert bg[y][x] == obg[y][x], f"RAWBG mismatch at ({x},{y})"
    assert outside == 0, f"{outside} non-zero cells outside playable grid"
    assert doodads == odoodads, "DOODAD list mismatch"
    fg_nonzero = sum(1 for row in fg for v in row if v)
    bg_nonzero = sum(1 for row in bg for v in row if v)
    print(
        f"raw grid: OK  original serialized {ow}x{oh}, playable {w}x{h}; "
        f"{fg_nonzero} fg cells, {bg_nonzero} bg cells match byte-for-byte"
    )
    print(f"doodads: OK  {len(doodads)} rows match entry-for-entry in order")

    handled = [d for d in doodads if d[2] in HANDLED_TYPES]
    unhandled = [d for d in doodads if d[2] not in HANDLED_TYPES]
    assert not unhandled, f"unhandled doodad types: {sorted({d[2] for d in unhandled})}"
    by_type = {}
    for d in doodads:
        by_type[d[2]] = by_type.get(d[2], 0) + 1
    print(f"doodads: OK  all {len(handled)} entries handled; gameplay types: "
          + ", ".join(f"{DOODAD_NAMES[t]} x{by_type[t]}" for t in sorted(DOODAD_NAMES)))


def check_prefab_files():
    files = set()
    for rs in (ROOT / "src" / "assets").glob("*.rs"):
        files.update(re.findall(r'file: "([^"]+)"', rs.read_text()))
    missing = []
    bad = []
    for rel in sorted(files):
        p = LOCAL / rel
        if not p.exists():
            missing.append(rel)
            continue
        data = p.read_bytes()
        if len(data) < 12 or data[:4] != b"BRGA":
            bad.append(rel)
            continue
        w, h = struct.unpack("<II", data[4:12])
        if w == 0 or h == 0 or len(data) != 12 + w * h * 4:
            bad.append(rel)
    for rel in (
        "enemies/satan_body.rgba",
        "enemies/mook_body.rgba",
        "enemies/mook_gun.rgba",
        "env/l1/cage_saveme_sheet.rgba",
    ):
        p = LOCAL / rel
        data = p.read_bytes() if p.exists() else b""
        if len(data) < 12 or data[:4] != b"BRGA":
            missing.append(rel)
        else:
            w, h = struct.unpack("<II", data[4:12])
            if w == 0 or h == 0 or len(data) != 12 + w * h * 4:
                bad.append(rel)
    if missing or bad:
        raise SystemExit(f"prefab files invalid: missing={missing} bad={bad}")
    print(f"prefabs: OK  {len(files)} prefab BRGA sprites and 4 gameplay sheets exist and are valid")


def main():
    check_raw_grids()
    check_prefab_files()
    print("Level1a world verification passed.")


if __name__ == "__main__":
    main()
