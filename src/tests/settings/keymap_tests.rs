use super::*;
use gpui_kit::AppContext as _;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, Context, Entity, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_ui::actions::keymap::shortcut_text_in;

struct Harness {
    view: Entity<SettingsView>,
}

fn idea_pages(
    view: &SettingsView,
    _cx: &gpui_kit::App,
) -> Entity<keyide_product_idea::settings_pages::IdeaSettingsPages> {
    let controller = view.pages_controller();
    let controller = controller.borrow();
    controller
        .as_any()
        .downcast_ref::<keyide_product_idea::settings_pages::IdeaSettingsPagesController>()
        .expect("IDEA settings pages controller")
        .pages_entity()
        .clone()
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

#[gpui_kit::test]
fn keymap_page_edits_persists_rebinds_and_resolves_conflicts(cx: &mut TestAppContext) {
    let base = std::env::temp_dir().join(format!("keyide-settings-keymap-{}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1040.), px(700.)), |window, cx| {
            let view = cx.new(|cx| SettingsView::new(window, cx));
            slot = Some(view.clone());
            Harness { view }
        })
        .into();
    let view = slot.expect("settings view");
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| {
            let pages = idea_pages(view, cx);
            pages.update(cx, |pages, _| {
                pages.set_keymap_selected(Some("ShowSettings".to_string()));
            });
            view.select_page("keymap", true, cx);
        });
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-page").is_some());
        assert!(
            window
                .try_find("settings-keymap-action-ShowSettings")
                .is_some()
        );
        window.click("settings-keymap-add", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-confirm").is_some());
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        let pages = idea_pages(view.read(cx), cx);
        let input = pages.read(cx).keymap_input();
        input.update(cx, |input, cx| {
            input.set_value("Shift+Alt+K", window, cx);
        });
        pages.update(cx, |pages, cx| pages.submit_keymap_shortcut(cx));
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-error").is_none());
    })
    .unwrap();

    let application = cx.update(|cx| keyide_ui::host::host_application(cx).expect("内核").clone());
    assert_eq!(
        application
            .keymap()
            .binding_for("ShowSettings")
            .unwrap()
            .keystrokes,
        "alt-shift-k"
    );
    let saved = keyide_ui::settings::schema::load_keymap_settings(&application).unwrap();
    assert_eq!(
        saved.overrides.get("ShowSettings"),
        Some(&Some("alt-shift-k".to_string()))
    );
    cx.read(|cx| {
        assert_eq!(
            shortcut_text_in(cx, "ShowSettings"),
            Some("Alt+Shift+K".into())
        );
    });

    // 给 SaveAll 改绑到同一键：冲突面板出现且此时尚未落盘；点“移除冲突快捷键”后
    // SaveAll 占用新键、ShowSettings 被解绑，写入用户覆盖。
    cx.update_window(handle, |_, window, cx| {
        let pages = idea_pages(view.read(cx), cx);
        pages.update(cx, |pages, cx| {
            pages.select_keymap_action("SaveAll".to_string(), cx);
        });
        window.render_frame(cx);
        window.click("settings-keymap-add", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        let pages = idea_pages(view.read(cx), cx);
        let input = pages.read(cx).keymap_input();
        input.update(cx, |input, cx| {
            input.set_value("alt-shift-k", window, cx);
        });
        pages.update(cx, |pages, cx| pages.submit_keymap_shortcut(cx));
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-conflict").is_some());
    })
    .unwrap();
    let before_resolution =
        keyide_ui::settings::schema::load_keymap_settings(&application).unwrap();
    assert_eq!(
        before_resolution.overrides.get("SaveAll"),
        None,
        "冲突未解决前不得把 SaveAll 覆盖落盘"
    );
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-keymap-conflict-remove", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert!(application.keymap().binding_for("ShowSettings").is_none());
    assert_eq!(
        application
            .keymap()
            .binding_for("SaveAll")
            .unwrap()
            .keystrokes,
        "alt-shift-k"
    );
    let resolved = keyide_ui::settings::schema::load_keymap_settings(&application).unwrap();
    assert_eq!(
        resolved.overrides.get("SaveAll"),
        Some(&Some("alt-shift-k".into()))
    );
    assert_eq!(resolved.overrides.get("ShowSettings"), Some(&None));

    // 重置 SaveAll：清掉用户覆盖，恢复默认 Ctrl+S。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-keymap-reset", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        application
            .keymap()
            .binding_for("SaveAll")
            .unwrap()
            .keystrokes,
        "ctrl-s"
    );
    let reset = keyide_ui::settings::schema::load_keymap_settings(&application).unwrap();
    assert!(!reset.overrides.contains_key("SaveAll"));

    // 取消冲突分支：OpenFile 改绑到已占用键后点取消，必须恢复原状态（无绑定、无落盘）。
    cx.update_window(handle, |_, window, cx| {
        let pages = idea_pages(view.read(cx), cx);
        pages.update(cx, |pages, cx| {
            pages.select_keymap_action("OpenFile".to_string(), cx);
        });
        window.render_frame(cx);
        window.click("settings-keymap-add", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        let pages = idea_pages(view.read(cx), cx);
        let input = pages.read(cx).keymap_input();
        input.update(cx, |input, cx| {
            input.set_value("ctrl-s", window, cx);
        });
        pages.update(cx, |pages, cx| pages.submit_keymap_shortcut(cx));
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-conflict").is_some());
        window.click("settings-keymap-conflict-cancel", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert!(application.keymap().binding_for("OpenFile").is_none());
    let cancelled = keyide_ui::settings::schema::load_keymap_settings(&application).unwrap();
    assert!(!cancelled.overrides.contains_key("OpenFile"));
    let _ = base;
}
