"""无损抓取指定窗口的客户区，存成 PNG 供 `tools/measure_stripe.py` 量。

用法：
    python tools/grab_window.py --list
    python tools/grab_window.py <匹配串> <输出.png>

匹配串同时试窗口标题与进程映像路径（不区分大小写），命中必须恰好一个。
抓 keyide 自己请用路径片段（例如 `debug\\keyide.exe`）而不是 `keyide`：
CLion 打开本工程时窗口标题里也带 keyide，两个窗口会一起命中。

为什么不用整屏截图，也不用 Computer Use 那张：
* Computer Use 给的是 JPEG，色度抽样会把窗口边缘几像素染上强调色残影——同一根竖条
  在 JPEG 上量出 39~41 的浮动，在 PNG 上是干净的 41。量尺寸只能用无损图。
* 整屏截图会拍到压在上面的窗口（实测桌面宠物正好盖住右竖条中段，凭空多出两段"亮带"）。
  这里走 `PrintWindow(PW_RENDERFULLCONTENT)`，取的是窗口自己的画面，跟遮挡无关。

只读窗口画面，不发任何输入，也不动焦点。
"""

import argparse
import ctypes
import sys
from ctypes import wintypes
from pathlib import Path

from PIL import Image

# 窗口标题里有中文，管道默认跟着系统代码页走，不重设就输出乱码。
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
sys.stderr.reconfigure(encoding="utf-8", errors="replace")

user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32
kernel32 = ctypes.windll.kernel32

PW_RENDERFULLCONTENT = 2
DIB_RGB_COLORS = 0


class RECT(ctypes.Structure):
    _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                ("right", ctypes.c_long), ("bottom", ctypes.c_long)]


class POINT(ctypes.Structure):
    _fields_ = [("x", ctypes.c_long), ("y", ctypes.c_long)]


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [("biSize", wintypes.DWORD), ("biWidth", ctypes.c_long),
                ("biHeight", ctypes.c_long), ("biPlanes", wintypes.WORD),
                ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD),
                ("biSizeImage", wintypes.DWORD), ("biXPelsPerMeter", ctypes.c_long),
                ("biYPelsPerMeter", ctypes.c_long), ("biClrUsed", wintypes.DWORD),
                ("biClrImportant", wintypes.DWORD)]


def process_path(hwnd: int) -> str:
    """窗口所属进程的可执行文件全路径，取不到就返回空串。"""
    pid = wintypes.DWORD()
    user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    # PROCESS_QUERY_LIMITED_INFORMATION
    handle = kernel32.OpenProcess(0x1000, False, pid.value)
    if not handle:
        return ""
    try:
        buf = ctypes.create_unicode_buffer(4096)
        size = wintypes.DWORD(len(buf))
        if not kernel32.QueryFullProcessImageNameW(handle, 0, buf, ctypes.byref(size)):
            return ""
        return buf.value
    finally:
        kernel32.CloseHandle(handle)


def visible_windows() -> list[tuple[int, str, str]]:
    out: list[tuple[int, str, str]] = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(hwnd, _):
        if not user32.IsWindowVisible(hwnd):
            return True
        length = user32.GetWindowTextLengthW(hwnd)
        title = ctypes.create_unicode_buffer(length + 1)
        user32.GetWindowTextW(hwnd, title, length + 1)
        rect = RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(rect))
        # 只留真正有画面的窗口，过滤掉零尺寸的工具窗口与影子窗口。
        if rect.right - rect.left > 1 and rect.bottom - rect.top > 1:
            out.append((hwnd, title.value, process_path(hwnd)))
        return True

    user32.EnumWindows(each, 0)
    return out


def capture_client(hwnd: int) -> tuple[Image.Image, dict]:
    """抓整窗画面再裁到客户区：PrintWindow 只能按窗口矩形画，客户区原点要自己算。"""
    window = RECT()
    if not user32.GetWindowRect(hwnd, ctypes.byref(window)):
        raise ctypes.WinError(ctypes.get_last_error())
    width, height = window.right - window.left, window.bottom - window.top

    client = RECT()
    if not user32.GetClientRect(hwnd, ctypes.byref(client)):
        raise ctypes.WinError(ctypes.get_last_error())
    origin = POINT(0, 0)
    user32.ClientToScreen(hwnd, ctypes.byref(origin))
    # 客户区在整窗画面里的偏移。窗口越出屏幕时窗口矩形是负的，所以要减。
    offset = (origin.x - window.left, origin.y - window.top)

    screen = user32.GetDC(0)
    memory = gdi32.CreateCompatibleDC(screen)
    bitmap = gdi32.CreateCompatibleBitmap(screen, width, height)
    previous = gdi32.SelectObject(memory, bitmap)
    try:
        if not user32.PrintWindow(hwnd, memory, PW_RENDERFULLCONTENT):
            raise OSError("PrintWindow 返回 0：这个窗口可能不支持按自身画面重绘")
        header = BITMAPINFOHEADER()
        header.biSize = ctypes.sizeof(BITMAPINFOHEADER)
        header.biWidth = width
        # 负高度 = 自上而下的行序，省一次翻转。
        header.biHeight = -height
        header.biPlanes = 1
        header.biBitCount = 32
        header.biCompression = 0
        buffer = ctypes.create_string_buffer(width * height * 4)
        if not gdi32.GetDIBits(memory, bitmap, 0, height, buffer, ctypes.byref(header), DIB_RGB_COLORS):
            raise OSError("GetDIBits 失败")
        image = Image.frombytes("RGBA", (width, height), buffer.raw, "raw", "BGRA", 0, 1)
    finally:
        gdi32.SelectObject(memory, previous)
        gdi32.DeleteObject(bitmap)
        gdi32.DeleteDC(memory)
        user32.ReleaseDC(0, screen)

    cropped = image.crop((offset[0], offset[1], offset[0] + client.right, offset[1] + client.bottom))
    info = {
        "window": (window.left, window.top, width, height),
        "client": (origin.x, origin.y, client.right, client.bottom),
        "offset": offset,
    }
    return cropped.convert("RGB"), info


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("pattern", nargs="?")
    ap.add_argument("out", nargs="?", type=Path)
    ap.add_argument("--list", action="store_true", help="列出当前可见窗口")
    args = ap.parse_args()

    found = visible_windows()
    if args.list:
        for hwnd, title, path in found:
            print(f"{hwnd:10} {title!r:40} {path}")
        return 0
    if not args.pattern or not args.out:
        ap.error("需要 <匹配串> <输出.png>，或改用 --list")

    needle = args.pattern.lower()
    hits = [w for w in found if needle in w[1].lower() or needle in w[2].lower()]
    if len(hits) != 1:
        print(f"匹配 {args.pattern!r} 命中 {len(hits)} 个窗口，需要恰好 1 个：", file=sys.stderr)
        for hwnd, title, path in hits:
            print(f"  {hwnd} {title!r} {path}", file=sys.stderr)
        return 1

    hwnd, title, path = hits[0]
    image, info = capture_client(hwnd)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    image.save(args.out)
    print(f"hwnd={hwnd} title={title!r} exe={path}")
    print(f"window={info['window']} client={info['client']} offset={info['offset']}")
    print(f"-> {args.out} 无损 {image.size[0]}x{image.size[1]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
