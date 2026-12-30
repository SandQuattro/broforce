#!/usr/bin/env python3
"""
Extracts the globe of the world map (scene `WorldMap3D`) from the user's locally
installed Broforce.app: meshes, textures and collision into `assets/local/map/`
(gitignored), and the table of materials, pieces and territories into
`src/assets/world_map.rs`.

Meshes that never move by themselves are merged per (group, material) in world
space. All numbers stay in Unity's left-handed space; the camera of the port
mirrors the picture.

Mesh file: `BMSH`, u32 vertices, u32 indices, then per vertex position, normal
(3 f32 each), uv, uv of the lightmap (2 f32 each; -1 without one) and 4 f32: the
colour, or the tangent of the water; then the indices (u32).

Clip file: u32 parts of the figure, u32 frames (60 in a second), then for each
frame and each part its place (3 f32) and its rotation (4 f32).

Usage:
    uv run --with UnityPy --with Pillow --with scipy python3 \
        scripts/extract_world_map.py
"""

from __future__ import annotations

import io
import itertools
import re
import struct
import sys
from pathlib import Path

import UnityPy
from scipy.spatial import ConvexHull
from UnityPy.helpers.MeshHelper import MeshHandler

sys.path.insert(0, str(Path(__file__).resolve().parent))
import extract_level1_prefabs as E  # noqa: E402
import world_particles  # noqa: E402
from world_particles import floats, number  # noqa: E402

R = E.R
OUT = E.OUT / "map"
RS_OUT = E.ROOT / "src" / "assets" / "world_map.rs"
SCENE = R.by_file["buildplayer-worldmap3d"]
RESOURCES = E.STREAMING.parent / "resources.assets"

# The territories of `CAMPAIGN_MISSIONS`: name of the object, variant of
# `level::Territory`.
TERRITORIES = [
    ("vietnamTerrain", "Vietnam"),
    ("cambodiaTerrain", "Cambodia"),
    ("indonesiaTerrain", "Indonesia"),
    ("hongkongTerrain", "HongKong"),
    ("indiaTerrain", "India"),
    ("philippinesTerrain", "Philippines"),
    ("southKoreaTerrain", "SouthKorea"),
    ("newGuineaTerrain", "NewGuinea"),
    ("kazakhstanTerrain", "Kazakhstan"),
    ("ukraineTerrain", "Ukraine"),
    ("panamaTerrain", "Panama"),
    ("congoTerrain", "Congo"),
    ("hawaiiTerrain", "Hawaii"),
    ("amazonTerrain", "Amazon"),
    ("hellTerrain", "America"),
    ("usaTerrain", "WhiteHouse"),
    ("ammoChallengeTerrain", "CovertAmmo"),
    ("dashChallengeTerrain", "CovertDash"),
    ("macbroverChallengeTerrain", "CovertMacBrover"),
    ("mechChallengeTerrain", "CovertMech"),
    ("timebroChallengeTerrain", "CovertTimeBro"),
    ("ellenChallengeTerrain", "CovertAlien"),
    ("chinaEastTerrainMuscle", "MuscleTemple1"),
    ("australiaTerrainMuscle", "MuscleTemple2"),
    ("afghanistanTerrainMuscle", "MuscleTemple3"),
    ("chileTerrainMuscle", "MuscleTemple4"),
]
# Story territories without a level in the port, except the White House, which
# waits for Hell and not for a turn.
MISSING: list[str] = []

# The figures that move by clips: the mesh, the paths of the moving parts, and
# the names of the clips.
FIGURES = {
    "standardMookModel": ("mook", [""], {"mookBounce": "bounce", "mookDive": "dive"}),
    "xenoModel": (
        "xeno", ["", "xenoTail"], {"xenoBounce": "bounce", "xenoDive": "dive"}
    ),
    "seagull1": (
        "gull", ["seagullWingL", "seagullWingR"],
        {"seagullFlap": "flap", "seagullGlide": "glide"},
    ),
}
# The sounds with variants: whose they are, and the field of the script.
CRIES = {
    "mook_huh": ("standardMookModel", "HuhClips"),
    "xeno_huh": ("xenoModel", "HuhClips"),
    "gull_wings": ("seagull1", "effortSounds"),
    "gull_squawk": ("seagull1", "squawkSounds"),
    "gull_splat": ("seagull1", "splatSounds"),
    "zap": ("HellPortal", "zapClips"),
}
# The parts of `HellPortal` that have meshes.
PORTAL = {
    "absorbTendrils": "tendrils",
    "portalBackground": "background",
    "hemisphere": "glow",
    "absorbPenta": "pentagram",
    "shockwave": "ring",
}
LIMBS = {"xenoTail": "tail", "seagullWingL": "wing_l", "seagullWingR": "wing_r"}

Matrix = list[list[float]]


def trs(t: dict) -> Matrix:
    p, q, s = t["m_LocalPosition"], t["m_LocalRotation"], t["m_LocalScale"]
    x, y, z, w = q["x"], q["y"], q["z"], q["w"]
    r = [
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ]
    return [
        [r[i][0] * s["x"], r[i][1] * s["y"], r[i][2] * s["z"], p["xyz"[i]]]
        for i in range(3)
    ]


def mul(a: Matrix, b: Matrix) -> Matrix:
    return [
        [
            sum(a[i][k] * b[k][j] for k in range(3)) + (a[i][3] if j == 3 else 0.0)
            for j in range(4)
        ]
        for i in range(3)
    ]


def point(m: Matrix, v) -> tuple[float, float, float]:
    return tuple(r[0] * v[0] + r[1] * v[1] + r[2] * v[2] + r[3] for r in m)


def normal(m: Matrix, v) -> tuple[float, float, float]:
    """The scales of the scene are uniform, so the matrix itself turns normals."""
    n = [r[0] * v[0] + r[1] * v[1] + r[2] * v[2] for r in m]
    size = sum(x * x for x in n) ** 0.5 or 1.0
    return tuple(x / size for x in n)


IDENTITY: Matrix = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]


class Node:
    """A GameObject with its components and its place in the world."""

    def __init__(self, transform, parent: Node | None) -> None:
        tree = transform.read_typetree()
        self.transform = transform
        self.go = R.resolve(transform, tree["m_GameObject"])
        self.tree = self.go.read_typetree()
        self.name: str = self.tree["m_Name"]
        self.parent = parent
        self.world = mul(parent.world, trs(tree)) if parent else trs(tree)
        self.is_active = bool(self.tree["m_IsActive"]) and (
            parent is None or parent.is_active
        )
        self.components = E.go_components(self.go)
        self.children = [
            Node(R.resolve(transform, c), self) for c in tree["m_Children"]
        ]

    def of(self, kind: str):
        return next((c for c in self.components if c.type.name == kind), None)

    def script(self, name: str) -> dict | None:
        for c in self.components:
            if c.type.name == "MonoBehaviour":
                tree = c.read_typetree()
                script = R.resolve(c, tree["m_Script"])
                if script and script.read().m_ClassName == name:
                    return tree
        return None

    def walk(self):
        yield self
        for child in self.children:
            yield from child.walk()

    def place(self) -> tuple[float, float, float]:
        return tuple(r[3] for r in self.world)


_meshes: dict = {}


def mesh_of(owner, pptr):
    obj = R.resolve(owner, pptr)
    if obj is None or obj.type.name != "Mesh":
        return None
    key = (obj.assets_file.name, obj.path_id)
    if key not in _meshes:
        handler = MeshHandler(obj.read())
        handler.process()
        _meshes[key] = (handler, handler.get_triangles())
    return _meshes[key]


class Merged:
    """The vertices of all meshes with one material in one group."""

    def __init__(self) -> None:
        self.vertices: list[bytes] = []
        self.indices: list[int] = []

    def add(
        self, handler, triangles, world: Matrix, lightmap: dict | None, is_water=False
    ) -> None:
        known: dict[int, int] = {}
        uv1 = handler.m_UV1 or handler.m_UV0
        for triangle in triangles:
            for i in triangle:
                if i not in known:
                    known[i] = len(self.vertices)
                    # Meshes without light have no normals.
                    up = handler.m_Normals[i][:3] if handler.m_Normals else (0, 0, 1)
                    light = (-1.0, -1.0)
                    if lightmap:
                        light = (
                            uv1[i][0] * lightmap["x"] + lightmap["z"],
                            uv1[i][1] * lightmap["y"] + lightmap["w"],
                        )
                    extra = (1.0, 1.0, 1.0, 1.0)
                    if is_water:
                        tangent = handler.m_Tangents[i]
                        extra = (*normal(world, tangent[:3]), tangent[3])
                    elif handler.m_Colors:
                        extra = tuple(c / 255 for c in handler.m_Colors[i])
                    self.vertices.append(
                        struct.pack(
                            "<14f",
                            *point(world, handler.m_Vertices[i][:3]),
                            *normal(world, up),
                            *handler.m_UV0[i][:2],
                            *light,
                            *extra,
                        )
                    )
                self.indices.append(known[i])

    def save(self, path: Path) -> None:
        path.write_bytes(
            b"BMSH"
            + struct.pack("<II", len(self.vertices), len(self.indices))
            + b"".join(self.vertices)
            + struct.pack(f"<{len(self.indices)}I", *self.indices)
        )


def value_at(keys: list[dict], time: float) -> list[float]:
    """A curve of Unity: a Hermite spline for each number."""
    after = next((i for i, k in enumerate(keys) if k["time"] >= time), len(keys))
    if after in (0, len(keys)):
        return list(keys[min(after, len(keys) - 1)]["value"].values())
    a, b = keys[after - 1], keys[after]
    span = b["time"] - a["time"]
    t = (time - a["time"]) / span
    return [
        (2 * t**3 - 3 * t**2 + 1) * a["value"][c]
        + (t**3 - 2 * t**2 + t) * span * a["outSlope"][c]
        + (3 * t**2 - 2 * t**3) * b["value"][c]
        + (t**3 - t**2) * span * b["inSlope"][c]
        for c in a["value"]
    ]


def save_clip(clip, parts: list[str], nodes: list[Node], path: Path) -> None:
    """The poses of the parts; what the clip leaves alone stays as in the scene."""
    tree = clip.read_typetree()
    curves = {
        (kind, c["path"]): c["curve"]["m_Curve"]
        for kind in ("m_PositionCurves", "m_RotationCurves")
        for c in tree[kind]
    }
    if tree["m_ScaleCurves"] or tree["m_CompressedRotationCurves"]:
        raise SystemExit(f"{path.stem} has curves that the port does not know")
    length = max(keys[-1]["time"] for keys in curves.values())
    frames = round(length * 60) + 1
    data = struct.pack("<II", len(parts), frames)
    for frame in range(frames):
        for part, node in zip(parts, nodes):
            still = node.transform.read_typetree()
            for kind, field in (
                ("m_PositionCurves", "m_LocalPosition"),
                ("m_RotationCurves", "m_LocalRotation"),
            ):
                keys = curves.get((kind, part))
                pose = (
                    value_at(keys, frame / 60) if keys else list(still[field].values())
                )
                data += struct.pack(f"<{len(pose)}f", *pose)
    path.write_bytes(data)
    print(f"{path.stem:>20} {frames:6} frames")


def surface(node: Node) -> list[tuple[float, float, float]]:
    """The corners of the triangles of a collider."""
    if holder := node.of("MeshCollider"):
        handler, parts = mesh_of(holder, holder.read_typetree()["m_Mesh"])
        faces = [i for part in parts for face in part for i in face]
        return [point(node.world, handler.m_Vertices[i][:3]) for i in faces]
    box = node.of("BoxCollider").read_typetree()
    centre, size = box["m_Center"], box["m_Size"]
    corners = [
        point(node.world, [centre[k] + s * size[k] / 2 for k, s in zip("xyz", signs)])
        for signs in itertools.product((-1, 1), repeat=3)
    ]
    return [corners[i] for face in ConvexHull(corners).simplices for i in face]


def emitters(nodes: list[Node], materials: Materials) -> list[str]:
    """The emitters of the particles of the map."""

    def line(node: Node | None) -> list[Node]:
        return [node, *line(node.parent)] if node else []

    def placed(node: Node) -> tuple:
        """Its place, rotation, and scale, seen from its holder or the globe."""
        holder = next((n for n in line(node) if n.name in world_particles.HOLDERS), None)
        turn, scale = rotation(node.world)
        if holder is None:
            return node, node.place(), turn, scale
        size = rotation(holder.world)[1]
        way = [a - b for a, b in zip(node.place(), holder.place())]
        # The axes of the holder, without its scale.
        axes = [[holder.world[i][j] / size for i in range(3)] + [0.0] for j in range(3)]
        return node, point(axes, way), rotation(mul(axes, node.world))[0], scale

    rows = []
    for name, (own, *owners) in world_particles.SYSTEMS.items():
        found = [
            node for node in nodes
            if re.sub(r" \(\d\)$", "", node.name) == own
            and node.of("ParticleSystem")
            and (ancestors := {n.name for n in line(node)})
            and all(
                bool(set(o) & ancestors) if isinstance(o, tuple) else o in ancestors
                for o in owners
            )
        ]
        rows.append(world_particles.system(name, list(map(placed, found)), materials))
    spawner = next(n for n in nodes if n.script("SpriteSpawner"))
    prefab = R.resolve(
        spawner.of("MonoBehaviour"), spawner.script("SpriteSpawner")["spritePrefab"]
    )
    root = next(c for c in E.go_components(prefab) if c.type.name == "Transform")
    sprite = next(n for n in Node(root, None).walk() if n.script("SpriteSM"))
    rows.append(world_particles.ripples(sprite, "AnimatedTexture", materials))
    blood = next(n for n in nodes if n.name == "BloodParticles")
    rows.append(world_particles.blood(blood, materials))
    return rows


def slug(name: str) -> str:
    return re.sub(r"[^a-z0-9]+", "_", name.lower()).strip("_")


class Materials:
    """The materials of the pieces, and their textures."""

    def __init__(self) -> None:
        self.trees: dict[str, dict] = {}
        self.textures: dict[str, object] = {}

    def add(self, owner, pptr) -> str | None:
        obj = R.resolve(owner, pptr)
        if obj is None or obj.type.name != "Material":
            return None
        tree = obj.read_typetree()
        name = tree["m_Name"]
        if name not in self.trees:
            shader = R.resolve(obj, tree["m_Shader"])
            saved = tree["m_SavedProperties"]
            images = {}
            for key, env in saved["m_TexEnvs"]:
                texture = R.resolve(obj, env["m_Texture"])
                if texture:
                    s, o = env["m_Scale"], env["m_Offset"]
                    file = slug(texture.read().m_Name)
                    self.textures[file] = texture
                    images[key] = (file, (s["x"], s["y"], o["x"], o["y"]))
            self.trees[name] = {
                "shader": shader.read_typetree()["m_ParsedForm"]["m_Name"],
                "floats": dict(saved["m_Floats"]),
                "colours": {k: tuple(v.values()) for k, v in saved["m_Colors"]},
                "images": images,
            }
        return name


def save_image(image, path: Path) -> None:
    image = image.convert("RGBA")
    path.write_bytes(
        b"BRGA" + struct.pack("<II", *image.size) + image.tobytes()
    )


def strings() -> dict[str, str]:
    """The English texts of the original (`StringLanguageBank`)."""
    env = UnityPy.load(str(RESOURCES))
    mark = b"save them!"
    for obj in env.objects:
        raw = obj.get_raw_data() if obj.type.name == "MonoBehaviour" else b""
        if b"WORLD_DESCRIPT_VIETNAM" not in raw or mark not in raw:
            continue
        found = {}
        # Pairs of strings: the length, the bytes, zeros up to a multiple of four.
        texts = rb"WORLD_(?:DESCRIPT|COLOR)_|THREAT_LEVEL|(?:TERROR|INFESTATION|DOOM)_METER"
        for match in re.finditer(texts, raw):
            size = struct.unpack_from("<I", raw, match.start() - 4)[0]
            key = raw[match.start() : match.start() + size].decode()
            at = match.start() + size + -size % 4
            size = struct.unpack_from("<I", raw, at)[0]
            found[key] = raw[at + 4 : at + 4 + size].decode()
        return found
    raise SystemExit("English texts not found")


def rust_str(text: str) -> str:
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def lit(m: dict) -> str:
    colours, numbers = m["colours"], m["floats"]
    rgb = lambda key: colours.get(key, (0, 0, 0, 0))[:3]
    return (
        "Lit {"
        f" colour: {floats(rgb('_Color'))}, shadow: {floats(rgb('_Shadow'))},"
        f" cast: {floats(rgb('_CastCol'))},"
        f" rim: {floats((*rgb('_FresCol'), numbers['_FresPow']))},"
        f" shine: {floats((*rgb('_SpecCol'), numbers.get('_SpecPow', 1.0)))},"
        f" sways: {str('Tree' in m['shader']).lower()},"
        f" cut: {floats([numbers.get('_AlphaTest', 0.0)])[1:-1]} }}"
    )


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    roots = []
    for obj in SCENE.values():
        if obj.type.name in ("Transform", "RectTransform"):
            if obj.read_typetree()["m_Father"]["m_PathID"] == 0:
                roots.append(Node(obj, None))
    nodes = [n for root in roots for n in root.walk()]
    by_go = {n.go.path_id: n for n in nodes}
    by_transform = {n.transform.path_id: n for n in nodes}
    by_component = {c.path_id: n for n in nodes for c in n.components}
    story = dict(TERRITORIES)

    # Which group a part of the scene belongs to; None: not a part of the globe.
    groups: dict[int, str | None] = {}
    territories = []
    for node in nodes:
        t = node.script("WorldTerritory3D")
        if t is None:
            continue

        def ref(key: str, t: dict = t) -> Node | None:
            pid = t[key]["m_PathID"]
            return by_go.get(pid) or by_transform.get(pid) or by_component.get(pid)

        name = slug(story[node.name]) if node.name in story else None
        for key, kind in (
            ("Outline", "outline"),
            ("alienProps", "alien"),
            ("burningProps", "burning"),
            ("normalProps", "normal"),
            ("WorldTerrain", "land"),
        ):
            part = ref(key)
            if part and (name or kind not in ("normal", "land")):
                groups[part.go.path_id] = f"{name}_{kind}" if name else None
        for key in ("icon", "flagPole", "terroristMapPiece", "hellPortal"):
            part = ref(key)
            if part:
                groups[part.go.path_id] = None
        if t["properties"]["isSecret"]:
            sparks = ref("burningParticleParent")
            if sparks:
                groups[sparks.go.path_id] = f"{name}_secret" if name else None
        if name:
            territories.append((node, t, ref))

    materials = Materials()
    pieces: dict[tuple[str, str], Merged] = {}

    def collect(node: Node, group: str | None) -> None:
        group = groups.get(node.go.path_id, group)
        if group is None:
            return
        # The pieces of a state of a territory are hidden at the start.
        if group == "world" and not node.is_active:
            return
        renderer, holder = node.of("MeshRenderer"), node.of("MeshFilter")
        if renderer and holder and not node.script("SpriteSM"):
            r = renderer.read_typetree()
            mesh = mesh_of(holder, holder.read_typetree()["m_Mesh"])
            if mesh and r["m_Enabled"]:
                handler, triangles = mesh
                batch = r["m_StaticBatchInfo"]
                is_batched = batch["subMeshCount"] > 0
                lightmap = None
                if r["m_LightmapIndex"] == 0:
                    lightmap = r["m_LightmapTilingOffset"]
                    if is_batched:
                        # Static batching has put the rectangle into the mesh.
                        lightmap = {"x": 1.0, "y": 1.0, "z": 0.0, "w": 0.0}
                world = IDENTITY if is_batched else node.world
                first = batch["firstSubMesh"] if is_batched else 0
                for i, pptr in enumerate(r["m_Materials"]):
                    material = materials.add(renderer, pptr)
                    if material and first + i < len(triangles):
                        merged = pieces.setdefault((group, material), Merged())
                        merged.add(
                            handler, triangles[first + i], world, lightmap,
                            is_water=material == "water",
                        )
        for child in node.children:
            collect(child, group)

    art = next(n for n in nodes if n.name == "worldArtRoot")
    collect(art, "world")

    for (group, material), merged in pieces.items():
        merged.save(OUT / f"{group}__{slug(material)}.mesh")
        print(f"{group:>20} {material:<28} {len(merged.vertices):6} vertices")

    # What is moved by code: one mesh in the space of its object.
    def single(name: str, holder: Node, sub: int = 0, uv: dict | None = None) -> None:
        f, r = holder.of("MeshFilter"), holder.of("MeshRenderer")
        handler, triangles = mesh_of(f, f.read_typetree()["m_Mesh"])
        materials.add(r, r.read_typetree()["m_Materials"][sub])
        merged = Merged()
        merged.add(handler, triangles[sub], IDENTITY, uv)
        merged.save(OUT / f"{name}.mesh")
        print(f"{name:>20} {len(merged.vertices):35} vertices")

    find = lambda name: next(n for n in nodes if n.name == name)
    single("helicopter", find("WorldMap_Helicopter"))
    single("main_rotor", find("Helicopter_MainRotor"))
    single("side_rotor", find("Helicopter_SideRotor"))
    pole = find("USFlag")
    single("flag_pole", pole)
    single("flag", pole, 1)
    # The enemies on the ground and the seagulls, with their moving parts.
    for name, (mesh, parts, takes) in FIGURES.items():
        body = find(name)
        single(mesh, body)
        moving = [body] if parts[0] == "" else []
        for part in filter(None, parts):
            limb = next(n for n in body.walk() if n.name == part)
            single(f"{mesh}_{LIMBS[part]}", limb)
            moving.append(limb)
        animation = body.of("Animation")
        for pptr in animation.read_typetree()["m_Animations"]:
            clip = R.resolve(animation, pptr)
            save_clip(clip, parts, moving, OUT / f"{mesh}_{takes[clip.peek_name()]}.clip")
    # The second coordinates of the parts of the portal are not for a lightmap.
    portal = find("HellPortal")
    for node in portal.children:
        if node.name in PORTAL:
            single(
                f"portal_{PORTAL[node.name]}", node,
                uv={"x": 1.0, "y": 1.0, "z": 0.0, "w": 0.0},
            )
    for name in ("Blue Glow", "backGlow", "General"):
        r = find(name).of("MeshRenderer")
        materials.add(r, r.read_typetree()["m_Materials"][0])
    for node, _, ref in territories:
        arrow = next(n for n in ref("icon").walk() if n.name == "Arrow")
        for r in (ref("icon").of("MeshRenderer"), arrow.of("MeshRenderer")):
            materials.add(r, r.read_typetree()["m_Materials"][0])
        t = node.script("WorldTerritory3D")
        owner = next(
            c for c in node.components
            if c.type.name == "MonoBehaviour" and "alienMat" in c.read_typetree()
        )
        for key in (
            "alienMat", "burningMat", "alienTransitionMat", "burningTransitionMat"
        ):
            if t[key]["m_PathID"]:
                materials.add(owner, t[key])

    particles = emitters(nodes, materials)

    # Triangles of the colliders under the helicopter.
    def save_hit(name: str, points: list) -> None:
        (OUT / f"{name}.hit").write_bytes(
            struct.pack("<I", len(points) // 3)
            + b"".join(struct.pack("<3f", *p) for p in points)
        )
        print(f"{name:>20} {len(points) // 3:35} triangles")

    # Convex colliders use their hull; non-convex ones (e.g. Kazakhstan) use mesh triangles.
    def collision(name: str, node: Node) -> None:
        collider = node.of("MeshCollider").read_typetree()
        if not collider["m_Convex"]:
            save_hit(name, surface(node))
            return
        handler, _ = mesh_of(node.of("MeshCollider"), collider["m_Mesh"])
        corners = [point(node.world, v[:3]) for v in handler.m_Vertices]
        save_hit(
            name, [corners[i] for face in ConvexHull(corners).simplices for i in face]
        )

    for node, _, ref in territories:
        collision(slug(story[node.name]), ref("territoryCollision"))
    # Where the helicopter stirs up leaves or dust.
    script = find("Helicopter").script("Helicopter3D")
    for name, key in (("trees", "TreeCollisions"), ("ground", "GroundCollisions")):
        save_hit(
            name,
            [p for pptr in script[key] for p in surface(by_go[pptr["m_PathID"]])],
        )

    lightmaps = next(o for o in SCENE.values() if o.type.name == "LightmapSettings")
    light = R.resolve(
        lightmaps, lightmaps.read_typetree()["m_Lightmaps"][0]["m_Lightmap"]
    )
    save_image(light.read().image, OUT / "lightmap.rgba")
    for file, obj in materials.textures.items():
        if obj.type.name == "Texture2D":
            save_image(obj.read().image, OUT / f"{file}.rgba")
        else:
            save_cube(obj, OUT / f"{file}.rgba")

    sounds = save_sounds(nodes)
    save_words(territories, story)
    write_table(materials, pieces, territories, story, nodes, sounds, particles)


def save_sounds(nodes: list[Node]) -> dict[str, int]:
    """The layers of the music, the engine of the helicopter, the sounds of the
    events, and those that have variants, with their numbers."""
    counts = {}
    music = next(n for n in nodes if n.script("WorldMapMusic"))
    owner = music.of("MonoBehaviour")
    script = music.script("WorldMapMusic")
    engine = next(n for n in nodes if n.name == "Helicopter").of("AudioSource")
    clips = {"engine": (engine, engine.read_typetree()["m_audioClip"])}
    for name in ("worldMap", "jungle", "burning", "city", "alien", "hell", "desert"):
        clips[slug(name)] = (owner, script[f"{name}Clip"])
    for node in nodes:
        for part in node.components:
            t = part.read_typetree() if part.type.name == "MonoBehaviour" else {}
            if "AlienSting" in t:
                clips["infested"] = (part, t["AlienSting"])
                clips["set_on_fire"] = (part, t["BurningSting"])
            elif "generalVoice" in t:
                holder = R.resolve(part, t["generalVoice"])
                voices = holder.read_typetree()["effortSounds"]
                counts["general"] = len(voices)
                for i, voice in enumerate(voices):
                    clips[f"general_{i}"] = (holder, voice)
        for name, file in (
            ("flagDropSound", "flag_drop"), ("fireworksSound", "fireworks"),
            ("buildupAudio", "portal_opens"), ("ambientAudio", "portal"),
        ):
            if node.name == name:
                source = node.of("AudioSource")
                clips[file] = (source, source.read_typetree()["m_audioClip"])
    for name, (figure, key) in CRIES.items():
        node = next(n for n in nodes if n.name == figure)
        owner = next(
            c for c in node.components
            if c.type.name == "MonoBehaviour" and key in c.read_typetree()
        )
        cries = owner.read_typetree()[key]
        if name == "zap":
            # `PlayElectricity` never takes the last one.
            cries = cries[:-1]
        counts[name] = len(cries)
        for i, cry in enumerate(cries):
            clips[f"{name}_{i}"] = (owner, cry)
    for name, (asset, pptr) in clips.items():
        clip = R.resolve(asset, pptr).read()
        wav = next(iter(clip.samples.values()))
        (OUT / f"{name}.wav").write_bytes(wav)
        print(f"{name:>20} {clip.m_Name:<28} {clip.m_Length:.3f} s")
    return counts


def font(name: str, size: int):
    from PIL import ImageFont

    for objects in R.by_file.values():
        for obj in objects.values():
            if obj.type.name == "Font" and obj.peek_name() == name:
                data = bytes(obj.read_typetree()["m_FontData"])
                if data:
                    return ImageFont.truetype(io.BytesIO(data), size)
    raise SystemExit(f"font not found: {name}")


def words(text: str) -> list[tuple[str, tuple[int, int, int], bool]]:
    """The words of a rich text with their colours; the last: leans."""
    colours, slants, found = [(255, 255, 255)], 0, []
    for part in re.split(r"(<[^>]*>|\s+)", text):
        tag = part.lower()
        if tag.startswith("<color=#"):
            code = tag[8:-1]
            code = "".join(c * 2 for c in code) if len(code) == 3 else code
            colours.append(tuple(bytes.fromhex(code)))
        elif tag == "</color>":
            colours.pop()
        elif tag in ("<i>", "</i>"):
            slants += 1 if tag == "<i>" else -1
        elif part:
            found.append((" " if part.isspace() else part, colours[-1], slants > 0))
    return found


def draw_line(image, face, x: float, baseline: float, line) -> None:
    """Letters that lean are sheared by the twelve degrees of FreeType."""
    from PIL import Image, ImageDraw

    for text, colour, leans in line:
        cover = Image.new("L", image.size)
        ImageDraw.Draw(cover).text((x, baseline), text, 255, face, "ls")
        if leans:
            slant = 0.2126
            cover = cover.transform(
                cover.size, Image.Transform.AFFINE,
                (1, slant, -slant * baseline, 0, 1, 0), Image.Resampling.BILINEAR,
            )
        # Neighbours of a letter keep its colour, or its edge would darken.
        letters = Image.new("RGBA", image.size, (*colour, 0))
        letters.putalpha(cover)
        image.alpha_composite(letters)
        x += face.getlength(text)


def save_words(territories, story) -> None:
    """What the general says, the level of threat, and the numbers of the icons,
    as Unity draws them at the sizes of the scene."""
    from PIL import Image

    texts = strings()
    width = lambda face, line: sum(face.getlength(text) for text, _, _ in line)
    blank = lambda w, h: Image.new("RGBA", (w, h), (255, 255, 255, 0))

    def baseline(face, height: int, lines: int = 1) -> float:
        """Of the first of the lines in the middle of the height."""
        return (height - lines * face.font.height) / 2 + face.getmetrics()[0]

    says = font("HUDSONNY_BROFORCE", 42)
    threat = font("HUDSONNY_BROFORCE", 30)
    digits = font("04B_11", 30)
    for node, t, _ in territories:
        name, p = slug(story[node.name]), t["properties"]
        # The rectangle of `Descript`.
        box = blank(1223, 139)
        lines = [[]]
        for word in words(texts[p["localisedCampaignDescriptionKey"]]):
            if width(says, [*lines[-1], word]) > box.width and word[0] != " ":
                lines.append([])
            if lines[-1] or word[0] != " ":
                lines[-1].append(word)
        y = baseline(says, box.height, len(lines))
        for i, line in enumerate(lines):
            draw_line(box, says, 0, y + i * says.font.height, line)
        save_image(box, OUT / f"says_{name}.rgba")

        # The level ends half a unit left of the middle, its name begins half a
        # unit right of it. `GeneralUI.Show` hides the threat line when `threatKey`
        # is empty (e.g. `usaTerrain`).
        box = blank(600, 48)
        if p["localisedThreatKey"]:
            level = words(texts["THREAT_LEVEL"])
            half_unit = 0.5 * 30 / 2.1
            y = baseline(threat, box.height)
            left = box.width / 2 - half_unit - width(threat, level)
            draw_line(box, threat, left, y, level)
            colour = words(texts[p["localisedThreatKey"]])
            draw_line(box, threat, box.width / 2 + half_unit, y, colour)
        save_image(box, OUT / f"threat_{name}.rgba")

        box = blank(64, 40)
        number = words(str(p["terroristLevel"]))
        left = (box.width - width(digits, number)) / 2
        draw_line(box, digits, left, baseline(digits, box.height), number)
        save_image(box, OUT / f"level_{name}.rgba")

    for name in ("terror", "infestation", "doom"):
        box = blank(480, 48)
        title = words(texts[f"{name.upper()}_METER"])
        draw_line(box, digits, 0, baseline(digits, box.height), title)
        save_image(box, OUT / f"meter_{name}.rgba")


def save_cube(obj, path: Path) -> None:
    """The six faces of a cube map, one under the other (+x -x +y -y +z -z)."""
    from PIL import Image
    from UnityPy.export.Texture2DConverter import parse_image_data

    data = obj.read()
    raw = bytes(data.image_data) or E.UnityPy.helpers.ResourceReader.get_resource_data(
        data.m_StreamData.path, obj.assets_file, data.m_StreamData.offset,
        data.m_StreamData.size,
    )
    size = len(raw) // 6
    w, h = data.m_Width, data.m_Height
    faces = Image.new("RGBA", (w, h * 6))
    for i in range(6):
        face = parse_image_data(
            raw[i * size : (i + 1) * size], w, h, data.m_TextureFormat,
            obj.assets_file.unity_version, obj.assets_file.target_platform,
            None, False,
        )
        faces.paste(face.convert("RGBA"), (0, h * i))
    save_image(faces, path)


def write_table(
    materials, pieces, territories, story, nodes, sounds, particles
) -> None:
    lines = [
        "// Generated by scripts/extract_world_map.py from the user's locally",
        "// installed Broforce.app. Do not edit by hand.",
        "",
        "use crate::level::Territory;",
        "",
        "/// `Custom/Fake3D` and its variants.",
        "#[derive(Debug, Clone, Copy, PartialEq)]",
        "pub struct Lit {",
        "    pub name: &'static str,",
        "    pub texture: &'static str,",
        "    /// `_Color` and `_Shadow`: the lit side and the dark one.",
        "    pub colour: [f32; 3],",
        "    pub shadow: [f32; 3],",
        "    /// `_CastCol`: what a shadow leaves.",
        "    pub cast: [f32; 3],",
        "    /// `_FresCol`, `_FresPow`.",
        "    pub rim: [f32; 4],",
        "    /// `_SpecCol`, `_SpecPow`.",
        "    pub shine: [f32; 4],",
        "    /// `Fake3DTree`: moves in the wind.",
        "    pub sways: bool,",
        "    /// `_AlphaTest`.",
        "    pub cut: f32,",
        "}",
        "",
        "pub const LIT: &[Lit] = &[",
    ]
    for name, m in sorted(materials.trees.items()):
        if "Fake3D" in m["shader"] or "TransparentGrass" in m["shader"]:
            body = lit(m)[len("Lit {") :]
            texture = m["images"]["_MainTex"][0]
            lines.append(
                f"    Lit {{ name: {rust_str(slug(name))}, "
                f"texture: {rust_str(texture)},{body},"
            )
    lines += [
        "];",
        "",
        "/// A mesh of the globe in world space: the group and the material.",
        "/// The file is `<group>__<material>.mesh`.",
        "pub const PIECES: &[(&str, &str)] = &[",
    ]
    lines += [
        f"    ({rust_str(g)}, {rust_str(slug(m))})," for g, m in sorted(pieces)
    ]
    lines += [
        "];",
        "",
        "/// `WorldTerritory3D`.",
        "#[derive(Debug, Clone, Copy, PartialEq)]",
        "pub struct TerritoryDef {",
        "    pub territory: Territory,",
        "    /// Prefix of its pieces and its collision.",
        "    pub id: &'static str,",
        "    /// `becomeTerrorBaseAtTurn`.",
        "    pub turn: u32,",
        "    /// `threatLevel`: what it adds to the terror meter.",
        "    pub terror: u32,",
        "    pub is_burning: bool,",
        "    pub is_infested: bool,",
        "    pub is_white_house: bool,",
        "    /// `properties.isSecret`: hides the skull icon and reveals the glowing secret crate instead.",
        "    pub is_secret: bool,",
        "    /// `RequiredHeroType` (`HeroType` enum, `None` when `-1`).",
        "    pub required_hero: Option<i32>,",
        "    /// `RequiredPickup` (`PickupType` enum, `0` = `None`).",
        "    pub required_pickup: u8,",
        "    /// `UnlockedPickup` (`PickupType` enum, `0` = `None`; non-zero marks a Covert Mission).",
        "    pub unlocked_pickup: u8,",
        "    pub centre: [f32; 3],",
        "    pub landing: [f32; 3],",
        "    /// Place, rotation and scale of the flag.",
        "    pub flag: ([f32; 3], [f32; 4], f32),",
        "    /// `flagDrop`: from where and to where a new flag falls.",
        "    pub fall: [[f32; 3]; 2],",
        "    /// `terroristMapPiece`: where the enemies stand.",
        "    pub enemies: &'static [[f32; 3]],",
        "}",
        "",
        "pub const TERRITORIES: &[TerritoryDef] = &[",
    ]
    order = {name: i for i, (name, _) in enumerate(TERRITORIES)}
    holders = {c.transform.path_id: n for n in nodes for c in n.children}
    for node, t, ref in sorted(territories, key=lambda x: order[x[0].name]):
        p = t["properties"]
        pole = ref("flagPole")
        quat, scale = rotation(pole.world)
        holder = holders[pole.transform.path_id]
        height = drop_height(pole)
        fall = [floats(point(holder.world, (0.0, 0.0, z))) for z in (height, 0.0)]
        army = ref("terroristMapPiece")
        spots = [n.place() for n in army.walk() if n.name == "MookPivot"] if army else []
        req_hero = "None" if p["RequiredHeroType"] < 0 else f"Some({p['RequiredHeroType']})"
        lines.append(
            f"    TerritoryDef {{ territory: Territory::{story[node.name]},"
            f" id: {rust_str(slug(story[node.name]))},"
            f" turn: {t['becomeTerrorBaseAtTurn']},"
            f" terror: {p['threatLevel']},"
            f" is_burning: {str(bool(p['isBurning'])).lower()},"
            f" is_infested: {str(p['infestationLevel'] >= 2).lower()},"
            f" is_white_house: {str(bool(p['IsWhiteHouse'])).lower()},"
            f" is_secret: {str(bool(p['isSecret'])).lower()},"
            f" required_hero: {req_hero},"
            f" required_pickup: {p['RequiredPickup']},"
            f" unlocked_pickup: {p['UnlockedPickup']},"
            f" centre: {floats(ref('centreObject').place())},"
            f" landing: {floats(ref('LandingPoint').place())},"
            f" flag: ({floats(pole.place())}, {floats(quat)}, {scale:.4f}),"
            f" fall: [{', '.join(fall)}],"
            f" enemies: &[{', '.join(map(floats, spots))}] }},"
        )
    turns = [
        n.script("WorldTerritory3D")["becomeTerrorBaseAtTurn"]
        for name in MISSING
        for n in nodes
        if n.name == name
    ]
    lines += [
        "];",
        "",
        "/// `becomeTerrorBaseAtTurn` of any story territory that the port lacks",
        "/// (empty now that all 15 turn-gated story territories are ported).",
        f"pub const MISSING_TURNS: [u32; {len(turns)}] = {turns};",
        "",
        "/// The sounds with variants, `<name>_<n>.wav`.",
        "pub const VARIANTS: &[(&str, u32)] = &[",
    ]
    lines += [f"    ({rust_str(name)}, {n})," for name, n in sounds.items()]
    portal = next(n for n in nodes if n.name == "HellPortal")
    turn, scale = rotation(portal.world)
    parts = {n.name: n.transform.read_typetree() for n in portal.children}
    lines += [
        "];",
        "",
        "/// `HellPortal`: its place, rotation, and scale on the globe, and the places and",
        "/// rotations of its parts. The last one is the quad that bends the picture.",
        "pub struct PortalDef {",
        "    pub place: [f32; 3],",
        "    pub turn: [f32; 4],",
        "    pub scale: f32,",
        "    pub parts: &'static [(&'static str, [f32; 3], [f32; 4])],",
        "}",
        "",
        "pub const PORTAL: PortalDef = PortalDef {",
        f"    place: {floats(portal.place())},",
        f"    turn: {floats(turn)},",
        f"    scale: {number(scale)},",
        "    parts: &[",
    ]
    for name, part in (*PORTAL.items(), ("distort", "swirl")):
        t = parts[name]
        place, turn = t["m_LocalPosition"].values(), t["m_LocalRotation"].values()
        lines.append(f"        ({rust_str(part)}, {floats(place)}, {floats(turn)}),")
    lines += ["    ],", "};", "", *world_particles.table(particles)]
    RS_OUT.write_text("\n".join(lines))
    print(f"wrote {RS_OUT}")


def drop_height(pole: Node) -> float:
    """The first key of the clip `flagDrop`."""
    animation = pole.of("Animation")
    clip = R.resolve(animation, animation.read_typetree()["m_Animation"])
    curve = clip.read_typetree()["m_PositionCurves"][0]["curve"]["m_Curve"]
    return curve[0]["value"]["z"]


def rotation(m: Matrix) -> tuple[tuple[float, ...], float]:
    scale = sum(m[i][0] ** 2 for i in range(3)) ** 0.5
    r = [[m[i][j] / scale for j in range(3)] for i in range(3)]
    trace = r[0][0] + r[1][1] + r[2][2]
    if trace > 0:
        s = (trace + 1.0) ** 0.5 * 2
        q = (
            (r[2][1] - r[1][2]) / s,
            (r[0][2] - r[2][0]) / s,
            (r[1][0] - r[0][1]) / s,
            s / 4,
        )
    else:
        i = max(range(3), key=lambda k: r[k][k])
        j, k = (i + 1) % 3, (i + 2) % 3
        s = (r[i][i] - r[j][j] - r[k][k] + 1.0) ** 0.5 * 2
        q = [0.0] * 4
        q[i] = s / 4
        q[j] = (r[j][i] + r[i][j]) / s
        q[k] = (r[k][i] + r[i][k]) / s
        q[3] = (r[k][j] - r[j][k]) / s
        q = tuple(q)
    return q, scale


if __name__ == "__main__":
    main()
