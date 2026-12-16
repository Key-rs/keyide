use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadinessKind {
    Ready,
    Indexing,
    Importing,
    Building,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadinessState {
    pub kind: ReadinessKind,
    pub active_tasks: usize,
    pub revision: u64,
}

struct Entry {
    id: u64,
    kind: ReadinessKind,
}

struct Inner {
    next_id: u64,
    entries: Vec<Entry>,
    revision: u64,
}

/// 工程级就绪状态跟踪器；克隆共享同一状态。
#[derive(Clone)]
pub struct ReadinessTracker {
    inner: Rc<RefCell<Inner>>,
}

impl ReadinessTracker {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                next_id: 0,
                entries: Vec::new(),
                revision: 0,
            })),
        }
    }

    /// 推入一个活动任务；`ReadinessKind::Ready` 不改变任何状态。
    pub fn begin(&self, kind: ReadinessKind) -> ReadinessGuard {
        if kind == ReadinessKind::Ready {
            return ReadinessGuard {
                tracker: self.clone(),
                entry_id: None,
            };
        }
        let mut inner = self.inner.borrow_mut();
        inner.next_id += 1;
        let entry_id = inner.next_id;
        inner.entries.push(Entry { id: entry_id, kind });
        inner.revision += 1;
        drop(inner);
        ReadinessGuard {
            tracker: self.clone(),
            entry_id: Some(entry_id),
        }
    }

    pub fn state(&self) -> ReadinessState {
        let inner = self.inner.borrow();
        let kind = inner
            .entries
            .iter()
            .rev()
            .find(|entry| entry.kind != ReadinessKind::Ready)
            .map_or(ReadinessKind::Ready, |entry| entry.kind);
        ReadinessState {
            kind,
            active_tasks: inner.entries.len(),
            revision: inner.revision,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.state().kind == ReadinessKind::Ready
    }

    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    fn finish(&self, entry_id: u64) {
        let mut inner = self.inner.borrow_mut();
        if let Some(position) = inner.entries.iter().position(|entry| entry.id == entry_id) {
            inner.entries.remove(position);
            inner.revision += 1;
        }
    }
}

impl Default for ReadinessTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// 活动任务句柄；drop 时移除对应任务并推进 revision。
pub struct ReadinessGuard {
    tracker: ReadinessTracker,
    entry_id: Option<u64>,
}

impl Drop for ReadinessGuard {
    fn drop(&mut self) {
        if let Some(entry_id) = self.entry_id.take() {
            self.tracker.finish(entry_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tracker_starts_ready_at_revision_zero() {
        let tracker = ReadinessTracker::new();

        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Ready,
                active_tasks: 0,
                revision: 0,
            }
        );
        assert!(tracker.is_ready());
        assert_eq!(tracker.revision(), 0);
    }

    #[test]
    fn default_tracker_starts_ready() {
        let tracker = ReadinessTracker::default();

        assert!(tracker.is_ready());
        assert_eq!(tracker.state().active_tasks, 0);
    }

    #[test]
    fn begin_pushes_kind_and_advances_revision() {
        let tracker = ReadinessTracker::new();
        let guard = tracker.begin(ReadinessKind::Indexing);

        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Indexing,
                active_tasks: 1,
                revision: 1,
            }
        );
        assert!(!tracker.is_ready());
        assert_eq!(tracker.revision(), 1);

        drop(guard);
        assert!(tracker.is_ready());
        assert_eq!(tracker.revision(), 2);
    }

    #[test]
    fn nested_begins_show_latest_kind_and_drop_restores_previous() {
        let tracker = ReadinessTracker::new();
        let indexing = tracker.begin(ReadinessKind::Indexing);
        let building = tracker.begin(ReadinessKind::Building);

        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Building,
                active_tasks: 2,
                revision: 2,
            }
        );

        drop(building);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Indexing,
                active_tasks: 1,
                revision: 3,
            }
        );

        drop(indexing);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Ready,
                active_tasks: 0,
                revision: 4,
            }
        );
    }

    #[test]
    fn guards_dropped_out_of_order_remove_only_their_own_entry() {
        let tracker = ReadinessTracker::new();
        let indexing = tracker.begin(ReadinessKind::Indexing);
        let importing = tracker.begin(ReadinessKind::Importing);
        let building = tracker.begin(ReadinessKind::Building);

        drop(indexing);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Building,
                active_tasks: 2,
                revision: 4,
            }
        );

        drop(building);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Importing,
                active_tasks: 1,
                revision: 5,
            }
        );

        drop(importing);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Ready,
                active_tasks: 0,
                revision: 6,
            }
        );
    }

    #[test]
    fn begin_ready_is_inert_when_idle() {
        let tracker = ReadinessTracker::new();
        let guard = tracker.begin(ReadinessKind::Ready);

        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Ready,
                active_tasks: 0,
                revision: 0,
            }
        );
        assert!(tracker.is_ready());

        drop(guard);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Ready,
                active_tasks: 0,
                revision: 0,
            }
        );
    }

    #[test]
    fn begin_ready_does_not_mask_active_task_or_advance_revision() {
        let tracker = ReadinessTracker::new();
        let indexing = tracker.begin(ReadinessKind::Indexing);
        let ready_guard = tracker.begin(ReadinessKind::Ready);

        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Indexing,
                active_tasks: 1,
                revision: 1,
            }
        );
        assert!(!tracker.is_ready());

        drop(ready_guard);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Indexing,
                active_tasks: 1,
                revision: 1,
            }
        );

        drop(indexing);
        assert!(tracker.is_ready());
        assert_eq!(tracker.revision(), 2);
    }

    #[test]
    fn same_kind_guards_stack_independently() {
        let tracker = ReadinessTracker::new();
        let first = tracker.begin(ReadinessKind::Indexing);
        let second = tracker.begin(ReadinessKind::Indexing);

        drop(first);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Indexing,
                active_tasks: 1,
                revision: 3,
            }
        );

        drop(second);
        assert_eq!(
            tracker.state(),
            ReadinessState {
                kind: ReadinessKind::Ready,
                active_tasks: 0,
                revision: 4,
            }
        );
    }

    #[test]
    fn cloned_tracker_shares_state_and_accepts_guard_drops() {
        let tracker = ReadinessTracker::new();
        let handle = tracker.clone();
        let guard = handle.begin(ReadinessKind::Importing);

        assert_eq!(tracker.state().kind, ReadinessKind::Importing);
        assert_eq!(tracker.state().active_tasks, 1);
        assert_eq!(tracker.revision(), 1);

        drop(guard);
        assert!(tracker.is_ready());
        assert_eq!(handle.state().active_tasks, 0);
        assert_eq!(handle.revision(), 2);
    }
}
