"""从 IntelliJ Community 源码 `platform/icons/src` 提取与 keyide 现有 `*_dark.svg` 对应的浅色图标。

输出：
- `crates/keyide-product-idea/assets/icons/light/<逻辑名>.svg`（逻辑名去 `_dark.svg` 后缀）；
- `src/theme/icon_table.rs`（逻辑名 → 深/浅两份 include_bytes!，指向产品包图标资产）。
找不到浅色对应件的图标保留浅色槽为 None，运行时回退深色。
"""

from __future__ import annotations

import glob
import os
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SOURCE = r"D:\idea\intellij-community\platform\icons\src"
DARK_DIR = os.path.join(ROOT, "crates", "keyide-product-idea", "assets", "icons")
LIGHT_DIR = os.path.join(DARK_DIR, "light")
OUT_RS = os.path.join(ROOT, "src", "theme", "icon_table.rs")


def load_sources():
    by_name = defaultdict(list)
    by_bytes = defaultdict(list)
    for path in glob.glob(os.path.join(SOURCE, "**", "*.svg"), recursive=True):
        rel = os.path.relpath(path, SOURCE).replace("\\", "/")
        with open(path, "rb") as fh:
            data = fh.read()
        by_name[os.path.basename(path)].append((rel, data))
        by_bytes[data].append((rel, data))
    return by_name, by_bytes


def light_candidates(dark_name: str, dark_bytes: bytes, by_name, by_bytes):
    seen = set()

    def add(path):
        if path in seen:
            return
        seen.add(path)
        full = os.path.join(SOURCE, path)
        if os.path.isfile(full):
            yield path

    # 1) 同名深色源文件旁边去掉 _dark 的兄弟文件。
    for rel, _ in by_name.get(dark_name, []):
        yield from add(rel.replace("_dark.svg", ".svg"))
    # 2) 内容相同的源文件（历史提取改名时靠字节找回来）的兄弟文件。
    for rel, _ in by_bytes.get(dark_bytes, []):
        if rel.endswith("_dark.svg"):
            yield from add(rel.replace("_dark.svg", ".svg"))
    # 3) 同名浅色文件（暗色文件名去掉 _dark 后缀）。
    plain = dark_name.replace("_dark.svg", ".svg")
    for rel, _ in by_name.get(plain, []):
        yield from add(rel)


def rank_candidate(path: str) -> tuple:
    # 优先 expui 新 UI 资产，其次 actions/general/toolwindows，避免取到旧 UI 图标。
    return (
        0 if path.startswith("expui/") else 1,
        0 if "/general/" in path or "/windows/" in path or "/fileTypes/" in path else 1,
        path,
    )


def main() -> int:
    os.makedirs(LIGHT_DIR, exist_ok=True)
    by_name, by_bytes = load_sources()
    assets = sorted(glob.glob(os.path.join(DARK_DIR, "*_dark.svg")))
    table = []
    missing = []
    for dark_path in assets:
        dark_name = os.path.basename(dark_path)
        key = dark_name.removesuffix("_dark.svg")
        with open(dark_path, "rb") as fh:
            dark_bytes = fh.read()
        candidates = sorted(light_candidates(dark_name, dark_bytes, by_name, by_bytes), key=rank_candidate)
        light_path = None
        if candidates:
            chosen = candidates[0]
            with open(os.path.join(SOURCE, chosen), "rb") as fh:
                light_bytes = fh.read()
            light_path = os.path.join(LIGHT_DIR, key + ".svg")
            with open(light_path, "wb") as fh:
                fh.write(light_bytes)
        else:
            missing.append(key)
        table.append((key, dark_name, light_path is not None))

    lines = [
        "//! 由 `tools/extract-light-icons.py` 生成：逻辑图标名 → 深/浅字节。",
        "//! 不要手改；重新提取时更新源图标并重跑脚本。",
        "",
        "pub(crate) struct IconAsset {",
        "    pub(crate) key: &'static str,",
        "    pub(crate) dark: &'static [u8],",
        "    pub(crate) light: Option<&'static [u8]>,",
        "}",
        "",
        "pub(crate) const ICON_TABLE: &[IconAsset] = &[",
    ]
    for key, dark_name, has_light in table:
        if has_light:
            lines.append(
                f'    IconAsset {{ key: "{key}", dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/{dark_name}"), '
                f'light: Some(include_bytes!("../../crates/keyide-product-idea/assets/icons/light/{key}.svg")) }},'
            )
        else:
            lines.append(
                f'    IconAsset {{ key: "{key}", dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/{dark_name}"), light: None }},'
            )
    lines.append("];")
    lines.append("")
    with open(OUT_RS, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines))
    print(f"icons: {len(table)} total, {len(table) - len(missing)} light found, missing={missing}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
