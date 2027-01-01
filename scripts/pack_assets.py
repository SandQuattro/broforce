#!/usr/bin/env python3
"""Pack extracted Broforce runtime assets into `.tar.gz` archives + `manifest.json`
ready to upload to the player's own private S3 / Cloudflare R2 / HTTPS bucket.

Output directory defaults to `assets/local/packs/` (gitignored).
Excludes reverse-engineering artifacts (`all/`, `decompiled/`, `packs/`).
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import os
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_SRC = ROOT / "assets" / "local"
DEFAULT_OUT = ROOT / "assets" / "local" / "packs"
EXCLUDED_TOP_LEVEL = {"all", "decompiled", "packs"}

# (pack_id, required, include_globs, exclude_prefixes)
# Keep every pack well below Cloudflare R2's 300 MB single-PUT API limit so
# `cf r2 objects put` can upload all packs directly and client downloads resume
# per-pack cleanly.
PACK_SPECS: list[tuple[str, bool, list[str], list[str]]] = [
    (
        "base",
        True,
        [
            "levels",
            "bros",
            "enemies",
            "env",
            "decor",
            "hanging",
            "proj",
            "props",
            "special",
            "vfx",
        ],
        [],
    ),
    (
        "biomes_weather",
        True,
        [
            "biomes",
            "weather",
        ],
        [],
    ),
    (
        "world_map",
        True,
        [
            "map",
        ],
        [],
    ),
    (
        "cutscenes_credits",
        True,
        [
            "cutscenes",
            "credits",
        ],
        [],
    ),
    (
        "audio_music_1",
        True,
        [
            "audio/music_[a-k]*",
        ],
        [],
    ),
    (
        "audio_music_2",
        True,
        [
            "audio/music_[l-z]*",
        ],
        [],
    ),
    (
        "audio_sfx",
        True,
        [
            "audio/*",
        ],
        ["audio/music_", "audio/bank"],
    ),
    (
        "audio_bank",
        True,
        [
            "audio/bank",
        ],
        [],
    ),
]


def _is_hidden(path: Path, src: Path) -> bool:
    return any(part.startswith(".") for part in path.relative_to(src).parts)


def _is_excluded(path: Path, src: Path, exclude_prefixes: list[str]) -> bool:
    rel = path.relative_to(src).as_posix()
    return any(rel == prefix or rel.startswith(prefix) for prefix in exclude_prefixes)


def collect_files(
    src: Path, patterns: list[str], exclude_prefixes: list[str]
) -> list[Path]:
    found: set[Path] = set()
    for pattern in patterns:
        matches = sorted(src.glob(pattern))
        for match in matches:
            if _is_hidden(match, src) or _is_excluded(match, src, exclude_prefixes):
                continue
            if match.is_file():
                found.add(match)
            elif match.is_dir():
                for path in match.rglob("*"):
                    if (
                        path.is_file()
                        and not _is_hidden(path, src)
                        and not _is_excluded(path, src, exclude_prefixes)
                    ):
                        found.add(path)
    return sorted(found)


def collect_all_runtime_files(src: Path) -> set[Path]:
    all_files: set[Path] = set()
    for entry in src.iterdir():
        if entry.name.startswith(".") or entry.name in EXCLUDED_TOP_LEVEL:
            continue
        if entry.is_file():
            all_files.add(entry)
        elif entry.is_dir():
            for path in entry.rglob("*"):
                if path.is_file() and not _is_hidden(path, src):
                    all_files.add(path)
    return all_files


def check_coverage(src: Path, packed_by_id: dict[str, list[Path]]) -> None:
    seen: dict[Path, str] = {}
    duplicates: list[str] = []
    for pack_id, files in packed_by_id.items():
        for path in files:
            prev = seen.get(path)
            if prev is not None:
                duplicates.append(f"{path.relative_to(src)} ({prev}, {pack_id})")
            else:
                seen[path] = pack_id
    if duplicates:
        sample = ", ".join(duplicates[:10])
        raise SystemExit(f"Duplicate files across packs: {sample}")

    expected = collect_all_runtime_files(src)
    missing = sorted(p.relative_to(src).as_posix() for p in expected - set(seen))
    if missing:
        sample = ", ".join(missing[:10])
        raise SystemExit(
            f"Uncovered runtime files in {src} ({len(missing)} total, e.g. {sample}). "
            "Update PACK_SPECS or EXCLUDED_TOP_LEVEL in scripts/pack_assets.py."
        )


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def normalize_tarinfo(info: tarfile.TarInfo) -> tarfile.TarInfo:
    # Deterministic archives (stable SHA-256 across rebuilds).
    info.uid = 0
    info.gid = 0
    info.uname = ""
    info.gname = ""
    info.mtime = 0
    info.mode = 0o644 if info.isfile() else 0o755
    return info


def pack_all(src: Path, out: Path) -> None:
    if not (src / "levels" / "level1a.full").exists():
        raise SystemExit(
            f"Missing extracted assets in {src}. Run `make extract-assets` first."
        )
    packed_by_id: dict[str, list[Path]] = {}
    for pack_id, required, patterns, exclude_prefixes in PACK_SPECS:
        files = collect_files(src, patterns, exclude_prefixes)
        if not files and required:
            raise SystemExit(f"Required pack `{pack_id}` matched 0 files in {src}")
        packed_by_id[pack_id] = files
    check_coverage(src, packed_by_id)

    out.mkdir(parents=True, exist_ok=True)
    expected_archives = {f"{pack_id}.tar.gz" for pack_id, _, _, _ in PACK_SPECS}
    for stale in out.glob("*.tar.gz"):
        if stale.name not in expected_archives:
            stale.unlink()

    packs_meta: list[dict[str, object]] = []
    for pack_id, required, _, _ in PACK_SPECS:
        files = packed_by_id[pack_id]
        if not files:
            print(f"Skipping optional pack `{pack_id}` (no files found)")
            continue
        archive_name = f"{pack_id}.tar.gz"
        archive_path = out / archive_name
        with (
            archive_path.open("wb") as raw,
            gzip.GzipFile(filename="", mode="wb", compresslevel=6, fileobj=raw, mtime=0) as gz,
            tarfile.open(fileobj=gz, mode="w") as tf,
        ):
            for file_path in files:
                arcname = file_path.relative_to(src).as_posix()
                tf.add(file_path, arcname=arcname, filter=normalize_tarinfo)
        size = archive_path.stat().st_size
        digest = sha256_file(archive_path)
        packs_meta.append(
            {
                "id": pack_id,
                "file": archive_name,
                "sha256": digest,
                "bytes": size,
                "required": required,
            }
        )
        mb = size / (1024 * 1024)
        tag = "required" if required else "optional"
        print(
            f"  {archive_name:24s} {mb:6.2f} MB  ({len(files):4d} files, {tag})  sha256={digest[:12]}..."
        )

    manifest = {"version": 1, "packs": packs_meta}
    manifest_path = out / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    total_req = sum(p["bytes"] for p in packs_meta if p["required"]) / (1024 * 1024)
    total_all = sum(p["bytes"] for p in packs_meta) / (1024 * 1024)
    print(f"\nWrote {manifest_path}")
    print(f"Required packs: {total_req:.2f} MB | All packs: {total_all:.2f} MB")
    print(
        "Upload the contents of this directory to your private S3 / Cloudflare R2 / HTTPS bucket."
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--src", type=Path, default=DEFAULT_SRC)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    args = parser.parse_args()
    os.chdir(ROOT)
    pack_all(args.src, args.out)


if __name__ == "__main__":
    main()
