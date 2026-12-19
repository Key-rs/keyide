//! `terminal` 单元：图标出自 `plugins/terminal/lib/terminal.jar`。

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::tool_windows::{
    ToolWindowAnchor, ToolWindowDescriptor, contribute as contribute_tool_window,
};

pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("terminal", "Terminal", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_tool_window(
            host,
            ToolWindowDescriptor::new("terminal", "终端", ToolWindowAnchor::Bottom, 1)
                .with_hint("行模式终端：逐行执行真实命令并回显 stdout/stderr 与退出码。")
                // 平台默认表 BOTTOM stripe；实测在下组第 5 格。
                // TerminalIcons.OpenTerminal_13x13 是 load(expuiPath, path) 双路径加载，expui 优先
                // → icons/expui/toolwindow/terminal@20x20_dark.svg
                .with_icon(include_bytes!(
                    "../../../src/assets/icons/terminal@20x20_dark.svg"
                )),
        );
    }
}
