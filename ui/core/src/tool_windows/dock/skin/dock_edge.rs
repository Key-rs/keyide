//! 外沿停靠区的拖拽手柄：保留命中带和悬停/拖拽指示，不画静止态的 1px 分隔线。

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::{
    HandleEdge, LayoutDirection, ResizeHandleContext, ResizeHandleRenderer, ResizeHandleState,
    resize_handle,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{DockContext, DockPlacement};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Axis, Bounds, Context, Element, ElementId, Empty,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, Render, Style, Styled as _, Window, deferred, div,
    px,
};

/// 当前正在拖拽哪一块外沿停靠区；同一时刻只可能有一块。
#[derive(Default)]
pub(super) struct DockResizeState {
    resizing: Cell<Option<DockPlacement>>,
}

impl DockResizeState {
    pub(super) fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }
}

#[derive(Clone)]
struct DockResizeDrag;

impl Render for DockResizeDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

pub(super) fn render(
    dock: &DockContext,
    content: AnyElement,
    state: Rc<DockResizeState>,
    cx: &mut App,
) -> AnyElement {
    let placement = dock.placement();
    let physical = placement.physical(LayoutDirection::global(cx));
    let edge = match physical {
        DockPlacement::Left => HandleEdge::Trailing,
        _ => HandleEdge::Leading,
    };
    let id = match placement {
        DockPlacement::Left => "keyide-dock-handle-left",
        DockPlacement::Right => "keyide-dock-handle-right",
        DockPlacement::Bottom => "keyide-dock-handle-bottom",
        DockPlacement::Center => "keyide-dock-handle-center",
    };
    let drag_state = state.clone();
    let handle = resize_handle(id, placement.axis())
        .inside(edge)
        .with_appearance(dock_handle_appearance())
        .on_drag(DockResizeDrag, move |_, _, _, cx| {
            cx.stop_propagation();
            drag_state.resizing.set(Some(placement));
            cx.new(|_| DockResizeDrag)
        });
    div()
        .flex()
        .size_full()
        .relative()
        .child(content)
        .child(handle)
        .child(DockResizeTracker {
            dock: dock.clone(),
            state,
        })
        .into_any_element()
}

fn dock_handle_appearance() -> ResizeHandleRenderer {
    Rc::new(|handle, _window, cx| Some(render_handle(handle, cx)))
}

fn render_handle(handle: &ResizeHandleContext, cx: &mut App) -> AnyElement {
    let (length, opacity) = match handle.state() {
        ResizeHandleState::Idle => (px(0.), 0.),
        ResizeHandleState::Hovered => (px(20.), 0.35),
        ResizeHandleState::Pressed => (px(28.), 0.6),
        ResizeHandleState::Dragging => (px(44.), 0.9),
    };
    let axis = handle.axis();
    let line = div().flex_none().flex().map(|line| match axis {
        Axis::Horizontal => line.w(px(1.)).h_full().items_center(),
        Axis::Vertical => line.h(px(1.)).w_full().items_start().justify_center(),
    });
    if length <= px(0.5) {
        return line.into_any_element();
    }
    let pill = div()
        .flex_none()
        .rounded(cx.theme().radius_full())
        .bg(cx.theme().muted_foreground)
        .opacity(opacity)
        .map(|pill| match axis {
            Axis::Horizontal => pill.w(px(3.)).h(length).ml((px(3.) - px(1.)) * -0.5),
            Axis::Vertical => pill.h(px(3.)).w(length).mt((px(3.) - px(1.)) * -0.5),
        });
    line.child(deferred(pill).into_any_element())
        .into_any_element()
}

struct DockResizeTracker {
    dock: DockContext,
    state: Rc<DockResizeState>,
}

impl Element for DockResizeTracker {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (window.request_layout(Style::default(), None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        _: &mut App,
    ) {
        let placement = self.dock.placement();
        if self.state.resizing.get() != Some(placement) {
            return;
        }
        window.on_mouse_event({
            let dock = self.dock.clone();
            let state = self.state.clone();
            move |event: &MouseMoveEvent, phase, window, cx| {
                if !phase.bubble() || state.resizing.get() != Some(placement) {
                    return;
                }
                if event.pressed_button != Some(MouseButton::Left) {
                    finish_dock_resize(&dock, &state, window, cx);
                    return;
                }
                dock.resize_to(event.position, window, cx);
            }
        });
        window.on_mouse_event({
            let dock = self.dock.clone();
            let state = self.state.clone();
            move |_: &MouseUpEvent, phase, window, cx| {
                if !phase.bubble() || state.resizing.get() != Some(placement) {
                    return;
                }
                finish_dock_resize(&dock, &state, window, cx);
            }
        });
    }
}

fn finish_dock_resize(
    dock: &DockContext,
    state: &DockResizeState,
    window: &mut Window,
    cx: &mut App,
) {
    state.resizing.set(None);
    dock.end_resize(window, cx);
}
