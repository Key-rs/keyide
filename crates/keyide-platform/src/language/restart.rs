//! 语言服务器失败重启退避策略（平台纯策略；产品运行时负责调度定时器）。

use std::time::Duration;

/// 指数退避策略：第 `failure_count` 次连续失败后等待
/// `base_delay * 2^(failure_count - 1)`（封顶 `max_delay`）；超过 `max_retries` 次返回 `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestartPolicy {
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    pub max_retries: u32,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self {
            base_delay_ms: 250,
            max_delay_ms: 8_000,
            max_retries: 4,
        }
    }
}

impl RestartPolicy {
    pub fn new(base_delay: Duration, max_delay: Duration, max_retries: u32) -> Self {
        let base_delay_ms = u64::try_from(base_delay.as_millis())
            .unwrap_or(u64::MAX)
            .max(1);
        let max_delay_ms = u64::try_from(max_delay.as_millis())
            .unwrap_or(u64::MAX)
            .max(base_delay_ms);
        Self {
            base_delay_ms,
            max_delay_ms,
            max_retries,
        }
    }

    /// 连续第 `failure_count` 次失败后的重试延迟；不重试时返回 `None`。
    pub fn delay_for_failure(&self, failure_count: u32) -> Option<Duration> {
        if failure_count == 0 || failure_count > self.max_retries {
            return None;
        }
        let exponent = (failure_count - 1).min(31);
        let factor = 1u64.checked_shl(exponent).unwrap_or(u64::MAX);
        let delay_ms = self
            .base_delay_ms
            .saturating_mul(factor)
            .min(self.max_delay_ms)
            .max(self.base_delay_ms);
        Some(Duration::from_millis(delay_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_caps_and_stops_after_max_retries() {
        let policy = RestartPolicy {
            base_delay_ms: 100,
            max_delay_ms: 250,
            max_retries: 4,
        };
        assert_eq!(policy.delay_for_failure(0), None);
        assert_eq!(
            policy.delay_for_failure(1),
            Some(Duration::from_millis(100))
        );
        assert_eq!(
            policy.delay_for_failure(2),
            Some(Duration::from_millis(200))
        );
        assert_eq!(
            policy.delay_for_failure(3),
            Some(Duration::from_millis(250))
        );
        assert_eq!(
            policy.delay_for_failure(4),
            Some(Duration::from_millis(250))
        );
        assert_eq!(policy.delay_for_failure(5), None);
    }

    #[test]
    fn constructor_clamps_zero_and_reversed_bounds() {
        let policy = RestartPolicy::new(Duration::ZERO, Duration::from_millis(10), 1);
        assert_eq!(policy.base_delay_ms, 1);
        assert_eq!(policy.max_delay_ms, 10);
        let policy = RestartPolicy::new(Duration::from_millis(50), Duration::from_millis(10), 1);
        assert_eq!(policy.max_delay_ms, 50);
        let policy = RestartPolicy::new(Duration::from_millis(10), Duration::from_millis(10), 0);
        assert_eq!(policy.delay_for_failure(1), None);
    }
}
