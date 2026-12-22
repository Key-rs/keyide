use gpui_kit::TestAppContext;
use keyide_platform::tasks::{TaskError, TaskOutcome};
use keyide_ui::api::runtime::TaskServiceGpuiExt as _;

#[gpui_kit::test]
fn task_events_update_runtime_snapshot_and_cancel_reaches_project_tasks(cx: &mut TestAppContext) {
    cx.update(crate::app::init);
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let runtime = cx.update(|cx| crate::workspace_session::task_status(cx).expect("任务状态中心"));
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
    let cancelled = cx.update(|cx| runtime.update(cx, |runtime, _| runtime.cancel(handle.id())));
    assert!(cancelled);
    cx.run_until_parked();
    assert_eq!(handle.outcome(), Some(TaskOutcome::Cancelled));
    cx.read(|cx| assert_eq!(runtime.read(cx).active_count(), 0));
}
