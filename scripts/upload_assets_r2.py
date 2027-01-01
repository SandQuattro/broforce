#!/usr/bin/env python3
"""Upload packed Broforce assets (`assets/local/packs/*`) to a private
Cloudflare R2 bucket using the official `cf` CLI.

Uploads every `.tar.gz` pack referenced by `manifest.json` first and uploads
`manifest.json` last so clients never observe a manifest pointing at missing
objects.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_PACKS_DIR = ROOT / "assets" / "local" / "packs"
DEFAULT_BUCKET = "broforce-assets"
MAX_SINGLE_PUT_BYTES = 300 * 1024 * 1024  # Cloudflare R2 REST single-PUT limit


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def upload_object(
    bucket: str,
    key: str,
    file_path: Path,
    content_type: str,
    dry_run: bool,
) -> None:
    size = file_path.stat().st_size
    if size > MAX_SINGLE_PUT_BYTES:
        raise SystemExit(
            f"{file_path.name} is {size / (1024 * 1024):.1f} MB, exceeding Cloudflare "
            "R2 single-PUT limit (300 MB). Split the pack in scripts/pack_assets.py."
        )
    cmd = [
        "cf",
        "r2",
        "objects",
        "put",
        key,
        "--bucket-name",
        bucket,
        "--file",
        str(file_path),
        "--content-type",
        content_type,
        "--content-length",
        str(size),
    ]
    if dry_run:
        cmd.append("--dry-run")
    print(f"Uploading {key:28s} ({size / (1024 * 1024):6.2f} MB) -> r2://{bucket}/{key}")
    result = subprocess.run(cmd, check=False)
    if result.returncode != 0:
        raise SystemExit(f"Upload failed for {key} (exit code {result.returncode})")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bucket", default=DEFAULT_BUCKET, help="R2 bucket name")
    parser.add_argument(
        "--packs-dir",
        type=Path,
        default=DEFAULT_PACKS_DIR,
        help="Directory containing manifest.json and .tar.gz packs",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Preview `cf r2 objects put` requests without uploading",
    )
    parser.add_argument(
        "--skip-verify",
        action="store_true",
        help="Skip local SHA-256 verification before upload",
    )
    args = parser.parse_args()

    manifest_path = args.packs_dir / "manifest.json"
    if not manifest_path.exists():
        raise SystemExit(
            f"Missing {manifest_path}. Run `make pack-assets` first."
        )

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    packs = manifest.get("packs", [])
    if not packs:
        raise SystemExit(f"No packs found in {manifest_path}")

    for pack in packs:
        file_name = pack["file"]
        file_path = args.packs_dir / file_name
        if not file_path.exists():
            raise SystemExit(f"Missing pack file: {file_path}")
        size = file_path.stat().st_size
        if size != pack["bytes"]:
            raise SystemExit(
                f"Size mismatch for {file_name}: expected {pack['bytes']}, got {size}"
            )
        if not args.skip_verify:
            digest = sha256_file(file_path)
            if digest != pack["sha256"]:
                raise SystemExit(
                    f"SHA-256 mismatch for {file_name}: expected {pack['sha256']}, got {digest}"
                )

    for pack in packs:
        file_name = pack["file"]
        upload_object(
            bucket=args.bucket,
            key=file_name,
            file_path=args.packs_dir / file_name,
            content_type="application/gzip",
            dry_run=args.dry_run,
        )

    upload_object(
        bucket=args.bucket,
        key="manifest.json",
        file_path=manifest_path,
        content_type="application/json; charset=utf-8",
        dry_run=args.dry_run,
    )
    print(f"\nDone: {len(packs)} packs + manifest.json uploaded to r2://{args.bucket}.")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
