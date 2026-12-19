//! 平台后台任务：经中性 `Runtime` 调度的 TaskService（作用域分组 / 取消 / 优先级 / 并发 / 进度 / 结果）。
//!
//! 所有权约定：前台持有状态；后台只拿 `Send` 数据/快照并返回数据。`spawn` 经
//! `Runtime` 在后台执行工作，再用前台任务把结果写回任务表和 `TaskHandle`；
//! 取消是协作式的（`CancelToken` + drop 运行时任务 + 取消唤醒）。

mod cancel;
mod progress;

pub use cancel::{CancelFuture, CancelRegistration, CancelToken, Generation, GenerationCounter};
pub use progress::{ProgressReporter, ProgressSnapshot, ProgressUpdateStream};

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::future::Future;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::{mpsc, oneshot};
use futures::future::FutureExt as _;

use crate::runtime::{Runtime, RuntimeContext, RuntimeTask};

/// 任务优先级：进入分组队列时高优先级先启动；同优先级按提交顺序。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskPriority {
    Low,
    #[default]
    Normal,
    High,
}

/// 完成后任务记录的清理策略。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TaskCleanupPolicy {
    /// 保留记录（默认，供任务列表/诊断查询）。
    #[default]
    Retain,
    /// 完成后立即从任务表移除记录（`TaskHandle` 仍保留自身终态与结果）。
    RemoveOnFinish,
    /// 每个分组只保留最近 N 条完成记录，较早的记录被清理。
    KeepLast(usize),
}

/// 任务分组选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskGroupOptions {
    pub priority: TaskPriority,
    pub max_concurrent: Option<usize>,
    pub cleanup: TaskCleanupPolicy,
}

impl Default for TaskGroupOptions {
    fn default() -> Self {
        Self {
            priority: TaskPriority::Normal,
            max_concurrent: None,
            cleanup: TaskCleanupPolicy::Retain,
        }
    }
}

impl TaskGroupOptions {
    pub fn with_priority(mut self, priority: TaskPriority) -> Self {
        self.priority = priority;
        self
    }

    pub fn with_max_concurrent(mut self, max_concurrent: usize) -> Self {
        self.max_concurrent = Some(max_concurrent.max(1));
        self
    }

    pub fn with_cleanup(mut self, cleanup: TaskCleanupPolicy) -> Self {
        self.cleanup = cleanup;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskError {
    Cancelled,
    Failed(String),
}

impl TaskError {
    pub fn failed(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("任务已取消"),
            Self::Failed(message) => write!(f, "任务失败: {message}"),
        }
    }
}

impl std::error::Error for TaskError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskId(u64);

impl TaskId {
    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskGroupId(u64);

impl TaskGroupId {
    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskStatus {
    Queued,
    Running,
    Done,
    Cancelled,
    Failed(String),
}

impl TaskStatus {
    pub fn is_finished(&self) -> bool {
        matches!(self, Self::Done | Self::Cancelled | Self::Failed(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskOutcome {
    Done,
    Cancelled,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskInfo {
    pub id: TaskId,
    pub label: String,
    pub status: TaskStatus,
    pub progress: ProgressSnapshot,
    pub priority: TaskPriority,
    pub group_id: Option<TaskGroupId>,
}

impl TaskInfo {
    pub fn outcome(&self) -> Option<TaskOutcome> {
        match &self.status {
            TaskStatus::Queued | TaskStatus::Running => None,
            status => Some(outcome_of(status)),
        }
    }
}

fn outcome_of(status: &TaskStatus) -> TaskOutcome {
    match status {
        TaskStatus::Done => TaskOutcome::Done,
        TaskStatus::Cancelled => TaskOutcome::Cancelled,
        TaskStatus::Failed(message) => TaskOutcome::Failed(message.clone()),
        TaskStatus::Queued | TaskStatus::Running => TaskOutcome::Cancelled,
    }
}

/// 任务生命周期/进度事件（前台回调与异步事件流共用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskEventKind {
    Queued,
    Started,
    Progress,
    Finished(TaskOutcome),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskEvent {
    pub task_id: TaskId,
    pub label: String,
    pub group_id: Option<TaskGroupId>,
    pub kind: TaskEventKind,
    pub status: TaskStatus,
    pub progress: ProgressSnapshot,
}

/// 任务事件异步流；产品状态栏用 `.next().await` 消费并重绘。
pub struct TaskEventStream {
    receiver: mpsc::UnboundedReceiver<TaskEvent>,
}

impl TaskEventStream {
    pub async fn next(&mut self) -> Option<TaskEvent> {
        self.receiver.next().await
    }
}

/// 同步任务事件订阅句柄；drop 自动退订。
pub struct TaskSubscription {
    inner: Weak<TaskServiceInner>,
    id: u64,
}

impl Drop for TaskSubscription {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.upgrade() {
            inner
                .subscribers
                .borrow_mut()
                .retain(|subscriber| subscriber.id != self.id);
        }
    }
}

struct TaskRecord {
    label: String,
    status: TaskStatus,
    progress: ProgressReporter,
    priority: TaskPriority,
    group: Option<TaskGroupId>,
    cleanup: TaskCleanupPolicy,
}

struct QueuedJob {
    task_id: TaskId,
    priority: TaskPriority,
    sequence: u64,
    start: Box<dyn FnOnce()>,
    cancel_unstarted: Option<Box<dyn FnOnce()>>,
}

struct GroupState {
    label: String,
    priority: TaskPriority,
    max_concurrent: Option<usize>,
    cleanup: TaskCleanupPolicy,
    parent: Option<TaskGroupId>,
    children: Vec<TaskGroupId>,
    disposed: bool,
    running: usize,
    queue: VecDeque<QueuedJob>,
    finished_order: VecDeque<TaskId>,
}

type TaskEventHandler = Rc<dyn Fn(&TaskEvent)>;

struct TaskSubscriberEntry {
    id: u64,
    handler: TaskEventHandler,
}

struct TaskServiceInner {
    next_id: Cell<u64>,
    next_group_id: Cell<u64>,
    next_subscriber_id: Cell<u64>,
    records: RefCell<HashMap<TaskId, TaskRecord>>,
    tokens: RefCell<HashMap<TaskId, CancelToken>>,
    groups: RefCell<HashMap<TaskGroupId, GroupState>>,
    completions: RefCell<HashMap<TaskId, RuntimeTask>>,
    subscribers: RefCell<Vec<TaskSubscriberEntry>>,
    event_streams: RefCell<Vec<mpsc::UnboundedSender<TaskEvent>>>,
    progress_throttle: Cell<Duration>,
}

struct TaskSharedState {
    outcome: RefCell<Option<TaskOutcome>>,
    dropped: Cell<bool>,
}

impl TaskServiceInner {
    fn allocate_task(
        &self,
        label: String,
        progress: ProgressReporter,
        priority: TaskPriority,
        group: Option<TaskGroupId>,
        cleanup: TaskCleanupPolicy,
    ) -> TaskId {
        let next = self.next_id.get().saturating_add(1);
        self.next_id.set(next);
        let id = TaskId(next);
        self.records.borrow_mut().insert(
            id,
            TaskRecord {
                label,
                status: TaskStatus::Queued,
                progress,
                priority,
                group,
                cleanup,
            },
        );
        id
    }

    fn allocate_group(
        &self,
        label: String,
        options: TaskGroupOptions,
        parent: Option<TaskGroupId>,
    ) -> TaskGroupId {
        let next = self.next_group_id.get().saturating_add(1);
        self.next_group_id.set(next);
        let id = TaskGroupId(next);
        self.groups.borrow_mut().insert(
            id,
            GroupState {
                label,
                priority: options.priority,
                max_concurrent: options.max_concurrent,
                cleanup: options.cleanup,
                parent,
                children: Vec::new(),
                disposed: false,
                running: 0,
                queue: VecDeque::new(),
                finished_order: VecDeque::new(),
            },
        );
        id
    }

    fn progress_throttle(&self) -> Duration {
        self.progress_throttle.get()
    }

    fn emit_event(&self, event: TaskEvent) {
        let handlers: Vec<TaskEventHandler> = self
            .subscribers
            .borrow()
            .iter()
            .map(|entry| Rc::clone(&entry.handler))
            .collect();
        for handler in handlers {
            handler(&event);
        }
        let mut streams = self.event_streams.borrow_mut();
        streams.retain(|sender| sender.unbounded_send(event.clone()).is_ok());
    }

    fn event_for(
        &self,
        id: TaskId,
        label: String,
        group_id: Option<TaskGroupId>,
        kind: TaskEventKind,
        status: TaskStatus,
        progress: ProgressSnapshot,
    ) -> TaskEvent {
        TaskEvent {
            task_id: id,
            label,
            group_id,
            kind,
            status,
            progress,
        }
    }

    fn emit_queued(&self, id: TaskId) {
        let Some((label, group, progress)) = self.record_header(id) else {
            return;
        };
        let event = self.event_for(
            id,
            label,
            group,
            TaskEventKind::Queued,
            TaskStatus::Queued,
            progress,
        );
        self.emit_event(event);
    }

    fn record_header(&self, id: TaskId) -> Option<(String, Option<TaskGroupId>, ProgressSnapshot)> {
        let records = self.records.borrow();
        let record = records.get(&id)?;
        Some((
            record.label.clone(),
            record.group,
            record.progress.snapshot(),
        ))
    }

    fn transition_running(&self, id: TaskId) {
        let (label, group, progress, status) = {
            let mut records = self.records.borrow_mut();
            let Some(record) = records.get_mut(&id) else {
                return;
            };
            if record.status.is_finished() {
                return;
            }
            record.status = TaskStatus::Running;
            (
                record.label.clone(),
                record.group,
                record.progress.snapshot(),
                record.status.clone(),
            )
        };
        let event = self.event_for(id, label, group, TaskEventKind::Started, status, progress);
        self.emit_event(event);
    }

    fn emit_progress(&self, id: TaskId, snapshot: ProgressSnapshot) {
        let Some((label, group)) = self
            .records
            .borrow()
            .get(&id)
            .map(|record| (record.label.clone(), record.group))
        else {
            return;
        };
        let event = self.event_for(
            id,
            label,
            group,
            TaskEventKind::Progress,
            TaskStatus::Running,
            snapshot,
        );
        self.emit_event(event);
    }

    fn group_subtree(&self, root: TaskGroupId) -> Vec<TaskGroupId> {
        let groups = self.groups.borrow();
        let mut out = vec![root];
        let mut index = 0;
        while index < out.len() {
            if let Some(group) = groups.get(&out[index]) {
                for child in &group.children {
                    if !out.contains(child) {
                        out.push(*child);
                    }
                }
            }
            index += 1;
        }
        out
    }

    fn group_disposed_or_ancestor(&self, group: TaskGroupId) -> bool {
        let groups = self.groups.borrow();
        let mut current = Some(group);
        while let Some(id) = current {
            let Some(state) = groups.get(&id) else {
                return true;
            };
            if state.disposed {
                return true;
            }
            current = state.parent;
        }
        false
    }

    fn finish_running_task(
        &self,
        id: TaskId,
        status: TaskStatus,
        outcome: TaskOutcome,
        progress: ProgressSnapshot,
    ) {
        self.tokens.borrow_mut().remove(&id);
        let (label, group, cleanup) = match self.records.borrow().get(&id) {
            Some(record) => (record.label.clone(), record.group, record.cleanup.clone()),
            None => (String::new(), None, TaskCleanupPolicy::Retain),
        };
        let Some(group_id) = group else {
            let was_finished = self
                .records
                .borrow()
                .get(&id)
                .is_some_and(|record| record.status.is_finished());
            if let Some(record) = self.records.borrow_mut().get_mut(&id)
                && !record.status.is_finished()
            {
                record.status = status.clone();
            }
            self.apply_cleanup(id, None, &cleanup);
            if !was_finished && !label.is_empty() {
                let event = self.event_for(
                    id,
                    label,
                    group,
                    TaskEventKind::Finished(outcome),
                    status,
                    progress,
                );
                self.emit_event(event);
            }
            return;
        };
        let was_finished = self
            .records
            .borrow()
            .get(&id)
            .is_some_and(|record| record.status.is_finished());
        if let Some(record) = self.records.borrow_mut().get_mut(&id)
            && !record.status.is_finished()
        {
            record.status = status.clone();
        }
        {
            let mut groups = self.groups.borrow_mut();
            if let Some(group_state) = groups.get_mut(&group_id) {
                group_state.running = group_state.running.saturating_sub(1);
            }
        }
        self.apply_cleanup(id, Some(group_id), &cleanup);
        if !was_finished && !label.is_empty() {
            let event = self.event_for(
                id,
                label,
                group,
                TaskEventKind::Finished(outcome),
                status,
                progress,
            );
            self.emit_event(event);
        }
        self.pump_group(group_id);
    }

    fn apply_cleanup(&self, id: TaskId, group: Option<TaskGroupId>, cleanup: &TaskCleanupPolicy) {
        match cleanup {
            TaskCleanupPolicy::Retain => {}
            TaskCleanupPolicy::RemoveOnFinish => {
                self.records.borrow_mut().remove(&id);
            }
            TaskCleanupPolicy::KeepLast(limit) => {
                let limit = *limit;
                let mut to_remove = Vec::new();
                if let Some(group_id) = group {
                    let mut groups = self.groups.borrow_mut();
                    if let Some(group_state) = groups.get_mut(&group_id) {
                        group_state.finished_order.push_back(id);
                        while group_state.finished_order.len() > limit {
                            if let Some(old) = group_state.finished_order.pop_front() {
                                to_remove.push(old);
                            }
                        }
                    }
                } else if limit == 0 {
                    to_remove.push(id);
                }
                let mut records = self.records.borrow_mut();
                for old in to_remove {
                    records.remove(&old);
                }
            }
        }
    }

    fn pump_group(&self, group_id: TaskGroupId) {
        loop {
            let next_job = {
                let mut groups = self.groups.borrow_mut();
                let Some(group_state) = groups.get_mut(&group_id) else {
                    return;
                };
                if group_state.disposed {
                    return;
                }
                if let Some(max) = group_state.max_concurrent
                    && group_state.running >= max
                {
                    return;
                }
                let Some(mut job) = group_state.queue.pop_front() else {
                    return;
                };
                drop(groups);
                let cancelled = self
                    .tokens
                    .borrow()
                    .get(&job.task_id)
                    .is_some_and(CancelToken::is_cancelled);
                if cancelled {
                    if let Some(cancel) = job.cancel_unstarted.take() {
                        cancel();
                    }
                    self.finish_cancel_queued_record(job.task_id);
                    continue;
                }
                let mut groups = self.groups.borrow_mut();
                if let Some(group_state) = groups.get_mut(&group_id) {
                    group_state.running += 1;
                }
                drop(groups);
                job.cancel_unstarted.take();
                job.start
            };
            next_job();
        }
    }

    fn finish_cancel_queued_record(&self, id: TaskId) {
        self.tokens.borrow_mut().remove(&id);
        let (label, group, cleanup, already_finished) = match self.records.borrow().get(&id) {
            Some(record) => (
                record.label.clone(),
                record.group,
                record.cleanup.clone(),
                record.status.is_finished(),
            ),
            None => return,
        };
        let progress = self
            .records
            .borrow()
            .get(&id)
            .map(|record| record.progress.snapshot())
            .unwrap_or_default();
        if let Some(record) = self.records.borrow_mut().get_mut(&id)
            && !record.status.is_finished()
        {
            record.status = TaskStatus::Cancelled;
        }
        self.apply_cleanup(id, group, &cleanup);
        if !already_finished {
            let event = self.event_for(
                id,
                label,
                group,
                TaskEventKind::Finished(TaskOutcome::Cancelled),
                TaskStatus::Cancelled,
                progress,
            );
            self.emit_event(event);
        }
    }

    fn cancel_task(&self, id: TaskId) -> bool {
        let Some(token) = self.tokens.borrow().get(&id).cloned() else {
            return false;
        };
        let status = self
            .records
            .borrow()
            .get(&id)
            .map(|record| record.status.clone());
        if status.as_ref().is_some_and(TaskStatus::is_finished) || status.is_none() {
            return false;
        }
        if matches!(status, Some(TaskStatus::Queued)) {
            token.cancel();
            let group = self
                .records
                .borrow()
                .get(&id)
                .and_then(|record| record.group);
            let mut removed = None;
            if let Some(group_id) = group
                && let Some(group_state) = self.groups.borrow_mut().get_mut(&group_id)
                && let Some(position) = group_state.queue.iter().position(|job| job.task_id == id)
            {
                removed = group_state.queue.remove(position);
            }
            if let Some(mut job) = removed
                && let Some(cancel) = job.cancel_unstarted.take()
            {
                cancel();
            }
            self.tokens.borrow_mut().remove(&id);
            let (label, group, cleanup, already_finished) = match self.records.borrow().get(&id) {
                Some(record) => (
                    record.label.clone(),
                    record.group,
                    record.cleanup.clone(),
                    record.status.is_finished(),
                ),
                None => return true,
            };
            let progress = self
                .records
                .borrow()
                .get(&id)
                .map(|record| record.progress.snapshot())
                .unwrap_or_default();
            if let Some(record) = self.records.borrow_mut().get_mut(&id)
                && !record.status.is_finished()
            {
                record.status = TaskStatus::Cancelled;
            }
            self.apply_cleanup(id, group, &cleanup);
            if !already_finished {
                let event = self.event_for(
                    id,
                    label,
                    group,
                    TaskEventKind::Finished(TaskOutcome::Cancelled),
                    TaskStatus::Cancelled,
                    progress,
                );
                self.emit_event(event);
            }
            return true;
        }
        token.cancel();
        true
    }

    fn cancel_group(&self, group_id: TaskGroupId) -> usize {
        let subtree = self.group_subtree(group_id);
        let task_ids: Vec<TaskId> = self
            .records
            .borrow()
            .iter()
            .filter(|(_, record)| {
                record.group.is_some_and(|group| subtree.contains(&group))
                    && !record.status.is_finished()
            })
            .map(|(id, _)| *id)
            .collect();
        let mut cancelled = 0;
        for id in task_ids {
            if self.cancel_task(id) {
                cancelled += 1;
            }
        }
        let mut leftover_jobs = Vec::new();
        {
            let mut groups = self.groups.borrow_mut();
            for id in &subtree {
                if let Some(group) = groups.get_mut(id) {
                    leftover_jobs.extend(group.queue.drain(..));
                    group.finished_order.clear();
                }
            }
        }
        for mut job in leftover_jobs {
            self.tokens.borrow_mut().remove(&job.task_id);
            if let Some(cancel) = job.cancel_unstarted.take() {
                cancel();
            }
        }
        cancelled
    }

    fn dispose_group(&self, group_id: TaskGroupId) -> usize {
        let subtree = self.group_subtree(group_id);
        {
            let mut groups = self.groups.borrow_mut();
            for id in &subtree {
                if let Some(group) = groups.get_mut(id) {
                    group.disposed = true;
                }
            }
        }
        self.cancel_group(group_id)
    }

    fn scoped_subtree(&self, default_group: Option<TaskGroupId>) -> Option<Vec<TaskGroupId>> {
        default_group.map(|group| self.group_subtree(group))
    }

    fn task_in_subtree(record: &TaskRecord, subtree: Option<&[TaskGroupId]>) -> bool {
        match subtree {
            None => true,
            Some(groups) => record.group.is_some_and(|group| groups.contains(&group)),
        }
    }
}

/// 平台任务服务。句柄可克隆（内部共享主线程状态）；`spawn` 传入中性 `Runtime`，
/// 前台完成回调经 [`RuntimeContext`] 取宿主上下文。
#[derive(Clone)]
pub struct TaskService {
    inner: Rc<TaskServiceInner>,
    default_group: Option<TaskGroupId>,
}

impl Default for TaskService {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskService {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(TaskServiceInner {
                next_id: Cell::new(0),
                next_group_id: Cell::new(0),
                next_subscriber_id: Cell::new(0),
                records: RefCell::new(HashMap::new()),
                tokens: RefCell::new(HashMap::new()),
                groups: RefCell::new(HashMap::new()),
                completions: RefCell::new(HashMap::new()),
                subscribers: RefCell::new(Vec::new()),
                event_streams: RefCell::new(Vec::new()),
                progress_throttle: Cell::new(Duration::from_millis(80)),
            }),
            default_group: None,
        }
    }

    /// 创建一个任务组（工程作用域/插件任务组）。
    pub fn create_group(&self, label: impl Into<String>, options: TaskGroupOptions) -> TaskGroup {
        let id = self.inner.allocate_group(label.into(), options, None);
        TaskGroup {
            inner: Rc::clone(&self.inner),
            id,
        }
    }

    /// 进度事件最小通知间隔；连续更新且间隔不足时只保留最新快照，完成事件总是携带终值。
    pub fn set_progress_throttle(&self, interval: Duration) {
        self.inner.progress_throttle.set(interval);
    }

    pub fn progress_throttle(&self) -> Duration {
        self.inner.progress_throttle.get()
    }

    /// 同步订阅任务生命周期/进度事件（前台回调）。
    pub fn subscribe(&self, handler: impl Fn(&TaskEvent) + 'static) -> TaskSubscription {
        let subtree = self.inner.scoped_subtree(self.default_group);
        let handler_rc: TaskEventHandler = match subtree {
            None => Rc::new(handler),
            Some(subtree) => Rc::new(move |event: &TaskEvent| {
                if event.group_id.is_some_and(|group| subtree.contains(&group)) {
                    handler(event);
                }
            }),
        };
        let id = self.inner.next_subscriber_id.get() + 1;
        self.inner.next_subscriber_id.set(id);
        self.inner
            .subscribers
            .borrow_mut()
            .push(TaskSubscriberEntry {
                id,
                handler: handler_rc,
            });
        TaskSubscription {
            inner: Rc::downgrade(&self.inner),
            id,
        }
    }

    /// 异步事件流（产品状态栏/任务面板消费）。
    pub fn event_stream(&self) -> TaskEventStream {
        let (sender, receiver) = mpsc::unbounded();
        self.inner.event_streams.borrow_mut().push(sender);
        TaskEventStream { receiver }
    }

    /// 提交一个后台任务。`work` 在前台被调用以创建 `Send` future，再交给后台执行器。
    ///
    /// `TaskHandle` 被 drop 时取消任务（协作式 + 唤醒取消等待）并把未完成记录标为 `Cancelled`。
    pub fn spawn<T, F, Fut>(
        &self,
        runtime: &Runtime,
        label: impl Into<String>,
        work: F,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
    {
        self.spawn_with_completion(runtime, label, work, |_, _, _| {})
    }

    /// 带显式优先级提交任务（覆盖分组默认优先级）。
    pub fn spawn_with_priority<T, F, Fut>(
        &self,
        runtime: &Runtime,
        label: impl Into<String>,
        priority: TaskPriority,
        work: F,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
    {
        self.spawn_internal(
            runtime,
            label.into(),
            self.default_group,
            Some(priority),
            work,
            |_, _, _| {},
        )
    }

    /// 同 [`TaskService::spawn`]，但完成时在前台调用 `on_complete`。
    ///
    /// 回调在结果槽取出前执行，`result` 为 `Some(&T)` 当且仅当任务成功；`outcome` 给出终态。
    /// 回调运行在运行时前台线程，经 [`RuntimeContext`] 可向下转型取得宿主上下文。
    pub fn spawn_with_completion<T, F, Fut, C>(
        &self,
        runtime: &Runtime,
        label: impl Into<String>,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut RuntimeContext<'_>, Option<&T>, &TaskOutcome) + 'static,
    {
        self.spawn_internal(
            runtime,
            label.into(),
            self.default_group,
            None,
            work,
            on_complete,
        )
    }

    /// 带优先级与完成回调的提交入口。
    pub fn spawn_with_completion_and_priority<T, F, Fut, C>(
        &self,
        runtime: &Runtime,
        label: impl Into<String>,
        priority: TaskPriority,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut RuntimeContext<'_>, Option<&T>, &TaskOutcome) + 'static,
    {
        self.spawn_internal(
            runtime,
            label.into(),
            self.default_group,
            Some(priority),
            work,
            on_complete,
        )
    }

    fn spawn_internal<T, F, Fut, C>(
        &self,
        runtime: &Runtime,
        label: String,
        group: Option<TaskGroupId>,
        priority_override: Option<TaskPriority>,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut RuntimeContext<'_>, Option<&T>, &TaskOutcome) + 'static,
    {
        let cancel = CancelToken::new();
        let progress = ProgressReporter::new();
        progress.set_cancellable(true);
        let result: Rc<RefCell<Option<Result<T, TaskError>>>> = Rc::new(RefCell::new(None));
        let shared = Rc::new(TaskSharedState {
            outcome: RefCell::new(None),
            dropped: Cell::new(false),
        });

        let (default_priority, cleanup, disposed) = match group {
            Some(group_id) => {
                let groups = self.inner.groups.borrow();
                match groups.get(&group_id) {
                    Some(group_state) => (
                        group_state.priority,
                        group_state.cleanup.clone(),
                        self.inner.group_disposed_or_ancestor(group_id),
                    ),
                    None => (TaskPriority::Normal, TaskCleanupPolicy::Retain, true),
                }
            }
            None => (TaskPriority::Normal, TaskCleanupPolicy::Retain, false),
        };
        let priority = priority_override.unwrap_or(default_priority);
        let id = self.inner.allocate_task(
            label.clone(),
            progress.clone(),
            priority,
            group,
            cleanup.clone(),
        );
        self.inner.tokens.borrow_mut().insert(id, cancel.clone());
        let handle = TaskHandle {
            id,
            inner: Rc::clone(&self.inner),
            cancel: cancel.clone(),
            progress: progress.clone(),
            result: Rc::clone(&result),
            shared: Rc::clone(&shared),
        };

        if disposed {
            cancel.cancel();
            *shared.outcome.borrow_mut() = Some(TaskOutcome::Cancelled);
            *result.borrow_mut() = Some(Err(TaskError::Cancelled));
            self.inner.tokens.borrow_mut().remove(&id);
            if let Some(record) = self.inner.records.borrow_mut().get_mut(&id) {
                record.status = TaskStatus::Cancelled;
            }
            let event = self.inner.event_for(
                id,
                label,
                group,
                TaskEventKind::Finished(TaskOutcome::Cancelled),
                TaskStatus::Cancelled,
                progress.snapshot(),
            );
            self.inner.emit_event(event);
            return handle;
        }

        self.inner.emit_queued(id);

        let cancel_unstarted = {
            let result = Rc::clone(&result);
            let shared = Rc::clone(&shared);
            Box::new(move || {
                if result.borrow().is_none() {
                    *result.borrow_mut() = Some(Err(TaskError::Cancelled));
                }
                if shared.outcome.borrow().is_none() {
                    *shared.outcome.borrow_mut() = Some(TaskOutcome::Cancelled);
                }
            })
        };

        let future = work(cancel.clone(), progress.clone());
        let inner_for_start = Rc::clone(&self.inner);
        let cancel_for_start = cancel.clone();
        let progress_for_start = progress.clone();
        let result_for_start = Rc::clone(&result);
        let shared_for_start = Rc::clone(&shared);
        let runtime_for_start = runtime.clone();
        let start: Box<dyn FnOnce()> = Box::new(move || {
            let inner = inner_for_start;
            if cancel_for_start.is_cancelled() {
                if result_for_start.borrow().is_none() {
                    *result_for_start.borrow_mut() = Some(Err(TaskError::Cancelled));
                }
                if shared_for_start.outcome.borrow().is_none() {
                    *shared_for_start.outcome.borrow_mut() = Some(TaskOutcome::Cancelled);
                }
                return;
            }
            inner.transition_running(id);
            let (result_tx, result_rx) = oneshot::channel();
            let background_task = runtime_for_start.spawn_background(async move {
                let result = future.await;
                let _ = result_tx.send(result);
            });
            let mut updates = progress_for_start.subscribe();
            let cancel = cancel_for_start.clone();
            let progress = progress_for_start.clone();
            let result_slot = result_for_start;
            let shared = shared_for_start;
            let inner_for_completion = Rc::clone(&inner);
            let completion_runtime = runtime_for_start.clone();
            let throttle = inner.progress_throttle();
            let completion = runtime_for_start.spawn_foreground(async move {
                let _background_task = background_task;
                let mut result_rx = Box::pin(result_rx).fuse();
                let mut cancel_wait = Box::pin(cancel.wait());
                let mut last_progress_at: Option<Instant> = None;
                let mut last_emitted_progress: Option<ProgressSnapshot> = None;
                let result = loop {
                    futures::select! {
                        result = result_rx => break match result {
                            Ok(result) => result,
                            Err(_) => Err(TaskError::Cancelled),
                        },
                        _ = cancel_wait.as_mut().fuse() => break Err(TaskError::Cancelled),
                        update = updates.next().fuse() => {
                            if let Some(snapshot) = update {
                                let now = Instant::now();
                                let due = throttle.is_zero()
                                    || last_progress_at.is_none_or(|last| {
                                        now.duration_since(last) >= throttle
                                    });
                                if due {
                                    last_emitted_progress = Some(snapshot.clone());
                                    inner_for_completion.emit_progress(id, snapshot);
                                    last_progress_at = Some(now);
                                }
                            }
                        }
                    }
                };
                let final_progress = progress.snapshot();
                let (stored_result, status) = match result {
                    Ok(_value) if cancel.is_cancelled() => {
                        (Err(TaskError::Cancelled), TaskStatus::Cancelled)
                    }
                    Ok(value) => (Ok(value), TaskStatus::Done),
                    Err(TaskError::Cancelled) => (Err(TaskError::Cancelled), TaskStatus::Cancelled),
                    Err(TaskError::Failed(message)) => (
                        Err(TaskError::Failed(message.clone())),
                        TaskStatus::Failed(message),
                    ),
                };
                let status = if shared.outcome.borrow().is_some() {
                    TaskStatus::Cancelled
                } else {
                    status
                };
                let stored_result = if matches!(status, TaskStatus::Cancelled) {
                    Err(TaskError::Cancelled)
                } else {
                    stored_result
                };
                let outcome = outcome_of(&status);
                if !matches!(status, TaskStatus::Cancelled)
                    && last_emitted_progress.as_ref() != Some(&final_progress)
                {
                    inner_for_completion.emit_progress(id, final_progress.clone());
                }
                if shared.outcome.borrow().is_none() {
                    *shared.outcome.borrow_mut() = Some(outcome.clone());
                }
                let mut stored_result = Some(stored_result);
                let mut on_complete = Some(on_complete);
                completion_runtime.with_foreground_context(&mut |ctx| {
                    inner_for_completion.finish_running_task(
                        id,
                        status.clone(),
                        outcome.clone(),
                        final_progress.clone(),
                    );
                    if shared.dropped.get() {
                        if result_slot.borrow().is_none() {
                            *result_slot.borrow_mut() = stored_result.take();
                        }
                    } else {
                        let result_ref = stored_result
                            .as_ref()
                            .and_then(|result| result.as_ref().ok());
                        if let Some(callback) = on_complete.take() {
                            callback(ctx, result_ref, &outcome);
                        }
                        *result_slot.borrow_mut() = stored_result.take();
                    }
                    inner_for_completion.completions.borrow_mut().remove(&id);
                });
            });
            inner.completions.borrow_mut().insert(id, completion);
        });

        match group {
            Some(group_id) => {
                let mut needs_pump = false;
                let mut immediate = None;
                {
                    let mut groups = self.inner.groups.borrow_mut();
                    if let Some(group_state) = groups.get_mut(&group_id) {
                        if group_state.max_concurrent.is_some() {
                            let sequence = id.value();
                            let position = group_state
                                .queue
                                .iter()
                                .position(|job| {
                                    priority > job.priority
                                        || (priority == job.priority && sequence < job.sequence)
                                })
                                .unwrap_or(group_state.queue.len());
                            group_state.queue.insert(
                                position,
                                QueuedJob {
                                    task_id: id,
                                    priority,
                                    sequence,
                                    start,
                                    cancel_unstarted: Some(cancel_unstarted),
                                },
                            );
                            needs_pump = true;
                        } else {
                            group_state.running += 1;
                            drop(groups);
                            immediate = Some(start);
                        }
                    }
                }
                if let Some(start) = immediate {
                    start();
                } else if needs_pump {
                    self.inner.pump_group(group_id);
                }
            }
            None => {
                // 无分组任务直接启动（cancel_unstarted 丢弃即可）。
                drop(cancel_unstarted);
                start();
            }
        }
        handle
    }

    pub fn task(&self, id: TaskId) -> Option<TaskInfo> {
        let subtree = self.inner.scoped_subtree(self.default_group);
        let records = self.inner.records.borrow();
        let record = records.get(&id)?;
        if !TaskServiceInner::task_in_subtree(record, subtree.as_deref()) {
            return None;
        }
        Some(TaskInfo {
            id,
            label: record.label.clone(),
            status: record.status.clone(),
            progress: record.progress.snapshot(),
            priority: record.priority,
            group_id: record.group,
        })
    }

    pub fn tasks(&self) -> Vec<TaskInfo> {
        let subtree = self.inner.scoped_subtree(self.default_group);
        let records = self.inner.records.borrow();
        let mut infos: Vec<TaskInfo> = records
            .iter()
            .filter(|(_, record)| TaskServiceInner::task_in_subtree(record, subtree.as_deref()))
            .map(|(id, record)| TaskInfo {
                id: *id,
                label: record.label.clone(),
                status: record.status.clone(),
                progress: record.progress.snapshot(),
                priority: record.priority,
                group_id: record.group,
            })
            .collect();
        infos.sort_by_key(|info| info.id);
        infos
    }

    pub fn active_tasks(&self) -> Vec<TaskInfo> {
        self.tasks()
            .into_iter()
            .filter(|info| !info.status.is_finished())
            .collect()
    }

    pub fn active_count(&self) -> usize {
        self.active_tasks().len()
    }

    pub fn progress(&self, id: TaskId) -> Option<ProgressSnapshot> {
        self.task(id).map(|info| info.progress)
    }

    /// 请求取消某个任务；找到活动任务返回 true（协作式，实际停止看后台检查点）。
    pub fn cancel(&self, id: TaskId) -> bool {
        let subtree = self.inner.scoped_subtree(self.default_group);
        if let Some(subtree) = subtree.as_deref() {
            let belongs = self
                .inner
                .records
                .borrow()
                .get(&id)
                .is_some_and(|record| TaskServiceInner::task_in_subtree(record, Some(subtree)));
            if !belongs {
                return false;
            }
        }
        self.inner.cancel_task(id)
    }

    /// 取消当前作用域内全部未完成任务，返回取消数量。
    pub fn cancel_all(&self) -> usize {
        match self.default_group {
            Some(group) => self.inner.cancel_group(group),
            None => {
                let ids: Vec<TaskId> = self.inner.records.borrow().keys().copied().collect();
                ids.into_iter()
                    .filter(|id| self.inner.cancel_task(*id))
                    .count()
            }
        }
    }
}

/// 任务组：工程作用域 / 插件任务批次；支持父子级联取消、并发上限、优先级与清理策略。
#[derive(Clone)]
pub struct TaskGroup {
    inner: Rc<TaskServiceInner>,
    id: TaskGroupId,
}

impl TaskGroup {
    pub fn id(&self) -> TaskGroupId {
        self.id
    }

    pub fn label(&self) -> String {
        self.inner
            .groups
            .borrow()
            .get(&self.id)
            .map(|group| group.label.clone())
            .unwrap_or_default()
    }

    /// 生成默认绑定到本组的 scoped TaskService（工程作用域任务入口）。
    pub fn service(&self) -> TaskService {
        TaskService {
            inner: Rc::clone(&self.inner),
            default_group: Some(self.id),
        }
    }

    pub fn child(&self, label: impl Into<String>, options: TaskGroupOptions) -> TaskGroup {
        let child_id = self
            .inner
            .allocate_group(label.into(), options, Some(self.id));
        if let Some(group) = self.inner.groups.borrow_mut().get_mut(&self.id) {
            group.children.push(child_id);
        }
        TaskGroup {
            inner: Rc::clone(&self.inner),
            id: child_id,
        }
    }

    pub fn is_disposed(&self) -> bool {
        self.inner
            .groups
            .borrow()
            .get(&self.id)
            .is_some_and(|group| group.disposed)
    }

    pub fn spawn<T, F, Fut>(
        &self,
        runtime: &Runtime,
        label: impl Into<String>,
        work: F,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
    {
        self.spawn_with_completion(runtime, label, work, |_, _, _| {})
    }

    fn service_for_spawn(&self) -> TaskService {
        TaskService {
            inner: Rc::clone(&self.inner),
            default_group: None,
        }
    }

    pub fn spawn_with_completion<T, F, Fut, C>(
        &self,
        runtime: &Runtime,
        label: impl Into<String>,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut RuntimeContext<'_>, Option<&T>, &TaskOutcome) + 'static,
    {
        self.service_for_spawn().spawn_internal(
            runtime,
            label.into(),
            Some(self.id),
            None,
            work,
            on_complete,
        )
    }

    pub fn spawn_with_priority<T, F, Fut>(
        &self,
        runtime: &Runtime,
        label: impl Into<String>,
        priority: TaskPriority,
        work: F,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
    {
        self.service_for_spawn().spawn_internal(
            runtime,
            label.into(),
            Some(self.id),
            Some(priority),
            work,
            |_, _, _| {},
        )
    }

    pub fn spawn_with_completion_and_priority<T, F, Fut, C>(
        &self,
        runtime: &Runtime,
        label: impl Into<String>,
        priority: TaskPriority,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut RuntimeContext<'_>, Option<&T>, &TaskOutcome) + 'static,
    {
        self.service_for_spawn().spawn_internal(
            runtime,
            label.into(),
            Some(self.id),
            Some(priority),
            work,
            on_complete,
        )
    }

    pub fn tasks(&self) -> Vec<TaskInfo> {
        let subtree = self.inner.group_subtree(self.id);
        let records = self.inner.records.borrow();
        let mut infos: Vec<TaskInfo> = records
            .iter()
            .filter(|(_, record)| TaskServiceInner::task_in_subtree(record, Some(&subtree)))
            .map(|(id, record)| TaskInfo {
                id: *id,
                label: record.label.clone(),
                status: record.status.clone(),
                progress: record.progress.snapshot(),
                priority: record.priority,
                group_id: record.group,
            })
            .collect();
        infos.sort_by_key(|info| info.id);
        infos
    }

    pub fn active_count(&self) -> usize {
        self.tasks()
            .into_iter()
            .filter(|info| !info.status.is_finished())
            .count()
    }

    /// 取消本组及全部子组的未完成任务（含队列中任务）。
    pub fn cancel_all(&self) -> usize {
        self.inner.cancel_group(self.id)
    }

    /// 取消全部任务并标记整棵子树为已释放；后续 spawn 直接返回 Cancelled。
    pub fn dispose(&self) -> usize {
        self.inner.dispose_group(self.id)
    }

    pub fn subscribe(&self, handler: impl Fn(&TaskEvent) + 'static) -> TaskSubscription {
        self.service().subscribe(handler)
    }
}

/// 单个任务的控制/查询句柄。`T` 是任务成功时的返回类型。
pub struct TaskHandle<T: 'static> {
    id: TaskId,
    inner: Rc<TaskServiceInner>,
    cancel: CancelToken,
    progress: ProgressReporter,
    result: Rc<RefCell<Option<Result<T, TaskError>>>>,
    shared: Rc<TaskSharedState>,
}

impl<T: 'static> TaskHandle<T> {
    pub fn id(&self) -> TaskId {
        self.id
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
        let _ = self.inner.cancel_task(self.id);
    }

    pub fn is_finished(&self) -> bool {
        self.outcome().is_some()
    }

    pub fn outcome(&self) -> Option<TaskOutcome> {
        if let Some(outcome) = self.shared.outcome.borrow().clone() {
            return Some(outcome);
        }
        let service = TaskService {
            inner: Rc::clone(&self.inner),
            default_group: None,
        };
        service.task(self.id)?.outcome()
    }

    pub fn progress(&self) -> ProgressSnapshot {
        self.progress.snapshot()
    }

    pub fn progress_revision(&self) -> u64 {
        self.progress.revision()
    }

    /// 取走结果（只可取一次）。取消时是 `Err(TaskError::Cancelled)`；失败是 `Err(Failed)`。
    pub fn take_result(&self) -> Option<Result<T, TaskError>> {
        self.result.borrow_mut().take()
    }
}

impl<T: 'static> Drop for TaskHandle<T> {
    fn drop(&mut self) {
        self.shared.dropped.set(true);
        if self.shared.outcome.borrow().is_none() {
            *self.shared.outcome.borrow_mut() = Some(TaskOutcome::Cancelled);
        }
        self.cancel.cancel();
        self.inner.on_handle_dropped(self.id);
    }
}

impl TaskServiceInner {
    fn on_handle_dropped(&self, id: TaskId) {
        let status = self
            .records
            .borrow()
            .get(&id)
            .map(|record| record.status.clone());
        let Some(status) = status else {
            self.tokens.borrow_mut().remove(&id);
            return;
        };
        if status.is_finished() {
            self.tokens.borrow_mut().remove(&id);
            return;
        }
        if matches!(status, TaskStatus::Queued) {
            let group = self
                .records
                .borrow()
                .get(&id)
                .and_then(|record| record.group);
            let mut removed = None;
            if let Some(group_id) = group
                && let Some(group_state) = self.groups.borrow_mut().get_mut(&group_id)
                && let Some(position) = group_state.queue.iter().position(|job| job.task_id == id)
            {
                removed = group_state.queue.remove(position);
            }
            if let Some(mut job) = removed
                && let Some(cancel) = job.cancel_unstarted.take()
            {
                cancel();
            }
            self.tokens.borrow_mut().remove(&id);
            let (label, group, cleanup, already_finished) = match self.records.borrow().get(&id) {
                Some(record) => (
                    record.label.clone(),
                    record.group,
                    record.cleanup.clone(),
                    record.status.is_finished(),
                ),
                None => return,
            };
            let progress = self
                .records
                .borrow()
                .get(&id)
                .map(|record| record.progress.snapshot())
                .unwrap_or_default();
            if let Some(record) = self.records.borrow_mut().get_mut(&id)
                && !record.status.is_finished()
            {
                record.status = TaskStatus::Cancelled;
            }
            self.apply_cleanup(id, group, &cleanup);
            if !already_finished {
                let event = self.event_for(
                    id,
                    label,
                    group,
                    TaskEventKind::Finished(TaskOutcome::Cancelled),
                    TaskStatus::Cancelled,
                    progress,
                );
                self.emit_event(event);
            }
            return;
        }
        // Running：标记记录为 Cancelled 并立即通知；完成回调仍负责释放分组槽位并清理结果。
        self.tokens.borrow_mut().remove(&id);
        let (label, group, progress, already_finished) = match self.records.borrow().get(&id) {
            Some(record) => (
                record.label.clone(),
                record.group,
                record.progress.snapshot(),
                record.status.is_finished(),
            ),
            None => return,
        };
        if let Some(record) = self.records.borrow_mut().get_mut(&id)
            && !record.status.is_finished()
        {
            record.status = TaskStatus::Cancelled;
        }
        if !already_finished {
            let event = self.event_for(
                id,
                label,
                group,
                TaskEventKind::Finished(TaskOutcome::Cancelled),
                TaskStatus::Cancelled,
                progress,
            );
            self.emit_event(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::gpui_runtime as test_rt;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn a_background_task_completes_and_exposes_its_result(cx: &mut TestAppContext) {
        let (service, handle) = cx.update(|cx| {
            let service = TaskService::new();
            let handle = service.spawn(
                &test_rt::runtime(cx),
                "demo",
                |cancel, progress| async move {
                    progress.set_stage("计算");
                    progress.set_progress(1, Some(2));
                    cancel.check()?;
                    progress.set_progress(2, Some(2));
                    Ok::<u32, TaskError>(42)
                },
            );
            (service, handle)
        });
        assert!(!handle.is_finished());
        cx.run_until_parked();
        assert!(handle.is_finished());
        assert_eq!(handle.outcome(), Some(TaskOutcome::Done));
        assert_eq!(handle.take_result(), Some(Ok(42)));
        assert_eq!(handle.progress().done, 2);
        assert_eq!(handle.progress().total, Some(2));
        assert_eq!(service.active_count(), 0);
        let info = service.task(handle.id()).expect("任务记录保留");
        assert_eq!(info.status, TaskStatus::Done);
        assert_eq!(info.label, "demo");
        assert_eq!(info.progress.done, 2);
    }

    #[gpui_kit::test]
    fn cancelling_before_the_task_runs_marks_it_cancelled(cx: &mut TestAppContext) {
        let handle = cx.update(|cx| {
            let service = TaskService::new();
            let handle = service.spawn(&test_rt::runtime(cx), "cancel", |cancel, _| async move {
                cancel.check()?;
                Ok::<u32, TaskError>(1)
            });
            handle.cancel();
            handle
        });
        cx.run_until_parked();
        assert_eq!(handle.outcome(), Some(TaskOutcome::Cancelled));
        assert_eq!(handle.take_result(), Some(Err(TaskError::Cancelled)));
    }

    #[gpui_kit::test]
    fn dropping_the_handle_cancels_an_unfinished_task(cx: &mut TestAppContext) {
        let (service, id) = cx.update(|cx| {
            let service = TaskService::new();
            let handle = service.spawn(&test_rt::runtime(cx), "drop", |_cancel, _| async move {
                Ok::<u32, TaskError>(9)
            });
            let id = handle.id();
            drop(handle);
            (service, id)
        });
        cx.run_until_parked();
        assert_eq!(
            service.task(id).expect("记录").status,
            TaskStatus::Cancelled
        );
        assert_eq!(service.active_count(), 0);
    }

    #[gpui_kit::test]
    fn a_failed_task_keeps_its_error_message(cx: &mut TestAppContext) {
        let (service, handle) = cx.update(|cx| {
            let service = TaskService::new();
            let handle = service.spawn(&test_rt::runtime(cx), "fail", |_, _| async move {
                Err::<u32, TaskError>(TaskError::Failed("磁盘不可读".to_string()))
            });
            (service, handle)
        });
        cx.run_until_parked();
        assert_eq!(
            handle.outcome(),
            Some(TaskOutcome::Failed("磁盘不可读".to_string()))
        );
        assert_eq!(
            handle.take_result(),
            Some(Err(TaskError::Failed("磁盘不可读".to_string())))
        );
        let info = service.task(handle.id()).expect("任务记录");
        assert_eq!(info.status, TaskStatus::Failed("磁盘不可读".to_string()));
        assert_eq!(service.active_count(), 0);
    }

    #[gpui_kit::test]
    fn a_completion_callback_runs_on_the_foreground_with_result_and_outcome(
        cx: &mut TestAppContext,
    ) {
        use std::cell::RefCell;

        type Seen = Rc<RefCell<Option<(Option<u32>, TaskOutcome)>>>;
        let seen: Seen = Rc::new(RefCell::new(None));
        let callback_seen = seen.clone();
        let handle = cx.update(|cx| {
            let service = TaskService::new();
            service.spawn_with_completion(
                &test_rt::runtime(cx),
                "callback",
                |_, _| async { Ok::<u32, TaskError>(42) },
                move |_app, result, outcome| {
                    *callback_seen.borrow_mut() = Some((result.copied(), outcome.clone()));
                },
            )
        });
        cx.run_until_parked();
        assert_eq!(
            *seen.borrow(),
            Some((Some(42), TaskOutcome::Done)),
            "完成回调应看到成功结果与 Done 终态"
        );
        assert_eq!(handle.take_result(), Some(Ok(42)));
    }

    #[gpui_kit::test]
    fn tasks_lists_records_in_id_order(cx: &mut TestAppContext) {
        let (service, first, second) = cx.update(|cx| {
            let service = TaskService::new();
            let first = service.spawn(&test_rt::runtime(cx), "first", |_, _| async {
                Ok::<u32, TaskError>(1)
            });
            let second = service.spawn(&test_rt::runtime(cx), "second", |_, _| async {
                Ok::<u32, TaskError>(2)
            });
            (service, first, second)
        });
        cx.run_until_parked();
        assert_eq!(service.tasks().len(), 2);
        assert_eq!(service.tasks()[0].id, first.id());
        assert_eq!(service.tasks()[1].id, second.id());
    }

    #[gpui_kit::test]
    fn group_concurrency_limit_queues_and_runs_by_priority(cx: &mut TestAppContext) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};

        let active = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));
        let order = Arc::new(Mutex::new(Vec::new()));
        let (service, (group, low, high, normal)) = cx.update(|cx| {
            let service = TaskService::new();
            let group =
                service.create_group("限制组", TaskGroupOptions::default().with_max_concurrent(1));
            let make_work = |label: &'static str,
                             active: Arc<AtomicUsize>,
                             max_seen: Arc<AtomicUsize>,
                             order: Arc<Mutex<Vec<&'static str>>>| {
                move |_cancel, _progress| async move {
                    let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                    max_seen.fetch_max(now, Ordering::SeqCst);
                    order.lock().expect("order").push(label);
                    active.fetch_sub(1, Ordering::SeqCst);
                    Ok::<&'static str, TaskError>(label)
                }
            };
            let low = group.spawn_with_priority(
                &test_rt::runtime(cx),
                "low",
                TaskPriority::Low,
                make_work(
                    "low",
                    Arc::clone(&active),
                    Arc::clone(&max_seen),
                    Arc::clone(&order),
                ),
            );
            let high = group.spawn_with_priority(
                &test_rt::runtime(cx),
                "high",
                TaskPriority::High,
                make_work(
                    "high",
                    Arc::clone(&active),
                    Arc::clone(&max_seen),
                    Arc::clone(&order),
                ),
            );
            let normal = group.spawn_with_priority(
                &test_rt::runtime(cx),
                "normal",
                TaskPriority::Normal,
                make_work(
                    "normal",
                    Arc::clone(&active),
                    Arc::clone(&max_seen),
                    Arc::clone(&order),
                ),
            );
            (service, (group, low, high, normal))
        });
        assert_eq!(service.active_count(), 3);
        assert_eq!(
            service.task(high.id()).map(|info| info.status),
            Some(TaskStatus::Queued)
        );
        assert_eq!(
            service.task(normal.id()).map(|info| info.status),
            Some(TaskStatus::Queued)
        );
        assert!(
            !low.outcome()
                .is_some_and(|outcome| matches!(outcome, TaskOutcome::Cancelled))
        );
        cx.run_until_parked();
        assert_eq!(max_seen.load(Ordering::SeqCst), 1, "并发上限必须生效");
        assert_eq!(
            *order.lock().expect("order"),
            vec!["low", "high", "normal"],
            "先到任务立即启动，其余按优先级 High > Normal > Low"
        );
        assert_eq!(low.outcome(), Some(TaskOutcome::Done));
        assert_eq!(high.outcome(), Some(TaskOutcome::Done));
        assert_eq!(normal.outcome(), Some(TaskOutcome::Done));
        assert_eq!(group.active_count(), 0);
    }

    #[gpui_kit::test]
    fn parent_cancel_stops_child_group_tasks_and_disposed_group_rejects_spawns(
        cx: &mut TestAppContext,
    ) {
        let (parent, child) = cx.update(|_| {
            let service = TaskService::new();
            let parent = service.create_group("父组", TaskGroupOptions::default());
            let child = parent.child("子组", TaskGroupOptions::default());
            (parent, child)
        });
        let (parent_handle, child_handle) = cx.update(|cx| {
            let parent_handle =
                parent.spawn(&test_rt::runtime(cx), "父任务", |cancel, _| async move {
                    cancel.wait().await;
                    Err::<(), TaskError>(TaskError::Cancelled)
                });
            let child_handle =
                child.spawn(&test_rt::runtime(cx), "子任务", |cancel, _| async move {
                    cancel.wait().await;
                    Err::<(), TaskError>(TaskError::Cancelled)
                });
            (parent_handle, child_handle)
        });
        cx.run_until_parked();
        assert_eq!(parent.active_count(), 2);
        assert_eq!(parent.cancel_all(), 2, "父组取消级联子组任务");
        cx.run_until_parked();
        assert_eq!(parent_handle.outcome(), Some(TaskOutcome::Cancelled));
        assert_eq!(child_handle.outcome(), Some(TaskOutcome::Cancelled));
        assert_eq!(child.active_count(), 0);

        assert_eq!(child.dispose(), 0);
        assert!(child.is_disposed());
        let late = cx.update(|cx| {
            child.spawn(&test_rt::runtime(cx), "迟到", |_, _| async {
                Ok::<(), TaskError>(())
            })
        });
        assert_eq!(late.outcome(), Some(TaskOutcome::Cancelled));
        assert_eq!(late.take_result(), Some(Err(TaskError::Cancelled)));
    }

    #[gpui_kit::test]
    fn cleanup_policies_retain_remove_or_keep_last_finished_records(cx: &mut TestAppContext) {
        let (service, retain, remove, keep_last) = cx.update(|_| {
            let service = TaskService::new();
            let retain = service.create_group(
                "retain",
                TaskGroupOptions::default().with_cleanup(TaskCleanupPolicy::Retain),
            );
            let remove = service.create_group(
                "remove",
                TaskGroupOptions::default().with_cleanup(TaskCleanupPolicy::RemoveOnFinish),
            );
            let keep_last = service.create_group(
                "keep-last",
                TaskGroupOptions::default().with_cleanup(TaskCleanupPolicy::KeepLast(2)),
            );
            (service, retain, remove, keep_last)
        });
        let retain_handle = cx.update(|cx| {
            retain.spawn(&test_rt::runtime(cx), "r", |_, _| async {
                Ok::<u32, TaskError>(1)
            })
        });
        let remove_handle = cx.update(|cx| {
            remove.spawn(&test_rt::runtime(cx), "rm", |_, _| async {
                Ok::<u32, TaskError>(2)
            })
        });
        let keep_handles: Vec<_> = cx.update(|cx| {
            (0..3)
                .map(|index| {
                    keep_last.spawn(
                        &test_rt::runtime(cx),
                        format!("k{index}"),
                        move |_, _| async move { Ok::<u32, TaskError>(index) },
                    )
                })
                .collect()
        });
        cx.run_until_parked();
        assert_eq!(
            service.task(retain_handle.id()).map(|info| info.status),
            Some(TaskStatus::Done)
        );
        assert_eq!(
            remove_handle.outcome(),
            Some(TaskOutcome::Done),
            "句柄保留自身终态"
        );
        assert!(
            service.task(remove_handle.id()).is_none(),
            "RemoveOnFinish 清理记录"
        );
        assert_eq!(keep_handles.len(), 3);
        assert_eq!(
            keep_last.tasks().len(),
            2,
            "KeepLast(2) 只保留最近两条完成记录"
        );
        assert!(service.task(keep_handles[0].id()).is_none());
        assert!(service.task(keep_handles[1].id()).is_some());
        assert!(service.task(keep_handles[2].id()).is_some());
    }

    #[gpui_kit::test]
    fn scoped_service_filters_tasks_and_subscriptions(cx: &mut TestAppContext) {
        let (global, scoped, other, group) = cx.update(|_| {
            let global = TaskService::new();
            let group = global.create_group("工程 A", TaskGroupOptions::default());
            let other_group = global.create_group("工程 B", TaskGroupOptions::default());
            let scoped = group.service();
            let other = other_group.service();
            (global, scoped, other, group)
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&events);
        let _subscription =
            scoped.subscribe(move |event| seen.borrow_mut().push(event.label.clone()));
        let scoped_handle = cx.update(|cx| {
            scoped.spawn(&test_rt::runtime(cx), "工程 A 任务", |_, _| async {
                Ok::<u32, TaskError>(1)
            })
        });
        let other_handle = cx.update(|cx| {
            other.spawn(&test_rt::runtime(cx), "工程 B 任务", |_, _| async {
                Ok::<u32, TaskError>(2)
            })
        });
        cx.run_until_parked();
        assert_eq!(global.tasks().len(), 2);
        assert_eq!(scoped.tasks().len(), 1);
        assert!(scoped.task(other_handle.id()).is_none());
        assert!(!scoped.cancel(other_handle.id()));
        assert!(events.borrow().iter().all(|label| label == "工程 A 任务"));
        assert!(!events.borrow().is_empty());
        drop(scoped_handle);
        assert_eq!(group.active_count(), 0);
    }

    #[gpui_kit::test]
    fn progress_subscription_coalesces_and_emits_started_progress_and_finished(
        cx: &mut TestAppContext,
    ) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&events);
        let (handle, service) = cx.update(|cx| {
            let service = TaskService::new();
            service.set_progress_throttle(Duration::ZERO);
            let seen = Rc::clone(&seen);
            let _subscription =
                service.subscribe(move |event| seen.borrow_mut().push(event.clone()));
            let handle = service.spawn(
                &test_rt::runtime(cx),
                "进度任务",
                |_, progress| async move {
                    progress.set_stage("阶段一");
                    progress.set_progress(1, Some(3));
                    progress.set_message("处理中");
                    progress.set_progress(3, Some(3));
                    Ok::<u32, TaskError>(7)
                },
            );
            // 订阅句柄需跟随 service 存活；保存在 service 内部订阅表，drop TaskSubscription 才退订。
            std::mem::forget(_subscription);
            (handle, service)
        });
        cx.run_until_parked();
        assert_eq!(handle.outcome(), Some(TaskOutcome::Done));
        let events = events.borrow();
        assert!(matches!(
            events.first().map(|event| &event.kind),
            Some(TaskEventKind::Queued)
        ));
        assert!(
            events
                .iter()
                .any(|event| matches!(event.kind, TaskEventKind::Started))
        );
        assert!(
            events
                .iter()
                .any(|event| matches!(event.kind, TaskEventKind::Progress))
        );
        let finished = events
            .iter()
            .find(|event| matches!(event.kind, TaskEventKind::Finished(_)))
            .expect("Finished 事件");
        assert_eq!(finished.progress.done, 3);
        assert!(finished.progress.cancellable);
        assert_eq!(service.active_count(), 0);
    }

    #[gpui_kit::test]
    fn handle_drop_wakes_cancel_waiter_and_skips_completion_callback(cx: &mut TestAppContext) {
        let called = Rc::new(Cell::new(false));
        let callback_called = Rc::clone(&called);
        let (service, id) = cx.update(|cx| {
            let service = TaskService::new();
            let handle = service.spawn_with_completion(
                &test_rt::runtime(cx),
                "长任务",
                |cancel, _| async move {
                    cancel.wait().await;
                    Err::<(), TaskError>(TaskError::Cancelled)
                },
                move |_, _, _| callback_called.set(true),
            );
            let id = handle.id();
            drop(handle);
            (service, id)
        });
        cx.run_until_parked();
        assert_eq!(
            service.task(id).expect("记录").status,
            TaskStatus::Cancelled
        );
        assert!(!called.get(), "handle 已 drop 时不应再执行完成回调");
    }
}
