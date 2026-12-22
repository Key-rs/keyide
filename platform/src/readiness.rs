use std::cell::RefCell;
use std::rc::{Rc, Weak};

use futures::StreamExt as _;
use futures::channel::mpsc;

use crate::commands::CommandAvailability;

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

type ReadinessHandler = Rc<dyn Fn(&ReadinessState)>;

struct Subscriber {
    id: u64,
    handler: ReadinessHandler,
}

struct Inner {
    next_id: u64,
    next_subscriber_id: u64,
    entries: Vec<Entry>,
    revision: u64,
    subscribers: Vec<Subscriber>,
    streams: Vec<mpsc::UnboundedSender<ReadinessState>>,
}

/// 就绪状态异步流（用于 `wait_until_ready` / 面板按需等待）。
pub struct ReadinessEventStream {
    receiver: mpsc::UnboundedReceiver<ReadinessState>,
}

impl ReadinessEventStream {
    pub async fn next(&mut self) -> Option<ReadinessState> {
        self.receiver.next().await
    }
}

/// 就绪订阅句柄；drop 时退订。
pub struct ReadinessSubscription {
    inner: Weak<RefCell<Inner>>,
    id: u64,
}

impl Drop for ReadinessSubscription {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.upgrade() {
            inner
                .borrow_mut()
                .subscribers
                .retain(|subscriber| subscriber.id != self.id);
        }
    }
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
                next_subscriber_id: 0,
                entries: Vec::new(),
                revision: 0,
                subscribers: Vec::new(),
                streams: Vec::new(),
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
        let (entry_id, state) = {
            let mut inner = self.inner.borrow_mut();
            inner.next_id += 1;
            let entry_id = inner.next_id;
            inner.entries.push(Entry { id: entry_id, kind });
            inner.revision += 1;
            (entry_id, Self::state_locked(&inner))
        };
        self.broadcast(state);
        ReadinessGuard {
            tracker: self.clone(),
            entry_id: Some(entry_id),
        }
    }

    pub fn state(&self) -> ReadinessState {
        Self::state_locked(&self.inner.borrow())
    }

    fn state_locked(inner: &Inner) -> ReadinessState {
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

    /// 指定 kind 的工作是否已没有活动任务（`Ready` 要求所有任务结束）。
    pub fn allows(&self, required: ReadinessKind) -> bool {
        let inner = self.inner.borrow();
        match required {
            ReadinessKind::Ready => inner.entries.is_empty(),
            kind => !inner.entries.iter().any(|entry| entry.kind == kind),
        }
    }

    /// 平台动作禁用契约：未满足就绪要求时 `enabled = false`。
    pub fn availability(&self, required: ReadinessKind) -> CommandAvailability {
        CommandAvailability {
            visible: true,
            enabled: self.allows(required),
            checked: false,
        }
    }

    /// 订阅就绪状态变化（每次 begin/finish 回调最新状态）。
    pub fn subscribe(&self, handler: impl Fn(&ReadinessState) + 'static) -> ReadinessSubscription {
        let id = {
            let mut inner = self.inner.borrow_mut();
            inner.next_subscriber_id += 1;
            let id = inner.next_subscriber_id;
            inner.subscribers.push(Subscriber {
                id,
                handler: Rc::new(handler),
            });
            id
        };
        ReadinessSubscription {
            inner: Rc::downgrade(&self.inner),
            id,
        }
    }

    /// 异步就绪事件流。
    pub fn event_stream(&self) -> ReadinessEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.borrow_mut().streams.push(sender);
        ReadinessEventStream { receiver }
    }

    /// 等待工程回到 Ready（当前已就绪则立即返回）。
    pub async fn wait_until_ready(&self) -> ReadinessState {
        self.wait_until(ReadinessKind::Ready).await
    }

    /// 等待指定 kind 不再活动（`Ready` 等待全部任务结束）。
    pub async fn wait_until(&self, required: ReadinessKind) -> ReadinessState {
        let mut stream = self.event_stream();
        if self.allows(required) {
            return self.state();
        }
        loop {
            if stream.next().await.is_none() {
                return self.state();
            }
            if self.allows(required) {
                return self.state();
            }
        }
    }

    fn broadcast(&self, state: ReadinessState) {
        let handlers: Vec<ReadinessHandler> = self
            .inner
            .borrow()
            .subscribers
            .iter()
            .map(|subscriber| Rc::clone(&subscriber.handler))
            .collect();
        for handler in handlers {
            handler(&state);
        }
        let mut inner = self.inner.borrow_mut();
        inner
            .streams
            .retain(|sender| sender.unbounded_send(state).is_ok());
    }

    fn finish(&self, entry_id: u64) {
        let state = {
            let mut inner = self.inner.borrow_mut();
            let Some(position) = inner.entries.iter().position(|entry| entry.id == entry_id) else {
                return;
            };
            inner.entries.remove(position);
            inner.revision += 1;
            Self::state_locked(&inner)
        };
        self.broadcast(state);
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

    #[test]
    fn subscription_reports_state_changes_and_unsubscribes_on_drop() {
        let tracker = ReadinessTracker::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        let subscription = tracker.subscribe(move |state| log.borrow_mut().push(*state));
        let guard = tracker.begin(ReadinessKind::Indexing);
        drop(guard);
        let states = seen.borrow().clone();
        assert_eq!(states.len(), 2);
        assert_eq!(states[0].kind, ReadinessKind::Indexing);
        assert_eq!(states[0].active_tasks, 1);
        assert_eq!(states[1].kind, ReadinessKind::Ready);
        drop(subscription);
        let _guard = tracker.begin(ReadinessKind::Importing);
        assert_eq!(seen.borrow().len(), 2, "drop 后不再收到通知");
    }

    #[test]
    fn wait_until_ready_and_kind_resolve_from_existing_or_future_state() {
        let tracker = ReadinessTracker::new();
        let ready = futures::executor::block_on(tracker.wait_until_ready());
        assert_eq!(ready.kind, ReadinessKind::Ready);

        let guard = tracker.begin(ReadinessKind::Indexing);
        let importing = tracker.begin(ReadinessKind::Importing);
        let wait_ready = tracker.wait_until_ready();
        let wait_indexing = tracker.wait_until(ReadinessKind::Indexing);
        drop(guard);
        let indexing_done = futures::executor::block_on(wait_indexing);
        assert_eq!(indexing_done.kind, ReadinessKind::Importing);
        assert!(tracker.allows(ReadinessKind::Indexing));
        assert!(!tracker.allows(ReadinessKind::Ready));
        assert!(!tracker.allows(ReadinessKind::Importing));
        drop(importing);
        let ready = futures::executor::block_on(wait_ready);
        assert_eq!(ready.kind, ReadinessKind::Ready);
    }

    #[test]
    fn availability_disables_actions_until_matching_kind_finishes() {
        let tracker = ReadinessTracker::new();
        assert!(tracker.availability(ReadinessKind::Ready).enabled);
        let indexing = tracker.begin(ReadinessKind::Indexing);
        assert!(!tracker.availability(ReadinessKind::Ready).enabled);
        assert!(!tracker.availability(ReadinessKind::Indexing).enabled);
        assert!(
            tracker.availability(ReadinessKind::Building).enabled,
            "未要求的 kind 不被无关任务禁用"
        );
        drop(indexing);
        assert!(tracker.availability(ReadinessKind::Ready).enabled);
        assert!(tracker.availability(ReadinessKind::Indexing).enabled);
    }
}
