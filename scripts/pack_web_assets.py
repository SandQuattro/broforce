#!/usr/bin/env python3
"""Prepare browser assets inside web/dist/:
1. Copy compressed non-audio packs (`base`, `biomes_weather`, `world_map`,
   `cutscenes_credits`) from `assets/local/packs/` into `web/dist/packs/`.
2. Transcode `assets/local/audio/**/*.wav` -> `web/dist/web-assets/audio/**/*.ogg`
   using parallel `ffmpeg` (libvorbis q=3), cutting ~491 MB raw WAV to ~55 MB OGG
   streamed lazily on demand by Bevy's HttpWasmAssetReader.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import os
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCAL = ROOT / "assets" / "local"
WEB_DIST = ROOT / "web" / "dist"
PACKS_SRC = LOCAL / "packs"
PACKS_DST = WEB_DIST / "packs"
AUDIO_SRC = LOCAL / "audio"
AUDIO_DST = WEB_DIST / "web-assets" / "audio"

WEB_PACKS = [
    "base.tar.gz",
    "biomes_weather.tar.gz",
    "world_map.tar.gz",
    "cutscenes_credits.tar.gz",
]


def transcode_one(pair: tuple[Path, Path]) -> tuple[int, int]:
    src, dst = pair
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.exists() and dst.stat().st_mtime >= src.stat().st_mtime and dst.stat().st_size > 0:
        return src.stat().st_size, dst.stat().st_size
    if shutil.which("oggenc"):
        cmd = ["oggenc", "-Q", "-q", "3", "-o", str(dst), str(src)]
    else:
        cmd = [
            "ffmpeg",
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-i",
            str(src),
            "-c:a",
            "vorbis",
            "-strict",
            "-2",
            "-q:a",
            "3",
            str(dst),
        ]
    subprocess.run(cmd, check=True)
    return src.stat().st_size, dst.stat().st_size


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-audio", action="store_true", help="Skip WAV -> OGG transcoding")
    parser.add_argument(
        "--workers",
        type=int,
        default=max(1, os.cpu_count() or 4),
        help="Parallel ffmpeg worker count",
    )
    args = parser.parse_args()

    PACKS_DST.mkdir(parents=True, exist_ok=True)
    for pack in WEB_PACKS:
        src = PACKS_SRC / pack
        if not src.exists():
            raise SystemExit(f"Missing {src} — run `make pack-assets` first.")
        dst = PACKS_DST / pack
        if not dst.exists() or dst.stat().st_mtime < src.stat().st_mtime:
            shutil.copy2(src, dst)
        print(f"Pack ready: {dst.relative_to(ROOT)} ({dst.stat().st_size / 1048576:.2f} MB)")

    # Main menu & victory flag shadow sprite (lives in cutscenes_credits pack on desktop,
    # copied directly so first boot only needs base + biomes_weather).
    flag_src = LOCAL / "cutscenes" / "flag_shadows.rgba"
    flag_dst = WEB_DIST / "web-assets" / "cutscenes" / "flag_shadows.rgba"
    if flag_src.exists():
        flag_dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(flag_src, flag_dst)

    if args.skip_audio:
        return

    all_dir = LOCAL / "all"
    wavs = sorted(
        w for w in LOCAL.rglob("*.wav") if not w.is_relative_to(all_dir)
    )
    jobs = [(w, WEB_DIST / "web-assets" / w.relative_to(LOCAL).with_suffix(".ogg")) for w in wavs]
    print(f"Transcoding {len(jobs)} WAV files -> OGG Vorbis ({args.workers} threads)...")
    raw_total = 0
    ogg_total = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
        for raw_sz, ogg_sz in pool.map(transcode_one, jobs):
            raw_total += raw_sz
            ogg_total += ogg_sz
    print(
        f"Audio ready: {len(jobs)} OGG files | "
        f"{raw_total / 1048576:.1f} MB WAV -> {ogg_total / 1048576:.1f} MB OGG "
        f"({(1.0 - ogg_total / max(1, raw_total)) * 100:.1f}% smaller)"
    )


if __name__ == "__main__":
    main()
