//! IDEA 产品专属外层工具窗口（F-10 起；2026-12-21 返工：数据库 / Python 控制台 / Rust 工具窗）。
//! 图标与停靠顺序沿用原产品数据；文案改为 IDEA 原生空态说明，不再出现“占位”字样。

use keyide_platform::Application;
use keyide_platform::plugin::PluginId;
use keyide_platform::tool_windows::{TOOL_WINDOW_EP, ToolWindowAnchor, ToolWindowDescriptor};
use keyide_ui::api::panels::{
    PANEL_FACTORY_EP, PanelFactory, PanelFactoryContribution, PanelFacts, placeholder_factory,
};

pub const PLACEHOLDER_PLUGIN_ID: PluginId = PluginId("idea.placeholders");

pub fn tool_windows() -> [ToolWindowDescriptor; 3] {
    [
        ToolWindowDescriptor::new("database", "数据库", ToolWindowAnchor::Right, 1)
            .with_hint("未配置数据源")
            .with_icon(include_bytes!("../assets/icons/database_dark.svg")),
        ToolWindowDescriptor::new(
            "python-console",
            "Python 控制台",
            ToolWindowAnchor::Right,
            2,
        )
        .with_hint("未配置 Python 解释器")
        .with_icon(include_bytes!(
            "../assets/icons/pythonConsoleToolWindow@20x20_dark.svg"
        )),
        ToolWindowDescriptor::new("rust", "Rust", ToolWindowAnchor::Right, 3)
            .with_hint("未找到 Cargo 项目")
            .with_icon(include_bytes!("../assets/icons/rust@20x20_dark.svg")),
    ]
}

/// 向应用扩展点注册产品外层工具窗描述符与对应面板工厂（组合根在插件装载后调用）。
pub fn install(application: &Application) -> Result<(), String> {
    for descriptor in tool_windows() {
        let order = i32::try_from(descriptor.order).unwrap_or(i32::MAX);
        let key = descriptor.id;
        application
            .extensions()
            .register(&TOOL_WINDOW_EP, PLACEHOLDER_PLUGIN_ID, order, descriptor)
            .map_err(|error| error.to_string())?;
        application
            .extensions()
            .register(
                &PANEL_FACTORY_EP,
                PLACEHOLDER_PLUGIN_ID,
                order,
                PanelFactoryContribution::new(key, panel_factory),
            )
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// 产品工具窗面板工厂（经 `PANEL_FACTORY_EP` 贡献，由核心启动装配统一投影）。
pub fn panel_factory(facts: PanelFacts) -> PanelFactory {
    placeholder_factory(facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_placeholder_tool_windows_keep_idea_copy_icons_and_right_rail_orders() {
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
        assert_eq!(windows[0].hint, "未配置数据源");
        assert_eq!(windows[1].hint, "未配置 Python 解释器");
        assert_eq!(windows[2].hint, "未找到 Cargo 项目");
        assert!(
            windows
                .iter()
                .all(|window| !window.hint.contains("占位") && !window.hint.contains("尚未接入")),
            "外层空态不得再出现占位/尚未接入文案"
        );
        assert!(windows[1].title.contains("Python"));
        assert!(windows[2].title.contains("Rust"));
    }

    #[test]
    fn placeholder_install_registers_tool_windows_and_panel_factories() {
        let base = std::env::temp_dir().join(format!("keyide-placeholders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let app = Application::new(&base);
        keyide_platform::tool_windows::declare_extensions(&app).expect("声明工具窗口扩展点");
        keyide_ui::api::panels::declare_extensions(&app).expect("声明面板工厂扩展点");
        install(&app).expect("注册产品占位工具窗与面板工厂");
        assert_eq!(app.extensions().items(&TOOL_WINDOW_EP).len(), 3);
        let factories = app.extensions().items(&PANEL_FACTORY_EP);
        let keys: Vec<&str> = factories.iter().map(|entry| entry.value.key()).collect();
        assert_eq!(keys, ["database", "python-console", "rust"]);
        assert!(
            factories
                .iter()
                .all(|entry| entry.plugin == PLACEHOLDER_PLUGIN_ID)
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
