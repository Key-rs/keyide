use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, AppContext as _, Pixels, Size, TaskExt as _, WindowOptions, px};
use keyide_platform::Application;
use keyide_platform::plugin::Plugin;

use crate::product::ProductProfile;
use std::path::{Path, PathBuf};

/// 窗口最小尺寸（通用工作台默认下限）。
pub(crate) const MIN_WIDTH: f32 = keyide_ui::api::workbench::ide_frame::MIN_WORKSPACE_WIDTH;
pub(crate) const MIN_HEIGHT: f32 = keyide_ui::api::workbench::ide_frame::MIN_WORKSPACE_HEIGHT;

/// 默认窗口客户区尺寸。
#[allow(dead_code)]
pub fn default_size() -> Size<Pixels> {
    keyide_ui::api::workbench::ide_frame::default_workspace_size()
}

/// 工作区窗口默认选项：启动时居中并最大化。
pub fn window_options(cx: &gpui_kit::App) -> WindowOptions {
    let mut options = keyide_ui::api::workbench::ide_frame::workspace_window_options(cx);
    options.window_min_size = Some(Size {
        width: px(MIN_WIDTH),
        height: px(MIN_HEIGHT),
    });
    options
}

fn themes_dir(data_dir: &Path) -> PathBuf {
    std::env::var_os("KEYIDE_THEMES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir.join("options").join("themes"))
}

/// 把库内浮层的顶部落点补到实测的产品标题栏高度（实现位于产品外观模块）。
#[allow(dead_code)]
pub(crate) fn sync_overlay_offsets(cx: &mut App) {
    keyide_product_idea::appearance::sync_overlay_offsets(cx);
}

/// 应用级装配：组件库初始化、平台内核、插件装载、面板注册、快捷键绑定。
#[cfg(test)]
pub fn init(cx: &mut App) {
    init_with_plugins(cx, &[]);
}

/// 测试默认配置目录：每个用例独立，避免真实配置目录的旧存档影响无头装配。
#[cfg(test)]
fn isolated_test_config_dir() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("target")
        .join("test-tmp")
        .join("app-init")
        .join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
}

/// 同 [`init`]，但额外装载一组插件（P1 假插件验收/测试入口）。
#[cfg(test)]
pub fn init_with_plugins(cx: &mut App, extra_plugins: &[&dyn Plugin]) {
    let application = bootstrap(cx, extra_plugins, isolated_test_config_dir());
    let project = application.open_project("keyide");
    install_project(cx, application, project, None, false);
}

pub(crate) enum Startup {
    Welcome,
    Restore {
        cli_folder: Option<PathBuf>,
        env_folder: Option<PathBuf>,
    },
}

/// 安装器与快捷方式使用 `--welcome`；普通启动保留显式目录和会话恢复。
pub fn launch(cx: &mut App, first_arg: Option<std::ffi::OsString>) {
    let startup = if first_arg.as_deref() == Some(std::ffi::OsStr::new("--welcome")) {
        Startup::Welcome
    } else {
        Startup::Restore {
            cli_folder: first_arg.map(PathBuf::from),
            env_folder: std::env::var_os("KEYIDE_PROJECT_DIR").map(PathBuf::from),
        }
    };
    launch_in(cx, startup, keyide_platform::paths::config_dir(), &[]);
}

/// 显式打开指定文件夹（测试/嵌入式入口；不读环境变量与上次文件夹）。
#[cfg(test)]
#[allow(dead_code)]
pub fn init_with_folder(
    cx: &mut App,
    folder: &Path,
    extra_plugins: &[&dyn Plugin],
) -> Result<(), keyide_platform::ProjectError> {
    init_with_folder_in(
        cx,
        folder,
        keyide_platform::paths::config_dir(),
        extra_plugins,
    )
}

/// 同 [`init_with_folder`]，但显式指定配置目录（测试隔离真实配置目录）。
#[cfg(test)]
pub fn init_with_folder_in(
    cx: &mut App,
    folder: &Path,
    config_dir: PathBuf,
    extra_plugins: &[&dyn Plugin],
) -> Result<(), keyide_platform::ProjectError> {
    init_with_folder_in_product(
        cx,
        folder,
        config_dir,
        crate::product::active(),
        extra_plugins,
    )
}

/// 同 [`init_with_folder_in`]，但显式指定启动产品（测试验证第二产品 `minimal` 的装配入口）。
#[cfg(test)]
pub fn init_with_folder_in_product(
    cx: &mut App,
    folder: &Path,
    config_dir: PathBuf,
    product: &'static ProductProfile,
    extra_plugins: &[&dyn Plugin],
) -> Result<(), keyide_platform::ProjectError> {
    let isolated_profile = !config_dir.starts_with(folder);
    let application = bootstrap_for(cx, product, extra_plugins, config_dir);
    let project = application.open_folder(folder)?;
    // Fixtures with a separate private profile represent the trusted workflow.
    // Fixtures that keep settings inside the checkout remain non-executable.
    if isolated_profile {
        project
            .set_trusted(true)
            .expect("trust the integration fixture");
    }
    let root = project.root().map(Path::to_path_buf);
    if let Some(root) = &root {
        remember_last_folder(&application, root);
    }
    install_project(cx, application, project, root.as_deref(), false);
    Ok(())
}

/// 同 [`launch`]，但显式给定候选来源与配置目录（测试重启恢复）。
pub(crate) fn launch_in(
    cx: &mut App,
    startup: Startup,
    config_dir: PathBuf,
    extra_plugins: &[&dyn Plugin],
) {
    let application = bootstrap(cx, extra_plugins, config_dir);
    #[cfg(not(test))]
    {
        let product_id = crate::product::active().id;
        let update_channel = application.updater().settings().channel.label();
        let reporter = keyide_platform::crash::CrashReporter::new(
            application.crash_reports_dir(),
            &application.logs(),
            &application.notifications(),
            "keyide",
        )
        .with_max_files(20)
        .with_telemetry((*application.telemetry()).clone())
        .with_metadata_source(move || {
            vec![
                ("product".to_string(), product_id.to_string()),
                ("version".to_string(), env!("CARGO_PKG_VERSION").to_string()),
                ("os".to_string(), std::env::consts::OS.to_string()),
                ("arch".to_string(), std::env::consts::ARCH.to_string()),
                ("update_channel".to_string(), update_channel.to_string()),
            ]
        });
        let _ = keyide_platform::crash::install_panic_hook(reporter);
    }
    let (resume_projects, cli_folder, env_folder) = match startup {
        Startup::Welcome => (false, None, None),
        Startup::Restore {
            cli_folder,
            env_folder,
        } => (true, cli_folder, env_folder),
    };
    let explicit = cli_folder
        .as_deref()
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| {
            env_folder
                .as_deref()
                .filter(|path| !path.as_os_str().is_empty())
        });
    let sessions = application.window_sessions();
    let saved_windows = sessions.windows();
    let active_saved = sessions.active_window();
    let mut pending: Vec<gpui_kit::Entity<keyide_ui::api::runtime::workspace::WorkspaceRuntime>> =
        Vec::new();
    let mut primary: Option<
        gpui_kit::Entity<keyide_ui::api::runtime::workspace::WorkspaceRuntime>,
    > = None;

    if let Some(path) = explicit {
        match application.open_folder(path) {
            Ok(project) => {
                let root = project.root().map(Path::to_path_buf);
                let matching = saved_windows
                    .iter()
                    .rev()
                    .find(|session| {
                        session.project_root == root || session.project_id == Some(project.id())
                    })
                    .cloned();
                let runtime = keyide_ui::api::runtime::workspace::create_runtime_for_product(
                    cx,
                    application.clone(),
                    project,
                    root.clone(),
                    true,
                    matching,
                );
                primary = Some(runtime.clone());
                pending.push(runtime);
                if let Some(root) = &root {
                    remember_last_folder(&application, root);
                }
            }
            Err(err) => {
                keyide_platform::debug_log::error(format!(
                    "无法打开文件夹 {}：{err}",
                    path.display()
                ));
            }
        }
    }

    if pending.is_empty() {
        let mut restored = Vec::new();
        for session in &saved_windows {
            let Some(root) = session.project_root.as_deref() else {
                continue;
            };
            // The shortcut normally opens Home. Only actual unsaved drafts, not a saved
            // project session on its own, may resume a project from this entry point.
            if !resume_projects && !application.project_has_recoverable_documents(root) {
                continue;
            }
            match application.open_folder(root) {
                Ok(project) => restored.push((session.clone(), project, root.to_path_buf())),
                Err(err) => {
                    keyide_platform::debug_log::error(format!(
                        "无法恢复窗口工程 {}：{err}",
                        root.display()
                    ));
                }
            }
        }
        if !restored.is_empty() {
            if let Some(active) = active_saved
                && let Some(index) = restored
                    .iter()
                    .position(|(session, _, _)| session.window_id == active)
            {
                let active_entry = restored.remove(index);
                restored.push(active_entry);
            }
            for (session, project, root) in restored {
                let is_active = Some(session.window_id) == active_saved;
                let runtime = keyide_ui::api::runtime::workspace::create_runtime_for_product(
                    cx,
                    application.clone(),
                    project,
                    Some(root),
                    true,
                    Some(session),
                );
                if is_active {
                    primary = Some(runtime.clone());
                }
                pending.push(runtime);
            }
            if primary.is_none() {
                primary = pending.last().cloned();
            }
        } else if let Some(home) = saved_windows
            .iter()
            .rev()
            .find(|saved| saved.project_id.is_none() && saved.project_root.is_none())
        {
            let home_project = application.open_project(crate::product::active().home_title);
            let runtime = keyide_ui::api::runtime::workspace::create_runtime_for_product(
                cx,
                application.clone(),
                home_project,
                None,
                true,
                Some(home.clone()),
            );
            primary = Some(runtime.clone());
            pending.push(runtime);
        }
    }

    if pending.is_empty() {
        let opened = if resume_projects {
            restore_startup_project(&application, cli_folder, env_folder)
        } else {
            None
        };
        let (project, root, restored_session) = match opened {
            Some(project) => {
                let root = project.root().map(Path::to_path_buf);
                (project, root, None)
            }
            None => {
                let title = crate::product::active().home_title;
                let id = sessions.open_home(title);
                (application.open_project(title), None, sessions.window(id))
            }
        };
        if let Some(root) = &root {
            remember_last_folder(&application, root);
        }
        let runtime = keyide_ui::api::runtime::workspace::create_runtime_for_product(
            cx,
            application.clone(),
            project,
            root,
            true,
            restored_session,
        );
        primary = Some(runtime.clone());
        pending.push(runtime);
    }

    let primary = primary.expect("启动至少产生一个窗口运行时");
    if let Some(root) = primary.read(cx).project().root().map(Path::to_path_buf) {
        remember_last_folder(&application, &root);
    }
    keyide_ui::api::runtime::workspace::install_launch_runtimes(cx, primary, pending);
    finish_install(cx);
}

/// 打开本次启动的全部待恢复窗口（生产入口 `main` 使用；测试可直接按需 open_window）。
pub fn open_startup_windows(cx: &mut gpui_kit::App) {
    let mut remaining = keyide_ui::api::runtime::workspace::pending_window_count(cx);
    if remaining == 0 {
        remaining = 1;
    }
    for _ in 0..remaining {
        gpui_kit::open_window(window_options(cx), cx, |window, cx| {
            cx.new(|cx| keyide_ui::api::workbench::ide_frame::Workspace::new_startup(window, cx))
        })
        .detach_and_log_err(cx);
    }
}

fn restore_startup_project(
    application: &Application,
    cli_folder: Option<PathBuf>,
    env_folder: Option<PathBuf>,
) -> Option<keyide_platform::Project> {
    let last_folder = match keyide_ui::api::settings::schema::load_last_folder(application) {
        Ok(value) => value,
        Err(err) => {
            keyide_platform::debug_log::error(format!("读取上次文件夹设置失败: {err}"));
            None
        }
    };
    let session_root =
        keyide_ui::api::runtime::window_sessions::saved_active_project_root(application);
    startup_candidates(cli_folder, env_folder, session_root, last_folder)
        .into_iter()
        .find_map(|candidate| match application.open_folder(&candidate) {
            Ok(project) => Some(project),
            Err(err) => {
                keyide_platform::debug_log::error(format!(
                    "无法打开文件夹 {}：{err}",
                    candidate.display()
                ));
                None
            }
        })
}

/// 启动候选目录按优先级拼接并丢弃空值。
fn startup_candidates(
    cli_folder: Option<PathBuf>,
    env_folder: Option<PathBuf>,
    session_folder: Option<PathBuf>,
    last_folder: Option<PathBuf>,
) -> Vec<PathBuf> {
    [cli_folder, env_folder, session_folder, last_folder]
        .into_iter()
        .flatten()
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

/// 把上次打开的文件夹写进应用设置（schema key `workspace.last-folder`）。
pub(crate) fn remember_last_folder(application: &Application, root: &Path) {
    if let Err(err) = keyide_ui::api::settings::schema::save_last_folder(application, root) {
        keyide_platform::debug_log::error(format!("保存上次文件夹失败: {err}"));
    }
}

fn bootstrap(cx: &mut App, extra_plugins: &[&dyn Plugin], config_dir: PathBuf) -> Application {
    bootstrap_for(cx, crate::product::active(), extra_plugins, config_dir)
}

fn bootstrap_for(
    cx: &mut App,
    profile: &'static ProductProfile,
    extra_plugins: &[&dyn Plugin],
    config_dir: PathBuf,
) -> Application {
    gpui_kit::init(cx);
    // 参照对象用的是深色主题，而 `gpui_kit::init` 固定落在 Light。
    Theme::change(ThemeMode::Dark, None, cx);
    crate::product::install(cx, profile);
    keyide_ui::api::host::root::install(cx);
    keyide_ui::api::dialogs::install(cx);
    let application = Application::with_runtime(config_dir, keyide_ui::api::runtime::runtime(cx));
    keyide_platform::debug_log::install((*application.logs()).clone());
    let runtime_manifest_report = application.extension_hosts().load_manifests_from_dir(
        &application
            .config_dir()
            .join(keyide_platform::extension_host::EXTENSIONS_DIR),
    );
    for failure in &runtime_manifest_report.failures {
        keyide_platform::debug_log::error(format!("运行时插件清单加载失败: {failure}"));
    }
    for update in &runtime_manifest_report.updates {
        let _ = application
            .logs()
            .info("extension-host", format!("运行时插件版本变化: {update}"));
    }
    if let Some(error) = application.extension_hosts().state_error() {
        keyide_platform::debug_log::error(format!("运行时插件状态恢复失败: {error}"));
    }
    keyide_ui::api::settings::schema::install_default_debug_adapter(
        keyide_product_idea::product_conventions::gdb_adapter_config(),
    );
    if let Err(error) = keyide_ui::api::settings::schema::register_schema(&application) {
        keyide_platform::debug_log::error(format!("注册设置 schema 失败: {error}"));
    }
    let legacy_locale = keyide_ui::api::settings::schema::load_appearance_settings(&application)
        .ok()
        .and_then(|settings| settings.language);
    if let Some(root) = keyide_platform::i18n::bundled_i18n_root() {
        let disabled = application.disabled_plugin_ids().unwrap_or_default();
        let report = application.i18n().bootstrap(
            application.config_dir(),
            &root,
            &disabled,
            legacy_locale.as_deref(),
            None,
        );
        for diagnostic in &report.diagnostics {
            keyide_platform::debug_log::error(format!("i18n: {diagnostic}"));
        }
    } else {
        keyide_platform::debug_log::error("找不到平台 i18n 资源目录，界面语言回退英文");
    }
    keyide_ui::api::settings::ui::operations::install(cx, &application);
    keyide_product_idea::workspace_policy::install(&application);
    keyide_ui::api::setup::declare_core_extensions(&application, profile.extension_data());
    let mut file_types = keyide_product_idea::language_pack::file_type_descriptors();
    file_types.extend(keyide_language_pack_rust::file_type_descriptors());
    let mut languages = keyide_product_idea::language_pack::language_descriptors();
    languages.extend(keyide_language_pack_rust::language_descriptors());
    keyide_language_pack_core::install_registries(&application, file_types, languages);
    if let Err(error) = keyide_language_pack_rust::install(&application) {
        keyide_platform::debug_log::error(format!("Rust 语言包注册失败: {error}"));
    }
    keyide_language_pack_ui::install_ui_provider_hooks(cx);
    keyide_ui::api::search::install_contributors(&application);
    let mut plugins: Vec<&dyn Plugin> = vec![&keyide_ui::api::panels::editor::CorePlugin];
    plugins.extend_from_slice(profile.plugins);
    plugins.extend_from_slice(extra_plugins);
    let report = application.load_plugins(&plugins);
    for failure in report.failures {
        keyide_platform::debug_log::error_with_fields(
            "插件装载失败",
            [
                ("product", profile.id),
                ("plugin", failure.plugin.0),
                ("message", failure.message.as_str()),
            ],
        );
    }
    if profile.id == keyide_product_idea::ID
        && let Err(error) = keyide_product_idea::placeholders::install(&application)
    {
        keyide_platform::debug_log::error(format!("产品占位工具窗注册失败: {error}"));
    }
    for failure in keyide_platform::notifications::apply_contributions(&application) {
        keyide_platform::debug_log::error(format!("通知贡献装载失败: {failure}"));
    }
    for failure in keyide_platform::contribution::materialize_extension_points(&application) {
        keyide_platform::debug_log::error(format!("声明式贡献投影失败: {failure}"));
    }
    for failure in application
        .extension_hosts()
        .materialize_static_contributions(&application)
    {
        keyide_platform::debug_log::error(failure);
    }
    for failure in keyide_ui::api::actions::keymap::install_application_keymap(&application) {
        keyide_platform::debug_log::error(format!("键位方案装载失败: {failure}"));
    }
    let themes = themes_dir(application.config_dir());
    for failure in keyide_product_idea::appearance::install(&application, &themes, cx) {
        keyide_platform::debug_log::error(format!("外观装载失败，该项已退回默认值: {failure}"));
    }
    let (registry, registry_failures) =
        keyide_ui::api::tool_windows::registry::Registry::from_extensions(&application);
    for failure in registry_failures {
        keyide_platform::debug_log::error(format!("插件注册失败，该面板未加入: {failure}"));
    }
    cx.set_global(registry);
    application
}

#[cfg(test)]
fn install_project(
    cx: &mut App,
    application: Application,
    project: keyide_platform::Project,
    root_to_scan: Option<&Path>,
    lsp_enabled: bool,
) {
    let root = root_to_scan
        .map(Path::to_path_buf)
        .or_else(|| project.root().map(Path::to_path_buf));
    let runtime = keyide_ui::api::runtime::workspace::create_runtime_for_product(
        cx,
        application,
        project,
        root,
        lsp_enabled,
        None,
    );
    keyide_ui::api::runtime::workspace::install_launch_runtimes(cx, runtime.clone(), vec![runtime]);
    finish_install(cx);
}

/// 装配完成后的全局表：面板注册、动作表、键位表并激活应用（实现在通用启动装配模块）。
fn finish_install(cx: &mut App) {
    keyide_ui::api::setup::finish_install(cx);
}

/// 产品诊断包：在平台诊断状态上补充真实停靠布局摘要（供导出/测试/诊断动作使用）。
#[allow(dead_code)]
pub(crate) fn diagnostic_bundle(
    cx: &App,
) -> Option<keyide_platform::diagnostics::DiagnosticBundle> {
    let application = keyide_ui::api::host::current_application(cx)?;
    let layout_window_id = keyide_ui::api::runtime::workspace::active_runtime(cx)
        .and_then(|runtime| runtime.read(cx).handle.host_window_id());
    let layout_entries = layout_window_id
        .map(|window_id| {
            keyide_ui::api::tool_windows::dock::layout_state::saved_snapshot_for(window_id, cx)
        })
        .unwrap_or_default();
    let disabled_runtime_plugins: std::collections::BTreeSet<String> = application
        .disabled_plugin_ids()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let runtime_plugins = application
        .extension_hosts()
        .diagnostic_snapshot_with_application(&application, &disabled_runtime_plugins);
    let layout = serde_json::to_value(layout_entries)
        .unwrap_or_else(|_| serde_json::Value::Array(Vec::new()));
    Some(
        application
            .diagnostic_bundle()
            .with_state_field("layout", layout)
            .with_state_field("runtime_plugins", runtime_plugins),
    )
}

#[allow(dead_code)]
pub(crate) fn export_diagnostics(
    cx: &App,
    directory: &Path,
) -> Option<Result<keyide_platform::DiagnosticFiles, keyide_platform::DiagnosticError>> {
    Some(diagnostic_bundle(cx)?.write_to_dir(directory))
}

#[cfg(test)]
#[path = "tests/app_tests.rs"]
mod tests;
