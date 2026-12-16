//! 进度快照与上报器：后台只写最新快照，UI 按需读，不逐项发事件。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgressSnapshot {
    pub stage: Option<String>,
    pub message: Option<String>,
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct ProgressReporter {
    state: Arc<Mutex<ProgressSnapshot>>,
    revision: Arc<AtomicU64>,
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

    fn update(&self, update: impl FnOnce(&mut ProgressSnapshot)) {
        if let Ok(mut guard) = self.state.lock() {
            update(&mut guard);
            self.revision.fetch_add(1, Ordering::Relaxed);
        }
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
    }
}
