//! 显式窗口运行时注册表（F-8.2）：以 GPUI 窗口句柄/布局窗口 id 为键的单一真源。
//!
//! 窗口运行时实体由组合根创建并注册；所有窗口查询显式带 `AnyWindowHandle` 或
//! `HostWindowId`。`WindowHandle` 是窗口内共享上下文（Application + 当前 Project +
//! 逻辑窗口/布局窗口 id），不保存任何 UI 状态；活动窗口仅用于应用级动作无窗口句柄时的
//! 明确入口，不作为多窗口隔离的替代。

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use gpui_kit::{
    AnyWindowHandle, App, BorrowAppContext as _, Entity, Global, Window, WindowId as GpuiWindowId,
};
use keyide_platform::application::{Application, Project};
use keyide_platform::ui::host::HostWindowId;
use keyide_platform::window_sessions::WindowId;

struct WindowHandleInner {
    application: Application,
    project: RefCell<Project>,
    window_id: RefCell<Option<WindowId>>,
    host_window_id: RefCell<Option<HostWindowId>>,
}

/// 窗口运行时上下文句柄：同一窗口内的会话实体/面板共享，切换工程时原地更新 Project。
#[derive(Clone)]
pub struct WindowHandle {
    inner: Rc<WindowHandleInner>,
}

impl WindowHandle {
    pub fn new(application: Application, project: Project) -> Self {
        Self {
            inner: Rc::new(WindowHandleInner {
                application,
                project: RefCell::new(project),
                window_id: RefCell::new(None),
                host_window_id: RefCell::new(None),
            }),
        }
    }

    pub fn application(&self) -> Application {
        self.inner.application.clone()
    }

    pub fn project(&self) -> Project {
        self.inner.project.borrow().clone()
    }

    pub fn replace_project(&self, project: Project) {
        *self.inner.project.borrow_mut() = project;
    }

    pub fn window_id(&self) -> Option<WindowId> {
        *self.inner.window_id.borrow()
    }

    pub fn is_home(&self) -> bool {
        self.inner.project.borrow().root().is_none()
            && self.window_id().is_some_and(|id| {
                self.inner
                    .application
                    .window_sessions()
                    .window(id)
                    .is_some_and(|session| session.project_id.is_none())
            })
    }

    pub fn set_window_id(&self, window_id: WindowId) {
        *self.inner.window_id.borrow_mut() = Some(window_id);
    }

    pub fn host_window_id(&self) -> Option<HostWindowId> {
        *self.inner.host_window_id.borrow()
    }

    pub fn set_host_window_id(&self, host_window_id: HostWindowId) {
        *self.inner.host_window_id.borrow_mut() = Some(host_window_id);
    }

    /// 停靠布局/状态栏使用的显式窗口键；未绑定窗口句柄的无头夹具落到显式 0 号槽。
    pub fn layout_window_id(&self) -> HostWindowId {
        self.host_window_id()
            .unwrap_or_else(|| HostWindowId::new(0))
    }
}

/// GPUI 窗口在停靠布局真源中的显式窗口标识。
pub fn host_window_id(window: &Window) -> HostWindowId {
    HostWindowId::new(window.window_handle().window_id().as_u64())
}

trait ErasedRuntime: Any {
    fn as_any(&self) -> &dyn Any;
    fn handle(&self) -> &WindowHandle;
    fn entity_id_matches(&self, other: &dyn ErasedRuntime) -> bool;
    fn same_type(&self, other: &dyn ErasedRuntime) -> bool;
}

struct RuntimeCell<T: 'static> {
    entity: Entity<T>,
    handle: WindowHandle,
}

impl<T: 'static> ErasedRuntime for RuntimeCell<T> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn handle(&self) -> &WindowHandle {
        &self.handle
    }

    fn entity_id_matches(&self, other: &dyn ErasedRuntime) -> bool {
        other
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|other| other.entity.entity_id() == self.entity.entity_id())
    }

    fn same_type(&self, other: &dyn ErasedRuntime) -> bool {
        other.as_any().downcast_ref::<Self>().is_some()
    }
}

#[derive(Clone)]
struct RuntimeEntry {
    cell: Rc<dyn ErasedRuntime>,
}

impl RuntimeEntry {
    fn new<T: 'static>(entity: Entity<T>, handle: WindowHandle) -> Self {
        Self {
            cell: Rc::new(RuntimeCell { entity, handle }),
        }
    }

    fn entity<T: 'static>(&self) -> Option<Entity<T>> {
        self.cell
            .as_any()
            .downcast_ref::<RuntimeCell<T>>()
            .map(|cell| cell.entity.clone())
    }

    fn handle(&self) -> WindowHandle {
        self.cell.handle().clone()
    }

    fn matches_entity(&self, other: &RuntimeEntry) -> bool {
        self.cell.entity_id_matches(other.cell.as_ref())
    }

    fn same_type(&self, other: &RuntimeEntry) -> bool {
        self.cell.same_type(other.cell.as_ref())
    }
}

#[derive(Default)]
struct WindowRuntimeRegistry {
    by_window: HashMap<AnyWindowHandle, RuntimeEntry>,
    primary_by_type: HashMap<TypeId, RuntimeEntry>,
    active_window: Option<AnyWindowHandle>,
    pending: VecDeque<RuntimeEntry>,
    closed_hook_installed: bool,
}

impl Global for WindowRuntimeRegistry {}

fn update_registry<R>(cx: &mut App, f: impl FnOnce(&mut WindowRuntimeRegistry) -> R) -> R {
    if cx.try_global::<WindowRuntimeRegistry>().is_none() {
        cx.set_global(WindowRuntimeRegistry::default());
    }
    cx.update_global::<WindowRuntimeRegistry, _>(|registry, _| f(registry))
}

fn read_registry<R>(cx: &App, f: impl FnOnce(&WindowRuntimeRegistry) -> R) -> Option<R> {
    cx.try_global::<WindowRuntimeRegistry>().map(f)
}

fn install_closed_hook(cx: &mut App) {
    let install = update_registry(cx, |registry| {
        if registry.closed_hook_installed {
            false
        } else {
            registry.closed_hook_installed = true;
            true
        }
    });
    if install {
        cx.on_window_closed(handle_window_closed).detach();
    }
}

fn handle_window_closed(cx: &mut App, window_id: GpuiWindowId) {
    update_registry(cx, |registry| {
        let closing: Vec<AnyWindowHandle> = registry
            .by_window
            .keys()
            .filter(|handle| handle.window_id() == window_id)
            .cloned()
            .collect();
        let mut removed = Vec::new();
        for handle in closing {
            if let Some(entry) = registry.by_window.remove(&handle) {
                removed.push(entry);
            }
        }
        if removed.is_empty() {
            return;
        }
        let type_keys: Vec<TypeId> = registry.primary_by_type.keys().copied().collect();
        for type_id in type_keys {
            let Some(primary) = registry.primary_by_type.get(&type_id).cloned() else {
                continue;
            };
            if !removed.iter().any(|entry| entry.matches_entity(&primary)) {
                continue;
            }
            let replacement = registry
                .by_window
                .values()
                .find(|entry| entry.same_type(&primary))
                .cloned();
            match replacement {
                Some(entry) => {
                    registry.primary_by_type.insert(type_id, entry);
                }
                None => {
                    registry.primary_by_type.remove(&type_id);
                }
            }
        }
        if registry
            .active_window
            .is_some_and(|handle| handle.window_id() == window_id)
        {
            registry.active_window = registry.by_window.keys().next().copied();
        }
    });
}

/// 启动装配前清空窗口映射/待开队列/主运行时（保留已安装的窗口关闭钩子）。
pub fn reset_launch_runtimes(cx: &mut App) {
    update_registry(cx, |registry| {
        registry.by_window.clear();
        registry.primary_by_type.clear();
        registry.active_window = None;
        registry.pending.clear();
    });
}

/// 登记窗口 -> 运行时映射，并设为当前活动窗口与该类型主运行时。
pub fn register_window<T: 'static>(
    cx: &mut App,
    window: AnyWindowHandle,
    runtime: &Entity<T>,
    handle: WindowHandle,
) {
    handle.set_host_window_id(HostWindowId::new(window.window_id().as_u64()));
    let entry = RuntimeEntry::new(runtime.clone(), handle);
    update_registry(cx, |registry| {
        registry.by_window.insert(window, entry.clone());
        registry.primary_by_type.insert(TypeId::of::<T>(), entry);
        registry.active_window = Some(window);
    });
    install_closed_hook(cx);
}

/// 窗口获得焦点时登记映射并切换活动/主运行时；返回主运行时是否变化。
pub fn activate_window<T: 'static>(
    cx: &mut App,
    window: AnyWindowHandle,
    runtime: &Entity<T>,
    handle: WindowHandle,
) -> bool {
    let entry = RuntimeEntry::new(runtime.clone(), handle);
    let changed = update_registry(cx, |registry| {
        registry.by_window.insert(window, entry.clone());
        registry.active_window = Some(window);
        let changed = registry
            .primary_by_type
            .get(&TypeId::of::<T>())
            .is_none_or(|primary| !primary.matches_entity(&entry));
        registry.primary_by_type.insert(TypeId::of::<T>(), entry);
        changed
    });
    install_closed_hook(cx);
    changed
}

/// 设置某一运行时类型的主运行时（启动装配/无窗口阶段入口）。
pub fn set_primary_runtime<T: 'static>(cx: &mut App, runtime: &Entity<T>, handle: WindowHandle) {
    let entry = RuntimeEntry::new(runtime.clone(), handle);
    update_registry(cx, |registry| {
        registry.primary_by_type.insert(TypeId::of::<T>(), entry);
    });
}

/// 队列一个运行时供下一个新建窗口消费。
pub fn queue_pending_runtime<T: 'static>(cx: &mut App, runtime: Entity<T>, handle: WindowHandle) {
    let entry = RuntimeEntry::new(runtime, handle);
    update_registry(cx, |registry| {
        registry.pending.push_back(entry);
    });
}

pub fn pending_window_count(cx: &App) -> usize {
    read_registry(cx, |registry| registry.pending.len()).unwrap_or(0)
}

/// 取出下一个待开窗口运行时（按类型匹配）。
pub fn take_pending_runtime<T: 'static>(cx: &mut App) -> Option<(Entity<T>, WindowHandle)> {
    update_registry(cx, |registry| {
        let index = registry
            .pending
            .iter()
            .position(|entry| entry.entity::<T>().is_some())?;
        let entry = registry.pending.remove(index)?;
        let entity = entry.entity::<T>()?;
        Some((entity, entry.handle()))
    })
}

/// 显式窗口句柄对应的运行时；未登记返回 `None`（不隐式回退到其它窗口）。
pub fn runtime_for_handle<T: 'static>(cx: &App, window: AnyWindowHandle) -> Option<Entity<T>> {
    read_registry(cx, |registry| {
        registry
            .by_window
            .get(&window)
            .and_then(|entry| entry.entity::<T>())
    })
    .flatten()
}

/// 当前 GPUI 窗口对应的运行时（严格按句柄查表）。
pub fn runtime_for_window<T: 'static>(cx: &App, window: &Window) -> Option<Entity<T>> {
    runtime_for_handle(cx, window.window_handle())
}

/// 按停靠布局/状态栏使用的显式窗口 id 查找运行时。
pub fn runtime_for_host_window_id<T: 'static>(cx: &App, window: HostWindowId) -> Option<Entity<T>> {
    read_registry(cx, |registry| {
        registry
            .by_window
            .values()
            .find(|entry| {
                entry.handle().host_window_id().map(HostWindowId::value) == Some(window.value())
            })
            .and_then(|entry| entry.entity::<T>())
    })
    .flatten()
}

/// 某运行时实体当前绑定的原生窗口句柄。
pub fn window_for_runtime<T: 'static>(cx: &App, runtime: &Entity<T>) -> Option<AnyWindowHandle> {
    read_registry(cx, |registry| {
        registry.by_window.iter().find_map(|(window, entry)| {
            entry
                .entity::<T>()
                .is_some_and(|candidate| candidate.entity_id() == runtime.entity_id())
                .then_some(*window)
        })
    })
    .flatten()
}

/// 显式窗口句柄对应的共享上下文句柄。
pub fn handle_for_window(cx: &App, window: &Window) -> Option<WindowHandle> {
    handle_for_handle(cx, window.window_handle())
}

pub fn handle_for_handle(cx: &App, window: AnyWindowHandle) -> Option<WindowHandle> {
    read_registry(cx, |registry| {
        registry.by_window.get(&window).map(RuntimeEntry::handle)
    })
    .flatten()
}

pub fn handle_for_host_window_id(cx: &App, window: HostWindowId) -> Option<WindowHandle> {
    read_registry(cx, |registry| {
        registry
            .by_window
            .values()
            .find(|entry| {
                entry.handle().host_window_id().map(HostWindowId::value) == Some(window.value())
            })
            .map(RuntimeEntry::handle)
    })
    .flatten()
}

/// 应用级活动运行时：优先活动窗口，其次该类型主运行时，最后仅在唯一候选时返回它。
pub fn active_runtime<T: 'static>(cx: &App) -> Option<Entity<T>> {
    read_registry(cx, |registry| {
        if let Some(active) = registry
            .active_window
            .and_then(|window| registry.by_window.get(&window))
            && let Some(runtime) = active.entity::<T>()
        {
            return Some(runtime);
        }
        if let Some(primary) = registry.primary_by_type.get(&TypeId::of::<T>())
            && let Some(runtime) = primary.entity::<T>()
        {
            return Some(runtime);
        }
        let mut candidates = registry
            .by_window
            .values()
            .filter_map(|entry| entry.entity::<T>());
        let first = candidates.next()?;
        candidates.next().is_none().then_some(first)
    })
    .flatten()
}

/// 活动窗口的共享上下文句柄（无活动窗口时取该类型主运行时句柄）。
pub fn active_handle<T: 'static>(cx: &App) -> Option<WindowHandle> {
    let runtime = active_runtime::<T>(cx)?;
    read_registry(cx, |registry| {
        registry
            .by_window
            .values()
            .chain(registry.primary_by_type.values())
            .find(|entry| {
                entry
                    .entity::<T>()
                    .is_some_and(|candidate| candidate.entity_id() == runtime.entity_id())
            })
            .map(RuntimeEntry::handle)
    })
    .flatten()
}

/// 在指定窗口的活动上下文内执行 `f`，结束后恢复原活动窗口。
/// 用于面板工厂等按窗口解析会话实体的构造入口；不创建任何全局镜像。
pub fn with_active_window<R>(
    cx: &mut App,
    window: AnyWindowHandle,
    f: impl FnOnce(&mut App) -> R,
) -> R {
    let previous = read_registry(cx, |registry| {
        if registry.by_window.contains_key(&window) {
            Some(registry.active_window)
        } else {
            None
        }
    })
    .flatten();
    if let Some(previous) = previous {
        update_registry(cx, |registry| {
            registry.active_window = Some(window);
        });
        let result = f(cx);
        update_registry(cx, |registry| {
            registry.active_window = previous;
        });
        result
    } else {
        f(cx)
    }
}

/// 显式运行时的共享上下文句柄。
pub fn handle_for_runtime<T: 'static>(cx: &App, runtime: &Entity<T>) -> Option<WindowHandle> {
    read_registry(cx, |registry| {
        registry
            .by_window
            .values()
            .chain(registry.primary_by_type.values())
            .find(|entry| {
                entry
                    .entity::<T>()
                    .is_some_and(|candidate| candidate.entity_id() == runtime.entity_id())
            })
            .map(RuntimeEntry::handle)
    })
    .flatten()
}

/// 某类型主运行时；仅无主运行时记录时按活动运行时解析。
pub fn primary_runtime<T: 'static>(cx: &App) -> Option<Entity<T>> {
    read_registry(cx, |registry| {
        registry
            .primary_by_type
            .get(&TypeId::of::<T>())
            .and_then(|entry| entry.entity::<T>())
    })
    .flatten()
    .or_else(|| active_runtime::<T>(cx))
}

/// 某运行时实体是否已登记到任一窗口。
pub fn is_runtime_bound<T: 'static>(cx: &App, runtime: &Entity<T>) -> bool {
    read_registry(cx, |registry| {
        registry.by_window.values().any(|entry| {
            entry
                .entity::<T>()
                .is_some_and(|candidate| candidate.entity_id() == runtime.entity_id())
        })
    })
    .unwrap_or(false)
}

pub fn is_primary<T: 'static>(cx: &App, runtime: &Entity<T>) -> bool {
    read_registry(cx, |registry| {
        registry
            .primary_by_type
            .get(&TypeId::of::<T>())
            .and_then(|entry| entry.entity::<T>())
            .is_some_and(|primary| primary.entity_id() == runtime.entity_id())
    })
    .unwrap_or(false)
}

/// 当前所有该类型窗口运行时（窗口映射 + 主运行时 + 待开窗口队列，按实体去重）。
pub fn runtimes<T: 'static>(cx: &App) -> Vec<Entity<T>> {
    let Some(candidates) = read_registry(cx, |registry| {
        let mut runtimes = Vec::new();
        runtimes.extend(
            registry
                .by_window
                .values()
                .filter_map(RuntimeEntry::entity::<T>),
        );
        if let Some(primary) = registry.primary_by_type.get(&TypeId::of::<T>())
            && let Some(runtime) = primary.entity::<T>()
        {
            runtimes.push(runtime);
        }
        runtimes.extend(
            registry
                .pending
                .iter()
                .filter_map(RuntimeEntry::entity::<T>),
        );
        runtimes
    }) else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    for runtime in candidates {
        let id = runtime.entity_id();
        if !seen
            .iter()
            .any(|existing: &Entity<T>| existing.entity_id() == id)
        {
            seen.push(runtime);
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Render, Styled as _, TestAppContext, Window, div,
        px, size,
    };

    struct TestRuntime {
        handle: WindowHandle,
    }

    struct EmptyView;

    impl Render for EmptyView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    fn make_runtime(cx: &mut App, name: &str) -> (Entity<TestRuntime>, WindowHandle) {
        let application = Application::new(std::env::temp_dir().join(format!(
            "keyide-window-runtime-{}-{name}",
            std::process::id()
        )));
        let project = application.open_project(name);
        let handle = WindowHandle::new(application, project);
        let runtime = cx.new(|_| TestRuntime {
            handle: handle.clone(),
        });
        (runtime, handle)
    }

    #[gpui_kit::test]
    fn explicit_window_lookup_isolates_windows_and_tracks_close(cx: &mut TestAppContext) {
        let window1: AnyWindowHandle = cx
            .open_window(size(px(200.), px(200.)), |window, cx| {
                let view = cx.new(|_| EmptyView);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        let window2: AnyWindowHandle = cx
            .open_window(size(px(200.), px(200.)), |window, cx| {
                let view = cx.new(|_| EmptyView);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        let (runtime1, runtime2) = cx.update(|cx| {
            reset_launch_runtimes(cx);
            let (runtime1, handle1) = make_runtime(cx, "one");
            let (runtime2, handle2) = make_runtime(cx, "two");
            register_window(cx, window1, &runtime1, handle1.clone());
            register_window(cx, window2, &runtime2, handle2.clone());
            assert_eq!(
                runtime_for_handle::<TestRuntime>(cx, window1).map(|r| r.entity_id()),
                Some(runtime1.entity_id())
            );
            assert_eq!(
                runtime_for_handle::<TestRuntime>(cx, window2).map(|r| r.entity_id()),
                Some(runtime2.entity_id())
            );
            assert_eq!(
                runtime_for_host_window_id::<TestRuntime>(
                    cx,
                    HostWindowId::new(window1.window_id().as_u64())
                )
                .map(|r| r.entity_id()),
                Some(runtime1.entity_id())
            );
            assert_eq!(
                runtime_for_handle::<TestRuntime>(cx, window2).map(|r| r
                    .read(cx)
                    .handle
                    .project()
                    .name()
                    .to_string()),
                Some("two".to_string())
            );
            assert_eq!(runtimes::<TestRuntime>(cx).len(), 2);
            assert!(is_primary(cx, &runtime2), "后登记窗口成为主运行时");
            let changed = {
                let handle1 = runtime1.read(cx).handle.clone();
                activate_window(cx, window1, &runtime1, handle1)
            };
            assert!(changed);
            assert!(is_primary(cx, &runtime1));
            assert_eq!(
                active_runtime::<TestRuntime>(cx).map(|r| r.entity_id()),
                Some(runtime1.entity_id())
            );
            (runtime1, runtime2)
        });
        cx.update_window(window1, |_, window, cx| {
            assert_eq!(
                handle_for_window(cx, window).map(|h| h.project().name().to_string()),
                Some("one".to_string())
            );
        })
        .expect("窗口 1 更新");
        cx.update(|cx| {
            assert_ne!(runtime1.entity_id(), runtime2.entity_id());
            assert_eq!(pending_window_count(cx), 0);
        });
    }

    #[gpui_kit::test]
    fn pending_queue_round_trips_and_reset_clears_registry(cx: &mut TestAppContext) {
        cx.update(|cx| {
            reset_launch_runtimes(cx);
            let (runtime, handle) = make_runtime(cx, "pending");
            set_primary_runtime(cx, &runtime, handle.clone());
            queue_pending_runtime(cx, runtime.clone(), handle.clone());
            assert_eq!(pending_window_count(cx), 1);
            assert_eq!(
                primary_runtime::<TestRuntime>(cx).map(|r| r.entity_id()),
                Some(runtime.entity_id())
            );
            let (taken, taken_handle) = take_pending_runtime::<TestRuntime>(cx).expect("待开窗口");
            assert_eq!(taken.entity_id(), runtime.entity_id());
            assert_eq!(taken_handle.project().name(), "pending");
            assert_eq!(pending_window_count(cx), 0);
            reset_launch_runtimes(cx);
            assert!(primary_runtime::<TestRuntime>(cx).is_none());
            assert!(runtimes::<TestRuntime>(cx).is_empty());
        });
    }
}
