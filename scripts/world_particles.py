"""The particles of the world map: the `Emitter`s of `src/assets/world_map.rs`.

They hold what the `ParticleSystem`s of the scene have; the ripples of a
`SpriteSpawner` and the blood of a `ParticleEmitter` are written in the same form.
"""

import struct

# The name of an emitter, and its object with the names of some of its ancestors.
SYSTEMS = {
    "leaves": ("treeLeaves", "Helicopter"),
    "downwash": ("dust", "Helicopter"),
    "landing": ("dust", "USFlag", "cambodiaTerrain"),
    "fireworks": ("fireworks", "USFlag", "cambodiaTerrain"),
    "sparks": ("sparks", "fireworks", "cambodiaTerrain"),
    "fire": ("pixelFire", ("indiaBurningProps", "newGuineaBurningProps")),
    "embers": ("pixelSparks", ("indiaBurningProps", "newGuineaBurningProps")),
    "smoke": ("pixelSmoke", ("indiaBurningProps", "newGuineaBurningProps")),
    "magic": ("magicSparks",),
    "specks": ("specks", "HellPortal"),
    "orbs": ("orbs", "HellPortal"),
    "charge": ("buildup", "HellPortal"),
    "flash": ("whiteFlash", "HellPortal"),
}
# What the places of the emitters are measured from; otherwise the globe.
HOLDERS = ("Helicopter", "USFlag", "HellPortal")
BLENDS = {
    "Mobile/Particles/Alpha Blended": "Over",
    "Particles/Alpha Blended": "Over",
    "Unlit/Textured-NoFog": "Over",
    "Mobile/Particles/Additive": "Added",
    "Particles/Alpha Blended Premultiply": "Premultiplied",
}
# Steps of the curve of the size.
STEPS = 16

TYPES = """
/// Where the particles come into being, and where they fly: the angle in
/// degrees and the radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Cone(f32, f32),
    /// Only from the edge of the disc.
    Rim(f32, f32),
    /// From all of the cone, the length of which is the third number.
    Volume(f32, f32, f32),
    Ball(f32),
    /// The front half of a ball.
    Dome(f32),
}

/// How a particle is mixed with what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Blend {
    Over,
    Added,
    /// `One OneMinusSrcAlpha`, with the colour times its alpha.
    Premultiplied,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    /// It faces the camera.
    Facing,
    /// It is as long as so many of its sizes, and as the way that it flies in
    /// so many seconds.
    Streak(f32, f32),
    /// It lies on the globe.
    Lying,
}

/// `ParticleSystem`. Each particle takes a value between the two of a pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Emitter {
    /// The places, rotations, and scales, seen from the flag, the helicopter,
    /// or the portal if it belongs to one.
    pub places: &'static [([f32; 3], [f32; 4], f32)],
    /// Seconds after which it ends or begins anew.
    pub length: f32,
    pub loops: bool,
    /// Seconds before it begins.
    pub delay: f32,
    /// Particles in a second, at even steps of its length.
    pub rates: &'static [f32],
    /// The times and the numbers of those that come at once.
    pub bursts: &'static [(f32, usize)],
    pub shape: Shape,
    pub life: [f32; 2],
    pub speed: [f32; 2],
    pub size: [f32; 2],
    pub turn: [f32; 2],
    pub tints: [[f32; 4]; 2],
    /// The speed that is added to its own, and the acceleration.
    pub wind: [[f32; 2]; 3],
    pub force: [[f32; 2]; 3],
    /// It takes a new force each frame.
    pub is_gusty: bool,
    /// The share of the speed that is left after a second.
    pub keeps: f32,
    /// How many times larger it is after a second.
    pub grows: f32,
    /// The size over the life.
    pub sizes: [f32; SIZES],
    /// The colour over the life: the times and the colours.
    pub fades: &'static [(f32, [f32; 4])],
    pub picture: &'static str,
    /// The columns and the rows of the sheet.
    pub tiles: [u32; 2],
    /// It plays one of the rows, otherwise the whole sheet.
    pub takes_a_row: bool,
    pub form: Form,
    pub blend: Blend,
    /// Otherwise the youngest ones are in front.
    pub puts_oldest_first: bool,
}
"""


def number(value: float) -> str:
    text = f"{value:.5f}".rstrip("0")
    text = text + "0" if text.endswith(".") else text
    return "0.0" if text == "-0.0" else text


def floats(values) -> str:
    return "[" + ", ".join(map(number, values)) + "]"


def span(curve: dict) -> tuple[float, float]:
    """A constant, or two constants between which each particle chooses."""
    if curve["minMaxState"] not in (0, 3):
        raise SystemExit("a curve of the particles that the port does not know")
    low = curve["minScalar"] if curve["minMaxState"] == 3 else curve["scalar"]
    return low, curve["scalar"]


def rgba(colour: dict) -> tuple[float, ...]:
    return tuple(colour[k] for k in "rgba")


def tints(gradient: dict) -> tuple:
    if gradient["minMaxState"] not in (0, 2):
        raise SystemExit("a colour of the particles that the port does not know")
    high = rgba(gradient["maxColor"])
    return (rgba(gradient["minColor"]) if gradient["minMaxState"] == 2 else high), high


def hermite(keys: list[dict], time: float) -> float:
    after = next((i for i, k in enumerate(keys) if k["time"] >= time), len(keys))
    if after in (0, len(keys)):
        return keys[min(after, len(keys) - 1)]["value"]
    a, b = keys[after - 1], keys[after]
    width = b["time"] - a["time"]
    t = (time - a["time"]) / width
    return (
        (2 * t**3 - 3 * t**2 + 1) * a["value"]
        + (t**3 - 2 * t**2 + t) * width * a["outSlope"]
        + (3 * t**2 - 2 * t**3) * b["value"]
        + (t**3 - t**2) * width * b["inSlope"]
    )


def curve_steps(curve: dict) -> list[float]:
    keys = curve["maxCurve"]["m_Curve"]
    return [hermite(keys, i / STEPS) * curve["scalar"] for i in range(STEPS + 1)]


def shape(module: dict | None) -> str:
    """Without a module of the shape they stand where the object is."""
    if module is None:
        return "Shape::Ball(0.0)"
    kind, radius = module["type"], number(module["radius"]["value"])
    angle = number(module["angle"])
    if kind in (0, 2):
        return f"Shape::{'Ball' if kind == 0 else 'Dome'}({radius})"
    if kind == 8:
        return f"Shape::Volume({angle}, {radius}, {number(module['length'])})"
    if kind not in (4, 10):
        raise SystemExit("a shape of the particles that the port does not know")
    # A circle throws them outwards like a cone that is quite flat.
    angle = "90.0" if kind == 10 else angle
    return f"Shape::{'Cone' if module['radiusThickness'] else 'Rim'}({angle}, {radius})"


def between(keys: list[tuple], time: float) -> tuple:
    """A piecewise linear curve of tuples."""
    after = next((i for i, k in enumerate(keys) if k[0] >= time), len(keys))
    if after in (0, len(keys)):
        return keys[min(after, len(keys) - 1)][1]
    (start, a), (end, b) = keys[after - 1], keys[after]
    t = (time - start) / (end - start)
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def fades(gradient: dict) -> list[tuple]:
    """The keys of the colours and those of the alpha as one list."""
    if gradient["minMaxState"] != 1 or gradient["maxGradient"]["m_Mode"] != 0:
        raise SystemExit("a gradient of the particles that the port does not know")
    g = gradient["maxGradient"]
    colours = [
        (g[f"ctime{i}"] / 65535, rgba(g[f"key{i}"])[:3])
        for i in range(g["m_NumColorKeys"])
    ]
    alphas = [
        (g[f"atime{i}"] / 65535, (g[f"key{i}"]["a"],))
        for i in range(g["m_NumAlphaKeys"])
    ]
    times = sorted({time for time, _ in colours + alphas})
    return [(t, between(colours, t) + between(alphas, t)) for t in times]


def row(name: str, **values: str) -> str:
    """The values that most of the emitters share are left out in the calls."""
    fields = {
        "places": "&[]", "length": "0.0", "loops": "false", "delay": "0.0",
        "rates": "&[0.0]",
        "bursts": "&[]", "shape": "Shape::Ball(0.0)", "life": None,
        "speed": "[0.0, 0.0]", "size": None, "turn": "[0.0, 0.0]",
        "tints": "[[1.0; 4]; 2]", "wind": "[[0.0; 2]; 3]", "force": "[[0.0; 2]; 3]",
        "is_gusty": "false", "keeps": "1.0", "grows": "1.0",
        "sizes": f"[1.0; {STEPS + 1}]", "fades": "&[(0.0, [1.0; 4])]",
        "picture": None, "tiles": "[1, 1]", "takes_a_row": "false",
        "form": "Form::Facing", "blend": None, "puts_oldest_first": "false",
    }
    fields |= values
    body = ", ".join(f"{key}: {value}" for key, value in fields.items())
    return f"pub static {name.upper()}: Emitter = Emitter {{ {body} }};"


def keys(points: list[tuple]) -> str:
    return "&[" + ", ".join(f"({number(t)}, {floats(c)})" for t, c in points) + "]"


def picture(materials, renderer) -> tuple[str, str]:
    """The texture, and how it is mixed with what is behind it."""
    name = materials.add(renderer, renderer.read_typetree()["m_Materials"][0])
    material = materials.trees[name]
    image = material["images"].get("_MainTex", ("white",))[0]
    return f'"{image}"', f"Blend::{BLENDS.get(material['shader'], 'Over')}"


def system(name: str, placed: list, materials) -> str:
    """The values of a `ParticleSystem`; `placed` are its instances with their places."""
    node = placed[0][0]
    t = node.of("ParticleSystem").read_typetree()
    r = node.of("ParticleSystemRenderer").read_typetree()
    known = {
        "InitialModule", "ShapeModule", "EmissionModule", "SizeModule", "ColorModule",
        "UVModule", "VelocityModule", "ForceModule", "ClampVelocityModule", "SubModule",
    }
    module = {k: v for k, v in t.items() if isinstance(v, dict) and v.get("enabled")}
    if set(module) - known:
        raise SystemExit(f"{name} has modules that the port does not know")
    # Only the shape follows the scale of the object.
    if t["scalingMode"] != 2 or t["InitialModule"]["maxNumParticles"] != 1000:
        raise SystemExit(f"{name} has a scale or a limit that the port does not know")
    start, emission = module["InitialModule"], module["EmissionModule"]
    rate = emission["rateOverTime"]
    if rate["minMaxState"] == 1:
        steps = curve_steps(rate)
    else:
        steps = [span(rate)[1]]
    places = ", ".join(
        f"({floats(place)}, {floats(turn)}, {number(scale)})"
        for _, place, turn, scale in placed
    )
    bursts = [
        (burst["time"], burst["countCurve"]["scalar"])
        for burst in emission["m_Bursts"][: emission["m_BurstCount"]]
    ]
    values = {
        "places": f"&[{places}]",
        "length": number(t["lengthInSec"]),
        "loops": str(bool(t["looping"])).lower(),
        "delay": number(span(t["startDelay"])[1]),
        "rates": f"&{floats(steps)}",
        "bursts": "&[" + ", ".join(f"({number(a)}, {n:.0f})" for a, n in bursts) + "]",
        "shape": shape(module.get("ShapeModule")),
        "life": floats(span(start["startLifetime"])),
        "speed": floats(span(start["startSpeed"])),
        "size": floats(span(start["startSize"])),
        "turn": floats(span(start["startRotation"])),
        "tints": "[" + ", ".join(map(floats, tints(start["startColor"]))) + "]",
        "puts_oldest_first": str(r["m_SortMode"] == 2).lower(),
    }
    axes = lambda m: "[" + ", ".join(floats(span(m[k])) for k in "xyz") + "]"
    if wind := module.get("VelocityModule"):
        values["wind"] = axes(wind)
    if force := module.get("ForceModule"):
        values["force"] = axes(force)
        values["is_gusty"] = str(bool(force["randomizePerFrame"])).lower()
    if clamp := module.get("ClampVelocityModule"):
        if clamp["separateAxis"] or span(clamp["magnitude"]) != (0.0, 0.0):
            raise SystemExit(f"{name} has a limit of speed that the port does not know")
        # `Update` of the module: the share of 1/30 s to the power of the time.
        values["keeps"] = number((1 - clamp["dampen"]) ** 30)
    if size := module.get("SizeModule"):
        values["sizes"] = floats(curve_steps(size["curve"]))
    if colour := module.get("ColorModule"):
        values["fades"] = keys(fades(colour["gradient"]))
    if sheet := module.get("UVModule"):
        if sheet["cycles"] != 1 or span(sheet["startFrame"]) != (0.0, 0.0):
            raise SystemExit(f"{name} has a sheet that the port does not know")
        values["tiles"] = f"[{sheet['tilesX']}, {sheet['tilesY']}]"
        values["takes_a_row"] = str(sheet["animationType"] == 1).lower()
    if r["m_RenderMode"] == 1:
        values["form"] = f"Form::Streak({number(r['m_LengthScale'])}, {number(r['m_VelocityScale'])})"
    values["picture"], values["blend"] = picture(
        materials, node.of("ParticleSystemRenderer")
    )
    return row(name, **values)


def table(rows: list[str]) -> list[str]:
    return [
        "/// Points of a curve of the size.",
        f"pub const SIZES: usize = {STEPS + 1};",
        *TYPES.splitlines(),
        "",
        *rows,
        "",
    ]


def ripples(sprite, texture, materials) -> str:
    """The prefab of the `SpriteSpawner`: a sprite that lies on the water."""
    renderer = sprite.of("MeshRenderer")
    image, blend = picture(materials, renderer)
    quad, frames = sprite.script("SpriteSM"), sprite.script(texture)
    life = frames["frames"] * frames["frameRate"]
    return row(
        "ripples",
        loops="true",
        life=floats((life, life)),
        size=floats((quad["width"], quad["width"])),
        tiles=f"[{frames['frames']}, 1]",
        form="Form::Lying",
        picture=image,
        blend=blend,
    )


def blood(node, materials) -> str:
    """The blood of the seagulls: `EmitBlood` gives the energy and the size."""
    animator = node.of("ParticleAnimator").read_typetree()
    r = node.of("ParticleRenderer").read_typetree()
    colours = [
        struct.pack("<I", animator[f"colorAnimation[{i}]"]["rgba"]) for i in range(5)
    ]
    points = [(i / 4, tuple(c / 255 for c in colour)) for i, colour in enumerate(colours)]
    force = [(animator["force"][k],) * 2 for k in "xyz"]
    image, blend = picture(materials, node.of("ParticleRenderer"))
    return row(
        "blood",
        life=floats((0.2, 1.0)),
        size=floats((0.02, 0.04)),
        force="[" + ", ".join(map(floats, force)) + "]",
        keeps=number(animator["damping"]),
        grows=number(1 + animator["sizeGrow"]),
        fades=keys(points),
        form=f"Form::Streak({number(r['m_LengthScale'])}, {number(r['m_VelocityScale'])})",
        picture=image,
        blend=blend,
    )
