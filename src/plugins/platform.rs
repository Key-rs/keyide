//! `platform` 单元：图标全部出自 CLion 的 `lib/intellij.platform.icons.jar`。
//!
//! 每一行的出处注释从 `src/dock/panels.rs` 的 `SPECS` 逐字搬过来（切片 10·3 删除那张表）。
//! INF-P1.5c 起只贡献平台中性 `ToolWindowDescriptor`（不再携带 GPUI 面板工厂）。

use std::sync::Arc;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

use crate::plugin::{self, ToolWindowAnchor, ToolWindowDescriptor};

pub struct PlatformPlugin;

impl Plugin for PlatformPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("platform", "Platform", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        for contribution in [
            project(),
            commit(),
            structure(),
            build(),
            run(),
            debug(),
            problems(),
            notifications(),
            database(),
            python_console(),
            rust_tool_window(),
        ] {
            plugin::contribute_tool_window(host, contribution);
        }
        // GDB 调试与命令/Python unittest 测试 runner 不再是产品核心特例，由内置插件贡献。
        keyide_platform::debugger::contribute_adapter(
            host,
            0,
            keyide_platform::debugger::DebugAdapterDescriptor::new(
                "gdb",
                "GDB",
                keyide_platform::debugger::DebugAdapterConfig::gdb(),
            ),
        );
        keyide_platform::test_runner::contribute_provider(
            host,
            0,
            Arc::new(crate::test_runtime::CommandTestRunnerProvider),
        );
    }
}

fn project() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("project", "项目", ToolWindowAnchor::Left, 0)
        .with_hint("工程树占位：M4 接 LSP 与文件系统。")
        // 平台默认表 LEFT stripe 第 1 枚，`isVisible = true`。
        // AllIcons.Toolwindows.ToolWindowProject → expui/toolwindows/project@20x20_dark.svg
        .with_icon(include_bytes!("../assets/icons/project@20x20_dark.svg"))
}

fn commit() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("commit", "提交", ToolWindowAnchor::Left, 1)
        .with_hint("版本控制变更列表（Git 插件）。")
        // 平台默认表 LEFT stripe 第 2 枚。
        // AllIcons.Toolwindows.ToolWindowCommit → expui/toolwindows/commit@20x20_dark.svg
        .with_icon(include_bytes!("../assets/icons/commit@20x20_dark.svg"))
}

fn structure() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("structure", "结构", ToolWindowAnchor::Left, 3)
        .with_hint("当前文件符号大纲（Tree-sitter / LSP）。")
        // 平台默认表 LEFT stripe 第 3 枚，带 `isSplit = true`——见下面 `split`。在本表的竖条
        // 格序里它排第 4，因为 `Pull Requests` 由描述符注册插在它之前。
        // AllIcons.Toolwindows.ToolWindowStructure → expui/toolwindows/structure@20x20_dark.svg
        .with_icon(include_bytes!("../assets/icons/structure@20x20_dark.svg"))
        // 平台默认表 V2 的 LEFT stripe 里**只有** `Structure` 带 `isSplit = true`
        // （`defaultToolWindowlayoutProvider.kt:284-287`），所以它是唯一改动画线的格子。
        .with_split(true)
}

fn build() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("build", "构建", ToolWindowAnchor::Bottom, 0)
        .with_hint("构建状态与输出。")
        // 实测在左竖条下组第 3 格；平台默认表里没有 CLion 的 Build，出处只有截图。
        // AllIcons.Toolwindows.ToolWindowBuild → expui/toolwindows/build@20x20_dark.svg
        .with_icon(include_bytes!("../assets/icons/build@20x20_dark.svg"))
}

fn run() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("run", "运行", ToolWindowAnchor::Bottom, 3)
        .with_hint("运行配置控制台（P5）。")
    // 不占默认竖条/默认布局：由 Run 动作 reveal 打开，保持既有外观尺寸不变。
}

fn debug() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("debug", "调试", ToolWindowAnchor::Bottom, 4)
        .with_hint("调试会话、断点、栈帧与变量（P5）。")
}

fn problems() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("problems", "问题", ToolWindowAnchor::Bottom, 2)
        .with_hint("编译与分析诊断占位。")
        // 平台默认表 BOTTOM stripe 有 `Problems` 与 `Problems View`，实测下组末段那枚感叹号。
        // AllIcons.Toolwindows.ToolWindowProblems → expui/toolwindows/problems@20x20_dark.svg
        .with_icon(include_bytes!("../assets/icons/problems@20x20_dark.svg"))
}

fn notifications() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("notifications", "通知", ToolWindowAnchor::Right, 0)
        .with_hint("通知中心：分组查看历史、静音与动作。")
        // 平台默认表 RIGHT stripe 第 1 枚，也在 CLion 自己的 `CLionPlugin.xml` 里声明过。
        // AllIcons.Toolwindows.ToolWindowNotifications → expui/toolwindows/notifications@20x20_dark.svg
        .with_icon(include_bytes!(
            "../assets/icons/notifications@20x20_dark.svg"
        ))
}

fn database() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("database", "数据库", ToolWindowAnchor::Right, 1)
        .with_hint("数据库工具窗口尚未接入（占位）。")
        // 平台默认表 RIGHT stripe；图标取自 CLion plugins/DatabaseTools/lib/modules/
        // intellij.database.jar!icons/expui/database_dark.svg。
        .with_icon(include_bytes!("../assets/icons/database_dark.svg"))
}

fn python_console() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new(
        "python-console",
        "Python 控制台",
        ToolWindowAnchor::Right,
        2,
    )
    .with_hint("Python 控制台工具窗口尚未接入（占位）。")
    // 图标取自 CLion plugins/python-ce/lib/modules/intellij.python.community.impl.jar!
    // icons/com/jetbrains/pythonCore/python/expui/pythonConsoleToolWindow@20x20_dark.svg。
    .with_icon(include_bytes!(
        "../assets/icons/pythonConsoleToolWindow@20x20_dark.svg"
    ))
}

fn rust_tool_window() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("rust", "Rust", ToolWindowAnchor::Right, 3)
        .with_hint("Rust/Cargo 工具窗口尚未接入（占位）。")
        // 图标取自 CLion plugins/intellij-rust/lib/intellij.rustrover.light.base.jar!
        // icons/expui/rust@20x20_dark.svg（与现有 rust@20x20_dark.svg 同字节）。
        .with_icon(include_bytes!("../assets/icons/rust@20x20_dark.svg"))
}
