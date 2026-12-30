//! 根包组合根 Host Services 实现（F-1 过渡适配）：把根 `kernel`/`workspace_runtime`/
//! `workspace_session`/`debug_log` 暴露为 `keyide_ui::api::host` traits，供通用 UI/后续迁移模块消费。
//!
//! 本文件是过渡期唯一允许在 Host 实现里引用根运行时的入口；F-8 迁移运行时后逐步薄化/删除。

use std::rc::Rc;

use gpui_kit::{AnyWindowHandle, App, AppContext as _, Subscription, Window};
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
use keyide_ui::api::chrome::status_bar::{StatusBarHost, StatusBarLeftContent, StatusBarTaskInfo};
use keyide_ui::api::context::UiContext;
use keyide_ui::api::host::{ActionHost, SettingsHost, UiHost, WindowHost};
use keyide_ui::api::panels::PanelName;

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
        keyide_ui::api::host::current_application(cx)
    }

    fn project(&self, cx: &App) -> Option<Project> {
        crate::workspace_runtime::active_project(cx)
    }

    fn window_host(&self, cx: &App, window: AnyWindowHandle) -> Option<Rc<dyn WindowHost>> {
        self.root_window_host(cx, window)
    }

    fn log_error(&self, message: &str) {
        keyide_platform::debug_log::error(message);
    }

    fn log_warn(&self, message: &str) {
        keyide_platform::debug_log::warn(message);
    }

    fn debug_enabled(&self) -> bool {
        keyide_platform::debug_log::enabled()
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
        let editor = runtime.read(cx).session.editor().clone();
        let session = editor.read(cx);
        let tab = session.active_tab()?;
        Some(ActiveFileInfo::new(
            tab.name().to_string(),
            tab.path().to_path_buf(),
        ))
    }

    fn context_data(&self, cx: &App, key: &str) -> Option<String> {
        let runtime = crate::workspace_runtime::runtime_for_handle(self.window, cx)?;
        let editor = runtime.read(cx).session.editor().clone();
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
        let editor = runtime.read(cx).session.editor().clone();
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
    keyide_ui::api::host::install_host_services(cx, Rc::new(RootUiHost));
    keyide_ui::api::host::install_action_host(cx, Rc::new(RootActionHost));
    keyide_ui::api::host::install_settings_host(cx, Rc::new(RootSettingsHost));
    keyide_ui::api::chrome::status_bar::install_status_bar_host(cx, Rc::new(RootStatusBarHost));
    keyide_ui::api::workbench::ide_frame::install_frame_host(cx, Rc::new(RootFrameHost));
    keyide_ui::api::editor::session::install_editor_host(cx, Rc::new(RootEditorHost));
    keyide_ui::api::panels::editor::install_editor_panel_host(
        cx,
        std::sync::Arc::new(RootEditorPanelHost),
    );
}

struct RootEditorPanelHost;

impl keyide_ui::api::panels::editor::EditorPanelHost for RootEditorPanelHost {
    fn session(
        &self,
        cx: &App,
    ) -> Option<gpui_kit::Entity<keyide_ui::api::editor::session::EditorSession>> {
        crate::workspace_session::editor(cx)
    }

    fn breakpoints(&self, cx: &App) -> Vec<(std::path::PathBuf, Vec<u32>)> {
        crate::workspace_session::debug(cx)
            .map(|debug| debug.read(cx).breakpoints().grouped())
            .unwrap_or_default()
    }

    fn observe_breakpoints(
        &self,
        cx: &mut gpui_kit::Context<keyide_ui::api::panels::editor::EditorPanel>,
        on_change: fn(
            &mut keyide_ui::api::panels::editor::EditorPanel,
            &mut gpui_kit::Context<keyide_ui::api::panels::editor::EditorPanel>,
        ),
    ) {
        if let Some(debug) = crate::workspace_session::debug(cx) {
            cx.observe(&debug, move |this, _, cx| {
                on_change(this, cx);
                cx.notify();
            })
            .detach();
        }
    }

    fn file_icon(
        &self,
        cx: &App,
        path: &std::path::Path,
    ) -> keyide_ui::api::panels::editor::EditorFileIcon {
        let color = (path.extension().and_then(|ext| ext.to_str()) == Some("rs")).then(|| {
            keyide_product_idea::tree_panel::art(keyide_product_idea::tree_panel::RUST_FILE_COLOR)
        });
        keyide_ui::api::panels::editor::EditorFileIcon {
            bytes: keyide_ui::api::design::current_file_icon(cx, path),
            color,
        }
    }
}

struct RootEditorHost;

impl keyide_ui::api::editor::session::EditorHost for RootEditorHost {
    fn initial_project(&self, cx: &App) -> Option<Project> {
        crate::workspace_runtime::active_project(cx)
    }

    fn activate_language(&self, cx: &mut App, project: Option<&Project>, language_id: &str) {
        crate::extension_host_runtime::activate_for_language(cx, project, language_id);
    }

    fn ensure_language_service(
        &self,
        window: &mut Window,
        cx: &mut App,
        descriptor: &keyide_platform::language::LanguageDescriptor,
    ) -> Result<Option<std::sync::Arc<dyn keyide_platform::language::LanguageService>>, String>
    {
        let Some(runtime) =
            crate::workspace_runtime::runtime_for_handle(window.window_handle(), cx)
        else {
            return Ok(None);
        };
        let language = runtime.read(cx).session.language().clone();
        language.update(cx, |runtime, cx| runtime.ensure_server(descriptor, cx))
    }

    fn install_language_providers(
        &self,
        editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
        path: &std::path::Path,
        language_id: Option<&str>,
        service: std::sync::Arc<dyn keyide_platform::language::LanguageService>,
        psi: Option<keyide_platform::language::PsiService>,
        session: gpui_kit::WeakEntity<keyide_ui::api::editor::session::EditorSession>,
        cx: &mut App,
    ) {
        keyide_language_pack_ui::providers::install(
            editor,
            path,
            language_id,
            service,
            psi,
            session,
            cx,
        );
    }

    fn install_psi_definition(
        &self,
        editor: &gpui_kit::Entity<gpui_kit::component::input::EditorState>,
        path: &std::path::Path,
        language_id: &str,
        psi: keyide_platform::language::PsiService,
        cx: &mut App,
    ) {
        keyide_language_pack_ui::providers::install_psi_definition(
            editor,
            path,
            language_id,
            psi,
            cx,
        );
    }

    fn notify_warning(
        &self,
        window: &mut Window,
        cx: &mut App,
        group: &str,
        message: &str,
        dedupe_key: Option<&str>,
    ) {
        if let Some(key) = dedupe_key {
            crate::notifications::warning_with_dedupe(window, cx, group, key, message.to_string());
        } else {
            crate::notifications::warning(window, cx, group, message.to_string());
        }
    }

    fn log_warn(&self, message: &str, fields: &[(&str, &str)]) {
        if fields.is_empty() {
            keyide_platform::debug_log::warn(message.to_string());
        } else {
            keyide_platform::debug_log::warn_with_fields(
                message.to_string(),
                fields
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), (*v).to_string())),
            );
        }
    }

    fn log_error(&self, message: &str) {
        keyide_platform::debug_log::error(message.to_string());
    }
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
        let content = keyide_ui::api::design::current_status_bar_content(cx);
        let project_name = Some(project.name().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| content.default_project_name.to_string());
        let session = &runtime.session;
        if let Some(tab) = session.editor().read(cx).active_tab() {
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
            .vcs()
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
        let active = runtime
            .read(cx)
            .session
            .task_status()
            .read(cx)
            .active_tasks();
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
                .task_status()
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
            .map(|runtime| runtime.read(cx).session.language().clone())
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
        keyide_platform::debug_log::warn(message);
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
            .map(|session| session.run())
            .or_else(|| crate::workspace_session::run(cx));
        if let Some(run) = run_entity {
            run.update(cx, |run, cx| {
                if let Err(message) = run.reload_settings(project, cx) {
                    keyide_platform::debug_log::warn(format!("重新加载运行配置失败: {message}"));
                }
            });
        }
    }

    fn reload_debug(&self, cx: &mut App, window: Option<AnyWindowHandle>) {
        let debug_entity = Self::session(cx, window)
            .map(|session| session.debug())
            .or_else(|| crate::workspace_session::debug(cx));
        if let Some(debug) = debug_entity {
            debug.update(cx, |debug, cx| debug.reload_settings(cx));
        }
    }

    fn reload_tests(&self, cx: &mut App, window: Option<AnyWindowHandle>, _project: &Project) {
        let tests_entity = Self::session(cx, window)
            .map(|session| session.tests())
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
            None => crate::workspace_runtime::active_runtime(cx),
        }
    }
}

impl ActionHost for RootActionHost {
    fn application(&self, cx: &App, window: Option<AnyWindowHandle>) -> Option<Application> {
        Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).application())
            .or_else(|| keyide_ui::api::host::current_application(cx))
    }

    fn project(&self, cx: &App, window: Option<AnyWindowHandle>) -> Option<Project> {
        Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).project())
            .or_else(|| crate::workspace_runtime::active_project(cx))
    }

    fn context_data(&self, cx: &App, window: Option<AnyWindowHandle>, key: &str) -> Option<String> {
        let editor = Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).session.editor().clone())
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
            .map(|runtime| runtime.read(cx).session.editor().clone())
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
        keyide_platform::debug_log::error(message);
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
        let editor = runtime.read(cx).session.editor().clone();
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

struct RootFrameHost;

impl RootFrameHost {
    fn runtime(
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<gpui_kit::Entity<crate::workspace_runtime::WorkspaceRuntime>> {
        crate::workspace_runtime::runtime_for_host_window_id(cx, host_window)
    }

    fn reveal(
        frame: &mut keyide_ui::api::workbench::ide_frame::Workspace,
        name: keyide_ui::api::panels::PanelName,
        window: &mut Window,
        cx: &mut gpui_kit::Context<keyide_ui::api::workbench::ide_frame::Workspace>,
    ) {
        frame.dock_area.update(cx, |area, cx| {
            keyide_ui::api::tool_windows::dock::locator::reveal(area, name, window, cx)
        });
        cx.notify();
    }

    fn run_build_action(
        &self,
        frame: &mut keyide_ui::api::workbench::ide_frame::Workspace,
        action: keyide_platform::external_system::BuildAction,
        window: &mut Window,
        cx: &mut gpui_kit::Context<keyide_ui::api::workbench::ide_frame::Workspace>,
    ) {
        let Some(runtime) = Self::runtime(cx, frame.host_window_id()) else {
            return;
        };
        let (project, session) = {
            let runtime = runtime.read(cx);
            (runtime.project(), runtime.session.clone())
        };
        let result = session
            .build()
            .update(cx, |runtime, cx| runtime.run_action(&project, action, cx));
        if let Some(error) = result.err() {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::BUILD_GROUP,
                error,
            );
        }
        Self::reveal(
            frame,
            keyide_ui::api::panels::PanelName("build"),
            window,
            cx,
        );
    }
}

impl keyide_ui::api::workbench::ide_frame::FrameHost for RootFrameHost {
    fn init_window(
        &self,
        cx: &mut App,
        window: &mut Window,
        _host_window: keyide_platform::ui::host::HostWindowId,
    ) -> keyide_ui::api::workbench::ide_frame::FrameWindowInit {
        let runtime = crate::workspace_runtime::acquire_runtime_for_window(cx, window);
        let window_handle = window.window_handle();
        crate::workspace_runtime::register_window(cx, window_handle, &runtime);
        let (application, project, restored, handle) = {
            let runtime = runtime.read(cx);
            (
                runtime.application(),
                runtime.project(),
                runtime.restored_session.clone(),
                runtime.handle.clone(),
            )
        };
        let binding = keyide_ui::api::runtime::window_sessions::attach_window(
            &application,
            window,
            &handle,
            &project,
            restored,
        );
        keyide_ui::api::workbench::ide_frame::FrameWindowInit {
            window_session_id: binding.as_ref().map(|binding| binding.window_id),
            restored_size: binding
                .as_ref()
                .and_then(|binding| binding.restored_geometry.as_ref())
                .and_then(|geometry| {
                    keyide_ui::api::runtime::window_sessions::restored_size(
                        geometry,
                        crate::app::MIN_WIDTH,
                        crate::app::MIN_HEIGHT,
                    )
                }),
            home: None,
        }
    }

    fn observe_frame(
        &self,
        cx: &mut gpui_kit::Context<keyide_ui::api::workbench::ide_frame::Workspace>,
        _window: &Window,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) {
        let Some(runtime) = Self::runtime(cx, host_window) else {
            return;
        };
        let session = runtime.read(cx).session.clone();
        cx.observe(&session.editor(), |_, _, cx| cx.notify())
            .detach();
        cx.observe(&session.vcs(), |_, _, cx| cx.notify()).detach();
        cx.observe(&session.run(), |_, _, cx| cx.notify()).detach();
        cx.observe(&session.task_status(), |_, _, cx| cx.notify())
            .detach();
    }

    fn project_name(
        &self,
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<String> {
        Self::runtime(cx, host_window).map(|runtime| runtime.read(cx).project().name().to_string())
    }

    fn is_running(&self, cx: &App, host_window: keyide_platform::ui::host::HostWindowId) -> bool {
        Self::runtime(cx, host_window)
            .is_some_and(|runtime| runtime.read(cx).session.run().read(cx).is_running())
    }

    fn state_dir(
        &self,
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<std::path::PathBuf> {
        Self::runtime(cx, host_window)
            .map(|runtime| runtime.read(cx).project().state_dir().to_path_buf())
    }

    fn restore_project_session(
        &self,
        cx: &mut App,
        window: &mut Window,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) {
        let Some(runtime) = Self::runtime(cx, host_window) else {
            return;
        };
        let (project, session) = {
            let runtime = runtime.read(cx);
            (runtime.project(), runtime.session.clone())
        };
        session
            .tree()
            .update(cx, |tree, cx| tree.restore_session(&project, cx));
        session
            .editor()
            .update(cx, |editor, cx| editor.restore_session(window, cx));
    }

    fn update_window_geometry(
        &self,
        cx: &App,
        window: &Window,
        host_window: keyide_platform::ui::host::HostWindowId,
        session: Option<keyide_platform::window_sessions::WindowId>,
    ) {
        let Some(window_id) = session else {
            return;
        };
        let application = Self::runtime(cx, host_window)
            .map(|runtime| runtime.read(cx).application())
            .or_else(|| keyide_ui::api::host::current_application(cx));
        if let Some(application) = application {
            keyide_ui::api::runtime::window_sessions::update_geometry(
                &application,
                window_id,
                window,
            );
        }
    }

    fn activate_window(
        &self,
        cx: &mut App,
        window: gpui_kit::AnyWindowHandle,
        host_window: keyide_platform::ui::host::HostWindowId,
        _session: Option<keyide_platform::window_sessions::WindowId>,
    ) {
        if let Some(runtime) = Self::runtime(cx, host_window) {
            crate::workspace_runtime::activate_window_runtime(cx, window, &runtime);
        }
    }

    fn before_quit(&self, cx: &mut App, host_window: keyide_platform::ui::host::HostWindowId) {
        let application = Self::runtime(cx, host_window)
            .map(|runtime| runtime.read(cx).application())
            .or_else(|| keyide_ui::api::host::current_application(cx));
        crate::extension_host_runtime::shutdown_all(cx);
        if let Some(application) = application
            && let Err(error) = keyide_ui::api::runtime::window_sessions::try_persist(&application)
        {
            keyide_platform::debug_log::error(format!("保存窗口会话失败: {error}"));
        }
    }

    fn notify_workspace_warning(&self, window: &mut Window, cx: &mut App, message: String) {
        crate::notifications::warning(
            window,
            cx,
            keyide_platform::notifications::WORKSPACE_GROUP,
            message,
        );
    }

    fn log_error(&self, message: &str) {
        keyide_platform::debug_log::error(message);
    }

    fn dialog_runtime(
        &self,
        cx: &mut gpui_kit::Context<keyide_ui::api::workbench::ide_frame::Workspace>,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> gpui_kit::Entity<keyide_ui::api::dialogs::DialogRuntime> {
        let service = Self::runtime(cx, host_window)
            .map(|runtime| (*runtime.read(cx).application().dialogs()).clone())
            .unwrap_or_default();
        cx.new(|cx| {
            keyide_ui::api::dialogs::DialogRuntime::new(
                service,
                Some(Rc::new(keyide_ui::api::dialogs::handle_outcome)),
                cx,
            )
        })
    }

    fn switch_folder(
        &self,
        frame: &mut keyide_ui::api::workbench::ide_frame::Workspace,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut gpui_kit::Context<keyide_ui::api::workbench::ide_frame::Workspace>,
    ) {
        let host_window = frame.host_window_id();
        let Some(runtime) = Self::runtime(cx, host_window) else {
            return;
        };
        let application = runtime.read(cx).application();
        let project = match application.open_folder(path) {
            Ok(project) => project,
            Err(err) => {
                crate::notifications::warning(
                    window,
                    cx,
                    keyide_platform::notifications::WORKSPACE_GROUP,
                    format!("打开文件夹失败：{err}"),
                );
                return;
            }
        };
        let Some(root) = project.root().map(std::path::Path::to_path_buf) else {
            return;
        };
        let old_project = Some(runtime.read(cx).project());
        runtime.update(cx, |runtime, cx| {
            runtime.bind_project(Some(root.clone()), project.clone(), cx);
        });
        if let Some(old_project) = old_project.as_ref() {
            crate::workspace_runtime::dispose_project_if_unused(cx, old_project, &runtime);
        }
        keyide_ui::api::runtime::window_sessions::rebind_project(
            frame.window_session_id(),
            &application,
            &project,
            window,
        );
        crate::app::remember_last_folder(&application, &root);
        window.focus(&frame.focus_handle(), cx);
        self.restore_project_session(cx, window, host_window);
        crate::action::state::bump(cx);
        cx.notify();
    }

    fn invoke_action(
        &self,
        frame: &mut keyide_ui::api::workbench::ide_frame::Workspace,
        action: keyide_ui::api::workbench::ide_frame::FrameAction,
        window: &mut Window,
        cx: &mut gpui_kit::Context<keyide_ui::api::workbench::ide_frame::Workspace>,
    ) {
        use keyide_ui::api::workbench::ide_frame::FrameAction;
        let host_window = frame.host_window_id();
        let runtime = Self::runtime(cx, host_window);
        let session = runtime
            .as_ref()
            .map(|runtime| runtime.read(cx).session.clone());
        match action {
            FrameAction::RenameSymbol => {
                if let Some(editor) = session.map(|session| session.editor()) {
                    editor.update(cx, |session, cx| session.begin_rename(window, cx));
                }
            }
            FrameAction::UndoWorkspaceEdit => {
                if let Some(editor) = session.map(|session| session.editor()) {
                    let result =
                        editor.update(cx, |session, cx| session.undo_workspace_edit(window, cx));
                    if let Err(message) = result {
                        self.notify_workspace_warning(window, cx, message);
                    }
                }
            }
            FrameAction::ShowParameterInfo => {
                if let Some(editor) = session.map(|session| session.editor()) {
                    editor.update(cx, |session, cx| session.request_signature_help(cx));
                }
            }
            FrameAction::HighlightUsages => {
                if let Some(editor) = session.map(|session| session.editor()) {
                    editor.update(cx, |session, cx| session.request_document_highlights(cx));
                }
            }
            FrameAction::OpenFolder => {
                let has_dirty = session.as_ref().is_some_and(|session| {
                    session.editor().read(cx).has_dirty()
                        || runtime.as_ref().is_some_and(|runtime| {
                            runtime.read(cx).project().documents().has_unsaved_changes()
                        })
                });
                if has_dirty {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::WORKSPACE_GROUP,
                        "有未保存的更改，请先保存后再打开其他文件夹",
                    );
                    return;
                }
                let receiver = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some("打开".into()),
                });
                cx.spawn_in(window, async move |this, cx| {
                    let result = receiver.await;
                    match result {
                        Ok(Ok(Some(paths))) => {
                            if let Some(path) = paths.into_iter().next() {
                                let _ = this.update_in(cx, |this, window, cx| {
                                    this.switch_folder(&path, window, cx);
                                });
                            }
                        }
                        Ok(Err(err)) => {
                            let _ = this.update_in(cx, |_, window, cx| {
                                crate::notifications::warning(
                                    window,
                                    cx,
                                    keyide_platform::notifications::WORKSPACE_GROUP,
                                    format!("无法打开文件夹选择器：{err}"),
                                );
                            });
                        }
                        _ => {}
                    }
                })
                .detach();
            }
            FrameAction::CloseProject => {
                keyide_ui::api::host::root::close_project(frame, window, cx)
            }
            FrameAction::SaveAll => {
                let Some(runtime) = runtime else { return };
                let vfs = runtime.read(cx).project().vfs().clone();
                let session = runtime.read(cx).session.clone();
                let results = session
                    .editor()
                    .update(cx, |session, cx| session.save_all(&vfs, cx));
                let saved_any = results.iter().any(Result::is_ok);
                let failures: Vec<String> = results.into_iter().filter_map(Result::err).collect();
                if !failures.is_empty() {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::WORKSPACE_GROUP,
                        format!("保存失败：{}", failures.join("；")),
                    );
                }
                if saved_any {
                    session.vcs().update(cx, |vcs, cx| vcs.refresh(cx));
                }
            }
            FrameAction::RunActive => {
                let error = session.as_ref().and_then(|session| {
                    session
                        .run()
                        .update(cx, |run, cx| run.start_active(cx).err())
                });
                if let Some(error) = error {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::RUN_GROUP,
                        error,
                    );
                }
                Self::reveal(frame, keyide_ui::api::panels::PanelName("run"), window, cx);
            }
            FrameAction::StopRun => {
                if let Some(session) = session {
                    session.run().update(cx, |run, cx| run.stop(cx));
                    session.tests().update(cx, |tests, cx| tests.cancel(cx));
                }
            }
            FrameAction::RunTests => {
                let error = session.as_ref().and_then(|session| {
                    session
                        .tests()
                        .update(cx, |tests, cx| tests.run_tests(cx).err())
                });
                if let Some(error) = error {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::TEST_GROUP,
                        error,
                    );
                }
                Self::reveal(frame, keyide_ui::api::panels::PanelName("run"), window, cx);
            }
            FrameAction::Build => self.run_build_action(
                frame,
                keyide_platform::external_system::BuildAction::Build,
                window,
                cx,
            ),
            FrameAction::Rebuild => self.run_build_action(
                frame,
                keyide_platform::external_system::BuildAction::Rebuild,
                window,
                cx,
            ),
            FrameAction::Clean => self.run_build_action(
                frame,
                keyide_platform::external_system::BuildAction::Clean,
                window,
                cx,
            ),
            FrameAction::DebugActive => {
                let error = match session.as_ref() {
                    Some(session) => {
                        let config = session.run().read(cx).active_configuration().cloned();
                        match config {
                            Some(config) => session
                                .debug()
                                .update(cx, |debug, cx| debug.start_debug(&config, cx).err()),
                            None => Some("当前工程没有可用于调试的运行配置".to_string()),
                        }
                    }
                    None => Some("当前工程没有可用于调试的运行配置".to_string()),
                };
                if let Some(error) = error {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::DEBUG_GROUP,
                        error,
                    );
                }
                Self::reveal(
                    frame,
                    keyide_ui::api::panels::PanelName("debug"),
                    window,
                    cx,
                );
            }
            FrameAction::ShowSettings => {
                crate::settings::open(window, cx);
            }
            FrameAction::ToggleBreakpoint => {
                if let Some(session) = session {
                    let location = session.editor().read(cx).active_cursor_location(cx);
                    if let Some((path, line)) = location {
                        session
                            .debug()
                            .update(cx, |debug, cx| debug.toggle_breakpoint(&path, line, cx));
                    }
                }
                Self::reveal(
                    frame,
                    keyide_ui::api::panels::PanelName("debug"),
                    window,
                    cx,
                );
            }
            FrameAction::DebugContinue => {
                if let Some(session) = session {
                    session.debug().update(cx, |debug, cx| debug.resume(cx));
                }
            }
            FrameAction::DebugStepOver => {
                if let Some(session) = session {
                    session.debug().update(cx, |debug, cx| debug.step_over(cx));
                }
            }
            FrameAction::DebugStepIn => {
                if let Some(session) = session {
                    session.debug().update(cx, |debug, cx| debug.step_in(cx));
                }
            }
            FrameAction::DebugStepOut => {
                if let Some(session) = session {
                    session.debug().update(cx, |debug, cx| debug.step_out(cx));
                }
            }
            FrameAction::EditRunConfigurations => {
                keyide_ui::api::runtime::run::open_configuration_editor(window, cx);
            }
            FrameAction::ShowDiff => {
                Self::reveal(frame, keyide_ui::api::panels::PanelName("diff"), window, cx);
            }
            FrameAction::ShowLocalHistory => {
                let scope = session
                    .and_then(|session| {
                        session
                            .editor()
                            .read(cx)
                            .active_tab()
                            .map(|tab| tab.path().to_path_buf())
                    })
                    .map(crate::local_history::LocalHistoryScope::File)
                    .unwrap_or(crate::local_history::LocalHistoryScope::Project);
                crate::local_history::open(scope, window, cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{TestAppContext, px, size};
    use keyide_ui::api::host::{
        current_product_brand, host_application, host_project, host_window,
    };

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
