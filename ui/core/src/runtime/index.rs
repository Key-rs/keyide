//! 产品侧索引运行时：工程打开时启动后台索引，监听索引失效事件并防抖触发增量/全量同步。
//!
//! 平台 `IndexService` 只负责索引状态、后台任务与缓存；本运行时是它的真实产品消费者：
//! VFS / ProjectModel / Settings 的变更会以 `IndexEvent::Invalidated` 到达，这里合并成
//! 一次 `flush`，避免每次文件事件都立刻重建或阻塞 UI。

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::{Context, Task};
use keyide_platform::application::Project;
use keyide_platform::index::{IndexEvent, IndexService};
use keyide_platform::runtime::Runtime;

/// 失效事件合并窗口：窗口内多次 VFS 事件只触发一次同步。
pub const INDEX_SYNC_DEBOUNCE: Duration = Duration::from_millis(120);

pub struct IndexRuntime {
    root: Option<PathBuf>,
    service: Option<IndexService>,
    runtime: Option<Runtime>,
    events_task: Option<Task<()>>,
    debounce_task: Option<Task<()>>,
}

impl IndexRuntime {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            service: None,
            runtime: None,
            events_task: None,
            debounce_task: None,
        }
    }

    #[allow(dead_code)] // 诊断/测试查询入口
    pub fn root(&self) -> Option<&std::path::Path> {
        self.root.as_deref()
    }

    #[allow(dead_code)] // 诊断/测试查询入口
    pub fn service(&self) -> Option<&IndexService> {
        self.service.as_ref()
    }

    /// 工程打开/切换：取消旧工程任务与防抖窗口，订阅新工程索引事件并启动索引。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.debounce_task = None;
        self.events_task = None;
        if let Some(old) = self.service.take() {
            old.cancel();
        }
        self.root = root;
        let service = project.index().clone();
        self.service = Some(service.clone());
        if self.root.is_none() {
            self.runtime = None;
            cx.notify();
            return;
        }
        let runtime = project
            .application()
            .runtime()
            .unwrap_or_else(|| crate::runtime::runtime(cx));
        self.runtime = Some(runtime.clone());
        service.start(&runtime);
        let mut events = service.event_stream();
        self.events_task = Some(cx.spawn(async move |weak, cx| {
            while let Some(event) = events.next().await {
                if weak
                    .update(cx, |runtime, cx| runtime.on_index_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn on_index_event(&mut self, event: IndexEvent, cx: &mut Context<Self>) {
        if matches!(event, IndexEvent::Invalidated { .. }) {
            self.schedule_flush(cx);
            cx.notify();
        }
    }

    fn schedule_flush(&mut self, cx: &mut Context<Self>) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let Some(runtime) = self.runtime.clone() else {
            return;
        };
        self.debounce_task = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(INDEX_SYNC_DEBOUNCE).await;
            let _ = weak.update(cx, |_runtime, _cx| {
                service.flush(&runtime);
            });
        }));
    }
}

impl crate::runtime::window_services::WindowService for IndexRuntime {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        IndexRuntime::open_project(self, root, project, cx);
    }
}
