//! Host Services（F-1）：通用 UI 面向的宿主服务 trait/Global 注册与产品品牌快照。
//!
//! 实现由根组合根（过渡期 `src/host.rs`）或产品包注入；`keyide-ui` 不引用根包/产品具体类型。
//! 多窗口正确性：窗口相关能力一律显式传 `AnyWindowHandle`，由 `UiHost::window_host` 解析对应
//! 窗口上下文，禁止新增“当前窗口兼容镜像”路径。

use std::path::Path;
use std::rc::Rc;

use gpui_kit::{AnyWindowHandle, App, Global, Subscription, Window};
use keyide_platform::application::{Application, Project};
use keyide_platform::language::TextRange;
use keyide_platform::search::SearchResponse;
use keyide_platform::tasks::CancelToken;
use keyide_platform::ui::host::{ActiveFileInfo, HostWindowId};
use keyide_platform::ui::settings::{LanguageServerHealthInfo, LanguageServerTemplateInfo};

use crate::context::UiContext;
use crate::panels::PanelName;

mod hooks;
pub mod root;
pub use hooks::*;

/// 宿主层总入口：应用/工程/窗口上下文解析与日志。
pub trait UiHost: 'static {
    fn application(&self, cx: &App) -> Option<Application>;
    fn project(&self, cx: &App) -> Option<Project>;
    fn window_host(&self, cx: &App, window: AnyWindowHandle) -> Option<Rc<dyn WindowHost>>;
    fn log_error(&self, message: &str);
    fn log_warn(&self, message: &str);
    fn debug_enabled(&self) -> bool {
        false
    }
}

/// 单个窗口的宿主服务：窗口上下文、活动文件、动作上下文数据与文件打开。
pub trait WindowHost: 'static {
    fn window_id(&self) -> HostWindowId;
    fn application(&self) -> Application;
    fn project(&self) -> Project;
    fn active_file(&self, cx: &App) -> Option<ActiveFileInfo>;
    fn context_data(&self, cx: &App, key: &str) -> Option<String>;
    fn open_file(&self, path: &Path, window: &mut Window, cx: &mut App) -> Result<(), String>;
    /// 激活/显示工具窗（过渡期可 no-op；F-6 起接入停靠区真源）。
    fn reveal_tool_window(&self, _name: PanelName, _window: &mut Window, _cx: &mut App) {}
}

struct HostServicesState(Option<Rc<dyn UiHost>>);

impl Global for HostServicesState {}

/// 安装 Host Services（组合根在 bootstrap 阶段调用；覆盖已有实现）。
pub fn install_host_services(cx: &mut App, host: Rc<dyn UiHost>) {
    cx.set_global(HostServicesState(Some(host)));
}

/// 当前 Host Services；未安装返回 `None`（调用方显式降级）。
pub fn host_services(cx: &App) -> Option<Rc<dyn UiHost>> {
    cx.try_global::<HostServicesState>()
        .and_then(|state| state.0.clone())
}

struct ApplicationState(Option<Application>);

impl Global for ApplicationState {}

/// 安装当前 `Application`（组合根 bootstrap 阶段调用；应用级服务跨窗口共享）。
pub fn install_application(cx: &mut App, application: Application) {
    cx.set_global(ApplicationState(Some(application)));
}

/// 当前 `Application` 服务句柄；未安装时返回 `None`。
pub fn current_application(cx: &App) -> Option<Application> {
    cx.try_global::<ApplicationState>()
        .and_then(|state| state.0.clone())
}

pub fn host_application(cx: &App) -> Option<Application> {
    host_services(cx)
        .and_then(|host| host.application(cx))
        .or_else(|| current_application(cx))
}

pub fn host_project(cx: &App) -> Option<Project> {
    host_services(cx).and_then(|host| host.project(cx))
}

pub fn host_window(cx: &App, window: AnyWindowHandle) -> Option<Rc<dyn WindowHost>> {
    host_services(cx)?.window_host(cx, window)
}

/// 记录告警：优先走已安装宿主，缺失宿主时退回当前 `Application` 日志服务。
pub fn log_warn(cx: &App, message: impl Into<String>) {
    let message = message.into();
    if let Some(host) = host_services(cx) {
        host.log_warn(&message);
    } else if let Some(application) = current_application(cx) {
        let _ = application.logs().warn("ui", message);
    }
}

/// 记录错误：优先走已安装宿主，缺失宿主时退回当前 `Application` 日志服务。
pub fn log_error(cx: &App, message: impl Into<String>) {
    let message = message.into();
    if let Some(host) = host_services(cx) {
        host.log_error(&message);
    } else if let Some(application) = current_application(cx) {
        let _ = application.logs().error("ui", message);
    }
}

/// 当前窗口的宿主标识；无宿主/未解析窗口时返回 `None`。
pub fn current_window_id(cx: &App, window: AnyWindowHandle) -> Option<HostWindowId> {
    host_window(cx, window).map(|host| host.window_id())
}

/// 动作系统宿主（F-4）：命令上下文数据、动作呈现上下文、插件命令/面板动作的宿主能力。
/// 窗口相关方法显式接收 `Option<AnyWindowHandle>`；`None` 仅用于无窗口动作入口的过渡降级。
pub trait ActionHost: 'static {
    fn application(&self, cx: &App, window: Option<AnyWindowHandle>) -> Option<Application>;
    fn project(&self, cx: &App, window: Option<AnyWindowHandle>) -> Option<Project>;
    fn context_data(&self, cx: &App, window: Option<AnyWindowHandle>, key: &str) -> Option<String>;
    fn ui_context(&self, cx: &App, window: Option<AnyWindowHandle>) -> UiContext;
    fn log_error(&self, message: &str);
    fn open_settings(
        &self,
        window: &mut Window,
        cx: &mut App,
        page: Option<&str>,
        query: Option<&str>,
    );
    fn open_file_at(
        &self,
        window: &mut Window,
        cx: &mut App,
        path: &Path,
        range: Option<TextRange>,
    ) -> Result<(), String>;
    fn search_everywhere(
        &self,
        cx: &App,
        application: Application,
        project: Project,
        query: &str,
        limit: usize,
        cancel: &CancelToken,
    ) -> Option<SearchResponse>;

    /// Search Everywhere restricted to one IDEA-style tab; hosts without tab
    /// support fall back to the flat query.
    #[allow(clippy::too_many_arguments)]
    fn search_everywhere_in_tab(
        &self,
        cx: &App,
        application: Application,
        project: Project,
        query: &str,
        tab: Option<&str>,
        include_non_project: bool,
        limit: usize,
        cancel: &CancelToken,
    ) -> Option<SearchResponse> {
        let _ = (tab, include_non_project);
        self.search_everywhere(cx, application, project, query, limit, cancel)
    }
    fn notify_warning(&self, window: &mut Window, cx: &mut App, message: &str);
    fn invoke_handler(&self, id: &str, window: &mut Window, cx: &mut App) -> bool {
        let _ = (id, window, cx);
        false
    }
}

struct ActionHostState(Option<Rc<dyn ActionHost>>);

impl Global for ActionHostState {}

/// 安装动作宿主（组合根在 bootstrap 阶段调用；覆盖已有实现）。
pub fn install_action_host(cx: &mut App, host: Rc<dyn ActionHost>) {
    cx.set_global(ActionHostState(Some(host)));
}

/// 当前动作宿主；未安装返回 `None`（动作系统显式降级）。
pub fn action_host(cx: &App) -> Option<Rc<dyn ActionHost>> {
    cx.try_global::<ActionHostState>()
        .and_then(|state| state.0.clone())
}

/// 设置系统宿主（F-5）：产品设置页/通用设置壳所需的应用运行时段能力。
pub trait SettingsHost: 'static {
    fn log_warn(&self, message: &str);
    fn language_server_templates(&self, cx: &App) -> Vec<LanguageServerTemplateInfo>;
    fn language_server_health(
        &self,
        cx: &App,
        window: Option<AnyWindowHandle>,
        server_id: &str,
    ) -> Option<LanguageServerHealthInfo>;
    fn restart_language_server(
        &self,
        cx: &mut App,
        window: Option<AnyWindowHandle>,
        server_id: &str,
    );
    fn reload_run(&self, cx: &mut App, window: Option<AnyWindowHandle>, project: &Project);
    fn reload_debug(&self, cx: &mut App, window: Option<AnyWindowHandle>);
    fn reload_tests(&self, cx: &mut App, window: Option<AnyWindowHandle>, project: &Project);
    fn reload_language(&self, cx: &mut App, window: Option<AnyWindowHandle>, project: &Project);
    fn plugin_is_managed(&self, cx: &App, plugin_id: &str) -> bool;
    fn set_plugin_enabled(&self, cx: &mut App, plugin_id: &str, disabled: bool);
    fn restart_plugin_host(&self, cx: &mut App, plugin_id: &str);
    fn stop_plugin_host(&self, cx: &mut App, plugin_id: &str);
    fn subscribe_language(
        &self,
        cx: &mut App,
        window: Option<AnyWindowHandle>,
        on_change: Rc<dyn Fn(&mut App)>,
    ) -> Option<Subscription>;
    fn subscribe_extension_host(
        &self,
        cx: &mut App,
        on_change: Rc<dyn Fn(&mut App)>,
    ) -> Option<Subscription>;
}

struct SettingsHostState(Option<Rc<dyn SettingsHost>>);

impl Global for SettingsHostState {}

/// 安装设置宿主（组合根在 bootstrap 阶段调用；覆盖已有实现）。
pub fn install_settings_host(cx: &mut App, host: Rc<dyn SettingsHost>) {
    cx.set_global(SettingsHostState(Some(host)));
}

/// 当前设置宿主；未安装返回 `None`（设置页显式降级）。
pub fn settings_host(cx: &App) -> Option<Rc<dyn SettingsHost>> {
    cx.try_global::<SettingsHostState>()
        .and_then(|state| state.0.clone())
}

/// 产品品牌快照（品牌/logo/Home 标题由产品包提供，通用 UI 只读快照）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProductBrand {
    pub id: String,
    pub display_name: String,
    pub home_title: String,
    pub home_default_keymap: Option<&'static str>,
    pub logo: Option<&'static [u8]>,
}

impl ProductBrand {
    pub fn new(
        id: impl Into<String>,
        display_name: impl Into<String>,
        home_title: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            display_name: display_name.into(),
            home_title: home_title.into(),
            home_default_keymap: None,
            logo: None,
        }
    }

    pub fn with_logo(mut self, logo: &'static [u8]) -> Self {
        self.logo = Some(logo);
        self
    }
}

struct ProductBrandState(Option<ProductBrand>);

impl Global for ProductBrandState {}

/// 安装当前产品品牌快照（产品安装时由组合根/产品包调用）。
pub fn install_product_brand(cx: &mut App, brand: ProductBrand) {
    cx.set_global(ProductBrandState(Some(brand)));
}

/// 当前产品品牌快照；未安装时返回 `None`（由调用方使用中性占位，不在 keyide-ui 硬编码产品名）。
pub fn current_product_brand(cx: &App) -> Option<ProductBrand> {
    cx.try_global::<ProductBrandState>()
        .and_then(|state| state.0.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Render, Styled as _, TestAppContext, div, px, size,
    };

    struct EmptyView;

    impl Render for EmptyView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    struct FakeWindowHost {
        id: HostWindowId,
        application: Application,
        project: Project,
        active_file: Option<ActiveFileInfo>,
        context: Option<(String, String)>,
    }

    impl WindowHost for FakeWindowHost {
        fn window_id(&self) -> HostWindowId {
            self.id
        }

        fn application(&self) -> Application {
            self.application.clone()
        }

        fn project(&self) -> Project {
            self.project.clone()
        }

        fn active_file(&self, _: &App) -> Option<ActiveFileInfo> {
            self.active_file.clone()
        }

        fn context_data(&self, _: &App, key: &str) -> Option<String> {
            self.context
                .as_ref()
                .filter(|(candidate, _)| candidate == key)
                .map(|(_, value)| value.clone())
        }

        fn open_file(&self, _: &Path, _: &mut Window, _: &mut App) -> Result<(), String> {
            Ok(())
        }
    }

    struct FakeUiHost {
        application: Application,
        project: Project,
        windows: std::collections::HashMap<u64, Rc<dyn WindowHost>>,
    }

    impl UiHost for FakeUiHost {
        fn application(&self, _: &App) -> Option<Application> {
            Some(self.application.clone())
        }

        fn project(&self, _: &App) -> Option<Project> {
            Some(self.project.clone())
        }

        fn window_host(&self, _: &App, window: AnyWindowHandle) -> Option<Rc<dyn WindowHost>> {
            self.windows.get(&window.window_id().as_u64()).cloned()
        }

        fn log_error(&self, _: &str) {}

        fn log_warn(&self, _: &str) {}
    }

    #[gpui_kit::test]
    fn missing_host_degrades_to_none(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert!(host_services(cx).is_none());
            assert!(host_application(cx).is_none());
            assert!(host_project(cx).is_none());
            assert!(current_product_brand(cx).is_none());
        });
    }

    #[gpui_kit::test]
    fn host_services_isolate_window_contexts_and_allow_override(cx: &mut TestAppContext) {
        let base =
            std::env::temp_dir().join(format!("keyide-host-services-{}", std::process::id()));
        let application = Application::new(base.join("config"));
        let project = application.open_project("demo");
        let window1: AnyWindowHandle = cx
            .open_window(size(px(320.), px(240.)), |window, cx| {
                let view = cx.new(|_| EmptyView);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        let window2: AnyWindowHandle = cx
            .open_window(size(px(320.), px(240.)), |window, cx| {
                let view = cx.new(|_| EmptyView);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        let id1 = HostWindowId::new(window1.window_id().as_u64());
        let id2 = HostWindowId::new(window2.window_id().as_u64());
        assert_ne!(id1, id2);
        let host1: Rc<dyn WindowHost> = Rc::new(FakeWindowHost {
            id: id1,
            application: application.clone(),
            project: project.clone(),
            active_file: Some(ActiveFileInfo::new("one.rs", "/tmp/one.rs")),
            context: Some(("selectedPath".to_string(), "/tmp/one.rs".to_string())),
        });
        let host2: Rc<dyn WindowHost> = Rc::new(FakeWindowHost {
            id: id2,
            application: application.clone(),
            project: project.clone(),
            active_file: Some(ActiveFileInfo::new("two.rs", "/tmp/two.rs")),
            context: None,
        });
        let fake = Rc::new(FakeUiHost {
            application: application.clone(),
            project,
            windows: std::collections::HashMap::from([(id1.value(), host1), (id2.value(), host2)]),
        });
        cx.update(|cx| install_host_services(cx, fake));
        cx.read(|cx| {
            assert_eq!(
                host_application(cx).map(|app| app.config_dir().to_path_buf()),
                Some(base.join("config"))
            );
            assert!(host_project(cx).is_some());
            let resolved1 = host_window(cx, window1).expect("窗口 1 宿主");
            let resolved2 = host_window(cx, window2).expect("窗口 2 宿主");
            assert_eq!(resolved1.window_id(), id1);
            assert_eq!(resolved2.window_id(), id2);
            assert_eq!(
                resolved1.active_file(cx).map(|file| file.name),
                Some("one.rs".to_string())
            );
            assert_eq!(
                resolved2.active_file(cx).map(|file| file.name),
                Some("two.rs".to_string())
            );
            assert_eq!(
                resolved1.context_data(cx, "selectedPath").as_deref(),
                Some("/tmp/one.rs")
            );
            assert!(resolved2.context_data(cx, "selectedPath").is_none());
            assert_eq!(current_window_id(cx, window1), Some(id1));
        });

        // 覆盖安装后旧宿主不再可见；未登记窗口返回 None。
        let replacement = Rc::new(FakeUiHost {
            application,
            project: cx.read(|cx| host_project(cx).expect("project")),
            windows: std::collections::HashMap::new(),
        });
        cx.update(|cx| install_host_services(cx, replacement));
        cx.read(|cx| {
            assert!(host_window(cx, window1).is_none());
            assert!(current_window_id(cx, window2).is_none());
        });
    }

    #[gpui_kit::test]
    fn action_host_missing_degrades_and_installed_host_isolates_windows(cx: &mut TestAppContext) {
        use keyide_platform::ui::data::{DataSink, SELECTED_PATH};

        struct FakeActionHost {
            windows: std::collections::HashMap<u64, String>,
        }

        impl ActionHost for FakeActionHost {
            fn application(&self, _: &App, _: Option<AnyWindowHandle>) -> Option<Application> {
                None
            }

            fn project(&self, _: &App, _: Option<AnyWindowHandle>) -> Option<Project> {
                None
            }

            fn context_data(
                &self,
                _: &App,
                window: Option<AnyWindowHandle>,
                key: &str,
            ) -> Option<String> {
                if key != keyide_platform::commands::DATA_SELECTED_PATH {
                    return None;
                }
                let window = window?;
                self.windows.get(&window.window_id().as_u64()).cloned()
            }

            fn ui_context(&self, _: &App, window: Option<AnyWindowHandle>) -> UiContext {
                let mut sink = DataSink::new();
                if let Some(path) = window
                    .and_then(|window| self.windows.get(&window.window_id().as_u64()).cloned())
                {
                    sink.put(SELECTED_PATH, std::path::PathBuf::from(path));
                }
                UiContext::from_snapshot(sink.into_snapshot(), 0)
            }

            fn log_error(&self, _: &str) {}

            fn open_settings(&self, _: &mut Window, _: &mut App, _: Option<&str>, _: Option<&str>) {
            }

            fn open_file_at(
                &self,
                _: &mut Window,
                _: &mut App,
                _: &Path,
                _: Option<TextRange>,
            ) -> Result<(), String> {
                Ok(())
            }

            fn search_everywhere(
                &self,
                _: &App,
                _: Application,
                _: Project,
                _: &str,
                _: usize,
                _: &CancelToken,
            ) -> Option<SearchResponse> {
                None
            }

            fn notify_warning(&self, _: &mut Window, _: &mut App, _: &str) {}
        }

        cx.update(|cx| assert!(action_host(cx).is_none()));
        let window1: AnyWindowHandle = cx
            .open_window(size(px(320.), px(240.)), |window, cx| {
                let view = cx.new(|_| EmptyView);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        let window2: AnyWindowHandle = cx
            .open_window(size(px(320.), px(240.)), |window, cx| {
                let view = cx.new(|_| EmptyView);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        let host = Rc::new(FakeActionHost {
            windows: std::collections::HashMap::from([
                (window1.window_id().as_u64(), "/tmp/one.rs".to_string()),
                (window2.window_id().as_u64(), "/tmp/two.rs".to_string()),
            ]),
        });
        cx.update(|cx| install_action_host(cx, host));
        cx.read(|cx| {
            let host = action_host(cx).expect("动作宿主");
            assert_eq!(
                host.context_data(
                    cx,
                    Some(window1),
                    keyide_platform::commands::DATA_SELECTED_PATH
                )
                .as_deref(),
                Some("/tmp/one.rs")
            );
            assert_eq!(
                host.context_data(
                    cx,
                    Some(window2),
                    keyide_platform::commands::DATA_SELECTED_PATH
                )
                .as_deref(),
                Some("/tmp/two.rs")
            );
            let context1 = host.ui_context(cx, Some(window1));
            assert_eq!(
                context1
                    .data(SELECTED_PATH)
                    .map(|path| path.to_string_lossy().into_owned()),
                Some("/tmp/one.rs".to_string())
            );
            let context2 = host.ui_context(cx, Some(window2));
            assert_eq!(
                context2
                    .data(SELECTED_PATH)
                    .map(|path| path.to_string_lossy().into_owned()),
                Some("/tmp/two.rs".to_string())
            );
            assert!(host.ui_context(cx, None).data(SELECTED_PATH).is_none());
        });
    }

    #[gpui_kit::test]
    fn product_hooks_install_override_and_missing_degrades(cx: &mut TestAppContext) {
        use std::cell::Cell;

        let first_called = std::rc::Rc::new(Cell::new(false));
        let second_called = std::rc::Rc::new(Cell::new(false));
        cx.update(|cx| {
            assert!(product_hooks(cx).is_none());
            let first = first_called.clone();
            install_product_hooks(
                cx,
                ProductHooks {
                    install_panel_services: std::rc::Rc::new(|_, _| {}),
                    install_settings_entry_menu: std::rc::Rc::new(move |_| first.set(true)),
                    local_history_open: std::rc::Rc::new(|_, _, _| {}),
                    health_check: std::rc::Rc::new(|_| {}),
                },
            );
            let hooks = product_hooks(cx).expect("产品钩子");
            (hooks.install_settings_entry_menu)(cx);
            assert!(first_called.get());

            let second = second_called.clone();
            install_product_hooks(
                cx,
                ProductHooks {
                    install_panel_services: std::rc::Rc::new(|_, _| {}),
                    install_settings_entry_menu: std::rc::Rc::new(move |_| second.set(true)),
                    local_history_open: std::rc::Rc::new(|_, _, _| {}),
                    health_check: std::rc::Rc::new(|_| {}),
                },
            );
            let hooks = product_hooks(cx).expect("覆盖后的产品钩子");
            (hooks.install_settings_entry_menu)(cx);
            assert!(second_called.get());
        });
    }

    #[gpui_kit::test]
    fn product_brand_installs_and_overrides(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert!(current_product_brand(cx).is_none());
            install_product_brand(
                cx,
                ProductBrand::new("minimal", "Minimal", "Minimal Home").with_logo(b"<svg/>"),
            );
        });
        cx.read(|cx| {
            let brand = current_product_brand(cx).expect("品牌已安装");
            assert_eq!(brand.id, "minimal");
            assert_eq!(brand.display_name, "Minimal");
            assert_eq!(brand.home_title, "Minimal Home");
            assert_eq!(brand.logo, Some(&b"<svg/>"[..]));
        });
        cx.update(|cx| {
            install_product_brand(cx, ProductBrand::new("other", "Other", "Other Home"));
        });
        cx.read(|cx| {
            let brand = current_product_brand(cx).expect("品牌已覆盖");
            assert_eq!(brand.id, "other");
            assert!(brand.logo.is_none());
        });
    }
}
