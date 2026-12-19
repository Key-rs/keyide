//! 中性运行时执行器抽象（PLG-0）：后台任务、专用线程与前台回调派发不依赖 GPUI。
//!
//! 平台服务通过 [`Runtime`] 句柄提交工作；GPUI 适配由 `keyide-ui`（或测试夹具）实现
//! [`RuntimeExecutor`]，平台公共 API 不再暴露 `App`/`BackgroundExecutor`。

use std::any::Any;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// `Send` 后台 future。
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
/// 前台/专用线程本地 future（不强求 `Send`）。
pub type LocalBoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// 运行时任务句柄：持有底层任务资源，Drop 时取消/释放（与 GPUI `Task` 语义对齐）。
/// 使用 `Any + Send` 擦除，使持有任务句柄的句柄类型（如进程/协议服务器句柄）可跨 `await` 持有。
pub struct RuntimeTask {
    _inner: Box<dyn Any + Send>,
}

impl RuntimeTask {
    pub fn new(inner: impl Any + Send) -> Self {
        Self {
            _inner: Box::new(inner),
        }
    }

    pub fn boxed(inner: Box<dyn Any + Send>) -> Self {
        Self { _inner: inner }
    }

    pub fn cancel(self) {
        drop(self);
    }
}

/// 前台上下文：包装宿主运行时上下文（例如 GPUI `App`），产品适配层可安全向下转型。
pub struct RuntimeContext<'a> {
    inner: &'a mut dyn Any,
}

impl<'a> RuntimeContext<'a> {
    pub fn new(host: &'a mut dyn Any) -> Self {
        Self { inner: host }
    }

    pub fn downcast_mut<T: Any>(&mut self) -> Option<&mut T> {
        self.inner.downcast_mut::<T>()
    }
}

/// 宿主运行时执行器契约：平台服务只依赖此 trait，不依赖 GPUI 类型。
pub trait RuntimeExecutor {
    /// 在后台执行器上运行 `Send` future。
    fn spawn_background(&self, future: BoxFuture<'static, ()>) -> RuntimeTask;

    /// 在专用 OS 线程/会话上运行阻塞任务（future 本身可为 `!Send`，工厂闭包须 `Send`）。
    fn spawn_dedicated(
        &self,
        make: Box<dyn FnOnce() -> LocalBoxFuture<'static, ()> + Send + 'static>,
    ) -> RuntimeTask;

    /// 在宿主前台线程上调度一个任务。
    fn spawn_foreground(&self, future: LocalBoxFuture<'static, ()>) -> RuntimeTask;

    /// 在当前前台任务内取得宿主上下文并同步执行回调。
    fn with_foreground_context(&self, callback: &mut dyn FnMut(&mut RuntimeContext<'_>));
}

/// 可克隆运行时句柄；平台服务/任务/协议适配器通过它提交异步工作。
#[derive(Clone)]
pub struct Runtime {
    inner: Rc<dyn RuntimeExecutor>,
}

impl Runtime {
    pub fn new(executor: impl RuntimeExecutor + 'static) -> Self {
        Self {
            inner: Rc::new(executor),
        }
    }

    pub fn spawn_background<F>(&self, future: F) -> RuntimeTask
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.inner.spawn_background(Box::pin(future))
    }

    pub fn spawn_dedicated<F, Fut>(&self, make: F) -> RuntimeTask
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        self.inner
            .spawn_dedicated(Box::new(move || Box::pin(make())))
    }

    pub fn spawn_foreground<F>(&self, future: F) -> RuntimeTask
    where
        F: Future<Output = ()> + 'static,
    {
        self.inner.spawn_foreground(Box::pin(future))
    }

    pub fn with_foreground_context(&self, callback: &mut dyn FnMut(&mut RuntimeContext<'_>)) {
        self.inner.with_foreground_context(callback);
    }
}

impl std::fmt::Debug for Runtime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runtime").finish_non_exhaustive()
    }
}
