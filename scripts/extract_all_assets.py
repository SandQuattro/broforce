#!/usr/bin/env python3
"""Extract the complete original Broforce asset catalog into `assets/local/all/`.

Scans every `.assetbundle` in `/Applications/Broforce.app/Contents/Resources/Data/StreamingAssets`
(plus base `Data/` files) and dumps:
  - `assets/local/all/textures/<bundle>/<safe_name>.png`  (all 2,200+ Texture2D)
  - `assets/local/all/audio/<bundle>/<safe_name>.wav`     (all 3,300+ AudioClip)
  - `assets/local/all/text/<bundle>/<safe_name>.txt`      (all 560+ TextAsset / levels)
  - `assets/local/all/manifest.json`                      (searchable index of every asset)

All outputs live under gitignored `assets/local/` and are never committed.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

import UnityPy

DEFAULT_APP = Path("/Applications/Broforce.app")
ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "local" / "all"


def safe_name(name: str, path_id: int) -> str:
    cleaned = re.sub(r"[^A-Za-z0-9._ -]+", "_", name).strip()
    return cleaned if cleaned else f"unnamed_{path_id}"


def extract_all(app_path: Path, skip_existing: bool = True) -> None:
    sa = app_path / "Contents" / "Resources" / "Data" / "StreamingAssets"
    if not sa.exists():
        sys.exit(f"ERROR: StreamingAssets not found at {sa}")

    bundles = sorted(sa.glob("*.assetbundle"))
    manifest: dict[str, list[dict]] = {"textures": [], "audio": [], "text": []}
    seen_paths: set[str] = set()
    counts = {"textures": 0, "audio": 0, "text": 0, "errors": 0}

    for bp in bundles:
        btag = bp.stem
        print(f"Scanning {bp.name} ...", flush=True)
        env = UnityPy.load(str(bp))
        for obj in env.objects:
            kind = obj.type.name
            if kind not in ("Texture2D", "AudioClip", "TextAsset"):
                continue
            try:
                raw_name = obj.peek_name() or ""
            except Exception:
                raw_name = ""
            sname = safe_name(raw_name, obj.path_id)

            if kind == "Texture2D":
                rel = f"textures/{btag}/{sname}.png"
                if rel in seen_paths:
                    rel = f"textures/{btag}/{sname}_{abs(obj.path_id)}.png"
                seen_paths.add(rel)
                dst = OUT / rel
                try:
                    d = obj.read()
                    w, h = int(getattr(d, "m_Width", 0)), int(getattr(d, "m_Height", 0))
                    if not (skip_existing and dst.exists()):
                        dst.parent.mkdir(parents=True, exist_ok=True)
                        d.image.convert("RGBA").save(dst)
                    manifest["textures"].append(
                        {"name": raw_name, "bundle": btag, "w": w, "h": h, "path": rel}
                    )
                    counts["textures"] += 1
                except Exception:
                    counts["errors"] += 1

            elif kind == "AudioClip":
                rel = f"audio/{btag}/{sname}.wav"
                if rel in seen_paths:
                    rel = f"audio/{btag}/{sname}_{abs(obj.path_id)}.wav"
                seen_paths.add(rel)
                dst = OUT / rel
                try:
                    if not (skip_existing and dst.exists()):
                        d = obj.read()
                        samples = d.samples
                        if not samples:
                            continue
                        dst.parent.mkdir(parents=True, exist_ok=True)
                        dst.write_bytes(next(iter(samples.values())))
                    manifest["audio"].append({"name": raw_name, "bundle": btag, "path": rel})
                    counts["audio"] += 1
                except Exception:
                    counts["errors"] += 1

            elif kind == "TextAsset":
                rel = f"text/{btag}/{sname}.txt"
                if rel in seen_paths:
                    rel = f"text/{btag}/{sname}_{abs(obj.path_id)}.txt"
                seen_paths.add(rel)
                dst = OUT / rel
                try:
                    d = obj.read()
                    data = d.m_Script
                    if not (skip_existing and dst.exists()):
                        dst.parent.mkdir(parents=True, exist_ok=True)
                        if isinstance(data, bytes):
                            dst.write_bytes(data)
                        else:
                            dst.write_text(str(data), encoding="utf-8", errors="replace")
                    manifest["text"].append(
                        {
                            "name": raw_name,
                            "bundle": btag,
                            "bytes": len(data),
                            "path": rel,
                        }
                    )
                    counts["text"] += 1
                except Exception:
                    counts["errors"] += 1

    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(
        f"Done! Extracted {counts['textures']} textures, {counts['audio']} audio WAVs, "
        f"{counts['text']} text assets ({counts['errors']} skipped/errors) -> {OUT}"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract complete original Broforce asset catalog")
    parser.add_argument("--app", type=Path, default=DEFAULT_APP)
    parser.add_argument("--force", action="store_true", help="Overwrite existing files")
    args = parser.parse_args()
    extract_all(args.app, skip_existing=not args.force)


if __name__ == "__main__":
    main()
