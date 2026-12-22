//! GPUI 运行时适配（PLG-0）：把 GPUI 后台/前台/专用线程执行器包装为平台中性 `Runtime`。

pub mod build;
pub mod debug;
pub mod extension_host;
pub mod file_tree;
pub mod index;
pub mod language;
pub mod project_import;
pub mod run;
pub mod task_status;
pub mod test_runtime;
pub mod vcs;
pub mod window;
pub mod window_services;
pub mod window_sessions;
pub mod workspace;

use gpui_kit::{App, AsyncApp, BackgroundExecutor, ForegroundExecutor};
use keyide_platform::runtime::{
    BoxFuture, LocalBoxFuture, Runtime, RuntimeContext, RuntimeExecutor, RuntimeTask,
};
use keyide_platform::tasks::{
    CancelToken, ProgressReporter, TaskError, TaskHandle, TaskOutcome, TaskPriority, TaskService,
};

pub struct GpuiRuntime {
    background: BackgroundExecutor,
    foreground: Option<ForegroundExecutor>,
    async_app: Option<AsyncApp>,
}

impl GpuiRuntime {
    /// 从 GPUI `App` 创建完整运行时（后台 + 前台 + 专用线程）。
    pub fn from_app(app: &App) -> Self {
        Self {
            background: app.background_executor().clone(),
            foreground: Some(app.foreground_executor().clone()),
            async_app: Some(app.to_async()),
        }
    }

    /// 同 [`Self::from_app`]，但用显式后台执行器（测试可注入真实平台执行器承载阻塞 IO）。
    pub fn from_app_with_background(app: &App, background: BackgroundExecutor) -> Self {
        Self {
            background,
            foreground: Some(app.foreground_executor().clone()),
            async_app: Some(app.to_async()),
        }
    }

    /// 仅需要专用线程/后台执行器的场景（无前台上下文）；调用前台方法会 panic。
    pub fn from_background_executor(background: BackgroundExecutor) -> Self {
        Self {
            background,
            foreground: None,
            async_app: None,
        }
    }

    pub fn runtime(app: &App) -> Runtime {
        Runtime::new(Self::from_app(app))
    }

    pub fn runtime_with_background(app: &App, background: BackgroundExecutor) -> Runtime {
        Runtime::new(Self::from_app_with_background(app, background))
    }

    pub fn dedicated_runtime(background: BackgroundExecutor) -> Runtime {
        Runtime::new(Self::from_background_executor(background))
    }
}

impl RuntimeExecutor for GpuiRuntime {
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

    fn spawn_foreground(&self, future: LocalBoxFuture<'static, ()>) -> RuntimeTask {
        let foreground = self
            .foreground
            .as_ref()
            .expect("GpuiRuntime 未配置前台执行器");
        RuntimeTask::new(foreground.spawn(future))
    }

    fn with_foreground_context(&self, callback: &mut dyn FnMut(&mut RuntimeContext<'_>)) {
        let async_app = self
            .async_app
            .as_ref()
            .expect("GpuiRuntime 未配置前台上下文");
        async_app.update(|app| callback(&mut RuntimeContext::new(app)));
    }
}

/// 从 GPUI `App` 构造完整中性运行时（后台 + 前台 + 专用线程）。
pub fn runtime(app: &App) -> Runtime {
    GpuiRuntime::runtime(app)
}

/// 从 GPUI `App` 与显式后台执行器构造运行时（测试注入真实专用线程池）。
pub fn runtime_with_background(app: &App, background: BackgroundExecutor) -> Runtime {
    GpuiRuntime::runtime_with_background(app, background)
}

/// 从 `&BackgroundExecutor` 构造仅用于专用线程/后台任务的运行时；不配置前台上下文。
pub fn dedicated_runtime(background: &BackgroundExecutor) -> Runtime {
    GpuiRuntime::dedicated_runtime(background.clone())
}

fn with_app_context<R>(ctx: &mut RuntimeContext<'_>, callback: impl FnOnce(&mut App) -> R) -> R {
    let Some(app) = ctx.downcast_mut::<App>() else {
        panic!("GPUI 任务回调缺少 App 运行时上下文");
    };
    callback(app)
}

/// 产品侧 GPUI 任务便捷扩展：保持 `&App` 与 `&mut App` 回调体验，
/// 底层统一转发到平台中性 [`TaskService`] + [`Runtime`]。
pub trait TaskServiceGpuiExt {
    fn spawn_gpui<T, F, Fut>(&self, cx: &App, label: impl Into<String>, work: F) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: std::future::Future<Output = Result<T, TaskError>> + Send + 'static;

    fn spawn_with_priority_gpui<T, F, Fut>(
        &self,
        cx: &App,
        label: impl Into<String>,
        priority: TaskPriority,
        work: F,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: std::future::Future<Output = Result<T, TaskError>> + Send + 'static;

    fn spawn_with_completion_gpui<T, F, Fut, C>(
        &self,
        cx: &App,
        label: impl Into<String>,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: std::future::Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut App, Option<&T>, &TaskOutcome) + 'static;

    fn spawn_with_completion_and_priority_gpui<T, F, Fut, C>(
        &self,
        cx: &App,
        label: impl Into<String>,
        priority: TaskPriority,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: std::future::Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut App, Option<&T>, &TaskOutcome) + 'static;
}

impl TaskServiceGpuiExt for TaskService {
    fn spawn_gpui<T, F, Fut>(&self, cx: &App, label: impl Into<String>, work: F) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: std::future::Future<Output = Result<T, TaskError>> + Send + 'static,
    {
        self.spawn(&runtime(cx), label, work)
    }

    fn spawn_with_priority_gpui<T, F, Fut>(
        &self,
        cx: &App,
        label: impl Into<String>,
        priority: TaskPriority,
        work: F,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: std::future::Future<Output = Result<T, TaskError>> + Send + 'static,
    {
        self.spawn_with_priority(&runtime(cx), label, priority, work)
    }

    fn spawn_with_completion_gpui<T, F, Fut, C>(
        &self,
        cx: &App,
        label: impl Into<String>,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: std::future::Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut App, Option<&T>, &TaskOutcome) + 'static,
    {
        self.spawn_with_completion(&runtime(cx), label, work, move |ctx, result, outcome| {
            with_app_context(ctx, |app| on_complete(app, result, outcome));
        })
    }

    fn spawn_with_completion_and_priority_gpui<T, F, Fut, C>(
        &self,
        cx: &App,
        label: impl Into<String>,
        priority: TaskPriority,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: std::future::Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut App, Option<&T>, &TaskOutcome) + 'static,
    {
        self.spawn_with_completion_and_priority(
            &runtime(cx),
            label,
            priority,
            work,
            move |ctx, result, outcome| {
                with_app_context(ctx, |app| on_complete(app, result, outcome));
            },
        )
    }
}
