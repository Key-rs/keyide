//! IDEA 产品专属占位工具窗口（F-10）：数据库 / Python 控制台 / Rust 工具窗的
//! 占位文案、图标与面板工厂由产品包提供；平台插件不再携带这些产品内容。

use keyide_platform::Application;
use keyide_platform::plugin::PluginId;
use keyide_platform::tool_windows::{TOOL_WINDOW_EP, ToolWindowAnchor, ToolWindowDescriptor};
use keyide_ui::panels::{PanelFactory, PanelFacts, placeholder_factory};

pub const PLACEHOLDER_PLUGIN_ID: PluginId = PluginId("idea.placeholders");

pub fn tool_windows() -> [ToolWindowDescriptor; 3] {
    [
        ToolWindowDescriptor::new("database", "数据库", ToolWindowAnchor::Right, 1)
            .with_hint("数据库工具窗口尚未接入（占位）。")
            .with_icon(include_bytes!("../assets/icons/database_dark.svg")),
        ToolWindowDescriptor::new(
            "python-console",
            "Python 控制台",
            ToolWindowAnchor::Right,
            2,
        )
        .with_hint("Python 控制台工具窗口尚未接入（占位）。")
        .with_icon(include_bytes!(
            "../assets/icons/pythonConsoleToolWindow@20x20_dark.svg"
        )),
        ToolWindowDescriptor::new("rust", "Rust", ToolWindowAnchor::Right, 3)
            .with_hint("Rust/Cargo 工具窗口尚未接入（占位）。")
            .with_icon(include_bytes!("../assets/icons/rust@20x20_dark.svg")),
    ]
}

/// 向应用扩展点注册产品占位工具窗描述符（组合根在插件装载后调用）。
pub fn install(application: &Application) -> Result<(), String> {
    for descriptor in tool_windows() {
        let order = i32::try_from(descriptor.order).unwrap_or(i32::MAX);
        application
            .extensions()
            .register(&TOOL_WINDOW_EP, PLACEHOLDER_PLUGIN_ID, order, descriptor)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// 产品占位面板工厂（由组合根按当前产品注册到插件面板工厂表）。
pub fn panel_factory(facts: PanelFacts) -> PanelFactory {
    placeholder_factory(facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_placeholders_keep_idea_copy_icons_and_right_rail_orders() {
        let windows = tool_windows();
        assert_eq!(
            windows.map(|window| window.id),
            ["database", "python-console", "rust"]
        );
        assert!(
            windows
                .iter()
                .all(|window| window.anchor == ToolWindowAnchor::Right)
        );
        assert!(windows.iter().all(|window| window.icon.is_some()));
        assert_eq!(windows[0].order, 1);
        assert_eq!(windows[1].order, 2);
        assert_eq!(windows[2].order, 3);
        assert!(windows[0].hint.contains("占位"));
        assert!(windows[1].title.contains("Python"));
        assert!(windows[2].title.contains("Rust"));
    }
}
