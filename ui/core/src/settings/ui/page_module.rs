//! 可复用设置页模块契约（Phase 4b）。
//!
//! 页面生命周期由设置壳（任意 `Host`）统一分发：脏态、输入框、校验、Apply 更新、保存、
//! 放弃、渲染与设置事件。产品包、插件包可复用同一 trait，无需依赖具体产品页宿主类型。

use std::any::Any;

use gpui_kit::component::input::InputState;
use gpui_kit::{AnyElement, App, Context, Entity, WeakEntity, Window};
use keyide_platform::application::{Application, Project};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsChanged, SettingsService};

use crate::design::Settings;
use crate::settings::ui::tree::TreeNode;
use crate::settings::ui::{SettingsPageChrome, SettingsView};

/// 设置页初始化上下文（由具体设置页宿主在创建模块时组装）。
#[derive(Clone)]
pub struct PageInitContext {
    pub application: Option<Application>,
    pub project: Option<Project>,
    pub settings: Option<SettingsService>,
    pub view: WeakEntity<SettingsView>,
}

/// 统一设置页模块：一个页面一个实现，由宿主 `Host` 分发全部生命周期动作。
/// `host` 参数让宿主持有共享草稿状态的核心页面也能按统一模块契约接入；
/// 自持有状态的插件页可忽略该参数。
pub trait SettingsPageModule<Host: 'static>: Any {
    fn page_id(&self) -> &'static str;
    fn factory_key(&self) -> &'static str;
    /// raw key 前缀，用于把 Apply 校验错误映射回本页。
    fn key_prefix(&self) -> &'static str;
    fn content_width(&self) -> Option<f32> {
        None
    }
    fn chrome(&self, _style: &Settings, _cx: &mut Context<Host>) -> SettingsPageChrome {
        SettingsPageChrome::default()
    }
    fn input_entities(&self, _host: &Host, _cx: &App) -> Vec<Entity<InputState>> {
        Vec::new()
    }
    fn is_dirty(&self, host: &Host, cx: &App) -> bool;
    fn validate(&self, host: &Host, cx: &App) -> Result<(), String> {
        let _ = (host, cx);
        Ok(())
    }
    fn build_updates(&self, host: &Host, cx: &App) -> Vec<(String, SettingScope, Value)>;
    fn mark_saved(&mut self, host: &mut Host, cx: &mut Context<Host>);
    fn discard(&mut self, host: &mut Host, window: &mut Window, cx: &mut Context<Host>);
    fn render(
        &self,
        host: &Host,
        node: &TreeNode,
        style: &Settings,
        cx: &mut Context<Host>,
    ) -> AnyElement;
    fn on_settings_changed(
        &mut self,
        _host: &mut Host,
        _window: &mut Window,
        _cx: &mut Context<Host>,
        _events: &[SettingsChanged],
    ) {
    }
    /// 校验错误归属判定；默认按 `key_prefix` 前缀匹配（支持带尾随 `.` 的前缀）。
    fn owns_key(&self, key: &str) -> bool {
        let prefix = self.key_prefix();
        if prefix.is_empty() {
            false
        } else if prefix.ends_with('.') {
            key.starts_with(prefix)
        } else {
            key == prefix || key.starts_with(&format!("{prefix}."))
        }
    }
    /// Apply 事务成功后的收尾：运行时副作用 + mark_saved；默认只 mark_saved。
    fn after_apply(
        &mut self,
        host: &mut Host,
        _application: Option<&Application>,
        cx: &mut Context<Host>,
    ) -> Result<(), String> {
        self.mark_saved(host, cx);
        Ok(())
    }
    /// 测试/诊断用的字段展示值（可选实现）。
    fn debug_value(&self, _host: &Host, _field: &str) -> Option<String> {
        None
    }

    /// 测试/诊断用的页面输入框（可选实现）。
    fn debug_input(&self, _host: &Host, _field: &str) -> Option<Entity<InputState>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::IntoElement as _;

    struct DummyHost;
    struct DemoPage;

    impl SettingsPageModule<DummyHost> for DemoPage {
        fn page_id(&self) -> &'static str {
            "demo"
        }

        fn factory_key(&self) -> &'static str {
            "demo"
        }

        fn key_prefix(&self) -> &'static str {
            "demo."
        }

        fn is_dirty(&self, _host: &DummyHost, _cx: &App) -> bool {
            false
        }

        fn build_updates(
            &self,
            _host: &DummyHost,
            _cx: &App,
        ) -> Vec<(String, SettingScope, Value)> {
            Vec::new()
        }

        fn mark_saved(&mut self, _host: &mut DummyHost, _cx: &mut Context<DummyHost>) {}

        fn discard(
            &mut self,
            _host: &mut DummyHost,
            _window: &mut Window,
            _cx: &mut Context<DummyHost>,
        ) {
        }

        fn render(
            &self,
            _host: &DummyHost,
            _node: &TreeNode,
            _style: &Settings,
            _cx: &mut Context<DummyHost>,
        ) -> AnyElement {
            gpui_kit::div().into_any_element()
        }
    }

    #[test]
    fn page_module_contract_is_object_safe_for_host_type() {
        let host = DummyHost;
        let page: Box<dyn SettingsPageModule<DummyHost>> = Box::new(DemoPage);
        assert_eq!(page.page_id(), "demo");
        assert_eq!(page.factory_key(), "demo");
        assert_eq!(page.key_prefix(), "demo.");
        assert_eq!(page.debug_value(&host, "field"), None);
        assert!(page.owns_key("demo.value"));
        assert!(!page.owns_key("other.value"));
    }
}
