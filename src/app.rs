use gpui_kit::component::TitleBar;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{
    App, AppContext as _, Pixels, ReadGlobal as _, Size, TaskExt as _, WindowOptions, px,
};
use keyide_platform::Application;
use keyide_platform::plugin::{Plugin, PluginId};

use crate::action;
use crate::dock::panels;
use crate::plugin;
use crate::product::ProductProfile;
use std::path::{Path, PathBuf};

/// 窗口最小尺寸。IDEA 这边**没有可抄的常量**：整层 `openapi/wm` 里找不到任何
/// `setMinimumSize`/`MINIMUM_*`，IDE 窗口的下限是各组件最小尺寸算出来的自然结果，不是声明值。
/// 所以取宿主框架自家同类窗口的数——Zed 的主项目窗口（同样是自绘标题栏的 gpui 窗口）
/// 用的就是 360×240（`Zed/crates/zed/src/zed.rs:412-415`），比"看着差不多"的 900×560 有出处。
pub(crate) const MIN_WIDTH: f32 = 360.;
pub(crate) const MIN_HEIGHT: f32 = 240.;

/// 默认窗口尺寸，取用户当下那个 IDEA 窗口的**客户区**实测值。
///
/// 为什么不是 `WindowOptions` 里的字段：Windows 侧建窗走的是
/// `CreateWindowExW(..., CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, ...)`
/// （`gpui_platform_windows-0.3.0/src/window.rs:558-566`），`window_bounds` 只在往外**报**尺寸时被读，
/// 传进去不影响初值；给了也是死配置。所以这个尺寸只能在窗口建好之后用 `Window::resize` 落，
/// 调用点在 `Workspace::new`。
/// 首帧该把窗口设成多大，同时是停靠区算尺寸时用的那份内容尺寸。
#[allow(dead_code)]
pub fn default_size() -> Size<Pixels> {
    keyide_ui::workbench::ide_frame::default_workspace_size()
}

/// 主题目录：环境变量优先，没给就沿用 gpui-kit 自己的默认相对路径。
/// 不硬编码安装位置，这样开发态和打包态都能各自指一份（CONVENTIONS §1）。
pub(crate) fn themes_dir() -> PathBuf {
    std::env::var_os("KEYIDE_THEMES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("themes"))
}

/// 把库内浮层的顶部落点补到实测的标题栏高度。
///
/// gpui-kit 在四处按自己的 `TITLE_BAR_HEIGHT = 34` 算落点：通知气泡的顶部边距
/// （`notification.rs`）、抽屉的顶部留白（`sheet.rs`）、模态框点击关闭的 y 阈值
/// （`dialog.rs`）、inspector 的条高。前两个是 `Theme` 上的公开字段，补**差值**就能对齐——
/// 写死数值等于把库内部的 34 与 16 抄进本项目，换主题动高度时就得再来改一次。
/// 后两个在库内部，动不了；差 9 像素的实际影响是"点标题栏下沿会不会关掉模态框"，
/// 记进 PLAN §4，等真做模态框时再定。
#[derive(Default)]
struct OverlayOffsetsBaseline {
    notification_margins_top: Option<Pixels>,
    sheet_margin_top: Option<Pixels>,
}

impl gpui_kit::Global for OverlayOffsetsBaseline {}

pub(crate) fn sync_overlay_offsets(cx: &mut App) {
    let delta = f32::from(crate::theme::chrome(cx).title_bar_height)
        - f32::from(gpui_kit::component::TITLE_BAR_HEIGHT);
    if cx.try_global::<OverlayOffsetsBaseline>().is_none() {
        let theme = Theme::global(cx);
        cx.set_global(OverlayOffsetsBaseline {
            notification_margins_top: Some(theme.notification.margins.top),
            sheet_margin_top: Some(theme.sheet.margin_top),
        });
    }
    let baseline = cx.global::<OverlayOffsetsBaseline>();
    let notification_top = baseline.notification_margins_top.unwrap_or(px(0.));
    let sheet_top = baseline.sheet_margin_top.unwrap_or(px(0.));
    Theme::update(cx, |theme| {
        theme.notification.margins.top = px(f32::from(notification_top) + delta);
        theme.sheet.margin_top = px(f32::from(sheet_top) + delta);
    });
}

/// 应用级装配：组件库初始化、平台内核、插件装载、面板注册、快捷键绑定。
///
/// 窗口内容属于 `Workspace`，这里只管"打开窗口之前必须先存在的东西"。无参入口保持
/// rootless `keyide` 工程给测试用；生产入口走 [`launch`]，测试打开真实文件夹走
/// [`init_with_folder`]。
#[cfg(test)]
pub fn init(cx: &mut App) {
    init_with_plugins(cx, &[]);
}

/// 测试默认配置目录：每个用例独立，避免真实 `%APPDATA%/keyide` 的旧存档影响无头装配。
#[cfg(test)]
fn isolated_test_config_dir() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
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

/// 生产入口：按 CLI 目录 > `KEYIDE_PROJECT_DIR` > 上次文件夹 > 当前目录选择初始文件夹。
pub fn launch(cx: &mut App, cli_folder: Option<PathBuf>) {
    let config_dir = keyide_platform::paths::config_dir();
    let env_folder = std::env::var_os("KEYIDE_PROJECT_DIR").map(PathBuf::from);
    launch_in(cx, cli_folder, env_folder, config_dir, &[]);
}

/// 显式打开指定文件夹（测试/嵌入式入口；不读环境变量与上次文件夹）。
#[cfg(test)]
#[allow(dead_code)] // P2 测试入口；用例走 init_with_folder_in 以隔离真实配置目录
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

/// 同 [`init_with_folder`]，但显式指定配置目录（测试隔离真实 `%APPDATA%`）。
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
    let application = bootstrap_for(cx, product, extra_plugins, config_dir);
    let project = application.open_folder(folder)?;
    let root = project.root().map(Path::to_path_buf);
    if let Some(root) = &root {
        remember_last_folder(&application, root);
    }
    install_project(cx, application, project, root.as_deref(), false);
    Ok(())
}

/// 同 [`launch`]，但显式给定候选来源与配置目录（测试重启恢复）。
pub fn launch_in(
    cx: &mut App,
    cli_folder: Option<PathBuf>,
    env_folder: Option<PathBuf>,
    config_dir: PathBuf,
    extra_plugins: &[&dyn Plugin],
) {
    let application = bootstrap(cx, extra_plugins, config_dir);
    #[cfg(not(test))]
    {
        let product_id = crate::product::active().id;
        let update_channel = application.updater().settings().channel.label();
        let reporter = keyide_platform::crash::CrashReporter::new(
            application.config_dir().join("crashes"),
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
    let explicit = cli_folder
        .clone()
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| {
            env_folder
                .clone()
                .filter(|path| !path.as_os_str().is_empty())
        });
    let sessions = application.window_sessions();
    let saved_windows = sessions.windows();
    let active_saved = sessions.active_window();
    let mut pending: Vec<gpui_kit::Entity<crate::workspace_runtime::WorkspaceRuntime>> = Vec::new();
    let mut primary: Option<gpui_kit::Entity<crate::workspace_runtime::WorkspaceRuntime>> = None;

    // CLI/env 显式指定工程：只打开该工程（若匹配已保存窗口则沿用其逻辑窗口 id/几何）。
    if let Some(path) = explicit {
        match application.open_folder(&path) {
            Ok(project) => {
                let root = project.root().map(Path::to_path_buf);
                let matching = saved_windows
                    .iter()
                    .rev()
                    .find(|session| {
                        session.project_root == root || session.project_id == Some(project.id())
                    })
                    .cloned();
                let runtime = crate::workspace_runtime::create_runtime(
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

    // 无显式工程：按已保存窗口会话逐条恢复多工程多窗口（活动窗口最后打开）。
    if pending.is_empty() {
        let mut restored = Vec::new();
        for session in &saved_windows {
            let Some(root) = session.project_root.clone() else {
                continue;
            };
            match application.open_folder(&root) {
                Ok(project) => restored.push((session.clone(), project, root)),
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
                let runtime = crate::workspace_runtime::create_runtime(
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
        }
    }

    // 无保存会话（或全部失效）：沿用 CLI > env > last-folder > cwd 候选链。
    if pending.is_empty() {
        let last_folder = match crate::settings_schema::load_last_folder(&application) {
            Ok(value) => value,
            Err(err) => {
                keyide_platform::debug_log::error(format!("读取上次文件夹设置失败: {err}"));
                None
            }
        };
        let session_root =
            keyide_ui::runtime::window_sessions::saved_active_project_root(&application);
        let cwd = std::env::current_dir().ok();
        let candidates = startup_candidates(cli_folder, env_folder, session_root, last_folder, cwd);
        let mut opened = None;
        for candidate in candidates {
            match application.open_folder(&candidate) {
                Ok(project) => {
                    opened = Some(project);
                    break;
                }
                Err(err) => {
                    keyide_platform::debug_log::error(format!(
                        "无法打开文件夹 {}：{err}",
                        candidate.display()
                    ));
                }
            }
        }
        let (project, root) = match opened {
            Some(project) => {
                let root = project.root().map(Path::to_path_buf);
                (project, root)
            }
            None => (application.open_project("keyide"), None),
        };
        if let Some(root) = &root {
            remember_last_folder(&application, root);
        }
        let runtime = crate::workspace_runtime::create_runtime(
            cx,
            application.clone(),
            project,
            root,
            true,
            None,
        );
        primary = Some(runtime.clone());
        pending.push(runtime);
    }

    let primary = primary.expect("启动至少产生一个窗口运行时");
    if let Some(root) = primary.read(cx).project().root().map(Path::to_path_buf) {
        remember_last_folder(&application, &root);
    }
    crate::workspace_runtime::install_launch_runtimes(cx, primary, pending);
    finish_install(cx);
}

/// 打开本次启动的全部待恢复窗口（生产入口 `main` 使用；测试可直接按需 open_window）。
pub fn open_startup_windows(cx: &mut gpui_kit::App) {
    let mut remaining = crate::workspace_runtime::pending_window_count(cx);
    if remaining == 0 {
        remaining = 1;
    }
    for _ in 0..remaining {
        gpui_kit::open_window(window_options(), cx, |window, cx| {
            cx.new(|cx| crate::workspace::Workspace::new(window, cx))
        })
        .detach_and_log_err(cx);
    }
}

/// 启动候选目录按优先级拼接并丢弃空值。
fn startup_candidates(
    cli_folder: Option<PathBuf>,
    env_folder: Option<PathBuf>,
    session_folder: Option<PathBuf>,
    last_folder: Option<PathBuf>,
    cwd: Option<PathBuf>,
) -> Vec<PathBuf> {
    [cli_folder, env_folder, session_folder, last_folder, cwd]
        .into_iter()
        .flatten()
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

/// 把上次打开的文件夹写进应用设置（schema key `workspace.last-folder`）。
pub(crate) fn remember_last_folder(application: &Application, root: &Path) {
    if let Err(err) = crate::settings_schema::save_last_folder(application, root) {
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
    // 参照对象用的是深色主题（ManyIslandsDark），而 `gpui_kit::init` 固定落在 Light。
    Theme::change(ThemeMode::Dark, None, cx);
    // 外观安装（主题/图标/i18n/持久化外观设置）在插件装载之后执行：
    // 它需要 APP 扩展点里的主题包/图标包/消息包，且必须在打开首窗之前完成。
    // 平台内核（P1）：建 Application，声明产品侧扩展点，装载内置 + 额外插件，再投影出旧的
    // `plugin::Registry` 全局给竖条/停靠/动作继续读。失败只记账并出声，不打断启动。
    // 产品边界：安装活动产品描述符（标题栏读取 logo/Home 标题），再按该产品的插件表装载；
    // 核心编辑区、命令面板、设置页、动作/键位与通知仍是产品核心共享能力。
    crate::product::install(cx, profile);
    crate::host::install(cx);
    keyide_ui::dialogs::install(cx);
    let application = Application::with_runtime(config_dir, keyide_ui::runtime::runtime(cx));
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
    if let Err(error) = crate::settings_schema::register(&application) {
        keyide_platform::debug_log::error(format!("注册产品设置 schema 失败: {error}"));
    }
    crate::operations::install(&application);
    crate::workspace_policy::install(&application);
    declare_core_extensions(&application, profile);
    crate::language_pack::install(&application);
    crate::search_everywhere::install_contributors(&application);
    let mut plugins: Vec<&dyn Plugin> = profile.plugins.to_vec();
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
    for failure in action::keymap::install_application_keymap(&application) {
        keyide_platform::debug_log::error(format!("键位方案装载失败: {failure}"));
    }
    for failure in crate::appearance::install(&application, &themes_dir(), cx) {
        keyide_platform::debug_log::error(format!("外观装载失败，该项已退回默认值: {failure}"));
    }
    // 编辑区是框架自己的中心表面：核心直接写扩展点，不经 Plugin trait。
    let core_editor = panels::editor_contribution();
    if let Err(error) = application.extensions().register(
        &plugin::TOOL_WINDOW_EP,
        PluginId("core"),
        i32::try_from(core_editor.order).unwrap_or(i32::MAX),
        core_editor,
    ) {
        keyide_platform::debug_log::error(format!("核心面板注册失败: {error}"));
    }
    let (registry, registry_failures) = plugin::Registry::from_extensions(&application);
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
    let runtime =
        crate::workspace_runtime::create_runtime(cx, application, project, root, lsp_enabled, None);
    crate::workspace_runtime::install_launch_runtimes(cx, runtime.clone(), vec![runtime]);
    finish_install(cx);
}

/// 装配完成后的全局表：面板注册、动作表、键位表并激活应用。
fn finish_install(cx: &mut App) {
    crate::product::register_plugin_ui(cx);
    crate::dock::panels::install_factory_resolver(cx);
    crate::dock::panels::install_panel_factory_invoker(cx);
    crate::settings_entry_menu::install(cx);
    keyide_ui::panels::install_panel_visibility_provider(cx, |cx, name| {
        crate::workspace_runtime::active_runtime(cx).is_none_or(|runtime| {
            crate::dock::tool_windows::is_visible_for(
                crate::workspace_runtime::layout_window_id(&runtime.read(cx).handle),
                cx,
                name,
            )
        })
    });
    keyide_ui::design::install_file_icon_provider(
        cx,
        std::sync::Arc::new(crate::dock::tree::file_icon_for_path),
    );
    keyide_ui::panels::install_panel_host(
        cx,
        keyide_ui::panels::PanelHostCallbacks {
            open_file: std::rc::Rc::new(|path, window, cx| {
                let Some(editor) = crate::workspace_session::editor(cx) else {
                    return;
                };
                let Some(project) = crate::workspace_runtime::active_project(cx) else {
                    return;
                };
                let vfs = project.vfs().clone();
                editor.update(cx, |session, cx| {
                    let _ = session.open_file(path, &vfs, window, cx);
                });
            }),
            notify_info: std::rc::Rc::new(|window, cx, group, message| {
                let _ = crate::notifications::info(window, cx, group, message);
            }),
            confirm: std::rc::Rc::new(
                |cx, title, description, ok_label, cancel_label, destructive, on_confirm| {
                    let request = keyide_platform::dialogs::DialogRequest::confirm(
                        title,
                        description,
                        ok_label,
                        cancel_label,
                    );
                    let request = if destructive {
                        request.destructive()
                    } else {
                        request
                    };
                    let _ = keyide_ui::dialogs::open_confirm(cx, request, on_confirm);
                },
            ),
        },
    );
    panels::register(cx);

    // 动作表在注册表成形之后灌：窗口组那格的成员由面板注册表现算（spec §5.1）；
    // 插件动作从 `ACTION_EP` 并入同一张表。
    action::install(cx);
    action::state::install(cx);

    // 键位表接管派发（切片 11·3）。顺序要求：必须在插件装载与动作表装配之后。
    for failure in action::keymap::install(cx) {
        keyide_platform::debug_log::error(format!("键位登记失败: {failure}"));
    }
    // UIF-2：通用主题/图标适配健康检查（只读适配，不改变 IDEA 外观）。
    let generic_theme = crate::theme::ui_theme(cx);
    let metadata =
        keyide_ui::design::ThemeMetadataRegistry::with_metadata(crate::theme::ui_theme_metadata());
    let report = metadata.validate_theme(&generic_theme);
    if !report.is_ok() {
        keyide_platform::debug_log::error(format!(
            "通用主题元数据校验失败: missing={:?} unknown={:?} deprecated={:?}",
            report.missing, report.unknown, report.deprecated
        ));
    }
    let icons = crate::theme::ui_icon_registry();
    if icons.is_empty() {
        keyide_platform::debug_log::error("通用图标注册表为空");
    }
    // UIF-3：产品工作台配置校验 + 默认布局 profile 以声明式 DTO 注册（框架可消费）。
    let product = crate::product::current(cx);
    let workbench_config = product.workbench_config();
    if let Err(error) = workbench_config.validate() {
        keyide_platform::debug_log::error(format!("产品 WorkbenchConfig 校验失败: {error}"));
    }
    if let Some(application) = keyide_ui::host::current_application(cx) {
        // UIF-6：产品欢迎屏 provider 健康检查（EP -> 通用 WelcomeScreenManager）。
        let (welcome, welcome_failures) =
            keyide_ui::welcome::WelcomeScreenManager::from_application(&application);
        for failure in welcome_failures {
            keyide_platform::debug_log::error(format!("欢迎屏 provider 装载失败: {failure}"));
        }
        if welcome.select_provider().is_none() {
            keyide_platform::debug_log::error("欢迎屏 provider 为空");
        }
        let panels = crate::plugin::Registry::global(cx);
        let states = crate::dock::tool_windows::default_states(panels);
        let anchor = |placement: gpui_kit::component::dock::DockPlacement| match placement {
            gpui_kit::component::dock::DockPlacement::Left => {
                keyide_platform::tool_windows::ToolWindowAnchor::Left
            }
            gpui_kit::component::dock::DockPlacement::Right => {
                keyide_platform::tool_windows::ToolWindowAnchor::Right
            }
            gpui_kit::component::dock::DockPlacement::Bottom => {
                keyide_platform::tool_windows::ToolWindowAnchor::Bottom
            }
            gpui_kit::component::dock::DockPlacement::Center => {
                keyide_platform::tool_windows::ToolWindowAnchor::Center
            }
        };
        let layout = keyide_platform::ui::toolwindow::DesktopLayout {
            version: 1,
            tool_windows: states
                .iter()
                .map(|state| {
                    let mut window_state = keyide_platform::ui::toolwindow::ToolWindowState::new(
                        state.name.0,
                        anchor(state.anchor),
                        i32::try_from(state.order).unwrap_or(i32::MAX),
                    )
                    .visible(state.visible)
                    .split(state.is_split);
                    window_state.maximized = false;
                    window_state
                })
                .collect(),
            contents: Default::default(),
        };
        let profile = keyide_platform::ui::toolwindow::LayoutProfileDescriptor::new(
            format!("{}-default", product.id),
            layout,
            keyide_platform::ui::toolwindow::LayoutApplyMode::SeedOnly,
        )
        .with_migration_version(1)
        .with_new_ui(true);
        if let Err(error) = application.extensions().register(
            &keyide_platform::ui::toolwindow::TOOL_WINDOW_LAYOUT_PROFILE_EP,
            PluginId("core"),
            0,
            profile,
        ) {
            keyide_platform::debug_log::error(format!(
                "产品工具窗口布局 profile 登记失败: {error}"
            ));
        }
    }
    cx.activate(true);
    // 运行时 Extension Host 自动启动（INF-P2.2b）：在动作表/键位/全局启用之后按清单
    // 依赖序拉起启用的宿主，握手完成后异步装配贡献并刷新动作表与设置页。
    crate::extension_host_runtime::install(cx);
}

fn declare_core_extensions(application: &Application, profile: &'static ProductProfile) {
    if let Err(error) = plugin::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("工具窗口扩展点声明失败: {error}"));
    }
    if let Err(error) = action::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("动作扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::action::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("UI 动作扩展点声明失败: {error}"));
    } else {
        // 产品目录以声明式 DTO 注册（ActionContribution/ActionGroupContribution），
        // 与旧 catalog::entries()/top_level() 同源；动态窗口组仍由视图层现算。
        let core = PluginId("core");
        let catalog = profile.action_catalog_provider();
        for contribution in catalog.action_contributions() {
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::action::ACTION_EP,
                core,
                0,
                contribution,
            ) {
                keyide_platform::debug_log::error(format!("产品动作贡献登记失败: {error}"));
            }
        }
        for contribution in catalog.group_contributions(Vec::new()) {
            if contribution.id.as_str() == "WindowMenu" {
                continue;
            }
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::action::ACTION_GROUP_EP,
                core,
                0,
                contribution,
            ) {
                keyide_platform::debug_log::error(format!("产品动作组贡献登记失败: {error}"));
            }
        }
    }
    if let Err(error) = keyide_platform::ui::data::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("UI 数据规则扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::keymap::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("键位扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::appearance::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("外观扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::theme::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("主题元数据扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        for metadata in crate::theme::ui_theme_metadata() {
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::theme::THEME_TOKEN_METADATA_EP,
                core,
                0,
                metadata,
            ) {
                keyide_platform::debug_log::error(format!("产品主题令牌元数据登记失败: {error}"));
            }
        }
    }
    if let Err(error) = keyide_platform::ui::toolwindow::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("工具窗口框架扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::editor::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("编辑区框架扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        for descriptor in [
            keyide_platform::ui::editor::FileEditorProviderDescriptor::new(
                "text",
                "text",
                keyide_platform::ui::editor::EditorKind::Text,
            ),
            keyide_platform::ui::editor::FileEditorProviderDescriptor::new(
                "diff",
                "diff",
                keyide_platform::ui::editor::EditorKind::Diff,
            )
            .with_pattern("*.diff"),
        ] {
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::editor::FILE_EDITOR_PROVIDER_EP,
                core,
                0,
                descriptor,
            ) {
                keyide_platform::debug_log::error(format!(
                    "产品文件编辑器 provider 登记失败: {error}"
                ));
            }
        }
    }
    if let Err(error) = keyide_platform::ui::settings::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("设置框架扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::i18n::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("i18n 扩展点声明失败: {error}"));
    }
    if let Err(error) = crate::settings_pages::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("设置页扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::dialogs::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("对话框扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::status_bar::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("状态栏扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::notifications::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("通知扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::status_bar::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("状态栏工厂扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::ui::notifications::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("通知组描述符扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        for descriptor in profile.notification_groups() {
            if let Err(error) = application.extensions().register(
                &keyide_platform::ui::notifications::NOTIFICATION_GROUP_DESCRIPTOR_EP,
                core,
                0,
                descriptor,
            ) {
                keyide_platform::debug_log::error(format!("产品通知分组登记失败: {error}"));
            }
        }
    }
    if let Err(error) = keyide_platform::ui::welcome::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("欢迎屏扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        if let Err(error) = application.extensions().register(
            &keyide_platform::ui::welcome::WELCOME_SCREEN_PROVIDER_EP,
            core,
            0,
            profile.welcome_provider(),
        ) {
            keyide_platform::debug_log::error(format!("产品欢迎屏 provider 登记失败: {error}"));
        }
    }
    if let Err(error) = keyide_platform::file_types::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("文件类型扩展点声明失败: {error}"));
    }
    if let Err(error) = application
        .extensions()
        .declare(&keyide_platform::language::LANGUAGE_EP)
    {
        keyide_platform::debug_log::error(format!("语言配置扩展点声明失败: {error}"));
    }
    if let Err(error) = application
        .extensions()
        .declare(&keyide_platform::external_system::EXTERNAL_SYSTEM_EP)
    {
        keyide_platform::debug_log::error(format!("外部系统扩展点声明失败: {error}"));
    }
    if let Err(error) = application
        .extensions()
        .declare(&keyide_platform::vcs::VCS_EP)
    {
        keyide_platform::debug_log::error(format!("VCS 扩展点声明失败: {error}"));
    }
    crate::diff::declare_extensions(application);
    if let Err(error) = keyide_platform::test_runner::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("Test Runner 扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::search::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("Search Everywhere 扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::execution::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("运行框架扩展点声明失败: {error}"));
    } else {
        let core = PluginId("core");
        if let Err(error) = application.extensions().register(
            &keyide_platform::execution::RUN_CONFIGURATION_TYPE_EP,
            core,
            0,
            keyide_platform::execution::ConfigurationType::program(),
        ) {
            keyide_platform::debug_log::error(format!("内置运行配置类型注册失败: {error}"));
        }
        if let Err(error) = application.extensions().register(
            &keyide_platform::execution::PROGRAM_RUNNER_EP,
            core,
            0,
            keyide_platform::execution::ProgramRunnerContribution::new(std::sync::Arc::new(
                keyide_platform::execution::LocalProgramRunner,
            )),
        ) {
            keyide_platform::debug_log::error(format!("内置程序执行器注册失败: {error}"));
        }
    }
    if let Err(error) = keyide_platform::debugger::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("调试器扩展点声明失败: {error}"));
    }
    if let Err(error) = keyide_platform::remote::declare_extensions(application) {
        keyide_platform::debug_log::error(format!("远程开发扩展点声明失败: {error}"));
    }
}

/// 产品诊断包：在平台诊断状态上补充真实停靠布局摘要（供导出/测试/诊断动作使用）。
#[allow(dead_code)]
pub(crate) fn diagnostic_bundle(
    cx: &App,
) -> Option<keyide_platform::diagnostics::DiagnosticBundle> {
    let application = keyide_ui::host::current_application(cx)?;
    let layout_window_id = crate::workspace_runtime::active_runtime(cx)
        .and_then(|runtime| runtime.read(cx).handle.host_window_id());
    let layout_entries = layout_window_id
        .map(|window_id| crate::dock::tool_windows::saved_snapshot_for(window_id, cx))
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

pub fn window_options() -> WindowOptions {
    let mut options = TitleBar::window_options();
    options.window_min_size = Some(Size {
        width: px(MIN_WIDTH),
        height: px(MIN_HEIGHT),
    });
    options
}

#[cfg(test)]
mod tests;
