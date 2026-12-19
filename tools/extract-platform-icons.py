"""从本机 IDEA / IntelliJ IDEA 安装包里逐字节抽取图标，落盘到产品包 `crates/keyide-product-idea/assets/icons/`。

出处（安装目录 + jar 相对路径 + jar 内 entry 路径）逐条写在 TABLE / INSTALL_FILES / IDEA_JAR_FILES 里；
文件内容不做任何改写（含 Apache-2.0 版权注释头），保证与安装包里的一模一样。
换安装版本或补新图标时改表重跑即可。

用法：python tools/extract-platform-icons.py
"""

import os
import sys
import zipfile

IDEA = r"D:\Program Files\JetBrains\IDEA"
IDEA = r"D:\Program Files\JetBrains\IntelliJ IDEA"
OUT_DIR = os.path.join(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
    "crates",
    "keyide-product-idea",
    "assets",
    "icons",
)

# (键, jar 相对安装目录, jar 内 entry, 注册出处)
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
     "AllIcons.Toolwindows.ToolWindowBuild（实测下组第 3 格，也复用为顶栏构建锤子）"),
    ("terminal", r"plugins\terminal\lib\terminal.jar", "icons/expui/toolwindow/terminal@20x20_dark.svg",
     "plugin.xml <toolWindow id=\"Terminal\" icon=\"TerminalIcons.OpenTerminal_13x13\">；"
     "该字段是 load(expuiPath, path) 双路径加载，expui 优先"),
    ("problems", r"lib\intellij.platform.icons.jar", "expui/toolwindows/problems@20x20_dark.svg",
     "AllIcons.Toolwindows.ToolWindowProblems（平台默认表 BOTTOM）"),
    ("notifications", r"lib\intellij.platform.icons.jar", "expui/toolwindows/notifications@20x20_dark.svg",
     "AllIcons.Toolwindows.ToolWindowNotifications（平台默认表 RIGHT 第 1 枚）"),
    ("targets", r"plugins\cmake\lib\modules\intellij.cmake.core.jar",
     "icons/expui/CMakeToolWindow@20x20_dark.svg",
     "CMakePlainProjectFlavor.getToolwindowIcon() -> IDEACMakeIcons.CMakeToolWindow"
     "（expui/CMakeToolWindow.svg 双路径加载）"),
    # 树区图标（切片 8b）：展开箭头、文件夹、Rust 文件。注册出处暂只记 jar 内 entry 路径
    # （已逐字节核对）；AllIcons 字段名待参照源码（_ref/intellij-community，当前不在本机）核实后再补。
    ("chevronRight", r"lib\intellij.platform.icons.jar", "expui/general/chevronRight_dark.svg",
     "树展开箭头（收起态）；entry 路径已核对，注册字段名待参照源码核实"),
    ("chevronDown", r"lib\intellij.platform.icons.jar", "expui/general/chevronDown_dark.svg",
     "树展开箭头（展开态），顶栏三处 ▾ 复用；entry 路径已核对，注册字段名待参照源码核实"),
    ("folder", r"lib\intellij.platform.icons.jar", "expui/nodes/folder_dark.svg",
     "项目树文件夹节点；entry 路径已核对，注册字段名待参照源码核实"),
    ("rustFile", r"plugins\intellij-rust\lib\intellij.rustrover.light.base.jar",
     "icons/expui/rustFile_dark.svg",
     "Rust 源文件图标（intellij-rust 插件）；entry 路径已核对，注册字段名待参照源码核实"),
    # 顶栏图标（2026-12-16，三张真值图：汉堡态 user-9c8b5e67 / 合并态 user-a8587ef0 / Home user-f0ae08ac）。
    ("windowsMenu", r"lib\intellij.platform.icons.jar", "expui/general/windowsMenu@20x20_dark.svg",
     "AllIcons.General.WindowsMenu_20x20（MainMenuWithButton.getButtonIcon）"),
    ("vcs", r"lib\intellij.platform.icons.jar", "expui/general/vcs_dark.svg",
     "顶栏分支 widget 图标（真值图 ink x203..213，16×16 viewBox）；entry 路径已核对"),
    ("moreVertical", r"lib\intellij.platform.icons.jar", "expui/general/moreVertical_dark.svg",
     "AllIcons.Actions.More（⋯ 竖三点，真值图 ink x1465..1468）"),
    ("search", r"lib\intellij.platform.icons.jar", "expui/general/search@20x20_dark.svg",
     "AllIcons.Actions.Search（SearchEverywhere 入口，20×20，真值图 ink x1659..1675）"),
    ("settings", r"lib\intellij.platform.icons.jar", "expui/general/settings@20x20_dark.svg",
     "AllIcons.General.Settings（SettingsEntryPoint，20×20，真值图 ink x1698..1715）"),
    # 运行三角取 expui/toolwindows/run_dark.svg：与 expui/run/run_dark.svg 同一条路径但 stroke-only
    # (#CED0D6)，经 Icon::data 掩模染成 RunWidget.runIconColor = icon-green-stroke (#4E9D6C)；
    # 真值图三角形内部透明、只有绿色描边，带 fill #253627 的 action 版本对不上像素。
    ("runWidgetBuild", r"lib\intellij.platform.icons.jar", "expui/run/widget/build_dark.svg",
     "RunWidget 工具栏构建锤子（16×16，真值图 ink x1358..1371 y14..27 14×14）"),
    ("run", r"lib\intellij.platform.icons.jar", "expui/toolwindows/run_dark.svg",
     "工具栏运行按钮（16×16 stroke-only；真值图 ink x1393..1405）"),
    ("debug", r"lib\intellij.platform.icons.jar", "expui/run/debug_dark.svg",
     "工具栏调试按钮（16×16 单 fill path，掩模染 icon-green-stroke；真值图 ink x1425..1440）"),
    ("newChat", r"plugins\air-plugin\lib\modules\intellij.air.frontend.session.view.gui.jar",
     "icons/queue/newChat_dark.svg",
     "AllIcons.Actions.NewChat（新建会话分裂按钮图标，16×16；真值图 ink x1543..1554）"),
    ("rust", r"plugins\intellij-rust\lib\intellij.rustrover.light.base.jar",
     "icons/expui/rust@20x20_dark.svg",
     "运行配置 widget 左侧圆形 R 标（真值图 ink x1237..1250）"),
    ("home", r"lib\intellij.platform.icons.jar", "expui/general/home_dark.svg",
     "Home 态房子图标（16×16；真值图 ink x95..106 y14..25）"),
    # 窗口按钮用非 Small 版本：真值图最小化横杠 10 宽、最大化框 10×10、关闭 ✕ 10×10；
    # Small 版是 8 宽/8×8，对不上像素（expui/windows/*_dark.svg）。
    ("minimize", r"lib\intellij.platform.icons.jar", "expui/windows/minimize_dark.svg",
     "窗口按钮最小化（16×16，rect x3..13 10 宽；真值图 ink x1749..1758）"),
    ("maximize", r"lib\intellij.platform.icons.jar", "expui/windows/maximize_dark.svg",
     "窗口按钮最大化（16×16，rect x3.5..12.5 10×10）"),
    ("restore", r"lib\intellij.platform.icons.jar", "expui/windows/restore_dark.svg",
     "窗口按钮还原（最大化后的替换图标，16×16）"),
    ("close", r"lib\intellij.platform.icons.jar", "expui/windows/close_dark.svg",
     "窗口按钮关闭（16×16，✕ ink 10×10；真值图 x1843..1852 y15..24）"),
    # 真实文件树 / 编辑器标签图标（P2）：文件类型图标取 expui/fileTypes/*_dark.svg，16×16。
    ("fileText", r"lib\intellij.platform.icons.jar", "expui/fileTypes/text_dark.svg",
     "文件类型图标（纯文本，AllIcons.FileTypes.Text 新 UI 变体）；entry 路径已核对"),
    ("fileC", r"lib\intellij.platform.icons.jar", "expui/fileTypes/c_dark.svg",
     "文件类型图标（C 源文件，AllIcons.FileTypes.C 新 UI 变体）；entry 路径已核对"),
    ("fileCpp", r"lib\intellij.platform.icons.jar", "expui/fileTypes/cpp_dark.svg",
     "文件类型图标（C++ 源文件，AllIcons.FileTypes.Cpp 新 UI 变体）；entry 路径已核对"),
    ("fileH", r"lib\intellij.platform.icons.jar", "expui/fileTypes/h_dark.svg",
     "文件类型图标（C/C++ 头文件，AllIcons.FileTypes.H 新 UI 变体）；entry 路径已核对"),
    ("fileJson", r"lib\intellij.platform.icons.jar", "expui/fileTypes/json_dark.svg",
     "文件类型图标（JSON，AllIcons.FileTypes.Json 新 UI 变体）；entry 路径已核对"),
    ("fileMarkdown", r"lib\intellij.platform.icons.jar", "expui/fileTypes/markdown_dark.svg",
     "文件类型图标（Markdown，AllIcons.FileTypes.Markdown 新 UI 变体）；entry 路径已核对"),
    ("fileToml", r"lib\intellij.platform.icons.jar", "expui/fileTypes/toml_dark.svg",
     "文件类型图标（TOML，AllIcons.FileTypes.Toml 新 UI 变体）；entry 路径已核对"),
    ("fileYaml", r"lib\intellij.platform.icons.jar", "expui/fileTypes/yaml_dark.svg",
     "文件类型图标（YAML，AllIcons.FileTypes.Yaml 新 UI 变体）；entry 路径已核对"),
    ("fileXml", r"lib\intellij.platform.icons.jar", "expui/fileTypes/xml_dark.svg",
     "文件类型图标（XML，AllIcons.FileTypes.Xml 新 UI 变体）；entry 路径已核对"),
    ("fileShell", r"lib\intellij.platform.icons.jar", "expui/fileTypes/shell_dark.svg",
     "文件类型图标（Shell 脚本，AllIcons.FileTypes.Shell 新 UI 变体）；entry 路径已核对"),
    ("fileUnknown", r"lib\intellij.platform.icons.jar", "expui/fileTypes/unknown_dark.svg",
     "文件类型图标（未知类型兜底，AllIcons.FileTypes.Unknown 新 UI 变体）；entry 路径已核对"),
    ("closeSmall", r"lib\intellij.platform.icons.jar", "expui/general/closeSmall_dark.svg",
     "编辑器标签关闭图标（AllIcons.Actions.Close 新 UI 变体，墨迹 8px 吻合真值）；entry 路径已核对"),
    # VCS 提交工具窗口图标（INF-P1.4a）：逐字节取 IDEA 图标 jar 的 expui 原件。
    ("refresh", r"lib\intellij.platform.icons.jar", "expui/general/refresh_dark.svg",
     "ChangesView.Refresh 刷新按钮（AllIcons.Actions.Refresh 新 UI 变体）"),
    ("history", r"lib\intellij.platform.icons.jar", "expui/general/history_dark.svg",
     "提交消息工具栏 ShowMessageHistory（AllIcons.Vcs.History）"),
    ("changes", r"lib\intellij.platform.icons.jar", "expui/vcs/changes_dark.svg",
     "ChangesView 本地更改节点（AllIcons.Vcs.Changes）"),
    ("changelist", r"lib\intellij.platform.icons.jar", "expui/vcs/changelist_dark.svg",
     "ChangesView 变更列表节点（AllIcons.Vcs.Changelist）"),
    ("diff", r"lib\intellij.platform.icons.jar", "expui/vcs/diff_dark.svg",
     "ChangesView Show Diff（AllIcons.Actions.Diff）"),
    ("revert", r"lib\intellij.platform.icons.jar", "expui/vcs/revert_dark.svg",
     "ChangesView Rollback（AllIcons.Actions.Rollback）"),
    ("checked", r"lib\intellij.platform.icons.jar", "expui/actions/checked_dark.svg",
     "ChangesView 复选框选中勾号（expui 16x16）"),
    # Diff 查看器图标（INF-P1.4b）：IDEA 图标 jar 原件；差异工具栏/分段切换/gutter 箭头。
    ("previousOccurrence", r"lib\intellij.platform.icons.jar", "actions/previousOccurence_dark.svg",
     "Diff 工具栏 PreviousDiff 上一个差异（AllIcons.Actions.PreviousOccurence）"),
    ("nextOccurrence", r"lib\intellij.platform.icons.jar", "actions/nextOccurence_dark.svg",
     "Diff 工具栏 NextDiff 下一个差异（AllIcons.Actions.NextOccurence）"),
    ("diffSideBySide", r"lib\intellij.platform.icons.jar", "expui/diff/sideBySide_dark.svg",
     "Diff 工具切换 并排查看器（AllIcons.Diff.SideBySide）"),
    ("diffUnified", r"lib\intellij.platform.icons.jar", "expui/diff/unified_dark.svg",
     "Diff 工具切换 统一查看器（AllIcons.Diff.Unified）"),
    ("diffArrowRight", r"lib\intellij.platform.icons.jar", "expui/diff/arrowRight@14x14_dark.svg",
     "Diff gutter 接受/还原箭头（AllIcons.Diff.ArrowRight 新 UI 14x14）"),
]

# 产品小图标（16×16）：100% 缩放时 `AppUIUtil.loadSmallApplicationIcon(size=16)` 取的就是
# `svg-small` 这一版（upscale = 16*scale >= 20 才换 64×64 完整版）。真值图里是黑底彩框 + CL/IJ，
# 不是 bin/ 下 64×64 的彩色新标。产品 logo 是 JetBrains 注册商标，仅作占位，对外发布前必须换掉。
# IDEA 的 jar 相对 IDEA 安装目录；第二张表相对 IDEA 安装目录。
INSTALL_FILES = [
    ("ideaLogo16", IDEA, r"lib\intellij.idea.main.nolang.jar", "artwork/idea_16.svg",
     "IDEA 16×16 小产品图标（#21D789 框 + 黑底 CL_）；打开工程态占位 logo，对外发布前必须换掉"),
]

IDEA_JAR_FILES = [
    ("ideaLogo16", r"lib\intellij.idea.ultimate.customization.jar", "idea_16.svg",
     "IntelliJ IDEA 16×16 小产品图标（#087CFA 框 + 黑底 IJ_）；Home 态占位 logo，对外发布前必须换掉"),
]


def main() -> int:
    os.makedirs(OUT_DIR, exist_ok=True)
    for _key, jar_rel, entry, _provenance in TABLE:
        jar = os.path.join(IDEA, jar_rel)
        with zipfile.ZipFile(jar) as zf:
            data = zf.read(entry)
        # 落盘用 jar 内的原始文件名，目录名即出处；@ 与 _dark 都保留。
        out = os.path.join(OUT_DIR, os.path.basename(entry))
        with open(out, "wb") as fh:
            fh.write(data)
        print(f"{entry} -> {out} ({len(data)} B)")
    for _key, root, jar_rel, entry, _provenance in INSTALL_FILES:
        with zipfile.ZipFile(os.path.join(root, jar_rel)) as zf:
            data = zf.read(entry)
        out = os.path.join(OUT_DIR, os.path.basename(entry))
        with open(out, "wb") as fh:
            fh.write(data)
        print(f"{jar_rel}!{entry} -> {out} ({len(data)} B)")
    for _key, jar_rel, entry, _provenance in IDEA_JAR_FILES:
        with zipfile.ZipFile(os.path.join(IDEA, jar_rel)) as zf:
            data = zf.read(entry)
        out = os.path.join(OUT_DIR, os.path.basename(entry))
        with open(out, "wb") as fh:
            fh.write(data)
        print(f"IDEA!{jar_rel}!{entry} -> {out} ({len(data)} B)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
