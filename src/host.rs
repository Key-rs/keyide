//! 根包组合根 Host Services 实现（F-1 过渡适配）：把根 `kernel`/`workspace_runtime`/
//! `workspace_session`/`debug_log` 暴露为 `keyide_ui::host` traits，供通用 UI/后续迁移模块消费。
//!
//! 本文件是过渡期唯一允许在 Host 实现里引用根运行时的入口；F-8 迁移运行时后逐步薄化/删除。

use std::rc::Rc;

use gpui_kit::{AnyWindowHandle, App, Subscription, Window};
use keyide_platform::application::{Application, Project};
use keyide_platform::commands;
use keyide_platform::language::TextRange;
use keyide_platform::search::{SearchResponse, SearchScope};
use keyide_platform::tasks::CancelToken;
use keyide_platform::ui::data::{
    APPLICATION, DataSink, PROJECT, READINESS, ReadinessInfo, SELECTED_PATH, SELECTION,
};
use keyide_platform::ui::host::{ActiveFileInfo, HostWindowId};
use keyide_platform::ui::settings::{LanguageServerHealthInfo, LanguageServerTemplateInfo};
use keyide_ui::chrome::status_bar::{StatusBarHost, StatusBarLeftContent, StatusBarTaskInfo};
use keyide_ui::context::UiContext;
use keyide_ui::host::{ActionHost, SettingsHost, UiHost, WindowHost};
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
    keyide_ui::host::install_action_host(cx, Rc::new(RootActionHost));
    keyide_ui::host::install_settings_host(cx, Rc::new(RootSettingsHost));
    keyide_ui::chrome::status_bar::install_status_bar_host(cx, Rc::new(RootStatusBarHost));
}

struct RootStatusBarHost;

impl RootStatusBarHost {
    fn runtime(
        cx: &App,
        window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<gpui_kit::Entity<crate::workspace_runtime::WorkspaceRuntime>> {
        crate::workspace_runtime::runtime_for_host_window_id(cx, window)
    }
}

impl StatusBarHost for RootStatusBarHost {
    fn application(
        &self,
        cx: &App,
        window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<Application> {
        Self::runtime(cx, window).map(|runtime| runtime.read(cx).application())
    }

    fn project(
        &self,
        cx: &App,
        window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<Project> {
        Self::runtime(cx, window).map(|runtime| runtime.read(cx).project())
    }

    fn left_content(
        &self,
        cx: &App,
        window: keyide_platform::ui::host::HostWindowId,
    ) -> StatusBarLeftContent {
        let Some(runtime) = Self::runtime(cx, window) else {
            return StatusBarLeftContent::default();
        };
        let runtime = runtime.read(cx);
        let project = runtime.project();
        let content = keyide_ui::design::current_status_bar_content(cx);
        let project_name = Some(project.name().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| content.default_project_name.to_string());
        let session = &runtime.session;
        if let Some(tab) = session.editor.read(cx).active_tab() {
            let path = tab.path().to_path_buf();
            let relative = project.root().and_then(|root| path.strip_prefix(root).ok());
            let segments: Vec<String> = match relative {
                Some(relative) => std::iter::once(project_name)
                    .chain(relative.components().filter_map(|component| {
                        component
                            .as_os_str()
                            .to_str()
                            .map(std::string::ToString::to_string)
                    }))
                    .collect(),
                None => vec![tab.name().to_string()],
            };
            return StatusBarLeftContent {
                breadcrumb: Some(segments),
                label: None,
                icon: None,
            };
        }
        let branch = session
            .vcs
            .read(cx)
            .branch()
            .map(str::to_string)
            .filter(|branch| !branch.is_empty());
        StatusBarLeftContent {
            breadcrumb: None,
            label: Some(branch.unwrap_or(project_name)),
            icon: Some("vcs"),
        }
    }

    fn active_tasks(
        &self,
        cx: &App,
        window: keyide_platform::ui::host::HostWindowId,
    ) -> Vec<StatusBarTaskInfo> {
        let Some(runtime) = Self::runtime(cx, window) else {
            return Vec::new();
        };
        let active = runtime.read(cx).session.task_status.read(cx).active_tasks();
        let Some(first) = active.first() else {
            return Vec::new();
        };
        let progress = &first.progress;
        let mut label = format!("任务：{}", first.label);
        if let Some(stage) = &progress.stage
            && !stage.trim().is_empty()
            && stage != &first.label
        {
            label.push_str(&format!(" · {stage}"));
        }
        if let Some(total) = progress.total {
            label.push_str(&format!(" {}/{}", progress.done, total));
        } else if progress.done > 0 {
            label.push_str(&format!(" {}", progress.done));
        }
        vec![StatusBarTaskInfo {
            id: first.id,
            label,
            cancellable: progress.cancellable,
        }]
    }

    fn cancel_task(
        &self,
        cx: &mut App,
        window: keyide_platform::ui::host::HostWindowId,
        task_id: keyide_platform::tasks::TaskId,
    ) {
        if let Some(runtime) = Self::runtime(cx, window) {
            runtime
                .read(cx)
                .session
                .task_status
                .read(cx)
                .service()
                .cancel(task_id);
        }
    }
}

struct RootSettingsHost;

impl RootSettingsHost {
    fn language_runtime(
        cx: &App,
        window: Option<AnyWindowHandle>,
    ) -> Option<gpui_kit::Entity<crate::language::runtime::LanguageRuntime>> {
        RootActionHost::runtime(cx, window)
            .map(|runtime| runtime.read(cx).session.language.clone())
            .or_else(|| crate::workspace_session::language(cx))
    }

    fn session(
        cx: &App,
        window: Option<AnyWindowHandle>,
    ) -> Option<crate::workspace_session::WorkspaceSession> {
        RootActionHost::runtime(cx, window).map(|runtime| runtime.read(cx).session.clone())
    }
}

impl SettingsHost for RootSettingsHost {
    fn log_warn(&self, message: &str) {
        crate::debug_log::warn(message);
    }

    fn language_server_templates(&self, cx: &App) -> Vec<LanguageServerTemplateInfo> {
        let registry = crate::language::registry(cx);
        let mut templates = Vec::new();
        for descriptor in registry.descriptors() {
            let configs = descriptor.server_configs();
            let multiple = configs.len() > 1;
            for (id, default_config) in configs {
                let title = if multiple && id != descriptor.id {
                    format!("{} · {}", descriptor.name, id)
                } else {
                    descriptor.name.clone()
                };
                templates.push(LanguageServerTemplateInfo {
                    id,
                    language_id: descriptor.id.clone(),
                    title,
                    default_config,
                });
            }
        }
        templates
    }

    fn language_server_health(
        &self,
        cx: &App,
        window: Option<AnyWindowHandle>,
        server_id: &str,
    ) -> Option<LanguageServerHealthInfo> {
        let runtime = Self::language_runtime(cx, window)?;
        runtime
            .read(cx)
            .server_health(server_id)
            .map(|health| LanguageServerHealthInfo {
                state_label: health.state_label(),
                command: health.command.clone(),
                failures: usize::try_from(health.failures).unwrap_or(usize::MAX),
                retries: usize::try_from(health.retries).unwrap_or(usize::MAX),
                logs: health.logs.clone(),
            })
    }

    fn restart_language_server(
        &self,
        cx: &mut App,
        window: Option<AnyWindowHandle>,
        server_id: &str,
    ) {
        if let Some(runtime) = Self::language_runtime(cx, window) {
            runtime.update(cx, |runtime, cx| {
                let _ = runtime.restart_server(server_id, cx);
            });
        }
    }

    fn reload_run(&self, cx: &mut App, window: Option<AnyWindowHandle>, project: &Project) {
        let run_entity = Self::session(cx, window)
            .map(|session| session.run)
            .or_else(|| crate::workspace_session::run(cx));
        if let Some(run) = run_entity {
            run.update(cx, |run, cx| {
                if let Err(message) = run.reload_settings(project, cx) {
                    crate::debug_log::warn(format!("重新加载运行配置失败: {message}"));
                }
            });
        }
    }

    fn reload_debug(&self, cx: &mut App, window: Option<AnyWindowHandle>) {
        let debug_entity = Self::session(cx, window)
            .map(|session| session.debug)
            .or_else(|| crate::workspace_session::debug(cx));
        if let Some(debug) = debug_entity {
            debug.update(cx, |debug, cx| debug.reload_settings(cx));
        }
    }

    fn reload_tests(&self, cx: &mut App, window: Option<AnyWindowHandle>, _project: &Project) {
        let tests_entity = Self::session(cx, window)
            .map(|session| session.tests)
            .or_else(|| crate::workspace_session::tests(cx));
        if let Some(tests) = tests_entity {
            tests.update(cx, |tests, cx| tests.reload_project(cx));
        }
    }

    fn reload_language(&self, cx: &mut App, window: Option<AnyWindowHandle>, project: &Project) {
        if let Some(runtime) = Self::language_runtime(cx, window) {
            runtime.update(cx, |runtime, cx| runtime.reload_settings(project, cx));
        }
    }

    fn plugin_is_managed(&self, cx: &App, plugin_id: &str) -> bool {
        crate::extension_host_runtime::ExtensionHostRuntime::is_managed_in(cx, plugin_id)
    }

    fn set_plugin_enabled(&self, cx: &mut App, plugin_id: &str, disabled: bool) {
        crate::extension_host_runtime::set_enabled(cx, plugin_id, disabled);
    }

    fn restart_plugin_host(&self, cx: &mut App, plugin_id: &str) {
        crate::extension_host_runtime::restart_host(cx, plugin_id);
    }

    fn stop_plugin_host(&self, cx: &mut App, plugin_id: &str) {
        crate::extension_host_runtime::stop_host(cx, plugin_id);
    }

    fn subscribe_language(
        &self,
        cx: &mut App,
        window: Option<AnyWindowHandle>,
        on_change: Rc<dyn Fn(&mut App)>,
    ) -> Option<Subscription> {
        let runtime = Self::language_runtime(cx, window)?;
        Some(cx.observe(&runtime, move |_, cx| on_change(cx)))
    }

    fn subscribe_extension_host(
        &self,
        cx: &mut App,
        on_change: Rc<dyn Fn(&mut App)>,
    ) -> Option<Subscription> {
        Some(
            cx.observe_global::<crate::extension_host_runtime::ExtensionHostRuntime>(move |cx| {
                on_change(cx);
            }),
        )
    }
}

struct RootActionHost;

impl RootActionHost {
    fn runtime(
        cx: &App,
        window: Option<AnyWindowHandle>,
    ) -> Option<gpui_kit::Entity<crate::workspace_runtime::WorkspaceRuntime>> {
        match window {
            Some(window) => crate::workspace_runtime::runtime_for_handle(window, cx),
            None => crate::workspace_runtime::current_runtime(cx),
        }
    }
}

impl ActionHost for RootActionHost {
    fn application(&self, cx: &App, window: Option<AnyWindowHandle>) -> Option<Application> {
        Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).application())
            .or_else(|| crate::kernel::application(cx).cloned())
    }

    fn project(&self, cx: &App, window: Option<AnyWindowHandle>) -> Option<Project> {
        Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).project())
            .or_else(|| crate::kernel::project(cx).cloned())
    }

    fn context_data(&self, cx: &App, window: Option<AnyWindowHandle>, key: &str) -> Option<String> {
        let editor = Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).session.editor.clone())
            .or_else(|| crate::workspace_session::editor(cx));
        match key {
            commands::DATA_SELECTED_PATH => editor.and_then(|editor| {
                editor
                    .read(cx)
                    .active_tab()
                    .map(|tab| tab.path().to_string_lossy().into_owned())
            }),
            commands::DATA_EDITOR_SELECTION | commands::DATA_SELECTED_TEXT => {
                editor.and_then(|editor| {
                    let session = editor.read(cx);
                    let tab = session.active_tab()?;
                    let selection = tab.editor().read(cx);
                    let text = selection.selected_text().to_string();
                    (!text.is_empty()).then_some(text)
                })
            }
            _ => None,
        }
    }

    fn ui_context(&self, cx: &App, window: Option<AnyWindowHandle>) -> UiContext {
        let mut sink = DataSink::new();
        if let Some(application) = self.application(cx, window) {
            sink.put(APPLICATION, application);
        }
        if let Some(project) = self.project(cx, window) {
            sink.put(PROJECT, project.clone());
            sink.put(
                READINESS,
                ReadinessInfo::from_state(project.readiness().state()),
            );
        }
        let editor = Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).session.editor.clone())
            .or_else(|| crate::workspace_session::editor(cx));
        if let Some(editor) = editor {
            let session = editor.read(cx);
            if let Some(tab) = session.active_tab() {
                sink.put(SELECTED_PATH, tab.path().to_path_buf());
                let selection = tab.editor().read(cx).selected_text().to_string();
                if !selection.is_empty() {
                    sink.put(SELECTION, selection);
                }
            }
        }
        UiContext::from_snapshot(sink.into_snapshot(), 0)
    }

    fn log_error(&self, message: &str) {
        crate::debug_log::error(message);
    }

    fn open_settings(
        &self,
        window: &mut Window,
        cx: &mut App,
        page: Option<&str>,
        query: Option<&str>,
    ) {
        crate::settings::open_at(window, cx, page, query);
    }

    fn open_file_at(
        &self,
        window: &mut Window,
        cx: &mut App,
        path: &std::path::Path,
        range: Option<TextRange>,
    ) -> Result<(), String> {
        let handle = window.window_handle();
        let runtime = crate::workspace_runtime::runtime_for_handle(handle, cx)
            .ok_or_else(|| "窗口工作区运行时未装配".to_string())?;
        let project = runtime.read(cx).project();
        let editor = runtime.read(cx).session.editor.clone();
        let vfs = project.vfs().clone();
        editor
            .update(cx, |session, cx| {
                session.jump_to_location(path, range, &vfs, window, cx)
            })
            .map_err(|error| error.to_string())
    }

    fn search_everywhere(
        &self,
        cx: &App,
        application: Application,
        project: Project,
        query: &str,
        limit: usize,
        cancel: &CancelToken,
    ) -> Option<SearchResponse> {
        let host = crate::search_everywhere::ProductSearchHost::for_project(
            cx,
            application,
            Some(project.clone()),
        );
        Some(
            project
                .search()
                .search_everywhere(query, &SearchScope::Project, limit, cancel, &host),
        )
    }

    fn notify_warning(&self, window: &mut Window, cx: &mut App, message: &str) {
        let _ = crate::notifications::warning(
            window,
            cx,
            keyide_platform::notifications::WORKSPACE_GROUP,
            message,
        );
    }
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
