#!/usr/bin/env python3
"""
REA-driven extraction of Broforce Mission 1 (`Level1a`) rendering data from the
user's locally installed Broforce.app.

The original level file only stores numeric TerrainType/DoodadType ids.  The
actual sprites come from Unity prefabs held in `themeholders.assetbundle` and
its dependency bundles.  This script reads the prefab component trees
(SpriteSM / MeshRenderer / SkinnedMeshRenderer), composes each prefab into a
pixel-exact RGBA sprite, stores it in gitignored `assets/local/`, and writes
`src/assets/level1_prefabs.rs` metadata for the Rust loader.

Usage:
    uv run --with UnityPy --with Pillow python3 scripts/extract_level1_prefabs.py
"""

from __future__ import annotations

import io
import math
import struct
from collections import defaultdict
from pathlib import Path

import UnityPy
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "local"
STREAMING = Path("/Applications/Broforce.app/Contents/Resources/Data/StreamingAssets")
THEMEHOLDER_JUNGLE = -2817327561457268070


class Resolver:
    def __init__(self) -> None:
        self.env = UnityPy.load(str(STREAMING))
        self.by_file: dict[str, dict[int, object]] = defaultdict(dict)
        for obj in self.env.objects:
            self.by_file[obj.assets_file.name.lower()][obj.path_id] = obj

    def resolve(self, owner, pptr):
        if pptr is None:
            return None
        if isinstance(pptr, dict):
            fid = pptr["m_FileID"]
            pid = pptr["m_PathID"]
        else:
            fid = pptr.m_FileID
            pid = pptr.m_PathID
        if pid == 0:
            return None
        if fid == 0:
            name = owner.assets_file.name.lower()
        else:
            name = owner.assets_file.externals[fid - 1].path.split("/")[-1].lower()
        return self.by_file.get(name, {}).get(pid)


R = Resolver()


def go_components(go):
    d = go.read()
    out = []
    for c in d.m_Component:
        comp = c.component if hasattr(c, "component") else c
        o = R.resolve(go, comp)
        if o is not None:
            out.append(o)
    return out


def prefab_parallax(root_obj):
    """Return the root GameObject's ParallaxFollow (x, y) factors, or (0, 0)."""
    root = root_obj
    if root.type.name != "GameObject":
        rt = root.read_typetree()
        root = R.resolve(root, rt.get("m_GameObject"))
    if root is None:
        return 0.0, 0.0
    for o in go_components(root):
        if o.type.name != "MonoBehaviour":
            continue
        try:
            ct = o.read_typetree()
        except Exception:
            continue
        script = R.resolve(o, ct.get("m_Script"))
        if script is None:
            continue
        try:
            if script.read().m_Name != "ParallaxFollow":
                continue
        except Exception:
            continue
        return float(ct.get("parallaxXM", 1.0)), float(ct.get("parallaxYM", 1.0))
    return 0.0, 0.0


def material_texture(owner, mat_ptr):
    mo = R.resolve(owner, mat_ptr)
    if not mo:
        return None
    mt = mo.read_typetree()
    for name, env in mt.get("m_SavedProperties", {}).get("m_TexEnvs", []):
        if name == "_MainTex":
            to = R.resolve(mo, env.get("m_Texture"))
            if to and to.type.name == "Texture2D":
                td = to.read()
                try:
                    return td.image.convert("RGBA"), td.m_Name
                except Exception:
                    return None
    return None


def parse_mesh(mesh_obj):
    tt = mesh_obj.read_typetree()
    m = mesh_obj.read()
    vd = m.m_VertexData
    raw = bytes(vd.m_DataSize)
    n = vd.m_VertexCount
    ch = [(c.stream, c.offset, c.format, c.dimension) for c in vd.m_Channels]
    ss: dict[int, int] = {}
    for st, off, fmt, dim in ch:
        if dim:
            ss[st] = max(ss.get(st, 0), off + 4 * dim)
    sbase = {}
    cur = 0
    for st in sorted(ss):
        sbase[st] = cur
        cur += ss[st] * n
    pos_ch = ch[0]
    uv_ch = next(c for c in ch if c[3] == 2)
    verts, uvs = [], []
    for i in range(n):
        base = sbase[pos_ch[0]] + i * ss[pos_ch[0]] + pos_ch[1]
        x, y, z = struct.unpack_from("<3f", raw, base)
        vb = sbase[uv_ch[0]] + i * ss[uv_ch[0]] + uv_ch[1]
        u, v = struct.unpack_from("<2f", raw, vb)
        verts.append((x, y, z))
        uvs.append((u, v))
    return tt, verts, uvs


def orient_crop(crop, verts, uvs, ax, ay, minx, maxx, miny, maxy, rx0, ry0, W, H):
    """Rotate/flip a texture crop to match how the mesh UVs map onto world axes.

    BlockPiece meshes may store a horizontal texture region and map its U axis to
    world Y (transposed 90 degrees). Keeping the raw crop then stretches the art
    non-uniformly in the renderer.
    """
    if not verts or not uvs or maxx <= minx or maxy <= miny:
        return crop
    cw, ch = crop.size
    if cw == 0 or ch == 0:
        return crop
    pts = []
    for vert, (u, v) in zip(verts, uvs):
        wx, wy = ax + vert[0], ay + vert[1]
        X = (wx - minx) / (maxx - minx)
        Yd = (maxy - wy) / (maxy - miny)
        su = u * W - rx0
        sv = (1.0 - v) * H - ry0
        pts.append((X, Yd, su, sv))

    def affine(vals):
        # pick three non-collinear points in normalized world space
        for i in range(len(pts)):
            for j in range(len(pts)):
                for k in range(len(pts)):
                    if i == j or i == k or j == k:
                        continue
                    x0, y0 = pts[i][0], pts[i][1]
                    x1, y1 = pts[j][0], pts[j][1]
                    x2, y2 = pts[k][0], pts[k][1]
                    det = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0)
                    if abs(det) > 1e-6:
                        s0 = vals[i]
                        s1 = vals[j]
                        s2 = vals[k]
                        a = ((s1 - s0) * (y2 - y0) - (s2 - s0) * (y1 - y0)) / det
                        b = ((x1 - x0) * (s2 - s0) - (x2 - x0) * (s1 - s0)) / det
                        c = s0 - a * x0 - b * y0
                        return a, b, c
        return None

    su_vals = [p[2] for p in pts]
    sv_vals = [p[3] for p in pts]
    au = affine(su_vals)
    av = affine(sv_vals)
    if au is None or av is None:
        return crop
    au_a, au_b, au_c = au
    av_a, av_b, av_c = av
    u_along_x = abs(au_a) >= abs(au_b)
    out_w = cw if u_along_x else ch
    out_h = ch if u_along_x else cw
    out = crop.copy()
    from PIL import Image as _Image

    out = _Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
    for jy in range(out_h):
        Yd = (jy + 0.5) / out_h
        for jx in range(out_w):
            X = (jx + 0.5) / out_w
            su = au_a * X + au_b * Yd + au_c
            sv = av_a * X + av_b * Yd + av_c
            sx = max(0, min(cw - 1, int(su)))
            sy = max(0, min(ch - 1, int(sv)))
            out.putpixel((jx, jy), crop.getpixel((sx, sy)))
    return out


def has_script(comps, names: set[str]) -> bool:
    for c in comps:
        if c.type.name != "MonoBehaviour":
            continue
        try:
            ct = c.read_typetree()
            sc = R.resolve(c, ct.get("m_Script"))
            if sc is not None and sc.read().m_Name in names:
                return True
        except Exception:
            continue
    return False


def collect_prefab(root_obj, skip_names=(), paint=None, lower_left_y=None):
    """`paint`: a picture and its name in place of the texture of the prefab.
    `lower_left_y`: another cell of the texture (`SpriteSM.SetLowerLeftPixel`)."""
    if root_obj.type.name != "GameObject":
        rt = root_obj.read_typetree()
        go = R.resolve(root_obj, rt.get("m_GameObject")) if "m_GameObject" in rt else None
        if go is None:
            return []
        root_obj = go
    pieces = []

    def walk(go, px, py, sx, sy, is_root):
        d = go.read()
        if not getattr(d, "m_IsActive", True):
            return
        if getattr(d, "m_Name", "") in skip_names:
            return
        comps = go_components(go)
        # `DoodadPiece.Awake()` unconditionally calls `gameObject.SetActive(false)`
        # — these children are destruction gibs that only activate on `Doodad.Death()`.
        if not is_root and has_script(comps, {"DoodadPiece"}):
            return
        tr = next((c for c in comps if c.type.name == "Transform"), None)
        if tr is None:
            return
        tt = tr.read_typetree()
        lp = tt.get("m_LocalPosition", {})
        ls = tt.get("m_LocalScale", {})
        lr = tt.get("m_LocalRotation", {})
        ox, oy = lp.get("x", 0.0), lp.get("y", 0.0)
        lsx, lsy = ls.get("x", 1.0), ls.get("y", 1.0)
        rz, rw = lr.get("z", 0.0), lr.get("w", 1.0)
        if is_root:
            ox = oy = 0.0
            lsx = lsy = 1.0
            rz, rw = 0.0, 1.0
        ax, ay = px + ox * sx, py + oy * sy
        csx, csy = sx * lsx, sy * lsy
        rot_q = round(math.degrees(2.0 * math.atan2(rz, rw)) / 90.0) % 4
        mf = next((c for c in comps if c.type.name == "MeshFilter"), None)
        mr = next((c for c in comps if c.type.name == "MeshRenderer"), None)
        smr = next((c for c in comps if c.type.name == "SkinnedMeshRenderer"), None)
        rend = mr or smr
        mesh_obj = None
        if mf:
            mesh_obj = R.resolve(mf, mf.read_typetree().get("m_Mesh"))
        if smr:
            mesh_obj = R.resolve(smr, smr.read_typetree().get("m_Mesh"))
        if rend and mesh_obj:
            rtt = rend.read_typetree()
            if rtt.get("m_Enabled", True):
                mats = rtt.get("m_Materials", [])
                tex = paint or (material_texture(rend, mats[0]) if mats else None)
                if tex:
                    tt_m, verts, uvs = parse_mesh(mesh_obj)
                    im, tname = tex
                    W, H = im.size
                    xs = [v[0] * csx for v in verts]
                    ys = [v[1] * csy for v in verts]
                    if xs and ys:
                        us = [u for u, v in uvs]
                        vs = [v for u, v in uvs]
                        # Unity meshes can overshoot 0..1 slightly when the
                        # world bounds carry fractional padding (e.g. 1.003);
                        # clamp instead of falling back to the whole atlas.
                        if (
                            min(us) >= -0.05
                            and min(vs) >= -0.05
                            and max(us) <= 1.05
                            and max(vs) <= 1.05
                        ):
                            rx0 = max(0, min(W, round(min(us) * W)))
                            rx1 = max(0, min(W, round(max(us) * W)))
                            ry0 = max(0, min(H, round((1 - max(vs)) * H)))
                            ry1 = max(0, min(H, round((1 - min(vs)) * H)))
                            if rx1 <= rx0 or ry1 <= ry0:
                                rx0, ry0, rx1, ry1 = 0, 0, W, H
                        else:
                            rx0, ry0, rx1, ry1 = 0, 0, W, H
                        crop = im.crop((rx0, ry0, rx1, ry1))
                        scaled_verts = [(v[0] * csx, v[1] * csy, v[2]) for v in verts]
                        p_minx, p_maxx = ax + min(xs), ax + max(xs)
                        p_miny, p_maxy = ay + min(ys), ay + max(ys)
                        oriented = orient_crop(
                            crop, scaled_verts, uvs, ax, ay,
                            p_minx, p_maxx, p_miny, p_maxy, rx0, ry0, W, H,
                        )
                        pieces.append(
                            dict(
                                name=d.m_Name,
                                tex=tname,
                                crop=oriented,
                                tex_rect=(rx0, ry0, rx1, ry1),
                                minx=p_minx,
                                maxx=p_maxx,
                                miny=p_miny,
                                maxy=p_maxy,
                            )
                        )
        # SpriteSM-style component (no mesh UV): use lowerLeftPixel/pixelDimensions
        if mesh_obj is None:
            for c in comps:
                if c.type.name != "MonoBehaviour":
                    continue
                try:
                    ct = c.read_typetree()
                except Exception:
                    continue
                if "lowerLeftPixel" not in ct:
                    continue
                mr2 = R.resolve(c, ct.get("meshRender")) or mr
                if mr2 is None:
                    continue
                rtt = mr2.read_typetree()
                if not rtt.get("m_Enabled", True):
                    continue
                mats = rtt.get("m_Materials", [])
                if not mats:
                    continue
                tex = paint or material_texture(mr2, mats[0])
                if not tex:
                    continue
                im, tname = tex
                llp = ct["lowerLeftPixel"]
                pd = ct.get("pixelDimensions") or {"x": ct.get("width", 0.0), "y": ct.get("height", 0.0)}
                x0 = int(round(llp["x"]))
                y_top = int(round(llp["y"] if lower_left_y is None else lower_left_y))
                wpx = int(round(pd["x"]))
                hpx = int(round(pd["y"]))
                if wpx <= 0 or hpx <= 0:
                    continue
                crop = im.crop((x0, y_top - hpx, x0 + wpx, y_top))
                off = ct.get("offset", {"x": 0.0, "y": 0.0})
                w = ct.get("width", wpx) * csx
                h = ct.get("height", hpx) * csy
                if w < 0:
                    crop = crop.transpose(Image.Transpose.FLIP_LEFT_RIGHT)
                    w = -w
                if h < 0:
                    crop = crop.transpose(Image.Transpose.FLIP_TOP_BOTTOM)
                    h = -h
                off_x = off.get("x", 0.0) * csx
                off_y = off.get("y", 0.0) * csy
                if rot_q == 1:  # +90 deg CCW
                    crop = crop.transpose(Image.Transpose.ROTATE_90)
                    w, h = h, w
                    off_x, off_y = -off_y, off_x
                elif rot_q == 2:  # 180 deg
                    crop = crop.transpose(Image.Transpose.ROTATE_180)
                    off_x, off_y = -off_x, -off_y
                elif rot_q == 3:  # -90 deg (270 CCW)
                    crop = crop.transpose(Image.Transpose.ROTATE_270)
                    w, h = h, w
                    off_x, off_y = off_y, -off_x
                cx = ax + off_x
                cy = ay + off_y
                pieces.append(
                    dict(
                        name=d.m_Name,
                        tex=tname,
                        crop=crop,
                        tex_rect=(x0, y_top - hpx, x0 + wpx, y_top),
                        minx=cx - w / 2,
                        maxx=cx + w / 2,
                        miny=cy - h / 2,
                        maxy=cy + h / 2,
                    )
                )
        for chp in tt.get("m_Children", []):
            co = R.resolve(tr, chp)
            if not co:
                continue
            ctt = co.read_typetree()
            cgo = R.resolve(co, ctt.get("m_GameObject"))
            if cgo:
                walk(cgo, ax, ay, csx, csy, False)

    walk(root_obj, 0.0, 0.0, 1.0, 1.0, True)
    return pieces


def composite(pieces):
    if not pieces:
        return None
    minx = min(p["minx"] for p in pieces)
    maxx = max(p["maxx"] for p in pieces)
    miny = min(p["miny"] for p in pieces)
    maxy = max(p["maxy"] for p in pieces)
    x0 = round(minx)
    x1 = x0 + max(1, round(maxx - minx))
    y0 = round(miny)
    y1 = y0 + max(1, round(maxy - miny))
    W = max(1, x1 - x0)
    H = max(1, y1 - y0)
    canvas = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    for p in pieces:
        crop = p["crop"]
        px0 = round(p["minx"])
        px1 = px0 + max(1, round(p["maxx"] - p["minx"]))
        py0 = round(p["miny"])
        py1 = py0 + max(1, round(p["maxy"] - p["miny"]))
        tw = max(1, px1 - px0)
        th = max(1, py1 - py0)
        if crop.size != (tw, th):
            crop = crop.resize((tw, th), Image.Resampling.NEAREST)
        dst_x = px0 - x0
        dst_y = y1 - py1
        if dst_x < 0:
            crop = crop.crop((-dst_x, 0, crop.width, crop.height))
            dst_x = 0
        if dst_y < 0:
            crop = crop.crop((0, -dst_y, crop.width, crop.height))
            dst_y = 0
        if crop.width > 0 and crop.height > 0:
            canvas.paste(crop, (dst_x, dst_y), crop)
    return canvas, x0, y0


def save_rgba(rel: str, img: Image.Image) -> None:
    path = OUT / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    data = b"BRGA" + struct.pack("<II", img.width, img.height) + img.tobytes()
    path.write_bytes(data)


def write_level1a_full() -> None:
    """Write a lossless Level1a description with raw TerrainType ids and all DoodadList rows."""
    raw = None
    for obj in R.env.objects:
        if obj.type.name == "TextAsset":
            d = obj.read()
            if getattr(d, "m_Name", None) == "WM_Intro(mouse)":
                raw = d.m_Script.encode("utf-8", "surrogateescape")
                break
    if raw is None:
        print("WARNING: WM_Intro(mouse) not found")
        return
    import re

    matches = list(re.finditer(rb"Level[0-9A-Za-z_ -]{1,24}", raw))
    hit = next(m for m in matches if m.group().decode(errors="ignore") == "Level1a")
    pos = hit.start()
    nxt = matches[matches.index(hit) + 1].start()
    width = height = grid_off = 0
    for delta in range(len("Level1a"), 64):
        cw, ch = struct.unpack_from("<II", raw, pos + delta)
        if 30 <= cw <= 350 and 20 <= ch <= 160:
            cg = pos + delta + 8
            if cg + cw * ch * 2 <= nxt:
                width, height, grid_off = cw, ch, cg
                break
    fg = [[0] * width for _ in range(height)]
    bg = [[0] * width for _ in range(height)]
    off = grid_off
    for x in range(width):
        for y in range(height):
            fg[y][x], bg[y][x] = raw[off], raw[off + 1]
            off += 2
    p = off
    trig_count = struct.unpack_from("<i", raw, p)[0]
    p += 4
    # Level1a has no TriggerInfo entries; skip defensively if present
    doodads_start = p
    doodads = []
    if trig_count == 0:
        cnt = struct.unpack_from("<i", raw, p)[0]
        p += 4
        for _ in range(cnt):
            x, y, var = struct.unpack_from("<iii", raw, p)
            p += 12
            p += 1  # onlyInHardMode
            if raw[p] == 0:
                p += 1
            else:
                n = raw[p]
                p += 1 + n
            dtype = raw[p]
            p += 1
            has_trig = raw[p]
            p += 1
            if has_trig:
                # skip TriggerInfo (not present in Level1a)
                p += 16
                p += 4  # startEnabled + evaluateAgainstValue
                p += 4 + 4 + 4 + 4  # flags & ints
                p += 4  # onlyTriggerOnce
                for _ in range(3):
                    if raw[p] == 0:
                        p += 1
                    else:
                        n = raw[p]
                        p += 1 + n
                p += 4
                n_actions = struct.unpack_from("<i", raw, p)[0]
                p += 4
                # cannot safely skip action payloads; Level1a never reaches this
                p = nxt
            doodads.append((x, y, var, dtype))

    out_w, out_h = 76, 38
    fg_map = {0: ".", 1: "#", 2: "S", 3: "S", 4: "=", 5: "=", 6: "H", 8: "S", 12: "W", 13: "S", 16: "O", 17: "O", 18: "W", 20: "S", 21: "S", 43: "#"}
    bg_map = {7: "e", 9: "b"}
    lines = [f"{out_w} {out_h}", "SPAWN 9 11"]
    for y in range(out_h - 1, -1, -1):
        lines.append("".join(fg_map.get(fg[y][x], ".") for x in range(out_w)))
    for y in range(out_h - 1, -1, -1):
        lines.append("".join(bg_map.get(bg[y][x], ".") for x in range(out_w)))
    lines.append("RAWFG")
    for y in range(out_h - 1, -1, -1):
        lines.append("".join(f"{fg[y][x]:02x}" for x in range(out_w)))
    lines.append("RAWBG")
    for y in range(out_h - 1, -1, -1):
        lines.append("".join(f"{bg[y][x]:02x}" for x in range(out_w)))
    for x, y, var, dtype in doodads:
        lines.append(f"DOODAD {x} {y} {dtype} {var}")
    path = OUT / "levels" / "level1a.full"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"Wrote {path} ({len(doodads)} doodads, {width}x{height} raw grid)")


def main() -> None:
    th = next(
        o
        for o in R.env.objects
        if o.path_id == THEMEHOLDER_JUNGLE and o.type.name == "MonoBehaviour"
    )
    tt = th.read_typetree()
    defs: dict[str, list[tuple[str, float, float, float, float]]] = {}

    def add(name: str, pieces, prefix: str, parallax=(0.0, 0.0)):
        res = composite(pieces)
        if res is None:
            return
        img, ox, oy = res
        rel = f"env/l1/{prefix}.rgba"
        save_rgba(rel, img)
        defs.setdefault(name, []).append(
            (rel, float(ox), float(oy), float(img.width), float(img.height), parallax[0], parallax[1])
        )

    def add_scaled(name: str, root_obj, prefix: str):
        """Composite a prefab and fold the root transform scale into its metadata."""
        pieces = collect_prefab(root_obj)
        if not pieces:
            return
        scale = 1.0
        root = root_obj
        if root.type.name != "GameObject":
            rt = root.read_typetree()
            root = R.resolve(root, rt.get("m_GameObject"))
        if root is not None:
            for comp in root.read().m_Component:
                o = R.resolve(root, comp.component if hasattr(comp, "component") else comp)
                if o is not None and o.type.name == "Transform":
                    scale = float(o.read_typetree().get("m_LocalScale", {}).get("x", 1.0))
                    break
        res = composite(pieces)
        if res is None:
            return
        img, ox, oy = res
        rel = f"env/l1/{prefix}.rgba"
        save_rgba(rel, img)
        par = prefab_parallax(root_obj)
        defs.setdefault(name, []).append(
            (
                rel,
                float(ox) * scale,
                float(oy) * scale,
                float(img.width) * scale,
                float(img.height) * scale,
                par[0],
                par[1],
            )
        )

    # --- DirtBlock foreground piece arrays (shared by EarthTop/Middle/Earth) ---
    dirt_mb = R.resolve(th, tt["blockPrefabEarthTop"])
    dirt_tree = dirt_mb.read_typetree()
    fg_obj = R.resolve(dirt_mb, dirt_tree["foregroundPrefabs"])
    fg_arrays = fg_obj.read_typetree()
    for fld in [
        "solidDeeps",
        "solidShallows",
        "solidDeepDecorations",
        "topDecorations",
        "topDecorationsLarge",
        "topEdgesOpen",
        "bottomDecorations",
        "leftEdgesOpen",
        "rightEdgesOpen",
    ]:
        arr = fg_arrays.get(fld) or []
        for i, ptr in enumerate(arr):
            mb = R.resolve(fg_obj, ptr)
            add(f"DIRT_{fld.upper()}", collect_prefab(mb), f"dirt_{fld.lower()}_{i}", prefab_parallax(mb))

    # --- Bridge pieces: runtime BridgeWithGirders/BridgeUnderPiece/OffsetSprite ---
    bridge_root = R.resolve(th, tt["blockPrefabBridge"])
    bgo = bridge_root
    if bgo.type.name != "GameObject":
        rt = bgo.read_typetree()
        bgo = R.resolve(bgo, rt.get("m_GameObject"))

    def go_named(root_go, name):
        if getattr(root_go.read(), "m_Name", "") == name:
            return root_go
        comps = go_components(root_go)
        tr = next((c for c in comps if c.type.name == "Transform"), None)
        if tr:
            for chp in tr.read_typetree().get("m_Children", []):
                co = R.resolve(tr, chp)
                if co:
                    cgo = R.resolve(co, co.read_typetree().get("m_GameObject"))
                    if cgo:
                        found = go_named(cgo, name)
                        if found:
                            return found
        return None

    def renderer_image(go):
        for c in go_components(go):
            if c.type.name == "MeshRenderer":
                mats = c.read_typetree().get("m_Materials", [])
                if mats:
                    tex = material_texture(c, mats[0])
                    if tex:
                        return tex[0]
        return None

    deck_tex = renderer_image(bgo)
    railing_go = go_named(bgo, "Railing")
    railing_tex = renderer_image(railing_go) if railing_go else None
    if deck_tex is not None:
        # FirstFrame: x +16 for even columns; y +32 if left block missing,
        # else y +48 if right block missing (BridgeWithGirders.FirstFrame).
        defs["BRIDGE_DECK"] = []
        for yi, ytop in enumerate((192, 224, 240)):
            for xi, x0 in enumerate((0, 16)):
                fr = deck_tex.crop((x0, ytop - 16, x0 + 16, ytop))
                rel = f"env/l1/bridge_deck_{yi}_{xi}.rgba"
                save_rgba(rel, fr)
                defs["BRIDGE_DECK"].append((rel, -8.0, -8.0, 16.0, 16.0))
        hpieces = [p for p in collect_prefab(bridge_root) if p["name"] == "HangingBit"]
        if hpieces:
            hres = composite(hpieces)
            if hres is not None:
                himg, hox, hoy = hres
                save_rgba("env/l1/bridge_hanging_0.rgba", himg)
                defs["BRIDGE_HANGING"] = [
                    ("env/l1/bridge_hanging_0.rgba", float(hox), float(hoy), float(himg.width), float(himg.height))
                ]
    if railing_tex is not None:
        defs["BRIDGE_RAILING"] = []
        for i in range(6):
            fr = railing_tex.crop((i * 16, 0, i * 16 + 16, 16))
            rel = f"env/l1/bridge_railing_{i}.rgba"
            save_rgba(rel, fr)
            defs["BRIDGE_RAILING"].append((rel, -8.0, 8.0, 16.0, 16.0))
        fr = railing_tex.crop((80, 0, 84, 16))
        save_rgba("env/l1/bridge_railing_right_0.rgba", fr)
        defs["BRIDGE_RAILING_RIGHT"] = [
            ("env/l1/bridge_railing_right_0.rgba", 4.0, 8.0, 4.0, 16.0)
        ]
    add_scaled("SKY", R.resolve(th, tt["sky"]), "sky_0")
    ladders = tt.get("ladderPrefabs") or []
    for i, ptr in enumerate(ladders[:2]):
        root = R.resolve(th, ptr)
        add(f"LADDER_{i}", collect_prefab(root), f"ladder_{i}", prefab_parallax(root))

    # --- Doodad prefab arrays ---
    decor_fields = [
        ("trees", "TREES"),
        ("treeBushes", "TREE_BUSHES"),
        ("treesBackground", "TREES_BACKGROUND"),
        ("treeBushesBackground", "TREE_BUSHES_BACKGROUND"),
        ("foliageBackground", "FOLIAGE_BACKGROUND"),
        ("parallax1", "PARALLAX1"),
        ("parallax2", "PARALLAX2"),
        ("parallax3", "PARALLAX3"),
        ("parallaxCloudDoodads", "CLOUDS"),
        ("parallaxClouds", "PARALLAX_CLOUDS"),
        ("outdoorDoodads", "OUTDOOR_DOODADS"),
        ("indoorDoodads", "INDOOR_DOODADS"),
        ("crateDoodads", "CRATE_DOODADS"),
        ("pureEvilDecor", "PURE_EVIL_DECOR"),
        ("scaffoldingBackgroundDoodads", "SCAFFOLDING_BACKGROUND"),
    ]
    for fld, cname in decor_fields:
        arr = tt.get(fld) or []
        for i, ptr in enumerate(arr):
            root = R.resolve(th, ptr)
            # Tree prefabs carry three `Seagull` child sprites animated by
            # their own script; baking them leaves white gulls stuck on palms.
            skip = ("Seagull",) if fld == "trees" else ()
            add(cname, collect_prefab(root, skip_names=skip), f"{fld.lower()}_{i}", prefab_parallax(root))
    # `Doodad Small Crate 1` with ammo in it: `DoodadCrate.ammoCrateLowerLeftY`.
    root = R.resolve(th, tt["crateDoodads"][1])
    add("CRATE_DOODADS", collect_prefab(root, lower_left_y=64), "cratedoodads_ammo", prefab_parallax(root))

    # --- Checkpoint pole + flag animation frames ---
    flag_tex = None
    pole_tex = None
    for o in R.env.objects:
        if o.type.name == "Texture2D":
            d = o.read()
            nm = getattr(d, "m_Name", None)
            if nm == "flag":
                flag_tex = d.image.convert("RGBA")
            elif nm == "flagpole":
                pole_tex = d.image.convert("RGBA")
    if pole_tex is not None:
        pole = pole_tex.crop((0, 0, 8, 64))
        save_rgba("props/l1_flagpole.rgba", pole)
        defs["FLAGPOLE"] = [("props/l1_flagpole.rgba", -2.0, -8.0, 8.0, 64.0, 0.0, 0.0)]
    if flag_tex is not None:
        frames = []
        for i in range(33):
            fr = flag_tex.crop((i * 32, 0, i * 32 + 26, 32))
            frames.append(fr)
        sheet = Image.new("RGBA", (26 * 33, 32), (0, 0, 0, 0))
        for i, fr in enumerate(frames):
            sheet.paste(fr, (i * 26, 0))
        save_rgba("props/l1_flag_sheet.rgba", sheet)
        defs["FLAG_SHEET"] = [("props/l1_flag_sheet.rgba", 0.0, 0.0, 26.0, 32.0, 0.0, 0.0)]

    # --- Start truck (`Truck(Clone)` parked at (80, 168) on Level1a) ---
    # HeroTransport sets SpriteSM to frame 10 (lowerLeftPixel 960,128,
    # pixelDimensions 96x64); frame 0 is the battle-bloodied variant.
    for o in R.env.objects:
        if o.type.name == "Texture2D":
            d = o.read()
            if getattr(d, "m_Name", None) == "Truck":
                im = d.image.convert("RGBA")
                # PlayFrame(frame): even frames use lowerLeftPixel y=128
                # (crop y 64..128), odd frames y=64 (crop y 0..64).
                fr_even = im.crop((960, 64, 1056, 128))
                fr_odd = im.crop((960, 0, 1056, 64))
                save_rgba("props/truck_even.rgba", fr_even)
                save_rgba("props/truck_odd.rgba", fr_odd)
                defs["TRUCK"] = [
                    ("props/truck_even.rgba", -46.0, -1.0, 96.0, 64.0, 0.0, 0.0)
                ]
                defs["TRUCK_ODD"] = [
                    ("props/truck_odd.rgba", -46.0, -1.0, 96.0, 64.0, 0.0, 0.0)
                ]
                break

    # --- HUD sprites: Rambro portrait, grenade icon and 04B_11 lives text ---
    for o in R.env.objects:
        if o.type.name == "Texture2D":
            d = o.read()
            nm = getattr(d, "m_Name", None)
            if nm == "avatar_rambo 1":
                save_rgba("props/hud_avatar_rambo.rgba", d.image.convert("RGBA").crop((0, 0, 32, 64)))
            elif nm == "Rambro":
                # HUD GrenadeIcon uses material `Rambro` texture (Rambro's
                # green grenade), not the white `grenadeIcon` fallback.
                save_rgba("props/hud_grenade.rgba", d.image.convert("RGBA").crop((0, 0, 16, 16)))
    for o in R.env.objects:
        if o.type.name != "Font":
            continue
        d = o.read()
        if getattr(d, "m_Name", None) != "04B_11__":
            continue
        tt_font = o.read_typetree()
        ttf = bytes(tt_font["m_FontData"])
        font = ImageFont.truetype(io.BytesIO(ttf), 8)
        for digit in range(10):
            mask = Image.new("L", (200, 20), 0)
            ImageDraw.Draw(mask).text((0, 0), f"LIVES {digit}", font=font, fill=255)
            bb = mask.getbbox()
            if bb is not None:
                m = mask.crop(bb)
                rgba = Image.new("RGBA", m.size, (255, 255, 255, 0))
                rgba.putalpha(m)
                save_rgba(f"props/hud_lives_{digit}.rgba", rgba)
                if digit == 1:
                    save_rgba("props/hud_lives_text.rgba", rgba)
        break

    # --- Player indicator bubble (`Player1Bubble`, sprite "p1" frame 11) ---
    for o in R.env.objects:
        if o.type.name == "Texture2D":
            d = o.read()
            if getattr(d, "m_Name", None) == "p1":
                im = d.image.convert("RGBA")
                save_rgba("props/p1_bubble.rgba", im.crop((352, 0, 384, 32)))
                break

    # --- Bro cage (occupied + broken) ---
    for o in R.env.objects:
        if o.type.name == "Texture2D":
            d = o.read()
            if getattr(d, "m_Name", None) == "Hobro_anim":
                save_rgba("props/hobro_sheet.rgba", d.image.convert("RGBA"))
                break
    cage_root = R.resolve(th, tt["blockPrefabCage"])
    # SaveMe is a separate 23-frame ReactionBubble pop animation, not part of
    # the resting cage sprite. Extract its sheet for the dedicated bubble entity.
    for o in R.env.objects:
        if o.type.name == "Texture2D":
            d = o.read()
            if getattr(d, "m_Name", None) == "SaveMe":
                save_rgba("env/l1/cage_saveme_sheet.rgba", d.image.convert("RGBA"))
                break
    cage_pieces = collect_prefab(cage_root, skip_names=("Gun", "Parachute", "SaveMe"))
    # RescueBro.Start snaps Hobro to GetGroundHeightGround(): the cage floor
    # (root - 24 = bottom edge of the 2x2 cage block). Its sprite centre is
    # feet + 15 (SpriteSM offset); live RescueBro.Start lands at root (8, -7).
    hobro = next((p for p in cage_pieces if p["name"] == "Hobro"), None)
    if hobro is not None:
        hobro_cx = (hobro["minx"] + hobro["maxx"]) * 0.5
        hobro_cy = (hobro["miny"] + hobro["maxy"]) * 0.5
        dx = 8.0 - hobro_cx
        dy = -7.0 - hobro_cy
        for p in cage_pieces:
            if p["name"] == "Hobro":
                p["minx"] += dx
                p["maxx"] += dx
                p["miny"] += dy
                p["maxy"] += dy
    # Original z: CageBig SpriteSM offset z=-15 renders in front of Hobro (z=0),
    # so the bars overlap the caged bro and the bottom rim hides his boots.
    cage_pieces.sort(key=lambda p: 1 if p["name"] == "CageBig" else 0)
    hobro_only = [p for p in cage_pieces if p["name"] == "Hobro"]
    if hobro_only:
        hres = composite(hobro_only)
        if hres is not None:
            himg, hox, hoy = hres
            save_rgba("env/l1/cage_hobro_0.rgba", himg)
            defs["CAGE_HOBRO"] = [
                (
                    "env/l1/cage_hobro_0.rgba",
                    float(hox),
                    float(hoy),
                    float(himg.width),
                    float(himg.height),
                    0.0,
                    0.0,
                )
            ]
    full = composite(cage_pieces)
    if full is not None:
        img, ox, oy = full
        save_rgba("env/l1/cage_0.rgba", img)
        defs["CAGE"] = [("env/l1/cage_0.rgba", float(ox), float(oy), float(img.width), float(img.height), 0.0, 0.0)]
        broken = composite([p for p in cage_pieces if p["name"] == "CageBig"])
        if broken is not None:
            bimg, bx, by = broken
            save_rgba("env/l1/cage_broken_0.rgba", bimg)
            defs["CAGE_BROKEN"] = [
                (
                    "env/l1/cage_broken_0.rgba",
                    float(bx),
                    float(by),
                    float(bimg.width),
                    float(bimg.height),
                    0.0,
                    0.0,
                )
            ]

    # --- Rust metadata module ---
    lines = [
        "// @generated by scripts/extract_level1_prefabs.py - do not edit manually.",
        "// Sprite piece metadata sourced from the installed Broforce.app prefabs via REA.",
        "",
        "#[derive(Clone, Copy)]",
        "pub struct PieceDef {",
        "    pub file: &'static str,",
        "    pub offset_x: f32,",
        "    pub offset_y: f32,",
        "    pub width: f32,",
        "    pub height: f32,",
        "    /// `ParallaxFollow` factors from the prefab; (0, 0) for static prefabs.",
        "    pub parallax_x: f32,",
        "    pub parallax_y: f32,",
        "}",
        "",
    ]
    for name in sorted(defs):
        lines.append(f"pub const {name}: &[PieceDef] = &[")
        for entry in defs[name]:
            if len(entry) == 5:
                f, ox, oy, w, h = entry
                px, py = 0.0, 0.0
            else:
                f, ox, oy, w, h, px, py = entry
            lines.append(
                f'    PieceDef {{ file: "{f}", offset_x: {float(ox):.1f}, offset_y: {float(oy):.1f}, width: {float(w):.1f}, height: {float(h):.1f}, parallax_x: {float(px):.3f}, parallax_y: {float(py):.3f} }},'
            )
        lines.append("];")
        lines.append("")
    (ROOT / "src" / "assets" / "level1_prefabs.rs").write_text("\n".join(lines), encoding="utf-8")
    write_level1a_full()
    print(f"Extracted {sum(len(v) for v in defs.values())} prefab sprites into {OUT}/env/l1")


if __name__ == "__main__":
    main()
