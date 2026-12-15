//! `terminal` 单元：图标出自 `plugins/terminal/lib/terminal.jar`。

use gpui_kit::component::dock::DockPlacement;

use crate::dock::panels;
use crate::plugin::{Host, PanelFacts, PanelName, Plugin, ToolWindowContribution};

pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    fn id(&self) -> &'static str {
        "terminal"
    }

    fn contribute(&self, host: &mut Host) {
        let facts = PanelFacts {
            name: PanelName("terminal"),
            title: "终端",
            hint: "终端占位。",
            closable: true,
        };
        host.tool_window(ToolWindowContribution {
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
            factory: panels::placeholder_factory(facts),
        });
    }
}
