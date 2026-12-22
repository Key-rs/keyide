//! `terminal` 单元：图标出自 `plugins/terminal/lib/terminal.jar`。

use std::sync::Arc;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::settings::SettingScope;
use keyide_platform::tool_windows::{
    ToolWindowAnchor, ToolWindowDescriptor, contribute as contribute_tool_window,
};
use keyide_platform::ui::settings::{ConfigurableEP, contribute_project_configurable};
use keyide_ui::api::settings::catalog::register_factory;
use keyide_ui::api::settings::pages::{
    GenericPageModule, OptionKind, OptionSpec, SectionSpec,
    factory_registry::register_page_factory, register_generic_page_spec,
};

fn terminal_settings_spec() -> Vec<SectionSpec> {
    vec![SectionSpec {
        title: "",
        description: "",
        options: vec![
            OptionSpec {
                key: "shell",
                label: "Shell 路径",
                help: "留空使用系统默认 Shell。",
                kind: OptionKind::Path {
                    default: "",
                    placeholder: "例如 pwsh.exe",
                    required: false,
                },
            },
            OptionSpec {
                key: "scrollback_lines",
                label: "回滚行数",
                help: "范围 100–100000。",
                kind: OptionKind::Int {
                    default: 2000,
                    min: 100,
                    max: 100000,
                },
            },
            OptionSpec {
                key: "copy_on_select",
                label: "选中即复制",
                help: "鼠标选中文本时自动复制。",
                kind: OptionKind::Bool { default: false },
            },
            OptionSpec {
                key: "cursor_shape",
                label: "光标形状",
                help: "选择终端光标样式。",
                kind: OptionKind::Choice {
                    default: "块",
                    choices: &["块", "下划线", "竖线"],
                },
            },
        ],
    }]
}

pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("terminal", "Terminal", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        register_generic_page_spec("tools.terminal", terminal_settings_spec);
        register_page_factory(
            "tools.terminal",
            Arc::new(|_window, _cx, _init| {
                Box::new(GenericPageModule::new(
                    "tools.terminal",
                    keyide_platform::product_settings_key_prefix!("tools.terminal"),
                ))
            }),
        );
        register_factory("tools.terminal");
        contribute_tool_window(
            host,
            ToolWindowDescriptor::new("terminal", "终端", ToolWindowAnchor::Bottom, 1)
                .with_hint("行模式终端：逐行执行真实命令并回显 stdout/stderr 与退出码。")
                // 平台默认表 BOTTOM stripe；实测在下组第 5 格。
                // TerminalIcons.OpenTerminal_13x13 是 load(expuiPath, path) 双路径加载，expui 优先
                // → icons/expui/toolwindow/terminal@20x20_dark.svg
                .with_icon(include_bytes!("../assets/icons/terminal@20x20_dark.svg")),
        );
        contribute_project_configurable(
            host,
            ConfigurableEP::new("tools.terminal", "终端")
                .with_description("配置终端外壳、字体与行为。")
                .with_keywords(["terminal", "终端", "shell", "控制台"])
                .in_scope(SettingScope::Project)
                .with_group("group.tools")
                .with_factory_key("tools.terminal"),
        );
    }
}
