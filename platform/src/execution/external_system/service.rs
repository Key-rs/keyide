//! External System 同步服务（INF-P1.2b）：Project 级状态机 + 后台任务 + 进度 + 取消/重试 +
//! 结构化诊断 + 生成/排除目录写入工作区模型。
//!
//! 状态机：`Idle -> Running -> Succeeded | Failed | Cancelled`；取消时 `Running -> Cancelling
//! -> Cancelled`。新同步会取代进行中的旧同步（generation 防过期结果回写），重试沿用上次
//! 的系统与选项并递增 attempt。成功后把结果写回 `ProjectModel`（含生成/排除目录与工具链），
//! 通过 `PROJECT_MODEL_CHANGED` 驱动索引/树/语言；失败经 `ErrorBoundary` 记录日志与通知。

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use futures::StreamExt as _;
use futures::channel::mpsc;

use crate::application::Application;
use crate::bus::{MessageBus, Subscription, Topic};
use crate::diagnostics::ErrorBoundary;
use crate::logging::LogLevel;
use crate::notifications::BUILD_GROUP;
use crate::project_model::{
    ProjectModel, ProjectModelSnapshot, SourceRoot, Toolchain, WorkspaceModel,
};
use crate::project_trust::ProjectTrust;
use crate::readiness::{ReadinessKind, ReadinessTracker};
use crate::runtime::Runtime;
use crate::settings::SettingsSubscription;
use crate::tasks::{
    CancelToken, ProgressReporter, ProgressSnapshot, TaskError, TaskHandle, TaskOutcome,
    TaskService,
};

use super::{
    ExternalProjectSystem, ImportError, ImportOptions, ImportRequest, ImportResult, SyncDiagnostic,
    SyncDiagnosticSeverity, detect,
};

/// 同步状态快照 Topic（同步总线，供状态栏/诊断/插件订阅）。
pub const EXTERNAL_SYNC_CHANGED: Topic<SyncSnapshot> = Topic::new("external-system.sync.changed");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyncStatus {
    #[default]
    Idle,
    Running,
    Cancelling,
    Succeeded,
    Failed,
    Cancelled,
}

impl SyncStatus {
    pub fn is_running(self) -> bool {
        matches!(self, Self::Running | Self::Cancelling)
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

/// 单次/最近一次同步的完整状态快照。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncSnapshot {
    pub generation: u64,
    pub attempt: u32,
    pub status: SyncStatus,
    pub system_id: Option<String>,
    pub system_name: Option<String>,
    pub progress: ProgressSnapshot,
    pub diagnostics: Vec<SyncDiagnostic>,
    pub error: Option<String>,
    /// 外部系统产出的中性产物路径表（原样透传）。
    pub artifacts: BTreeMap<String, PathBuf>,
    pub generated_dirs: Vec<PathBuf>,
    pub excluded_dirs: Vec<PathBuf>,
}

impl SyncSnapshot {
    pub fn system_name(&self) -> Option<&str> {
        self.system_name.as_deref()
    }

    pub fn warnings(&self) -> Vec<String> {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity != SyncDiagnosticSeverity::Info)
            .map(|diagnostic| diagnostic.message.clone())
            .collect()
    }
}

/// 同步操作入口错误（状态机拒绝非法转换）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    NoProjectRoot,
    UntrustedWorkspace,
    NoSystem,
    AlreadyRunning,
    NoPreviousSync,
    NotRetryable(SyncStatus),
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProjectRoot => f.write_str("当前工程没有根目录，无法同步外部构建系统"),
            Self::UntrustedWorkspace => {
                f.write_str("External project sync requires a trusted workspace")
            }
            Self::NoSystem => f.write_str("当前工程没有可导入的外部构建系统"),
            Self::AlreadyRunning => f.write_str("外部构建系统正在同步"),
            Self::NoPreviousSync => f.write_str("尚未同步过外部构建系统，无法重试"),
            Self::NotRetryable(status) => write!(f, "当前同步状态 {status:?} 不可重试"),
        }
    }
}

impl std::error::Error for SyncError {}

/// 同步状态异步事件流（产品 Targets/状态栏消费，不依赖宿主 UI 类型）。
pub struct SyncEventStream {
    receiver: mpsc::UnboundedReceiver<SyncSnapshot>,
}

impl SyncEventStream {
    pub async fn next(&mut self) -> Option<SyncSnapshot> {
        self.receiver.next().await
    }
}

struct ActiveSync {
    generation: u64,
    task: TaskHandle<ImportResult>,
}

struct SyncCompletion<'a> {
    generation: u64,
    result: Option<ImportResult>,
    outcome: &'a TaskOutcome,
    import_error: Option<ImportError>,
    trust_revoked: bool,
}

struct LastRequest {
    system: Arc<dyn ExternalProjectSystem>,
    options: ImportOptions,
}

struct SyncInner {
    application: Application,
    project_root: Option<PathBuf>,
    tasks: TaskService,
    readiness: ReadinessTracker,
    model: Rc<ProjectModel>,
    bus: MessageBus,
    state: RefCell<SyncSnapshot>,
    progress: RefCell<ProgressReporter>,
    active: RefCell<Option<ActiveSync>>,
    last_request: RefCell<Option<LastRequest>>,
    generation: Cell<u64>,
    revocation: RefCell<CancelToken>,
    streams: RefCell<Vec<mpsc::UnboundedSender<SyncSnapshot>>>,
}

/// Project 级 External System 同步服务；克隆共享同一状态机。
#[derive(Clone)]
pub struct ExternalSystemService {
    inner: Rc<SyncInner>,
    trust: Option<Rc<ProjectTrust>>,
    _trust_subscription: Option<Rc<SettingsSubscription>>,
}

impl ExternalSystemService {
    pub(crate) fn new(
        application: Application,
        project_root: Option<PathBuf>,
        tasks: TaskService,
        readiness: ReadinessTracker,
        model: Rc<ProjectModel>,
        bus: MessageBus,
    ) -> Self {
        Self {
            inner: Rc::new(SyncInner {
                application,
                project_root,
                tasks,
                readiness,
                model,
                bus,
                state: RefCell::new(SyncSnapshot::default()),
                progress: RefCell::new(ProgressReporter::new()),
                active: RefCell::new(None),
                last_request: RefCell::new(None),
                generation: Cell::new(0),
                revocation: RefCell::new(CancelToken::new()),
                streams: RefCell::new(Vec::new()),
            }),
            trust: None,
            _trust_subscription: None,
        }
    }

    pub(super) fn with_trust(mut self, trust: Rc<ProjectTrust>) -> Self {
        let weak_inner = Rc::downgrade(&self.inner);
        let weak_trust = Rc::downgrade(&trust);
        let subscription = trust.subscribe(move || {
            if let Some(trust) = weak_trust.upgrade()
                && !trust.is_trusted()
                && let Some(inner) = weak_inner.upgrade()
            {
                // Do not publish a sync event from a synchronous settings callback.
                let cancel = inner.revocation.borrow().clone();
                cancel.cancel();
            }
        });
        self.trust = Some(trust);
        self._trust_subscription = Some(Rc::new(subscription));
        self
    }

    fn check_trust(&self) -> Result<(), SyncError> {
        if self.trust.as_ref().is_some_and(|trust| !trust.is_trusted()) {
            Err(SyncError::UntrustedWorkspace)
        } else {
            Ok(())
        }
    }

    pub fn project_root(&self) -> Option<&std::path::Path> {
        self.inner.project_root.as_deref()
    }

    /// 当前状态快照（Running 时实时合并进度上报器最新快照）。
    pub fn state(&self) -> SyncSnapshot {
        let mut snapshot = self.inner.state.borrow().clone();
        snapshot.progress = self.inner.progress.borrow().snapshot();
        snapshot
    }

    pub fn status(&self) -> SyncStatus {
        self.inner.state.borrow().status
    }

    pub fn is_running(&self) -> bool {
        self.status().is_running()
    }

    pub fn is_idle(&self) -> bool {
        self.status() == SyncStatus::Idle
    }

    pub fn can_retry(&self) -> bool {
        self.check_trust().is_ok()
            && matches!(self.status(), SyncStatus::Failed | SyncStatus::Cancelled)
            && self.inner.last_request.borrow().is_some()
    }

    /// 订阅同步状态变更（异步事件流；供产品运行时观察并刷新 UI）。
    pub fn event_stream(&self) -> SyncEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.streams.borrow_mut().push(sender);
        SyncEventStream { receiver }
    }

    /// 订阅同步状态变更（同步总线）。
    pub fn subscribe(&self, handler: impl Fn(&SyncSnapshot) + 'static) -> Subscription {
        self.inner.bus.subscribe(&EXTERNAL_SYNC_CHANGED, handler)
    }

    /// 检测并同步当前工程：选取第一个声明可导入的外部系统，以新 generation 启动后台任务。
    pub fn start(&self, runtime: &Runtime, options: ImportOptions) -> Result<u64, SyncError> {
        self.check_trust()?;
        let root = self
            .inner
            .project_root
            .clone()
            .ok_or(SyncError::NoProjectRoot)?;
        let system = detect(&self.inner.application, &root).ok_or(SyncError::NoSystem)?;
        self.start_with(runtime, system, options)
    }

    /// 指定外部系统启动同步（调用方负责选择系统；仍要求工程有根目录）。
    pub fn start_with(
        &self,
        runtime: &Runtime,
        system: Arc<dyn ExternalProjectSystem>,
        options: ImportOptions,
    ) -> Result<u64, SyncError> {
        self.begin_sync(runtime, system, options, 1)
    }

    /// 重试上次失败/取消的同步：沿用上次的系统与选项，attempt 递增。
    pub fn retry(&self, runtime: &Runtime) -> Result<u64, SyncError> {
        self.check_trust()?;
        let status = self.status();
        if status.is_running() {
            return Err(SyncError::AlreadyRunning);
        }
        if !matches!(status, SyncStatus::Failed | SyncStatus::Cancelled) {
            return Err(SyncError::NotRetryable(status));
        }
        let (system, options) = {
            let last = self.inner.last_request.borrow();
            let last = last.as_ref().ok_or(SyncError::NoPreviousSync)?;
            (last.system.clone(), last.options.clone())
        };
        let attempt = self.inner.state.borrow().attempt.saturating_add(1).max(1);
        self.begin_sync(runtime, system, options, attempt)
    }

    /// 请求取消进行中的同步：`Running -> Cancelling`，任务协作取消/进程树清理后进入 `Cancelled`。
    pub fn cancel(&self) -> bool {
        let mut transitioned = false;
        {
            let mut state = self.inner.state.borrow_mut();
            match state.status {
                SyncStatus::Running => {
                    state.status = SyncStatus::Cancelling;
                    transitioned = true;
                }
                SyncStatus::Cancelling => {}
                _ => return false,
            }
        }
        if !transitioned {
            return false;
        }
        if let Some(active) = self.inner.active.borrow().as_ref() {
            active.task.cancel();
        }
        self.publish();
        true
    }

    fn begin_sync(
        &self,
        runtime: &Runtime,
        system: Arc<dyn ExternalProjectSystem>,
        options: ImportOptions,
        attempt: u32,
    ) -> Result<u64, SyncError> {
        self.check_trust()?;
        let root = self
            .inner
            .project_root
            .clone()
            .ok_or(SyncError::NoProjectRoot)?;
        let generation = self.inner.generation.get().wrapping_add(1);
        self.inner.generation.set(generation);
        let revocation = CancelToken::new();
        *self.inner.revocation.borrow_mut() = revocation.clone();

        // 新同步取代正在进行的旧同步：取消旧任务；其完成回调因 generation 过期被忽略。
        let previous = self.inner.active.borrow_mut().take();
        if let Some(previous) = previous {
            previous.task.cancel();
        }

        let system_id = system.id().to_string();
        let system_name = system.display_name().to_string();
        *self.inner.last_request.borrow_mut() = Some(LastRequest {
            system: system.clone(),
            options: options.clone(),
        });

        let progress = ProgressReporter::new();
        progress.set_cancellable(true);
        progress.set_stage("导入构建工程");
        *self.inner.progress.borrow_mut() = progress.clone();
        {
            let mut state = self.inner.state.borrow_mut();
            *state = SyncSnapshot {
                generation,
                attempt,
                status: SyncStatus::Running,
                system_id: Some(system_id.clone()),
                system_name: Some(system_name.clone()),
                progress: ProgressSnapshot::default(),
                diagnostics: Vec::new(),
                error: None,
                artifacts: BTreeMap::new(),
                generated_dirs: Vec::new(),
                excluded_dirs: Vec::new(),
            };
        }
        self.publish();

        let guard = self.inner.readiness.begin(ReadinessKind::Importing);
        let request = ImportRequest::new(root, options);
        let tasks = self.inner.tasks.clone();
        let service_for_completion = self.clone();
        let progress_work = progress.clone();
        let system_work = system.clone();
        let request_work = request.clone();
        let last_error: Arc<Mutex<Option<ImportError>>> = Arc::new(Mutex::new(None));
        let last_error_work = Arc::clone(&last_error);
        let system_id_done = system_id.clone();
        let system_name_done = system_name.clone();
        let revocation_work = revocation.clone();

        let handle = tasks.spawn_with_completion(
            runtime,
            "导入构建工程",
            move |cancel, task_progress| {
                progress_work.mirror_to(task_progress);
                let system = system_work.clone();
                async move {
                    // Either project trust revocation or normal task cancellation stops the import.
                    let import_cancel = CancelToken::new();
                    let task_cancel = import_cancel.clone();
                    let _task_cancel = cancel.on_cancel(move || task_cancel.cancel());
                    let trust_cancel = import_cancel.clone();
                    let _trust_cancel = revocation_work.on_cancel(move || trust_cancel.cancel());
                    import_cancel.check()?;
                    match system.import_with_progress(&request_work, &import_cancel, &progress_work)
                    {
                        Ok(result) => {
                            progress_work.set_stage("应用工程模型");
                            progress_work.set_progress(1, Some(1));
                            Ok(result)
                        }
                        Err(ImportError::Cancelled) => Err(TaskError::Cancelled),
                        Err(error) => {
                            if let Ok(mut slot) = last_error_work.lock() {
                                *slot = Some(error.clone());
                            }
                            Err(TaskError::Failed(error.to_string()))
                        }
                    }
                }
            },
            move |_app, result, outcome| {
                drop(guard);
                if service_for_completion.inner.generation.get() != generation {
                    return;
                }
                let error = last_error.lock().ok().and_then(|mut slot| slot.take());
                service_for_completion.finish_sync(
                    &system_id_done,
                    &system_name_done,
                    SyncCompletion {
                        generation,
                        result: result.cloned(),
                        outcome,
                        import_error: error,
                        trust_revoked: revocation.is_cancelled()
                            || service_for_completion.check_trust().is_err(),
                    },
                );
            },
        );

        *self.inner.active.borrow_mut() = Some(ActiveSync {
            generation,
            task: handle,
        });
        Ok(generation)
    }

    fn finish_sync(&self, system_id: &str, system_name: &str, completion: SyncCompletion<'_>) {
        let SyncCompletion {
            generation,
            result,
            outcome,
            import_error,
            trust_revoked,
        } = completion;
        let active = {
            let mut active = self.inner.active.borrow_mut();
            match active.as_ref() {
                Some(current) if current.generation == generation => active.take(),
                _ => None,
            }
        };
        if active.is_none() {
            return;
        }

        let attempt = self.inner.state.borrow().attempt;
        let cancelling = self.inner.state.borrow().status == SyncStatus::Cancelling;
        let cancelled = trust_revoked || cancelling || matches!(outcome, TaskOutcome::Cancelled);
        let progress = self.inner.progress.borrow().clone();
        let logs = self.inner.application.logs();

        let (status, diagnostics, error_message, artifacts, generated_dirs, excluded_dirs) =
            if cancelled {
                progress.set_stage("已取消");
                if !trust_revoked {
                    self.inner.model.clear();
                }
                let _ = logs.log_with_fields(
                    LogLevel::Info,
                    "external.sync",
                    "外部构建系统同步已取消",
                    [
                        ("system", system_id.to_string()),
                        ("attempt", attempt.to_string()),
                    ],
                );
                (
                    SyncStatus::Cancelled,
                    Vec::new(),
                    Some("导入已取消".to_string()),
                    BTreeMap::new(),
                    Vec::new(),
                    Vec::new(),
                )
            } else if let Some(import_result) = result {
                let diagnostics = normalize_diagnostics(system_id, &import_result);
                let warnings: Vec<String> = diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.severity != SyncDiagnosticSeverity::Info)
                    .map(|diagnostic| diagnostic.message.clone())
                    .collect();
                let selected_target = self
                    .inner
                    .model
                    .selected_target()
                    .filter(|id| import_result.model.module(id).is_some());
                let mut snapshot = import_result.model.clone();
                apply_sync_directories(
                    &mut snapshot,
                    &import_result.generated_dirs,
                    &import_result.excluded_dirs,
                );
                let mut workspace = WorkspaceModel::new(snapshot)
                    .with_origin(system_name)
                    .with_artifacts(import_result.artifacts.clone())
                    .with_warnings(warnings)
                    .with_generated_dirs(import_result.generated_dirs.clone())
                    .with_excluded_dirs(import_result.excluded_dirs.clone())
                    .with_selected_target(selected_target);
                if let Some(sdk) = &workspace.snapshot.sdk {
                    workspace.upsert_toolchain(Toolchain::from_sdk(system_name, sdk));
                    let _ = workspace.set_active_toolchain(Some(system_name));
                }
                self.inner.model.replace_workspace(workspace);
                progress.set_stage("同步完成");
                progress.set_progress(1, Some(1));
                let _ = logs.log_with_fields(
                    LogLevel::Info,
                    "external.sync",
                    "外部构建系统同步完成",
                    [
                        ("system", system_id.to_string()),
                        ("attempt", attempt.to_string()),
                        ("modules", import_result.model.modules.len().to_string()),
                        ("warnings", diagnostics.len().to_string()),
                    ],
                );
                (
                    SyncStatus::Succeeded,
                    diagnostics,
                    None,
                    import_result.artifacts,
                    import_result.generated_dirs,
                    import_result.excluded_dirs,
                )
            } else {
                let message = match outcome {
                    TaskOutcome::Failed(message) => message.clone(),
                    TaskOutcome::Cancelled => "导入已取消".to_string(),
                    TaskOutcome::Done => "导入失败".to_string(),
                };
                let diagnostic = match &import_error {
                    Some(ImportError::ToolMissing(detail)) => {
                        SyncDiagnostic::error(format!("{system_id}.tool-missing"), detail.clone())
                    }
                    Some(ImportError::NotApplicable) => SyncDiagnostic::error(
                        format!("{system_id}.not-applicable"),
                        "工程不适用于该外部构建系统",
                    ),
                    Some(ImportError::Failed(detail)) => {
                        SyncDiagnostic::error(format!("{system_id}.failed"), detail.clone())
                    }
                    Some(ImportError::Cancelled) => {
                        SyncDiagnostic::error(format!("{system_id}.cancelled"), "导入已取消")
                    }
                    None => SyncDiagnostic::error(format!("{system_id}.failed"), message.clone()),
                };
                progress.set_stage("同步失败");
                self.inner.model.clear();
                let notifications = self.inner.application.notifications();
                let boundary =
                    ErrorBoundary::new(logs.as_ref(), notifications.as_ref(), "构建导入")
                        .with_group(BUILD_GROUP);
                let _ = boundary.report("import", format!("[{system_name}] {message}"));
                (
                    SyncStatus::Failed,
                    vec![diagnostic],
                    Some(message),
                    BTreeMap::new(),
                    Vec::new(),
                    Vec::new(),
                )
            };

        {
            let mut state = self.inner.state.borrow_mut();
            state.generation = generation;
            state.attempt = attempt;
            state.status = status;
            state.progress = progress.snapshot();
            state.diagnostics = diagnostics;
            state.error = error_message;
            state.artifacts = artifacts;
            state.generated_dirs = generated_dirs;
            state.excluded_dirs = excluded_dirs;
        }
        self.publish();
        drop(active);
    }

    fn publish(&self) {
        let snapshot = self.state();
        self.inner.bus.publish(&EXTERNAL_SYNC_CHANGED, &snapshot);
        let mut streams = self.inner.streams.borrow_mut();
        streams.retain(|sender| sender.unbounded_send(snapshot.clone()).is_ok());
    }
}

fn normalize_diagnostics(system_id: &str, result: &ImportResult) -> Vec<SyncDiagnostic> {
    let mut diagnostics = result.diagnostics.clone();
    for warning in &result.warnings {
        if !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message == *warning)
        {
            diagnostics.push(SyncDiagnostic::warning(
                format!("{system_id}.warning"),
                warning.clone(),
            ));
        }
    }
    diagnostics
}

/// 把构建系统声明的生成/排除目录落入模型：匹配内容根时追加 Generated 源码根与排除目录；
/// 工作区级目录同时持久化在 `WorkspaceModel`，供索引等全局消费者使用。
fn apply_sync_directories(
    snapshot: &mut ProjectModelSnapshot,
    generated_dirs: &[PathBuf],
    excluded_dirs: &[PathBuf],
) {
    for module in &mut snapshot.modules {
        for root in &mut module.content_roots {
            for excluded in excluded_dirs {
                if excluded.starts_with(&root.path) && !root.excluded.contains(excluded) {
                    root.excluded.push(excluded.clone());
                }
            }
            for generated in generated_dirs {
                if generated.starts_with(&root.path) {
                    let source = SourceRoot::generated(generated.clone());
                    if !root.source_roots.contains(&source) {
                        root.source_roots.push(source);
                    }
                }
            }
        }
    }
}
