#!/usr/bin/env python3
"""Reusable UI screenshot measurement / pixel-diff tool (G-1).

Usage:
  python tools/ui_regression.py diff --ref A.png --after B.png [--threshold 8] [--out diff.json]
  python tools/ui_regression.py sample --image A.png --points "10,20;30,40" [--out sample.json]
  python tools/ui_regression.py crop --image A.png --box "x,y,w,h" --out crop.png
  python tools/ui_regression.py size --image A.png

The diff definition matches `keyide_ui::components::gallery::diff_rgba`:
a pixel differs when any RGBA channel delta exceeds the threshold.
Screenshots are evidence only and must not be committed to the repository.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

try:
    from PIL import Image
except ImportError:  # pragma: no cover - environment guard
    Image = None


def _require_pil() -> None:
    if Image is None:
        raise SystemExit("Pillow (PIL) is required: pip install pillow")


def _rgba(path: Path) -> "Image.Image":
    _require_pil()
    return Image.open(path).convert("RGBA")


def _hex(rgba: tuple[int, int, int, int]) -> str:
    return "#{:02X}{:02X}{:02X}".format(rgba[0], rgba[1], rgba[2]) + (
        f"{rgba[3]:02X}" if rgba[3] != 255 else ""
    )


def cmd_size(args: argparse.Namespace) -> int:
    image = _rgba(Path(args.image))
    print(json.dumps({"width": image.width, "height": image.height}))
    return 0


def cmd_sample(args: argparse.Namespace) -> int:
    image = _rgba(Path(args.image))
    points = []
    for raw in args.points.split(";"):
        raw = raw.strip()
        if not raw:
            continue
        x_text, y_text = raw.split(",")
        x, y = int(x_text), int(y_text)
        if not (0 <= x < image.width and 0 <= y < image.height):
            raise SystemExit(f"point out of bounds: {x},{y} for {image.width}x{image.height}")
        rgba = image.getpixel((x, y))
        points.append({"x": x, "y": y, "rgb": list(rgba[:3]), "hex": _hex(rgba)})
    payload = {"image": str(args.image), "width": image.width, "height": image.height, "points": points}
    text = json.dumps(payload, ensure_ascii=False, indent=2)
    if args.out:
        Path(args.out).write_text(text, encoding="utf-8")
    print(text)
    return 0


def cmd_crop(args: argparse.Namespace) -> int:
    image = _rgba(Path(args.image))
    x, y, w, h = (int(part) for part in args.box.split(","))
    if x < 0 or y < 0 or w <= 0 or h <= 0 or x + w > image.width or y + h > image.height:
        raise SystemExit("crop box out of bounds")
    image.crop((x, y, x + w, y + h)).save(args.out)
    return 0


def cmd_diff(args: argparse.Namespace) -> int:
    ref = _rgba(Path(args.ref))
    after = _rgba(Path(args.after))
    threshold = int(args.threshold)
    size_match = ref.size == after.size
    if not size_match:
        payload = {
            "size_match": False,
            "ref_size": [ref.width, ref.height],
            "after_size": [after.width, after.height],
        }
        text = json.dumps(payload, ensure_ascii=False, indent=2)
        if args.out:
            Path(args.out).write_text(text, encoding="utf-8")
        print(text)
        return 2

    width, height = ref.size
    ref_px = ref.load()
    after_px = after.load()
    differ = 0
    max_delta = 0
    total_delta = 0
    bbox = [width, height, -1, -1]
    changed_samples = []
    for y in range(height):
        for x in range(width):
            a = ref_px[x, y]
            b = after_px[x, y]
            deltas = [abs(int(a[i]) - int(b[i])) for i in range(4)]
            pixel_max = max(deltas)
            max_delta = max(max_delta, pixel_max)
            total_delta += sum(deltas)
            if pixel_max > threshold:
                differ += 1
                bbox[0] = min(bbox[0], x)
                bbox[1] = min(bbox[1], y)
                bbox[2] = max(bbox[2], x)
                bbox[3] = max(bbox[3], y)
                if len(changed_samples) < 12:
                    changed_samples.append(
                        {
                            "x": x,
                            "y": y,
                            "ref": _hex(a),
                            "after": _hex(b),
                            "max_delta": pixel_max,
                        }
                    )
    total_pixels = width * height
    payload = {
        "size_match": True,
        "width": width,
        "height": height,
        "threshold": threshold,
        "total_pixels": total_pixels,
        "differing_pixels": differ,
        "diff_ratio": differ / total_pixels if total_pixels else 0.0,
        "max_channel_delta": max_delta,
        "mean_channel_delta": total_delta / (total_pixels * 4) if total_pixels else 0.0,
        "diff_bbox": bbox if differ else None,
        "samples": changed_samples,
        "passed": differ == 0,
    }
    text = json.dumps(payload, ensure_ascii=False, indent=2)
    if args.out:
        Path(args.out).write_text(text, encoding="utf-8")
    print(text)
    return 0 if differ == 0 else 1


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    p_size = sub.add_parser("size")
    p_size.add_argument("--image", required=True)
    p_size.set_defaults(func=cmd_size)

    p_sample = sub.add_parser("sample")
    p_sample.add_argument("--image", required=True)
    p_sample.add_argument("--points", required=True)
    p_sample.add_argument("--out")
    p_sample.set_defaults(func=cmd_sample)

    p_crop = sub.add_parser("crop")
    p_crop.add_argument("--image", required=True)
    p_crop.add_argument("--box", required=True)
    p_crop.add_argument("--out", required=True)
    p_crop.set_defaults(func=cmd_crop)

    p_diff = sub.add_parser("diff")
    p_diff.add_argument("--ref", required=True)
    p_diff.add_argument("--after", required=True)
    p_diff.add_argument("--threshold", default=8)
    p_diff.add_argument("--out")
    p_diff.set_defaults(func=cmd_diff)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
