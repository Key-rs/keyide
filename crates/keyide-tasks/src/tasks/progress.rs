//! 进度快照与上报器：后台只写最新快照，订阅按最新值合并（节流），不逐项唤醒 UI。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use futures::StreamExt as _;
use futures::channel::mpsc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgressSnapshot {
    pub stage: Option<String>,
    pub message: Option<String>,
    pub done: u64,
    pub total: Option<u64>,
    /// 任务是否支持协作式取消（状态栏据此决定是否显示取消入口）。
    pub cancellable: bool,
}

impl ProgressSnapshot {
    /// `total == None` 表示不确定进度（indeterminate）。
    pub fn is_indeterminate(&self) -> bool {
        self.total.is_none()
    }

    pub fn fraction(&self) -> Option<f32> {
        let total = self.total?;
        if total == 0 {
            return Some(1.0);
        }
        Some((self.done as f32 / total as f32).clamp(0.0, 1.0))
    }
}

struct UpdateSubscriber {
    sender: mpsc::UnboundedSender<()>,
    pending: AtomicBool,
}

/// 进度订阅流：后台连续更新只保留一个唤醒，每次 `next()` 返回最新快照。
pub struct ProgressUpdateStream {
    receiver: mpsc::UnboundedReceiver<()>,
    subscriber: Arc<UpdateSubscriber>,
    state: Arc<Mutex<ProgressSnapshot>>,
    revision: Arc<AtomicU64>,
}

impl ProgressUpdateStream {
    pub async fn next(&mut self) -> Option<ProgressSnapshot> {
        self.receiver.next().await?;
        self.subscriber.pending.store(false, Ordering::Release);
        Some(self.latest())
    }

    pub fn latest(&self) -> ProgressSnapshot {
        match self.state.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => ProgressSnapshot::default(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Default)]
pub struct ProgressReporter {
    state: Arc<Mutex<ProgressSnapshot>>,
    revision: Arc<AtomicU64>,
    subscribers: Arc<Mutex<Vec<Arc<UpdateSubscriber>>>>,
    mirrors: Arc<Mutex<Vec<ProgressReporter>>>,
}

impl std::fmt::Debug for ProgressReporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgressReporter")
            .field("snapshot", &self.snapshot())
            .field("revision", &self.revision())
            .finish()
    }
}

impl ProgressReporter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> ProgressSnapshot {
        match self.state.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => ProgressSnapshot::default(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    pub fn set_stage(&self, stage: impl Into<String>) {
        self.update(|snapshot| snapshot.stage = Some(stage.into()));
    }

    pub fn set_message(&self, message: impl Into<String>) {
        self.update(|snapshot| snapshot.message = Some(message.into()));
    }

    pub fn set_progress(&self, done: u64, total: Option<u64>) {
        self.update(|snapshot| {
            snapshot.done = done;
            snapshot.total = total;
        });
    }

    pub fn set_cancellable(&self, cancellable: bool) {
        self.update(|snapshot| snapshot.cancellable = cancellable);
    }

    /// 订阅最新进度快照；多次后台更新在未消费前合并成一次唤醒。
    pub fn subscribe(&self) -> ProgressUpdateStream {
        let (sender, receiver) = mpsc::unbounded();
        let subscriber = Arc::new(UpdateSubscriber {
            sender,
            pending: AtomicBool::new(false),
        });
        if let Ok(mut subscribers) = self.subscribers.lock() {
            subscribers.retain(|subscriber| !subscriber.sender.is_closed());
            subscribers.push(Arc::clone(&subscriber));
        }
        ProgressUpdateStream {
            receiver,
            subscriber,
            state: Arc::clone(&self.state),
            revision: Arc::clone(&self.revision),
        }
    }

    /// 把本上报器的更新镜像到另一个上报器（例如任务服务自己的进度通道）。
    pub fn mirror_to(&self, target: ProgressReporter) {
        if let Ok(mut mirrors) = self.mirrors.lock() {
            mirrors.push(target);
        }
    }

    fn update(&self, update: impl FnOnce(&mut ProgressSnapshot)) {
        let snapshot = match self.state.lock() {
            Ok(mut guard) => {
                update(&mut guard);
                self.revision.fetch_add(1, Ordering::Relaxed);
                guard.clone()
            }
            Err(_) => return,
        };
        self.notify_subscribers();
        let mirrors = match self.mirrors.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => Vec::new(),
        };
        for mirror in mirrors {
            mirror.apply_forwarded(snapshot.clone());
        }
    }

    fn apply_forwarded(&self, mut snapshot: ProgressSnapshot) {
        match self.state.lock() {
            Ok(mut guard) => {
                snapshot.cancellable |= guard.cancellable;
                *guard = snapshot;
            }
            Err(_) => return,
        }
        self.revision.fetch_add(1, Ordering::Relaxed);
        self.notify_subscribers();
    }

    fn notify_subscribers(&self) {
        let Ok(mut subscribers) = self.subscribers.lock() else {
            return;
        };
        subscribers.retain(|subscriber| {
            if subscriber.sender.is_closed() {
                return false;
            }
            if !subscriber.pending.swap(true, Ordering::AcqRel)
                && subscriber.sender.unbounded_send(()).is_err()
            {
                subscriber.pending.store(false, Ordering::Release);
                return false;
            }
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_reporter_keeps_only_the_latest_snapshot_and_bumps_revision() {
        let reporter = ProgressReporter::new();
        let initial = reporter.snapshot();
        assert_eq!(initial, ProgressSnapshot::default());
        reporter.set_stage("扫描");
        reporter.set_progress(5, Some(20));
        reporter.set_progress(10, Some(20));
        reporter.set_message("读文件");
        let snapshot = reporter.snapshot();
        assert_eq!(snapshot.stage.as_deref(), Some("扫描"));
        assert_eq!(snapshot.done, 10);
        assert_eq!(snapshot.total, Some(20));
        assert_eq!(snapshot.message.as_deref(), Some("读文件"));
        assert_eq!(reporter.revision(), 4);
        assert_eq!(snapshot.fraction(), Some(0.5));
        assert!(!snapshot.is_indeterminate());
    }

    #[test]
    fn subscription_coalesces_burst_updates_to_the_latest_snapshot() {
        let reporter = ProgressReporter::new();
        let mut updates = reporter.subscribe();
        reporter.set_stage("开始");
        reporter.set_progress(1, Some(100));
        reporter.set_progress(50, Some(100));
        reporter.set_progress(99, Some(100));
        let latest = futures::executor::block_on(updates.next()).expect("至少一次唤醒");
        assert_eq!(latest.done, 99, "连续更新合并成最新快照");
        assert!(
            !updates.subscriber.pending.load(Ordering::Acquire),
            "唤醒被消费后清除 pending，等待下一次合并"
        );
        // 消费后下一次更新仍能唤醒。
        reporter.set_progress(100, Some(100));
        let latest = futures::executor::block_on(updates.next()).expect("再次唤醒");
        assert_eq!(latest.done, 100);
        assert_eq!(latest.fraction(), Some(1.0));
    }

    #[test]
    fn mirroring_forwards_updates_to_target_reporter() {
        let source = ProgressReporter::new();
        let target = ProgressReporter::new();
        let mut updates = target.subscribe();
        source.mirror_to(target.clone());
        source.set_stage("镜像阶段");
        source.set_progress(2, Some(4));
        assert_eq!(target.snapshot().stage.as_deref(), Some("镜像阶段"));
        assert_eq!(target.snapshot().done, 2);
        let snapshot = futures::executor::block_on(updates.next()).expect("镜像唤醒");
        assert_eq!(snapshot.total, Some(4));
    }
}
