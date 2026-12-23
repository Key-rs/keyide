//! 插件设置页工厂懒实例化：未打开页面不构造模块，首次渲染时构造且缓存。

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyElement, App, Context, IntoElement as _, TestAppContext, Window};

use keyide_platform::plugin::PluginId;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::{APPLICATION_CONFIGURABLE_EP, ConfigurableEP};
use keyide_ui::api::design::Settings;
use keyide_ui::api::settings::pages::SettingsPagesHost;
use keyide_ui::api::settings::pages::factory_registry::register_page_factory;
use keyide_ui::api::settings::ui::SettingsPageModule;
use keyide_ui::api::settings::ui::SettingsView;
use keyide_ui::api::settings::ui::tree::TreeNode;

struct LazyProbePage;

impl SettingsPageModule<SettingsPagesHost> for LazyProbePage {
    fn page_id(&self) -> &'static str {
        "vendor.lazy.page"
    }

    fn factory_key(&self) -> &'static str {
        "vendor.lazy.page"
    }

    fn key_prefix(&self) -> &'static str {
        "vendor.lazy."
    }

    fn input_entities(
        &self,
        _host: &SettingsPagesHost,
        _cx: &App,
    ) -> Vec<gpui_kit::Entity<gpui_kit::component::input::InputState>> {
        Vec::new()
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, _cx: &App) -> bool {
        false
    }

    fn build_updates(
        &self,
        _host: &SettingsPagesHost,
        _cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        Vec::new()
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, _cx: &mut Context<SettingsPagesHost>) {}

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        _window: &mut Window,
        _cx: &mut Context<SettingsPagesHost>,
    ) {
    }

    fn render(
        &self,
        _host: &SettingsPagesHost,
        _node: &TreeNode,
        _style: &Settings,
        _cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        gpui_kit::div().into_any_element()
    }
}

fn temp_root(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-lazy-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

#[gpui_kit::test]
fn plugin_page_factory_is_invoked_lazily_and_reused(cx: &mut TestAppContext) {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    register_page_factory(
        "vendor.lazy.page",
        Arc::new(move |_window, _cx, _init| {
            counter.fetch_add(1, Ordering::SeqCst);
            Box::new(LazyProbePage)
        }),
    );

    let (root, config) = temp_root("page-module");
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    application
        .extensions()
        .register(
            &APPLICATION_CONFIGURABLE_EP,
            PluginId::interned("vendor.lazy"),
            100,
            ConfigurableEP::new("vendor.lazy.page", "懒加载测试页")
                .with_description("首次打开时才构造页面模块")
                .in_scope(SettingScope::Project)
                .with_group("group.tools")
                .with_factory_key("vendor.lazy.page")
                .lazy(),
        )
        .expect("注册懒加载设置页");

    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "初始打开 look-feel 不应构造未访问的插件页"
        );
        view.update(cx, |view, cx| {
            view.select_page("vendor.lazy.page", true, cx)
        });
        window.render_frame(cx);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "首次选择并渲染插件页时实例化页面模块"
        );
        window.render_frame(cx);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "重复渲染同一页不重复构造页面模块"
        );
        view.update(cx, |view, cx| view.select_page("look-feel", true, cx));
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            view.select_page("vendor.lazy.page", true, cx)
        });
        window.render_frame(cx);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "切回已访问页面复用缓存的页面模块"
        );
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
