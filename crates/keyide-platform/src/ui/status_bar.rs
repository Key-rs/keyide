//! 状态栏 widget 工厂契约（UIF-6）：`StatusBarWidgetFactoryDescriptor` 与
//! `keyide.statusBarWidgetFactory` 扩展点。
//!
//! 对应 IntelliJ `StatusBarWidgetFactory`（id/displayName/isAvailable/order/side/
//! canBeEnabledOn/createWidget/disposeWidget）；平台不含 gpui-kit/gpui 类型，
//! 旧 `STATUS_BAR_WIDGET_EP` 与 `StatusBarWidget` 兼容保留。

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::status_bar::{StatusBarSide, StatusBarWidget};

/// 状态栏 widget 工厂声明（中性 DTO）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusBarWidgetFactoryDescriptor {
    pub id: String,
    pub display_name: String,
    /// 全局可用性（`isAvailable` 的静态部分；运行时上下文条件由 UI 层判断）。
    pub available: bool,
    pub order: i32,
    pub side: StatusBarSide,
    /// 允许启用的工程类型；空表示所有工程类型。
    pub can_be_enabled_on: Vec<String>,
    /// 是否依赖当前编辑器（编辑器类 widget 在无活动编辑器时可隐藏）。
    pub editor_based: bool,
    /// 默认是否显示（用户可在设置中切换并持久化）。
    pub visible_by_default: bool,
    pub text: String,
    pub tooltip: Option<String>,
    pub icon: Option<String>,
    pub command: Option<String>,
    /// 产品侧可选工厂 key（由产品包注册实际创建逻辑）。
    pub factory_key: Option<String>,
}

impl StatusBarWidgetFactoryDescriptor {
    pub fn new(id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            available: true,
            order: 0,
            side: StatusBarSide::Left,
            can_be_enabled_on: Vec::new(),
            editor_based: false,
            visible_by_default: true,
            text: String::new(),
            tooltip: None,
            icon: None,
            command: None,
            factory_key: None,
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

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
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

    pub fn unavailable(mut self) -> Self {
        self.available = false;
        self
    }

    pub fn can_be_enabled_on(mut self, project_type: impl Into<String>) -> Self {
        self.can_be_enabled_on.push(project_type.into());
        self
    }

    pub fn editor_based(mut self) -> Self {
        self.editor_based = true;
        self
    }

    pub fn hidden_by_default(mut self) -> Self {
        self.visible_by_default = false;
        self
    }

    pub fn with_factory_key(mut self, key: impl Into<String>) -> Self {
        self.factory_key = Some(key.into());
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("StatusBarWidgetFactoryDescriptor id 不能为空".to_string());
        }
        if self.display_name.trim().is_empty() {
            return Err(format!(
                "StatusBarWidgetFactoryDescriptor {} 的 displayName 不能为空",
                self.id
            ));
        }
        if self
            .can_be_enabled_on
            .iter()
            .any(|entry| entry.trim().is_empty())
        {
            return Err(format!(
                "StatusBarWidgetFactoryDescriptor {} 的 canBeEnabledOn 不能含空项",
                self.id
            ));
        }
        Ok(())
    }

    /// 在指定工程类型下是否允许启用。
    pub fn can_be_enabled_on_project(&self, project_type: &str) -> bool {
        self.can_be_enabled_on.is_empty()
            || self
                .can_be_enabled_on
                .iter()
                .any(|entry| entry == project_type)
    }

    /// 静态可用性（工程类型 + 全局可用）。
    pub fn is_available_for(&self, project_type: &str) -> bool {
        self.available && self.can_be_enabled_on_project(project_type)
    }

    /// 投影为旧 `StatusBarWidget`（保留旧渲染/兼容消费者）。
    pub fn to_legacy_widget(&self) -> StatusBarWidget {
        let mut widget = StatusBarWidget::new(self.id.clone(), self.text.clone())
            .on_side(self.side)
            .with_order(self.order);
        if let Some(tooltip) = &self.tooltip {
            widget = widget.with_tooltip(tooltip.clone());
        }
        if let Some(icon) = &self.icon {
            widget = widget.with_icon(icon.clone());
        }
        if let Some(command) = &self.command {
            widget = widget.with_command(command.clone());
        }
        if !self.visible_by_default {
            widget = widget.hidden();
        }
        widget
    }
}

/// 状态栏 widget 工厂扩展点（`keyide.statusBarWidgetFactory`）。
pub const STATUS_BAR_WIDGET_FACTORY_EP: ExtensionPoint<StatusBarWidgetFactoryDescriptor> =
    ExtensionPoint::new("keyide.statusBarWidgetFactory", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application
        .extensions()
        .declare(&STATUS_BAR_WIDGET_FACTORY_EP)
}

pub fn contribute_factory(host: &mut PluginHost<'_>, descriptor: StatusBarWidgetFactoryDescriptor) {
    let order = descriptor.order;
    host.register_extension(&STATUS_BAR_WIDGET_FACTORY_EP, order, descriptor);
}

/// 当前应用的 widget 工厂描述符（按 order 与贡献顺序排列）。
pub fn factories(application: &Application) -> Vec<StatusBarWidgetFactoryDescriptor> {
    let mut entries: Vec<_> = application
        .extensions()
        .items(&STATUS_BAR_WIDGET_FACTORY_EP)
        .into_iter()
        .map(|entry| (*entry.value).clone())
        .collect();
    entries.sort_by_key(|descriptor| descriptor.order);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};

    struct StatusFactoryPlugin;

    impl Plugin for StatusFactoryPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("status-factory-plugin", "Status Factory Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_factory(
                host,
                StatusBarWidgetFactoryDescriptor::new("factory.branch", "分支")
                    .with_text("main")
                    .with_tooltip("当前分支")
                    .with_icon("vcs")
                    .with_command("Plugin.Branch")
                    .on_side(StatusBarSide::Left)
                    .with_order(20)
                    .with_factory_key("product.branch"),
            );
            contribute_factory(
                host,
                StatusBarWidgetFactoryDescriptor::new("factory.build", "构建")
                    .with_text("Build")
                    .on_side(StatusBarSide::Right)
                    .with_order(-5)
                    .can_be_enabled_on("cmake")
                    .editor_based()
                    .hidden_by_default(),
            );
            contribute_factory(
                host,
                StatusBarWidgetFactoryDescriptor::new("factory.off", "不可用").unavailable(),
            );
        }
    }

    #[test]
    fn status_bar_factory_eps_flow_through_extension_point_and_sort() {
        let app = Application::new(std::env::temp_dir().join(format!(
            "keyide-platform-ui-status-bar-{}",
            std::process::id()
        )));
        declare_extensions(&app).expect("声明状态栏工厂 EP");
        assert!(declare_extensions(&app).is_err());
        let report = app.load_plugins(&[&StatusFactoryPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);

        let all = factories(&app);
        assert_eq!(
            all.iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["factory.build", "factory.off", "factory.branch"]
        );
        let branch = &all[2];
        assert_eq!(branch.display_name, "分支");
        assert_eq!(branch.side, StatusBarSide::Left);
        assert_eq!(branch.order, 20);
        assert_eq!(branch.tooltip.as_deref(), Some("当前分支"));
        assert_eq!(branch.icon.as_deref(), Some("vcs"));
        assert_eq!(branch.command.as_deref(), Some("Plugin.Branch"));
        assert_eq!(branch.factory_key.as_deref(), Some("product.branch"));
        assert!(branch.validate().is_ok());
        assert!(branch.is_available_for("any"));
        assert!(branch.can_be_enabled_on_project("anything"));

        let build = &all[0];
        assert!(build.editor_based);
        assert!(!build.visible_by_default);
        assert!(build.can_be_enabled_on_project("cmake"));
        assert!(!build.can_be_enabled_on_project("other"));
        assert!(build.is_available_for("cmake"));
        assert!(!build.is_available_for("other"));
        assert!(!build.to_legacy_widget().visible);

        let off = &all[1];
        assert!(!off.available);
        assert!(!off.is_available_for("cmake"));
        assert!(
            StatusBarWidgetFactoryDescriptor::new("", "x")
                .validate()
                .is_err()
        );
        assert!(
            StatusBarWidgetFactoryDescriptor::new("x", " ")
                .validate()
                .is_err()
        );
        assert!(
            StatusBarWidgetFactoryDescriptor::new("x", "X")
                .can_be_enabled_on(" ")
                .validate()
                .is_err()
        );
    }
}
