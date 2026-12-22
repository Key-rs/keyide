//! 新设置页公共框架集成测试：
//! - `SettingsPageModule` 注册表分发（inputs/is_dirty/page_dirty/validate/apply/discard/render）
//!   与旧页兼容（旧页仍走原分支并正常工作）；
//! - `SettingsHarness` 公共底座自身可用性；
//! - 页面内容通过统一 widgets/表单引擎渲染（几何由 `reader_mode_tests` 详细覆盖）。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_ui::api::settings::ui::SettingsPagesController as _;

#[gpui_kit::test]
fn settings_framework_registry_dispatches_new_page_and_keeps_old_page(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, "editor.reader-mode", 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-editor-reader-mode-page")
                .is_some()
        );
        let controller = h.view.read(cx).pages_controller();
        assert!(
            controller.borrow().validate(cx).is_ok(),
            "注册页 validate 应分发到表单模块并通过"
        );
        assert!(!controller.borrow().page_dirty("editor.reader-mode", cx));
        assert!(!controller.borrow().is_dirty(cx));

        // 注册表接线：草稿变更 -> page_dirty/is_dirty；Apply -> 模块 build_updates/mark_saved。
        window.click("settings-editor-reader-mode-show_warnings", cx);
        window.render_frame(cx);
        assert!(controller.borrow().page_dirty("editor.reader-mode", cx));
        assert!(controller.borrow().is_dirty(cx));
        assert_eq!(
            h.pages
                .read(cx)
                .form_field_value("editor.reader-mode", "show_warnings")
                .as_deref(),
            Some("true")
        );
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert!(!controller.borrow().page_dirty("editor.reader-mode", cx));
        assert!(!controller.borrow().is_dirty(cx));

        // 再修改后走 registry 的 discard_page 分发恢复持久值。
        window.click("settings-editor-reader-mode-show_warnings", cx);
        window.render_frame(cx);
        assert!(controller.borrow().page_dirty("editor.reader-mode", cx));
        h.view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.reader-mode", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert!(!controller.borrow().page_dirty("editor.reader-mode", cx));
        assert_eq!(
            h.pages
                .read(cx)
                .form_field_value("editor.reader-mode", "show_warnings")
                .as_deref(),
            Some("true")
        );
    });
    assert_eq!(
        harness.raw_project(cx, "idea.settings.reader-mode.show_warnings"),
        Some(keyide_platform::serde_json::json!(true))
    );
    harness.cleanup();

    // 旧页面不经过新注册表仍保留原分支：path-variables 正常渲染、校验通过、初始不脏。
    let old = SettingsHarness::open(cx, "path-variables", 884., 692.);
    old.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert!(window.try_find("settings-path-variables-page").is_some());
        let controller = h.view.read(cx).pages_controller();
        assert!(controller.borrow().validate(cx).is_ok());
        assert!(!controller.borrow().page_dirty("path-variables", cx));
        assert!(!controller.borrow().is_dirty(cx));
    });
    old.cleanup();
}
