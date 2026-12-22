//! `editor.code.completion.inline` 无状态信息页：图标/说明/插件链接、无伪持久化，点击导航插件页。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_ui::api::settings::ui::SettingsPagesController as _;

#[gpui_kit::test]
fn editor_code_completion_inline_page_renders_info_and_navigates_to_plugins(
    cx: &mut TestAppContext,
) {
    let harness = SettingsHarness::open(cx, "editor.code.completion.inline", 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-editor-code-completion-inline-page")
                .is_some(),
            "应渲染专用信息页"
        );
        assert!(
            window
                .try_find("settings-generic-page-editor.code.completion.inline")
                .is_none(),
            "不得再落入 generic.page 假兜底"
        );
        assert!(
            window
                .try_find("settings-generic-reset-editor.code.completion.inline")
                .is_none(),
            "无状态信息页不应有恢复默认按钮"
        );
        assert_eq!(
            window
                .find("settings-code-completion-inline-description")
                .label(),
            Some("您没有启用任何 JetBrains 内联代码补全插件:")
        );
        assert_eq!(
            window
                .find("settings-code-completion-inline-link-aia")
                .label(),
            Some("JetBrains AI Assistant")
        );
        let controller = h.view.read(cx).pages_controller();
        assert!(
            !controller
                .borrow()
                .page_dirty("editor.code.completion.inline", cx)
        );
        assert!(!controller.borrow().is_dirty(cx));
        assert!(controller.borrow().validate(cx).is_ok());

        window.click("settings-code-completion-inline-link-aia", cx);
        window.render_frame(cx);
        assert_eq!(h.view.read(cx).selected_page(), "plugins");
        assert!(!controller.borrow().is_dirty(cx));
    });
    harness.cleanup();
}
