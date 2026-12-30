//! 通用组合根 Host Services 实现（F-10 自根包迁入）：把通用窗口运行时/会话服务暴露为
//! `crate::host` traits；产品差异经 [`crate::host::ProductHooks`] 注入。

use std::rc::Rc;

use crate::chrome::status_bar::{
    StatusBarBuildInfo, StatusBarBuildState, StatusBarEditorInfo, StatusBarHost,
    StatusBarLeftContent, StatusBarTaskInfo,
};
use crate::context::UiContext;
use crate::host::{ActionHost, SettingsHost, UiHost, WindowHost};
use crate::panels::PanelName;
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

struct RootUiHost;

struct RootWindowHost {
    window: AnyWindowHandle,
    handle: crate::runtime::workspace::WorkspaceHandle,
}

impl RootUiHost {
    fn root_window_host(&self, cx: &App, window: AnyWindowHandle) -> Option<Rc<dyn WindowHost>> {
        let runtime = crate::runtime::workspace::runtime_for_handle(window, cx)?;
        let handle = runtime.read(cx).handle.clone();
        Some(Rc::new(RootWindowHost { window, handle }))
    }
}

impl UiHost for RootUiHost {
    fn application(&self, cx: &App) -> Option<Application> {
        crate::host::current_application(cx)
    }

    fn project(&self, cx: &App) -> Option<Project> {
        crate::runtime::workspace::active_project(cx)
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
        let runtime = crate::runtime::workspace::runtime_for_handle(self.window, cx)?;
        let editor = runtime.read(cx).session.editor().clone();
        let session = editor.read(cx);
        let tab = session.active_tab()?;
        Some(ActiveFileInfo::new(
            tab.name().to_string(),
            tab.path().to_path_buf(),
        ))
    }

    fn context_data(&self, cx: &App, key: &str) -> Option<String> {
        let runtime = crate::runtime::workspace::runtime_for_handle(self.window, cx)?;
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
        let runtime = crate::runtime::workspace::runtime_for_handle(self.window, cx)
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

/// 安装通用组合根 Host Services（bootstrap 阶段调用）。
pub fn install(cx: &mut App) {
    crate::host::install_host_services(cx, Rc::new(RootUiHost));
    crate::host::install_action_host(cx, Rc::new(RootActionHost));
    crate::host::install_settings_host(cx, Rc::new(RootSettingsHost));
    crate::chrome::status_bar::install_status_bar_host(cx, Rc::new(RootStatusBarHost));
    crate::workbench::ide_frame::install_frame_host(cx, Rc::new(RootFrameHost));
    crate::panels::editor::install_editor_panel_host(cx, std::sync::Arc::new(RootEditorPanelHost));
}

struct RootEditorPanelHost;

impl crate::panels::editor::EditorPanelHost for RootEditorPanelHost {
    fn session(&self, cx: &App) -> Option<gpui_kit::Entity<crate::editor::session::EditorSession>> {
        crate::runtime::workspace::editor(cx)
    }

    fn breakpoints(&self, cx: &App) -> Vec<(std::path::PathBuf, Vec<u32>)> {
        crate::runtime::workspace::debug(cx)
            .map(|debug| debug.read(cx).breakpoints().grouped())
            .unwrap_or_default()
    }

    fn observe_breakpoints(
        &self,
        cx: &mut gpui_kit::Context<crate::panels::editor::EditorPanel>,
        on_change: fn(
            &mut crate::panels::editor::EditorPanel,
            &mut gpui_kit::Context<crate::panels::editor::EditorPanel>,
        ),
    ) {
        if let Some(debug) = crate::runtime::workspace::debug(cx) {
            cx.observe(&debug, move |this, _, cx| {
                on_change(this, cx);
                cx.notify();
            })
            .detach();
        }
    }

    fn file_icon(&self, cx: &App, path: &std::path::Path) -> crate::panels::editor::EditorFileIcon {
        crate::panels::editor::EditorFileIcon {
            bytes: crate::design::current_file_icon(cx, path),
            color: crate::design::current_file_icon_color(cx, path),
        }
    }
}

struct RootStatusBarHost;

impl RootStatusBarHost {
    fn runtime(
        cx: &App,
        window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<gpui_kit::Entity<crate::runtime::workspace::WorkspaceRuntime>> {
        crate::runtime::workspace::runtime_for_host_window_id(cx, window)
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
        let content = crate::design::current_status_bar_content(cx);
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

    fn editor_info(
        &self,
        cx: &App,
        window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<StatusBarEditorInfo> {
        let runtime = Self::runtime(cx, window)?;
        let editor = runtime.read(cx).session.editor().clone();
        let editor = editor.read(cx);
        let tab = editor.active_tab()?;
        let text = tab.text();
        let cursor = tab.editor().read(cx).cursor().min(text.len());
        let position = keyide_platform::language::byte_offset_to_line_column(&text, cursor);
        let line_index = usize::try_from(position.line).unwrap_or(usize::MAX);
        let line_text = text.split('\n').nth(line_index).unwrap_or("");
        let leading = line_text
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .collect::<String>();
        let indent = if leading.starts_with('\t') {
            "Tab".to_string()
        } else if !leading.is_empty() {
            format!("{} 个空格", leading.len())
        } else {
            "4 个空格".to_string()
        };
        let document = tab.document();
        let line_ending = match document.line_ending() {
            keyide_platform::document::LineEnding::CrLf => "CRLF",
            keyide_platform::document::LineEnding::Cr => "CR",
            keyide_platform::document::LineEnding::Lf => "LF",
        };
        let encoding = match document.encoding() {
            keyide_platform::document::TextEncoding::Utf8Bom => "UTF-8 with BOM",
            keyide_platform::document::TextEncoding::Utf8 => "UTF-8",
        };
        Some(StatusBarEditorInfo {
            line: position.line.saturating_add(1),
            column: position.character.saturating_add(1),
            line_ending: line_ending.to_string(),
            encoding: encoding.to_string(),
            indent,
        })
    }

    fn build_info(
        &self,
        cx: &App,
        window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<StatusBarBuildInfo> {
        use keyide_platform::external_system::BuildStatus;
        let runtime = Self::runtime(cx, window)?;
        let build = runtime.read(cx).session.build().clone();
        let status = build.read(cx).status();
        let state = match status {
            BuildStatus::Idle => return None,
            BuildStatus::Running => StatusBarBuildState::Running,
            BuildStatus::Cancelling => StatusBarBuildState::Cancelling,
            BuildStatus::Succeeded => StatusBarBuildState::Succeeded,
            BuildStatus::Failed => StatusBarBuildState::Failed,
            BuildStatus::Cancelled => StatusBarBuildState::Cancelled,
        };
        Some(StatusBarBuildInfo {
            state,
            label: state.label().to_string(),
        })
    }
}

struct RootSettingsHost;

impl RootSettingsHost {
    fn language_runtime(
        cx: &App,
        window: Option<AnyWindowHandle>,
    ) -> Option<gpui_kit::Entity<crate::runtime::language::LanguageRuntime>> {
        RootActionHost::runtime(cx, window)
            .map(|runtime| runtime.read(cx).session.language().clone())
            .or_else(|| crate::runtime::workspace::language(cx))
    }

    fn session(
        cx: &App,
        window: Option<AnyWindowHandle>,
    ) -> Option<crate::runtime::workspace::WorkspaceSession> {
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
            .or_else(|| crate::runtime::workspace::run(cx));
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
            .or_else(|| crate::runtime::workspace::debug(cx));
        if let Some(debug) = debug_entity {
            debug.update(cx, |debug, cx| debug.reload_settings(cx));
        }
    }

    fn reload_tests(&self, cx: &mut App, window: Option<AnyWindowHandle>, _project: &Project) {
        let tests_entity = Self::session(cx, window)
            .map(|session| session.tests())
            .or_else(|| crate::runtime::workspace::tests(cx));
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
        if let Some(application) = crate::host::current_application(cx)
            && application.canonical_plugins().contains(plugin_id)
        {
            return application
                .canonical_plugins()
                .summary(&application, plugin_id)
                .is_some_and(|summary| {
                    summary.status == keyide_platform::extension_host::CanonicalPluginStatus::Active
                });
        }
        crate::runtime::extension_host::ExtensionHostRuntime::is_managed_in(cx, plugin_id)
    }

    fn set_plugin_enabled(&self, cx: &mut App, plugin_id: &str, disabled: bool) {
        crate::runtime::extension_host::set_enabled(cx, plugin_id, disabled);
    }

    fn restart_plugin_host(&self, cx: &mut App, plugin_id: &str) {
        crate::runtime::extension_host::restart_host(cx, plugin_id);
    }

    fn stop_plugin_host(&self, cx: &mut App, plugin_id: &str) {
        crate::runtime::extension_host::stop_host(cx, plugin_id);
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
            cx.observe_global::<crate::runtime::extension_host::ExtensionHostRuntime>(move |cx| {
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
    ) -> Option<gpui_kit::Entity<crate::runtime::workspace::WorkspaceRuntime>> {
        match window {
            Some(window) => crate::runtime::workspace::runtime_for_handle(window, cx),
            None => crate::runtime::workspace::active_runtime(cx),
        }
    }
}

impl ActionHost for RootActionHost {
    fn application(&self, cx: &App, window: Option<AnyWindowHandle>) -> Option<Application> {
        Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).application())
            .or_else(|| crate::host::current_application(cx))
    }

    fn project(&self, cx: &App, window: Option<AnyWindowHandle>) -> Option<Project> {
        Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).project())
            .or_else(|| crate::runtime::workspace::active_project(cx))
    }

    fn context_data(&self, cx: &App, window: Option<AnyWindowHandle>, key: &str) -> Option<String> {
        let editor = Self::runtime(cx, window)
            .map(|runtime| runtime.read(cx).session.editor().clone())
            .or_else(|| crate::runtime::workspace::editor(cx));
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
            .or_else(|| crate::runtime::workspace::editor(cx));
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
        crate::settings::ui::open_at(window, cx, page, query);
    }

    fn open_file_at(
        &self,
        window: &mut Window,
        cx: &mut App,
        path: &std::path::Path,
        range: Option<TextRange>,
    ) -> Result<(), String> {
        let handle = window.window_handle();
        let runtime = crate::runtime::workspace::runtime_for_handle(handle, cx)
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
        self.search_everywhere_in_tab(cx, application, project, query, None, false, limit, cancel)
    }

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
        let host =
            crate::search::ProductSearchHost::for_project(cx, application, Some(project.clone()));
        Some(project.search().search_everywhere_in_tab(
            query,
            &SearchScope::Project,
            limit,
            cancel,
            &host,
            tab,
            include_non_project,
        ))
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

/// 关闭动作只作用于派发它的工作区窗口；辅助窗口不回退到活动工程。
pub fn close_project(
    frame: &mut crate::workbench::ide_frame::Workspace,
    window: &mut Window,
    cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
) {
    use crate::runtime::{window as registry, workspace};

    let Some(runtime) = registry::runtime_for_window::<workspace::WorkspaceRuntime>(cx, window)
    else {
        return;
    };
    if runtime.read(cx).handle.is_home() {
        return;
    }
    let project = runtime.read(cx).project();
    let documents = project.documents();
    for path in documents.unsaved_paths() {
        if let Err(error) = documents.save(&path) {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                format!("无法关闭项目：保存 {} 失败：{error}", path.display()),
            );
            return;
        }
    }

    let application = runtime.read(cx).application();
    frame.save_before_project_close(window, cx);
    let other_project_open = workspace::runtimes(cx)
        .iter()
        .any(|other| other != &runtime && !other.read(cx).handle.is_home());
    if other_project_open {
        let editor = runtime.read(cx).session.editor();
        editor.update(cx, |editor, cx| editor.save_session(cx));
        if let Some(id) = frame.window_session_id() {
            application.window_sessions().close_window(id);
        }
        workspace::dispose_project_if_unused(cx, &project, &runtime);
        window.remove_window();
    } else {
        let title = crate::host::current_product_brand(cx)
            .map(|brand| brand.home_title)
            .unwrap_or_else(|| "Home".to_string());
        let home = application.open_project(&title);
        runtime.update(cx, |runtime, cx| runtime.bind_project(None, home, cx));
        workspace::dispose_project_if_unused(cx, &project, &runtime);

        let recent_project = project.root().map(std::path::Path::to_path_buf);
        if let Some(root) = &recent_project
            && let Err(error) = crate::settings::schema::save_last_folder(&application, root)
        {
            keyide_platform::debug_log::error(format!("保存最近项目失败：{error}"));
        }
        if let Some(id) = frame.window_session_id() {
            application.window_sessions().show_home(id, &title);
        }
        frame.enter_home(recent_project, window, cx);
    }
    crate::actions::state::bump(cx);
}

fn project_menu_select(
    frame: &mut crate::workbench::ide_frame::Workspace,
    id: &str,
    window: &mut Window,
    cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
) {
    use crate::workbench::ide_frame::home;
    let on_home = crate::runtime::window::runtime_for_window::<
        crate::runtime::workspace::WorkspaceRuntime,
    >(cx, window)
    .is_some_and(|runtime| runtime.read(cx).handle.is_home());
    match id {
        "new-project" => home::projects::new_project(frame, window, cx),
        "new-file" => home::tools::new_file(frame, window, cx),
        "new-markdown" => home::tools::new_markdown(frame, window, cx),
        "open" => frame.dispatch_host_action(
            crate::workbench::ide_frame::FrameAction::OpenFolder,
            window,
            cx,
        ),
        "clone" => home::projects::clone_repository(frame, window, cx),
        "goto-home" => {
            if !on_home && !home::projects::focus_home_window(cx) {
                home::projects::open_home_window(cx);
            }
        }
        _ if id.starts_with("open-project:") => {
            let path = std::path::PathBuf::from(id.trim_start_matches("open-project:"));
            home::projects::focus_project_window(cx, &path);
        }
        _ if id.starts_with("recent-project:") => {
            let path = std::path::PathBuf::from(id.trim_start_matches("recent-project:"));
            if on_home {
                if !home::projects::focus_project_window(cx, &path) {
                    frame.switch_folder(&path, window, cx);
                }
            } else if !home::projects::focus_project_window(cx, &path)
                && !home::projects::open_project_in_new_window(cx, &path)
            {
                crate::notifications::warning(
                    window,
                    cx,
                    keyide_platform::notifications::WORKSPACE_GROUP,
                    format!("无法打开项目：{}", path.display()),
                );
            }
        }
        _ => {}
    }
}

impl RootFrameHost {
    fn window_project(cx: &App, host_window: HostWindowId) -> Option<Project> {
        crate::runtime::window::runtime_for_host_window_id::<
            crate::runtime::workspace::WorkspaceRuntime,
        >(cx, host_window)
        .map(|runtime| runtime.read(cx).project())
    }

    fn persist_project_trust(project: &Project, trusted: bool, window: &mut Window, cx: &mut App) {
        if let Err(error) = project.set_trusted(trusted) {
            let message = if project.application().i18n().locale().starts_with("zh") {
                format!("无法更新项目的信任设置：{error}")
            } else {
                format!("Could not update project trust: {error}")
            };
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                message,
            );
        }
    }

    fn runtime(
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<gpui_kit::Entity<crate::runtime::workspace::WorkspaceRuntime>> {
        crate::runtime::workspace::runtime_for_host_window_id(cx, host_window)
    }

    fn reveal(
        frame: &mut crate::workbench::ide_frame::Workspace,
        name: crate::panels::PanelName,
        window: &mut Window,
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
    ) {
        frame.reveal_tool_window(name, window, cx);
    }

    fn launch_from_frame(
        frame: &mut crate::workbench::ide_frame::Workspace,
        session: Option<&crate::runtime::workspace::WorkspaceSession>,
        action: crate::workbench::ide_frame::FrameAction,
        from_widget: bool,
        window: &mut Window,
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
    ) {
        use crate::workbench::ide_frame::FrameAction;
        let (error, group, panel) = match action {
            FrameAction::RunActive => (
                session.and_then(|session| {
                    session.run().update(cx, |run, cx| {
                        if from_widget {
                            run.start_widget_configuration(cx).err()
                        } else {
                            run.start_active(cx).err()
                        }
                    })
                }),
                keyide_platform::notifications::RUN_GROUP,
                "run",
            ),
            FrameAction::DebugActive => {
                let restricted =
                    session.and_then(|session| session.debug().read(cx).restricted_error());
                let error = if let Some(error) = restricted {
                    Some(error.to_owned())
                } else if let Some((session, config)) = session.and_then(|session| {
                    let run = session.run().read(cx);
                    let config = if from_widget {
                        run.widget_configuration()
                    } else {
                        run.active_configuration()
                    };
                    Some((session, config?.clone()))
                }) {
                    let debug = session.debug();
                    let result = debug.update(cx, |debug, cx| debug.start_debug(&config, cx));
                    if result.is_ok() {
                        session
                            .run()
                            .update(cx, |run, cx| run.widget_debug_started(&config, cx));
                    } else if !debug.read(cx).active() {
                        session
                            .run()
                            .update(cx, |run, cx| run.forget_widget_debug(cx));
                    }
                    result.err()
                } else {
                    Some("当前工程没有可用于调试的运行配置".to_string())
                };
                (error, keyide_platform::notifications::DEBUG_GROUP, "debug")
            }
            _ => unreachable!("not a run widget launch action"),
        };
        if let Some(error) = error {
            crate::notifications::warning(window, cx, group, error);
        }
        Self::reveal(frame, crate::panels::PanelName(panel), window, cx);
    }

    fn run_build_action(
        &self,
        frame: &mut crate::workbench::ide_frame::Workspace,
        action: keyide_platform::external_system::BuildAction,
        window: &mut Window,
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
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
        Self::reveal(frame, crate::panels::PanelName("build"), window, cx);
    }
}

impl crate::workbench::ide_frame::FrameHost for RootFrameHost {
    fn init_window(
        &self,
        cx: &mut App,
        window: &mut Window,
        _host_window: keyide_platform::ui::host::HostWindowId,
    ) -> crate::workbench::ide_frame::FrameWindowInit {
        let runtime = crate::runtime::workspace::acquire_runtime_for_window(cx, window);
        let window_handle = window.window_handle();
        crate::runtime::workspace::register_window(cx, window_handle, &runtime);
        let (application, project, restored, handle) = {
            let runtime = runtime.read(cx);
            (
                runtime.application(),
                runtime.project(),
                runtime.restored_session.clone(),
                runtime.handle.clone(),
            )
        };
        if let Some(root) = project.root() {
            crate::workbench::ide_frame::home::record_recent(&application, root);
        }
        let binding = crate::runtime::window_sessions::attach_window(
            &application,
            window,
            &handle,
            &project,
            restored,
        );
        crate::workbench::ide_frame::FrameWindowInit {
            window_session_id: binding.as_ref().map(|binding| binding.window_id),
            restored_size: binding
                .as_ref()
                .and_then(|binding| binding.restored_geometry.as_ref())
                .and_then(|geometry| {
                    crate::runtime::window_sessions::restored_size(
                        geometry,
                        crate::workbench::ide_frame::MIN_WORKSPACE_WIDTH,
                        crate::workbench::ide_frame::MIN_WORKSPACE_HEIGHT,
                    )
                }),
            home: handle
                .is_home()
                .then(|| crate::workbench::ide_frame::FrameHome {
                    recent_project: crate::settings::schema::load_last_folder(&application)
                        .unwrap_or_else(|error| {
                            keyide_platform::debug_log::error(format!("读取最近项目失败：{error}"));
                            None
                        }),
                }),
        }
    }

    fn observe_frame(
        &self,
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
        window: &Window,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) {
        let Some(runtime) = Self::runtime(cx, host_window) else {
            return;
        };
        let session = runtime.read(cx).session.clone();
        cx.observe(&runtime, |_, _, cx| cx.notify()).detach();
        cx.observe(&session.editor(), |_, _, cx| cx.notify())
            .detach();
        cx.observe(&session.vcs(), |_, _, cx| cx.notify()).detach();
        cx.observe(&session.run(), |_, _, cx| cx.notify()).detach();
        let debug = session.debug();
        crate::panels::debug_service::bind_window(cx, window, &debug);
        let run = session.run();
        cx.observe(&debug, move |_, debug, cx| {
            if !debug.read(cx).active() {
                run.update(cx, |run, cx| run.widget_debug_ended(cx));
            }
            cx.notify();
        })
        .detach();
        cx.observe(&session.task_status(), |_, _, cx| cx.notify())
            .detach();
        cx.observe(&session.notifications(), |_, _, cx| cx.notify())
            .detach();
    }

    fn project_trust(
        &self,
        cx: &App,
        host_window: HostWindowId,
    ) -> Option<crate::workbench::ide_frame::FrameProjectTrust> {
        let runtime = Self::runtime(cx, host_window)?;
        let runtime = runtime.read(cx);
        let project = runtime.project();
        project.root()?;
        Some(crate::workbench::ide_frame::FrameProjectTrust {
            trusted: runtime.trusted_for_display(),
            chinese: project.application().i18n().locale().starts_with("zh"),
        })
    }

    fn request_project_trust(
        &self,
        cx: &mut App,
        window: &mut Window,
        host_window: HostWindowId,
        trusted: bool,
    ) {
        use gpui_kit::Styled as _;
        use gpui_kit::component::{ActiveTheme as _, Icon, IconName, WindowExt as _};
        let Some(project) = Self::window_project(cx, host_window) else {
            return;
        };
        let Some(root) = project.root() else {
            return;
        };
        if !trusted {
            Self::persist_project_trust(&project, false, window, cx);
            return;
        }
        let (title, warning, confirm, cancel) = if project
            .application()
            .i18n()
            .locale()
            .starts_with("zh")
        {
            (
                "信任此项目？",
                "只信任下方文件夹中的项目。信任后，IDE 可能会自动执行项目提供的代码。",
                "信任此项目",
                "保持受限",
            )
        } else {
            (
                "Trust this project?",
                "Trust only the project at the path below. The IDE may automatically run code supplied by this project.",
                "Trust This Project",
                "Keep Restricted",
            )
        };
        let description = format!("{warning}\n\n{}", root.display());
        let project_id = project.id();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            alert
                .title(title)
                .description(description.clone())
                .icon(Icon::new(IconName::CircleAlert).text_color(cx.theme().warning))
                .confirm()
                .ok_text(confirm)
                .cancel_text(cancel)
                .on_ok(move |_, window, cx| {
                    if let Some(project) = Self::window_project(cx, host_window)
                        && project.id() == project_id
                    {
                        Self::persist_project_trust(&project, true, window, cx);
                    }
                    true
                })
        });
    }

    fn project_name(
        &self,
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<String> {
        Self::runtime(cx, host_window).map(|runtime| runtime.read(cx).project().name().to_string())
    }

    fn is_running(&self, cx: &App, host_window: keyide_platform::ui::host::HostWindowId) -> bool {
        Self::runtime(cx, host_window).is_some_and(|runtime| {
            runtime
                .read(cx)
                .session
                .run()
                .read(cx)
                .widget_run_is_primary()
        })
    }

    fn title_bar_run_configuration(
        &self,
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<String> {
        let runtime = Self::runtime(cx, host_window)?;
        let run = runtime.read(cx).session.run().read(cx);
        run.widget_configuration()
            .map(|config| config.name.clone())
            .or_else(|| {
                run.widget_primary_process()
                    .map(|process| process.name.clone())
            })
    }

    fn invoke_title_bar_run_action(
        &self,
        frame: &mut crate::workbench::ide_frame::Workspace,
        action: crate::workbench::ide_frame::FrameAction,
        window: &mut Window,
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
    ) {
        let session = Self::runtime(cx, frame.host_window_id())
            .map(|runtime| runtime.read(cx).session.clone());
        Self::launch_from_frame(frame, session.as_ref(), action, true, window, cx);
    }

    fn title_bar_disabled(
        &self,
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> crate::chrome::title_bar::TitleBarDisabled {
        use crate::chrome::title_bar::{TitleBarControl, TitleBarDisabled};
        let mut disabled = TitleBarDisabled::none();
        let Some(runtime) = Self::runtime(cx, host_window) else {
            return disabled;
        };
        let session = runtime.read(cx).session.clone();
        let run = session.run().read(cx);
        if run.widget_configuration().is_none() || run.is_running() {
            disabled = disabled.with(TitleBarControl::Run);
        }
        if run.widget_configuration().is_none() || session.debug().read(cx).active() {
            disabled = disabled.with(TitleBarControl::Debug);
        }
        if !run.widget_run_is_primary() {
            disabled = disabled.with(TitleBarControl::Stop);
        }
        // AI 会话后端未接入：新建会话分裂按钮整组按 IDEA 禁用态（不进 Tab、不派发假动作）。
        disabled = disabled
            .with(TitleBarControl::NewChat)
            .with(TitleBarControl::NewChatMenu);
        disabled
    }

    fn title_bar_dropdown_items(
        &self,
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
        kind: crate::chrome::title_bar::TitleBarDropdownKind,
    ) -> Vec<crate::chrome::title_bar::TitleBarDropdownItem> {
        use crate::chrome::title_bar::{TitleBarDropdownItem, TitleBarDropdownKind};
        let runtime = Self::runtime(cx, host_window);
        let content = crate::design::current_title_bar_content(cx);
        match kind {
            TitleBarDropdownKind::RunConfig => {
                use crate::runtime::run::widget::{RunWidgetProcess, RunWidgetProcessKind};

                let chinese = runtime.as_ref().is_some_and(|runtime| {
                    runtime
                        .read(cx)
                        .application()
                        .i18n()
                        .locale()
                        .starts_with("zh")
                });
                let text = |en, zh| if chinese { zh } else { en };
                let empty = || {
                    vec![
                        TitleBarDropdownItem::new("run-config-empty", "没有运行配置")
                            .disabled(true),
                        TitleBarDropdownItem::new(
                            "edit",
                            text("Edit Configurations…", "编辑配置…"),
                        ),
                    ]
                };
                let Some(runtime) = runtime else {
                    return empty();
                };
                let runtime = runtime.read(cx);
                let run = runtime.session.run().read(cx);
                let list = run.configurations();
                let processes = run.widget_processes();
                if list.configurations.is_empty() && processes.is_empty() {
                    return empty();
                }
                let primary = run.widget_primary_process();
                let process_item = |process: &RunWidgetProcess| {
                    let (id, mode) = match process.kind {
                        RunWidgetProcessKind::Run => ("process:run", text("Run", "运行")),
                        RunWidgetProcessKind::Debug => ("process:debug", text("Debug", "调试")),
                    };
                    TitleBarDropdownItem::new(id, format!("{mode}: {}", process.name))
                        .checked(primary.is_some_and(|main| main.kind == process.kind))
                        .hint(if process.active {
                            text("Active", "进行中")
                        } else {
                            text("Ended", "已结束")
                        })
                };
                let selected = list.active_configuration().map(|config| config.id.as_str());
                let mut items = Vec::with_capacity(processes.len() + list.configurations.len());
                items.extend(primary.map(&process_item));
                items.extend(list.configurations.iter().map(|config| {
                    TitleBarDropdownItem::new(format!("config:{}", config.id), config.name.clone())
                        .checked(selected == Some(config.id.as_str()))
                }));
                items.extend(
                    processes
                        .iter()
                        .filter(|process| primary.is_none_or(|main| main.kind != process.kind))
                        .map(process_item),
                );
                items.push(TitleBarDropdownItem::new(
                    "edit",
                    text("Edit Configurations…", "编辑配置…"),
                ));
                items
            }
            TitleBarDropdownKind::Branch => {
                let branch = runtime
                    .as_ref()
                    .and_then(|runtime| {
                        runtime
                            .read(cx)
                            .session
                            .vcs()
                            .read(cx)
                            .branch()
                            .map(str::to_string)
                    })
                    .filter(|branch| !branch.is_empty())
                    .unwrap_or_else(|| content.default_branch.to_string());
                vec![TitleBarDropdownItem::new("current-branch", branch).checked(true)]
            }
            TitleBarDropdownKind::Project | TitleBarDropdownKind::Home => {
                let project_name = runtime
                    .as_ref()
                    .map(|runtime| runtime.read(cx).project().name().to_string())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| content.default_project_name.to_string());
                vec![TitleBarDropdownItem::new("current-project", project_name).checked(true)]
            }
            TitleBarDropdownKind::Profile => vec![
                TitleBarDropdownItem::new("current-profile", content.default_profile).checked(true),
            ],
            // 新建会话整组在无会话后端时为禁用态，不弹占位下拉。
            TitleBarDropdownKind::NewChat | TitleBarDropdownKind::NewChatMenu => Vec::new(),
        }
    }

    fn title_bar_project_menu(
        &self,
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<crate::chrome::title_bar::TitleBarProjectMenu> {
        use crate::chrome::title_bar::TitleBarProjectMenu;
        let runtime = Self::runtime(cx, host_window)?;
        let (application, on_home) = {
            let runtime = runtime.read(cx);
            (runtime.application(), runtime.handle.is_home())
        };
        let projects = crate::runtime::workspace::runtimes(cx);
        let mut open_projects = Vec::new();
        let mut open_paths = Vec::new();
        for runtime in projects {
            let runtime = runtime.read(cx);
            if runtime.handle.is_home() {
                continue;
            }
            let Some(root) = runtime.project().root().map(std::path::Path::to_path_buf) else {
                continue;
            };
            if open_paths.contains(&root) {
                continue;
            }
            open_paths.push(root.clone());
            open_projects.push(
                crate::workbench::ide_frame::home::projects::open_project_entry(
                    &application,
                    &root,
                ),
            );
        }
        let recent_projects = crate::workbench::ide_frame::home::projects::recent_project_entries(
            Some(&application),
            None,
            &open_paths,
        );
        Some(TitleBarProjectMenu {
            on_home,
            open_projects,
            recent_projects,
        })
    }

    fn on_title_bar_dropdown_select(
        &self,
        frame: &mut crate::workbench::ide_frame::Workspace,
        kind: crate::chrome::title_bar::TitleBarDropdownKind,
        id: &str,
        window: &mut Window,
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
    ) {
        use crate::chrome::title_bar::TitleBarDropdownKind;
        use crate::runtime::run::widget::RunWidgetProcessKind;
        if matches!(
            kind,
            TitleBarDropdownKind::Project | TitleBarDropdownKind::Home
        ) {
            project_menu_select(frame, id, window, cx);
            return;
        }
        if kind != TitleBarDropdownKind::RunConfig {
            return;
        }
        if id == "edit" {
            crate::runtime::run::open_configuration_editor(window, cx);
            return;
        }
        let Some(runtime) = Self::runtime(cx, frame.host_window_id()) else {
            return;
        };
        let project = runtime.read(cx).project();
        let run = runtime.read(cx).session.run();
        let process = match id {
            "process:run" => Some((RunWidgetProcessKind::Run, "run")),
            "process:debug" => Some((RunWidgetProcessKind::Debug, "debug")),
            _ => None,
        };
        if let Some((kind, panel)) = process {
            if run.update(cx, |run, cx| run.promote_widget_process(kind, cx)) {
                Self::reveal(frame, crate::panels::PanelName(panel), window, cx);
            }
            return;
        }
        let Some(id) = id.strip_prefix("config:") else {
            return;
        };
        let result = run.update(cx, |run, cx| run.activate_configuration(&project, id, cx));
        if let Err(message) = result {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                format!("切换运行配置失败：{message}"),
            );
        }
    }

    fn state_dir(
        &self,
        cx: &App,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> Option<std::path::PathBuf> {
        Self::runtime(cx, host_window).and_then(|runtime| {
            let runtime = runtime.read(cx);
            (!runtime.handle.is_home()).then(|| runtime.project().state_dir().to_path_buf())
        })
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
            .or_else(|| crate::host::current_application(cx));
        if let Some(application) = application {
            crate::runtime::window_sessions::update_geometry(&application, window_id, window);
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
            crate::runtime::workspace::activate_window_runtime(cx, window, &runtime);
        }
    }

    fn before_quit(&self, cx: &mut App, host_window: keyide_platform::ui::host::HostWindowId) {
        let application = Self::runtime(cx, host_window)
            .map(|runtime| runtime.read(cx).application())
            .or_else(|| crate::host::current_application(cx));
        crate::runtime::extension_host::shutdown_all(cx);
        if let Some(application) = application
            && let Err(error) = crate::runtime::window_sessions::try_persist(&application)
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
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
        host_window: keyide_platform::ui::host::HostWindowId,
    ) -> gpui_kit::Entity<crate::dialogs::DialogRuntime> {
        let service = Self::runtime(cx, host_window)
            .map(|runtime| (*runtime.read(cx).application().dialogs()).clone())
            .unwrap_or_default();
        cx.new(|cx| {
            crate::dialogs::DialogRuntime::new(
                service,
                Some(Rc::new(crate::dialogs::handle_outcome)),
                cx,
            )
        })
    }

    fn switch_folder(
        &self,
        frame: &mut crate::workbench::ide_frame::Workspace,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
    ) {
        let host_window = frame.host_window_id();
        let Some(runtime) = Self::runtime(cx, host_window) else {
            return;
        };
        let runtime_state = runtime.read(cx);
        if runtime_state.handle.is_home()
            && runtime_state.project().documents().has_unsaved_changes()
        {
            crate::notifications::warning(
                window,
                cx,
                keyide_platform::notifications::WORKSPACE_GROUP,
                "Save changes to open a project.",
            );
            return;
        }
        let application = runtime_state.application();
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
            crate::runtime::workspace::dispose_project_if_unused(cx, old_project, &runtime);
        }
        crate::runtime::window_sessions::rebind_project(
            frame.window_session_id(),
            &application,
            &project,
            window,
        );
        crate::workbench::ide_frame::home::record_recent(&application, &root);
        if let Err(err) = crate::settings::schema::save_last_folder(&application, &root) {
            keyide_platform::debug_log::error(format!("保存上次文件夹失败: {err}"));
        }
        frame.leave_home(window, cx);
        window.focus(&frame.focus_handle(), cx);
        self.restore_project_session(cx, window, host_window);
        crate::actions::state::bump(cx);
        cx.notify();
    }

    fn invoke_action(
        &self,
        frame: &mut crate::workbench::ide_frame::Workspace,
        action: crate::workbench::ide_frame::FrameAction,
        window: &mut Window,
        cx: &mut gpui_kit::Context<crate::workbench::ide_frame::Workspace>,
    ) {
        use crate::workbench::ide_frame::FrameAction;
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
                let Some(editor) = session.map(|session| session.editor()) else {
                    return;
                };
                let result =
                    editor.update(cx, |session, cx| session.undo_workspace_edit(window, cx));
                let warning = match result {
                    Ok(0) => Some("没有可撤销的工作区修改".to_owned()),
                    Ok(_) => None,
                    Err(error) => Some(error),
                };
                if let Some(message) = warning {
                    self.notify_workspace_warning(window, cx, message);
                }
                crate::actions::state::bump(cx);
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
            FrameAction::CloseProject => close_project(frame, window, cx),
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
            FrameAction::RunActive | FrameAction::DebugActive => {
                Self::launch_from_frame(frame, session.as_ref(), action, false, window, cx);
            }
            FrameAction::EditRunConfigurations => {
                crate::runtime::run::open_configuration_editor(window, cx);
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
                Self::reveal(frame, crate::panels::PanelName("run"), window, cx);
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
            FrameAction::ShowSettings => {
                crate::settings::ui::open(window, cx);
            }
            FrameAction::ToggleBreakpoint => {
                if let Some(session) = session {
                    let location = session.editor().read(cx).active_cursor_location(cx);
                    if let Some((path, line)) = location {
                        crate::panels::debug_service::toggle_breakpoint(
                            &session.debug(),
                            &path,
                            line,
                            window,
                            cx,
                        );
                    }
                }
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
            FrameAction::ShowDiff => {
                let weak = cx.weak_entity();
                let handle = window.window_handle();
                let launched = session.is_some_and(|session| {
                    session.vcs().update(cx, |vcs, cx| {
                        vcs.try_external_diff(cx, move |cx, message| {
                            let _ = handle.update(cx, |_, window, cx| {
                                let _ = weak.update(cx, |frame, cx| {
                                    Self::reveal(
                                        frame,
                                        crate::panels::PanelName("diff"),
                                        window,
                                        cx,
                                    );
                                });
                                crate::notifications::warning(
                                    window,
                                    cx,
                                    keyide_platform::notifications::VCS_GROUP,
                                    format!("无法在外部工具中显示差异：{message}"),
                                );
                            });
                        })
                    })
                });
                if !launched {
                    Self::reveal(frame, crate::panels::PanelName("diff"), window, cx);
                }
            }
            FrameAction::ShowLocalHistory => {
                let file = session.and_then(|session| {
                    session
                        .editor()
                        .read(cx)
                        .active_tab()
                        .map(|tab| tab.path().to_path_buf())
                });
                crate::host::open_local_history(cx, file, window);
            }
        }
    }
}
