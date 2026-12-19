//! 产品侧任务状态中心（INF-P0.5a）：消费 TaskService 事件流并驱动状态栏任务区。
//!
//! 状态栏只读渲染缓存；事件流用轻量实体刷新，避免在 UI 线程轮询 `ProgressReporter`。

use gpui_kit::{Context, Task};
use keyide_platform::tasks::{TaskEvent, TaskId, TaskInfo, TaskService};

pub struct TaskStatusRuntime {
    service: TaskService,
    tasks: Vec<TaskInfo>,
    revision: u64,
    _events_task: Option<Task<()>>,
}

impl TaskStatusRuntime {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let service = crate::kernel::application(cx)
            .map(|application| (*application.tasks()).clone())
            .unwrap_or_default();
        let tasks = service.tasks();
        let mut events = service.event_stream();
        let events_task = cx.spawn(async move |weak, cx| {
            while let Some(event) = events.next().await {
                if weak
                    .update(cx, |runtime, cx| runtime.on_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            service,
            tasks,
            revision: 0,
            _events_task: Some(events_task),
        }
    }

    fn on_event(&mut self, _event: TaskEvent, cx: &mut Context<Self>) {
        self.tasks = self.service.tasks();
        self.revision = self.revision.wrapping_add(1);
        cx.notify();
    }

    #[allow(dead_code)] // 诊断/任务列表查询入口
    pub fn tasks(&self) -> &[TaskInfo] {
        &self.tasks
    }

    pub fn active_tasks(&self) -> Vec<TaskInfo> {
        self.tasks
            .iter()
            .filter(|info| !info.status.is_finished())
            .cloned()
            .collect()
    }

    #[allow(dead_code)] // 诊断/测试查询入口
    pub fn first_active(&self) -> Option<TaskInfo> {
        self.tasks
            .iter()
            .find(|info| !info.status.is_finished())
            .cloned()
    }

    #[allow(dead_code)] // 诊断/测试查询入口
    pub fn active_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|info| !info.status.is_finished())
            .count()
    }

    #[allow(dead_code)] // 诊断/测试入口
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn service(&self) -> &TaskService {
        &self.service
    }

    #[allow(dead_code)] // 取消入口（状态栏当前直接调用 service.cancel；供任务面板复用）
    pub fn cancel(&self, id: TaskId) -> bool {
        self.service.cancel(id)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use keyide_platform::tasks::{TaskError, TaskOutcome};
    use keyide_ui::runtime::TaskServiceGpuiExt as _;

    #[gpui_kit::test]
    fn task_events_update_runtime_snapshot_and_cancel_reaches_project_tasks(
        cx: &mut TestAppContext,
    ) {
        cx.update(crate::app::init);
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let runtime =
            cx.update(|cx| crate::workspace_session::task_status(cx).expect("任务状态中心"));
        let handle = cx.update(|cx| {
            project
                .tasks()
                .spawn_gpui(cx, "长任务", |cancel, progress| async move {
                    progress.set_stage("处理中");
                    progress.set_progress(1, Some(4));
                    cancel.wait().await;
                    Err::<(), TaskError>(TaskError::Cancelled)
                })
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(runtime.active_count(), 1);
            let active = runtime.first_active().expect("活动任务");
            assert_eq!(active.label, "长任务");
            assert_eq!(active.progress.done, 1);
            assert_eq!(active.progress.total, Some(4));
            assert!(active.progress.cancellable);
            assert!(runtime.revision() > 0);
        });
        let cancelled =
            cx.update(|cx| runtime.update(cx, |runtime, _| runtime.cancel(handle.id())));
        assert!(cancelled);
        cx.run_until_parked();
        assert_eq!(handle.outcome(), Some(TaskOutcome::Cancelled));
        cx.read(|cx| assert_eq!(runtime.read(cx).active_count(), 0));
    }
}
