use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::ui::SettingsView;

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_accessibility_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(size(px(width), px(height)), |window, cx| {
            let view = cx.new(|cx| SettingsView::new(window, cx));
            slot = Some(view.clone());
            Harness { view }
        })
        .into();
    let view = slot.expect("settings view");
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| view.select_page("accessibility", true, cx));
        window.render_frame(cx);
    })
    .unwrap();
    let controller = view.read_with(cx, |view, _| view.pages_controller());
    let pages_entity = {
        let controller = controller.borrow();
        let idea = controller
            .as_any()
            .downcast_ref::<IdeaSettingsPagesController>()
            .expect("IDEA 设置页控制器");
        idea.pages_entity()
    };
    (handle, view, pages_entity)
}

fn open_accessibility_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-accessibility-{}-{tag}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配");
    });
    cx.run_until_parked();
    add_accessibility_window(cx, width, height)
}

#[gpui_kit::test]
fn accessibility_page_controls_defaults_linkage_apply_persist_and_reset(cx: &mut TestAppContext) {
    // 高窗口让全部声音信号行可见并可点击（默认 884×692 的分组下方由滚动条滚动）。
    let (handle, view, pages_entity) = open_accessibility_window(cx, 1040., 1300., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-accessibility-page").is_some());
        for id in [
            "settings-accessibility-zoom-combo",
            "settings-accessibility-contrast-scrollbars",
            "settings-accessibility-color-blindness",
            "settings-accessibility-how-it-works",
            "settings-accessibility-support-screen-readers",
            "settings-accessibility-announce-notifications",
            "settings-accessibility-announce-mode-combo",
            "settings-accessibility-sound-events-group",
            "settings-accessibility-sound_breakpoint_hit",
            "settings-accessibility-sound_build_finished",
            "settings-accessibility-sound_test_results",
            "settings-accessibility-sound-status-bar-progress",
            "settings-accessibility-sound_code_highlighting-group",
            "settings-accessibility-sound_code_error_line",
            "settings-accessibility-sound_code_error_caret",
            "settings-accessibility-sound_code_warning_line",
            "settings-accessibility-sound_code_warning_caret",
            "settings-accessibility-sound_diff_view-group",
            "settings-accessibility-sound_diff_line_added",
            "settings-accessibility-sound_diff_line_removed",
            "settings-accessibility-sound_diff_line_changed",
            "settings-accessibility-sound_diff_conflict",
            "settings-accessibility-sound_editor_gutter-group",
            "settings-accessibility-sound_gutter_breakpoint_line",
            "settings-accessibility-sound_editor_code_folding-group",
            "settings-accessibility-sound_folding_line",
            "settings-accessibility-sound_folding_caret",
            "settings-accessibility-preview-sound_breakpoint_hit",
        ] {
            assert!(window.try_find(id).is_some(), "缺少可访问性页控件 {id}");
        }
        // 默认值对齐 IDEA：缩放 100%、对比度滚动条/色觉调整/屏幕阅读器关闭、播报默认开但禁用、
        // 公告模式 = 当前输出完成后、全部声音信号关闭。
        let snapshot = pages_entity.read_with(cx, |pages, _| {
            [
                "zoom",
                "contrast_scrollbars",
                "color_blindness",
                "support_screen_readers",
                "announce_notifications",
                "announce_mode",
                "sound_breakpoint_hit",
            ]
            .iter()
            .map(|key| format!("{key}={:?}", pages.form_field_value("accessibility", key)))
            .collect::<Vec<_>>()
        });
        assert!(
            pages_entity.read_with(cx, |pages, _| {
                pages.form_field_value("accessibility", "zoom").as_deref() == Some("100%")
                    && pages
                        .form_field_value("accessibility", "contrast_scrollbars")
                        .as_deref()
                        == Some("false")
                    && pages
                        .form_field_value("accessibility", "color_blindness")
                        .as_deref()
                        == Some("false")
                    && pages
                        .form_field_value("accessibility", "support_screen_readers")
                        .as_deref()
                        == Some("false")
                    && pages
                        .form_field_value("accessibility", "announce_notifications")
                        .as_deref()
                        == Some("true")
                    && pages
                        .form_field_value("accessibility", "announce_mode")
                        .as_deref()
                        == Some("AFTER_CURRENT_OUTPUT")
                    && pages
                        .form_field_value("accessibility", "sound_breakpoint_hit")
                        .as_deref()
                        == Some("false")
            }),
            "默认值快照: {snapshot:?}"
        );

        // 勾选支持屏幕阅读器后播报复选框与公告模式启用，可切换公告模式。
        window.click("settings-accessibility-support-screen-readers", cx);
        window.render_frame(cx);
        window.click("settings-accessibility-announce-notifications", cx);
        window.render_frame(cx);
        window.click("settings-accessibility-announce-notifications", cx);
        window.render_frame(cx);
        window.click("settings-accessibility-announce-mode-combo", cx);
        window.render_frame(cx);
        window.click(
            "settings-accessibility-announce-mode-interrupt-current-output",
            cx,
        );
        window.render_frame(cx);
        window.click("settings-accessibility-contrast-scrollbars", cx);
        window.render_frame(cx);
        window.click("settings-accessibility-color-blindness", cx);
        window.render_frame(cx);
        window.click("settings-accessibility-how-it-works", cx);
        window.render_frame(cx);
        assert!(
            window
                .find("settings-message")
                .label()
                .is_some_and(|text| text.contains("色盲友好")),
            "运作方式链接应给出真实说明"
        );

        // 缩放改 125% 出现重置链接，点击重置回 100%。
        window.click("settings-accessibility-zoom-combo", cx);
        window.render_frame(cx);
        window.click("settings-accessibility-zoom-125", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-accessibility-zoom-reset")
                .is_some()
        );
        window.click("settings-accessibility-zoom-reset", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-accessibility-zoom-reset")
                .is_none()
        );

        // 声音信号三态组：点组全选 3 项，再点一次全不选；单勾一项为部分选中。
        window.click("settings-accessibility-sound-events-group", cx);
        window.render_frame(cx);
        assert!(pages_entity.read_with(cx, |pages, _| {
            [
                "sound_breakpoint_hit",
                "sound_build_finished",
                "sound_test_results",
            ]
            .iter()
            .all(|key| pages.form_field_value("accessibility", key).as_deref() == Some("true"))
        }));
        window.click("settings-accessibility-sound-events-group", cx);
        window.render_frame(cx);
        window.click("settings-accessibility-sound_breakpoint_hit", cx);
        window.render_frame(cx);
        assert!(pages_entity.read_with(cx, |pages, _| {
            pages
                .form_field_value("accessibility", "sound_breakpoint_hit")
                .as_deref()
                == Some("true")
                && pages
                    .form_field_value("accessibility", "sound_build_finished")
                    .as_deref()
                    == Some("false")
                && pages
                    .form_field_value("accessibility", "sound_test_results")
                    .as_deref()
                    == Some("false")
        }));
        window.click("settings-accessibility-sound_code_highlighting-group", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .form_field_value("accessibility", "sound_code_error_line")
                .as_deref(),
            Some("true")
        );
        // 设为 125% 以便验证持久化。
        window.click("settings-accessibility-zoom-combo", cx);
        window.render_frame(cx);
        window.click("settings-accessibility-zoom-125", cx);
        window.render_frame(cx);
        // 预览按钮可点击（系统提示音；无外部依赖）。
        window.click("settings-accessibility-preview-sound_breakpoint_hit", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(
            !view
                .read(cx)
                .pages_controller()
                .borrow()
                .page_dirty("accessibility", cx)
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .form_field_value("accessibility", "zoom")
                .as_deref(),
            Some("125%")
        );
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.accessibility.zoom")
            .unwrap(),
        keyide_platform::serde_json::json!("125%")
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.accessibility.support_screen_readers")
            .unwrap(),
        keyide_platform::serde_json::json!(true)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.accessibility.announce_mode")
            .unwrap(),
        keyide_platform::serde_json::json!("INTERRUPT_CURRENT_OUTPUT")
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.accessibility.sound_breakpoint_hit")
            .unwrap(),
        keyide_platform::serde_json::json!(true)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.accessibility.sound_code_warning_caret")
            .unwrap(),
        keyide_platform::serde_json::json!(true)
    );

    // 放弃草稿恢复已保存值；重开窗口读回持久化值。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-accessibility-contrast-scrollbars", cx);
        window.render_frame(cx);
        assert!(
            view.read(cx)
                .pages_controller()
                .borrow()
                .page_dirty("accessibility", cx)
        );
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("accessibility", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(
            !view
                .read(cx)
                .pages_controller()
                .borrow()
                .page_dirty("accessibility", cx)
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .form_field_value("accessibility", "contrast_scrollbars")
                .as_deref(),
            Some("true")
        );
    });
    let (handle2, _view2, pages2) = add_accessibility_window(cx, 1040., 700.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages2
                .read(cx)
                .form_field_value("accessibility", "zoom")
                .as_deref(),
            Some("125%")
        );
        assert_eq!(
            pages2
                .read(cx)
                .form_field_value("accessibility", "sound_breakpoint_hit")
                .as_deref(),
            Some("true")
        );
    });
}

#[gpui_kit::test]
fn accessibility_page_uses_idea_bundle_keys_in_english(cx: &mut TestAppContext) {
    let (handle, _view, _pages) = open_accessibility_window(cx, 884., 692., "english");
    cx.update(|cx| {
        keyide_ui::api::host::host_application(cx)
            .expect("application")
            .i18n()
            .set_locale("en-US");
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-accessibility-color-blindness-comment")
                .is_some()
        );
        assert_eq!(
            keyide_ui::api::host::host_application(cx)
                .unwrap()
                .i18n()
                .text_or_key_in_bundle("messages.UIBundle", "color.blindness.checkbox.comment"),
            "Requires restart. For protanopia and deuteranopia."
        );
        assert!(
            window
                .try_find("settings-accessibility-support-screen-readers-comment")
                .is_some()
        );
        assert_eq!(
            keyide_ui::api::host::host_application(cx)
                .unwrap()
                .i18n()
                .text_or_key_in_bundle("messages.IdeBundle", "sound.signal.group.events"),
            "Events"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn accessibility_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/accessibility.png`（客户区 884×692）实测坐标。
    let (handle, _view, _pages) = open_accessibility_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-accessibility-page")
            .expect("可访问性页")
            .bounds();
        let rel = |id: &'static str| {
            let b = window
                .try_find(id)
                .unwrap_or_else(|| panic!("缺少 {id}"))
                .bounds();
            (
                f32::from(b.origin.x - page.origin.x),
                f32::from(b.origin.y - page.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        };
        // 页面原点 (272,84)，参考绝对坐标减去原点得到页内坐标。
        assert_eq!(f32::from(page.size.width), 582.0);
        assert_eq!(
            rel("settings-accessibility-zoom-combo"),
            (67., 30., 86., 28.)
        );
        assert_eq!(
            rel("settings-accessibility-contrast-scrollbars"),
            (24., 70., 16., 16.)
        );
        assert_eq!(
            rel("settings-accessibility-color-blindness"),
            (24., 99., 16., 16.)
        );
        assert_eq!(
            rel("settings-accessibility-support-screen-readers"),
            (24., 200., 16., 16.)
        );
        assert_eq!(
            rel("settings-accessibility-announce-notifications"),
            (48., 252., 16., 16.)
        );
        assert_eq!(
            rel("settings-accessibility-announce-mode-combo"),
            (205., 281., 230., 28.)
        );
        assert_eq!(
            rel("settings-accessibility-sound-events-group"),
            (24., 370., 16., 16.)
        );
        assert_eq!(
            rel("settings-accessibility-sound_breakpoint_hit"),
            (48., 399., 16., 16.)
        );
        assert_eq!(
            rel("settings-accessibility-preview-sound_breakpoint_hit"),
            (258., 399., 16., 16.)
        );
        assert_eq!(
            rel("settings-accessibility-sound-status-bar-progress"),
            (24., 494., 16., 16.)
        );
        assert_eq!(
            rel("settings-accessibility-sound_code_highlighting-group"),
            (24., 531., 16., 16.)
        );
    })
    .unwrap();
}
