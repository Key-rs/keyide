//! 产品側 Extension Host 生命周期（INF-P2.2b / PLG-2）：按清单静态贡献与激活规则管理外部宿主，
//! 完成 initialize 握手并装配/对账贡献；监听宿主关闭/崩溃后撤回动态贡献并刷新动作表，
//! 支持停止/重启/重试与退出时统一关闭。
//!
//! 平台 `ExtensionHostService` 负责清单/协议/静态与动态贡献装配/状态快照；本模块只负责用
//! GPUI 执行器承载子进程并驱动生命周期。真实阻塞 IO 由 `ExtensionHostProcess` 经
//! `ProcessService` 原始 stdio + dedicated 任务承担。

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gpui_kit::{App, Global, Task};
use keyide_platform::application::{Application, Project, ProjectId};
use keyide_platform::extension_host::manifest::{
    ActivationRule, ActivationTrigger, workspace_glob_matches,
};
use keyide_platform::extension_host::protocol::{METHOD_COMMAND_EXECUTE, METHOD_INITIALIZE};
use keyide_platform::extension_host::{
    ActivationHook, AppliedContributions, ExtensionHostClient, ExtensionHostProcess, HostError,
    HostEvent, HostStatus, InitializeResult, RuntimePluginDescriptor,
};
use keyide_platform::runtime::Runtime;
use keyide_platform::serde_json::Value;

thread_local! {
    static TEST_IO_EXECUTOR: RefCell<Option<gpui_kit::BackgroundExecutor>> =
        const { RefCell::new(None) };
}

/// 测试注入真实平台执行器（`TestAppContext` 的协作式 dedicated 任务无法承载阻塞管道 IO）。
#[doc(hidden)]
pub fn set_test_io_executor(executor: Option<gpui_kit::BackgroundExecutor>) {
    TEST_IO_EXECUTOR.with(|slot| *slot.borrow_mut() = executor);
}

fn host_runtime(cx: &App, application: &Application) -> Runtime {
    if let Some(executor) = TEST_IO_EXECUTOR.with(|slot| slot.borrow().clone()) {
        return crate::runtime::dedicated_runtime(&executor);
    }
    application
        .runtime()
        .unwrap_or_else(|| crate::runtime::runtime(cx))
}

struct ManagedHost {
    instance_id: u64,
    project: Option<ProjectId>,
    process: ExtensionHostProcess,
    /// 持有设置变更订阅，宿主停止/失败时随记录释放。
    _applied: Option<AppliedContributions>,
    handshake_task: Option<Task<()>>,
    event_task: Option<Task<()>>,
}

#[derive(Clone, Copy)]
struct FailureBackoff {
    consecutive: u32,
    next_retry_at: Instant,
}

#[derive(Default)]
struct RuntimeState {
    revision: u64,
    next_instance: u64,
    hosts: BTreeMap<String, ManagedHost>,
    failure_backoff: BTreeMap<String, FailureBackoff>,
}

/// 产品级 Extension Host 运行时 Global（装配完成时安装）。
#[derive(Clone)]
pub struct ExtensionHostRuntime {
    inner: Rc<RefCell<RuntimeState>>,
}

impl Global for ExtensionHostRuntime {}

impl ExtensionHostRuntime {
    pub fn global(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }

    pub fn is_managed(&self, plugin_id: &str) -> bool {
        self.inner.borrow().hosts.contains_key(plugin_id)
    }

    pub fn is_managed_in(cx: &App, plugin_id: &str) -> bool {
        Self::global(cx).is_some_and(|runtime| runtime.is_managed(plugin_id))
    }

    fn is_current_instance(&self, plugin_id: &str, instance_id: u64) -> bool {
        let state = self.inner.borrow();
        state
            .hosts
            .get(plugin_id)
            .is_some_and(|host| host.instance_id == instance_id)
    }

    #[doc(hidden)]
    pub fn client_in(cx: &App, plugin_id: &str) -> Option<ExtensionHostClient> {
        let runtime = Self::global(cx)?;
        let state = runtime.inner.borrow();
        state.hosts.get(plugin_id).map(|host| host.process.client())
    }

    fn client(&self, plugin_id: &str) -> Option<ExtensionHostClient> {
        self.inner
            .borrow()
            .hosts
            .get(plugin_id)
            .map(|host| host.process.client())
    }
}

/// 装配收尾时调用：安装全局运行时与激活回调，并按清单解析结果启动 v1/onStartup/工作区匹配宿主。
/// 单个宿主启动失败只记失败状态与日志，不影响主进程和其它宿主；v2 无匹配规则保持未激活。
pub fn install(cx: &mut App) {
    let runtime = ExtensionHostRuntime {
        inner: Rc::new(RefCell::new(RuntimeState::default())),
    };
    cx.set_global(runtime.clone());
    let Some(application) = crate::host::current_application(cx) else {
        keyide_platform::debug_log::error("Extension Host 自动启动跳过: Application 未装配");
        return;
    };
    let hook: ActivationHook = Rc::new(|application, project, plugin_id, trigger, native| {
        let Some(native) = native else {
            return Err("缺少宿主的 GPUI 前台上下文，无法激活扩展宿主".to_string());
        };
        let Some(cx) = native.downcast_mut::<gpui_kit::App>() else {
            return Err("Extension Host 激活器收到非 GPUI 上下文".to_string());
        };
        let Some(runtime) = ExtensionHostRuntime::global(cx) else {
            return Err("ExtensionHostRuntime 尚未装配".to_string());
        };
        ensure_plugin_activated(cx, application, &runtime, plugin_id, trigger, project)
    });
    application.extension_hosts().set_activation_hook(hook);
    start_enabled_hosts(cx, &application, &runtime);
}

fn start_enabled_hosts(cx: &mut App, application: &Application, runtime: &ExtensionHostRuntime) {
    let disabled: BTreeSet<String> = application
        .disabled_plugin_ids()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let resolution = application
        .extension_hosts()
        .resolve_default_with_application(application, &disabled);
    for failure in &resolution.failures {
        keyide_platform::debug_log::error(format!("运行时插件解析失败: {failure}"));
    }
    let project = crate::host::host_project(cx).filter(Project::is_trusted);
    let project_root = project.as_ref().and_then(Project::root);
    let ignored_dirs = scan_ignored_dirs(application);
    for descriptor in resolution.loaded {
        let trigger = startup_trigger_for(&descriptor, project_root, &ignored_dirs);
        if let Some(trigger) = trigger {
            if let Err(error) = ensure_plugin_activated(
                cx,
                application,
                runtime,
                &descriptor.id,
                trigger,
                project.as_ref(),
            ) {
                keyide_platform::debug_log::error(format!(
                    "启动扩展宿主 {} 跳过: {error}",
                    descriptor.id
                ));
            }
        } else if descriptor.is_v2() {
            application
                .extension_hosts()
                .mark_host_inactive(&descriptor.id);
        }
    }
}

/// Start workspace-matched hosts when a project is first allowed to run tools, and
/// stop hosts launched in its context when trust is withdrawn.
pub(crate) fn workspace_trust_changed(cx: &mut App, project: &Project) {
    let Some(root) = project.root() else { return };
    let application = project.application();
    if !project.is_trusted() {
        application
            .canonical_plugins()
            .stop_sandboxed_processes_for_root(application, root);
        let Some(runtime) = ExtensionHostRuntime::global(cx) else {
            return;
        };
        let hosts: Vec<_> = runtime
            .inner
            .borrow()
            .hosts
            .iter()
            .filter(|(_, host)| host.project == Some(project.id()))
            .map(|(id, _)| id.clone())
            .collect();
        for id in hosts {
            stop_host(cx, &id);
            application.extension_hosts().clear_pending_commands(&id);
        }
        return;
    }
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return;
    };

    let disabled = application
        .disabled_plugin_ids()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let resolution = application
        .extension_hosts()
        .resolve_default_with_application(application, &disabled);
    let ignored_dirs = scan_ignored_dirs(application);
    for descriptor in resolution.loaded {
        if runtime.is_managed(&descriptor.id) {
            continue;
        }
        if let Some(trigger @ ActivationTrigger::WorkspaceContains(_)) =
            startup_trigger_for(&descriptor, Some(root), &ignored_dirs)
            && let Err(error) = ensure_plugin_activated(
                cx,
                application,
                &runtime,
                &descriptor.id,
                trigger,
                Some(project),
            )
        {
            keyide_platform::debug_log::error(format!(
                "工作区未能激活扩展宿主 {}: {error}",
                descriptor.id
            ));
        }
    }
}

fn scan_ignored_dirs(application: &Application) -> Vec<String> {
    let Some(policy) = application
        .services()
        .get::<keyide_platform::scan_policy::WorkspaceScanPolicy>()
    else {
        return Vec::new();
    };
    let mut ignored = policy.index_ignored_dir_names().to_vec();
    for name in policy.local_history_ignored_dir_names() {
        if !ignored.contains(name) {
            ignored.push(name.clone());
        }
    }
    ignored
}

fn startup_trigger_for(
    descriptor: &RuntimePluginDescriptor,
    project_root: Option<&Path>,
    ignored_dirs: &[String],
) -> Option<ActivationTrigger> {
    let rules = descriptor.effective_activation();
    if rules.contains(&ActivationRule::Startup) {
        return Some(ActivationTrigger::Startup);
    }
    if !descriptor.is_v2() {
        return None;
    }
    let root = project_root?;
    rules.iter().find_map(|rule| match rule {
        ActivationRule::WorkspaceContains(glob) if workspace_contains(root, glob, ignored_dirs) => {
            Some(ActivationTrigger::WorkspaceContains(glob.clone()))
        }
        _ => None,
    })
}

fn workspace_contains(root: &Path, glob: &str, ignored_dirs: &[String]) -> bool {
    use keyide_platform::vfs::{FileKind, LocalFileSystem};

    if workspace_glob_matches(glob, &root.to_string_lossy()) {
        return true;
    }
    let mut visited = 0usize;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = LocalFileSystem.read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            visited += 1;
            if visited > 4096 {
                return false;
            }
            if entry.kind == FileKind::Directory {
                if depth < 8
                    && !ignored_dirs
                        .iter()
                        .any(|ignored| ignored.eq_ignore_ascii_case(&entry.name))
                {
                    stack.push((entry.path, depth + 1));
                }
                continue;
            }
            if entry.kind == FileKind::File
                && let Ok(relative) = entry.path.strip_prefix(root)
            {
                let relative = relative.to_string_lossy().replace('\\', "/");
                if workspace_glob_matches(glob, &relative) {
                    return true;
                }
            }
        }
    }
    false
}

/// 语言打开触发的延迟激活入口（产品 `EditorSession::open_file` 调用）。
pub fn activate_for_language(cx: &mut App, project: Option<&Project>, language_id: &str) {
    if project.is_some_and(|project| !project.is_trusted()) {
        return;
    }
    let Some(application) = project
        .map(Project::application)
        .cloned()
        .or_else(|| crate::host::current_application(cx))
    else {
        return;
    };
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return;
    };
    let trigger = ActivationTrigger::Language(language_id.to_string());
    let disabled: BTreeSet<String> = application
        .disabled_plugin_ids()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let resolution = application
        .extension_hosts()
        .resolve_default_with_application(&application, &disabled);
    let matching: Vec<String> = resolution
        .loaded
        .iter()
        .filter(|descriptor| descriptor.matches_activation(&trigger))
        .map(|descriptor| descriptor.id.clone())
        .collect();
    for plugin_id in matching {
        if let Err(error) = ensure_plugin_activated(
            cx,
            &application,
            &runtime,
            &plugin_id,
            trigger.clone(),
            project,
        ) {
            keyide_platform::debug_log::error(format!(
                "语言 {} 触发扩展宿主 {plugin_id} 激活失败: {error}",
                language_id
            ));
        }
    }
}

/// 激活单个插件（命令/语言/工作区/手动重试共用）。自动语言/工作区触发遵守失败退避，
/// 命令与设置页手动操作可立即重试。
fn ensure_plugin_activated(
    cx: &mut App,
    application: &Application,
    runtime: &ExtensionHostRuntime,
    plugin_id: &str,
    trigger: ActivationTrigger,
    project: Option<&Project>,
) -> Result<(), String> {
    if project.is_some_and(|project| !project.is_trusted()) {
        return Err("工作区处于受限模式，不能启动或调用项目插件。".to_string());
    }
    let service = application.extension_hosts();
    let Some(descriptor) = service.descriptor(plugin_id) else {
        return Err(format!("未登记运行时插件 {plugin_id}"));
    };
    if !descriptor.enabled {
        return Err(format!("运行时插件 {plugin_id} 清单已禁用"));
    }
    let disabled: BTreeSet<String> = application
        .disabled_plugin_ids()
        .unwrap_or_default()
        .into_iter()
        .collect();
    if disabled.contains(plugin_id) {
        return Err(format!("运行时插件 {plugin_id} 已被用户禁用"));
    }
    if matches!(
        trigger,
        ActivationTrigger::Language(_) | ActivationTrigger::WorkspaceContains(_)
    ) && let Some(backoff) = runtime.inner.borrow().failure_backoff.get(plugin_id)
        && Instant::now() < backoff.next_retry_at
    {
        let remaining = backoff
            .next_retry_at
            .saturating_duration_since(Instant::now())
            .as_millis();
        return Err(format!(
            "运行时插件 {plugin_id} 崩溃后处于重启退避（约 {remaining} ms 后可重试）"
        ));
    }

    if runtime.is_managed(plugin_id) {
        match service.host(plugin_id).map(|snapshot| snapshot.status) {
            Some(HostStatus::Running) => {
                flush_pending_commands(application, runtime, plugin_id);
                return Ok(());
            }
            Some(HostStatus::Starting) => return Ok(()),
            _ => {
                drop_managed_host(runtime, plugin_id);
            }
        }
    }

    if descriptor.is_v2()
        && let Err(error) = service.materialize_static_contributions_for(application, plugin_id)
    {
        let message = format!("静态贡献装配失败: {error}");
        service.mark_host_failed(plugin_id, message.clone());
        record_failure(runtime, plugin_id);
        publish(runtime, cx);
        return Err(message);
    }

    let resolution = service.resolve_default_with_application(application, &disabled);
    if !resolution.is_loaded(plugin_id) {
        let reason = resolution
            .failures
            .iter()
            .find(|failure| failure.plugin == plugin_id)
            .map(|failure| failure.message.clone())
            .or_else(|| {
                resolution
                    .disabled
                    .iter()
                    .find(|disabled| disabled.id == plugin_id)
                    .map(|disabled| format!("清单禁用原因: {:?}", disabled.reason))
            })
            .unwrap_or_else(|| "依赖或清单版本不满足".to_string());
        let message = format!("无法激活: {reason}");
        service.mark_host_failed(plugin_id, message.clone());
        record_failure(runtime, plugin_id);
        publish(runtime, cx);
        return Err(message);
    }

    // 依赖宿主先激活（拓扑保证无环；optional 失败只跳过依赖）。
    for dependency in &descriptor.dependencies {
        let Some(_) = service.descriptor(&dependency.id) else {
            continue;
        };
        if matches!(
            service.host(&dependency.id).map(|snapshot| snapshot.status),
            Some(HostStatus::Running | HostStatus::Starting)
        ) {
            continue;
        }
        if let Err(error) = ensure_plugin_activated(
            cx,
            application,
            runtime,
            &dependency.id,
            ActivationTrigger::Manual,
            project,
        ) && !dependency.optional
        {
            let message = format!("依赖宿主 {} 激活失败: {error}", dependency.id);
            service.mark_host_failed(plugin_id, message.clone());
            record_failure(runtime, plugin_id);
            publish(runtime, cx);
            return Err(message);
        }
    }
    start_host(
        cx,
        application,
        runtime,
        &descriptor,
        Some(trigger),
        project,
    )
}

fn start_host(
    cx: &mut App,
    application: &Application,
    runtime: &ExtensionHostRuntime,
    descriptor: &RuntimePluginDescriptor,
    trigger: Option<ActivationTrigger>,
    project: Option<&Project>,
) -> Result<(), String> {
    let plugin_id = descriptor.id.clone();
    if runtime.is_managed(&plugin_id) {
        return Err(format!("扩展宿主 {plugin_id} 已在运行"));
    }
    let service = application.extension_hosts();
    let params = match keyide_platform::serde_json::to_value(service.initialize_params(descriptor))
    {
        Ok(params) => params,
        Err(error) => {
            let message = format!("序列化 {plugin_id} 的初始化参数失败: {error}");
            service.mark_host_failed(&plugin_id, message.clone());
            record_failure(runtime, &plugin_id);
            publish(runtime, cx);
            return Err(message);
        }
    };
    service.mark_host_starting_for(&plugin_id, trigger.as_ref());
    let io_runtime = host_runtime(cx, application);
    let executable = std::env::current_exe().ok();
    let working_directory = descriptor
        .entry
        .working_directory
        .as_deref()
        .or_else(|| project.and_then(Project::root))
        .or_else(|| executable.as_deref().and_then(Path::parent));
    let (process, events) =
        match ExtensionHostProcess::spawn(&io_runtime, &descriptor.entry, working_directory) {
            Ok(spawned) => spawned,
            Err(error) => {
                service.mark_host_failed(&plugin_id, error.to_string());
                record_failure(runtime, &plugin_id);
                application
                    .telemetry()
                    .record("extension_host.start_failed");
                let message = format!("启动扩展宿主 {plugin_id} 失败: {error}");
                keyide_platform::debug_log::error(message.clone());
                publish(runtime, cx);
                return Err(message);
            }
        };
    let client = process.client();
    if let Some(policy) = service.sandbox_policy(&descriptor.id) {
        policy.install_on(&client);
    }
    let instance_id = {
        let mut state = runtime.inner.borrow_mut();
        state.next_instance += 1;
        state.next_instance
    };
    {
        let mut state = runtime.inner.borrow_mut();
        state.hosts.insert(
            plugin_id.clone(),
            ManagedHost {
                instance_id,
                project: project
                    .filter(|project| project.is_folder())
                    .map(Project::id),
                process,
                _applied: None,
                handshake_task: None,
                event_task: None,
            },
        );
    }

    let weak = Rc::downgrade(&runtime.inner);
    let handshake_application = application.clone();
    let handshake_descriptor = descriptor.clone();
    let handshake_client = client.clone();
    let handshake_weak = weak.clone();
    let handshake = cx.spawn(async move |cx| {
        let response = handshake_client.request(METHOD_INITIALIZE, params).await;
        cx.update(|cx| {
            on_handshake_response(
                cx,
                &handshake_weak,
                instance_id,
                &handshake_application,
                &handshake_descriptor,
                &handshake_client,
                response,
            );
        });
    });

    let event_id = plugin_id.clone();
    let watcher = cx.spawn(async move |cx| {
        let mut events = events;
        while let Some(event) = events.next().await {
            if let HostEvent::Closed { reason } = event {
                cx.update(|cx| {
                    on_host_closed(cx, &weak, instance_id, &event_id, reason);
                });
                break;
            }
        }
    });
    if let Some(host) = runtime.inner.borrow_mut().hosts.get_mut(&plugin_id) {
        host.handshake_task = Some(handshake);
        host.event_task = Some(watcher);
    }
    publish(runtime, cx);
    Ok(())
}

fn on_handshake_response(
    cx: &mut App,
    weak: &Weak<RefCell<RuntimeState>>,
    instance_id: u64,
    application: &Application,
    descriptor: &RuntimePluginDescriptor,
    client: &ExtensionHostClient,
    response: Result<Value, HostError>,
) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let runtime = ExtensionHostRuntime { inner };
    let plugin_id = descriptor.id.as_str();
    if !runtime.is_current_instance(plugin_id, instance_id) {
        return;
    }
    let result = response.and_then(|value| {
        keyide_platform::serde_json::from_value::<InitializeResult>(value)
            .map_err(|error| HostError::Protocol(format!("initialize 响应无法解析: {error}")))
    });
    match result {
        Ok(result) => {
            let service = application.extension_hosts();
            match service.apply_contributions(application, descriptor, client, &result) {
                Ok(applied) => {
                    if let Some(host) = runtime.inner.borrow_mut().hosts.get_mut(plugin_id)
                        && host.instance_id == instance_id
                    {
                        host._applied = Some(applied);
                    }
                    runtime.inner.borrow_mut().failure_backoff.remove(plugin_id);
                    flush_pending_commands(application, &runtime, plugin_id);
                    let _ = application.logs().info(
                        "extension-host",
                        format!(
                            "扩展宿主 {plugin_id} 已就绪: {} {}",
                            result.host_name, result.host_version
                        ),
                    );
                    application.telemetry().record("extension_host.started");
                    crate::actions::kernel::refresh_application_actions(cx);
                    publish(&runtime, cx);
                }
                Err(error) => {
                    fail_and_cleanup(cx, &runtime, application, plugin_id, error.to_string());
                }
            }
        }
        Err(error) => {
            fail_and_cleanup(cx, &runtime, application, plugin_id, error.to_string());
        }
    }
}

fn flush_pending_commands(
    application: &Application,
    runtime: &ExtensionHostRuntime,
    plugin_id: &str,
) {
    let service = application.extension_hosts();
    if service.pending_command_count(plugin_id) == 0 {
        return;
    }
    let Some(client) = runtime.client(plugin_id) else {
        return;
    };
    let pending = service.take_pending_commands(application, plugin_id);
    for params in pending {
        match keyide_platform::serde_json::to_value(&params) {
            Ok(value) => {
                if let Err(error) = client.notify(METHOD_COMMAND_EXECUTE, value) {
                    let _ = application.logs().error_with_fields(
                        "extension-host",
                        "转发待执行插件命令失败",
                        [
                            ("plugin", plugin_id.to_string()),
                            ("command", params.command.clone()),
                            ("error", error.to_string()),
                        ],
                    );
                }
            }
            Err(error) => {
                let _ = application.logs().error_with_fields(
                    "extension-host",
                    "序列化待执行插件命令失败",
                    [
                        ("plugin", plugin_id.to_string()),
                        ("command", params.command.clone()),
                        ("error", error.to_string()),
                    ],
                );
            }
        }
    }
}

fn on_host_closed(
    cx: &mut App,
    weak: &Weak<RefCell<RuntimeState>>,
    instance_id: u64,
    plugin_id: &str,
    reason: String,
) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let runtime = ExtensionHostRuntime { inner };
    if !runtime.is_current_instance(plugin_id, instance_id) {
        return;
    }
    let Some(application) = crate::host::current_application(cx) else {
        drop_managed_host(&runtime, plugin_id);
        publish(&runtime, cx);
        return;
    };
    fail_and_cleanup(
        cx,
        &runtime,
        &application,
        plugin_id,
        format!("宿主进程已关闭: {reason}"),
    );
}

fn record_failure(runtime: &ExtensionHostRuntime, plugin_id: &str) {
    let mut state = runtime.inner.borrow_mut();
    let entry = state
        .failure_backoff
        .entry(plugin_id.to_string())
        .or_insert(FailureBackoff {
            consecutive: 0,
            next_retry_at: Instant::now(),
        });
    entry.consecutive = entry.consecutive.saturating_add(1).min(8);
    let exponent = entry.consecutive.saturating_sub(1).min(6);
    let delay_ms = 250u64.saturating_mul(1u64 << exponent).min(30_000);
    entry.next_retry_at = Instant::now() + Duration::from_millis(delay_ms);
}

fn fail_and_cleanup(
    cx: &mut App,
    runtime: &ExtensionHostRuntime,
    application: &Application,
    plugin_id: &str,
    reason: String,
) {
    let disposed = drop_managed_host(runtime, plugin_id);
    let service = application.extension_hosts();
    let withdrawn = service.withdraw_contributions(application, plugin_id);
    service.mark_host_failed(plugin_id, reason.clone());
    record_failure(runtime, plugin_id);
    application.telemetry().record("extension_host.failed");
    let _ = application.logs().error_with_fields(
        "extension-host",
        "扩展宿主失败，动态贡献已撤回",
        [
            ("plugin", plugin_id.to_string()),
            ("error", reason),
            ("withdrawn", withdrawn.to_string()),
            ("disposed", disposed.to_string()),
        ],
    );
    crate::actions::kernel::refresh_application_actions(cx);
    publish(runtime, cx);
}

fn drop_managed_host(runtime: &ExtensionHostRuntime, plugin_id: &str) -> bool {
    let host = runtime.inner.borrow_mut().hosts.remove(plugin_id);
    match host {
        Some(host) => {
            dispose_managed_host(host);
            true
        }
        None => false,
    }
}

/// 停止指定宿主：结束进程、撤回动态贡献（保留静态清单贡献并刷新动作表）；未托管时返回 false。
pub fn stop_host(cx: &mut App, plugin_id: &str) -> bool {
    if let Some(application) = crate::host::current_application(cx)
        && application.canonical_plugins().contains(plugin_id)
    {
        let stopped = application
            .canonical_plugins()
            .stop_plugin(&application, plugin_id);
        if stopped {
            crate::actions::kernel::refresh_application_actions(cx);
            cx.refresh_windows();
        }
        return stopped;
    }
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return false;
    };
    let Some(host) = runtime.inner.borrow_mut().hosts.remove(plugin_id) else {
        return false;
    };
    dispose_managed_host(host);
    runtime.inner.borrow_mut().failure_backoff.remove(plugin_id);
    if let Some(application) = crate::host::current_application(cx) {
        let service = application.extension_hosts();
        service.withdraw_contributions(&application, plugin_id);
        service.mark_host_stopped(plugin_id);
        let _ = application.logs().info(
            "extension-host",
            format!("扩展宿主 {plugin_id} 已停止，动态贡献已撤回"),
        );
        application.telemetry().record("extension_host.stopped");
    }
    crate::actions::kernel::refresh_application_actions(cx);
    publish(&runtime, cx);
    true
}

/// 手动重启/重试指定宿主（失败后重试或重载贡献）；需要清单已登记且未被用户禁用。
/// 手动重试不受自动触发退避限制，并在启动时重置退避计数。
pub fn restart_host(cx: &mut App, plugin_id: &str) -> bool {
    let Some(application) = crate::host::current_application(cx) else {
        return false;
    };
    if application.canonical_plugins().contains(plugin_id) {
        if !application.is_plugin_enabled(plugin_id).unwrap_or(true) {
            return false;
        }
        return match application
            .canonical_plugins()
            .restart_plugin(&application, plugin_id)
        {
            Ok(()) => {
                crate::actions::kernel::refresh_application_actions(cx);
                cx.refresh_windows();
                true
            }
            Err(error) => {
                keyide_platform::debug_log::error(format!("重启规范插件失败: {error}"));
                false
            }
        };
    }
    let project = crate::host::host_project(cx);
    if project
        .as_ref()
        .is_some_and(|project| !project.is_trusted())
    {
        return false;
    }
    let Some(descriptor) = application.extension_hosts().descriptor(plugin_id) else {
        keyide_platform::debug_log::error(format!("重启扩展宿主失败: 未登记 {plugin_id}"));
        return false;
    };
    if application
        .disabled_plugin_ids()
        .unwrap_or_default()
        .iter()
        .any(|id| id == plugin_id)
    {
        keyide_platform::debug_log::error(format!("扩展宿主 {plugin_id} 已被用户禁用，忽略重启"));
        return false;
    }
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return false;
    };
    if runtime.is_managed(plugin_id) {
        stop_host(cx, plugin_id);
    }
    runtime.inner.borrow_mut().failure_backoff.remove(plugin_id);
    if descriptor.is_v2()
        && let Err(error) = application
            .extension_hosts()
            .materialize_static_contributions_for(&application, plugin_id)
    {
        keyide_platform::debug_log::error(format!("恢复插件 {plugin_id} 静态贡献失败: {error}"));
        return false;
    }
    match ensure_plugin_activated(
        cx,
        &application,
        &runtime,
        plugin_id,
        ActivationTrigger::Manual,
        project.as_ref(),
    ) {
        Ok(()) => true,
        Err(error) => {
            keyide_platform::debug_log::error(format!("重启扩展宿主失败: {error}"));
            false
        }
    }
}

/// 持久化启用/禁用运行时插件并同步宿主生命周期（设置「插件」页与管理入口共用）。
/// 禁用会停掉宿主、撤回动态与静态贡献；启用会恢复静态贡献，v1/onStartup 插件自动启动，
/// 其余 v2 插件保持未激活等待触发。
pub fn set_enabled(cx: &mut App, plugin_id: &str, enabled: bool) -> bool {
    let Some(application) = crate::host::current_application(cx) else {
        return false;
    };
    if application.canonical_plugins().contains(plugin_id) {
        let result = application
            .canonical_plugins()
            .set_enabled(&application, plugin_id, enabled);
        match result {
            Ok(()) => {
                crate::actions::kernel::refresh_application_actions(cx);
                cx.refresh_windows();
                let _ = application.logs().info(
                    "plugin-manager",
                    format!(
                        "规范插件 {plugin_id} {}",
                        if enabled { "已启用" } else { "已禁用" }
                    ),
                );
                return true;
            }
            Err(error) => {
                keyide_platform::debug_log::error(format!(
                    "切换规范插件 {plugin_id} 状态失败: {error}"
                ));
                return false;
            }
        }
    }
    let service = application.extension_hosts();
    let Some(descriptor) = service.descriptor(plugin_id) else {
        let is_builtin = application
            .plugin_catalog()
            .descriptors()
            .iter()
            .any(|descriptor| {
                descriptor.id.0 == plugin_id
                    && descriptor.origin == keyide_platform::plugin::PluginOrigin::Builtin
            });
        if !is_builtin {
            keyide_platform::debug_log::error(format!("切换插件状态失败: 未登记 {plugin_id}"));
            return false;
        }
        if let Err(error) = application.set_plugin_enabled(plugin_id, enabled) {
            keyide_platform::debug_log::error(format!(
                "持久化内置插件 {plugin_id} 启用状态失败: {error}"
            ));
            return false;
        }
        let state = if enabled { "已启用" } else { "已禁用" };
        let _ = application.logs().info(
            "plugin-manager",
            format!("内置插件 {plugin_id} {state}并持久化，下次装载生效"),
        );
        return true;
    };
    if let Err(error) = application.set_plugin_enabled(plugin_id, enabled) {
        keyide_platform::debug_log::error(format!(
            "持久化运行时插件 {plugin_id} 启用状态失败: {error}"
        ));
        return false;
    }
    if !enabled {
        stop_host(cx, plugin_id);
        service.withdraw_static_contributions(&application, plugin_id);
        service.clear_pending_commands(plugin_id);
        service.mark_host_stopped(plugin_id);
        if let Some(runtime) = ExtensionHostRuntime::global(cx) {
            publish(&runtime, cx);
        }
        let _ = application.logs().info(
            "extension-host",
            format!("运行时插件 {plugin_id} 已禁用并持久化，贡献已撤回"),
        );
        application.telemetry().record("extension_host.disabled");
        crate::actions::kernel::refresh_application_actions(cx);
        return true;
    }
    if descriptor.is_v2()
        && let Err(error) = service.materialize_static_contributions_for(&application, plugin_id)
    {
        service.mark_host_failed(plugin_id, format!("恢复静态贡献失败: {error}"));
        if let Some(runtime) = ExtensionHostRuntime::global(cx) {
            publish(&runtime, cx);
        }
        return false;
    }
    let disabled: BTreeSet<String> = application
        .disabled_plugin_ids()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let resolution = service.resolve_default_with_application(&application, &disabled);
    if !resolution.is_loaded(plugin_id) {
        let reason = resolution
            .failures
            .iter()
            .find(|failure| failure.plugin == plugin_id)
            .map(|failure| failure.message.clone())
            .or_else(|| {
                resolution
                    .disabled
                    .iter()
                    .find(|disabled| disabled.id == plugin_id)
                    .map(|disabled| format!("清单禁用原因: {:?}", disabled.reason))
            })
            .unwrap_or_else(|| "依赖或清单版本不满足".to_string());
        service.mark_host_failed(plugin_id, format!("无法启用: {reason}"));
        if let Some(runtime) = ExtensionHostRuntime::global(cx) {
            publish(&runtime, cx);
        }
        keyide_platform::debug_log::error(format!("启用运行时插件 {plugin_id} 失败: {reason}"));
        return false;
    }
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return false;
    };
    if runtime.is_managed(plugin_id) {
        return true;
    }
    let project = crate::host::host_project(cx).filter(Project::is_trusted);
    let ignored_dirs = scan_ignored_dirs(&application);
    let trigger = startup_trigger_for(
        &descriptor,
        project.as_ref().and_then(Project::root),
        &ignored_dirs,
    );
    let Some(trigger) = trigger else {
        service.mark_host_inactive(plugin_id);
        publish(&runtime, cx);
        let _ = application.logs().info(
            "extension-host",
            format!("运行时插件 {plugin_id} 已启用并恢复静态贡献（未激活）"),
        );
        application.telemetry().record("extension_host.enabled");
        crate::actions::kernel::refresh_application_actions(cx);
        return true;
    };
    match ensure_plugin_activated(
        cx,
        &application,
        &runtime,
        plugin_id,
        trigger,
        project.as_ref(),
    ) {
        Ok(()) => {
            let _ = application.logs().info(
                "extension-host",
                format!("运行时插件 {plugin_id} 已启用并持久化"),
            );
            application.telemetry().record("extension_host.enabled");
            true
        }
        Err(error) => {
            keyide_platform::debug_log::error(format!("启用运行时插件失败: {error}"));
            false
        }
    }
}

/// 退出时停止全部托管宿主（不触发窗口重绘）。
pub fn shutdown_all(cx: &mut App) {
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return;
    };
    let hosts: Vec<(String, ManagedHost)> = {
        let mut state = runtime.inner.borrow_mut();
        std::mem::take(&mut state.hosts).into_iter().collect()
    };
    if hosts.is_empty() {
        return;
    }
    let application = crate::host::current_application(cx);
    for (plugin_id, host) in hosts {
        dispose_managed_host(host);
        if let Some(application) = &application {
            let service = application.extension_hosts();
            service.withdraw_contributions(application, &plugin_id);
            service.mark_host_stopped(&plugin_id);
        }
    }
    runtime.inner.borrow_mut().revision += 1;
}

fn dispose_managed_host(mut host: ManagedHost) {
    if let Some(task) = host.handshake_task.take() {
        task.detach();
    }
    if let Some(task) = host.event_task.take() {
        task.detach();
    }
    host._applied = None;
    host.process.shutdown();
}

fn publish(runtime: &ExtensionHostRuntime, cx: &mut App) {
    runtime.inner.borrow_mut().revision += 1;
    cx.set_global(runtime.clone());
    cx.refresh_windows();
}
