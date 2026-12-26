use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use gpui_kit::TaskExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, ParentElement as _, PathPromptOptions, SharedString,
    Styled as _, Subscription, Window, div, px,
};
use keyide_platform::application::Application;
use keyide_platform::notifications::WORKSPACE_GROUP;
use keyide_platform::settings::SettingsError;
use keyide_platform::tasks::CancelToken;
use keyide_platform::vcs::{VcsProvider, providers};
use keyide_platform::vfs::{LocalFileSystem, VfsError};

use super::super::Workspace;
use crate::chrome::title_bar::TitleBarProjectEntry;
use crate::runtime::window as window_runtime;
use crate::runtime::workspace as workspace_runtime;

const RECENT_PROJECTS_KEY: &str = "recent-projects";
const RECENT_PROJECT_LIMIT: usize = 20;

pub(in crate::workbench::ide_frame) struct RecentProject {
    pub path: PathBuf,
    pub name: SharedString,
    pub branch: Option<SharedString>,
    searchable_path: String,
}

impl RecentProject {
    fn new(path: PathBuf, providers: &[Arc<dyn VcsProvider>]) -> Self {
        let display_path = path.to_string_lossy();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_else(|| display_path.clone())
            .into_owned()
            .into();
        let searchable_path = display_path.to_lowercase();
        let branch = providers
            .iter()
            .find_map(|provider| provider.current_branch(&path))
            .map(SharedString::from);
        Self {
            path,
            name,
            branch,
            searchable_path,
        }
    }
}

pub(in crate::workbench::ide_frame) struct HomeProjects {
    pub search: Entity<InputState>,
    application: Option<Application>,
    recent: Vec<RecentProject>,
    _search_subscription: Subscription,
}

impl HomeProjects {
    pub fn new(
        application: Option<&Application>,
        last: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let paths = if let Some(application) = application {
            match load_paths(application, last.as_deref()) {
                Ok(paths) => paths,
                Err(error) => {
                    crate::host::log_warn(cx, format!("读取最近项目失败：{error}"));
                    last.into_iter().collect()
                }
            }
        } else {
            last.into_iter().collect()
        };
        let search_placeholder = application
            .and_then(|application| {
                application.i18n().text_in_bundle(
                    Some("messages.IdeBundle"),
                    "welcome.screen.search.projects.empty.text",
                )
            })
            .unwrap_or_else(|| "Search projects".to_string());
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(search_placeholder));
        let search_subscription =
            cx.subscribe_in(&search, window, |frame, _, event, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    let path = frame
                        .home
                        .as_ref()
                        .and_then(|home| home.projects.matching(cx).next())
                        .map(|project| project.path.clone());
                    if let Some(path) = path {
                        frame.switch_folder(&path, window, cx);
                    }
                }
                _ => {}
            });
        Self {
            search,
            application: application.cloned(),
            recent: recent_projects(application, paths),
            _search_subscription: search_subscription,
        }
    }

    pub fn matching<'a>(&'a self, cx: &App) -> impl Iterator<Item = &'a RecentProject> + use<'a> {
        let query = self.search.read(cx).value().trim().to_lowercase();
        self.recent
            .iter()
            .filter(move |project| project.searchable_path.contains(&query))
    }
}

fn recent_projects(application: Option<&Application>, paths: Vec<PathBuf>) -> Vec<RecentProject> {
    let providers = application.map(providers).unwrap_or_default();
    paths
        .into_iter()
        .map(|path| RecentProject::new(path, &providers))
        .collect()
}

fn load_paths(
    application: &Application,
    last: Option<&Path>,
) -> Result<Vec<PathBuf>, SettingsError> {
    if let Some(paths) = application.settings().load_json(RECENT_PROJECTS_KEY)? {
        // An explicitly empty list must not revive the legacy last folder.
        return Ok(paths);
    }
    let last = match last {
        Some(path) => Some(path.to_path_buf()),
        None => crate::settings::schema::load_last_folder(application)?,
    };
    Ok(last.into_iter().collect())
}

fn save_paths(application: &Application, paths: &[PathBuf]) -> Result<(), SettingsError> {
    application
        .settings()
        .save_json(RECENT_PROJECTS_KEY, &paths)
}

pub(crate) fn record_recent(application: &Application, path: &Path) {
    let result = load_paths(application, None).and_then(|mut paths| {
        paths.retain(|recent| recent != path);
        paths.truncate(RECENT_PROJECT_LIMIT - 1);
        paths.insert(0, path.to_path_buf());
        save_paths(application, &paths)
    });
    if let Err(error) = result {
        keyide_platform::debug_log::warn(format!("保存最近项目失败：{error}"));
    }
}

pub(crate) fn recent_project_entries(
    application: Option<&Application>,
    last: Option<&Path>,
    exclude: &[PathBuf],
) -> Vec<TitleBarProjectEntry> {
    let paths = match application {
        Some(application) => load_paths(application, last).unwrap_or_default(),
        None => last.map(Path::to_path_buf).into_iter().collect(),
    };
    let providers = application.map(providers).unwrap_or_default();
    paths
        .into_iter()
        .filter(|path| !exclude.contains(path))
        .map(|path| menu_entry(path, &providers, "recent-project"))
        .collect()
}

pub(crate) fn open_project_entry(application: &Application, path: &Path) -> TitleBarProjectEntry {
    menu_entry(path.to_path_buf(), &providers(application), "open-project")
}

fn menu_entry(
    path: PathBuf,
    providers: &[Arc<dyn VcsProvider>],
    prefix: &str,
) -> TitleBarProjectEntry {
    let project = RecentProject::new(path, providers);
    let display = project.path.to_string_lossy().into_owned();
    TitleBarProjectEntry::new(
        format!("{prefix}:{display}"),
        project.name.to_string(),
        display,
        project.branch.map(|branch| branch.to_string()),
    )
}

fn default_parent_for(application: Option<&Application>) -> Option<PathBuf> {
    let paths = application
        .and_then(|application| load_paths(application, None).ok())
        .unwrap_or_default();
    paths
        .into_iter()
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .find(|parent| parent.is_absolute() && parent.is_dir())
        .or_else(|| std::env::current_dir().ok())
}

pub(crate) fn focus_project_window(cx: &mut gpui_kit::App, path: &Path) -> bool {
    let Some(runtime) = workspace_runtime::runtimes(cx).into_iter().find(|runtime| {
        let runtime = runtime.read(cx);
        !runtime.handle.is_home() && runtime.project().root() == Some(path)
    }) else {
        return false;
    };
    let Some(handle) = window_runtime::window_for_runtime(cx, &runtime) else {
        return false;
    };
    let _ = handle.update(cx, |_, window, _| window.activate_window());
    true
}

pub(crate) fn focus_home_window(cx: &mut gpui_kit::App) -> bool {
    let Some(runtime) = workspace_runtime::runtimes(cx)
        .into_iter()
        .find(|runtime| runtime.read(cx).handle.is_home())
    else {
        return false;
    };
    let Some(handle) = window_runtime::window_for_runtime(cx, &runtime) else {
        return false;
    };
    let _ = handle.update(cx, |_, window, _| window.activate_window());
    true
}

pub(crate) fn open_home_window(cx: &mut gpui_kit::App) -> bool {
    if focus_home_window(cx) {
        return true;
    }
    let Some(application) = crate::host::host_application(cx) else {
        return false;
    };
    let title = crate::host::current_product_brand(cx)
        .map(|brand| brand.home_title)
        .unwrap_or_else(|| "Home".to_string());
    let project = application.open_project(&title);
    let session = application.window_sessions().open_home(&title);
    let session = application.window_sessions().window(session);
    let runtime = workspace_runtime::create_runtime_for_product(
        cx,
        application.clone(),
        project,
        None,
        true,
        session,
    );
    workspace_runtime::queue_pending_runtime(cx, runtime);
    open_workspace_window(cx)
}

pub(crate) fn open_project_in_new_window(cx: &mut gpui_kit::App, path: &Path) -> bool {
    if focus_project_window(cx, path) {
        return true;
    }
    let Some(application) = crate::host::host_application(cx) else {
        return false;
    };
    let project = match application.open_folder(path) {
        Ok(project) => project,
        Err(error) => {
            keyide_platform::debug_log::error(format!("打开项目窗口失败：{error}"));
            return false;
        }
    };
    let Some(root) = project.root().map(Path::to_path_buf) else {
        return false;
    };
    record_recent(&application, &root);
    if let Err(error) = crate::settings::schema::save_last_folder(&application, &root) {
        keyide_platform::debug_log::error(format!("保存上次文件夹失败：{error}"));
    }
    let session = application.window_sessions().open_window(&project, None);
    let session = application.window_sessions().window(session);
    let runtime = workspace_runtime::create_runtime_for_product(
        cx,
        application.clone(),
        project,
        Some(root),
        true,
        session,
    );
    workspace_runtime::queue_pending_runtime(cx, runtime);
    open_workspace_window(cx)
}

fn open_workspace_window(cx: &mut gpui_kit::App) -> bool {
    gpui_kit::open_window(
        crate::workbench::ide_frame::workspace_window_options(cx),
        cx,
        |window, cx| cx.new(|cx| Workspace::new_startup(window, cx)),
    )
    .detach_and_log_err(cx);
    true
}

pub fn remove_recent(frame: &mut Workspace, path: &Path, cx: &mut Context<Workspace>) {
    let Some(home) = frame.home.as_mut() else {
        return;
    };
    let projects = &mut home.projects;
    if let Some(application) = &projects.application {
        let result = load_paths(application, None).and_then(|mut paths| {
            paths.retain(|recent| recent != path);
            save_paths(application, &paths)?;
            Ok(paths)
        });
        match result {
            Ok(paths) => projects.recent = recent_projects(Some(application), paths),
            Err(error) => {
                crate::host::log_warn(cx, format!("移除最近项目失败：{error}"));
                return;
            }
        }
    } else {
        projects.recent.retain(|project| project.path != path);
    }
    cx.notify();
}

pub(crate) fn new_project(frame: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    open_project_dialog(frame, ProjectAction::Create, window, cx);
}

pub(crate) fn clone_repository(
    frame: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(provider) = crate::host::host_application(cx).and_then(|application| {
        providers(&application)
            .into_iter()
            .find(|provider| provider.supports_clone())
    }) else {
        warn(window, cx, "没有已启用的版本控制插件支持克隆仓库。");
        return;
    };
    open_project_dialog(frame, ProjectAction::Clone(provider), window, cx);
}

#[derive(Clone)]
enum ProjectAction {
    Create,
    Clone(Arc<dyn VcsProvider>),
}

impl ProjectAction {
    fn request(
        &self,
        source: &str,
        location: &str,
        default_parent: Option<&Path>,
    ) -> Result<ProjectRequest, &'static str> {
        match self {
            Self::Create => {
                if !valid_project_name(source) {
                    return Err("请输入有效的项目名称；名称不能包含目录分隔符或非法文件名字符。");
                }
                let parent = resolve_location(location, default_parent)?;
                Ok(ProjectRequest {
                    destination: parent.join(source),
                    clone: None,
                })
            }
            Self::Clone(provider) => {
                if source.is_empty() || source.chars().any(char::is_control) {
                    return Err("请输入有效的仓库 URL 或本地仓库路径。");
                }
                let destination = if location.is_empty() {
                    let parent = resolve_location(location, default_parent)?;
                    parent.join(repository_name(provider.as_ref(), source)?)
                } else {
                    resolve_location(location, default_parent)?
                };
                if !destination
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(valid_project_name)
                {
                    return Err("请输入带有有效目录名的克隆目标路径。");
                }
                Ok(ProjectRequest {
                    destination,
                    clone: Some((provider.clone(), source.to_owned())),
                })
            }
        }
    }
}

fn resolve_location(text: &str, default_parent: Option<&Path>) -> Result<PathBuf, &'static str> {
    if text.is_empty() {
        return default_parent
            .map(Path::to_path_buf)
            .ok_or("请选择项目位置或输入完整路径。");
    }
    let path = Path::new(text);
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    if path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_))) {
        return Err("请输入完整的绝对路径。");
    }
    default_parent
        .map(|parent| parent.join(path))
        .ok_or("请输入完整的绝对路径。")
}

fn valid_project_name(name: &str) -> bool {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return false;
    }
    #[cfg(windows)]
    {
        if name.ends_with(['.', ' ']) || name.contains(['<', '>', ':', '"', '|', '?', '*']) {
            return false;
        }
        let stem = name
            .split_once('.')
            .map_or(name, |(stem, _)| stem)
            .trim_end();
        let stem = stem.to_ascii_uppercase();
        let device_number = stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"));
        if matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || device_number.is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        }) {
            return false;
        }
    }
    true
}

fn repository_name<'a>(
    provider: &dyn VcsProvider,
    source: &'a str,
) -> Result<&'a str, &'static str> {
    provider
        .clone_directory_name(source)
        .filter(|name| valid_project_name(name))
        .ok_or("无法从仓库地址推断目录名，请输入完整的克隆目标路径。")
}

struct ProjectRequest {
    destination: PathBuf,
    clone: Option<(Arc<dyn VcsProvider>, String)>,
}

impl ProjectRequest {
    fn run(self, cancel: &CancelToken) -> Result<PathBuf, String> {
        if cancel.is_cancelled() {
            return Err("项目操作已取消。".to_string());
        }
        if let Some((provider, source)) = self.clone {
            provider
                .clone_repository(&source, &self.destination, cancel)
                .map_err(|error| error.to_string())?;
        } else {
            let fs = LocalFileSystem::new();
            if !self
                .destination
                .parent()
                .is_some_and(|path| fs.is_dir(path))
            {
                return Err(format!(
                    "目标的父目录不存在：{}",
                    self.destination.display()
                ));
            }
            match fs.metadata(&self.destination) {
                Ok(_) => return Err(format!("目标已存在：{}", self.destination.display())),
                Err(VfsError::NotFound { .. }) => {}
                Err(error) => return Err(error.to_string()),
            }
            fs.create_dir(&self.destination)
                .map_err(|error| error.to_string())?;
        }
        Ok(self.destination)
    }
}

fn open_project_dialog(
    frame: &mut Workspace,
    action: ProjectAction,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let application = crate::host::host_application(cx);
    if frame.project_operation.is_some() {
        warn(window, cx, "正在准备另一个项目，请稍候。");
        return;
    }
    let default_parent = default_parent_for(application.as_ref());
    let workspace = cx.entity().downgrade();
    let (title, confirm, source_label, location_label) = match &action {
        ProjectAction::Create => ("新建项目", "创建", "名称", "父目录"),
        ProjectAction::Clone(_) => ("克隆仓库", "克隆", "仓库 URL", "目标目录"),
    };
    let source = cx.new(|cx| InputState::new(window, cx).placeholder(source_label));
    let location = cx.new(|cx| {
        let input = InputState::new(window, cx);
        match (&action, &default_parent) {
            (ProjectAction::Create, Some(parent)) => {
                input.default_value(parent.to_string_lossy().into_owned())
            }
            (ProjectAction::Clone(_), Some(parent)) => {
                input.placeholder(format!("留空将克隆到 {} 下", parent.display()))
            }
            _ => input.placeholder("请选择目录或输入完整路径"),
        }
    });
    let focus = source.clone();
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let browse_source = source.clone();
        let browse_location = location.clone();
        let browse_action = action.clone();
        let browse =
            Button::new("home-project-browse")
                .label("浏览…")
                .on_click(move |_, window, cx| {
                    let suffix = match &browse_action {
                        ProjectAction::Create => None,
                        ProjectAction::Clone(provider) => {
                            let value = browse_source.read(cx).value();
                            match repository_name(provider.as_ref(), value.trim()) {
                                Ok(name) => Some(name.to_owned()),
                                Err(error) => {
                                    warn(window, cx, error);
                                    return;
                                }
                            }
                        }
                    };
                    browse_parent(browse_location.clone(), suffix, window, cx);
                });
        let source_input = Input::new(&source)
            .id("home-project-source")
            .aria_label(source_label);
        let location_input = Input::new(&location)
            .id("home-project-location")
            .aria_label(location_label)
            .flex_1()
            .min_w_0();
        let form = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(source_label)
            .child(source_input)
            .child(location_label)
            .child(div().flex().gap_2().child(location_input).child(browse));
        let source = source.clone();
        let location = location.clone();
        let default_parent = default_parent.clone();
        let workspace = workspace.clone();
        let action = action.clone();
        dialog
            .w(px(520.))
            .title(title)
            .confirm()
            .ok_text(confirm)
            .cancel_text("取消")
            .child(form)
            .on_ok(move |_, window, cx| {
                let source = source.read(cx).value();
                let location = location.read(cx).value();
                let request =
                    match action.request(source.trim(), location.trim(), default_parent.as_deref())
                    {
                        Ok(request) => request,
                        Err(error) => {
                            warn(window, cx, error);
                            return false;
                        }
                    };
                workspace
                    .update(cx, |frame, cx| {
                        start_operation(frame, request, title, window, cx)
                    })
                    .unwrap_or(true)
            })
    });
    window.defer(cx, move |window, cx| {
        focus.update(cx, |input, cx| input.focus(window, cx));
    });
}

fn start_operation(
    frame: &mut Workspace,
    request: ProjectRequest,
    title: &'static str,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> bool {
    if frame.project_operation.is_some() {
        warn(window, cx, "正在准备另一个项目，请稍候。");
        return false;
    }
    let cancel = CancelToken::new();
    frame.project_operation = Some(cancel.clone());
    if request.clone.is_some() {
        crate::notifications::info(window, cx, WORKSPACE_GROUP, "正在克隆仓库…");
    }
    let task = cx
        .background_executor()
        .spawn(async move { request.run(&cancel) });
    cx.spawn_in(window, async move |this, cx| {
        let result = task.await;
        let _ = this.update_in(cx, |frame, window, cx| {
            frame.project_operation = None;
            match result {
                Ok(path) => {
                    if frame.home.is_some() {
                        frame.switch_folder(&path, window, cx);
                    } else if !open_project_in_new_window(cx, &path) {
                        warn(window, cx, format!("{title}失败：无法打开新窗口"));
                    }
                }
                Err(error) => warn(window, cx, format!("{title}失败：{error}")),
            }
        });
    })
    .detach();
    true
}

fn browse_parent(
    location: Entity<InputState>,
    suffix: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let receiver = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("选择父目录".into()),
    });
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let result = receiver.await;
        let _ = cx.update_window(handle, |_, window, cx| match result {
            Ok(Ok(Some(paths))) => {
                if let Some(mut path) = paths.into_iter().next() {
                    if let Some(suffix) = suffix {
                        path.push(suffix);
                    }
                    location.update(cx, |input, cx| {
                        input.set_value(path.to_string_lossy().into_owned(), window, cx);
                    });
                }
            }
            Ok(Err(error)) => warn(window, cx, format!("无法打开目录选择器：{error}")),
            _ => {}
        });
    })
    .detach();
}

fn warn(window: &mut Window, cx: &mut App, message: impl Into<String>) {
    crate::notifications::warning(window, cx, WORKSPACE_GROUP, message);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    struct TempConfig(PathBuf);

    impl TempConfig {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("keyide-home-recent-{}-{stamp}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempConfig {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn recent_projects_migrate_deduplicate_and_do_not_restore_an_empty_list() {
        let temp = TempConfig::new();
        let application = Application::new(temp.0.clone());
        let legacy = temp.0.join("legacy");
        let other = temp.0.join("other");
        crate::settings::schema::save_last_folder(&application, &legacy).unwrap();
        record_recent(&application, &other);
        record_recent(&application, &legacy);
        assert_eq!(
            load_paths(&application, None).unwrap(),
            [legacy.clone(), other]
        );
        save_paths(&application, &[]).unwrap();
        assert!(load_paths(&application, Some(&legacy)).unwrap().is_empty());
    }

    #[test]
    fn creation_rejects_traversal_in_a_project_name() {
        let parent = std::env::temp_dir();
        assert!(
            ProjectAction::Create
                .request("../outside", "", Some(&parent))
                .is_err()
        );
        assert!(
            ProjectAction::Create
                .request(r"other\outside", "", Some(&parent))
                .is_err()
        );
        let request = ProjectAction::Create
            .request("child", "", Some(&parent))
            .unwrap();
        assert_eq!(request.destination, parent.join("child"));
    }
}
