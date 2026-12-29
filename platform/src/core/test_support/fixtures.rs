//! 通用测试夹具（INF-P1.6）：临时工程/设置、异步 Deferred、事件记录器与插件装载 harness。
//!
//! 全部夹具仅依赖平台自身与标准库，可被平台契约测试、产品集成测试与基准复用。

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use futures::channel::oneshot;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::application::{Application, Project, ProjectError};
use crate::extensions::{ExtensionEntry, ExtensionPoint};
use crate::plugin::{Plugin, PluginLoadReport};
use crate::settings::{SettingKey, SettingScope, SettingsError, SettingsService, SettingsStore};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

fn unique_temp_base(tag: &str) -> PathBuf {
    let safe: String = tag
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    std::env::temp_dir().join(format!("keyide-test-support-{pid}-{id}-{safe}"))
}

/// 隔离的临时工程：`root/`（工程根）与 `config/`（应用配置根），Drop 时清理。
pub struct TempProject {
    base: PathBuf,
    root: PathBuf,
    config_dir: PathBuf,
}

impl TempProject {
    pub fn new(tag: &str) -> Self {
        let base = unique_temp_base(tag);
        if base.exists() {
            let _ = std::fs::remove_dir_all(&base);
        }
        let root = base.join("project");
        let config_dir = base.join("config");
        std::fs::create_dir_all(&root).expect("创建临时工程根");
        std::fs::create_dir_all(&config_dir).expect("创建临时配置目录");
        Self {
            base,
            root,
            config_dir,
        }
    }

    pub fn base_dir(&self) -> &Path {
        &self.base
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// 绝对路径：`root/relative`。
    pub fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.root.join(relative)
    }

    pub fn create_dir(&self, relative: impl AsRef<Path>) -> PathBuf {
        let path = self.path(relative);
        std::fs::create_dir_all(&path).expect("创建临时目录");
        path
    }

    /// 写入 UTF-8 文本文件（自动创建父目录），返回绝对路径。
    pub fn write(&self, relative: impl AsRef<Path>, text: &str) -> PathBuf {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("创建临时文件父目录");
        }
        std::fs::write(&path, text).expect("写入临时文件");
        path
    }

    pub fn write_bytes(&self, relative: impl AsRef<Path>, bytes: &[u8]) -> PathBuf {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("创建临时文件父目录");
        }
        std::fs::write(&path, bytes).expect("写入临时字节文件");
        path
    }

    pub fn read(&self, relative: impl AsRef<Path>) -> String {
        std::fs::read_to_string(self.path(relative)).expect("读取临时文件")
    }

    pub fn exists(&self, relative: impl AsRef<Path>) -> bool {
        self.path(relative).exists()
    }

    /// 打开关联到此临时配置目录的 Application（尚未打开工程）。
    pub fn application(&self) -> Application {
        Application::new(&self.config_dir)
    }

    /// 创建 Application 并打开此临时文件夹工程。
    pub fn open_folder(&self) -> Result<(Application, Project), ProjectError> {
        let application = self.application();
        let project = application.open_folder(&self.root)?;
        Ok((application, project))
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

/// 临时设置服务（应用层存储落在 `TempProject::config_dir/options`）。
pub struct TempSettings {
    temp: TempProject,
    service: SettingsService,
}

impl TempSettings {
    pub fn new(tag: &str) -> Self {
        let temp = TempProject::new(tag);
        let service = SettingsService::new();
        service.attach_store(
            SettingScope::Application,
            SettingsStore::new(temp.config_dir().join(crate::application::OPTIONS_DIR)),
        );
        Self { temp, service }
    }

    pub fn temp(&self) -> &TempProject {
        &self.temp
    }

    pub fn service(&self) -> &SettingsService {
        &self.service
    }

    pub fn path(&self) -> PathBuf {
        self.temp.config_dir().join(crate::application::OPTIONS_DIR)
    }

    pub fn register<T>(&self, key: &SettingKey<T>) -> Result<(), SettingsError>
    where
        T: Clone + Serialize + DeserializeOwned + 'static,
    {
        self.service.register(key)
    }
}

/// 异步确定性夹具：手动 resolve 的 oneshot future；drop handle/future 可模拟取消。
pub struct Deferred<T> {
    pub future: DeferredFuture<T>,
    pub handle: DeferredHandle<T>,
}

impl<T> Deferred<T> {
    pub fn new() -> Self {
        let (sender, receiver) = oneshot::channel();
        Self {
            future: DeferredFuture { receiver },
            handle: DeferredHandle {
                sender: Some(sender),
            },
        }
    }
}

impl<T> Default for Deferred<T> {
    fn default() -> Self {
        Self::new()
    }
}

pub struct DeferredFuture<T> {
    receiver: oneshot::Receiver<T>,
}

impl<T> Future for DeferredFuture<T> {
    type Output = Option<T>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match Pin::new(&mut self.receiver).poll(cx) {
            Poll::Ready(Ok(value)) => Poll::Ready(Some(value)),
            Poll::Ready(Err(_)) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }
}

pub struct DeferredHandle<T> {
    sender: Option<oneshot::Sender<T>>,
}

impl<T> DeferredHandle<T> {
    /// 解析结果；返回 false 表示 future 已被取消/drop。
    pub fn resolve(mut self, value: T) -> bool {
        self.sender
            .take()
            .is_some_and(|sender| sender.send(value).is_ok())
    }

    pub fn is_resolved(&self) -> bool {
        self.sender.is_none()
    }
}

/// 线程安全事件记录器：测试中把回调事件收集为有序快照。
pub struct EventRecorder<E> {
    events: Arc<Mutex<Vec<E>>>,
}

impl<E> Clone for EventRecorder<E> {
    fn clone(&self) -> Self {
        Self {
            events: Arc::clone(&self.events),
        }
    }
}

impl<E> Default for EventRecorder<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E> EventRecorder<E> {
    pub fn new() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn record(&self, event: E) {
        self.events
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(event);
    }

    pub fn record_all(&self, events: impl IntoIterator<Item = E>) {
        self.events
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend(events);
    }

    pub fn len(&self) -> usize {
        self.events
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&self) {
        self.events
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
    }

    pub fn snapshot(&self) -> Vec<E>
    where
        E: Clone,
    {
        self.events
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    pub fn drain(&self) -> Vec<E> {
        std::mem::take(
            &mut *self
                .events
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        )
    }
}

/// 插件装载 harness：临时 Application + 扩展点声明 + 贡献/失败清单查询。
pub struct PluginHarness {
    temp: TempProject,
    application: Application,
    report: Option<PluginLoadReport>,
}

impl PluginHarness {
    pub fn new(tag: &str) -> Self {
        let temp = TempProject::new(tag);
        let application = temp.application();
        Self {
            temp,
            application,
            report: None,
        }
    }

    pub fn temp(&self) -> &TempProject {
        &self.temp
    }

    pub fn root(&self) -> &Path {
        self.temp.root()
    }

    pub fn config_dir(&self) -> &Path {
        self.temp.config_dir()
    }

    pub fn application(&self) -> &Application {
        &self.application
    }

    pub fn declare<T: 'static>(&self, point: &ExtensionPoint<T>) -> &Self {
        self.application
            .extensions()
            .declare(point)
            .expect("声明测试扩展点");
        self
    }

    /// 装载插件并保留最近报告。
    pub fn load(&mut self, plugins: &[&dyn Plugin]) -> PluginLoadReport {
        let report = self.application.load_plugins(plugins);
        self.report = Some(report.clone());
        report
    }

    pub fn report(&self) -> Option<&PluginLoadReport> {
        self.report.as_ref()
    }

    pub fn open_folder(&self) -> Result<Project, ProjectError> {
        self.application.open_folder(self.temp.root())
    }

    pub fn contributions<T: 'static>(&self, point: &ExtensionPoint<T>) -> Vec<ExtensionEntry<T>> {
        self.application.extensions().items(point)
    }

    pub fn contribution_count<T: 'static>(&self, point: &ExtensionPoint<T>) -> usize {
        self.contributions(point).len()
    }
}

/// 断言扩展点贡献条数与声明状态（契约测试套件辅助）。
pub fn assert_extension_contract<T: 'static>(
    harness: &PluginHarness,
    point: &ExtensionPoint<T>,
    expected: usize,
) {
    assert!(
        harness.application().extensions().is_declared(point.id()),
        "扩展点 {} 应已声明",
        point.id()
    );
    assert_eq!(
        harness.contribution_count(point),
        expected,
        "扩展点 {} 贡献条数不符",
        point.id()
    );
}
