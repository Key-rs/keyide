"""从本机 CLion 安装包里逐字节抽取图标（竖条九枚 + 树区四枚），落盘到 src/assets/icons/。

出处（jar 相对 CLion 安装目录 + jar 内 entry 路径）逐条写在 TABLE 里；
文件内容不做任何改写（含 Apache-2.0 版权注释头），保证与安装包里的一模一样。
换 CLion 版本或补新图标时改 TABLE 重跑即可。

用法：python tools/extract-platform-icons.py
"""

import os
import sys
import zipfile

CLION = r"D:\Program Files\JetBrains\CLion"
OUT_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "src", "assets", "icons")

# PanelKind -> (jar 路径, jar 内 entry, 注册出处)
TABLE = [
    ("project", r"lib\intellij.platform.icons.jar", "expui/toolwindows/project@20x20_dark.svg",
     "AllIcons.Toolwindows.ToolWindowProject（平台默认表 LEFT 第 1 枚）"),
    ("commit", r"lib\intellij.platform.icons.jar", "expui/toolwindows/commit@20x20_dark.svg",
     "AllIcons.Toolwindows.ToolWindowCommit（平台默认表 LEFT 第 2 枚）"),
    ("pullRequests", r"plugins\vcs-github\lib\intellij.vcs.github.jar",
     "org/jetbrains/plugins/github/expui/pullRequests_dark.svg",
     "plugin.xml <toolWindow id=\"Pull Requests\" icon=\"GithubIcons.PullRequestsToolWindow\">；"
     "该字段是 load(expuiPath, path) 双路径加载，expui 优先"),
    ("structure", r"lib\intellij.platform.icons.jar", "expui/toolwindows/structure@20x20_dark.svg",
     "AllIcons.Toolwindows.ToolWindowStructure（平台默认表 LEFT，isSplit=true）"),
    ("build", r"lib\intellij.platform.icons.jar", "expui/toolwindows/build@20x20_dark.svg",
     "AllIcons.Toolwindows.ToolWindowBuild（实测下组第 3 格）"),
    ("terminal", r"plugins\terminal\lib\terminal.jar", "icons/expui/toolwindow/terminal@20x20_dark.svg",
     "plugin.xml <toolWindow id=\"Terminal\" icon=\"TerminalIcons.OpenTerminal_13x13\">；"
     "该字段是 load(expuiPath, path) 双路径加载，expui 优先"),
    ("problems", r"lib\intellij.platform.icons.jar", "expui/toolwindows/problems@20x20_dark.svg",
     "AllIcons.Toolwindows.ToolWindowProblems（平台默认表 BOTTOM）"),
    ("notifications", r"lib\intellij.platform.icons.jar", "expui/toolwindows/notifications@20x20_dark.svg",
     "AllIcons.Toolwindows.ToolWindowNotifications（平台默认表 RIGHT 第 1 枚）"),
    ("targets", r"plugins\cmake\lib\modules\intellij.cmake.core.jar",
     "icons/expui/CMakeToolWindow@20x20_dark.svg",
     "CMakePlainProjectFlavor.getToolwindowIcon() -> CLionCMakeIcons.CMakeToolWindow"
     "（expui/CMakeToolWindow.svg 双路径加载）"),
    # 树区图标（切片 8b）：展开箭头、文件夹、Rust 文件。注册出处暂只记 jar 内 entry 路径
    # （已逐字节核对）；AllIcons 字段名待参照源码（_ref/intellij-community，当前不在本机）核实后再补。
    ("chevronRight", r"lib\intellij.platform.icons.jar", "expui/general/chevronRight_dark.svg",
     "树展开箭头（收起态）；entry 路径已核对，注册字段名待参照源码核实"),
    ("chevronDown", r"lib\intellij.platform.icons.jar", "expui/general/chevronDown_dark.svg",
     "树展开箭头（展开态）；entry 路径已核对，注册字段名待参照源码核实"),
    ("folder", r"lib\intellij.platform.icons.jar", "expui/nodes/folder_dark.svg",
     "项目树文件夹节点；entry 路径已核对，注册字段名待参照源码核实"),
    ("rustFile", r"plugins\intellij-rust\lib\intellij.rustrover.light.base.jar",
     "icons/expui/rustFile_dark.svg",
     "Rust 源文件图标（intellij-rust 插件）；entry 路径已核对，注册字段名待参照源码核实"),
]


def main() -> int:
    os.makedirs(OUT_DIR, exist_ok=True)
    for _key, jar_rel, entry, _provenance in TABLE:
        jar = os.path.join(CLION, jar_rel)
        with zipfile.ZipFile(jar) as zf:
            data = zf.read(entry)
        # 落盘用 jar 内的原始文件名，目录名即出处；@ 与 _dark 都保留。
        out = os.path.join(OUT_DIR, os.path.basename(entry))
        with open(out, "wb") as fh:
            fh.write(data)
        print(f"{entry} -> {out} ({len(data)} B)")
    return 0


if __name__ == "__main__":
    sys.exit(main())