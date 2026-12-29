//! Search Everywhere opening paths: double Shift, timeout/interruption and Find Action.

use std::time::Duration;

use gpui_kit::base::IndexPath;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, InputEvent as _, KeyDownEvent, KeyUpEvent, Keystroke,
    Modifiers, ModifiersChangedEvent, TestAppContext,
};

use super::tests::open_fresh_workspace;

fn shift_event(cx: &mut TestAppContext, handle: AnyWindowHandle, modifiers: Modifiers) {
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_event(
            ModifiersChangedEvent {
                modifiers,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
}

fn tap_shift(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    shift_event(cx, handle, Modifiers::shift());
    shift_event(cx, handle, Modifiers::none());
}

fn double_tap_shift(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    tap_shift(cx, handle);
    tap_shift(cx, handle);
}

fn search_visible(cx: &mut TestAppContext, handle: AnyWindowHandle) -> bool {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.try_find("search-everywhere").is_some()
    })
    .unwrap()
}

#[gpui_kit::test]
fn double_shift_opens_search_everywhere_all_tab_with_recent_files(cx: &mut TestAppContext) {
    let (handle, _view, base) = open_fresh_workspace(cx, "double-shift");
    let root = base.join("project");
    let alpha = root.join("alpha.txt");
    std::fs::write(&alpha, "alpha\n").unwrap();
    let project = cx.read(|cx| crate::workspace_runtime::active_project(cx).expect("工程"));
    let vfs = project.vfs().clone();
    let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
    cx.update_window(handle, |_, window, cx| {
        editor.update(cx, |session, cx| {
            session
                .open_file(&alpha, &vfs, window, cx)
                .expect("open alpha");
        });
    })
    .unwrap();
    cx.run_until_parked();

    double_tap_shift(cx, handle);
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("search-everywhere").is_some());
        assert!(window.try_find("search-everywhere-tab-all").is_some());
        let first = window.find(IndexPath::new(0).section(0));
        assert_eq!(
            first.label(),
            Some("alpha.txt"),
            "empty All tab shows recent files"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn keyboard_selection_and_enter_open_the_selected_recent_file(cx: &mut TestAppContext) {
    let (handle, _view, base) = open_fresh_workspace(cx, "search-enter");
    let root = base.join("project");
    let alpha = root.join("alpha.txt");
    let beta = root.join("beta.txt");
    std::fs::write(&alpha, "alpha\n").unwrap();
    std::fs::write(&beta, "beta\n").unwrap();
    let project = cx.read(|cx| crate::workspace_runtime::active_project(cx).expect("工程"));
    let vfs = project.vfs().clone();
    let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
    cx.update_window(handle, |_, window, cx| {
        editor.update(cx, |session, cx| {
            session
                .open_file(&alpha, &vfs, window, cx)
                .expect("open alpha");
            session
                .open_file(&beta, &vfs, window, cx)
                .expect("open beta");
        });
    })
    .unwrap();
    cx.run_until_parked();

    double_tap_shift(cx, handle);
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let first = window.find(IndexPath::new(0).section(0));
        assert_eq!(
            first.label(),
            Some("beta.txt"),
            "newest recent file is first"
        );
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "down");
    cx.run_until_parked();
    cx.simulate_keystrokes(handle, "enter");
    cx.run_until_parked();
    cx.read(|cx| {
        let session = editor.read(cx);
        let tab = session.active_tab().expect("active editor tab");
        assert_eq!(
            tab.path(),
            alpha.as_path(),
            "Down selects the next recent file and Enter opens it"
        );
    });
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn slow_shift_taps_or_an_intervening_key_do_not_open_search(cx: &mut TestAppContext) {
    let (handle, _view, base) = open_fresh_workspace(cx, "double-shift-timeout");
    tap_shift(cx, handle);
    cx.executor().advance_clock(Duration::from_millis(600));
    tap_shift(cx, handle);
    assert!(
        !search_visible(cx, handle),
        "taps slower than the double-shift interval stay inert"
    );

    let (handle, _view, base2) = open_fresh_workspace(cx, "double-shift-key");
    tap_shift(cx, handle);
    cx.simulate_keystrokes(handle, "a");
    tap_shift(cx, handle);
    assert!(
        !search_visible(cx, handle),
        "another key between Shift taps cancels the gesture"
    );
    std::fs::remove_dir_all(&base).ok();
    std::fs::remove_dir_all(&base2).ok();
}

fn shift_key(cx: &mut TestAppContext, handle: AnyWindowHandle, down: bool) {
    let keystroke = Keystroke {
        modifiers: if down {
            Modifiers::shift()
        } else {
            Modifiers::none()
        },
        key: "shift".into(),
        key_char: None,
    };
    cx.update_window(handle, |_, window, cx| {
        if down {
            window.dispatch_event(
                KeyDownEvent {
                    keystroke,
                    is_held: false,
                    prefer_character_input: false,
                }
                .to_platform_input(),
                cx,
            );
        } else {
            window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
        }
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn standalone_shift_key_events_also_open_search_everywhere(cx: &mut TestAppContext) {
    let (handle, _view, base) = open_fresh_workspace(cx, "shift-key-events");
    shift_key(cx, handle, true);
    shift_key(cx, handle, false);
    shift_key(cx, handle, true);
    shift_key(cx, handle, false);
    assert!(
        search_visible(cx, handle),
        "platforms that deliver Shift as key events must still trigger double Shift"
    );
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn ctrl_shift_a_opens_search_everywhere_on_the_actions_tab(cx: &mut TestAppContext) {
    let (handle, _view, base) = open_fresh_workspace(cx, "find-action-tab");
    cx.dispatch_action(handle, keyide_ui::api::actions::builtin::GotoAction);
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("search-everywhere").is_some());
        let first = window.find(IndexPath::new(0).section(0));
        assert_eq!(
            first.label(),
            Some("Python 控制台"),
            "Actions tab lists commands even with an empty query"
        );
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}
