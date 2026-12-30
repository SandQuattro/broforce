#!/usr/bin/env python3
"""Extract the rope of `PredabroRope` and the corpse cages of Hell
(`HangingCorpseCage`, `HangingCorpseCage 1`) with their chain into
`assets/local/hanging/`, and generate `src/assets/hanging_prefabs.rs`.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from extract_level1_prefabs import ROOT, R, save_rgba  # noqa: E402

RS_OUT = ROOT / "src" / "assets" / "hanging_prefabs.rs"
# `PredabroRope.SetUp`: the rope reaches 256 px up.
ROPE_REACH = 256
CAGE_THEME = "Themeholder Hell"
CAGE_VARIATIONS = (2, 3)


def components(go):
    for entry in go.read_typetree()["m_Component"]:
        yield R.resolve(go, entry["component"] if "component" in entry else entry[1])


def script(go, field: str):
    """The first script of `go` with this field, and its values."""
    for comp in components(go):
        if comp.type.name == "MonoBehaviour":
            tree = comp.read_typetree()
            if field in tree:
                return comp, tree
    return None, None


def owner(comp):
    return R.resolve(comp, comp.read_typetree()["m_GameObject"])


def name(go) -> str:
    return go.read_typetree()["m_Name"]


def walk(go, x=0.0, y=0.0, parents=()):
    """`go` and everything below it with positions relative to `go`."""
    yield go, x, y, parents
    transform = next(c for c in components(go) if c.type.name == "Transform")
    for child in transform.read_typetree()["m_Children"]:
        sub = R.resolve(transform, child)
        at = sub.read_typetree()["m_LocalPosition"]
        yield from walk(owner(sub), x + at["x"], y + at["y"], (*parents, go))


def piece(go, x, y, tex_h: int | None = None) -> str:
    """The cell of a `SpriteSM` and its centre relative to the root."""
    _, sprite = script(go, "pixelDimensions")
    corner, size, offset = (sprite[k] for k in ("lowerLeftPixel", "pixelDimensions", "offset"))
    left, w, h = int(corner["x"]), int(size["x"]), int(size["y"])
    bottom = int(corner["y"])
    if tex_h and bottom - h >= tex_h:
        bottom = ((bottom - 1) % tex_h) + 1
    # The larger cage begins one empty pixel above the sheet.
    above = max(h - bottom, 0)
    top = bottom - h + above
    rect = f"[{left}.0, {top}.0, {w}.0, {h - above}.0]"
    anchor = int(sprite.get("anchor", 4))
    ax = (1 - (anchor % 3)) * 0.5 * float(sprite.get("width", w))
    ay = ((anchor // 3) - 1) * 0.5 * float(sprite.get("height", h))
    return f"rect: {rect}, at: [{x + offset['x'] + ax:.2f}, {y + offset['y'] + ay - above / 2:.2f}]"


def find_script(field: str, accept=lambda comp, tree: True):
    for obj in R.env.objects:
        if obj.type.name != "MonoBehaviour":
            continue
        try:
            tree = obj.read_typetree()
        except Exception:  # noqa: BLE001 - scripts without a type tree
            continue
        if field in tree and accept(obj, tree):
            return obj, tree
    raise RuntimeError(f"no script with {field}")


def cage_rows(cage) -> list[str]:
    doodad, tree = script(cage, "gibHolderPrefab")
    burst = owner(R.resolve(doodad, tree["gibHolderPrefab"])).path_id
    bx, by = next((x, y) for go, x, y, _ in walk(cage) if go.path_id == burst)
    _, box = next(
        (c, c.read_typetree()) for c in components(cage) if c.type.name == "BoxCollider"
    )
    _, anchor = script(cage, "chainOffset")
    guts, gibs, flies, drips = [], [], [], []
    for go, x, y, parents in walk(cage):
        _, gib = script(go, "lifeM")
        if gib:
            # `GibHolder.ExplodeFromPoint`: the linked holder bursts from the
            # place of the first one.
            _, force = script(parents[-1], "explosionForce")
            way = math.hypot(x - bx, y - by)
            vx = (x - bx) / way * force["explosionForce"] * force["xForceM"]
            vy = (y - by) / way * force["explosionForce"] * force["yForceM"]
            vx, vy = (max(-200.0, min(200.0, v)) for v in (vx, vy))
            gibs.append(
                f"CageGib {{ sprite: Piece {{ {piece(go, x, y)} }}, "
                f"vel: [{vx:.1f}, {vy:.1f}], life: {gib['lifeM']:.1f} }}"
            )
        elif "Guts" in name(go) and script(go, "pixelDimensions")[1]:
            guts.append(f"Piece {{ {piece(go, x, y)} }}")
        elif name(go).startswith("Fly") and script(go, "pixelDimensions")[1]:
            flies.append(f"[{x:.2f}, {y:.2f}]")
        elif script(go, "spawnBlood")[1]:
            drips.append(f"[{x:.2f}, {y:.2f}]")
    return [
        "CorpseCage {",
        f"rows: {round(box['m_Size']['y'] / 16)},",
        f"body: Piece {{ {piece(cage, 0.0, 0.0)} }},",
        f"chain_y: {anchor['chainOffset']['y']:.1f},",
        f"guts: &[{', '.join(guts)}],",
        f"gibs: &[{', '.join(gibs)}],",
        f"flies: &[{', '.join(flies)}],",
        f"drips: &[{', '.join(drips)}],",
        "},",
    ]


def main() -> None:
    textures = {"PredabroRope", "PredabroRope End", "Hanging Doodads", "Chain"}
    images = {}
    for obj in R.env.objects:
        if obj.type.name == "Texture2D" and obj.peek_name() in textures:
            images.setdefault(obj.peek_name(), obj.read().image.convert("RGBA"))
    rope = images["PredabroRope"]
    strip = Image.new("RGBA", (rope.width, ROPE_REACH))
    for top in range(0, ROPE_REACH, rope.height):
        strip.paste(rope, (0, top))
    save_rgba("hanging/rope.rgba", strip)
    save_rgba("hanging/rope_end.rgba", images["PredabroRope End"])
    save_rgba("hanging/cages.rgba", images["Hanging Doodads"])
    save_rgba("hanging/chain.rgba", images["Chain"])

    holder, theme = find_script(
        "hangingDoodads", lambda comp, _: name(owner(comp)) == CAGE_THEME
    )
    cages = [
        owner(R.resolve(holder, theme["hangingDoodads"][variation]))
        for variation in CAGE_VARIATIONS
    ]
    shared, refs = find_script("chainLink", lambda _, tree: tree["chainLink"]["m_PathID"])
    link, link_tree = (lambda c: (c, c.read_typetree()))(R.resolve(shared, refs["chainLink"]))
    places = {go.path_id: (x, y) for go, x, y, _ in walk(owner(link))}
    bits = []
    for pointer in link_tree["chainGibs"]:
        go = owner(R.resolve(link, pointer))
        bits.append(f"Piece {{ {piece(go, *places[go.path_id])} }}")

    lines = [
        "// @generated by scripts/extract_hanging.py - do not edit manually.",
        "",
        "/// A cell of a sheet: left, top, width, height; and its centre.",
        "#[derive(Clone, Copy)]",
        "pub struct Piece { pub rect: [f32; 4], pub at: [f32; 2] }",
        "",
        "#[derive(Clone, Copy)]",
        "pub struct CageGib { pub sprite: Piece, pub vel: [f32; 2], pub life: f32 }",
        "",
        "pub struct CorpseCage {",
        "/// Height of the collider in cells.",
        "pub rows: i32,",
        "pub body: Piece,",
        "/// Height of the lowest link of the chain.",
        "pub chain_y: f32,",
        "pub guts: &'static [Piece],",
        "pub gibs: &'static [CageGib],",
        "pub flies: &'static [[f32; 2]],",
        "/// Where blood drips from.",
        "pub drips: &'static [[f32; 2]],",
        "}",
        "",
        f"/// `hangingDoodads` {CAGE_VARIATIONS} of Hell.",
        "pub const CORPSE_CAGES: [CorpseCage; 2] = [",
        *(row for cage in cages for row in cage_rows(cage)),
        "];",
        "",
        "/// What falls from a link of the upper row of the sheet. The lower row has none.",
        f"pub const CHAIN_BITS: [Piece; {len(bits)}] = [{', '.join(bits)}];",
        "/// `DoodadChainLink.gibForce`: the speed of a bit for each pixel from the centre.",
        f"pub const CHAIN_BIT_FORCE: f32 = {link_tree['gibForce']:.1f};",
        "",
    ]
    RS_OUT.write_text("\n".join(lines), encoding="utf-8")
    print(f"Wrote {RS_OUT.relative_to(ROOT)} and 4 sheets to assets/local/hanging")


if __name__ == "__main__":
    main()
