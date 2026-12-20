"""从本机 IntelliJ IDEA Community (OSS) 安装包逐字节抽取菜单项与弹出菜单需要的 expui 图标
（暗/亮两套），写入 `crates/keyide-product-idea/assets/icons/`。

只抽 Apache-2.0 IDEA Community 资产；出处逐条登记在 TABLE，并同步到 THIRD_PARTY_NOTICES.md。
除 `lib/intellij.platform.icons.jar` 外，Git / GitHub / GitLab / 工作树 / 暂存等图标来自
OSS 安装包内对应的 `intellij.vcs.*.jar`（均为 IDEA Community Apache-2.0 资产）。
用法：python tools/extract-menu-icons.py；随后运行 `tools/rebuild-icon-table.py` 重建
`crates/keyide-product-idea/src/icon_table.rs`。
"""
import os
import sys
import zipfile

OSS_DIR = r"D:\Program Files\JetBrains\IntelliJ IDEA OSS"
PLATFORM_JAR = os.path.join(OSS_DIR, "lib", "intellij.platform.icons.jar")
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
    # Git / VCS 菜单（T2 返工 R2-07）：来自 intellij.platform.icons.jar / intellij.vcs.*.jar
    ("gitCommit", "expui/vcs/commit_dark.svg", "expui/vcs/commit.svg"),
    ("gitPush", "expui/vcs/push_dark.svg", "expui/vcs/push.svg"),
    ("gitUpdate", "expui/vcs/update_dark.svg", "expui/vcs/update.svg"),
    ("gitFetch", "expui/vcs/fetch_dark.svg", "expui/vcs/fetch.svg"),
    ("gitMerge", "expui/vcs/merge_dark.svg", "expui/vcs/merge.svg"),
    ("gitBranch", "vcs/branch_dark.svg", "vcs/branch.svg"),
    ("gitPatch", "expui/vcs/patch_dark.svg", "expui/vcs/patch.svg"),
    ("gitStash", "icons/Stash_dark.svg", "icons/Stash.svg"),
    ("gitClone", "vcs/clone_dark.svg", "vcs/clone.svg"),
    ("gitGithub", "vcs/vendors/github_dark.svg", "vcs/vendors/github.svg"),
    ("gitGitlab", "org/jetbrains/plugins/gitlab/gitLabLogo.svg", "org/jetbrains/plugins/gitlab/gitLabLogo.svg"),
    ("gitWorktree", "icons/worktree_dark.svg", "icons/worktree.svg"),
    ("gitLog", "vcs/history_dark.svg", "vcs/history.svg"),
    ("gitAdd", "expui/general/add_dark.svg", "expui/general/add.svg"),
    ("gitRemove", "expui/general/remove_dark.svg", "expui/general/remove.svg"),
    ("gitTag", "expui/nodes/tag_dark.svg", "expui/nodes/tag.svg"),
    ("gitRollback", "actions/rollback_dark.svg", "actions/rollback.svg"),
    ("gitAnnotate", "actions/annotate_dark.svg", "actions/annotate.svg"),
]


def find_entries(oss_dir: str):
    """Collect every .svg entry path -> absolute jar path (first jar wins)."""
    index = {}
    for dirpath, _, filenames in os.walk(oss_dir):
        for name in filenames:
            if not name.endswith(".jar"):
                continue
            jar = os.path.join(dirpath, name)
            try:
                with zipfile.ZipFile(jar) as zf:
                    for entry in zf.namelist():
                        if entry.endswith(".svg"):
                            index.setdefault(entry, jar)
            except Exception:
                continue
    return index


def main() -> int:
    os.makedirs(OUT_DIR, exist_ok=True)
    light_dir = os.path.join(OUT_DIR, "light")
    os.makedirs(light_dir, exist_ok=True)
    # platform icons first so existing entries keep their exact source
    order = []
    if os.path.isfile(PLATFORM_JAR):
        with zipfile.ZipFile(PLATFORM_JAR) as zf:
            order.append((PLATFORM_JAR, set(zf.namelist())))
    index = find_entries(OSS_DIR)
    for key, dark_entry, light_entry in TABLE:
        jar = None
        names = None
        for j, ns in order:
            if dark_entry in ns:
                jar, names = j, ns
                break
        if jar is None and dark_entry in index:
            jar = index[dark_entry]
            with zipfile.ZipFile(jar) as zf:
                names = set(zf.namelist())
        if jar is None:
            print("MISSING dark", key, dark_entry)
            continue
        with zipfile.ZipFile(jar) as zf:
            with open(os.path.join(OUT_DIR, key + "_dark.svg"), "wb") as fh:
                fh.write(zf.read(dark_entry))
            if light_entry in names:
                with open(os.path.join(light_dir, key + ".svg"), "wb") as fh:
                    fh.write(zf.read(light_entry))
                print("ok", key, dark_entry, light_entry)
            else:
                print("dark-only", key, dark_entry, "(no light:", light_entry, ")")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
