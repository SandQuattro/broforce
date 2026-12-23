#!/usr/bin/env python3
"""Objective frame-parity harness: original (Unity/MCP) vs our Bevy build.

Captures several fresh original screenshots at the start of Level1a through the
`unity-inspector` MCP bridge, keeps only pixels stable across those runs
(removing random scatter clouds, tile/doodad variants and the random hero),
renders our build offscreen at the same camera position (`BF_CAM`,
`BF_SCREENSHOT`), and writes:

  <out>/original.png       normalized reference (same size as ours)
  <out>/ours.png           our frame
  <out>/side_by_side.png   original above ours
  <out>/diff_raw.png       per-pixel RGB difference mask
  <out>/diff_structure.png blurred structural difference mask
  <out>/stable_mask.png    pixels identical across all original runs

It also prints raw and structural mismatch percentages (over stable pixels
only) and the worst screen blocks with their world coordinates.  Default
`--captures 3` removes re-rolled clouds/tiles/doodads via stability masking;
unless all original runs picked Rambro, hero-dependent regions (portrait,
grenade pips, player sprite, P1 bubble) are masked too (`--hero-mask
auto|on|off`).  Use `--hero-mask off` when comparing the same hero.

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
    # Hide the Unity Mod Manager overlay if it is open (it would cover the frame).
    mcp(
        "execute_code",
        {
            "code": (
                'foreach(var g in Resources.FindObjectsOfTypeAll<GameObject>()){'
                ' if(g!=null && (g.name=="UMM blocking UI" || g.name.Contains("UnityModManager+UI")))'
                ' g.SetActive(false); } return "ok";'
            )
        },
    )
    time.sleep(0.3)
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
    # Wait 2.5 s of game time so the truck intro / bro release is finished,
    # matching the settled original capture (2.5 s after go_to_level).
    env["BF_SHOT_DELAY"] = "2.5"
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


def stable_mask(refs: list[Image.Image], tolerance: int) -> Image.Image:
    """Pixels that are identical across several original runs.

    The original re-rolls scatter clouds, tile/doodad variants and the random
    hero on every level load. Comparing against 3+ captures lets us keep only
    deterministic content (terrain silhouette, bridge, truck, HUD, props) and
    drop the random noise that otherwise dominates the diff.
    """
    first = refs[0]
    mask = Image.new("L", first.size, 255)
    for other in refs[1:]:
        delta = ImageChops.difference(first, other)
        r, g, b = delta.split()
        maxd = ImageChops.lighter(ImageChops.lighter(r, g), b)
        same = maxd.point(lambda v: 255 if v <= tolerance else 0)
        mask = ImageChops.darker(mask, same)
    return mask


# Screen regions that depend on the randomly chosen hero / its P1 bubble in
# the original: portrait, grenade pips, hero sprite and indicator bubble.
# In normalized 1728x990 coordinates.
HERO_VARIABLE_RECTS = [
    (0, 720, 155, 990),     # HUD portrait
    (100, 875, 355, 960),   # HUD grenade pips (count depends on the bro)
    (440, 270, 670, 540),   # player sprite + P1 bubble
]


def apply_hero_mask(mask: Image.Image) -> Image.Image:
    from PIL import ImageDraw
    scaled = mask.copy()
    draw = ImageDraw.Draw(scaled)
    sx = mask.size[0] / 1728.0
    sy = mask.size[1] / 990.0
    for x0, y0, x1, y1 in HERO_VARIABLE_RECTS:
        draw.rectangle(
            (int(x0 * sx), int(y0 * sy), int(x1 * sx), int(y1 * sy)),
            fill=0,
        )
    return scaled


def analyze(
    refs: list[Image.Image],
    ours: Image.Image,
    camera: tuple[float, float],
    out: Path,
    stability_tolerance: int = 24,
    hero_variable: bool = True,
):
    w, h = ours.size
    nrefs = [normalize_reference(r.convert("RGB"), (w, h)) for r in refs]
    ref = nrefs[0]
    cur = ours.convert("RGB")

    if len(nrefs) > 1:
        stable = stable_mask(nrefs, stability_tolerance)
    else:
        stable = Image.new("L", (w, h), 255)
    if hero_variable:
        stable = apply_hero_mask(stable)
    stable_px = stable.histogram()[255]
    stable_pct = 100.0 * stable_px / (w * h)

    # Raw per-pixel difference, only on pixels stable across original runs.
    raw_delta = ImageChops.difference(ref, cur)
    raw_diff = raw_delta.convert("L").point(lambda v: 255 if v > 18 else 0)
    raw_mask = ImageChops.darker(raw_diff, stable)
    raw_pct = 100.0 * raw_mask.histogram()[255] / max(stable_px, 1)

    # Structural view: blur both frames so random texture swaps vanish and
    # missing/extra geometry, backgrounds and objects remain.
    blur_radius = max(3.0, w / 288.0)
    ref_b = ref.filter(ImageFilter.GaussianBlur(blur_radius))
    cur_b = cur.filter(ImageFilter.GaussianBlur(blur_radius))
    struct_delta = ImageChops.difference(ref_b, cur_b).convert("L")
    struct_diff = struct_delta.point(lambda v: 255 if v > 16 else 0)
    struct_mask = ImageChops.darker(struct_diff, stable)
    struct_pct = 100.0 * struct_mask.histogram()[255] / max(stable_px, 1)

    side = Image.new("RGB", (w, h * 2 + 8), (255, 0, 0))
    side.paste(ref, (0, 0))
    side.paste(cur, (0, h + 8))

    # Highlight structural mismatches in red over our frame; unstable original
    # pixels are dimmed in the overlay so they are easy to tell apart.
    overlay = cur.copy()
    red = Image.new("RGB", (w, h), (255, 0, 0))
    overlay.paste(red, (0, 0), struct_mask)

    out.mkdir(parents=True, exist_ok=True)
    ref.save(out / "original.png")
    cur.save(out / "ours.png")
    side.save(out / "side_by_side.png")
    raw_mask.save(out / "diff_raw.png")
    struct_mask.save(out / "diff_structure.png")
    stable.save(out / "stable_mask.png")
    overlay.save(out / "diff_overlay.png")

    # Rank coarse blocks by structural difference among stable pixels only.
    block = max(16, w // 36)
    px_per_unit = w / WORLD_WIDTH
    blocks = []
    for by in range(0, h, block):
        for bx in range(0, w, block):
            x1 = min(bx + block, w)
            y1 = min(by + block, h)
            st = stable.crop((bx, by, x1, y1)).histogram()[255]
            if st < (x1 - bx) * (y1 - by) * 0.35:
                continue
            diff = struct_mask.crop((bx, by, x1, y1)).histogram()[255]
            frac = 100.0 * diff / max(st, 1)
            if frac > 0:
                blocks.append((frac, st, bx, by))
    blocks.sort(reverse=True)

    print(f"frame: {w}x{h}  camera=({camera[0]:.2f}, {camera[1]:.2f})")
    print(f"stable pixels across runs:     {stable_pct:6.2f}% (noise removed: {100.0 - stable_pct:.2f}%)")
    print(f"raw mismatch (>18/255):        {raw_pct:6.2f}% of stable pixels")
    print(f"structural mismatch (>16 blur):{struct_pct:6.2f}% of stable pixels")
    print(f"wrote {out}/side_by_side.png, diff_overlay.png, diff_structure.png, stable_mask.png")
    print("worst structural blocks (screen px -> world):")
    for frac, st, bx, by in blocks[:12]:
        cx = bx + block / 2.0
        cy = by + block / 2.0
        wx = camera[0] + (cx - w / 2.0) / px_per_unit
        wy = camera[1] + (h / 2.0 - cy) / px_per_unit
        print(
            f"  {frac:5.1f}% of stable block  stable={st:4d}px"
            f"  screen=({bx},{by})  world=({wx:.0f},{wy:.0f})"
        )
    return raw_pct, struct_pct


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT, help="output directory")
    ap.add_argument("--reference", type=Path, help="use saved original screenshot (disables stability mask unless --reference-run repeated)")
    ap.add_argument("--reference-run", type=Path, action="append", default=[], help="extra original run for the stability mask")
    ap.add_argument("--ours", type=Path, help="use saved our screenshot instead of rendering")
    ap.add_argument("--camera", help="camera x,y for our render (default: original live camera)")
    ap.add_argument("--captures", type=int, default=3, help="number of original runs for the stability mask (default 3)")
    ap.add_argument("--stability-tolerance", type=int, default=24, help="max channel delta for a pixel to count stable")
    ap.add_argument(
        "--hero-mask",
        choices=("auto", "on", "off"),
        default="auto",
        help="mask hero-dependent HUD/player regions (auto: on unless all original runs are Rambro)",
    )
    ap.add_argument("--no-capture-original", action="store_true", help="reuse prior original captures in --out")
    args = ap.parse_args()

    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    ref_paths: list[Path] = []
    heroes: list[str] = []
    if args.reference:
        ref_paths.append(args.reference)
        ref_paths.extend(args.reference_run)
    elif args.no_capture_original and (out / "original_run0.png").exists():
        for i in range(args.captures):
            p = out / f"original_run{i}.png"
            if p.exists():
                ref_paths.append(p)
    else:
        for i in range(max(1, args.captures)):
            shot, cam_x, cam_y, hero = capture_original_level_start()
            dst = out / f"original_run{i}.png"
            Image.open(shot).save(dst)
            ref_paths.append(dst)
            heroes.append(hero)
            if i == 0:
                if not args.camera:
                    args.camera = f"{cam_x},{cam_y}"
                print(f"original run 0: hero={hero} camera=({cam_x:.2f},{cam_y:.2f}) -> {dst}")
            else:
                print(f"original run {i}: hero={hero} camera=({cam_x:.2f},{cam_y:.2f}) -> {dst}")

    if not ref_paths:
        raise RuntimeError("no original reference captures")
    if not args.camera:
        args.camera = f"{VIEW_HALF_WIDTH},168"
    refs = [Image.open(p) for p in ref_paths]
    cam_x, cam_y = (float(v) for v in args.camera.split(","))

    if args.ours:
        ours_path = args.ours
    else:
        ours_path = out / "ours_raw.png"
        capture_ours(args.camera, ours_path)
    ours_img = Image.open(ours_path)

    hero_variable = args.hero_mask == "on" or (
        args.hero_mask == "auto"
        and (not heroes or any(h != "Rambro" for h in heroes))
    )
    if hero_variable:
        print("hero mask: on (original random bro != Rambro; portrait/pips/player/bubble excluded)")
    else:
        print("hero mask: off")
    analyze(refs, ours_img, (cam_x, cam_y), out, args.stability_tolerance, hero_variable)


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"compare failed: {exc}", file=sys.stderr)
        sys.exit(1)
