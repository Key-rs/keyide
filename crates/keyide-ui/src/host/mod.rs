//! Host Services（F-1）：通用 UI 面向的宿主服务 trait/Global 注册与产品品牌快照。
//!
//! 实现由根组合根（过渡期 `src/host.rs`）或产品包注入；`keyide-ui` 不引用根包/产品具体类型。
//! 多窗口正确性：窗口相关能力一律显式传 `AnyWindowHandle`，由 `UiHost::window_host` 解析对应
//! 窗口上下文，禁止新增“当前窗口兼容镜像”路径。

use std::path::Path;
use std::rc::Rc;

use gpui_kit::{AnyWindowHandle, App, Global, Window};
use keyide_platform::application::{Application, Project};
use keyide_platform::ui::host::{ActiveFileInfo, HostWindowId};

use crate::panels::PanelName;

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

pub fn host_application(cx: &App) -> Option<Application> {
    host_services(cx)?.application(cx)
}

pub fn host_project(cx: &App) -> Option<Project> {
    host_services(cx)?.project(cx)
}

pub fn host_window(cx: &App, window: AnyWindowHandle) -> Option<Rc<dyn WindowHost>> {
    host_services(cx)?.window_host(cx, window)
}

/// 当前窗口的宿主标识；无宿主/未解析窗口时返回 `None`。
pub fn current_window_id(cx: &App, window: AnyWindowHandle) -> Option<HostWindowId> {
    host_window(cx, window).map(|host| host.window_id())
}

/// 产品品牌快照（品牌/logo/Home 标题由产品包提供，通用 UI 只读快照）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProductBrand {
    pub id: String,
    pub display_name: String,
    pub home_title: String,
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
