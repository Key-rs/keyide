use gpui_kit::base::input::{GutterColumn, InputHitArea};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, InputEvent as _, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, TestAppContext, point, px, size,
};
use keyide_platform::debugger::{DebugEvent, StoppedEvent};
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;
use std::path::PathBuf;

use crate::workspace::Workspace;

const KEY: &str = "idea.settings.build.debugger.general";
const DEBUG: crate::plugin::PanelName = crate::plugin::PanelName("debug");

fn project(cx: &mut TestAppContext, tag: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "keyide-debug-preferences-{}-{tag}",
        std::process::id()
    ));
    let root = base.join("project");
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| crate::app::init_with_folder_in(cx, &root, base.join("config"), &[]).unwrap());
    root
}

fn open_workspace(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>) {
    let mut frame = None;
    let window = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        frame = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    (window.into(), frame.expect("workspace frame"))
}

#[gpui_kit::test]
fn debugger_breakpoint_and_termination_only_change_the_owning_window(cx: &mut TestAppContext) {
    let root = project(cx, "window");
    let (first, first_frame) = open_workspace(cx);
    let (second, second_frame) = open_workspace(cx);
    for (window, frame) in [(first, &first_frame), (second, &second_frame)] {
        cx.update_window(window, |_, window, cx| {
            let area = frame.read(cx).dock_area.clone();
            area.update(cx, |area, cx| {
                crate::dock::locator::hide(area, DEBUG, window, cx)
            });
            window.render_frame(cx);
        })
        .unwrap();
    }

    let (debug, application) = cx.read(|cx| {
        let first = crate::workspace_runtime::runtime_for_handle(first, cx).unwrap();
        let second = crate::workspace_runtime::runtime_for_handle(second, cx).unwrap();
        let debug = first.read(cx).session.debug();
        assert_ne!(
            debug.entity_id(),
            second.read(cx).session.debug().entity_id()
        );
        (debug, first.read(cx).application())
    });
    let set = |value| {
        application
            .settings_service()
            .set_raw(KEY, SettingScope::Application, value)
            .unwrap()
    };
    let dispatch = |cx: &mut TestAppContext, event| {
        cx.update(|cx| debug.update(cx, |debug, cx| debug.test_dispatch_dap_event(event, cx)));
        cx.run_until_parked();
        for handle in [first, second] {
            cx.update_window(handle, |_, window, cx| window.render_frame(cx))
                .unwrap();
        }
    };
    let stopped = |reason: &str| {
        DebugEvent::Stopped(StoppedEvent {
            reason: reason.to_owned(),
            thread_id: Some(1),
            all_threads_stopped: true,
            description: None,
            text: None,
        })
    };
    let shown = |cx: &mut TestAppContext, frame: &Entity<Workspace>| {
        cx.read(|cx| {
            let frame = frame.read(cx);
            crate::dock::locator::is_shown_for(
                frame.dock_area.read(cx),
                DEBUG,
                frame.host_window_id(),
                cx,
            )
        })
    };

    set(json!({"show_on_breakpoint": false, "focus_on_breakpoint": true}));
    dispatch(cx, stopped("breakpoint"));
    assert!(!shown(cx, &first_frame));
    assert!(!shown(cx, &second_frame));

    set(
        json!({"show_on_breakpoint": true, "focus_on_breakpoint": false, "hide_on_termination": true}),
    );
    dispatch(cx, stopped("step"));
    assert!(!shown(cx, &first_frame), "stepping is not a breakpoint hit");
    dispatch(cx, stopped("breakpoint"));
    assert!(shown(cx, &first_frame));
    assert!(!shown(cx, &second_frame));
    cx.update_window(second, |_, window, cx| {
        let area = second_frame.read(cx).dock_area.clone();
        area.update(cx, |area, cx| {
            crate::dock::locator::reveal(area, DEBUG, window, cx)
        });
    })
    .unwrap();

    dispatch(cx, DebugEvent::Exited { exit_code: Some(0) });
    dispatch(cx, DebugEvent::Terminated);
    assert!(!shown(cx, &first_frame));
    assert!(
        shown(cx, &second_frame),
        "an exiting debuggee must not hide another window's debugger"
    );
    std::fs::remove_dir_all(root.parent().unwrap()).ok();
}

#[gpui_kit::test]
fn debugger_gutter_respects_removal_button_drag_and_confirmation(cx: &mut TestAppContext) {
    let root = project(cx, "gutter");
    let source = root.join("source.txt");
    std::fs::write(&source, "one\ntwo\nthree\n").unwrap();
    let (window, _) = open_workspace(cx);
    let (debug, editor, project) = cx.read(|cx| {
        let runtime = crate::workspace_runtime::runtime_for_handle(window, cx).unwrap();
        let runtime = runtime.read(cx);
        (
            runtime.session.debug(),
            runtime.session.editor(),
            runtime.project(),
        )
    });
    let state = cx
        .update_window(window, |_, window, cx| {
            editor.update(cx, |session, cx| {
                session
                    .open_file(&source, &project.vfs(), window, cx)
                    .unwrap();
            });
            window.render_frame(cx);
            editor.read(cx).active_tab().unwrap().editor().clone()
        })
        .unwrap();
    let gesture = |cx: &mut TestAppContext, button, drop_into_text| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let editor = state.read(cx);
            let row = editor.row_bounds(1).unwrap();
            let y = row.origin.y + row.size.height / 2.;
            let gutter = (0..100)
                .map(|offset| point(row.origin.x + px(offset as f32 + 0.5), y))
                .find(|at| {
                    editor.hit_test(*at).is_some_and(|hit| {
                        matches!(
                            hit.area,
                            InputHitArea::Gutter {
                                column: Some(GutterColumn::Decorations),
                                ..
                            }
                        )
                    })
                })
                .expect("painted breakpoint column");
            let end = if drop_into_text {
                point(row.origin.x + px(110.), y)
            } else {
                gutter
            };
            let modifiers = Modifiers::default();
            window.dispatch_event(
                MouseMoveEvent {
                    position: gutter,
                    pressed_button: None,
                    modifiers,
                }
                .to_platform_input(),
                cx,
            );
            window.dispatch_event(
                MouseDownEvent {
                    position: gutter,
                    button,
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }
                .to_platform_input(),
                cx,
            );
            if drop_into_text {
                window.dispatch_event(
                    MouseMoveEvent {
                        position: end,
                        pressed_button: Some(button),
                        modifiers,
                    }
                    .to_platform_input(),
                    cx,
                );
            }
            window.dispatch_event(
                MouseUpEvent {
                    position: end,
                    button,
                    modifiers,
                    click_count: 1,
                }
                .to_platform_input(),
                cx,
            );
            window.render_frame(cx);
        })
        .unwrap();
    };
    let has_breakpoint =
        |cx: &mut TestAppContext| cx.read(|cx| debug.read(cx).breakpoints().is_set(&source, 2));
    gesture(cx, MouseButton::Left, false);
    assert!(has_breakpoint(cx));
    gesture(cx, MouseButton::Left, false);
    assert!(!has_breakpoint(cx));

    project.application().settings_service().set_raw(
        KEY,
        SettingScope::Application,
        json!({"breakpoint_removal": "drag_or_middle_click", "confirm_breakpoint_removal": true}),
    ).unwrap();
    gesture(cx, MouseButton::Left, false);
    gesture(cx, MouseButton::Left, false);
    assert!(
        has_breakpoint(cx),
        "alternate mode does not remove on a left click"
    );
    gesture(cx, MouseButton::Left, true);
    assert!(
        !has_breakpoint(cx),
        "drag from the gutter into the editor removes the breakpoint"
    );

    gesture(cx, MouseButton::Left, false);
    cx.update(|cx| {
        debug.update(cx, |debug, cx| {
            debug.set_breakpoint_options(&source, 2, Some("x > 0"), None, None, cx);
        })
    });
    gesture(cx, MouseButton::Middle, false);
    assert!(
        has_breakpoint(cx),
        "conditional breakpoint remains until confirmation"
    );
    cx.update_window(window, |_, window, cx| window.press("escape", cx))
        .unwrap();
    assert!(has_breakpoint(cx));
    gesture(cx, MouseButton::Middle, false);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("ok", cx);
    })
    .unwrap();
    assert!(
        !has_breakpoint(cx),
        "confirming removes the conditional breakpoint"
    );
    std::fs::remove_dir_all(root.parent().unwrap()).ok();
}
