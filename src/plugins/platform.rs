//! `platform` 单元：图标全部出自参考产品的平台图标资产（产品层）。
//!
//! 每一行的出处注释从 `src/dock/panels.rs` 的 `SPECS` 逐字搬过来（切片 10·3 删除那张表）。
//! INF-P1.5c 起只贡献平台中性 `ToolWindowDescriptor`（不再携带 GPUI 面板工厂）；
//! PLG-3 起自包含 GDB 调试与命令测试 runner 贡献，只经 `keyide_platform` 公共契约/EP 交互。

mod command_runner;

#[cfg(test)]
pub use command_runner::CommandTestRunner;
pub use command_runner::CommandTestRunnerProvider;
use keyide_platform::debugger::{DebugAdapterDescriptor, contribute_adapter};
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::test_runner::contribute_provider;
use keyide_platform::tool_windows::{
    ToolWindowAnchor, ToolWindowDescriptor, contribute as contribute_tool_window,
};

use std::sync::Arc;

use crate::product_conventions::gdb_adapter_config;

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
            contribute_tool_window(host, contribution);
        }
        // GDB 调试与命令测试 runner 由内置平台插件贡献默认产品实现。
        contribute_adapter(
            host,
            0,
            DebugAdapterDescriptor::new("gdb", "GDB", gdb_adapter_config()),
        );
        contribute_provider(host, 0, Arc::new(CommandTestRunnerProvider));
    }
}

fn project() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("project", "项目", ToolWindowAnchor::Left, 0)
        .with_hint("工程树占位：M4 接 LSP 与文件系统。")
        .with_icon(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/project@20x20_dark.svg"
        ))
}

fn commit() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("commit", "提交", ToolWindowAnchor::Left, 1)
        .with_hint("版本控制变更列表（Git 插件）。")
        .with_icon(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/commit@20x20_dark.svg"
        ))
}

fn structure() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("structure", "结构", ToolWindowAnchor::Left, 3)
        .with_hint("当前文件符号大纲（Tree-sitter / LSP）。")
        .with_icon(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/structure@20x20_dark.svg"
        ))
        .with_split(true)
}

fn build() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("build", "构建", ToolWindowAnchor::Bottom, 0)
        .with_hint("构建状态与输出。")
        .with_icon(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/build@20x20_dark.svg"
        ))
}

fn run() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("run", "运行", ToolWindowAnchor::Bottom, 3)
        .with_hint("运行配置控制台（P5）。")
}

fn debug() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("debug", "调试", ToolWindowAnchor::Bottom, 4)
        .with_hint("调试会话、断点、栈帧与变量（P5）。")
}

fn problems() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("problems", "问题", ToolWindowAnchor::Bottom, 2)
        .with_hint("合并 LSP 与 PSI 语法诊断，显示来源并支持点击跳转。")
        .with_icon(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/problems@20x20_dark.svg"
        ))
}

fn notifications() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("notifications", "通知", ToolWindowAnchor::Right, 0)
        .with_hint("通知中心：分组查看历史、静音与动作。")
        .with_icon(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/notifications@20x20_dark.svg"
        ))
}

fn database() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("database", "数据库", ToolWindowAnchor::Right, 1)
        .with_hint("数据库工具窗口尚未接入（占位）。")
        .with_icon(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/database_dark.svg"
        ))
}

fn python_console() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new(
        "python-console",
        "Python 控制台",
        ToolWindowAnchor::Right,
        2,
    )
    .with_hint("Python 控制台工具窗口尚未接入（占位）。")
    .with_icon(include_bytes!(
        "../../crates/keyide-product-idea/assets/icons/pythonConsoleToolWindow@20x20_dark.svg"
    ))
}

fn rust_tool_window() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("rust", "Rust", ToolWindowAnchor::Right, 3)
        .with_hint("Rust/Cargo 工具窗口尚未接入（占位）。")
        .with_icon(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/rust@20x20_dark.svg"
        ))
}
