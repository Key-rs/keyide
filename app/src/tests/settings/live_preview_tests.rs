use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::TestAppContext;
use keyide_platform::preview::{self, PreviewSurface, ReloadMode};
use keyide_platform::serde_json::json;

use super::support::SettingsHarness;

#[gpui_kit::test]
fn live_preview_reload_modes_apply_to_independent_document_subscribers(cx: &mut TestAppContext) {
    const PAGE: &str = "tools.web-browsers.live-preview";
    const ID: &str = "settings-tools-web-browsers-live-preview";
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    let project = cx.read(|cx| crate::workspace_runtime::active_project(cx).unwrap());
    let root = project.root().unwrap();
    let html = root.join("index.html");
    let other = root.join("other.html");
    for path in [&html, &other] {
        project.vfs().create_file(path, "<h1>First</h1>").unwrap();
        project.documents().open(path).unwrap();
    }
    let browser = Rc::new(Cell::new(0));
    let embedded = Rc::new(Cell::new(0));
    let counts = || (browser.get(), embedded.get());
    let observe = |surface, count: &Rc<Cell<i32>>| {
        let count = Rc::clone(count);
        preview::subscribe_reload(&project, html.clone(), surface, move |_| {
            count.set(count.get() + 1)
        })
        .unwrap()
    };
    let browser_subscription = observe(PreviewSurface::Browser, &browser);
    let _embedded_subscription = observe(PreviewSurface::Embedded, &embedded);
    let edit =
        |path: &std::path::Path, content| project.documents().set_text(path, content).unwrap();
    let save = |path: &std::path::Path| project.documents().save(path).unwrap();
    edit(&html, "<h1>Second</h1>");
    assert_eq!(counts(), (0, 0));
    save(&html);
    assert_eq!(counts(), (1, 1));

    h.click(cx, &format!("{ID}-browser_reload"));
    h.click(cx, &format!("{ID}-browser_reload-option-on_change"));
    h.click(cx, &format!("{ID}-preview_reload"));
    h.click(cx, &format!("{ID}-preview_reload-option-disabled"));
    let settings = project.application().settings_service();
    assert_eq!(
        PreviewSurface::Browser.reload_mode(settings),
        ReloadMode::OnSave
    );
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        PreviewSurface::Browser.reload_mode(settings),
        ReloadMode::OnChange
    );
    assert_eq!(
        PreviewSurface::Embedded.reload_mode(settings),
        ReloadMode::Disabled
    );
    edit(&other, "<h1>Other page</h1>");
    save(&other);
    assert_eq!(counts(), (1, 1));
    edit(&html, "<h1>Changed without saving</h1>");
    assert_eq!(counts(), (2, 1));
    save(&html);
    assert_eq!(counts(), (2, 1), "change mode should not reload twice");
    drop(browser_subscription);
    edit(&html, "<h1>Preview closed</h1>");
    assert_eq!(counts(), (2, 1));
    let key = format!("{}.browser_reload", preview::PREFIX);
    assert_eq!(h.raw_application(cx, &key), Some(json!("on_change")));
    assert_eq!(h.raw_project(cx, &key), None);
    h.cleanup();
}
