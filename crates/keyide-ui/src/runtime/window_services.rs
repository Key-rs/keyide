//! 窗口级服务注册表（Phase 2）：复用平台 `ServiceContainer` 作为类型索引唯一真源，
//! 取代 `WorkspaceSession` 的 13 个硬编码会话实体字段。
//!
//! 每个窗口服务注册时同时登记面板服务安装动作与（可选）工程切换绑定，
//! `WorkspaceRuntime::bind_project` / `install_services` 因此不再逐个字段手写更新。

use std::any::TypeId;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{App, Context, Entity};
use keyide_platform::application::Project;
use keyide_platform::disposer::Disposer;
use keyide_platform::services::ServiceContainer;

/// 随窗口工程切换自动重绑定的窗口服务状态。
///
/// 新增窗口运行时只需实现该 trait 并通过
/// [`WindowServices::register_window_service`] 注册，即可自动获得工程切换分发与
/// 面板服务安装，无需修改 `WorkspaceSession` 或 `WorkspaceRuntime::bind_project`。
pub trait WindowService: Sized + 'static {
    fn open_project(&mut self, root: Option<PathBuf>, project: &Project, cx: &mut Context<Self>);
}

type ProjectBinder = Rc<dyn Fn(Option<&Path>, &Project, &mut App)>;
type PanelInstaller = Rc<dyn Fn(&mut App)>;

/// 单窗口服务容器与派生接线表。
#[derive(Clone)]
pub struct WindowServices {
    container: Rc<ServiceContainer>,
    project_binders: Rc<RefCell<Vec<(TypeId, ProjectBinder)>>>,
    panel_installers: Rc<RefCell<Vec<(TypeId, PanelInstaller)>>>,
}

impl Default for WindowServices {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowServices {
    pub fn new() -> Self {
        Self {
            container: Rc::new(ServiceContainer::new(Disposer::new())),
            project_binders: Rc::new(RefCell::new(Vec::new())),
            panel_installers: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// 移除某类型服务对应的派生接线，避免容器覆盖后旧实体仍收到工程切换/面板安装。
    fn clear_bindings_for(&self, key: TypeId) {
        self.project_binders
            .borrow_mut()
            .retain(|(registered, _)| *registered != key);
        self.panel_installers
            .borrow_mut()
            .retain(|(registered, _)| *registered != key);
    }

    /// 注册仅需容器解析的窗口服务；同类型后注册者覆盖先注册者（沿用 ServiceContainer 语义），
    /// 并清除被覆盖服务原有的窗口绑定/面板安装接线。
    pub fn register<T: 'static>(&self, service: T) -> Rc<T> {
        self.clear_bindings_for(TypeId::of::<T>());
        self.container.register(service)
    }

    pub fn get<T: Clone + 'static>(&self) -> Option<T> {
        self.container
            .get::<T>()
            .map(|service| service.as_ref().clone())
    }

    pub fn require<T: Clone + 'static>(&self) -> T {
        self.get::<T>()
            .unwrap_or_else(|| panic!("{} 未在窗口服务容器中注册", std::any::type_name::<T>()))
    }

    /// 注册窗口面板实体：存入容器并登记 `panels::register_panel_service` 安装动作。
    pub fn register_panel_service<T: 'static>(&self, entity: Entity<T>) {
        let key = TypeId::of::<Entity<T>>();
        self.register(entity.clone());
        let entity = entity.clone();
        self.panel_installers.borrow_mut().push((
            key,
            Rc::new(move |cx| {
                crate::panels::register_panel_service(cx, entity.clone());
            }),
        ));
    }

    /// 注册可随工程切换重绑的窗口服务，并自动加入面板服务安装表。
    pub fn register_window_service<T: WindowService>(&self, entity: Entity<T>) {
        let key = TypeId::of::<Entity<T>>();
        self.register_panel_service(entity.clone());
        self.project_binders.borrow_mut().push((
            key,
            Rc::new(move |root, project, cx| {
                entity.update(cx, |state, cx| {
                    WindowService::open_project(state, root.map(Path::to_path_buf), project, cx);
                });
            }),
        ));
    }

    /// 按注册顺序把已绑定工程的新工程分发给所有窗口服务。
    pub fn bind_project(&self, root: Option<&Path>, project: &Project, cx: &mut App) {
        let binders: Vec<ProjectBinder> = self
            .project_binders
            .borrow()
            .iter()
            .map(|(_, binder)| binder.clone())
            .collect();
        for binder in binders {
            binder(root, project, cx);
        }
    }

    /// 安装当前窗口的全部面板运行时服务。
    pub fn install_panel_services(&self, cx: &mut App) {
        let installers: Vec<PanelInstaller> = self
            .panel_installers
            .borrow()
            .iter()
            .map(|(_, install)| install.clone())
            .collect();
        for install in installers {
            install(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{AppContext as _, TestAppContext};

    #[derive(Default)]
    struct Probe {
        roots: Vec<Option<PathBuf>>,
    }

    impl WindowService for Probe {
        fn open_project(
            &mut self,
            root: Option<PathBuf>,
            _project: &Project,
            _cx: &mut Context<Self>,
        ) {
            self.roots.push(root);
        }
    }

    #[gpui_kit::test]
    fn registered_window_services_bind_projects_and_install_panels(cx: &mut TestAppContext) {
        let base =
            std::env::temp_dir().join(format!("keyide-window-services-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let application = keyide_platform::application::Application::new(&base);
        let project_a = application.open_project("probe-a");
        let project_b = application.open_project("probe-b");
        let services = WindowServices::new();
        let probe = cx.update(|cx| cx.new(|_| Probe::default()));
        services.register_window_service(probe.clone());

        let root_b = PathBuf::from("/tmp/probe-b");
        cx.update(|cx| {
            services.bind_project(None, &project_a, cx);
            services.bind_project(Some(&root_b), &project_b, cx);
        });
        assert_eq!(
            cx.read(|cx| probe.read(cx).roots.clone()),
            vec![None, Some(root_b)]
        );
        assert_eq!(
            services
                .get::<Entity<Probe>>()
                .map(|entity| entity.entity_id()),
            Some(probe.entity_id()),
            "窗口服务应能从 ServiceContainer 唯一解析"
        );

        cx.update(|cx| services.install_panel_services(cx));
        assert_eq!(
            cx.read(crate::panels::panel_service::<Entity<Probe>>)
                .map(|entity| entity.entity_id()),
            Some(probe.entity_id()),
            "注册窗口服务时应自动登记面板服务安装"
        );

        let replacement = cx.update(|cx| cx.new(|_| Probe::default()));
        services.register_window_service(replacement.clone());
        assert!(
            services
                .get::<Entity<Probe>>()
                .is_some_and(|entity| entity.entity_id() == replacement.entity_id())
        );
        let root_c = PathBuf::from("/tmp/probe-c");
        cx.update(|cx| services.bind_project(Some(&root_c), &project_a, cx));
        assert_eq!(
            cx.read(|cx| probe.read(cx).roots.len()),
            2,
            "被覆盖的旧窗口服务不得继续收到工程切换"
        );
        assert_eq!(
            cx.read(|cx| replacement.read(cx).roots.clone()),
            vec![Some(root_c.clone())]
        );
        cx.update(|cx| services.install_panel_services(cx));
        assert_eq!(
            cx.read(crate::panels::panel_service::<Entity<Probe>>)
                .map(|entity| entity.entity_id()),
            Some(replacement.entity_id()),
            "重注册后面板安装应指向新实体"
        );

        let plain = cx.update(|cx| cx.new(|_| Probe::default()));
        services.register(plain);
        cx.update(|cx| services.bind_project(None, &project_b, cx));
        assert_eq!(
            cx.read(|cx| replacement.read(cx).roots.len()),
            1,
            "普通容器覆盖后应清除旧窗口绑定"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
