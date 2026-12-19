//! 产品側 Extension Host 生命周期（INF-P2.2b）：按清单自动启动启用的外部宿主，
//! 完成 initialize 握手并装配贡献；监听宿主关闭/崩溃后撤回贡献并刷新动作表，
//! 支持停止/重启与退出时统一关闭。
//!
//! 平台 `ExtensionHostService` 负责清单/协议/贡献装配与状态快照；本模块只负责用
//! GPUI 执行器承载子进程并驱动生命周期。真实阻塞 IO 由 `ExtensionHostProcess`
//! 经 `ProcessService` 原始 stdio + dedicated 任务承担。

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use gpui_kit::{App, Global, Task};
use keyide_platform::application::Application;
use keyide_platform::extension_host::protocol::METHOD_INITIALIZE;
use keyide_platform::extension_host::{
    AppliedContributions, ExtensionHostClient, ExtensionHostProcess, HostError, HostEvent,
    InitializeResult, RuntimePluginDescriptor,
};
use keyide_platform::runtime::Runtime;
use serde_json::Value;

#[cfg(test)]
thread_local! {
    static TEST_IO_EXECUTOR: RefCell<Option<gpui_kit::BackgroundExecutor>> =
        const { RefCell::new(None) };
}

/// 测试注入真实平台执行器（`TestAppContext` 的协作式 dedicated 任务无法承载阻塞管道 IO）。
#[cfg(test)]
pub(crate) fn set_test_io_executor(executor: Option<gpui_kit::BackgroundExecutor>) {
    TEST_IO_EXECUTOR.with(|slot| *slot.borrow_mut() = executor);
}

fn host_runtime(cx: &App, application: &Application) -> Runtime {
    #[cfg(test)]
    if let Some(executor) = TEST_IO_EXECUTOR.with(|slot| slot.borrow().clone()) {
        return keyide_ui::runtime::dedicated_runtime(&executor);
    }
    application
        .runtime()
        .unwrap_or_else(|| keyide_ui::runtime::runtime(cx))
}

struct ManagedHost {
    instance_id: u64,
    process: ExtensionHostProcess,
    /// 持有设置变更订阅，宿主停止/失败时随记录释放。
    _applied: Option<AppliedContributions>,
    handshake_task: Option<Task<()>>,
    event_task: Option<Task<()>>,
}

#[derive(Default)]
struct RuntimeState {
    revision: u64,
    next_instance: u64,
    hosts: BTreeMap<String, ManagedHost>,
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

    #[cfg(test)]
    pub(crate) fn client_in(cx: &App, plugin_id: &str) -> Option<ExtensionHostClient> {
        let runtime = Self::global(cx)?;
        let state = runtime.inner.borrow();
        state.hosts.get(plugin_id).map(|host| host.process.client())
    }
}

/// 装配收尾时调用：安装全局运行时并按依赖解析结果自动启动启用的外部宿主。
/// 单个宿主启动失败只记失败状态与日志，不影响主进程和其它宿主。
pub fn install(cx: &mut App) {
    let runtime = ExtensionHostRuntime {
        inner: Rc::new(RefCell::new(RuntimeState::default())),
    };
    cx.set_global(runtime.clone());
    let Some(application) = crate::kernel::application(cx).cloned() else {
        crate::debug_log::error("Extension Host 自动启动跳过: Application 未装配");
        return;
    };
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
        crate::debug_log::error(format!("运行时插件解析失败: {failure}"));
    }
    let mut failed_hosts: BTreeSet<String> = BTreeSet::new();
    for descriptor in resolution.loaded {
        let failed_dependencies: Vec<&str> = descriptor
            .dependencies
            .iter()
            .filter(|dependency| !dependency.optional && failed_hosts.contains(&dependency.id))
            .map(|dependency| dependency.id.as_str())
            .collect();
        if !failed_dependencies.is_empty() {
            let message = format!("依赖宿主启动失败: {}", failed_dependencies.join(", "));
            application
                .extension_hosts()
                .mark_host_failed(&descriptor.id, message.clone());
            crate::debug_log::error(format!("启动扩展宿主 {} 跳过: {message}", descriptor.id));
            failed_hosts.insert(descriptor.id);
            continue;
        }
        if start_host(cx, application, runtime, &descriptor).is_err() {
            failed_hosts.insert(descriptor.id);
        }
    }
}

fn start_host(
    cx: &mut App,
    application: &Application,
    runtime: &ExtensionHostRuntime,
    descriptor: &RuntimePluginDescriptor,
) -> Result<(), String> {
    let plugin_id = descriptor.id.clone();
    if runtime.is_managed(&plugin_id) {
        return Err(format!("扩展宿主 {plugin_id} 已在运行"));
    }
    let service = application.extension_hosts();
    let params = match serde_json::to_value(service.initialize_params(descriptor)) {
        Ok(params) => params,
        Err(error) => {
            let message = format!("序列化 {plugin_id} 的初始化参数失败: {error}");
            service.mark_host_failed(&plugin_id, message.clone());
            publish(runtime, cx);
            return Err(message);
        }
    };
    service.mark_host_starting(&plugin_id);
    let io_runtime = host_runtime(cx, application);
    let (process, events) = match ExtensionHostProcess::spawn(&io_runtime, &descriptor.entry, None)
    {
        Ok(spawned) => spawned,
        Err(error) => {
            service.mark_host_failed(&plugin_id, error.to_string());
            application
                .telemetry()
                .record("extension_host.start_failed");
            let message = format!("启动扩展宿主 {plugin_id} 失败: {error}");
            crate::debug_log::error(message.clone());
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
        serde_json::from_value::<InitializeResult>(value)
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
                    let _ = application.logs().info(
                        "extension-host",
                        format!(
                            "扩展宿主 {plugin_id} 已就绪: {} {}",
                            result.host_name, result.host_version
                        ),
                    );
                    application.telemetry().record("extension_host.started");
                    crate::action::refresh_application_actions(cx);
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
    let Some(application) = crate::kernel::application(cx).cloned() else {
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
    application.telemetry().record("extension_host.failed");
    let _ = application.logs().error_with_fields(
        "extension-host",
        "扩展宿主失败，贡献已撤回",
        [
            ("plugin", plugin_id.to_string()),
            ("error", reason),
            ("withdrawn", withdrawn.to_string()),
            ("disposed", disposed.to_string()),
        ],
    );
    crate::action::refresh_application_actions(cx);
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

/// 停止指定宿主：结束进程、撤回全部贡献并刷新动作表；未托管时返回 false。
pub fn stop_host(cx: &mut App, plugin_id: &str) -> bool {
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return false;
    };
    let Some(host) = runtime.inner.borrow_mut().hosts.remove(plugin_id) else {
        return false;
    };
    dispose_managed_host(host);
    if let Some(application) = crate::kernel::application(cx).cloned() {
        let service = application.extension_hosts();
        service.withdraw_contributions(&application, plugin_id);
        service.mark_host_stopped(plugin_id);
        let _ = application.logs().info(
            "extension-host",
            format!("扩展宿主 {plugin_id} 已停止，贡献已撤回"),
        );
        application.telemetry().record("extension_host.stopped");
    }
    crate::action::refresh_application_actions(cx);
    publish(&runtime, cx);
    true
}

/// 手动重启指定宿主（失败后重试或重载贡献）；需要清单已登记且未被用户禁用。
pub fn restart_host(cx: &mut App, plugin_id: &str) -> bool {
    let Some(application) = crate::kernel::application(cx).cloned() else {
        return false;
    };
    let Some(descriptor) = application.extension_hosts().descriptor(plugin_id) else {
        crate::debug_log::error(format!("重启扩展宿主失败: 未登记 {plugin_id}"));
        return false;
    };
    if application
        .disabled_plugin_ids()
        .unwrap_or_default()
        .iter()
        .any(|id| id == plugin_id)
    {
        crate::debug_log::error(format!("扩展宿主 {plugin_id} 已被用户禁用，忽略重启"));
        return false;
    }
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return false;
    };
    if runtime.is_managed(plugin_id) {
        stop_host(cx, plugin_id);
    }
    match start_host(cx, &application, &runtime, &descriptor) {
        Ok(()) => true,
        Err(error) => {
            crate::debug_log::error(format!("重启扩展宿主失败: {error}"));
            false
        }
    }
}

/// 持久化启用/禁用运行时插件并同步宿主生命周期（设置「插件」页与后续管理入口共用）。
/// 禁用会停掉宿主并撤回全部贡献；启用会按当前依赖解析结果重新启动宿主。
pub fn set_enabled(cx: &mut App, plugin_id: &str, enabled: bool) -> bool {
    let Some(application) = crate::kernel::application(cx).cloned() else {
        return false;
    };
    let service = application.extension_hosts();
    let Some(descriptor) = service.descriptor(plugin_id) else {
        crate::debug_log::error(format!("切换运行时插件状态失败: 未登记 {plugin_id}"));
        return false;
    };
    if let Err(error) = application.set_plugin_enabled(plugin_id, enabled) {
        crate::debug_log::error(format!(
            "持久化运行时插件 {plugin_id} 启用状态失败: {error}"
        ));
        return false;
    }
    if !enabled {
        if !stop_host(cx, plugin_id)
            && let Some(runtime) = ExtensionHostRuntime::global(cx)
        {
            publish(&runtime, cx);
        }
        let _ = application.logs().info(
            "extension-host",
            format!("运行时插件 {plugin_id} 已禁用并持久化"),
        );
        application.telemetry().record("extension_host.disabled");
        return true;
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
        crate::debug_log::error(format!("启用运行时插件 {plugin_id} 失败: {reason}"));
        return false;
    }
    let Some(runtime) = ExtensionHostRuntime::global(cx) else {
        return false;
    };
    if runtime.is_managed(plugin_id) {
        return true;
    }
    match start_host(cx, &application, &runtime, &descriptor) {
        Ok(()) => {
            let _ = application.logs().info(
                "extension-host",
                format!("运行时插件 {plugin_id} 已启用并持久化"),
            );
            application.telemetry().record("extension_host.enabled");
            true
        }
        Err(error) => {
            crate::debug_log::error(format!("启用运行时插件失败: {error}"));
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
    let application = crate::kernel::application(cx).cloned();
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
