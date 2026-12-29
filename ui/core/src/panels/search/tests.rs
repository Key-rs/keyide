use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::component::Root;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, IntoElement, Render, TestAppContext, Window,
    div, px, size,
};

use keyide_platform::application::Application;

use crate::editor::session::EditorSession;
use crate::runtime::window_services::WindowService;

use super::SearchController;

struct Temp(PathBuf);

impl Temp {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "keyide-search-panel-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Host;

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn setup(
    cx: &mut TestAppContext,
    tag: &str,
) -> (
    Temp,
    PathBuf,
    Application,
    keyide_platform::Project,
    Entity<SearchController>,
    AnyWindowHandle,
) {
    let temp = Temp::new(tag);
    let root = temp.0.join("project");
    std::fs::create_dir_all(root.join("target")).unwrap();
    std::fs::write(root.join(".analysisignore"), "target/\n").unwrap();
    let application = Application::new(temp.0.join("data"));
    let project = application.open_folder(&root).unwrap();
    let session = cx.update(|cx| {
        gpui_kit::init(cx);
        cx.new(|cx| EditorSession::new_with_project(&project, cx))
    });
    let window: AnyWindowHandle = cx
        .open_window(size(px(800.), px(600.)), |window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        })
        .into();
    let controller = cx.update(|cx| cx.new(|cx| SearchController::new(session, cx)));
    controller.update(cx, |controller, cx| {
        controller.open_project(Some(root.clone()), &project, cx);
    });
    (temp, root, application, project, controller, window)
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

#[gpui_kit::test]
fn controller_searches_dirty_and_closed_files_then_replaces_and_undoes(cx: &mut TestAppContext) {
    let (_temp, root, _application, project, controller, window) = setup(cx, "replace");
    let closed = root.join("closed.txt");
    let open = root.join("open.txt");
    let ignored = root.join("target/ignored.txt");
    write(&closed, "old-a old-b\n");
    write(&open, "old\n");
    write(&ignored, "old\n");
    let documents = project.documents();
    let handle = documents.open(&open).unwrap();
    documents.set_text(&open, "old-open\n").unwrap();

    cx.update_window(window, |_, window, cx| {
        controller.update(cx, |controller, cx| {
            controller.open_with_query(true, Some("old"), window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    let view = cx.update(|cx| controller.read(cx).view());
    assert!(!view.busy, "background search must finish");
    let results = view.results.expect("search results");
    assert_eq!(results.match_count, 3);
    assert_eq!(results.files.len(), 2);
    assert!(!results.files.iter().any(|file| file.path == ignored));

    cx.update_window(window, |_, window, cx| {
        controller.update(cx, |controller, cx| {
            controller.set_replacement("new", window, cx);
        });
    })
    .unwrap();
    cx.update(|cx| controller.update(cx, |controller, cx| controller.request_replace(cx)));
    assert!(cx.update(|cx| controller.read(cx).view().confirming));
    cx.update(|cx| controller.update(cx, |controller, cx| controller.confirm_replace(cx)));
    cx.run_until_parked();

    assert_eq!(std::fs::read_to_string(&closed).unwrap(), "new-a new-b\n");
    assert_eq!(handle.borrow().text(), "new-open\n");
    assert!(handle.borrow().is_dirty());
    assert_eq!(std::fs::read_to_string(&ignored).unwrap(), "old\n");
    let view = cx.update(|cx| controller.read(cx).view());
    assert!(view.error.is_none(), "{:?}", view.error);
    assert!(view.can_undo);
    assert!(
        view.notice
            .as_deref()
            .is_some_and(|notice| notice.contains("3 处"))
    );

    cx.update(|cx| controller.update(cx, |controller, cx| controller.undo_last_change(cx)));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&closed).unwrap(), "old-a old-b\n");
    assert_eq!(handle.borrow().text(), "old-open\n");
}

#[gpui_kit::test]
fn external_change_after_search_rejects_whole_replace_without_partial_updates(
    cx: &mut TestAppContext,
) {
    let (_temp, root, _application, project, controller, window) = setup(cx, "conflict");
    let first = root.join("first.txt");
    let second = root.join("second.txt");
    write(&first, "old");
    write(&second, "old");
    let documents = project.documents();
    let first_handle = documents.open(&first).unwrap();
    documents.set_text(&first, "old plus draft").unwrap();

    cx.update_window(window, |_, window, cx| {
        controller.update(cx, |controller, cx| {
            controller.open_with_query(true, Some("old"), window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        cx.update(|cx| controller.read(cx).view().results.unwrap().match_count),
        2
    );
    cx.update_window(window, |_, window, cx| {
        controller.update(cx, |controller, cx| {
            controller.set_replacement("new", window, cx);
        });
    })
    .unwrap();
    // Change a closed target after the search snapshot, before confirming replacement.
    write(&second, "changed outside");
    cx.update(|cx| controller.update(cx, |controller, cx| controller.request_replace(cx)));
    cx.update(|cx| controller.update(cx, |controller, cx| controller.confirm_replace(cx)));
    cx.run_until_parked();

    let view = cx.update(|cx| controller.read(cx).view());
    assert!(
        view.error
            .as_deref()
            .is_some_and(|error| error.contains("替换失败")),
        "{:?}",
        view.error
    );
    assert_eq!(first_handle.borrow().text(), "old plus draft");
    assert_eq!(std::fs::read_to_string(&second).unwrap(), "changed outside");
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "old");
}

#[gpui_kit::test]
fn clearing_query_cancels_results_and_truncated_results_cannot_confirm_replace(
    cx: &mut TestAppContext,
) {
    let (_temp, root, _application, _project, controller, window) = setup(cx, "edge");
    let file = root.join("many.txt");
    write(&file, &format!("{}\n", "needle ".repeat(2_100)));
    cx.update_window(window, |_, window, cx| {
        controller.update(cx, |controller, cx| {
            controller.open_with_query(true, Some("needle"), window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    let view = cx.update(|cx| controller.read(cx).view());
    let results = view.results.expect("truncated results still render");
    assert!(results.truncated);
    assert_eq!(results.match_count, 2_000);
    cx.update(|cx| controller.update(cx, |controller, cx| controller.request_replace(cx)));
    let view = cx.update(|cx| controller.read(cx).view());
    assert!(!view.confirming);
    assert!(
        view.error
            .as_deref()
            .is_some_and(|error| error.contains("结果过多"))
    );

    cx.update_window(window, |_, window, cx| {
        controller.update(cx, |controller, cx| {
            controller.set_query("", window, cx);
        });
    })
    .unwrap();
    let view = cx.update(|cx| controller.read(cx).view());
    assert!(view.results.is_none());
    assert!(!view.busy);
    assert_eq!(
        std::fs::read_to_string(&file)
            .unwrap()
            .matches("needle")
            .count(),
        2_100
    );
}
