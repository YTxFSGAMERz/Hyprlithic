#!/usr/bin/env python3
"""Extract raw GLSL shader sources from Qt .frag.qsb files and copy compositor GLSL.

Qt 6 .qsb files use qCompress framing: a 4-byte big-endian uncompressed length
followed by a zlib-compressed serialized QShader (QDataStream). Within the
decompressed blob, each GLSL variant is stored as a 4-byte big-endian
QByteArray length prefix followed by UTF-8 source starting with `#version ...`.

Because 9 transition QSBs were compiled without a `#version 300 es` variant,
this script selects variants in preference order:
    300 es -> 150 -> 100 -> 120
and records the exact version and uniform layout of every extracted shader.
"""

from __future__ import annotations

import argparse
import re
import shutil
import struct
import sys
import zlib
from pathlib import Path

PREFERRED_VERSIONS = ("300 es", "150", "100", "120")

VERSION_RE = re.compile(rb"#version ([0-9]+(?: es)?)[^\n\x00]*")
STRUCT_BUF_RE = re.compile(r"struct\s+buf\s*\{([^}]*)\}\s*;", re.DOTALL)
UNIFORM_BUF_RE = re.compile(r"\buniform\s+buf\s+([A-Za-z_][A-Za-z0-9_]*)\s*;")
SAMPLER_RE = re.compile(
    r"\buniform\s+(?:(?:highp|mediump|lowp)\s+)?([iu]?sampler\w*)\s+([A-Za-z_][A-Za-z0-9_]*)\s*;"
)
OTHER_UNIFORM_RE = re.compile(
    r"\buniform\s+(?:(?:highp|mediump|lowp)\s+)?([A-Za-z_][A-Za-z0-9_]*)\s+([A-Za-z_][A-Za-z0-9_]*)\s*;"
)


def extract_variants(qsb_path: Path) -> list[tuple[str, str]]:
    """Return list of (glsl_version, source_text) from a Qt .qsb file."""
    raw = qsb_path.read_bytes()
    if len(raw) < 6:
        raise ValueError(f"{qsb_path}: file too small ({len(raw)} bytes)")

    expected_len = struct.unpack(">I", raw[:4])[0]
    data = zlib.decompress(raw[4:])
    if len(data) != expected_len:
        raise ValueError(
            f"{qsb_path}: decompressed size mismatch (got {len(data)}, header {expected_len})"
        )

    variants: list[tuple[str, str]] = []
    for match in VERSION_RE.finditer(data):
        pos = match.start()
        if pos < 4:
            continue
        byte_len = struct.unpack(">I", data[pos - 4 : pos])[0]
        if byte_len == 0 or pos + byte_len > len(data):
            continue
        chunk = data[pos : pos + byte_len]
        if b"\x00" in chunk:
            continue
        try:
            text = chunk.decode("utf-8")
        except UnicodeDecodeError:
            continue
        if not text.startswith("#version ") or "void main" not in text:
            continue
        ver = match.group(1).decode("ascii")
        variants.append((ver, text))

    if not variants:
        raise ValueError(f"{qsb_path}: no valid GLSL variants found")
    return variants


def select_best_variant(variants: list[tuple[str, str]]) -> tuple[str, str]:
    """Pick the highest-priority GLSL variant matching PREFERRED_VERSIONS."""
    by_ver: dict[str, str] = {}
    for ver, src in variants:
        by_ver.setdefault(ver, src)
    for pref in PREFERRED_VERSIONS:
        if pref in by_ver:
            return pref, by_ver[pref]
    return variants[0]


def validate_glsl(path: Path, text: str) -> None:
    if not text.startswith("#version "):
        raise ValueError(f"{path}: does not start with #version")
    if "void main" not in text:
        raise ValueError(f"{path}: missing void main")
    if text.count("{") != text.count("}"):
        raise ValueError(f"{path}: unbalanced braces")


def inspect_uniforms(text: str) -> dict[str, object]:
    ver_line = text.splitlines()[0].strip()
    buf_fields: list[str] = []
    m_buf = STRUCT_BUF_RE.search(text)
    if m_buf:
        for line in m_buf.group(1).splitlines():
            clean = line.strip().rstrip(";").strip()
            if clean:
                buf_fields.append(clean)

    m_inst = UNIFORM_BUF_RE.search(text)
    buf_instance = m_inst.group(1) if m_inst else None

    samplers = [f"{t} {n}" for t, n in SAMPLER_RE.findall(text)]
    sampler_names = {n for _, n in SAMPLER_RE.findall(text)}
    other_uniforms = []
    for t, n in OTHER_UNIFORM_RE.findall(text):
        if t == "buf" or n in sampler_names:
            continue
        other_uniforms.append(f"{t} {n}")

    return {
        "version": ver_line,
        "buf_instance": buf_instance,
        "buf_fields": buf_fields,
        "samplers": samplers,
        "other_uniforms": other_uniforms,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parents[3],
        help="Repository root directory (defaults to 3 levels above script)",
    )
    args = parser.parse_args()
    root = args.repo_root.resolve()

    jobs = [
        (
            "transitions",
            root / "config/quickshell/hyprlithic/modules/ii/background/shaders",
            root / "native/render/shaders/transitions",
        ),
        (
            "visualizer",
            root / "config/quickshell/hyprlithic/modules/ii/background/widgets/visualizer/shaders",
            root / "native/render/shaders/visualizer",
        ),
    ]
    compositor_src = (
        root / "config/quickshell/hyprlithic/services/hyprlandAntiFlashbangShader"
    )
    compositor_dst = root / "native/render/shaders/compositor"

    total_qsb = 0
    for group, src_dir, dst_dir in jobs:
        if not src_dir.is_dir():
            raise FileNotFoundError(f"missing source directory: {src_dir}")
        dst_dir.mkdir(parents=True, exist_ok=True)
        qsb_files = sorted(src_dir.glob("*.frag.qsb"))
        print(f"=== {group} ({len(qsb_files)} .frag.qsb) ===")
        for qsb in qsb_files:
            total_qsb += 1
            variants = extract_variants(qsb)
            all_vers = [v for v, _ in variants]
            chosen_ver, text = select_best_variant(variants)
            out_text = text.rstrip() + "\n"
            out_name = qsb.name[: -len(".qsb")]
            out_path = dst_dir / out_name
            validate_glsl(out_path, out_text)
            out_path.write_text(out_text, encoding="utf-8")

            info = inspect_uniforms(out_text)
            print(
                f"  {out_name}: selected={chosen_ver} (available={all_vers})"
                f" buf={info['buf_instance']} fields={info['buf_fields']}"
                f" samplers={info['samplers']}"
                + (
                    f" other_uniforms={info['other_uniforms']}"
                    if info["other_uniforms"]
                    else ""
                )
            )

    compositor_dst.mkdir(parents=True, exist_ok=True)
    comp_files = sorted(compositor_src.glob("anti-flashbang*.glsl"))
    print(f"=== compositor ({len(comp_files)} .glsl) ===")
    for src in comp_files:
        dst = compositor_dst / src.name
        shutil.copy2(src, dst)
        text = dst.read_text(encoding="utf-8")
        validate_glsl(dst, text)
        info = inspect_uniforms(text)
        print(
            f"  {src.name}: version={info['version']}"
            f" samplers={info['samplers']}"
            + (
                f" other_uniforms={info['other_uniforms']}"
                if info["other_uniforms"]
                else ""
            )
        )

    print(f"Extracted {total_qsb} QSB shaders and copied {len(comp_files)} compositor shaders.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
