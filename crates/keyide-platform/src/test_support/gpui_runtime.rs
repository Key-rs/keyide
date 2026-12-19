//! 平台单测用 GPUI 运行时适配（仅 cfg(test)；正式实现位于 `keyide-ui::runtime`）。

use gpui_kit::{App, AsyncApp, BackgroundExecutor, ForegroundExecutor};

use crate::runtime::{
    BoxFuture, LocalBoxFuture, Runtime, RuntimeContext, RuntimeExecutor, RuntimeTask,
};

pub(crate) struct TestGpuiRuntime {
    background: BackgroundExecutor,
    foreground: Option<ForegroundExecutor>,
    async_app: Option<AsyncApp>,
}

impl TestGpuiRuntime {
    fn from_app(app: &App) -> Self {
        Self {
            background: app.background_executor().clone(),
            foreground: Some(app.foreground_executor().clone()),
            async_app: Some(app.to_async()),
        }
    }

    fn from_background(background: BackgroundExecutor) -> Self {
        Self {
            background,
            foreground: None,
            async_app: None,
        }
    }
}

impl RuntimeExecutor for TestGpuiRuntime {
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
            .expect("测试 Runtime 未配置前台执行器");
        RuntimeTask::new(foreground.spawn(future))
    }

    fn with_foreground_context(&self, callback: &mut dyn FnMut(&mut RuntimeContext<'_>)) {
        let async_app = self
            .async_app
            .as_ref()
            .expect("测试 Runtime 未配置前台上下文");
        async_app.update(|app| callback(&mut RuntimeContext::new(app)));
    }
}

/// 从 GPUI `App` 构造完整运行时（供平台单测在 `cx.update` 内取得）。
pub(crate) fn runtime(app: &App) -> Runtime {
    Runtime::new(TestGpuiRuntime::from_app(app))
}

/// 从 `&BackgroundExecutor` 构造仅专用线程可用的运行时。
pub(crate) fn dedicated_runtime(background: &BackgroundExecutor) -> Runtime {
    Runtime::new(TestGpuiRuntime::from_background(background.clone()))
}
