"""从本机 IntelliJ IDEA Community (OSS) 安装包 `lib/intellij.platform.icons.jar` 逐字节抽取
菜单项与弹出菜单需要的 expui 图标（暗/亮两套），写入 `crates/keyide-product-idea/assets/icons/`。

只抽 Apache-2.0 IDEA Community 资产；出处逐条登记在 TABLE，并同步到 THIRD_PARTY_NOTICES.md。
用法：python tools/extract-menu-icons.py
"""
import os
import sys
import zipfile

OSS_JAR = r"D:\Program Files\JetBrains\IntelliJ IDEA OSS\lib\intellij.platform.icons.jar"
OUT_DIR = os.path.join(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
    "crates", "keyide-product-idea", "assets", "icons",
)

# (逻辑 key, 暗色 jar 内 entry, 亮色 jar 内 entry)
TABLE = [
    ("menuSaveAll", "actions/menu-saveall_dark.svg", "actions/menu-saveall.svg"),
    ("print", "expui/general/print_dark.svg", "expui/general/print.svg"),
    ("refresh", "expui/general/refresh_dark.svg", "expui/general/refresh.svg"),
    ("export", "expui/general/export_dark.svg", "expui/general/export.svg"),
    ("undo", "expui/general/undo_dark.svg", "expui/general/undo.svg"),
    ("redo", "expui/general/redo_dark.svg", "expui/general/redo.svg"),
    ("cut", "expui/general/cut_dark.svg", "expui/general/cut.svg"),
    ("copy", "expui/general/copy_dark.svg", "expui/general/copy.svg"),
    ("paste", "expui/general/paste_dark.svg", "expui/general/paste.svg"),
    ("delete", "expui/general/delete_dark.svg", "expui/general/delete.svg"),
    ("menuSearch", "expui/general/search_dark.svg", "expui/general/search.svg"),
    ("menuSettings", "expui/general/settings_dark.svg", "expui/general/settings.svg"),
]


def main() -> int:
    z = zipfile.ZipFile(OSS_JAR)
    names = set(z.namelist())
    for key, dark_entry, light_entry in TABLE:
        if dark_entry not in names:
            print("MISSING dark", key, dark_entry)
            continue
        with open(os.path.join(OUT_DIR, key + "_dark.svg"), "wb") as fh:
            fh.write(z.read(dark_entry))
        if light_entry in names:
            light_dir = os.path.join(OUT_DIR, "light")
            os.makedirs(light_dir, exist_ok=True)
            with open(os.path.join(light_dir, key + ".svg"), "wb") as fh:
                fh.write(z.read(light_entry))
            print("ok", key, dark_entry, light_entry)
        else:
            print("dark-only", key, dark_entry, "(no light:", light_entry, ")")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
