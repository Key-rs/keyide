//! P8.3：Workspace 启用底栏跨左右工具窗的 opt-in 布局。

use super::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, px, size};

#[gpui_kit::test]
fn the_workspace_enables_the_spanning_bottom_dock(cx: &mut TestAppContext) {
    let base = std::env::temp_dir().join(format!(
        "keyide-workspace-spanning-dock-{}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("创建临时工程");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装入工作区");
    });
    cx.run_until_parked();

    let mut slot = None;
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(1384.), px(992.)), |window, cx| {
            let view = cx.new(|cx| Workspace::new(window, cx));
            slot = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into();
    let view = slot.expect("Workspace 实体");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .expect("渲染主窗口");

    // Workspace 构造时把 DockArea 切到 P8.3 的 opt-in 模式：底栏横跨左右工具窗下方。
    assert!(
        cx.read(|cx| view.read(cx).dock_area.read(cx).bottom_dock_spans_sides()),
        "Workspace 应启用 bottom_dock_spans_sides"
    );
    std::fs::remove_dir_all(&base).ok();
}
