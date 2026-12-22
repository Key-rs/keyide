//! 工具窗口扩展契约（INF-P1.5c）：插件只贡献中性描述（id/标题/锚点/图标/排序与
//! 可选呈现扩展），不接触 GPUI 或产品面板工厂。产品 UI 层据此构建实际面板并决定
//! 是否提供浮窗/最大化等宿主能力（`ToolWindowExtensions`）。

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 工具窗口停靠锚点；产品 UI 映射到自己的 DockPlacement。
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ToolWindowAnchor {
    #[default]
    Left,
    Right,
    Bottom,
    Center,
}

/// 工具窗口呈现模式；宿主可实现的扩展能力由 [`ToolWindowExtensions`] 声明。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolWindowMode {
    Docked,
    Floating,
    Maximized,
    Windowed,
}

/// 该工具窗口支持的可选宿主呈现扩展（默认仅停靠）。
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct ToolWindowExtensions {
    pub floating: bool,
    pub maximizable: bool,
    pub windowed: bool,
}

impl ToolWindowExtensions {
    pub const NONE: Self = Self {
        floating: false,
        maximizable: false,
        windowed: false,
    };

    pub const fn with_floating(mut self) -> Self {
        self.floating = true;
        self
    }

    pub const fn with_maximizable(mut self) -> Self {
        self.maximizable = true;
        self
    }

    pub const fn with_windowed(mut self) -> Self {
        self.windowed = true;
        self
    }

    pub const fn supports(self, mode: ToolWindowMode) -> bool {
        match mode {
            ToolWindowMode::Docked => true,
            ToolWindowMode::Floating => self.floating,
            ToolWindowMode::Maximized => self.maximizable,
            ToolWindowMode::Windowed => self.windowed,
        }
    }

    pub const fn is_empty(self) -> bool {
        !self.floating && !self.maximizable && !self.windowed
    }
}

/// 插件贡献的工具窗口描述（应用级）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolWindowDescriptor {
    pub id: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub anchor: ToolWindowAnchor,
    /// 竖条图标 SVG 字节；`None` = 不上竖条/按需 reveal。
    pub icon: Option<&'static [u8]>,
    pub closable: bool,
    pub split: bool,
    pub order: u32,
    pub extensions: ToolWindowExtensions,
}

impl ToolWindowDescriptor {
    pub const fn new(
        id: &'static str,
        title: &'static str,
        anchor: ToolWindowAnchor,
        order: u32,
    ) -> Self {
        Self {
            id,
            title,
            hint: "",
            anchor,
            icon: None,
            closable: true,
            split: false,
            order,
            extensions: ToolWindowExtensions::NONE,
        }
    }

    pub const fn with_hint(mut self, hint: &'static str) -> Self {
        self.hint = hint;
        self
    }

    pub const fn with_icon(mut self, icon: &'static [u8]) -> Self {
        self.icon = Some(icon);
        self
    }

    pub const fn with_closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    pub const fn with_split(mut self, split: bool) -> Self {
        self.split = split;
        self
    }

    pub const fn with_extensions(mut self, extensions: ToolWindowExtensions) -> Self {
        self.extensions = extensions;
        self
    }

    pub const fn with_floating(mut self) -> Self {
        self.extensions = self.extensions.with_floating();
        self
    }

    pub const fn with_maximizable(mut self) -> Self {
        self.extensions = self.extensions.with_maximizable();
        self
    }

    pub const fn with_windowed(mut self) -> Self {
        self.extensions = self.extensions.with_windowed();
        self
    }

    pub const fn in_rail(&self) -> bool {
        self.icon.is_some()
    }
}

/// 平台工具窗口扩展点（应用级）。
pub const TOOL_WINDOW_EP: ExtensionPoint<ToolWindowDescriptor> =
    ExtensionPoint::new("keyide.toolWindow", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&TOOL_WINDOW_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, descriptor: ToolWindowDescriptor) {
    let order = i32::try_from(descriptor.order).unwrap_or(i32::MAX);
    host.register_extension(&TOOL_WINDOW_EP, order, descriptor);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};
    use std::path::PathBuf;

    struct ToolWindowPlugin;

    impl Plugin for ToolWindowPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("toolwindow-plugin", "Tool Window Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute(
                host,
                ToolWindowDescriptor::new("sandbox", "沙箱", ToolWindowAnchor::Bottom, 4)
                    .with_hint("插件工具窗口")
                    .with_icon(b"<svg/>")
                    .with_closable(false)
                    .with_split(true)
                    .with_floating()
                    .with_maximizable()
                    .with_windowed(),
            );
            contribute(
                host,
                ToolWindowDescriptor::new("plain", "普通", ToolWindowAnchor::Right, 1),
            );
        }
    }

    #[test]
    fn plugin_tool_window_descriptors_flow_through_extension_point_with_extensions() {
        let app = Application::new(PathBuf::from("target/test-tmp/platform-tool-windows"));
        declare_extensions(&app).expect("声明工具窗口扩展点");
        assert!(declare_extensions(&app).is_err());
        let report = app.load_plugins(&[&ToolWindowPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let entries = app.extensions().items(&TOOL_WINDOW_EP);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].plugin.0, "toolwindow-plugin");
        let plain = &entries[0].value;
        assert_eq!(plain.id, "plain");
        assert_eq!(entries[0].order, 1);
        assert!(!plain.in_rail());
        assert_eq!(plain.extensions, ToolWindowExtensions::NONE);

        let sandbox = &entries[1].value;
        assert_eq!(sandbox.id, "sandbox");
        assert_eq!(sandbox.anchor, ToolWindowAnchor::Bottom);
        assert_eq!(entries[1].order, 4);
        assert_eq!(sandbox.hint, "插件工具窗口");
        assert_eq!(sandbox.icon, Some(&b"<svg/>"[..]));
        assert!(!sandbox.closable);
        assert!(sandbox.split);
        assert!(sandbox.extensions.floating);
        assert!(sandbox.extensions.maximizable);
        assert!(sandbox.extensions.windowed);
        assert!(sandbox.extensions.supports(ToolWindowMode::Floating));
        assert!(sandbox.extensions.supports(ToolWindowMode::Maximized));
        assert!(sandbox.extensions.supports(ToolWindowMode::Windowed));
        assert!(sandbox.extensions.supports(ToolWindowMode::Docked));
        assert!(!plain.extensions.supports(ToolWindowMode::Floating));
        assert!(ToolWindowExtensions::default().is_empty());
    }
}
