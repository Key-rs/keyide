//! 状态栏小组件扩展契约（INF-P1.5c）。
//!
//! 插件贡献中性的 `text/icon/tooltip/command` 描述，产品状态栏负责按侧别与 `order`
//! 渲染并派发命令；平台本身不依赖 GPUI 或任何产品令牌。

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionEntry, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StatusBarSide {
    #[default]
    Left,
    Right,
}

/// 一个状态栏小组件：显示图标/文本，可选绑定到平台命令 id。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusBarWidget {
    pub id: String,
    pub text: String,
    pub tooltip: Option<String>,
    pub side: StatusBarSide,
    pub order: i32,
    /// 逻辑图标名（由产品的图标主题解析，如 `vcs`/`settings`）。
    pub icon: Option<String>,
    /// 平台命令 id；点击时由产品命令载体派发。
    pub command: Option<String>,
    pub visible: bool,
}

impl StatusBarWidget {
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            tooltip: None,
            side: StatusBarSide::Left,
            order: 0,
            icon: None,
            command: None,
            visible: true,
        }
    }

    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    pub fn with_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_side(mut self, side: StatusBarSide) -> Self {
        self.side = side;
        self
    }

    pub fn with_order(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// 绑定到平台命令 id（如插件经 `COMMAND_EP` 贡献的动作）。
    pub fn with_command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
        self
    }

    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }
}

pub const STATUS_BAR_WIDGET_EP: ExtensionPoint<StatusBarWidget> =
    ExtensionPoint::new("keyide.statusBar.widget", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&STATUS_BAR_WIDGET_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, widget: StatusBarWidget) {
    let order = widget.order;
    host.register_extension(&STATUS_BAR_WIDGET_EP, order, widget);
}

/// 当前应用在指定侧别可见的状态栏小组件（按 `order` 与贡献顺序排列）。
pub fn widgets(
    application: &Application,
    side: StatusBarSide,
) -> Vec<ExtensionEntry<StatusBarWidget>> {
    let mut entries: Vec<_> = application
        .extensions()
        .items(&STATUS_BAR_WIDGET_EP)
        .into_iter()
        .filter(|entry| entry.value.side == side && entry.value.visible)
        .collect();
    entries.sort_by_key(|entry| entry.value.order);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};
    use std::path::PathBuf;

    struct StatusPlugin;

    impl Plugin for StatusPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("status-plugin", "Status Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute(
                host,
                StatusBarWidget::new("branch-ahead", "↑2")
                    .with_tooltip("领先远程 2 个提交")
                    .with_icon("vcs")
                    .with_command("Plugin.Sync")
                    .on_side(StatusBarSide::Left)
                    .with_order(20),
            );
            contribute(
                host,
                StatusBarWidget::new("plugin-build", "Build OK")
                    .on_side(StatusBarSide::Right)
                    .with_order(-5),
            );
            contribute(
                host,
                StatusBarWidget::new("hidden", "隐藏")
                    .hidden()
                    .on_side(StatusBarSide::Left)
                    .with_order(0),
            );
            contribute(
                host,
                StatusBarWidget::new("left-first", "左")
                    .on_side(StatusBarSide::Left)
                    .with_order(10),
            );
        }
    }

    #[test]
    fn plugin_status_widgets_round_trip_filtered_by_side_and_sorted() {
        let app = Application::new(PathBuf::from("target/test-tmp/platform-status-bar"));
        declare_extensions(&app).expect("声明状态栏扩展点");
        assert!(declare_extensions(&app).is_err());
        let report = app.load_plugins(&[&StatusPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);

        let left = widgets(&app, StatusBarSide::Left);
        let ids: Vec<_> = left.iter().map(|entry| entry.value.id.as_str()).collect();
        assert_eq!(ids, ["left-first", "branch-ahead"]);
        assert_eq!(left[1].value.tooltip.as_deref(), Some("领先远程 2 个提交"));
        assert_eq!(left[1].value.icon.as_deref(), Some("vcs"));
        assert_eq!(left[1].value.command.as_deref(), Some("Plugin.Sync"));
        assert_eq!(left[1].plugin.0, "status-plugin");

        let right = widgets(&app, StatusBarSide::Right);
        assert_eq!(right.len(), 1);
        assert_eq!(right[0].value.text, "Build OK");
        assert!(right[0].value.command.is_none());
    }

    #[test]
    fn widget_order_registration_uses_widget_order() {
        let app = Application::new(PathBuf::from("target/test-tmp/platform-status-order"));
        declare_extensions(&app).expect("声明状态栏扩展点");
        let report = app.load_plugins(&[&StatusPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let entries = app.extensions().items(&STATUS_BAR_WIDGET_EP);
        let right_orders: Vec<_> = entries
            .iter()
            .filter(|entry| entry.value.side == StatusBarSide::Right)
            .map(|entry| entry.order)
            .collect();
        assert_eq!(right_orders, [-5]);
    }
}
