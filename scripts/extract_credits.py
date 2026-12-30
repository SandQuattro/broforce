#!/usr/bin/env python3
"""Extract the post-campaign scrolling credits scene (`BuildPlayer-Polaroid`).

Extracts from `/Applications/Broforce.app`:
- `assets/local/credits/bg.rgba`: grey backdrop (`00_background 2`, tinted by `SpriteSM.color`)
- `assets/local/credits/bros.rgba`: full-bleed bro group photo (`camShake/1/bros`)
- `assets/local/credits/polaroid.rgba`: Polaroid frame photo (`camShake/1/bros/polaroid`)
- `assets/local/credits/credits_text.rgba`: rich-text `credits` TextAsset rendered in `HUDSONNY_BROFORCE`
- `assets/local/credits/press_fire.rgba`: `"Press fire to skip rad music"` prompt in `HUDSONNY_BROFORCE`
- `assets/local/credits/music.wav`: `1 - Strident - Broforce Theme Song`
- `src/assets/credits_data.rs`: exact `polaroid` AnimationClip curves, timing, and layout constants.
"""

from __future__ import annotations

import io
import math
import re
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, str(Path(__file__).resolve().parent))
from extract_boss_cutscenes import Node, f, hermite, tree  # noqa: E402
from extract_bro_defs import save_rgba  # noqa: E402
from extract_level1_prefabs import R  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "local"
REL = "credits"
RS_OUT = ROOT / "src" / "assets" / "credits_data.rs"

# Render Canvas text at 1280x720 pixel density (2/3 of Unity's 1920x1080 CanvasScaler).
CANVAS_W = 1920.0
CANVAS_H = 1080.0
RENDER_SCALE = 2.0 / 3.0

TAG_RE = re.compile(r"(<(?:/?color(?:=[^>]*)?|/?size(?:=\d+)?)>)")


def load_hudson_font_bytes() -> bytes:
    for objects in R.by_file.values():
        for obj in objects.values():
            if obj.type.name == "Font" and obj.peek_name() == "HUDSONNY_BROFORCE":
                data = bytes(obj.read_typetree()["m_FontData"])
                if data:
                    return data
    raise SystemExit("font not found: HUDSONNY_BROFORCE")


def find_polaroid_root() -> Node:
    for obj in R.by_file["buildplayer-polaroid"].values():
        if obj.type.name == "GameObject" and obj.peek_name() == "CutsceneCamera":
            t = tree(obj)
            for ref in t["m_Component"]:
                comp = R.resolve(obj, ref["component"])
                if comp and comp.type.name == "Transform" and tree(comp)["m_Father"]["m_PathID"] == 0:
                    return Node(obj, None, "")
    raise SystemExit("CutsceneCamera root not found in BuildPlayer-Polaroid")


def crop_sprite_sm(node: Node) -> Image.Image:
    _, sm = node.comps["SpriteSM"]
    mr_comp, mr = node.comps["MeshRenderer"]
    mat = R.resolve(mr_comp, mr["m_Materials"][0])
    mt = tree(mat)
    envs = dict(mt["m_SavedProperties"]["m_TexEnvs"])
    tex = R.resolve(mat, envs["_MainTex"]["m_Texture"])
    image = tex.read().image.convert("RGBA")

    col = sm.get("color")
    if col and any(float(col[ch]) < 0.999 for ch in ("r", "g", "b")):
        arr = np.asarray(image, dtype=np.float32)
        arr[..., 0] *= float(col["r"])
        arr[..., 1] *= float(col["g"])
        arr[..., 2] *= float(col["b"])
        image = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGBA")

    w = int(round(sm["pixelDimensions"]["x"]))
    h = int(round(sm["pixelDimensions"]["y"]))
    left = int(round(sm["lowerLeftPixel"]["x"]))
    top = int(round(sm["lowerLeftPixel"]["y"])) - h
    return image.crop((left, top, left + w, top + h))


def parse_hex_color(spec: str) -> tuple[int, int, int, int]:
    spec = spec.strip().lstrip("#")
    if len(spec) == 3:
        r, g, b = (int(c * 2, 16) for c in spec)
        return (r, g, b, 255)
    if len(spec) == 6:
        return (int(spec[0:2], 16), int(spec[2:4], 16), int(spec[4:6], 16), 255)
    if len(spec) == 8:
        return (
            int(spec[0:2], 16),
            int(spec[2:4], 16),
            int(spec[4:6], 16),
            int(spec[6:8], 16),
        )
    return (255, 255, 255, 255)


def normalize_hudson_text(text: str) -> str:
    """`HUDSONNY_BROFORCE` is uppercase ASCII; fold Latin diacritics cleanly if missing."""
    return (
        text.replace("\t", "    ")
        .replace("í", "i")
        .replace("Í", "I")
        .replace("ü", "u")
        .replace("Ü", "U")
    )


def render_credits_text(
    raw_text: str,
    font_bytes: bytes,
    base_size: int,
    base_color: tuple[int, int, int, int],
    box_width_canvas: float,
) -> tuple[Image.Image, float]:
    """Render Unity rich-text `credits` into an RGBA image at `RENDER_SCALE`.

    Returns `(image, total_height_in_canvas_px)`.
    """
    fonts: dict[int, ImageFont.FreeTypeFont] = {}

    def get_font(canvas_size: int) -> ImageFont.FreeTypeFont:
        px = max(6, int(round(canvas_size * RENDER_SCALE)))
        if px not in fonts:
            fonts[px] = ImageFont.truetype(io.BytesIO(font_bytes), px)
        return fonts[px]

    # Parse rich-text into lines of `(text, canvas_size, color)` spans plus the
    # explicit size tags seen on empty lines (e.g. `<size=12></size>`).
    color_stack = [base_color]
    size_stack = [base_size]
    parsed_lines: list[tuple[list[tuple[str, int, tuple[int, int, int, int]]], int]] = []

    for raw_line in raw_text.replace("\r\n", "\n").split("\n"):
        spans: list[tuple[str, int, tuple[int, int, int, int]]] = []
        line_size = size_stack[-1]
        saw_size_tag = False
        for tok in TAG_RE.split(raw_line):
            if not tok:
                continue
            if tok.startswith("<color="):
                color_stack.append(parse_hex_color(tok[7:-1]))
            elif tok == "</color>":
                if len(color_stack) > 1:
                    color_stack.pop()
            elif tok.startswith("<size="):
                sz = int(tok[6:-1])
                size_stack.append(sz)
                if not spans:
                    line_size = sz
                    saw_size_tag = True
            elif tok == "</size>":
                if len(size_stack) > 1:
                    size_stack.pop()
            else:
                clean = normalize_hudson_text(tok)
                if clean:
                    spans.append((clean, size_stack[-1], color_stack[-1]))
        if spans:
            line_size = max(sz for _, sz, _ in spans)
        elif not saw_size_tag:
            line_size = size_stack[-1]
        parsed_lines.append((spans, line_size))

    # Measure line heights in Canvas px (Unity UI Text `HUDSONNY_BROFORCE` lineSpacing=1.0
    # advances by ~1.05 * fontSize so the final line clears the top at t=56.6s right as
    # `Canvas/Panel` begins its fade-out before the t=59.18s Polaroid flash).
    line_advance_factor = 1.05
    y_canvas = 0.0
    max_line_px = 0.0
    placements: list[tuple[float, int, list[tuple[str, int, tuple[int, int, int, int]]]]] = []
    for spans, line_size in parsed_lines:
        placements.append((y_canvas, line_size, spans))
        line_w = sum(get_font(sz).getlength(text) for text, sz, _ in spans)
        max_line_px = max(max_line_px, line_w)
        y_canvas += line_size * line_advance_factor

    total_h_canvas = max(y_canvas, 100.0)
    effective_w_canvas = max(box_width_canvas, (max_line_px + 12.0) / RENDER_SCALE)
    img_w = int(math.ceil(effective_w_canvas * RENDER_SCALE))
    img_h = int(math.ceil(total_h_canvas * RENDER_SCALE)) + 8
    img = Image.new("RGBA", (img_w, img_h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    for y_c, line_size, spans in placements:
        if not spans:
            continue
        # Align mixed-size spans on the same line along the bottom baseline.
        line_ascent = get_font(line_size).getmetrics()[0]
        x_px = 0.0
        y_top_px = y_c * RENDER_SCALE
        for text, sz, col in spans:
            face = get_font(sz)
            span_ascent = face.getmetrics()[0]
            y_px = y_top_px + (line_ascent - span_ascent)
            draw.text(
                (x_px, y_px),
                text,
                font=face,
                fill=col,
                stroke_width=1,
                stroke_fill=(0, 0, 0, 180),
            )
            x_px += face.getlength(text)

    return img, effective_w_canvas, total_h_canvas


def render_press_fire(text: str, font_bytes: bytes, canvas_size: int, box_w: float, box_h: float) -> Image.Image:
    face = ImageFont.truetype(io.BytesIO(font_bytes), max(8, int(round(canvas_size * RENDER_SCALE))))
    img_w = int(math.ceil(box_w * RENDER_SCALE))
    img_h = int(math.ceil(box_h * RENDER_SCALE))
    img = Image.new("RGBA", (img_w, img_h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    clean = normalize_hudson_text(text)
    tw = face.getlength(clean)
    ascent, descent = face.getmetrics()
    th = ascent + descent
    # Unity Text alignment=8 (LowerRight).
    x = max(0.0, img_w - tw - 4.0)
    y = max(0.0, img_h - th - 4.0)
    draw.text(
        (x, y),
        clean,
        font=face,
        fill=(255, 255, 255, 255),
        stroke_width=2,
        stroke_fill=(0, 0, 0, 220),
    )
    return img


def linearise_scalar(curve_keys: list[dict], end: float, tol: float) -> list[tuple[float, float]]:
    times = sorted(
        {round(i / 60.0, 4) for i in range(int(end * 60) + 1)}
        | {round(k["time"], 4) for k in curve_keys if k["time"] <= end}
    )
    samples = [(t, float(hermite(curve_keys, t)[0])) for t in times]

    def reduce(lo: int, hi: int) -> list[int]:
        (t0, v0), (t1, v1) = samples[lo], samples[hi]
        worst, at = 0.0, None
        for i in range(lo + 1, hi):
            t, v = samples[i]
            err = abs(v - (v0 + (v1 - v0) * (t - t0) / (t1 - t0)))
            if err > worst:
                worst, at = err, i
        if at is None or worst <= tol:
            return [lo]
        return reduce(lo, at) + reduce(at, hi)

    keep = reduce(0, len(samples) - 1) + [len(samples) - 1]
    return [samples[i] for i in keep]


def linearise_rot_z(rot_keys: list[dict], end: float, tol: float = 0.0005) -> list[tuple[float, float]]:
    def angle_at(t: float) -> float:
        q = hermite(rot_keys, t)
        return 2.0 * math.atan2(float(q[2]), float(q[3]))

    times = sorted(
        {round(i / 30.0, 4) for i in range(int(end * 30) + 1)}
        | {round(k["time"], 4) for k in rot_keys if k["time"] <= end and abs(k["value"]["z"]) > 1e-5}
    )
    samples = [(t, angle_at(t)) for t in times]

    def reduce(lo: int, hi: int) -> list[int]:
        (t0, v0), (t1, v1) = samples[lo], samples[hi]
        worst, at = 0.0, None
        for i in range(lo + 1, hi):
            t, v = samples[i]
            err = abs(v - (v0 + (v1 - v0) * (t - t0) / (t1 - t0)))
            if err > worst:
                worst, at = err, i
        if at is None or worst <= tol:
            return [lo]
        return reduce(lo, at) + reduce(at, hi)

    keep = reduce(0, len(samples) - 1) + [len(samples) - 1]
    return [samples[i] for i in keep]


def format_pairs(pairs: list[tuple[float, float]], decimals: int = 4) -> str:
    def fmt(v: float) -> str:
        s = f"{v:.{decimals}f}".rstrip("0")
        s = s + "0" if s.endswith(".") else s
        return "0.0" if s in ("-0.0", "-0.") else s

    return ", ".join(f"({f(t)}, {fmt(v)})" for t, v in pairs)


def main() -> None:
    root = find_polaroid_root()
    font_bytes = load_hudson_font_bytes()

    # 1. Extract visual sprites
    bg_node = root.find("00_background 2")
    bros_node = root.find("camShake/1/bros")
    polaroid_node = root.find("camShake/1/bros/polaroid")
    panel_node = root.find("Canvas/Panel")
    text_node = root.find("Canvas/Text")
    press_fire_node = root.find("Canvas/canvasGroup/press fire")
    music_node = root.find("music")

    save_rgba(f"{REL}/bg.rgba", crop_sprite_sm(bg_node))
    save_rgba(f"{REL}/bros.rgba", crop_sprite_sm(bros_node))
    save_rgba(f"{REL}/polaroid.rgba", crop_sprite_sm(polaroid_node))

    # 2. Extract and render `credits` TextAsset + `press fire` prompt
    cts_comp, cts = text_node.comps["CreditTextSetter"]
    credits_asset = R.resolve(cts_comp, cts["text"])
    credits_raw = tree(credits_asset)["m_Script"]

    _, text_comp = text_node.comps["Text"]
    _, text_rt = text_node.comps["RectTransform"]
    tc = text_comp["m_Color"]
    base_color = (
        int(round(tc["r"] * 255)),
        int(round(tc["g"] * 255)),
        int(round(tc["b"] * 255)),
        int(round(tc["a"] * 255)),
    )
    text_box_w = float(text_rt["m_SizeDelta"]["x"])
    text_left_px = float(text_rt["m_AnchoredPosition"]["x"]) - text_box_w * float(text_rt["m_Pivot"]["x"])

    credits_img, text_w_canvas, text_h_canvas = render_credits_text(
        credits_raw,
        font_bytes,
        int(text_comp["m_FontData"]["m_FontSize"]),
        base_color,
        text_box_w,
    )
    save_rgba(f"{REL}/credits_text.rgba", credits_img)

    _, pf_text = press_fire_node.comps["Text"]
    _, pf_rt = press_fire_node.comps["RectTransform"]
    pf_w = float(pf_rt["m_SizeDelta"]["x"])
    pf_h = float(pf_rt["m_SizeDelta"]["y"])
    pf_img = render_press_fire(
        pf_text["m_Text"],
        font_bytes,
        int(pf_text["m_FontData"]["m_FontSize"]),
        pf_w,
        pf_h,
    )
    save_rgba(f"{REL}/press_fire.rgba", pf_img)

    # 3. Extract `1 - Strident - Broforce Theme Song` WAV
    music_comp, music_src = music_node.comps["AudioSource"]
    music_clip = R.resolve(music_comp, music_src["m_audioClip"])
    music_out = OUT / REL / "music.wav"
    music_out.parent.mkdir(parents=True, exist_ok=True)
    music_out.write_bytes(next(iter(music_clip.read().samples.values())))

    # 4. Extract exact `polaroid` AnimationClip curves
    anim_comp, anim = root.comps["Animation"]
    clip = R.resolve(anim_comp, anim["m_Animation"])
    ct = tree(clip)

    def float_curve(path: str, attr: str) -> list[dict]:
        for c in ct.get("m_FloatCurves", []):
            if c.get("path") == path and c.get("attribute") == attr:
                return c["curve"]["m_Curve"]
        raise SystemExit(f"missing float curve {path} / {attr}")

    def vec_curve(field: str, path: str) -> list[dict]:
        for c in ct.get(field, []):
            if c.get("path") == path:
                return c["curve"]["m_Curve"]
        raise SystemExit(f"missing {field} curve {path}")

    active_cam1 = float_curve("camShake/1", "m_IsActive")
    clip_end = max(k["time"] for k in active_cam1)
    flash_start = next(k["time"] for k in float_curve("whiteFlash", "m_IsActive") if k["value"] >= 0.5)
    polaroid_swap = next(k["time"] for k in float_curve("camShake/1/bros/polaroid", "m_IsActive") if k["value"] >= 0.5)
    black_fade_start = next(k["time"] for k in float_curve("blackFade", "m_Enabled") if k["value"] >= 0.5)

    # Linearise curves faithfully from Unity's cubic Hermite splines
    pos_curve = vec_curve("m_PositionCurves", "camShake/1")
    pos_y_keys = [
        {"time": k["time"], "value": k["value"]["y"], "inSlope": k["inSlope"]["y"], "outSlope": k["outSlope"]["y"]}
        for k in pos_curve
    ]
    cam_pos_y = linearise_scalar(pos_y_keys, clip_end, tol=0.0008)

    scale_curve = vec_curve("m_ScaleCurves", "camShake/1")
    scale_x_keys = [
        {"time": k["time"], "value": k["value"]["x"], "inSlope": k["inSlope"]["x"], "outSlope": k["outSlope"]["x"]}
        for k in scale_curve
    ]
    cam_scale = linearise_scalar(scale_x_keys, clip_end, tol=0.0008)

    cam_rot_z = linearise_rot_z(vec_curve("m_RotationCurves", "camShake/1"), clip_end, tol=0.0005)

    # Clamp `Canvas/Text` scroll curve at `t = 62.0` (the single 1-frame dip at 62.017 is offscreen)
    text_y_raw = [k for k in float_curve("Canvas/Text", "m_AnchoredPosition.y") if k["time"] <= 62.001]
    text_anchored_y = linearise_scalar(text_y_raw, 62.0, tol=0.5)

    panel_alpha = linearise_scalar(float_curve("Canvas/Panel", "m_Alpha"), clip_end, tol=0.003)
    white_flash_alpha = linearise_scalar(float_curve("whiteFlash", "color.a"), clip_end, tol=0.005)
    black_fade_alpha = linearise_scalar(float_curve("blackFade", "color.a"), clip_end, tol=0.003)

    _, cc = root.comps["CreditsCutscene"]
    _, lnc = root.comps["LoadNextCutscene"]
    _, bg_sm = bg_node.comps["SpriteSM"]
    _, bros_sm = bros_node.comps["SpriteSM"]
    _, pol_sm = polaroid_node.comps["SpriteSM"]
    _, panel_img = panel_node.comps["Image"]
    pc = panel_img["m_Color"]

    rs_lines = [
        "//! Generated by `scripts/extract_credits.py`. Do not edit by hand.",
        "",
        f"pub const FREEZE_TIME: f32 = {f(cc['FreezeTime'])};",
        f"pub const CLIP_END: f32 = {f(clip_end)};",
        f"pub const FLASH_START: f32 = {f(flash_start)};",
        f"pub const POLAROID_SWAP: f32 = {f(polaroid_swap)};",
        f"pub const BLACK_FADE_START: f32 = {f(black_fade_start)};",
        f"pub const DELAY_BEFORE_SKIPPABLE: f32 = {f(lnc['delayBeforeSkippable'])};",
        f"pub const CONTROLLED_SCROLL_SPEED: f32 = {f(cc['ControlledScrollSpeed'])};",
        f"pub const MUSIC_VOLUME: f32 = {f(music_src['m_Volume'])};",
        "",
        f"pub const BG_SIZE: [f32; 2] = [{f(bg_sm['width'] * bg_node.scale[0])}, {f(bg_sm['height'] * bg_node.scale[1])}];",
        f"pub const BROS_POS: [f32; 2] = [{f(bros_node.pos[0])}, {f(bros_node.pos[1])}];",
        f"pub const BROS_SCALE: f32 = {f(bros_node.scale[0])};",
        f"pub const BROS_SIZE: [f32; 2] = [{f(bros_sm['width'])}, {f(bros_sm['height'])}];",
        f"pub const POLAROID_LOCAL_POS: [f32; 2] = [{f(polaroid_node.pos[0])}, {f(polaroid_node.pos[1])}];",
        f"pub const POLAROID_SIZE: [f32; 2] = [{f(pol_sm['width'])}, {f(pol_sm['height'])}];",
        "",
        f"pub const PANEL_COLOR: [f32; 4] = [{f(pc['r'])}, {f(pc['g'])}, {f(pc['b'])}, {f(pc['a'])}];",
        f"pub const CANVAS_WIDTH: f32 = {f(CANVAS_W)};",
        f"pub const CANVAS_HEIGHT: f32 = {f(CANVAS_H)};",
        f"pub const TEXT_LEFT_PX: f32 = {f(text_left_px)};",
        f"pub const TEXT_WIDTH_PX: f32 = {f(text_w_canvas)};",
        f"pub const TEXT_HEIGHT_PX: f32 = {f(text_h_canvas)};",
        f"pub const PRESS_FIRE_ANCHOR_OFFSET_PX: [f32; 2] = [{f(pf_rt['m_AnchoredPosition']['x'])}, {f(pf_rt['m_AnchoredPosition']['y'])}];",
        f"pub const PRESS_FIRE_SIZE_PX: [f32; 2] = [{f(pf_w)}, {f(pf_h)}];",
        "",
        f"pub const CAM_POS_Y: &[(f32, f32)] = &[{format_pairs(cam_pos_y)}];",
        f"pub const CAM_SCALE: &[(f32, f32)] = &[{format_pairs(cam_scale)}];",
        f"pub const CAM_ROT_Z: &[(f32, f32)] = &[{format_pairs(cam_rot_z)}];",
        f"pub const TEXT_ANCHORED_Y: &[(f32, f32)] = &[{format_pairs(text_anchored_y, decimals=2)}];",
        f"pub const PANEL_ALPHA: &[(f32, f32)] = &[{format_pairs(panel_alpha)}];",
        f"pub const WHITE_FLASH_ALPHA: &[(f32, f32)] = &[{format_pairs(white_flash_alpha)}];",
        f"pub const BLACK_FADE_ALPHA: &[(f32, f32)] = &[{format_pairs(black_fade_alpha)}];",
        "",
    ]
    RS_OUT.write_text("\n".join(rs_lines))
    subprocess.run(["rustfmt", "--edition", "2024", str(RS_OUT)], check=True)
    print(
        f"Extracted credits assets to {OUT / REL} and wrote {RS_OUT}\n"
        f"  credits_text: {credits_img.width}x{credits_img.height} px (canvas height={text_h_canvas:.1f} px)\n"
        f"  press_fire: {pf_img.width}x{pf_img.height} px\n"
        f"  music.wav: {music_out.stat().st_size / 1e6:.1f} MB\n"
        f"  curves: pos_y={len(cam_pos_y)}, scale={len(cam_scale)}, rot_z={len(cam_rot_z)}, text_y={len(text_anchored_y)}"
    )


if __name__ == "__main__":
    main()
