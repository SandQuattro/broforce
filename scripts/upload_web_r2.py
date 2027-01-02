#!/usr/bin/env python3
"""Upload the Browser WASM bundle (`web/dist/`) to the private Cloudflare R2
bucket under the `web/` prefix using parallel `cf r2 objects put` calls.

Packs (`base.tar.gz`, `biomes_weather.tar.gz`, `world_map.tar.gz`,
`cutscenes_credits.tar.gz`) are NOT re-uploaded because the Worker serves
`/play/packs/<pack>` directly from the existing root R2 objects.

Tracks uploaded SHA-256 digests in `web/dist/.r2_uploaded.json` (gitignored) so
repeat deployments only upload modified files (typically ~3 s for a code rebuild).
"""

from __future__ import annotations

import argparse
import concurrent.futures
import hashlib
import json
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEB_DIST = ROOT / "web" / "dist"
DEFAULT_BUCKET = "broforce-assets"
CACHE_FILE = WEB_DIST / ".r2_uploaded.json"

CONTENT_TYPES = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".wasm": "application/wasm",
    ".wgsl": "text/plain; charset=utf-8",
    ".wesl": "text/plain; charset=utf-8",
    ".ogg": "audio/ogg",
    ".rgba": "application/octet-stream",
}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def collect_files(include_audio: bool, only_web_assets: bool = False) -> list[tuple[str, Path, str]]:
    items: list[tuple[str, Path, str]] = []
    if not only_web_assets:
        required = [
            ("web/index.html", WEB_DIST / "index.html"),
            ("web/loader.js", WEB_DIST / "loader.js"),
            ("web/pkg/broforce-rs.js", WEB_DIST / "pkg" / "broforce-rs.js"),
            ("web/pkg/broforce-rs_bg.wasm", WEB_DIST / "pkg" / "broforce-rs_bg.wasm"),
        ]
        for key, p in required:
            if not p.exists():
                raise SystemExit(f"Missing {p} — run `make build-wasm` first.")
            items.append((key, p, CONTENT_TYPES[p.suffix]))

        shaders_dir = WEB_DIST / "assets" / "shaders"
        if shaders_dir.is_dir():
            for p in sorted(shaders_dir.iterdir()):
                if p.is_file() and p.suffix in (".wgsl", ".wesl"):
                    items.append((f"web/assets/shaders/{p.name}", p, CONTENT_TYPES[p.suffix]))

    web_assets = WEB_DIST / "web-assets"
    if web_assets.is_dir():
        for p in sorted(web_assets.rglob("*")):
            if not p.is_file():
                continue
            if p.suffix == ".ogg" and not include_audio:
                continue
            ct = CONTENT_TYPES.get(p.suffix)
            if not ct:
                continue
            rel = p.relative_to(web_assets).as_posix()
            items.append((f"web/web-assets/{rel}", p, ct))

    return items


def upload_one(bucket: str, key: str, path: Path, ct: str, dry_run: bool) -> tuple[str, int]:
    size = path.stat().st_size
    cmd = [
        "cf",
        "r2",
        "objects",
        "put",
        key,
        "--bucket-name",
        bucket,
        "--file",
        str(path),
        "--content-type",
        ct,
        "--content-length",
        str(size),
    ]
    if dry_run:
        cmd.append("--dry-run")
    for attempt in range(3):
        res = subprocess.run(cmd, capture_output=True, text=True, check=False)
        if res.returncode == 0:
            return key, size
        if attempt < 2:
            time.sleep(0.5 * (attempt + 1))
        else:
            raise RuntimeError(
                f"Failed uploading {key} (exit {res.returncode}): {res.stderr.strip()}"
            )
    return key, size


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bucket", default=DEFAULT_BUCKET)
    parser.add_argument("--workers", type=int, default=12)
    parser.add_argument("--force", action="store_true", help="Re-upload even unchanged files")
    parser.add_argument("--skip-audio", action="store_true", help="Skip .ogg audio files")
    parser.add_argument("--only-web-assets", action="store_true", help="Upload only web-assets/")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    cache: dict[str, str] = {}
    if not args.force and CACHE_FILE.exists():
        try:
            cache = json.loads(CACHE_FILE.read_text(encoding="utf-8"))
        except Exception:
            cache = {}

    all_items = collect_files(
        include_audio=not args.skip_audio,
        only_web_assets=args.only_web_assets,
    )
    todo: list[tuple[str, Path, str, str]] = []
    for key, path, ct in all_items:
        digest = sha256_file(path)
        if not args.force and cache.get(key) == digest:
            continue
        todo.append((key, path, ct, digest))

    total_bytes = sum(p.stat().st_size for _, p, _, _ in todo)
    print(
        f"Web R2 sync: {len(todo)}/{len(all_items)} file(s) to upload "
        f"({total_bytes / 1048576:.2f} MB) -> r2://{args.bucket}/web/ "
        f"({args.workers} workers)"
    )
    if not todo:
        print("Everything up to date.")
        return

    lock = threading.Lock()
    done = 0
    bytes_done = 0
    t0 = time.monotonic()

    def run(item: tuple[str, Path, str, str]) -> None:
        nonlocal done, bytes_done
        key, path, ct, digest = item
        _, sz = upload_one(args.bucket, key, path, ct, args.dry_run)
        with lock:
            done += 1
            bytes_done += sz
            if not args.dry_run:
                cache[key] = digest
                if done % 100 == 0 or done == len(todo):
                    CACHE_FILE.write_text(json.dumps(cache), encoding="utf-8")
            if done <= 6 or done % 100 == 0 or done == len(todo) or sz > 1_000_000:
                elapsed = max(0.1, time.monotonic() - t0)
                print(
                    f"  [{done}/{len(todo)}] {key} "
                    f"({bytes_done / 1048576:.1f}/{total_bytes / 1048576:.1f} MB, "
                    f"{elapsed:.1f}s)"
                )

    with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
        futs = [pool.submit(run, item) for item in todo]
        for f in concurrent.futures.as_completed(futs):
            f.result()

    if not args.dry_run:
        CACHE_FILE.write_text(json.dumps(cache), encoding="utf-8")
    print(f"Done in {time.monotonic() - t0:.1f}s.")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
