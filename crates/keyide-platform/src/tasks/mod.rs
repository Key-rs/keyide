//! 平台后台任务：GPUI 执行器之上的 TaskService（取消 / generation / 进度 / 结果）。
//!
//! 所有权约定：前台持有 Entity/状态；后台只拿 `Send` 数据/快照并返回数据。`spawn` 用
//! `App::background_spawn` 跑工作，再用 foreground executor 的本地任务把结果写回任务表
//! 和 `TaskHandle`；取消是协作式的（`CancelToken` + drop `Task`）。

mod cancel;
mod progress;

pub use cancel::{CancelToken, Generation, GenerationCounter};
pub use progress::{ProgressReporter, ProgressSnapshot};

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::rc::Rc;

use gpui_kit::{App, AppContext as _, Task};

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

struct TaskRecord {
    label: String,
    status: TaskStatus,
    progress: ProgressReporter,
}

struct TaskServiceInner {
    next_id: Cell<u64>,
    records: RefCell<HashMap<TaskId, TaskRecord>>,
    tokens: RefCell<HashMap<TaskId, CancelToken>>,
}

impl TaskServiceInner {
    fn allocate(&self, label: String, progress: ProgressReporter) -> TaskId {
        let next = self.next_id.get().saturating_add(1);
        self.next_id.set(next);
        let id = TaskId(next);
        self.records.borrow_mut().insert(
            id,
            TaskRecord {
                label,
                status: TaskStatus::Queued,
                progress,
            },
        );
        id
    }

    fn set_status(&self, id: TaskId, status: TaskStatus) {
        if let Some(record) = self.records.borrow_mut().get_mut(&id) {
            record.status = status;
        }
    }

    fn finish(&self, id: TaskId, status: TaskStatus) {
        self.set_status(id, status);
        self.tokens.borrow_mut().remove(&id);
    }

    fn mark_cancelled_if_unfinished(&self, id: TaskId) {
        let mut records = self.records.borrow_mut();
        if let Some(record) = records.get_mut(&id)
            && !record.status.is_finished()
        {
            record.status = TaskStatus::Cancelled;
        }
    }
}

/// 平台任务服务。句柄可克隆（内部共享主线程状态）；`spawn` 需要 GPUI `App`。
#[derive(Clone)]
pub struct TaskService {
    inner: Rc<TaskServiceInner>,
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
                records: RefCell::new(HashMap::new()),
                tokens: RefCell::new(HashMap::new()),
            }),
        }
    }

    /// 提交一个后台任务。`work` 在前台被调用以创建 `Send` future，再交给后台执行器。
    ///
    /// `TaskHandle` 被 drop 时取消任务（协作式）并把未完成记录标为 `Cancelled`。
    pub fn spawn<T, F, Fut>(&self, cx: &App, label: impl Into<String>, work: F) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
    {
        self.spawn_with_completion(cx, label, work, |_, _, _| {})
    }

    /// 同 [`TaskService::spawn`]，但完成时在前台调用 `on_complete`。
    ///
    /// 回调在结果槽取出前执行，`result` 为 `Some(&T)` 当且仅当任务成功；`outcome` 给出终态。
    /// 回调可用来更新实体、释放工程 `ReadinessGuard` 等（运行在 GPUI 主线程）。
    pub fn spawn_with_completion<T, F, Fut, C>(
        &self,
        cx: &App,
        label: impl Into<String>,
        work: F,
        on_complete: C,
    ) -> TaskHandle<T>
    where
        T: Send + 'static,
        F: FnOnce(CancelToken, ProgressReporter) -> Fut,
        Fut: Future<Output = Result<T, TaskError>> + Send + 'static,
        C: FnOnce(&mut App, Option<&T>, &TaskOutcome) + 'static,
    {
        let cancel = CancelToken::new();
        let progress = ProgressReporter::new();
        let id = self.inner.allocate(label.into(), progress.clone());
        self.inner.tokens.borrow_mut().insert(id, cancel.clone());

        let background = cx.background_spawn(work(cancel.clone(), progress.clone()));
        let inner = self.inner.clone();
        let completion_cancel = cancel.clone();
        let result = Rc::new(RefCell::new(None));
        let result_slot = result.clone();
        let async_app = cx.to_async();
        let completion = cx.foreground_executor().spawn(async move {
            inner.set_status(id, TaskStatus::Running);
            let (result, status) = match background.await {
                Ok(_) if completion_cancel.is_cancelled() => {
                    (Err(TaskError::Cancelled), TaskStatus::Cancelled)
                }
                Ok(value) => (Ok(value), TaskStatus::Done),
                Err(TaskError::Cancelled) => (Err(TaskError::Cancelled), TaskStatus::Cancelled),
                Err(TaskError::Failed(message)) => (
                    Err(TaskError::Failed(message.clone())),
                    TaskStatus::Failed(message),
                ),
            };
            let outcome = outcome_of(&status);
            inner.finish(id, status);
            async_app.update(|app| on_complete(app, result.as_ref().ok(), &outcome));
            *result_slot.borrow_mut() = Some(result);
        });

        TaskHandle {
            id,
            inner: self.inner.clone(),
            cancel,
            progress,
            result,
            _completion: Some(completion),
        }
    }

    pub fn task(&self, id: TaskId) -> Option<TaskInfo> {
        let records = self.inner.records.borrow();
        let record = records.get(&id)?;
        Some(TaskInfo {
            id,
            label: record.label.clone(),
            status: record.status.clone(),
            progress: record.progress.snapshot(),
        })
    }

    pub fn tasks(&self) -> Vec<TaskInfo> {
        let records = self.inner.records.borrow();
        let mut infos: Vec<TaskInfo> = records
            .iter()
            .map(|(id, record)| TaskInfo {
                id: *id,
                label: record.label.clone(),
                status: record.status.clone(),
                progress: record.progress.snapshot(),
            })
            .collect();
        infos.sort_by_key(|info| info.id);
        infos
    }

    pub fn active_count(&self) -> usize {
        self.inner
            .records
            .borrow()
            .values()
            .filter(|record| !record.status.is_finished())
            .count()
    }

    pub fn progress(&self, id: TaskId) -> Option<ProgressSnapshot> {
        self.inner
            .records
            .borrow()
            .get(&id)
            .map(|record| record.progress.snapshot())
    }

    /// 请求取消某个任务；找到活动任务返回 true（协作式，实际停止看后台检查点）。
    pub fn cancel(&self, id: TaskId) -> bool {
        let tokens = self.inner.tokens.borrow();
        match tokens.get(&id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }
}

/// 单个任务的控制/查询句柄。`T` 是任务成功时的返回类型。
pub struct TaskHandle<T: 'static> {
    id: TaskId,
    inner: Rc<TaskServiceInner>,
    cancel: CancelToken,
    progress: ProgressReporter,
    result: Rc<RefCell<Option<Result<T, TaskError>>>>,
    _completion: Option<Task<()>>,
}

impl<T: 'static> TaskHandle<T> {
    pub fn id(&self) -> TaskId {
        self.id
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn is_finished(&self) -> bool {
        self.outcome().is_some()
    }

    pub fn outcome(&self) -> Option<TaskOutcome> {
        let service = TaskService {
            inner: self.inner.clone(),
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
        self.cancel.cancel();
        self.inner.mark_cancelled_if_unfinished(self.id);
        self.inner.tokens.borrow_mut().remove(&self.id);
        self._completion.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn a_background_task_completes_and_exposes_its_result(cx: &mut TestAppContext) {
        let (service, handle) = cx.update(|cx| {
            let service = TaskService::new();
            let handle = service.spawn(cx, "demo", |cancel, progress| async move {
                progress.set_stage("计算");
                progress.set_progress(1, Some(2));
                cancel.check()?;
                progress.set_progress(2, Some(2));
                Ok::<u32, TaskError>(42)
            });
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
            let handle = service.spawn(cx, "cancel", |cancel, _| async move {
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
            let handle = service.spawn(
                cx,
                "drop",
                |_cancel, _| async move { Ok::<u32, TaskError>(9) },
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
        assert_eq!(service.active_count(), 0);
    }

    #[gpui_kit::test]
    fn a_failed_task_keeps_its_error_message(cx: &mut TestAppContext) {
        let (service, handle) = cx.update(|cx| {
            let service = TaskService::new();
            let handle = service.spawn(cx, "fail", |_, _| async move {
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
        let info = service.task(handle.id()).expect("记录");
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
                cx,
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
            let first = service.spawn(cx, "first", |_, _| async { Ok::<u32, TaskError>(1) });
            let second = service.spawn(cx, "second", |_, _| async { Ok::<u32, TaskError>(2) });
            (service, first, second)
        });
        cx.run_until_parked();
        assert_eq!(service.tasks().len(), 2);
        assert_eq!(service.tasks()[0].id, first.id());
        assert_eq!(service.tasks()[1].id, second.id());
    }
}
