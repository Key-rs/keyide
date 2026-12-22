//! 协作取消令牌与请求代数。

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use super::TaskError;

type CancelCallback = Arc<dyn Fn() + Send + Sync>;

struct CancelState {
    cancelled: AtomicBool,
    notify: Mutex<CancelNotify>,
}

#[derive(Default)]
struct CancelNotify {
    wakers: Vec<Waker>,
    callbacks: Vec<(u64, CancelCallback)>,
}

impl Default for CancelState {
    fn default() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            notify: Mutex::new(CancelNotify::default()),
        }
    }
}

fn lock_notify(state: &CancelState) -> std::sync::MutexGuard<'_, CancelNotify> {
    state
        .notify
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// 协作式取消令牌；可克隆进后台闭包，并可 `wait().await` 及时唤醒等待方。
#[derive(Clone, Default)]
pub struct CancelToken {
    state: Arc<CancelState>,
}

impl std::fmt::Debug for CancelToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CancelToken")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        if self.state.cancelled.swap(true, Ordering::SeqCst) {
            return;
        }
        let (wakers, callbacks) = {
            let mut notify = lock_notify(&self.state);
            (
                std::mem::take(&mut notify.wakers),
                std::mem::take(&mut notify.callbacks),
            )
        };
        for waker in wakers {
            waker.wake();
        }
        for (_, callback) in callbacks {
            callback();
        }
    }

    /// 注册同步取消回调：`cancel()` 时立即调用；注册时若已取消则立刻调用。
    ///
    /// 返回的 [`CancelRegistration`] 在 Drop 时注销回调，供进程等需要即时终止的资源持有。
    pub fn on_cancel<F>(&self, callback: F) -> CancelRegistration
    where
        F: Fn() + Send + Sync + 'static,
    {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let callback: CancelCallback = Arc::new(callback);
        let mut notify = lock_notify(&self.state);
        if self.state.cancelled.load(Ordering::SeqCst) {
            drop(notify);
            callback();
            return CancelRegistration {
                state: Arc::clone(&self.state),
                id: None,
            };
        }
        notify.callbacks.push((id, callback));
        CancelRegistration {
            state: Arc::clone(&self.state),
            id: Some(id),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.cancelled.load(Ordering::Acquire)
    }

    /// 长循环/分片之间的检查点：已取消时提前返回 `Err(TaskError::Cancelled)`。
    pub fn check(&self) -> Result<(), TaskError> {
        if self.is_cancelled() {
            Err(TaskError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// 等待令牌被取消；与 `futures::select!` 配合可在取消时立即结束等待。
    pub fn wait(&self) -> CancelFuture {
        CancelFuture {
            state: Arc::clone(&self.state),
        }
    }
}

/// [`CancelToken::on_cancel`] 返回的注销守卫。
pub struct CancelRegistration {
    state: Arc<CancelState>,
    id: Option<u64>,
}

impl Drop for CancelRegistration {
    fn drop(&mut self) {
        let Some(id) = self.id.take() else {
            return;
        };
        let mut notify = lock_notify(&self.state);
        notify
            .callbacks
            .retain(|(callback_id, _)| *callback_id != id);
    }
}

/// [`CancelToken::wait`] 返回的 Future。
pub struct CancelFuture {
    state: Arc<CancelState>,
}

impl Future for CancelFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut notify = lock_notify(&self.state);
        if self.state.cancelled.load(Ordering::Acquire) {
            return Poll::Ready(());
        }
        notify.wakers.push(cx.waker().clone());
        Poll::Pending
    }
}

/// 一次请求的代数。结果回到前台时用 `GenerationCounter::is_current` 丢弃过期结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Generation(u64);

impl Generation {
    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Default)]
pub struct GenerationCounter {
    current: Cell<u64>,
}

impl GenerationCounter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn next(&self) -> Generation {
        let next = self.current.get().saturating_add(1);
        self.current.set(next);
        Generation(next)
    }

    pub fn current(&self) -> Generation {
        Generation(self.current.get())
    }

    pub fn is_current(&self, generation: Generation) -> bool {
        self.current() == generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_counter_marks_older_requests_stale() {
        let counter = GenerationCounter::new();
        let first = counter.next();
        let second = counter.next();
        assert!(!counter.is_current(first));
        assert!(counter.is_current(second));
        assert_eq!(second.value(), 2);
        assert_eq!(counter.current(), second);
    }

    #[test]
    fn cancel_token_is_shared_and_checked() {
        let token = CancelToken::new();
        assert!(!token.is_cancelled());
        assert!(token.check().is_ok());
        let clone = token.clone();
        clone.cancel();
        assert!(token.is_cancelled());
        assert_eq!(token.check(), Err(TaskError::Cancelled));
    }

    #[test]
    fn on_cancel_callbacks_fire_once_and_deregister_on_drop() {
        let token = CancelToken::new();
        let fired = Arc::new(AtomicBool::new(false));
        let fired_clone = Arc::clone(&fired);
        let registration = token.on_cancel(move || {
            fired_clone.store(true, Ordering::SeqCst);
        });
        token.cancel();
        assert!(fired.load(Ordering::SeqCst));
        token.cancel();
        drop(registration);

        let dropped = Arc::new(AtomicBool::new(false));
        let dropped_clone = Arc::clone(&dropped);
        let dropped_token = CancelToken::new();
        let registration = dropped_token.on_cancel(move || {
            dropped_clone.store(true, Ordering::SeqCst);
        });
        drop(registration);
        dropped_token.cancel();
        assert!(!dropped.load(Ordering::SeqCst));
        let already = CancelToken::new();
        already.cancel();
        let immediate = Arc::new(AtomicBool::new(false));
        let immediate_clone = Arc::clone(&immediate);
        let _registration = already.on_cancel(move || {
            immediate_clone.store(true, Ordering::SeqCst);
        });
        assert!(immediate.load(Ordering::SeqCst));
    }

    #[test]
    fn waiting_future_wakes_when_token_is_cancelled() {
        let token = CancelToken::new();
        let wait = token.wait();
        let woken = std::sync::Arc::new(AtomicBool::new(false));
        let woken_clone = std::sync::Arc::clone(&woken);
        let waker = std::task::Waker::from(std::sync::Arc::new(TestWake(woken_clone)));
        let mut cx = Context::from_waker(&waker);
        let mut wait = Box::pin(wait);
        assert!(wait.as_mut().poll(&mut cx).is_pending());
        token.cancel();
        assert!(woken.load(Ordering::SeqCst), "取消应唤醒等待中的 waker");
        assert!(wait.as_mut().poll(&mut cx).is_ready());
    }

    struct TestWake(std::sync::Arc<AtomicBool>);

    impl std::task::Wake for TestWake {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
}
