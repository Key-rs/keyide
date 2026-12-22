//! 新设置页统一注册表：每页以 `SettingsPageModule` 接入，`IdeaSettingsPages` 遍历分发
//! 脏态/输入框/校验/Apply 更新/保存/放弃/渲染/设置事件，避免继续在 `mod.rs` 堆叠逐页分支。
//!
//! 旧 20 个已完成页面保留原有分支与薄接线（不回退、不重写）；新页面一律走本注册表。

use keyide_platform::application::{Application, Project};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsChanged, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::InputState;
use keyide_ui::api::kit::{AnyElement, App, Context, Entity, WeakEntity, Window};
use keyide_ui::api::settings::ui::SettingsView;

use super::IdeaSettingsPages;

/// 新页面初始化上下文（由 `IdeaSettingsPages::new` 组装）。
#[allow(dead_code)]
pub(super) struct PageInitContext {
    pub application: Option<Application>,
    pub project: Option<Project>,
    pub settings: Option<SettingsService>,
    pub view: WeakEntity<SettingsView>,
}

/// 统一页面模块：一个页面一个实现，注册进 `IdeaSettingsPages::modules` 后由壳统一分发。
pub(super) trait SettingsPageModule {
    fn page_id(&self) -> &'static str;
    fn factory_key(&self) -> &'static str;
    /// raw key 前缀，用于把 Apply 校验错误映射回本页。
    fn key_prefix(&self) -> &'static str;
    fn content_width(&self) -> Option<f32> {
        None
    }
    fn input_entities(&self) -> Vec<Entity<InputState>> {
        Vec::new()
    }
    fn is_dirty(&self, cx: &App) -> bool;
    fn validate(&self, cx: &App) -> Result<(), String> {
        let _ = cx;
        Ok(())
    }
    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)>;
    fn mark_saved(&mut self, cx: &App);
    fn discard(&mut self, window: &mut Window, cx: &mut Context<IdeaSettingsPages>);
    fn render(&self, style: &Settings, cx: &mut Context<IdeaSettingsPages>) -> AnyElement;
    fn on_settings_changed(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<IdeaSettingsPages>,
        _events: &[SettingsChanged],
    ) {
    }
    /// 测试/诊断用的字段展示值（可选实现）。
    fn debug_value(&self, _field: &str) -> Option<String> {
        None
    }

    /// 测试/诊断用的页面输入框（可选实现）。
    fn debug_input(&self, _field: &str) -> Option<Entity<InputState>> {
        None
    }
}
