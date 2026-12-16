//! 协作取消令牌与请求代数。

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::TaskError;

/// 协作式取消令牌；可克隆进后台闭包。
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// 长循环/分片之间的检查点：已取消时提前返回 `Err(TaskError::Cancelled)`。
    pub fn check(&self) -> Result<(), TaskError> {
        if self.is_cancelled() {
            Err(TaskError::Cancelled)
        } else {
            Ok(())
        }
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
}
