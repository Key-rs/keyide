"""量 IDE 截图上工具窗口竖条的几何真值（PLAN.md §2.5 第 4 档）。

用法：python tools/measure_stripe.py <截图.jpg> [--row 400] [--center 900]

输出四组数：竖条宽度、按钮间距与图标本体、选中块矩形、标题栏与状态栏高度。
只读像素，不做判断——数值抄进 PLAN 的真值表时由人负责标出处。
"""

import argparse
from pathlib import Path

from PIL import Image

LIFT_GLYPH = 3.0
LIFT_BLOCK = 6.0


def lum(px, x, y):
    r, g, b = px[x, y]
    return (r + g + b) / 3.0


def hexof(px, x, y):
    return "#%02X%02X%02X" % px[x, y]


def run_length(px, y, x0, limit, step, tol):
    """从 x0 沿 step 方向与首像素同色（容差 tol）的游程长度，即竖条宽度。"""
    first = px[x0, y]
    n, x = 0, x0
    while (x < limit) if step > 0 else (x > limit):
        if max(abs(a - b) for a, b in zip(px[x, y], first)) > tol:
            break
        n += 1
        x += step
    return n, hexof(px, x0, y)


def base_level(px, x0, x1, y0, y1):
    """竖条底色：整列亮度的众数近似（取中位数，图标只占少数行）。"""
    vals = sorted(lum(px, (x0 + x1) // 2, y) for y in range(y0, y1))
    return vals[len(vals) // 2]


def bands(px, x0, x1, y0, y1, lift, min_len):
    """竖条内亮度抬升的连续行段 = 字形带或色块带。"""
    rows = [sum(lum(px, x, y) for x in range(x0 + 2, x1 - 2)) / (x1 - x0 - 4) for y in range(y0, y1)]
    floor = sorted(rows)[len(rows) // 2]
    out, start = [], None
    for i, v in enumerate(rows):
        on = v > floor + lift
        if on and start is None:
            start = i
        elif not on and start is not None:
            if i - start >= min_len:
                out.append((start + y0, i - 1 + y0))
            start = None
    if start is not None:
        out.append((start + y0, len(rows) - 1 + y0))
    return out


def pitch_report(label, found):
    print(f"--- {label}")
    prev = None
    for a, b in found:
        span = f" gap={a - prev[1] - 1:3d} pitch={a - prev[0]:3d}" if prev else ""
        print(f"  y {a:4d}-{b:4d} h={b - a + 1:2d} mid={(a + b) / 2:7.1f}{span}")
        prev = (a, b)


def block_extent(px, x0, x1, y, base, tol):
    """某一行里偏离底色超过 tol 的横向范围，用来量选中块的宽。"""
    hit = [x for x in range(x0, x1) if abs(lum(px, x, y) - base) > tol]
    return (hit[0], hit[-1], len(hit)) if hit else None


def column_segments(px, x, y0, y1, tol):
    segs, prev = [], None
    for y in range(y0, y1):
        c = px[x, y]
        if prev is None or max(abs(a - b) for a, b in zip(c, prev)) > tol:
            segs.append([y, y, c])
            prev = c
        else:
            segs[-1][1] = y
    return [s for s in segs if s[1] - s[0] >= 1]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("image", type=Path)
    ap.add_argument("--row", type=int, default=400, help="量竖条宽度所用的采样行")
    ap.add_argument("--center", type=int, default=900, help="量标题栏/状态栏的中列 x")
    ap.add_argument("--width", type=int, default=41, help="假定的竖条宽度")
    args = ap.parse_args()

    img = Image.open(args.image).convert("RGB")
    w, h = img.size
    px = img.load()
    print(f"image {w}x{h}")

    segs = column_segments(px, args.center, 0, h, 5)
    top, bottom = segs[0], segs[-1]
    chrome_top = top[0] + (top[1] - top[0] + 1)
    chrome_bottom = bottom[0]
    print(f"--- center column x={args.center}: first y{top[0]}..{top[1]} h={top[1] - top[0] + 1} {hexof(px, args.center, top[0])}"
          f" / last y{bottom[0]}..{bottom[1]} h={bottom[1] - bottom[0] + 1} {hexof(px, args.center, bottom[0])}")

    left_w, left_c = run_length(px, args.row, 0, w, 1, 5)
    right_w, right_c = run_length(px, args.row, w - 1, -1, -1, 5)
    print(f"--- stripe width @y={args.row}: left {left_w}px {left_c} / right {right_w}px {right_c}")

    for name, x0, x1 in (("LEFT", 0, args.width), ("RIGHT", w - args.width, w)):
        b = base_level(px, x0, x1, chrome_top, chrome_bottom)
        pitch_report(
            f"{name} stripe glyph bands (base {b:.1f})",
            bands(px, x0, x1, chrome_top, chrome_bottom, LIFT_GLYPH, 4),
        )
        for a, bb in bands(px, x0, x1, chrome_top, chrome_bottom, LIFT_BLOCK, 12):
            ext = block_extent(px, x0, x1, (a + bb) // 2, b, 6)
            if ext:
                print(f"  block y {a}-{bb} h={bb - a + 1} spans x{ext[0]}..{ext[1]} width {ext[2]}px")


if __name__ == "__main__":
    main()
