//! 工具窗口框架契约（UIF-3）：`ToolWindowEP`、`LayoutProfileDescriptor`、布局 DTO 与
//! `ToolWindowManager` 中性服务契约。
//!
//! 对应 IntelliJ `ToolWindowEP`/`ToolWindowLayoutProfileProvider`/`ToolWindowStateProjectService`；
//! 平台不含 gpui-kit/gpui 类型，旧 `tool_windows::TOOL_WINDOW_EP`/`ToolWindowDescriptor` 保留兼容。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;
use crate::tool_windows::{ToolWindowAnchor, ToolWindowExtensions};
use crate::ui::theme::IconSource;

/// 工具窗口扩展声明（`plugin.xml <toolWindow>` 等价）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolWindowEP {
    pub id: String,
    pub title: String,
    pub hint: String,
    pub anchor: ToolWindowAnchor,
    pub icon: Option<IconSource>,
    /// 产品/插件工厂注册 key；可信编译期插件/产品包按 key 提供 gpui-kit 工厂。
    pub factory_key: Option<String>,
    /// 可用性条件表达式/描述（由宿主解释；`None` 恒可用）。
    pub condition: Option<String>,
    pub secondary: bool,
    pub can_close_contents: bool,
    pub do_not_activate_on_start: bool,
    pub order: i32,
    pub split: bool,
    pub extensions: ToolWindowExtensions,
}

impl ToolWindowEP {
    pub fn new(id: impl Into<String>, title: impl Into<String>, anchor: ToolWindowAnchor) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            hint: String::new(),
            anchor,
            icon: None,
            factory_key: None,
            condition: None,
            secondary: false,
            can_close_contents: true,
            do_not_activate_on_start: false,
            order: 0,
            split: false,
            extensions: ToolWindowExtensions::NONE,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn with_icon(mut self, icon: IconSource) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn with_factory_key(mut self, key: impl Into<String>) -> Self {
        self.factory_key = Some(key.into());
        self
    }

    pub fn with_condition(mut self, condition: impl Into<String>) -> Self {
        self.condition = Some(condition.into());
        self
    }

    pub fn with_secondary(mut self, secondary: bool) -> Self {
        self.secondary = secondary;
        self
    }

    pub fn with_can_close_contents(mut self, can_close: bool) -> Self {
        self.can_close_contents = can_close;
        self
    }

    pub fn with_do_not_activate_on_start(mut self, value: bool) -> Self {
        self.do_not_activate_on_start = value;
        self
    }

    pub fn with_order(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    pub fn with_split(mut self, split: bool) -> Self {
        self.split = split;
        self
    }

    pub fn with_extensions(mut self, extensions: ToolWindowExtensions) -> Self {
        self.extensions = extensions;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("工具窗口 id 不能为空".to_string());
        }
        if self.title.trim().is_empty() {
            return Err(format!("工具窗口 {} 的标题不能为空", self.id));
        }
        Ok(())
    }
}

/// 布局 profile 应用模式（对应 `LayoutProfileProvider.applyMode`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutApplyMode {
    /// 只在没有用户布局时写入默认布局。
    SeedOnly,
    /// 强制应用一次（按 migrationVersion 记录，避免每次启动重置）。
    ForceOnce,
}

/// 工具窗口内容状态（多内容 tabs）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentState {
    pub id: String,
    pub title: String,
    pub selected: bool,
    pub closable: bool,
}

impl ContentState {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            selected: false,
            closable: true,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }
}

/// 工具窗口矩形（漂浮/窗口化模式位置与尺寸，逻辑像素）。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolWindowRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl ToolWindowRect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width: width.max(0.0),
            height: height.max(0.0),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// 单个工具窗口布局状态。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolWindowState {
    pub id: String,
    pub anchor: ToolWindowAnchor,
    pub order: i32,
    pub visible: bool,
    pub is_split: bool,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub content_id: Option<String>,
    pub maximized: bool,
    #[serde(default)]
    pub floating: bool,
    #[serde(default)]
    pub windowed: bool,
    #[serde(default)]
    pub auto_hide: bool,
    #[serde(default)]
    pub compact: bool,
    #[serde(default)]
    pub rect: Option<ToolWindowRect>,
}

impl ToolWindowState {
    pub fn new(id: impl Into<String>, anchor: ToolWindowAnchor, order: i32) -> Self {
        Self {
            id: id.into(),
            anchor,
            order,
            visible: false,
            is_split: false,
            width: None,
            height: None,
            content_id: None,
            maximized: false,
            floating: false,
            windowed: false,
            auto_hide: false,
            compact: false,
            rect: None,
        }
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn split(mut self, split: bool) -> Self {
        self.is_split = split;
        self
    }

    pub fn floating(mut self, floating: bool) -> Self {
        self.floating = floating;
        self
    }

    pub fn windowed(mut self, windowed: bool) -> Self {
        self.windowed = windowed;
        self
    }

    pub fn auto_hide(mut self, auto_hide: bool) -> Self {
        self.auto_hide = auto_hide;
        self
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    pub fn with_rect(mut self, rect: ToolWindowRect) -> Self {
        self.rect = Some(rect);
        self
    }
}

/// 整个工作台的工具窗口布局快照（可序列化，持久化经平台设置/窗口会话服务）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesktopLayout {
    pub version: u32,
    pub tool_windows: Vec<ToolWindowState>,
    #[serde(default)]
    pub contents: BTreeMap<String, Vec<ContentState>>,
}

impl Default for DesktopLayout {
    fn default() -> Self {
        Self {
            version: 1,
            tool_windows: Vec::new(),
            contents: BTreeMap::new(),
        }
    }
}

impl DesktopLayout {
    pub fn new(version: u32) -> Self {
        Self {
            version,
            tool_windows: Vec::new(),
            contents: BTreeMap::new(),
        }
    }

    pub fn tool_window(&self, id: &str) -> Option<&ToolWindowState> {
        self.tool_windows.iter().find(|state| state.id == id)
    }

    pub fn tool_window_mut(&mut self, id: &str) -> Option<&mut ToolWindowState> {
        self.tool_windows.iter_mut().find(|state| state.id == id)
    }
}

/// 布局 profile 描述符（对应 `ToolWindowLayoutProfileProvider`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutProfileDescriptor {
    pub id: String,
    pub layout: DesktopLayout,
    pub apply_mode: LayoutApplyMode,
    pub migration_version: u32,
    /// 是否属于 new UI 维度（旧/新 UI 可按 profile 区分）。
    pub new_ui: bool,
}

impl LayoutProfileDescriptor {
    pub fn new(id: impl Into<String>, layout: DesktopLayout, apply_mode: LayoutApplyMode) -> Self {
        Self {
            id: id.into(),
            layout,
            apply_mode,
            migration_version: 1,
            new_ui: true,
        }
    }

    pub fn with_migration_version(mut self, version: u32) -> Self {
        self.migration_version = version;
        self
    }

    pub fn with_new_ui(mut self, new_ui: bool) -> Self {
        self.new_ui = new_ui;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("布局 profile id 不能为空".to_string());
        }
        Ok(())
    }
}

/// 工具窗口框架扩展点（应用级；旧 `keyide.toolWindow`/`TOOL_WINDOW_EP` 兼容并存）。
pub const TOOL_WINDOW_FRAMEWORK_EP: ExtensionPoint<ToolWindowEP> =
    ExtensionPoint::new("keyide.toolWindow.framework", ExtensionArea::Application);

/// 工具窗口布局 profile 扩展点（应用级）。
pub const TOOL_WINDOW_LAYOUT_PROFILE_EP: ExtensionPoint<LayoutProfileDescriptor> =
    ExtensionPoint::new(
        "keyide.toolWindowLayoutProfileProvider",
        ExtensionArea::Application,
    );

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application
        .extensions()
        .declare(&TOOL_WINDOW_FRAMEWORK_EP)?;
    application
        .extensions()
        .declare(&TOOL_WINDOW_LAYOUT_PROFILE_EP)
}

pub fn contribute_tool_window(host: &mut PluginHost<'_>, ep: ToolWindowEP) {
    let order = ep.order;
    host.register_extension(&TOOL_WINDOW_FRAMEWORK_EP, order, ep);
}

pub fn contribute_layout_profile(host: &mut PluginHost<'_>, profile: LayoutProfileDescriptor) {
    host.register_extension(&TOOL_WINDOW_LAYOUT_PROFILE_EP, 0, profile);
}

/// 工具窗口管理器中性服务契约（按窗口/工程实现见 `keyide-ui::tool_windows`）。
pub trait ToolWindowManager {
    fn register(&self, ep: ToolWindowEP) -> Result<(), String>;
    fn unregister(&self, id: &str) -> bool;
    fn tool_window_ids(&self) -> Vec<String>;
    fn state(&self, id: &str) -> Option<ToolWindowState>;
    fn show(&self, id: &str) -> bool;
    fn hide(&self, id: &str) -> bool;
    fn activate(&self, id: &str) -> bool;
    fn is_visible(&self, id: &str) -> bool;
    fn snapshot(&self) -> DesktopLayout;
    fn apply_layout(&self, layout: DesktopLayout) -> Vec<String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};

    struct WindowPlugin;
    impl Plugin for WindowPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("window-plugin", "Window Plugin", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_tool_window(
                host,
                ToolWindowEP::new("sandbox", "沙箱", ToolWindowAnchor::Bottom)
                    .with_hint("插件工具窗口")
                    .with_icon(IconSource::bytes(b"<svg/>".to_vec()))
                    .with_factory_key("sandbox")
                    .with_condition("project.hasSandbox")
                    .with_secondary(true)
                    .with_can_close_contents(false)
                    .with_do_not_activate_on_start(true)
                    .with_order(4)
                    .with_split(true)
                    .with_extensions(ToolWindowExtensions::NONE.with_floating()),
            );
            let layout = DesktopLayout {
                version: 2,
                tool_windows: vec![
                    ToolWindowState::new("project", ToolWindowAnchor::Left, 0).visible(true),
                ],
                contents: BTreeMap::from([(
                    "project".to_string(),
                    vec![ContentState::new("tree", "项目").selected(true)],
                )]),
            };
            contribute_layout_profile(
                host,
                LayoutProfileDescriptor::new("default", layout, LayoutApplyMode::SeedOnly)
                    .with_migration_version(3)
                    .with_new_ui(true),
            );
        }
    }

    #[test]
    fn tool_window_ep_and_layout_profile_flow_through_extension_points() {
        let app = Application::new(std::env::temp_dir().join(format!(
            "keyide-platform-ui-toolwindow-{}",
            std::process::id()
        )));
        declare_extensions(&app).expect("声明工具窗口框架 EP");
        let report = app.load_plugins(&[&WindowPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let entries = app.extensions().items(&TOOL_WINDOW_FRAMEWORK_EP);
        assert_eq!(entries.len(), 1);
        let ep = &entries[0].value;
        assert_eq!(ep.id, "sandbox");
        assert_eq!(ep.anchor, ToolWindowAnchor::Bottom);
        assert_eq!(ep.factory_key.as_deref(), Some("sandbox"));
        assert_eq!(ep.condition.as_deref(), Some("project.hasSandbox"));
        assert!(ep.secondary);
        assert!(!ep.can_close_contents);
        assert!(ep.do_not_activate_on_start);
        assert!(ep.split);
        assert!(ep.extensions.floating);
        assert!(ep.validate().is_ok());
        assert!(
            ToolWindowEP::new("", "x", ToolWindowAnchor::Left)
                .validate()
                .is_err()
        );
        assert!(
            ToolWindowEP::new("x", " ", ToolWindowAnchor::Left)
                .validate()
                .is_err()
        );

        let profiles = app.extensions().items(&TOOL_WINDOW_LAYOUT_PROFILE_EP);
        assert_eq!(profiles.len(), 1);
        let profile = &profiles[0].value;
        assert_eq!(profile.id, "default");
        assert_eq!(profile.apply_mode, LayoutApplyMode::SeedOnly);
        assert_eq!(profile.migration_version, 3);
        assert!(profile.new_ui);
        assert_eq!(
            profile.layout.tool_window("project").map(|s| s.visible),
            Some(true)
        );
        assert_eq!(profile.layout.contents["project"][0].title, "项目");
    }

    #[test]
    fn layout_dtos_round_trip_through_json() {
        let layout = DesktopLayout {
            version: 1,
            tool_windows: vec![
                ToolWindowState::new("terminal", ToolWindowAnchor::Bottom, 2).visible(true),
            ],
            contents: BTreeMap::from([(
                "terminal".to_string(),
                vec![ContentState::new("local", "终端").selected(true)],
            )]),
        };
        let json = serde_json::to_string(&layout).expect("序列化布局");
        let decoded: DesktopLayout = serde_json::from_str(&json).expect("反序列化布局");
        assert_eq!(decoded, layout);
        let profile = LayoutProfileDescriptor::new("p", layout, LayoutApplyMode::ForceOnce);
        let json = serde_json::to_string(&profile).expect("序列化 profile");
        let decoded: LayoutProfileDescriptor =
            serde_json::from_str(&json).expect("反序列化 profile");
        assert_eq!(decoded, profile);
    }
}
