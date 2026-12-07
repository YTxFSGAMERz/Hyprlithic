#!/usr/bin/env python3
"""Classify wallpaper images as 'dark' or 'light' by perceived luminance, with disk cache."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

THRESHOLD = 0.55
CACHE_PATH = Path.home() / ".cache" / "hyprlithic" / "wallpaper-luminance.json"
IMAGE_EXTS = {".jpg", ".jpeg", ".png", ".webp", ".bmp", ".gif", ".avif", ".tiff"}


def compute_luminance(path: Path) -> str:
    try:
        from PIL import Image

        with Image.open(path) as im:
            rgb = im.convert("RGB").resize((64, 64))
            pixels = list(rgb.get_flattened_data() if hasattr(rgb, "get_flattened_data") else rgb.getdata())
        if not pixels:
            return "dark"
        lum = sum(0.2126 * r + 0.7152 * g + 0.0722 * b for r, g, b in pixels) / (len(pixels) * 255.0)
        return "light" if lum > THRESHOLD else "dark"
    except Exception:
        return "dark"


def load_cache() -> dict[str, dict]:
    try:
        if CACHE_PATH.exists():
            data = json.loads(CACHE_PATH.read_text(encoding="utf-8"))
            if isinstance(data, dict):
                return data
    except Exception:
        pass
    return {}


def save_cache(cache: dict[str, dict]) -> None:
    try:
        CACHE_PATH.parent.mkdir(parents=True, exist_ok=True)
        tmp = CACHE_PATH.with_suffix(".tmp")
        tmp.write_text(json.dumps(cache), encoding="utf-8")
        tmp.replace(CACHE_PATH)
    except Exception:
        pass


def classify_paths(paths: list[str]) -> dict[str, str]:
    cache = load_cache()
    dirty = False
    results: dict[str, str] = {}

    for raw in paths:
        if not raw:
            continue
        p = Path(raw)
        if not p.is_file() or p.suffix.lower() not in IMAGE_EXTS:
            continue
        key = str(p)
        try:
            mtime = p.stat().st_mtime_ns
        except OSError:
            continue
        entry = cache.get(key)
        if isinstance(entry, dict) and entry.get("mtime") == mtime and entry.get("mode") in ("dark", "light"):
            results[key] = entry["mode"]
        else:
            mode = compute_luminance(p)
            cache[key] = {"mtime": mtime, "mode": mode}
            results[key] = mode
            dirty = True

    if dirty:
        save_cache(cache)
    return results


def main() -> int:
    args = sys.argv[1:]
    if not args:
        print("{}")
        return 0

    if args[0] == "--single" and len(args) >= 2:
        p = Path(args[1])
        res = classify_paths([str(p)])
        print(res.get(str(p), "dark"))
        return 0

    if args[0] == "--dir" and len(args) >= 2:
        d = Path(args[1])
        if not d.is_dir():
            print("{}")
            return 0
        paths = [str(f) for f in d.iterdir() if f.is_file() and f.suffix.lower() in IMAGE_EXTS]
        print(json.dumps(classify_paths(paths)))
        return 0

    print(json.dumps(classify_paths(args)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
