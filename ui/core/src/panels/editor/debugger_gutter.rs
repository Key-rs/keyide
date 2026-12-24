//! Recognize debugger gestures from the editor's painted gutter columns.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::input::{GutterColumn, InputHitArea};
use gpui_kit::component::input::EditorState;
use gpui_kit::{Div, Entity, InteractiveElement as _, MouseButton, Stateful, Window};

use crate::editor::session::EditorSession;
use crate::panels::debug_service;
use crate::runtime::debug::preferences::BreakpointRemoval;

#[derive(Clone, Copy)]
enum Gesture {
    Toggle,
    RemoveByDrop,
    RemoveByMiddleClick,
    RunToCursor,
}

#[derive(Clone, Copy)]
struct Press {
    gesture: Gesture,
    line: u32,
    button: MouseButton,
}

#[derive(Clone, Default)]
pub(super) struct DebuggerGutter(Rc<Cell<Option<Press>>>);

impl DebuggerGutter {
    pub(super) fn install(
        &self,
        container: Stateful<Div>,
        state: &Entity<EditorState>,
        session: &Entity<EditorSession>,
    ) -> Stateful<Div> {
        let pressed = self.0.clone();
        let down_state = state.clone();
        let down_session = session.clone();
        let release = self.0.clone();
        let up_state = state.clone();
        let up_session = session.clone();
        container
            .capture_any_mouse_down(move |event, window: &mut Window, cx| {
                pressed.set(None);
                if event.modifiers.modified() || event.click_count != 1 {
                    return;
                }
                let Some(hit) = down_state.read(cx).hit_test(event.position) else {
                    return;
                };
                if hit.spacer {
                    return;
                }
                let Some(line) = line_number(hit.row) else {
                    return;
                };
                let Some(tab) = down_session.read(cx).active_tab() else {
                    return;
                };
                if tab.editor() != &down_state {
                    return;
                }
                let Some(runtime) = debug_service::workspace(window, cx) else {
                    return;
                };
                let debug = runtime.read(cx).session.debug();
                let debug = debug.read(cx);
                let prefs = debug.preferences();
                let alternate = prefs.breakpoint_removal == BreakpointRemoval::DragOrMiddleClick;
                let has_breakpoint = || debug.breakpoints().is_set(tab.path(), line);
                let gesture = match (event.button, hit.area) {
                    (
                        MouseButton::Left,
                        InputHitArea::Gutter {
                            column: Some(GutterColumn::Decorations),
                            ..
                        },
                    ) => {
                        if alternate && has_breakpoint() {
                            Gesture::RemoveByDrop
                        } else {
                            Gesture::Toggle
                        }
                    }
                    (
                        MouseButton::Middle,
                        InputHitArea::Gutter {
                            column: Some(GutterColumn::Decorations),
                            ..
                        },
                    ) if alternate && has_breakpoint() => Gesture::RemoveByMiddleClick,
                    (
                        MouseButton::Left,
                        InputHitArea::Gutter {
                            column: Some(GutterColumn::LineNumbers),
                            ..
                        },
                    ) if debug.can_run_to_cursor(&prefs) => Gesture::RunToCursor,
                    _ => return,
                };
                pressed.set(Some(Press {
                    gesture,
                    line,
                    button: event.button,
                }));
                window.prevent_default();
                cx.stop_propagation();
            })
            .capture_any_mouse_up(move |event, window: &mut Window, cx| {
                let Some(press) = release.take() else { return };
                if event.button != press.button {
                    return;
                }
                window.prevent_default();
                cx.stop_propagation();
                let Some(hit) = up_state.read(cx).hit_test(event.position) else {
                    return;
                };
                let Some(tab) = up_session.read(cx).active_tab() else {
                    return;
                };
                if tab.editor() != &up_state {
                    return;
                }
                let same_line = !hit.spacer && line_number(hit.row) == Some(press.line);
                let valid_release = match press.gesture {
                    Gesture::Toggle | Gesture::RemoveByMiddleClick => {
                        same_line
                            && matches!(
                                hit.area,
                                InputHitArea::Gutter {
                                    column: Some(GutterColumn::Decorations),
                                    ..
                                }
                            )
                    }
                    Gesture::RemoveByDrop => matches!(hit.area, InputHitArea::Text { .. }),
                    Gesture::RunToCursor => {
                        same_line
                            && matches!(
                                hit.area,
                                InputHitArea::Gutter {
                                    column: Some(GutterColumn::LineNumbers),
                                    ..
                                }
                            )
                    }
                };
                if !valid_release {
                    return;
                }
                let Some(runtime) = debug_service::workspace(window, cx) else {
                    return;
                };
                let debug = runtime.read(cx).session.debug();
                let path = tab.path().to_path_buf();
                match press.gesture {
                    Gesture::Toggle => {
                        debug_service::toggle_breakpoint(&debug, &path, press.line, window, cx)
                    }
                    Gesture::RemoveByDrop | Gesture::RemoveByMiddleClick => {
                        debug_service::remove_breakpoint(&debug, &path, press.line, window, cx);
                    }
                    Gesture::RunToCursor => {
                        debug.update(cx, |debug, cx| debug.run_to_cursor(&path, press.line, cx));
                    }
                }
            })
    }
}

fn line_number(row: Option<usize>) -> Option<u32> {
    u32::try_from(row?).ok()?.checked_add(1)
}
