#!/usr/bin/env python3
"""Generate and apply a vivid complementary ('colorful') Smart Theme palette."""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
import tomllib
from pathlib import Path

from PIL import Image
from materialyoucolor.hct import Hct
from materialyoucolor.quantize import QuantizeCelebi
from materialyoucolor.score.score import Score
from materialyoucolor.utils.color_utils import argb_from_rgb, rgba_from_argb
from materialyoucolor.utils.math_utils import difference_degrees, rotation_direction, sanitize_degrees_double

CHROMA_THRESHOLD = 10.0
LUMINANCE_THRESHOLD = 0.55

TOKEN_RE = re.compile(r"\{\{\s*colors\.(\w+)\.(default|dark|light)\.(hex|hex_stripped|red|green|blue)\s*\}\}")
IMAGE_RE = re.compile(r"\{\{\s*image\s*\}\}")


def argb_to_hex(argb: int) -> str:
    r, g, b = map(round, rgba_from_argb(argb)[:3])
    return "#{:02X}{:02X}{:02X}".format(max(0, min(255, r)), max(0, min(255, g)), max(0, min(255, b)))


def hex_to_argb(hex_code: str) -> int:
    code = hex_code.lstrip("#")
    return argb_from_rgb(int(code[0:2], 16), int(code[2:4], 16), int(code[4:6], 16))


def hex_to_rgb(hex_code: str) -> tuple[int, int, int]:
    code = hex_code.lstrip("#")
    return int(code[0:2], 16), int(code[2:4], 16), int(code[4:6], 16)


def hct_hex(hue: float, chroma: float, tone: float) -> str:
    return argb_to_hex(Hct.from_hct(sanitize_degrees_double(hue), max(0.0, chroma), max(0.0, min(100.0, tone))).to_int())


def relative_luminance(hex_code: str) -> float:
    def channel(c: int) -> float:
        v = c / 255.0
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4

    r, g, b = hex_to_rgb(hex_code)
    return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)


def contrast_ratio(hex_a: str, hex_b: str) -> float:
    la = relative_luminance(hex_a)
    lb = relative_luminance(hex_b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)


def best_on_color(bg_hex: str, light_fg: str = "#FFFFFF", dark_fg: str = "#111111") -> tuple[str, bool]:
    """Return (best_fg_hex, is_light_fg) maximizing WCAG contrast against bg_hex."""
    if contrast_ratio(bg_hex, light_fg) >= contrast_ratio(bg_hex, dark_fg):
        return light_fg, True
    return dark_fg, False


def mix_hex(hex_a: str, hex_b: str, weight_b: float) -> str:
    ra, ga, ba = hex_to_rgb(hex_a)
    rb, gb, bb = hex_to_rgb(hex_b)
    wa = 1.0 - weight_b
    r = round(ra * wa + rb * weight_b)
    g = round(ga * wa + gb * weight_b)
    b = round(ba * wa + bb * weight_b)
    return "#{:02X}{:02X}{:02X}".format(max(0, min(255, r)), max(0, min(255, g)), max(0, min(255, b)))


def calculate_optimal_size(width: int, height: int, bitmap_size: int) -> tuple[int, int]:
    image_area = width * height
    bitmap_area = bitmap_size ** 2
    scale = math.sqrt(bitmap_area / image_area) if image_area > bitmap_area else 1.0
    return max(1, round(width * scale)), max(1, round(height * scale))


def harmonize(design_color: int, source_color: int, threshold: float = 100.0, harmony: float = 0.8) -> int:
    from_hct = Hct.from_int(design_color)
    to_hct = Hct.from_int(source_color)
    diff = difference_degrees(from_hct.hue, to_hct.hue)
    rot = min(diff * harmony, threshold)
    output_hue = sanitize_degrees_double(from_hct.hue + rot * rotation_direction(from_hct.hue, to_hct.hue))
    return Hct.from_hct(output_hue, from_hct.chroma, from_hct.tone).to_int()


def boost_chroma_tone(argb: int, chroma: float = 1.0, tone: float = 1.0) -> int:
    hct = Hct.from_int(argb)
    return Hct.from_hct(hct.hue, hct.chroma * chroma, min(100.0, max(0.0, hct.tone * tone))).to_int()


def extract_seed_from_image(image_path: str, size: int = 128) -> tuple[Hct, float, float]:
    with Image.open(image_path) as image:
        if image.format == "GIF":
            image.seek(1)
        if image.mode != "RGB":
            image = image.convert("RGB")
        w, h = image.size
        nw, nh = calculate_optimal_size(w, h, size)
        if nw < w or nh < h:
            image = image.resize((nw, nh), Image.Resampling.BICUBIC)
        pixels = list(image.get_flattened_data() if hasattr(image, "get_flattened_data") else image.getdata())

    lum = sum(0.2126 * r + 0.7152 * g + 0.0722 * b for r, g, b in pixels) / (max(1, len(pixels)) * 255.0)
    colors = QuantizeCelebi(pixels, 128)
    total_pop = sum(colors.values()) or 1
    max_chroma = max((Hct.from_int(c).chroma for c, pop in colors.items() if pop >= total_pop * 0.01), default=0.0)
    argb = Score.score(colors)[0]
    return Hct.from_int(argb), lum, max_chroma


def build_complementary_roles(seed: Hct) -> tuple[dict[str, str], bool]:
    comp_hue = sanitize_degrees_double(seed.hue + 180.0)
    is_light_text = True

    surf_chroma = max(48.0, min(80.0, seed.chroma * 0.9))
    surface = hct_hex(comp_hue, surf_chroma, 26.0)
    surface_dim = hct_hex(comp_hue, surf_chroma, 18.0)
    surface_bright = hct_hex(comp_hue, surf_chroma, 36.0)
    surface_container_lowest = hct_hex(comp_hue, surf_chroma, 15.0)
    surface_container_low = hct_hex(comp_hue, surf_chroma, 22.0)
    surface_container = hct_hex(comp_hue, surf_chroma, 29.0)
    surface_container_high = hct_hex(comp_hue, surf_chroma, 34.0)
    surface_container_highest = hct_hex(comp_hue, surf_chroma, 40.0)
    surface_variant = hct_hex(comp_hue, surf_chroma * 0.75, 36.0)
    on_surface = "#FFFFFF"

    on_surface_variant = mix_hex(on_surface, surface, 0.22)

    accent_chroma = max(55.0, min(90.0, seed.chroma))
    primary_tone = 82.0 if is_light_text else 32.0
    primary = hct_hex(seed.hue, accent_chroma, primary_tone)
    on_primary, _ = best_on_color(primary)

    primary_container_tone = 28.0 if is_light_text else 86.0
    primary_container = hct_hex(seed.hue, max(40.0, seed.chroma * 0.75), primary_container_tone)
    on_primary_container, _ = best_on_color(primary_container)

    sec_hue = sanitize_degrees_double(comp_hue + 30.0)
    secondary = hct_hex(sec_hue, surf_chroma * 0.7, 78.0 if is_light_text else 34.0)
    on_secondary, _ = best_on_color(secondary)
    secondary_container = hct_hex(sec_hue, surf_chroma * 0.55, 32.0 if is_light_text else 84.0)
    on_secondary_container, _ = best_on_color(secondary_container)

    ter_hue = sanitize_degrees_double(seed.hue + 45.0)
    tertiary = hct_hex(ter_hue, accent_chroma * 0.85, 80.0 if is_light_text else 34.0)
    on_tertiary, _ = best_on_color(tertiary)
    tertiary_container = hct_hex(ter_hue, accent_chroma * 0.65, 30.0 if is_light_text else 86.0)
    on_tertiary_container, _ = best_on_color(tertiary_container)

    error = "#FFB4AB" if is_light_text else "#BA1A1A"
    on_error = "#690005" if is_light_text else "#FFFFFF"
    error_container = "#93000A" if is_light_text else "#FFDAD6"
    on_error_container = "#FFDAD6" if is_light_text else "#410002"

    roles = {
        "background": surface,
        "on_background": on_surface,
        "surface": surface,
        "surface_dim": surface_dim,
        "surface_bright": surface_bright,
        "surface_container_lowest": surface_container_lowest,
        "surface_container_low": surface_container_low,
        "surface_container": surface_container,
        "surface_container_high": surface_container_high,
        "surface_container_highest": surface_container_highest,
        "surface_variant": surface_variant,
        "on_surface": on_surface,
        "on_surface_variant": on_surface_variant,
        "outline": mix_hex(on_surface, surface, 0.45),
        "outline_variant": mix_hex(on_surface, surface, 0.72),
        "primary": primary,
        "on_primary": on_primary,
        "primary_container": primary_container,
        "on_primary_container": on_primary_container,
        "primary_fixed": hct_hex(seed.hue, accent_chroma * 0.8, 90.0),
        "primary_fixed_dim": hct_hex(seed.hue, accent_chroma * 0.8, 80.0),
        "on_primary_fixed": "#111111",
        "on_primary_fixed_variant": hct_hex(seed.hue, accent_chroma * 0.8, 30.0),
        "secondary": secondary,
        "on_secondary": on_secondary,
        "secondary_container": secondary_container,
        "on_secondary_container": on_secondary_container,
        "secondary_fixed": hct_hex(sec_hue, surf_chroma * 0.6, 90.0),
        "secondary_fixed_dim": hct_hex(sec_hue, surf_chroma * 0.6, 80.0),
        "on_secondary_fixed": "#111111",
        "on_secondary_fixed_variant": hct_hex(sec_hue, surf_chroma * 0.6, 30.0),
        "tertiary": tertiary,
        "on_tertiary": on_tertiary,
        "tertiary_container": tertiary_container,
        "on_tertiary_container": on_tertiary_container,
        "tertiary_fixed": hct_hex(ter_hue, accent_chroma * 0.7, 90.0),
        "tertiary_fixed_dim": hct_hex(ter_hue, accent_chroma * 0.7, 80.0),
        "on_tertiary_fixed": "#111111",
        "on_tertiary_fixed_variant": hct_hex(ter_hue, accent_chroma * 0.7, 30.0),
        "error": error,
        "on_error": on_error,
        "error_container": error_container,
        "on_error_container": on_error_container,
        "inverse_surface": on_surface,
        "inverse_on_surface": surface,
        "inverse_primary": mix_hex(primary, surface, 0.45),
        "surface_tint": primary,
        "shadow": "#000000",
        "scrim": "#000000",
        "source_color": hct_hex(comp_hue, surf_chroma, 42.0),
    }
    return roles, is_light_text


def render_matugen_templates(
    roles: dict[str, str],
    matugen_config_path: str,
    image_path: str,
    colors_lock_path: str | None = None,
) -> None:
    def render_token(match: re.Match[str]) -> str:
        role, _variant, form = match.groups()
        value = roles.get(role)
        if value is None:
            return match.group(0)
        if form == "hex":
            return value
        if form == "hex_stripped":
            return value.lstrip("#")
        return str(hex_to_rgb(value)["rgb".index(form[0])])

    def render_text(template: str) -> str:
        return IMAGE_RE.sub(image_path, TOKEN_RE.sub(render_token, template))

    config = tomllib.loads(Path(matugen_config_path).read_text(encoding="utf-8"))
    templates = config.get("templates", {})

    if colors_lock_path:
        m3 = templates.get("m3colors")
        if m3:
            source = Path(m3["input_path"]).expanduser()
            if source.is_file():
                target = Path(colors_lock_path).expanduser()
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(render_text(source.read_text(encoding="utf-8")), encoding="utf-8")
        return

    for entry in templates.values():
        source = Path(entry["input_path"]).expanduser()
        target = Path(entry["output_path"]).expanduser()
        if not source.is_file():
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(render_text(source.read_text(encoding="utf-8")), encoding="utf-8")


def write_scss_and_cache(
    roles: dict[str, str],
    darkmode: bool,
    scss_path: str,
    cache_path: str | None,
    termscheme_path: str | None,
    harmony: float,
    harmonize_threshold: float,
    term_fg_boost: float,
) -> None:
    camel = lambda snake: re.sub(r"_([a-z])", lambda m: m.group(1).upper(), snake)
    lines = [f"$darkmode: {darkmode};", "$transparent: False;"]
    for role, value in roles.items():
        if role != "source_color":
            lines.append(f"${camel(role)}: {value.upper()};")

    if darkmode:
        extra = {"success": "#B5CCBA", "onSuccess": "#213528", "successContainer": "#374B3E", "onSuccessContainer": "#D1E9D6"}
    else:
        extra = {"success": "#4F6354", "onSuccess": "#FFFFFF", "successContainer": "#D1E8D5", "onSuccessContainer": "#0C1F13"}
    for role, value in extra.items():
        lines.append(f"${role}: {value};")

    if termscheme_path and Path(termscheme_path).is_file():
        term_source = json.loads(Path(termscheme_path).read_text(encoding="utf-8"))["dark" if darkmode else "light"]
        primary_argb = hex_to_argb(roles["primary"])
        for color, val in term_source.items():
            if color == "term0":
                harmonized = boost_chroma_tone(hex_to_argb(roles["surface_container_low"]), 1.1, 0.95)
            elif color == "term15":
                harmonized = boost_chroma_tone(hex_to_argb(roles["on_surface"]), 1.0, 1.0)
            else:
                harmonized = harmonize(hex_to_argb(val), primary_argb, harmonize_threshold, harmony)
                harmonized = boost_chroma_tone(harmonized, 1.0, 1.0 + (term_fg_boost * (1 if darkmode else -1)))
            lines.append(f"${color}: {argb_to_hex(harmonized)};")

    Path(scss_path).parent.mkdir(parents=True, exist_ok=True)
    Path(scss_path).write_text("\n".join(lines) + "\n", encoding="utf-8")

    if cache_path:
        Path(cache_path).parent.mkdir(parents=True, exist_ok=True)
        Path(cache_path).write_text(roles["primary"].upper(), encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate vivid complementary Smart Theme")
    parser.add_argument("--image", default="", help="Wallpaper image path")
    parser.add_argument("--color", default="", help="Fallback hex color if no image")
    parser.add_argument("--scss", required=True, help="Output material_colors.scss path")
    parser.add_argument("--cache", default="", help="Output color.txt path")
    parser.add_argument("--termscheme", default="", help="Terminal scheme JSON path")
    parser.add_argument("--harmony", type=float, default=0.8)
    parser.add_argument("--harmonize_threshold", type=float, default=100.0)
    parser.add_argument("--term_fg_boost", type=float, default=0.35)
    parser.add_argument("--matugen-config", default=str(Path.home() / ".config/matugen/config.toml"))
    parser.add_argument("--colors-lock", default="", help="Path to colors-lock.json when locked")
    args = parser.parse_args()

    if args.image and Path(args.image).is_file():
        seed, lum, max_chroma = extract_seed_from_image(args.image)
    elif args.color:
        seed = Hct.from_int(hex_to_argb(args.color))
        lum = seed.tone / 100.0
        max_chroma = seed.chroma
    else:
        print("dark:light")
        return 2

    icon_mode = "light" if lum <= LUMINANCE_THRESHOLD else "dark"
    if max_chroma < CHROMA_THRESHOLD or seed.chroma < CHROMA_THRESHOLD:
        print(f"dark:{icon_mode}")
        return 2

    roles, darkmode = build_complementary_roles(seed)
    render_matugen_templates(
        roles=roles,
        matugen_config_path=args.matugen_config,
        image_path=args.image,
        colors_lock_path=args.colors_lock or None,
    )
    write_scss_and_cache(
        roles=roles,
        darkmode=darkmode,
        scss_path=args.scss,
        cache_path=args.cache or None,
        termscheme_path=args.termscheme or None,
        harmony=args.harmony,
        harmonize_threshold=args.harmonize_threshold,
        term_fg_boost=args.term_fg_boost,
    )
    print(f"dark:{icon_mode}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
