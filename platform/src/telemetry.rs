//! 平台遥测服务（INF-P2.3）：默认关闭的 opt-in 事件计数与有界待上传队列。
//!
//! 只记录低敏事件名（不携带路径、源码、凭据或用户输入）；关闭时丢弃并累计抑制数，
//! 让设置页/诊断可解释“遥测已关闭且未采集”。不上传网络，由后续产品/更新服务消费。

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

pub const TELEMETRY_MAX_PENDING: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetryEvent {
    pub name: String,
    pub occurred_at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub enabled: bool,
    pub recorded: u64,
    pub suppressed: u64,
    pub pending: usize,
    pub by_name: BTreeMap<String, u64>,
}

#[derive(Default)]
struct TelemetryState {
    enabled: bool,
    recorded: u64,
    suppressed: u64,
    pending: VecDeque<TelemetryEvent>,
    by_name: BTreeMap<String, u64>,
}

/// 应用级遥测服务（`Application::telemetry()`）。
#[derive(Clone, Default)]
pub struct TelemetryService {
    inner: Arc<Mutex<TelemetryState>>,
}

impl TelemetryService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_enabled(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .enabled
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .enabled = enabled;
    }

    /// 记录一条遥测事件名；返回是否实际进入采集队列（关闭/空名返回 false）。
    /// 关闭状态下计入 `suppressed`，用于设置页向用户显示“已关闭 · 已抑制 N”。
    pub fn record(&self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        let mut state = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if !state.enabled {
            state.suppressed = state.suppressed.saturating_add(1);
            return false;
        }
        state.recorded = state.recorded.saturating_add(1);
        *state.by_name.entry(name.to_string()).or_insert(0) += 1;
        if state.pending.len() >= TELEMETRY_MAX_PENDING {
            state.pending.pop_front();
        }
        state.pending.push_back(TelemetryEvent {
            name: name.to_string(),
            occurred_at_ms: now_ms(),
        });
        true
    }

    pub fn snapshot(&self) -> TelemetrySnapshot {
        let state = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        TelemetrySnapshot {
            enabled: state.enabled,
            recorded: state.recorded,
            suppressed: state.suppressed,
            pending: state.pending.len(),
            by_name: state.by_name.clone(),
        }
    }

    /// 取走当前待上传队列（有界），供未来上传器分批发送。
    pub fn drain_pending(&self) -> Vec<TelemetryEvent> {
        let mut state = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.pending.drain(..).collect()
    }

    pub fn clear(&self) {
        let mut state = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.recorded = 0;
        state.suppressed = 0;
        state.pending.clear();
        state.by_name.clear();
    }
}

fn now_ms() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(seq, |duration| duration.as_millis() as u64)
}

impl crate::application::Application {
    /// 应用级遥测服务。
    pub fn telemetry(&self) -> Rc<TelemetryService> {
        self.services()
            .get::<TelemetryService>()
            .expect("TelemetryService 在 Application::new 中注册")
    }
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application.services().register(TelemetryService::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_defaults_off_suppresses_and_records_when_enabled() {
        let service = TelemetryService::new();
        assert!(!service.is_enabled());
        assert!(!service.record("extension_host.started"));
        let snapshot = service.snapshot();
        assert!(!snapshot.enabled);
        assert_eq!(snapshot.recorded, 0);
        assert_eq!(snapshot.suppressed, 1);
        assert!(snapshot.by_name.is_empty());

        service.set_enabled(true);
        assert!(service.record("extension_host.started"));
        assert!(service.record("extension_host.started"));
        assert!(service.record("crash.reported"));
        assert!(!service.record("   "), "空事件名不接受");
        let snapshot = service.snapshot();
        assert!(snapshot.enabled);
        assert_eq!(snapshot.recorded, 3);
        assert_eq!(snapshot.suppressed, 1);
        assert_eq!(snapshot.pending, 3);
        assert_eq!(snapshot.by_name["extension_host.started"], 2);
        assert_eq!(snapshot.by_name["crash.reported"], 1);

        let drained = service.drain_pending();
        assert_eq!(drained.len(), 3);
        assert_eq!(service.snapshot().pending, 0);
        assert_eq!(service.snapshot().recorded, 3, "drain 不清除累计计数");
    }

    #[test]
    fn telemetry_disabled_after_enable_suppresses_future_events_and_clears() {
        let service = TelemetryService::with_enabled_for_test(true);
        assert!(service.record("a"));
        service.set_enabled(false);
        assert!(!service.record("b"));
        let snapshot = service.snapshot();
        assert_eq!(snapshot.recorded, 1);
        assert_eq!(snapshot.suppressed, 1);
        assert_eq!(snapshot.by_name.len(), 1);
        service.clear();
        let snapshot = service.snapshot();
        assert_eq!(snapshot.recorded, 0);
        assert_eq!(snapshot.suppressed, 0);
        assert_eq!(snapshot.pending, 0);
        assert!(snapshot.by_name.is_empty());
    }

    #[test]
    fn telemetry_pending_queue_is_bounded() {
        let service = TelemetryService::with_enabled_for_test(true);
        for index in 0..(TELEMETRY_MAX_PENDING + 5) {
            assert!(service.record(&format!("event.{index}")));
        }
        let snapshot = service.snapshot();
        assert_eq!(snapshot.recorded as usize, TELEMETRY_MAX_PENDING + 5);
        assert_eq!(snapshot.pending, TELEMETRY_MAX_PENDING);
        let drained = service.drain_pending();
        assert_eq!(drained.len(), TELEMETRY_MAX_PENDING);
        assert_eq!(drained[0].name, "event.5");
    }

    impl TelemetryService {
        fn with_enabled_for_test(enabled: bool) -> Self {
            let service = Self::new();
            service.set_enabled(enabled);
            service
        }
    }
}
