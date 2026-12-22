//! 无头窗口夹具（自 `skin.rs` 测试模块原样迁出，切片 8c·2）。
//!
//! 编辑区面板的渲染契约和 dock 皮肤共用同一套"开一扇窗、画一帧、按 id 找元素"的机器，
//! 留在 skin 里跨模块用会逼出可见性体操，所以独立成文件。仅测试构建存在。

use std::rc::Rc;

use gpui_kit::component::dock::{DockArea, DockLayout, DockPlacement, DockSkin};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, IntoElement, ParentElement, Render, Styled,
    TestAppContext, Window, div, px, size,
};

use crate::dock::panels;
use crate::dock::skin::KeyideDock;
use crate::plugin::PanelName;
use keyide_ui::api::dialogs::DialogRuntime;

/// 只装停靠区的最小窗口。生产入口是 `Workspace`，但它要读存档、建 OS 窗口，
/// 渲染契约只需要"一个戴着本皮肤的 DockArea 在窗口里画过一帧"。
pub(crate) struct Harness {
    area: Entity<DockArea>,
    dialog_runtime: Entity<DialogRuntime>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(self.area.clone())
            .child(self.dialog_runtime.clone())
    }
}

fn dialog_runtime(cx: &mut gpui_kit::App) -> Entity<DialogRuntime> {
    let dialog_service = keyide_ui::api::host::current_application(cx)
        .map(|application| (*application.dialogs()).clone())
        .unwrap_or_default();
    cx.new(|cx| {
        DialogRuntime::new(
            dialog_service,
            Some(std::rc::Rc::new(keyide_ui::api::dialogs::handle_outcome)),
            cx,
        )
    })
}

/// 开一扇 900×600 的无头窗口，把 `names` 排进**指定区域**的一个标签组。
///
/// 底线那条契约按区域分叉（`anchor == BOTTOM` 是第一条件），所以夹具必须能把面板放进
/// 左栏、右栏和下栏，而不只是中心区。`set_dock` 自己会把 `Center` 转给 `set_center`。
pub(crate) fn open_in(
    cx: &mut TestAppContext,
    placement: DockPlacement,
    names: &[PanelName],
) -> AnyWindowHandle {
    cx.update(crate::app::init);
    open_in_existing(cx, placement, names)
}

/// 同 [`open_in`]，但假定 `app::init` / `init_with_folder_in` 已装配过全局，不重置工作区。
pub(crate) fn open_in_existing(
    cx: &mut TestAppContext,
    placement: DockPlacement,
    names: &[PanelName],
) -> AnyWindowHandle {
    let mut area = None;
    let window = cx.open_window(size(px(900.), px(600.)), |window, cx| {
        let this = cx.new(|cx| {
            let skin = DockSkin::new(cx);
            let weak = cx.weak_entity();
            DockArea::new(
                "main",
                Some(crate::dock::persistence::LAYOUT_VERSION),
                window,
                cx,
            )
            .with_renderer(Rc::new(KeyideDock::new(skin, weak)))
        });
        let layout = names.iter().fold(DockLayout::tabs(), |layout, name| {
            let view = panels::handle(*name, window, cx).expect("夹具里的面板名必须已注册");
            layout.panel_view(view, cx)
        });
        this.update(cx, |this, cx| this.set_dock(placement, layout, window, cx));
        area = Some(this);
        Harness {
            area: area.take().expect("上面刚建好"),
            dialog_runtime: dialog_runtime(cx),
        }
    });
    window.into()
}

/// 同 [`open_in_existing`]，但把窗口内容包进 `gpui_kit` Root，提供真实应用里
/// 的通知/弹窗/浮层宿主（Commit 面板提交提示与回滚确认依赖它）。
pub(crate) fn open_in_existing_rooted(
    cx: &mut TestAppContext,
    placement: DockPlacement,
    names: &[PanelName],
) -> AnyWindowHandle {
    let mut area = None;
    let window = cx.open_window(size(px(900.), px(600.)), |window, cx| {
        let this = cx.new(|cx| {
            let skin = DockSkin::new(cx);
            let weak = cx.weak_entity();
            DockArea::new(
                "main",
                Some(crate::dock::persistence::LAYOUT_VERSION),
                window,
                cx,
            )
            .with_renderer(Rc::new(KeyideDock::new(skin, weak)))
        });
        let layout = names.iter().fold(DockLayout::tabs(), |layout, name| {
            let view = panels::handle(*name, window, cx).expect("夹具里的面板名必须已注册");
            layout.panel_view(view, cx)
        });
        this.update(cx, |this, cx| this.set_dock(placement, layout, window, cx));
        area = Some(this);
        let runtime = dialog_runtime(cx);
        let harness = cx.new(|_| Harness {
            area: area.take().expect("上面刚建好"),
            dialog_runtime: runtime,
        });
        gpui_kit::component::Root::new(harness, window, cx)
    });
    window.into()
}

/// 面板放进中心区，其余同 [`open_in`]。
pub(crate) fn open(cx: &mut TestAppContext, names: &[PanelName]) -> AnyWindowHandle {
    open_in(cx, DockPlacement::Center, names)
}

/// 面板放进中心区，沿用当前已装配的工作区（不调用 `app::init`）。
pub(crate) fn open_existing(cx: &mut TestAppContext, names: &[PanelName]) -> AnyWindowHandle {
    open_in_existing(cx, DockPlacement::Center, names)
}
