//! `terminal` 单元：图标出自 `plugins/terminal/lib/terminal.jar`。

use gpui_kit::component::dock::DockPlacement;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

use crate::dock::panels;
use crate::plugin::{self, PanelFacts, PanelName, ToolWindowContribution};

pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("terminal", "Terminal", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        let facts = PanelFacts {
            name: PanelName("terminal"),
            title: "终端",
            hint: "行模式终端：逐行执行真实命令并回显 stdout/stderr 与退出码。",
            closable: true,
        };
        plugin::contribute_tool_window(
            host,
            ToolWindowContribution {
                name: facts.name,
                title: facts.title,
                hint: facts.hint,
                // 平台默认表 BOTTOM stripe；实测在下组第 5 格。
                anchor: DockPlacement::Bottom,
                // TerminalIcons.OpenTerminal_13x13 是 load(expuiPath, path) 双路径加载，expui 优先
                // → icons/expui/toolwindow/terminal@20x20_dark.svg
                icon: Some(include_bytes!("../assets/icons/terminal@20x20_dark.svg")),
                closable: facts.closable,
                split: false,
                order: 1,
                plugin: "terminal",
                factory: panels::terminal_factory(facts),
            },
        );
    }
}
