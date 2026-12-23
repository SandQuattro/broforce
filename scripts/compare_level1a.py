#!/usr/bin/env python3
"""Objective frame-parity harness: original (Unity/MCP) vs our Bevy build.

Captures a fresh original screenshot at the start of Level1a through the
`unity-inspector` MCP bridge, renders our build offscreen at the same camera
position (`BF_CAM`, `BF_SCREENSHOT`), and writes:

  <out>/original.png       normalized reference (same size as ours)
  <out>/ours.png           our frame
  <out>/side_by_side.png   original above ours
  <out>/diff_raw.png       per-pixel RGB difference mask
  <out>/diff_structure.png blurred structural difference mask

It also prints raw and structural mismatch percentages and the worst screen
blocks with their world coordinates.  Random design elements of the original
(scatter clouds, random tile/doodad variants) are re-rolled on every level
load, so a non-zero diff there is expected; the structural view suppresses
texture swaps while keeping missing/extra objects and placement errors visible.

Usage:
    uv run --with pillow python3 scripts/compare_level1a.py
    uv run --with pillow python3 scripts/compare_level1a.py --camera 227,168
    uv run --with pillow python3 scripts/compare_level1a.py --reference ref.png
    uv run --with pillow python3 scripts/compare_level1a.py --ours shot.png --reference ref.png
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path

from PIL import Image, ImageChops, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
CALL_MJS = Path("/Users/sand/.local/share/broforce-mods/call.mjs")
BIN = ROOT / "target" / "release" / "broforce-rs"
DEFAULT_OUT = ROOT / "target" / "compare"
VIEW_HALF_WIDTH = 227.0
WORLD_WIDTH = VIEW_HALF_WIDTH * 2.0


def parse_mcp_json(text: str) -> dict:
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if line.strip().startswith("{"):
            try:
                return json.loads("\n".join(lines[i:]))
            except json.JSONDecodeError:
                continue
    raise RuntimeError(f"no JSON in MCP output:\n{text[-500:]}")


def mcp(tool: str, params: dict) -> dict:
    if not CALL_MJS.exists():
        raise RuntimeError(f"missing MCP CLI wrapper: {CALL_MJS}")
    proc = subprocess.run(
        ["node", str(CALL_MJS), tool, json.dumps(params)],
        capture_output=True,
        text=True,
        timeout=90,
    )
    for out in (proc.stdout, proc.stdout + proc.stderr, proc.stderr):
        try:
            return parse_mcp_json(out)
        except Exception:
            continue
    raise RuntimeError(
        f"MCP call {tool} failed:\nstdout={proc.stdout[-800:]}\nstderr={proc.stderr[-400:]}"
    )


def capture_original_level_start() -> tuple[Path, float, float, str]:
    """Reload Level1a in the modded original, capture screenshot + camera."""
    subprocess.run(
        ["node", str(CALL_MJS), "go_to_level", json.dumps({"campaignIndex": 0, "levelIndex": 0})],
        capture_output=True,
        text=True,
        timeout=60,
    )
    time.sleep(2.5)
    state = mcp("game_state", {})
    heroes = [p.get("heroType") or p.get("broName") for p in state.get("players", [])]
    hero = ", ".join(str(h) for h in heroes) or "unknown"
    cam = mcp(
        "execute_code",
        {
            "code": (
                'var c=UnityEngine.Camera.main; return c.transform.position.x.ToString("R")'
                ' + "," + c.transform.position.y.ToString("R");'
            )
        },
    )
    if not cam.get("success"):
        raise RuntimeError(f"camera query failed: {cam}")
    cx, cy = (float(v) for v in str(cam["result"]).split(","))
    shot = mcp("take_screenshot", {})
    if not shot.get("success") or not shot.get("path"):
        raise RuntimeError(f"screenshot failed: {shot}")
    return Path(shot["path"]), cx, cy, hero


def capture_ours(camera: str, out_png: Path) -> None:
    out_png.parent.mkdir(parents=True, exist_ok=True)
    if out_png.exists():
        out_png.unlink()
    if not BIN.exists():
        raise RuntimeError(f"missing release binary: {BIN} (run `make build`)")
    env = dict(os.environ)
    env["BF_CAM"] = camera
    env["BF_SCREENSHOT"] = str(out_png)
    try:
        subprocess.run(
            [str(BIN)],
            cwd=ROOT,
            env=env,
            capture_output=True,
            text=True,
            timeout=8,
        )
    except subprocess.TimeoutExpired:
        pass
    if not out_png.exists():
        raise RuntimeError(f"our screenshot was not written: {out_png}")


def normalize_reference(ref: Image.Image, target_size: tuple[int, int]) -> Image.Image:
    if ref.size == target_size:
        return ref
    # Original captures are Retina 2x; nearest keeps pixel-art edges intact.
    ratio_x = ref.width / target_size[0]
    ratio_y = ref.height / target_size[1]
    if abs(ratio_x - round(ratio_x)) < 1e-6 and abs(ratio_y - round(ratio_y)) < 1e-6:
        return ref.resize(target_size, Image.NEAREST)
    return ref.resize(target_size, Image.LANCZOS)


def analyze(reference: Image.Image, ours: Image.Image, camera: tuple[float, float], out: Path):
    w, h = ours.size
    ref = normalize_reference(reference.convert("RGB"), (w, h))
    cur = ours.convert("RGB")

    # Raw per-pixel difference, tolerant to minor antialias/shading noise.
    raw_delta = ImageChops.difference(ref, cur)
    raw_mask = raw_delta.convert("L").point(lambda v: 255 if v > 18 else 0)
    raw_pct = 100.0 * raw_mask.histogram()[255] / (w * h)

    # Structural view: blur both frames so random texture variants vanish and
    # missing/extra geometry, backgrounds and objects remain.
    blur_radius = max(3.0, w / 288.0)
    ref_b = ref.filter(ImageFilter.GaussianBlur(blur_radius))
    cur_b = cur.filter(ImageFilter.GaussianBlur(blur_radius))
    struct_delta = ImageChops.difference(ref_b, cur_b).convert("L")
    struct_mask = struct_delta.point(lambda v: 255 if v > 16 else 0)
    struct_pct = 100.0 * struct_mask.histogram()[255] / (w * h)

    side = Image.new("RGB", (w, h * 2 + 8), (255, 0, 0))
    side.paste(ref, (0, 0))
    side.paste(cur, (0, h + 8))

    # Highlight structural mismatches in red over our frame.
    overlay = cur.copy()
    red = Image.new("RGB", (w, h), (255, 0, 0))
    overlay.paste(red, (0, 0), struct_mask)

    out.mkdir(parents=True, exist_ok=True)
    ref.save(out / "original.png")
    cur.save(out / "ours.png")
    side.save(out / "side_by_side.png")
    raw_mask.save(out / "diff_raw.png")
    struct_mask.save(out / "diff_structure.png")
    overlay.save(out / "diff_overlay.png")

    # Rank coarse blocks by structural difference to point at real defects.
    block = max(16, w // 36)
    px_per_unit = w / WORLD_WIDTH
    blocks = []
    for by in range(0, h, block):
        for bx in range(0, w, block):
            crop = struct_delta.crop((bx, by, min(bx + block, w), min(by + block, h)))
            hist = crop.histogram()
            total = sum(hist)
            if total == 0:
                continue
            mean = sum(i * n for i, n in enumerate(hist)) / total
            frac = 100.0 * sum(hist[17:]) / total  # pixels with blurred delta > 16
            if frac > 0:
                blocks.append((frac, mean, bx, by))
    blocks.sort(reverse=True)

    print(f"frame: {w}x{h}  camera=({camera[0]:.2f}, {camera[1]:.2f})")
    print(f"raw mismatch (>18/255):        {raw_pct:6.2f}%")
    print(f"structural mismatch (>16 blur):{struct_pct:6.2f}%")
    print(f"wrote {out}/side_by_side.png, diff_overlay.png, diff_structure.png")
    print("worst structural blocks (screen px -> world):")
    for frac, mean, bx, by in blocks[:12]:
        cx = bx + block / 2.0
        cy = by + block / 2.0
        wx = camera[0] + (cx - w / 2.0) / px_per_unit
        wy = camera[1] + (h / 2.0 - cy) / px_per_unit
        print(
            f"  {frac:5.1f}% of {block}px block  mean={mean:5.1f}"
            f"  screen=({bx},{by})  world=({wx:.0f},{wy:.0f})"
        )
    return raw_pct, struct_pct


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT, help="output directory")
    ap.add_argument("--reference", type=Path, help="use saved original screenshot instead of MCP capture")
    ap.add_argument("--ours", type=Path, help="use saved our screenshot instead of rendering")
    ap.add_argument("--camera", help="camera x,y for our render (default: original live camera)")
    ap.add_argument("--no-capture-original", action="store_true", help="reuse prior reference capture")
    args = ap.parse_args()

    out = args.out
    out.mkdir(parents=True, exist_ok=True)

    hero = "unknown"
    if args.reference:
        ref_path: Path = args.reference
    elif args.no_capture_original and (out / "original_raw.png").exists():
        ref_path = out / "original_raw.png"
    else:
        ref_path, cam_x, cam_y, hero = capture_original_level_start()
        out.mkdir(parents=True, exist_ok=True)
        Image.open(ref_path).save(out / "original_raw.png")
        ref_path = out / "original_raw.png"
        if not args.camera:
            args.camera = f"{cam_x},{cam_y}"
        print(f"original: hero={hero} camera=({cam_x:.2f},{cam_y:.2f}) -> {ref_path}")

    if not args.camera:
        args.camera = f"{VIEW_HALF_WIDTH},168"
    ref_img = Image.open(ref_path)
    cam_x, cam_y = (float(v) for v in args.camera.split(","))

    if args.ours:
        ours_path = args.ours
    else:
        ours_path = out / "ours_raw.png"
        capture_ours(args.camera, ours_path)
    ours_img = Image.open(ours_path)

    analyze(ref_img, ours_img, (cam_x, cam_y), out)


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"compare failed: {exc}", file=sys.stderr)
        sys.exit(1)
