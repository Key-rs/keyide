//! 根包组合根 Host Services 实现（F-1 过渡适配）：把根 `kernel`/`workspace_runtime`/
//! `workspace_session`/`debug_log` 暴露为 `keyide_ui::host` traits，供通用 UI/后续迁移模块消费。
//!
//! 本文件是过渡期唯一允许在 Host 实现里引用根运行时的入口；F-8 迁移运行时后逐步薄化/删除。

use std::rc::Rc;

use gpui_kit::{AnyWindowHandle, App, Window};
use keyide_platform::application::{Application, Project};
use keyide_platform::commands;
use keyide_platform::ui::host::{ActiveFileInfo, HostWindowId};
use keyide_ui::host::{UiHost, WindowHost};
use keyide_ui::panels::PanelName;

struct RootUiHost;

struct RootWindowHost {
    window: AnyWindowHandle,
    handle: crate::workspace_runtime::WorkspaceHandle,
}

impl RootUiHost {
    fn root_window_host(&self, cx: &App, window: AnyWindowHandle) -> Option<Rc<dyn WindowHost>> {
        let runtime = crate::workspace_runtime::runtime_for_handle(window, cx)?;
        let handle = runtime.read(cx).handle.clone();
        Some(Rc::new(RootWindowHost { window, handle }))
    }
}

impl UiHost for RootUiHost {
    fn application(&self, cx: &App) -> Option<Application> {
        crate::kernel::application(cx).cloned()
    }

    fn project(&self, cx: &App) -> Option<Project> {
        crate::kernel::project(cx).cloned()
    }

    fn window_host(&self, cx: &App, window: AnyWindowHandle) -> Option<Rc<dyn WindowHost>> {
        self.root_window_host(cx, window)
    }

    fn log_error(&self, message: &str) {
        crate::debug_log::error(message);
    }

    fn log_warn(&self, message: &str) {
        crate::debug_log::warn(message);
    }

    fn debug_enabled(&self) -> bool {
        crate::debug_log::enabled()
    }
}

impl WindowHost for RootWindowHost {
    fn window_id(&self) -> HostWindowId {
        HostWindowId::new(self.window.window_id().as_u64())
    }

    fn application(&self) -> Application {
        self.handle.application()
    }

    fn project(&self) -> Project {
        self.handle.project()
    }

    fn active_file(&self, cx: &App) -> Option<ActiveFileInfo> {
        let runtime = crate::workspace_runtime::runtime_for_handle(self.window, cx)?;
        let editor = runtime.read(cx).session.editor.clone();
        let session = editor.read(cx);
        let tab = session.active_tab()?;
        Some(ActiveFileInfo::new(
            tab.name().to_string(),
            tab.path().to_path_buf(),
        ))
    }

    fn context_data(&self, cx: &App, key: &str) -> Option<String> {
        let runtime = crate::workspace_runtime::runtime_for_handle(self.window, cx)?;
        let editor = runtime.read(cx).session.editor.clone();
        let session = editor.read(cx);
        let tab = session.active_tab()?;
        match key {
            commands::DATA_SELECTED_PATH => Some(tab.path().to_string_lossy().into_owned()),
            commands::DATA_EDITOR_SELECTION | commands::DATA_SELECTED_TEXT => {
                let selection = tab.editor().read(cx);
                let text = selection.selected_text().to_string();
                (!text.is_empty()).then_some(text)
            }
            _ => None,
        }
    }

    fn open_file(
        &self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let runtime = crate::workspace_runtime::runtime_for_handle(self.window, cx)
            .ok_or_else(|| "窗口工作区运行时未装配".to_string())?;
        let editor = runtime.read(cx).session.editor.clone();
        let vfs = self.handle.project().vfs().clone();
        editor
            .update(cx, |session, cx| session.open_file(path, &vfs, window, cx))
            .map_err(|error| error.to_string())
    }

    fn reveal_tool_window(&self, _name: PanelName, _window: &mut Window, _cx: &mut App) {
        // F-6 接入停靠区真源后实现；当前保持 no-op，避免引入兼容镜像路径。
    }
}

/// 安装根组合根 Host Services（bootstrap 阶段调用）。
pub(crate) fn install(cx: &mut App) {
    keyide_ui::host::install_host_services(cx, Rc::new(RootUiHost));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{AppContext as _, TestAppContext, px, size};
    use keyide_ui::host::{current_product_brand, host_application, host_project, host_window};

    #[gpui_kit::test]
    fn root_host_services_resolve_application_project_window_and_brand(cx: &mut TestAppContext) {
        let base = std::env::temp_dir().join(format!("keyide-root-host-{}", std::process::id()));
        let root = base.join("project");
        let config = base.join("config");
        std::fs::create_dir_all(&root).expect("建测试工程目录");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装配根 Host");
        });
        cx.run_until_parked();
        let handle: AnyWindowHandle = cx
            .open_window(size(px(800.), px(600.)), |window, cx| {
                let view = cx.new(|cx| crate::workspace::Workspace::new(window, cx));
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(host_application(cx).is_some(), "根 Host 应解析 Application");
            assert!(host_project(cx).is_some(), "根 Host 应解析 Project");
            assert!(
                current_product_brand(cx).is_some(),
                "产品安装应镜像 ProductBrand"
            );
            let host = host_window(cx, handle).expect("窗口 Host 应解析");
            assert_eq!(host.window_id().value(), handle.window_id().as_u64());
            assert!(host.project().root().is_some());
            assert!(host.active_file(cx).is_none());
            assert!(
                host.context_data(cx, keyide_platform::commands::DATA_SELECTED_PATH)
                    .is_none()
            );
        });
        std::fs::remove_dir_all(&base).ok();
    }
}
