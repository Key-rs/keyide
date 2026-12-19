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
        let service = crate::host::host_application(cx)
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
