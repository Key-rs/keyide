//! INF-P2.2a 真实进程集成测试：用平台夹具二进制启动 Extension Host 子进程，
//! 验证 JSON-RPC framing 握手、贡献注册、命令转发、设置同步与崩溃隔离。
//!
//! 测试使用平台后端的真实 `BackgroundExecutor`（其 dedicated 任务是每条独立 OS 线程），
//! 与生产环境的进程 IO 调度一致；不依赖测试协作式调度器。

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use futures::executor::block_on;
use keyide_platform::Application;
use keyide_platform::commands::{CommandContext, CommandPlace, DATA_SELECTED_PATH};
use keyide_platform::extension_host::protocol::METHOD_INITIALIZE;
use keyide_platform::extension_host::{
    ExtensionHostClient, ExtensionHostProcess, HostError, HostEventStream, HostStatus,
    InitializeResult, RuntimeHostEntry, RuntimePermission, RuntimePluginDescriptor,
};
use keyide_platform::runtime::{
    BoxFuture, LocalBoxFuture, Runtime, RuntimeContext, RuntimeExecutor, RuntimeTask,
};
use keyide_platform::settings::SettingScope;
use serde_json::{Value, json};

const FIXTURE_BIN: &str = env!("CARGO_BIN_EXE_keyide-extension-host-fixture");

/// 取平台后端的真实执行器（dedicated 任务各占一条 OS 线程，与生产进程 IO 调度一致）。
///
/// `WindowsPlatform` 持有绑定创建线程的前台执行器（系统通知任务），若平台被最后一个
/// dedicated 线程释放会在 drop 时触发 GPUI 线程亲和断言；测试进程生命周期内故意保留平台。
fn platform_executor() -> gpui_kit::BackgroundExecutor {
    let platform = gpui_kit::platform::current_platform(true);
    let executor = platform.background_executor();
    Box::leak(Box::new(platform));
    executor
}

struct PlatformRuntime {
    background: gpui_kit::BackgroundExecutor,
}

impl RuntimeExecutor for PlatformRuntime {
    fn spawn_background(&self, future: BoxFuture<'static, ()>) -> RuntimeTask {
        RuntimeTask::new(self.background.spawn(future))
    }

    fn spawn_dedicated(
        &self,
        make: Box<dyn FnOnce() -> LocalBoxFuture<'static, ()> + Send + 'static>,
    ) -> RuntimeTask {
        let task = self
            .background
            .scheduler_executor()
            .spawn_dedicated(move |_| make());
        RuntimeTask::new(task)
    }

    fn spawn_foreground(&self, _future: LocalBoxFuture<'static, ()>) -> RuntimeTask {
        panic!("集成测试运行时只承载专用线程任务")
    }

    fn with_foreground_context(&self, _callback: &mut dyn FnMut(&mut RuntimeContext<'_>)) {
        panic!("集成测试运行时没有前台上下文")
    }
}

/// 本测试的最小中性运行时适配：桥接真实平台执行器。
fn platform_runtime() -> Runtime {
    Runtime::new(PlatformRuntime {
        background: platform_executor(),
    })
}

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "keyide-ext-host-process-{}-{tag}",
        std::process::id()
    ))
}

fn declare_extension_points(application: &Application) {
    keyide_platform::commands::declare_extensions(application).expect("命令 EP");
    keyide_platform::settings_pages::declare_extensions(application).expect("设置页 EP");
    keyide_platform::ui::settings::declare_extensions(application).expect("统一设置 EP");
    application
        .extensions()
        .declare(&keyide_platform::language::LANGUAGE_EP)
        .expect("语言 EP");
    keyide_platform::debugger::declare_extensions(application).expect("调试适配器 EP");
}

fn wait_for(description: &str, predicate: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if predicate() {
            return;
        }
        if Instant::now() >= deadline {
            panic!("等待条件超时: {description}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct FixtureHost {
    _process: ExtensionHostProcess,
    client: ExtensionHostClient,
    _events: HostEventStream,
}

impl FixtureHost {
    fn spawn(args: &[&str]) -> Self {
        let entry = RuntimeHostEntry::new(FIXTURE_BIN).with_args(args.iter().copied());
        let runtime = platform_runtime();
        let (process, events) =
            ExtensionHostProcess::spawn(&runtime, &entry, None).expect("启动夹具宿主");
        let client = process.client();
        Self {
            _process: process,
            client,
            _events: events,
        }
    }

    fn client(&self) -> ExtensionHostClient {
        self.client.clone()
    }
}

struct TestCommandContext<'a> {
    application: &'a Application,
    project: Option<&'a keyide_platform::Project>,
    place: Option<CommandPlace>,
    data: BTreeMap<String, String>,
}

impl CommandContext for TestCommandContext<'_> {
    fn application(&self) -> &Application {
        self.application
    }

    fn project(&self) -> Option<&keyide_platform::Project> {
        self.project
    }

    fn place(&self) -> Option<CommandPlace> {
        self.place
    }

    fn data(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }
}

fn fixture_descriptor(entry: &RuntimeHostEntry) -> RuntimePluginDescriptor {
    RuntimePluginDescriptor::new(
        "fixture.process.host",
        "Fixture Process Host",
        "0.1.0",
        entry.program.clone(),
    )
    .with_entry(entry.clone())
    .with_permission(RuntimePermission::Command)
    .with_permission(RuntimePermission::Settings)
    .with_permission(RuntimePermission::Language)
    .with_permission(RuntimePermission::DebugAdapter)
}

#[test]
fn fixture_extension_host_process_handshakes_contributes_syncs_and_isolates_crash() {
    let root = temp_root("full");
    let application = Application::new(&root);
    declare_extension_points(&application);
    let service = application.extension_hosts();
    let entry = RuntimeHostEntry::new(FIXTURE_BIN);
    let descriptor = fixture_descriptor(&entry);
    service
        .register_descriptor(descriptor.clone())
        .expect("登记夹具宿主清单");
    let host = FixtureHost::spawn(&[]);
    let client = host.client();

    let initialize = client.request(
        METHOD_INITIALIZE,
        serde_json::to_value(service.initialize_params(&descriptor)).expect("序列化初始化参数"),
    );
    let response = block_on(initialize).expect("initialize 请求成功");
    let result: InitializeResult = serde_json::from_value(response).expect("解析 initialize 结果");
    assert_eq!(result.host_name, "keyide-fixture-host");
    assert_eq!(result.host_version, "0.1.0");
    assert_eq!(result.api_version, 1);
    assert_eq!(result.contributions.commands.len(), 1);

    let applied = service
        .apply_contributions(&application, &descriptor, &client, &result)
        .expect("应用夹具贡献");
    assert_eq!(applied.command_ids, vec!["fixture.hello"]);
    assert_eq!(
        applied.setting_keys,
        vec!["fixture.greeting", "fixture.mode"]
    );
    assert_eq!(applied.language_ids, vec!["fixture-lang"]);
    assert_eq!(applied.debug_adapter_ids, vec!["fixture-debug"]);
    let snapshot = service.host("fixture.process.host").expect("宿主快照");
    assert_eq!(snapshot.status, HostStatus::Running);
    assert_eq!(snapshot.command_count, 1);
    assert_eq!(snapshot.setting_count, 2);
    assert_eq!(snapshot.language_count, 1);
    assert_eq!(snapshot.debug_adapter_count, 1);

    // 断言贡献落到平台注册表/扩展点。
    let language = application
        .services()
        .get::<keyide_platform::language::LanguageRegistry>()
        .expect("LanguageRegistry")
        .descriptor("fixture-lang")
        .expect("夹具语言");
    assert_eq!(
        language
            .server
            .as_ref()
            .map(|server| server.command.as_str()),
        Some("fixture-lsp")
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("fixture.mode")
            .expect("默认设置值"),
        json!("safe")
    );
    assert!(
        keyide_platform::debugger::adapters(&application)
            .iter()
            .any(|adapter| adapter.id == "fixture-debug")
    );

    // 命令 handler 向真实宿主进程发送 command/execute，宿主回写日志通知。
    let commands = application
        .extensions()
        .items(&keyide_platform::commands::COMMAND_EP);
    let command = commands
        .iter()
        .find(|entry| entry.value.id == "fixture.hello")
        .expect("夹具命令贡献");
    let project = application.open_project("demo");
    let mut context = TestCommandContext {
        application: &application,
        project: Some(&project),
        place: Some(CommandPlace::ActionSearch),
        data: BTreeMap::from([(DATA_SELECTED_PATH.to_string(), "/tmp/demo.rs".to_string())]),
    };
    command.value.execute(&mut context);
    wait_for("宿主收到命令并回写日志", || {
        client
            .logs()
            .iter()
            .any(|line| line.contains("executed fixture.hello"))
    });

    // 初始配置同步到达宿主；修改设置后再次推送 didChangeConfiguration。
    wait_for("宿主收到初始配置", || {
        client
            .logs()
            .iter()
            .any(|line| line.contains("config:fixture.greeting=hello"))
    });
    application
        .settings_service()
        .set_raw(
            "fixture.greeting",
            SettingScope::Application,
            json!("updated"),
        )
        .expect("修改宿主设置");
    wait_for("宿主收到设置变更", || {
        client
            .logs()
            .iter()
            .any(|line| line.contains("config:fixture.greeting=updated"))
    });
    assert_eq!(
        application
            .settings_service()
            .get_raw("fixture.greeting")
            .unwrap(),
        json!("updated")
    );

    // 模拟宿主崩溃：未完成请求失败为 Closed，连接关闭，主进程/服务不受影响。
    let crash_result = block_on(client.request("fixture/crash", Value::Null));
    assert!(
        matches!(crash_result, Err(HostError::Closed(_))),
        "宿主崩溃应让待响应请求返回 Closed: {crash_result:?}"
    );
    wait_for("客户端标记关闭", || client.is_closed());
    assert!(client.closed_reason().is_some());
    service.mark_host_failed(
        "fixture.process.host",
        client.closed_reason().unwrap_or_default(),
    );
    assert_eq!(
        service.host("fixture.process.host").unwrap().status,
        HostStatus::Failed
    );
    // 崩溃后后续请求立即失败，不 panic，也不影响已注册平台贡献与其它平台功能。
    let late = block_on(client.request("fixture/echo", Value::Null));
    assert!(matches!(late, Err(HostError::Closed(_))));
    assert_eq!(
        application
            .settings_service()
            .get_raw("fixture.greeting")
            .unwrap(),
        json!("updated")
    );
    drop(applied);
    drop(host);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn fixture_extension_host_crash_during_initialize_fails_handshake() {
    let host = FixtureHost::spawn(&["--crash-on-initialize"]);
    let client = host.client();
    let service = Application::new(temp_root("crash-init")).extension_hosts();
    let descriptor = fixture_descriptor(&RuntimeHostEntry::new(FIXTURE_BIN));
    let initialize = client.request(
        METHOD_INITIALIZE,
        serde_json::to_value(service.initialize_params(&descriptor)).unwrap(),
    );
    let result = block_on(initialize);
    assert!(
        matches!(result, Err(HostError::Closed(_))),
        "initialize 期间宿主退出应返回 Closed: {result:?}"
    );
    assert!(client.is_closed());
    assert_eq!(service.hosts(), Vec::new(), "握手失败不应登记 Running 宿主");
}

#[test]
fn spawning_a_missing_extension_host_reports_spawn_error() {
    let runtime = platform_runtime();
    let missing = RuntimeHostEntry::new("keyide-definitely-missing-extension-host");
    match ExtensionHostProcess::spawn(&runtime, &missing, None) {
        Err(HostError::Spawn(message)) => {
            assert!(message.contains("keyide-definitely-missing-extension-host"));
        }
        Err(other) => panic!("应返回 Spawn 错误: {other:?}"),
        Ok(_) => panic!("缺失宿主不该启动成功"),
    }
}
