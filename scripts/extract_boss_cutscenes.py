#!/usr/bin/env python3
"""Extract the boss cutscenes (`LevelEvent` type 2) of the original.

`CutsceneController.LoadCutSceneRoutine` shows either the shared `BossIntroRoot`
prefab filled from an `Intro_Boss_*` asset, or a `Cutscene*` scene. Both are plain
trees of `SpriteSM`, `Text3D`, and `AudioSource` nodes driven by one legacy
animation clip, so both are written in one format:

- cropped sprites, baked 3D titles, and WAVs into `assets/local/cutscenes/boss/`
  (gitignored);
- nodes, curves, and sound start times into `src/assets/boss_cutscenes.rs`.
"""

from __future__ import annotations

import math
import re
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from extract_bro_defs import save_rgba  # noqa: E402
from extract_level1_prefabs import R  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "local"
REL = "cutscenes/boss"
RS_OUT = ROOT / "src" / "assets" / "boss_cutscenes.rs"

# `CutsceneName` -> `CutsceneIntroData` asset or scene, for every call in the levels
# we ship. `HellCutscene2` (201, `level_megasatan`) has neither: the original shows
# nothing for it.
CARDS = {
    101: "Intro_Boss_Dolf",
    102: "Intro_Boss_Elevator",
    104: "Intro_Boss_Goliath",
    105: "Intro_Boss_Heavy",
    106: "Intro_Boss_Helicockter",
    108: "Intro_Boss_Mammoth",
    110: "Intro_Boss_SuperSatan",
    111: "Intro_Boss_SwissArmy",
    112: "Intro_Boss_Terrorkopter",
    117: "Intro_Boss_Boomer",
    118: "Intro_Boss_Executioner",
    119: "Intro_Boss_Bonewurm",
    120: "Intro_Boss_Satan",
}
SCENES = {
    100: "CutsceneAlienWurm",
    103: "CutsceneFirstWurm",
    107: "CutsceneHomunculus",
    109: "CutsceneMookLauncher",
    114: "CutsceneHeart",
    115: "CutsceneForcefield",
    116: "CutsceneMegaSatan",
    253: "CutsceneMech",
    254: "CutsceneVitamins",
    255: "CutsceneRacecar",
    272: "CutsceneAirFlex",
    273: "CutsceneTeleportFlex",
    300: "SuicideMookCutscene",
}
# Story/epilogue cutscene scenes played at 1x speed to completion (`SkipCutsceneAfterAnimation`
# or `LoadNextCutscene`): `CutsceneName` -> `(scene_name, finish_mission)`.
ENDING_SCENES = {
    205: ("FinalCutscene_Intro", False),
    250: ("CutsceneAmmo", True),
    252: ("CutscenePheromones", True),
    256: ("CutsceneTimeslow", True),
    270: ("CutsceneGoldenFlex", True),
    271: ("CutsceneInvincibleFlex", True),
    301: ("FinalCutscene_Normal", True),
    302: ("KilledPresident", True),
}

# `3DTextCam`: a perspective camera with a vertical field of view of 30 degrees, drawn
# over the orthographic camera (half height 0.45 at 16:9).
TEXT_CAM_Z = 7.411
TEXT_FOCAL = 0.45 / math.tan(math.radians(15.0))
TEXT_PX_PER_UNIT = 1200
TEXT_SUPERSAMPLE = 3

TEXT_LAYER = 11


# --- Unity objects -----------------------------------------------------------


def tree(obj) -> dict:
    return obj.read_typetree()


def vec(d: dict) -> tuple[float, ...]:
    return tuple(float(v) for v in d.values())


class Node:
    """A `GameObject` with the component data the cutscenes use."""

    def __init__(self, go, parent: "Node | None", path: str):
        t = tree(go)
        self.name: str = t["m_Name"]
        self.path = path
        self.parent = parent
        self.active = bool(t["m_IsActive"])
        self.layer = t["m_Layer"]
        self.comps: dict[str, tuple[object, dict]] = {}
        for ref in t["m_Component"]:
            comp = R.resolve(go, ref["component"])
            if comp is None:
                continue
            try:
                ct = tree(comp)
            except Exception:  # Stripped engine components without a type tree.
                continue
            kind = comp.type.name
            if kind == "MonoBehaviour":
                script = R.resolve(comp, ct["m_Script"])
                kind = script.read().m_ClassName if script else "?"
            self.comps[kind] = (comp, ct)
        transform, tt = self.comps.get("Transform") or self.comps["RectTransform"]
        self.pos = vec(tt["m_LocalPosition"])
        self.rot = vec(tt["m_LocalRotation"])
        self.scale = vec(tt["m_LocalScale"])
        self.children: list[Node] = []
        for ref in tt["m_Children"]:
            child = R.resolve(transform, ref)
            cgo = R.resolve(child, tree(child)["m_GameObject"])
            cname = tree(cgo)["m_Name"]
            self.children.append(Node(cgo, self, f"{path}/{cname}" if path else cname))

    def walk(self):
        yield self
        for c in self.children:
            yield from c.walk()

    def find(self, path: str) -> "Node":
        return next(n for n in self.walk() if n.path == path)


# --- Curves ------------------------------------------------------------------


def hermite(keys: list[dict], t: float) -> np.ndarray:
    """`AnimationCurve.Evaluate` for a scalar, vector, or quaternion curve."""

    def val(x):
        return np.array(vec(x) if isinstance(x, dict) else (x,), dtype=float)

    if t <= keys[0]["time"]:
        return val(keys[0]["value"])
    if t >= keys[-1]["time"]:
        return val(keys[-1]["value"])
    i = next(i for i in range(len(keys) - 1) if keys[i + 1]["time"] > t)
    a, b = keys[i], keys[i + 1]
    dt = b["time"] - a["time"]
    m0, m1 = val(a["outSlope"]) * dt, val(b["inSlope"]) * dt
    if not (np.isfinite(m0).all() and np.isfinite(m1).all()):
        return val(a["value"])
    s = (t - a["time"]) / dt
    p0, p1 = val(a["value"]), val(b["value"])
    return (
        (2 * s**3 - 3 * s**2 + 1) * p0
        + (s**3 - 2 * s**2 + s) * m0
        + (-2 * s**3 + 3 * s**2) * p1
        + (s**3 - s**2) * m1
    )


def linearise(keys: list[dict], end: float, tolerance: float) -> list[tuple[float, tuple]]:
    """Fewest linear keys that stay within `tolerance` of the 60 Hz samples."""
    times = sorted(
        {round(i / 60.0, 4) for i in range(int(end * 60) + 1)}
        | {round(k["time"], 4) for k in keys if k["time"] <= end}
    )
    samples = [(t, hermite(keys, t)) for t in times]

    def reduce(lo: int, hi: int) -> list[int]:
        (t0, v0), (t1, v1) = samples[lo], samples[hi]
        worst, at = 0.0, None
        for i in range(lo + 1, hi):
            t, v = samples[i]
            err = float(np.abs(v - (v0 + (v1 - v0) * (t - t0) / (t1 - t0))).max())
            if err > worst:
                worst, at = err, i
        if at is None or worst <= tolerance:
            return [lo]
        return reduce(lo, at) + reduce(at, hi)

    keep = reduce(0, len(samples) - 1) + [len(samples) - 1]
    out = [(samples[i][0], tuple(float(x) for x in samples[i][1])) for i in keep]
    # A curve that does not move is one key.
    if all(max(abs(a - b) for a, b in zip(out[0][1], v)) <= tolerance for _, v in out):
        return out[:1]
    return out


def sample(keys: list[tuple[float, tuple]], t: float) -> tuple:
    if t <= keys[0][0]:
        return keys[0][1]
    for (t0, v0), (t1, v1) in zip(keys, keys[1:]):
        if t <= t1:
            f = (t - t0) / (t1 - t0)
            return tuple(a + (b - a) * f for a, b in zip(v0, v1))
    return keys[-1][1]


def clip_duration(clip) -> float:
    t = tree(clip)
    times = [
        k["time"]
        for fld in ("m_PositionCurves", "m_RotationCurves", "m_ScaleCurves", "m_FloatCurves")
        for c in t[fld]
        for k in c["curve"]["m_Curve"]
    ]
    return max(times) if times else 1.0


def load_tracks(clip, end: float) -> dict[str, dict[str, list]]:
    """Node path -> `pos`/`rot`/`scale`/`color_ch` linear keys and `active` steps."""
    t = tree(clip)
    tracks: dict[str, dict[str, list]] = {}
    for field, kind, tol in (
        ("m_PositionCurves", "pos", 0.0008),
        ("m_RotationCurves", "rot", 0.0006),
        ("m_ScaleCurves", "scale", 0.001),
    ):
        for c in t[field]:
            tracks.setdefault(c["path"], {})[kind] = linearise(
                c["curve"]["m_Curve"], end, tol
            )
    assert not t["m_EulerCurves"], "euler curves are not used by the cutscene clips"
    for c in t["m_FloatCurves"]:
        attr = c["attribute"]
        if attr in ("m_IsActive", "m_Enabled"):
            steps: list[tuple[float, bool]] = []
            for k in c["curve"]["m_Curve"]:
                on = k["value"] >= 0.5
                if not steps or steps[-1][1] != on:
                    steps.append((round(k["time"], 4), on))
            key = "active" if attr == "m_IsActive" else "enabled"
            tracks.setdefault(c["path"], {})[key] = steps
        elif attr in ("color.r", "color.g", "color.b", "color.a"):
            tracks.setdefault(c["path"], {}).setdefault("color_raw", {})[attr[-1]] = c["curve"]["m_Curve"]
        elif attr == "m_Volume":
            tracks.setdefault(c["path"], {})["volume"] = c["curve"]["m_Curve"]
    return tracks


def linearise_color(raw: dict[str, list[dict]], rest: tuple[float, float, float, float], end: float):
    """Combines per-channel `color.{r,g,b,a}` curves into 4D RGBA linear keys."""
    times = sorted(
        {round(i / 60.0, 4) for i in range(int(end * 60) + 1)}
        | {round(k["time"], 4) for keys in raw.values() for k in keys if k["time"] <= end}
    )

    def eval_rgba(t: float) -> np.ndarray:
        return np.array(
            [
                float(hermite(raw[ch], t)[0]) if ch in raw else rest[idx]
                for idx, ch in enumerate("rgba")
            ],
            dtype=float,
        )

    samples = [(t, eval_rgba(t)) for t in times]

    def reduce(lo: int, hi: int) -> list[int]:
        (t0, v0), (t1, v1) = samples[lo], samples[hi]
        worst, at = 0.0, None
        for i in range(lo + 1, hi):
            t, v = samples[i]
            err = float(np.abs(v - (v0 + (v1 - v0) * (t - t0) / (t1 - t0))).max())
            if err > worst:
                worst, at = err, i
        if at is None or worst <= 0.005:
            return [lo]
        return reduce(lo, at) + reduce(at, hi)

    keep = reduce(0, len(samples) - 1) + [len(samples) - 1]
    out = [(samples[i][0], tuple(float(x) for x in samples[i][1])) for i in keep]
    if all(max(abs(a - b) for a, b in zip(out[0][1], v)) <= 0.005 for _, v in out):
        return out[:1]
    return out


_SUBTITLE_FONT = None


def render_subtitle(text: str) -> Image.Image:
    """Renders a cutscene Canvas `Text` subtitle with black outline (`HUDSONNY_BROFORCE`)."""
    global _SUBTITLE_FONT
    import io
    from PIL import ImageDraw, ImageFont

    if _SUBTITLE_FONT is None:
        for objects in R.by_file.values():
            for obj in objects.values():
                if obj.type.name == "Font" and obj.peek_name() == "HUDSONNY_BROFORCE":
                    data = bytes(obj.read_typetree()["m_FontData"])
                    if data:
                        _SUBTITLE_FONT = ImageFont.truetype(io.BytesIO(data), 44)
                        break
            if _SUBTITLE_FONT is not None:
                break
        if _SUBTITLE_FONT is None:
            raise SystemExit("font not found: HUDSONNY_BROFORCE")
    face = _SUBTITLE_FONT
    w, h = 1280, 180
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    line_h = face.font.height + 6
    y0 = (h - line_h * len(lines)) / 2
    for idx, line in enumerate(lines):
        tw = face.getlength(line)
        x = (w - tw) / 2
        y = y0 + idx * line_h
        draw.text(
            (x, y),
            line,
            font=face,
            fill=(255, 255, 255, 255),
            stroke_width=3,
            stroke_fill=(0, 0, 0, 255),
        )
    return img


# --- Matrices ----------------------------------------------------------------


def trs(pos, rot, scale) -> np.ndarray:
    x, y, z, w = np.array(rot) / np.linalg.norm(rot)
    m = np.eye(4)
    m[:3, :3] = np.array(
        [
            [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
            [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
            [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
        ]
    ) * np.array(scale)
    m[:3, 3] = pos
    return m


def world_matrix(node: Node, tracks: dict, t: float) -> np.ndarray:
    """Camera-relative matrix of `node` at clip time `t`."""
    tr = tracks.get(node.path, {})
    local = trs(
        sample(tr["pos"], t) if "pos" in tr else node.pos,
        sample(tr["rot"], t) if "rot" in tr else node.rot,
        sample(tr["scale"], t) if "scale" in tr else node.scale,
    )
    if node.parent is None or node.parent.parent is None:
        return local
    return world_matrix(node.parent, tracks, t) @ local


# --- Text3D ------------------------------------------------------------------


class LetterSet:
    """Letter meshes and advances of a `Text3D` (one font for all cutscenes)."""

    _cache: dict[int, "LetterSet"] = {}  # By font path id.

    def __init__(self, comp, data: dict):
        from UnityPy.helpers.MeshHelper import MeshHandler

        # A static font baked at size 42, the size `Text3D` asks for.
        rects = tree(R.resolve(comp, data["SourceFont"]))["m_CharacterRects"]
        self.advances = {chr(c["index"]): float(c["advance"]) for c in rects}
        self.meshes: dict[str, tuple[np.ndarray, np.ndarray, np.ndarray]] = {}
        for ch, ref in zip(data["characterList"], data["meshList"]):
            mesh = R.resolve(comp, ref)
            if mesh is None:
                continue
            h = MeshHandler(mesh.read())
            h.process()
            tris = np.array([t for sub in h.get_triangles() for t in sub], dtype=int)
            self.meshes[chr(ch) if isinstance(ch, int) else ch] = (
                np.array(h.m_Vertices, dtype=float).reshape(-1, 3),
                np.array(h.m_Normals, dtype=float).reshape(len(h.m_Vertices), -1)[:, :3],
                tris,
            )

    @classmethod
    def of(cls, comp, data: dict) -> "LetterSet":
        key = data["SourceFont"]["m_PathID"]
        if key not in cls._cache:
            cls._cache[key] = cls(comp, data)
        return cls._cache[key]

    def text_mesh(self, text: str, merge_scale: float, anchor: int = 0):
        """`Text3D.UpdateText` with `UpdatePivot(Anchor)` and merged meshes."""
        verts, norms, tris, x, base = [], [], [], 0.0, 0
        lo, hi = np.zeros(3), np.zeros(3)
        for ch in text.upper():
            if ch in self.meshes:
                v, n, t = self.meshes[ch]
                placed = v + np.array([x, 0.0, 0.0])
                lo, hi = np.minimum(lo, placed.min(0)), np.maximum(hi, placed.max(0))
                verts.append(placed)
                norms.append(n)
                tris.append(t + base)
                base += len(v)
                x -= self.advances[ch]
            else:
                x -= self.advances[" "]
        centre = (lo + hi) / 2.0
        # `Text3D.UpdatePivot`: child verts shift by `position - bounds.center`.
        pivot_pos = {
            0: np.array([centre[0], -centre[1], 0.0]),  # TopLeft
            1: np.array([0.0, -centre[1], -centre[2]]),  # TopMiddle
            2: -centre,  # TopRight
            3: np.array([centre[0], 0.0, centre[2]]),  # MiddleLeft
            4: np.zeros(3),  # Middle
            5: np.array([-centre[0], 0.0, -centre[2]]),  # MiddleRight
            6: centre,  # BottomLeft
            7: np.array([0.0, centre[1], centre[2]]),  # BottomMiddle
            8: np.array([-centre[0], centre[1], 0.0]),  # BottomRight
        }[anchor]
        shift = pivot_pos - centre
        return (
            (np.concatenate(verts) + shift) * merge_scale,
            np.concatenate(norms),
            np.concatenate(tris),
        )


def rasterise(points, depth, colours, tris, size, keep_front: bool, zbuf, rgb, cover):
    """Gouraud triangles with a depth test; `points` are pixels with y down."""
    w, h = size
    for tri in tris:
        (x0, y0), (x1, y1), (x2, y2) = points[tri]
        area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0)
        # Unity's front faces are clockwise on screen, positive here because y is down.
        if (area > 0) != keep_front or abs(area) < 1e-9:
            continue
        xa, xb = max(int(min(x0, x1, x2)), 0), min(int(max(x0, x1, x2)) + 2, w)
        ya, yb = max(int(min(y0, y1, y2)), 0), min(int(max(y0, y1, y2)) + 2, h)
        if xa >= xb or ya >= yb:
            continue
        gx, gy = np.meshgrid(np.arange(xa, xb) + 0.5, np.arange(ya, yb) + 0.5)
        l0 = ((x1 - gx) * (y2 - gy) - (x2 - gx) * (y1 - gy)) / area
        l1 = ((x2 - gx) * (y0 - gy) - (x0 - gx) * (y2 - gy)) / area
        l2 = 1.0 - l0 - l1
        inside = (l0 >= 0) & (l1 >= 0) & (l2 >= 0)
        if not inside.any():
            continue
        cover[ya:yb, xa:xb] |= inside
        if zbuf is None:
            continue
        z = l0 * depth[tri[0]] + l1 * depth[tri[1]] + l2 * depth[tri[2]]
        win = inside & (z <= zbuf[ya:yb, xa:xb])
        zbuf[ya:yb, xa:xb][win] = z[win]
        c = l0[..., None] * colours[tri[0]] + l1[..., None] * colours[tri[1]]
        c = c + l2[..., None] * colours[tri[2]]
        rgb[ya:yb, xa:xb][win] = c[win]


def bake_text(job) -> tuple[str, Image.Image, tuple[float, float], tuple[float, float]]:
    """Draw a title as `3DTextCam` does with the `Custom/3DText` shader.

    Returns the image, its size in units, and its centre relative to the projected
    origin of the text node.
    """
    rel, verts, norms, tris, model, mat = job
    unit_n = norms / np.maximum(np.linalg.norm(norms, axis=1, keepdims=True), 1e-9)

    def project(v):
        p = v @ model[:3, :3].T + model[:3, 3]
        d = p[:, 2] - TEXT_CAM_Z
        return p[:, :2] * (TEXT_FOCAL / d)[:, None], d

    fill, depth = project(verts)
    outline, _ = project(verts + unit_n * mat["thickness"])
    k = TEXT_PX_PER_UNIT * TEXT_SUPERSAMPLE
    lo = np.floor(outline.min(0) * TEXT_PX_PER_UNIT - 2) / TEXT_PX_PER_UNIT
    hi = np.ceil(outline.max(0) * TEXT_PX_PER_UNIT + 2) / TEXT_PX_PER_UNIT
    w, h = (int(round(x)) for x in (hi - lo) * k)

    def to_px(p):
        return np.stack([(p[:, 0] - lo[0]) * k, (hi[1] - p[:, 1]) * k], axis=1)

    world_n = unit_n @ model[:3, :3].T
    world_n /= np.linalg.norm(world_n, axis=1, keepdims=True)
    light = np.array(mat["light"]) / np.linalg.norm(mat["light"])
    lit = np.clip(world_n @ light, 0.0, 1.0)[:, None]
    colours = np.array(mat["shadow"]) + lit * (np.array(mat["colour"]) - np.array(mat["shadow"]))

    rgb = np.tile(np.array(mat["outline"], dtype=np.float32), (h, w, 1))
    cover = np.zeros((h, w), dtype=bool)
    # Pass 1: back faces pushed out along the normals, flat outline colour.
    rasterise(to_px(outline), None, None, tris, (w, h), False, None, None, cover)
    # Pass 2: lit front faces.
    zbuf = np.full((h, w), np.inf, dtype=np.float32)
    rasterise(to_px(fill), depth, colours, tris, (w, h), True, zbuf, rgb, cover)

    s = TEXT_SUPERSAMPLE
    c = cover.reshape(h // s, s, w // s, s).astype(np.float32)
    alpha = c.mean(axis=(1, 3))
    weighted = (rgb.reshape(h // s, s, w // s, s, 3) * c[..., None]).sum(axis=(1, 3))
    colour = weighted / np.maximum(c.sum(axis=(1, 3)), 1.0)[..., None]
    rgba = np.concatenate([colour, alpha[..., None]], axis=2)
    img = Image.fromarray((np.clip(rgba, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")
    origin = model[:2, 3] * TEXT_FOCAL / (model[2, 3] - TEXT_CAM_Z)
    centre = (lo + hi) / 2.0 - origin
    return rel, img, tuple(hi - lo), tuple(centre)


# --- Rust output -------------------------------------------------------------


def f(x: float) -> str:
    s = f"{x:.4f}".rstrip("0")
    s = s + "0" if s.endswith(".") else s
    return "0.0" if s in ("-0.0", "-0.") else s


def arr(v) -> str:
    return "[" + ", ".join(f(x) for x in v) + "]"


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "_", text.lower()).strip("_")


ANCHORS = {
    # `SpriteSM.ANCHOR_METHOD` -> centre of the quad in units of its size.
    3: (0.5, 0.0),
    4: (0.0, 0.0),
    5: (-0.5, 0.0),
    7: (0.0, 0.5),
}


class Builder:
    def __init__(self) -> None:
        self.text_jobs: list = []
        self.saved: set[str] = set()
        self.scenes: list[dict] = []

    # Images and sounds -------------------------------------------------------

    def save_image(self, key: str, img: Image.Image) -> str:
        rel = f"{REL}/{key}.rgba"
        if rel not in self.saved:
            save_rgba(rel, img)
            self.saved.add(rel)
        return rel

    def save_sound(self, clip) -> str:
        name = tree(clip)["m_Name"]
        rel = f"{REL}/{slug(name)}.wav"
        if rel not in self.saved:
            path = OUT / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(next(iter(clip.read().samples.values())))
            self.saved.add(rel)
        return rel

    # Visuals -----------------------------------------------------------------

    def material(self, node: Node) -> tuple[object, dict, str]:
        comp, data = node.comps["MeshRenderer"]
        mat = R.resolve(comp, data["m_Materials"][0])
        shader = R.resolve(mat, tree(mat)["m_Shader"])
        return mat, tree(mat), tree(shader)["m_ParsedForm"]["m_Name"]

    def sprite(self, key: str, node: Node, card: dict | None, allow_disabled: bool = False) -> str | None:
        _, sm = node.comps["SpriteSM"]
        _, renderer = node.comps["MeshRenderer"]
        if not renderer["m_Enabled"] and not allow_disabled:
            return None
        mat, mt, shader = self.material(node)
        envs = dict(mt["m_SavedProperties"]["m_TexEnvs"])
        llp, dims = vec(sm["lowerLeftPixel"]), vec(sm["pixelDimensions"])
        width, height, anchor = sm["width"], sm["height"], sm["anchor"]
        anim = None
        if "AnimatedTexture" in node.comps and node.comps["AnimatedTexture"][1]["m_Enabled"]:
            at = node.comps["AnimatedTexture"][1]
            anim = (at["frameRate"], at["frames"], bool(at["useStartLowerPixel"]))
        if card is not None:
            owner, data = card
            tex = R.resolve(owner, data["spriteTexture"])
            tt = tree(tex)
            llp, dims = (0.0, tt["m_Height"]), (tt["m_Width"], tt["m_Height"])
            rect = data["spriteRect"]
            if rect["height"] > 0:
                llp, dims = (rect["x"], rect["y"]), (rect["width"], rect["height"])
            rate = data["spriteAnimRateFramesWidth"]
            anim = (rate["x"], int(rate["y"]), False) if rate["x"] > 0 else None
            if data["spriteSize"]["x"] > 0:
                width, height = data["spriteSize"]["x"], data["spriteSize"]["y"]
        else:
            tex = R.resolve(mat, envs["_MainTex"]["m_Texture"])
        image = tex.read().image.convert("RGBA")
        ax, ay = ANCHORS[anchor]
        centre = (ax * width, ay * height)
        scroll = (0.0, 0.0)
        if shader in ("Custom/ScrollingMultiplyTransparent", "Unlit/TransparentScrolling"):
            scroll = vec(envs["_MainTex"]["m_Offset"])
        if shader in ("Custom/ScrollingMultiplyTransparent", "Mobile/Particles/Multiply"):
            image = multiply_to_alpha(image)
        col = sm.get("color")
        if col and any(col[ch] < 0.999 for ch in ("r", "g", "b")):
            arr_img = np.asarray(image, dtype=np.float32)
            arr_img[..., 0] *= col["r"]
            arr_img[..., 1] *= col["g"]
            arr_img[..., 2] *= col["b"]
            image = Image.fromarray(np.clip(arr_img, 0, 255).astype(np.uint8), "RGBA")

        w, h = int(dims[0]), int(dims[1])
        left, top = int(llp[0]), int(llp[1]) - h
        if scroll != (0.0, 0.0):
            # The scroll wraps over the whole texture, so it is kept whole.
            assert abs(left) <= 2 and h == image.height and anim is None
            rel = self.save_image(slug(tree(tex)["m_Name"]), image)
            frames, rate = 1, 0.0
        elif anim is None and (w > image.width or h > image.height):
            # Solid fade quads (`whiteFade`/`blackFade`) stretch a tiny white texture.
            rel = self.save_image(key, image)
            w, h = image.width, image.height
            frames, rate = 1, 0.0
        else:
            cells = anim[1] if anim else 1
            per_row = max(1, image.width // w)
            strip = Image.new("RGBA", (w * cells, h))
            for i in range(cells):
                # `AnimatedTexture.SetFrame`.
                if left:
                    x, y = left + i * w, top
                elif anim and not anim[2]:
                    x, y = (i % per_row) * w, (i // per_row) * h
                else:
                    x, y = (i % per_row) * w, top
                strip.paste(image.crop((x, y, x + w, y + h)), (i * w, 0))
            rel = self.save_image(key, strip)
            frames, rate = cells, anim[0] if anim else 0.0
        return (
            f'Visual::Sprite(BossSprite {{ image: "{rel}", cell: [{w}, {h}], '
            f"size: {arr((width, height))}, centre: {arr(centre)}, "
            f"frames: {frames}, frame_time: {f(rate)}, scroll: {arr(scroll)} }})"
        )

    def flag(self, node: Node) -> str:
        """`Custom/DistortedFlag` with its multiplied `flagShadows` child."""
        mat, mt, _ = self.material(node)
        envs = dict(mt["m_SavedProperties"]["m_TexEnvs"])
        floats = dict(mt["m_SavedProperties"]["m_Floats"])
        flag_tex = R.resolve(mat, envs["_MainTex"]["m_Texture"])
        flag_name = tree(flag_tex)["m_Name"]
        flag_key = "flag_evil" if flag_name == "flagEvil" else slug(flag_name)
        flag = flag_tex.read().image
        bump = R.resolve(mat, envs["_BumpTex"]["m_Texture"]).read().image
        smat, st, _ = self.material(node.children[0])
        senvs = dict(st["m_SavedProperties"]["m_TexEnvs"])
        shade = R.resolve(smat, senvs["_MainTex"]["m_Texture"]).read().image
        tint = dict(st["m_SavedProperties"]["m_Colors"])["_Color"]
        _, sm = node.comps["SpriteSM"]
        _, ssm = node.children[0].comps["SpriteSM"]
        return (
            f'Visual::Flag(BossFlag {{ image: "{self.save_image(flag_key, flag)}", '
            f'normals: "{self.save_image("flag_normals", bump)}", '
            f'shadows: "{self.save_image("flag_shadows", shade)}", '
            f"size: {arr((sm['width'], sm['height']))}, "
            f"distortion: {f(floats['_DistortStr'])}, "
            f"normal_scroll: {f(envs['_BumpTex']['m_Offset']['x'])}, "
            f"shadow_scroll: {f(senvs['_MainTex']['m_Offset']['x'])}, "
            f"shadow_width: {f(vec(ssm['pixelDimensions'])[0] / shade.width)}, "
            f"shadow_light: {f(tint['a'])} }})"
        )

    def lightning(self, key: str, node: Node) -> str:
        """`ForcefieldElectricity`: two pairs of sprites struck at random."""
        comp, data = node.comps["ForcefieldElectricity"]
        bolts = []
        for g, group in enumerate(node.children):
            halves = []
            for half in group.children:
                spr = self.sprite(f"{key}_{slug(half.name)}", half, None)
                body = spr[len("Visual::Sprite(") : -1]
                halves.append(f"({arr(half.pos[:2])}, {body})")
            bolts.append("[" + ", ".join(halves) + "]")
        sounds = [
            f'"{self.save_sound(R.resolve(comp, ref))}"' for ref in data["LightningAudio"]
        ]
        gap = (data["MinTimeBetweenStrikes"], data["MaxTimeBetweenStrikes"])
        return (
            f"Visual::Lightning(BossLightning {{ gap: {arr(gap)}, "
            f"size: {f(data['startSize'])}, "
            f"bolts: &[{', '.join(bolts)}], sounds: &[{', '.join(sounds)}] }})"
        )

    def text(self, key: str, node: Node, tracks: dict, hold: float, text: str) -> str:
        comp, data = node.comps["Text3D"]
        _, mt, shader = self.material(node)
        assert shader == "Custom/3DText" and 0 <= data["Anchor"] <= 8
        props = mt["m_SavedProperties"]
        colours, floats = dict(props["m_Colors"]), dict(props["m_Floats"])
        mat = {
            "colour": vec(colours["_Color"])[:3],
            "shadow": vec(colours["_ShadowCol"])[:3],
            "outline": vec(colours["_OutlineCol"])[:3],
            "light": vec(colours["_LightDir"])[:3],
            "thickness": floats["_Thickness"],
        }
        mesh = LetterSet.of(comp, data).text_mesh(text, data["ScaleOnMerge"], data["Anchor"])
        model = world_matrix(node, tracks, hold)
        rel = f"{REL}/{key}.rgba"
        self.text_jobs.append((rel, *mesh, model, mat))
        stage = node.parent
        while "Text3D" in stage.comps:  # the second line of a subtitle
            stage = stage.parent
        shake = world_matrix(stage, tracks, hold)
        zoom = np.linalg.norm(shake[:3, 0]) * TEXT_FOCAL / (model[2, 3] - TEXT_CAM_Z)
        return f"Visual::Title(BossTitle {{ image: \"{rel}\", @{rel}@, zoom: {f(zoom)} }})"

    # Scenes ------------------------------------------------------------------

    def scene(self, cid: int, name: str, root: Node, clip, card=None, finish_mission: bool = False) -> None:
        is_ending = "IntroCutsceneController" not in root.comps
        if is_ending:
            hold = clip_duration(clip)
            slowdown = 0.0
            slowmo_audio = False
            skip = (
                root.comps["LoadNextCutscene"][1]["delayBeforeSkippable"]
                if "LoadNextCutscene" in root.comps
                else root.comps["SkippableCutsceneControl"][1]["delayBeforeSkippable"]
            )
            auto_end = True
        else:
            _, control = root.comps["IntroCutsceneController"]
            hold = control["FadeoutFrame"]
            slowdown = control["SlowmoLength"]
            slowmo_audio = bool(control["SlowmoAudio"])
            skip = root.comps["SkippableCutsceneControl"][1]["delayBeforeSkippable"]
            auto_end = False
        speed = (
            float(root.comps["ChangeCutsceneSpeed"][1]["NewSpeed"])
            if "ChangeCutsceneSpeed" in root.comps
            else 1.0
        )
        tracks = load_tracks(clip, hold)
        key = slug(name)
        texts = {}
        if card is not None:
            data = card[1]
            texts = {
                "camShake/title": data["heading"],
                "camShake/subtitle": data["subtitle1"],
                "camShake/subtitle/subtitle_2": data["subtitle2"],
            }
            find = root.find
            find("camShake/title").scale = (data["headingScale"],) * 3
            find("camShake/subtitle").scale = (data["subtitleScale"],) * 3
            find("camShake/subtitle/subtitle_2").active = bool(data["subtitle2"])

        nodes: list[str] = []
        sounds: list[str] = []

        def sound(clip_obj, src: dict, at: float, vol_override: float | None = None) -> None:
            slow = src is root.comps.get("AudioSource", (None, None))[1]
            vol = vol_override if vol_override is not None else src["m_Volume"]
            sounds.append(
                f'BossSound {{ clip: "{self.save_sound(clip_obj)}", '
                f"volume: {f(vol)}, at: {f(at)}, "
                f"looped: {str(bool(src['Loop'])).lower()}, "
                f"slowed: {str(bool(slow and slowmo_audio)).lower()} }}"
            )

        if "AudioSource" in root.comps:
            comp, src = root.comps["AudioSource"]
            fanfare = (
                R.resolve(card[0], card[1]["introFanfare"])
                if card is not None
                else R.resolve(comp, src["m_audioClip"])
            )
            if fanfare is not None:
                sound(fanfare, src, 0.0)

        def visit(node: Node, parent: int | None) -> None:
            tr = tracks.get(node.path, {})
            steps = tr.get("active")
            enabled_steps = tr.get("enabled")
            if not node.active and not (steps and any(on for _, on in steps)):
                return
            if "AudioSource" in node.comps and "ForcefieldElectricity" not in node.comps:
                comp, src = node.comps["AudioSource"]
                bark = (
                    R.resolve(card[0], card[1]["bark"])
                    if card is not None
                    else R.resolve(comp, src["m_audioClip"])
                )
                at = next((t for t, on in steps if on), 0.0) if steps else 0.0
                vol_curve = tr.get("volume")
                vol_override = None
                if vol_curve:
                    peak = max(k["value"] for k in vol_curve)
                    if peak > 0.0:
                        vol_override = peak
                if bark is not None:
                    sound(bark, src, at, vol_override)
                return
            if "Camera" in node.comps:
                return
            if "Canvas" in node.comps:
                # Screen-space subtitle Canvas: flatten transform so Text children position cleanly.
                index = len(nodes)
                fields = [f"parent: Some({parent})"] if parent is not None else []
                fields.append("..BossNode::EMPTY")
                nodes.append(f"// {node.path}\nBossNode {{ {', '.join(fields)} }}")
                for child in node.children:
                    visit(child, index)
                return
            visual, children = "Visual::None", node.children
            nkey = f"{key}_{slug(node.path.split('camShake/')[-1])}"
            pos, rot, scale = node.pos, node.rot, node.scale
            rest_color = (1.0, 1.0, 1.0, 1.0)
            if "Text" in node.comps and "LocalisedText" in node.comps:
                subtitle_text = node.comps["Text"][1].get("m_Text", "")
                if subtitle_text:
                    sub_img = render_subtitle(subtitle_text)
                    rel = self.save_image(nkey, sub_img)
                    sw, sh = 1.45, 1.45 * sub_img.height / sub_img.width
                    visual = (
                        f'Visual::Sprite(BossSprite {{ image: "{rel}", '
                        f"cell: [{sub_img.width}, {sub_img.height}], "
                        f"size: {arr((sw, sh))}, centre: [0.0, 0.0], "
                        f"frames: 1, frame_time: 0.0, scroll: [0.0, 0.0] }})"
                    )
                    # Parented under `camShake` (world z ≈ 9.0); local z = -1.6 places subtitles at
                    # world z ≈ 7.4 (above art/letterbox at z ≥ 8.8, below root `blackFade` at z = 7.0).
                    pos, rot, scale = (0.0, -0.36, -1.6), (0.0, 0.0, 0.0, 1.0), (1.0, 1.0, 1.0)
                    children = []
            elif "Text3D" in node.comps:
                text = texts.get(node.path, node.comps["Text3D"][1]["TextString"])
                if text:
                    visual = self.text(nkey, node, tracks, hold, text)
            elif "ForcefieldElectricity" in node.comps:
                visual, children = self.lightning(nkey, node), []
            elif "SpriteSM" in node.comps:
                _, sm = node.comps["SpriteSM"]
                c = sm.get("color", {})
                rest_color = (
                    float(c.get("r", 1.0)),
                    float(c.get("g", 1.0)),
                    float(c.get("b", 1.0)),
                    float(c.get("a", 1.0)),
                )
                if self.material(node)[2] == "Custom/DistortedFlag":
                    visual, children = self.flag(node), node.children[1:]
                else:
                    figure = card if node.path == "camShake/figure" else None
                    visual = self.sprite(nkey, node, figure, allow_disabled=bool(enabled_steps)) or visual
            # Merge `m_Enabled` steps (e.g. `blackFade.m_Enabled`) into `active_keys`.
            merged_steps = steps or enabled_steps
            # Only what differs from `BossNode::EMPTY`.
            fields = [f"visual: {visual}"] if visual != "Visual::None" else []
            if parent is not None:
                fields.insert(0, f"parent: Some({parent})")
            for kind, value, rest in (
                ("pos", pos, (0, 0, 0)),
                ("rot", rot, (0, 0, 0, 1)),
                ("scale", scale, (1, 1, 1)),
            ):
                keys = tr.get(kind, [])
                if len(keys) == 1:
                    value, keys = keys[0][1], []
                if arr(value) != arr(rest) and not keys:
                    fields.append(f"{kind}: {arr(value)}")
                if keys:
                    items = ", ".join(f"({f(t)}, {arr(v)})" for t, v in keys)
                    fields.append(f"{kind}_keys: &[{items}]")
            color_keys = (
                linearise_color(tr["color_raw"], rest_color, hold) if "color_raw" in tr else []
            )
            if len(color_keys) == 1:
                rest_color, color_keys = color_keys[0][1], []
            if arr(rest_color) != arr((1, 1, 1, 1)) and not color_keys:
                fields.append(f"color: {arr(rest_color)}")
            if color_keys:
                items = ", ".join(f"({f(t)}, {arr(v)})" for t, v in color_keys)
                fields.append(f"color_keys: &[{items}]")
            if merged_steps and not all(on for _, on in merged_steps):
                items = ", ".join(f"({f(t)}, {str(on).lower()})" for t, on in merged_steps)
                fields.append(f"active_keys: &[{items}]")
            fields.append("..BossNode::EMPTY")
            index = len(nodes)
            nodes.append(f"// {node.path}\nBossNode {{ {', '.join(fields)} }}")
            for child in children:
                visit(child, index)

        for child in root.children:
            visit(child, None)
        _, cut = root.comps["Cutscene"]
        finish_campaign = (
            "CutsceneFinishCampaign" in root.comps
            and bool(root.comps["CutsceneFinishCampaign"][1].get("m_Enabled", 1))
        )
        self.scenes.append(
            {
                "id": cid,
                "name": name,
                "hold": hold,
                "slowdown": slowdown,
                "speed": speed,
                "skip": skip,
                "pause": bool(cut["pauseGameplayMusic"]),
                "auto_end": auto_end,
                "finish_mission": finish_mission or finish_campaign,
                "nodes": nodes,
                "sounds": sounds,
            }
        )
        print(f"  {cid} {name}: {len(nodes)} nodes, {len(sounds)} sounds")

    def write(self) -> None:
        placed: dict[str, str] = {}
        with ProcessPoolExecutor() as pool:
            for rel, img, size, centre in pool.map(bake_text, self.text_jobs):
                save_rgba(rel, img)
                placed[rel] = f"size: {arr(size)}, centre: {arr(centre)}"
        lines = [
            "//! Generated by `scripts/extract_boss_cutscenes.py`. Do not edit by hand.",
            "",
            "use crate::boss_cutscene::{",
            "    BossCutscene, BossFlag, BossLightning, BossNode, BossSound, BossSprite, BossTitle, Visual,",
            "};",
            "",
            "pub const BOSS_CUTSCENES: &[BossCutscene] = &[",
        ]
        for s in sorted(self.scenes, key=lambda s: s["id"]):
            lines += [
                f"// {s['name']}",
                f"BossCutscene {{ id: {s['id']}, hold_at: {f(s['hold'])}, "
                f"slowdown: {f(s['slowdown'])}, speed: {f(s['speed'])}, "
                f"skip_after: {f(s['skip'])}, "
                f"pause_music: {str(s['pause']).lower()}, "
                f"auto_end: {str(s['auto_end']).lower()}, "
                f"finish_mission: {str(s['finish_mission']).lower()}, nodes: &[",
                *(n + "," for n in s["nodes"]),
                "], sounds: &[",
                *(n + "," for n in s["sounds"]),
                "] },",
            ]
        lines += ["];", ""]
        text = "\n".join(lines)
        text = re.sub(r"@([^@]+)@", lambda m: placed[m.group(1)], text)
        RS_OUT.write_text(text)
        subprocess.run(["rustfmt", "--edition", "2024", str(RS_OUT)], check=True)
        print(f"Wrote {RS_OUT} ({len(self.scenes)} cutscenes, {len(placed)} titles)")


def multiply_to_alpha(img: Image.Image) -> Image.Image:
    """A black-and-white texture drawn by a multiply shader, as black with alpha."""
    lum = np.asarray(img.convert("L"))
    rgba = np.zeros((*lum.shape, 4), dtype=np.uint8)
    rgba[..., 3] = 255 - lum
    return Image.fromarray(rgba, "RGBA")


def main() -> None:
    clips: dict[tuple[str, str], object] = {}
    datas: dict[str, object] = {}
    roots: dict[str, object] = {}
    wanted = set(CARDS.values())
    all_scenes = set(SCENES.values()) | {name for name, _ in ENDING_SCENES.values()}
    for obj in R.env.objects:
        kind, file = obj.type.name, obj.assets_file.name
        if kind == "MonoBehaviour":
            try:
                name = obj.peek_name()
            except Exception:
                continue
            if name in wanted:
                datas[name] = obj
        elif kind == "GameObject":
            scene = file.removeprefix("BuildPlayer-")
            name = obj.peek_name()
            if scene in all_scenes and name == "CutsceneCamera":
                roots[scene] = obj
            elif file == "BuildPlayer-Graveyard" and name == "BossIntroRoot":
                roots["BossIntroRoot"] = obj

    b = Builder()
    for cid, name in CARDS.items():
        owner = datas[name]
        data = tree(owner)
        # Rebuilt per card: `scene` writes the scales and texts of the card into it.
        camera = Node(roots["BossIntroRoot"], None, "").children[0]
        comp, transform = camera.comps["Transform"]
        root = Node(R.resolve(comp, transform["m_GameObject"]), None, "")
        b.scene(cid, name, root, R.resolve(owner, data["animClip"]), (owner, data))
    for cid, name in SCENES.items():
        root = Node(roots[name], None, "")
        comp, anim = root.comps["Animation"]
        b.scene(cid, name, root, R.resolve(comp, anim["m_Animation"]))
    for cid, (name, finish_mission) in ENDING_SCENES.items():
        root = Node(roots[name], None, "")
        comp, anim = root.comps["Animation"]
        b.scene(cid, name, root, R.resolve(comp, anim["m_Animation"]), finish_mission=finish_mission)
    b.write()


if __name__ == "__main__":
    main()
