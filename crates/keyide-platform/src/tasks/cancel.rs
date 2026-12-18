//! 协作取消令牌与请求代数。

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use super::TaskError;

struct CancelState {
    cancelled: AtomicBool,
    wakers: Mutex<Vec<Waker>>,
}

impl Default for CancelState {
    fn default() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            wakers: Mutex::new(Vec::new()),
        }
    }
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
        let wakers = match self.state.wakers.lock() {
            Ok(mut wakers) => std::mem::take(&mut *wakers),
            Err(_) => Vec::new(),
        };
        for waker in wakers {
            waker.wake();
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

/// [`CancelToken::wait`] 返回的 Future。
pub struct CancelFuture {
    state: Arc<CancelState>,
}

impl Future for CancelFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut wakers = match self.state.wakers.lock() {
            Ok(wakers) => wakers,
            Err(_) => return Poll::Ready(()),
        };
        if self.state.cancelled.load(Ordering::Acquire) {
            return Poll::Ready(());
        }
        wakers.push(cx.waker().clone());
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
