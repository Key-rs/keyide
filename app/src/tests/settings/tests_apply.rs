//! 设置表单与 Esc 测试（P7.1/P7.2）：保存并 reload runtime、校验切页与错误标记、Esc 行为。

use super::fixture_pages::{
    GENERIC_PAGE, SCHEMA_PAGE, SchemaSettingsPlugin, VendorFixturePlugin, pages_host,
};
use super::*;
use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Focusable as _, TestAppContext, Window};
use std::path::PathBuf;

fn temp_base(tag: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("keyide-settings-{}-{tag}", std::process::id()));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).expect("建工程目录");
    (root, config)
}

fn set_input(window: &mut Window, cx: &mut gpui_kit::App, input: &Entity<InputState>, text: &str) {
    input.update(cx, |input, cx| input.set_value(text, window, cx));
}

fn generic_input(view: &SettingsView, key: &str, cx: &gpui_kit::App) -> Entity<InputState> {
    pages_host(view)
        .read(cx)
        .generic_pages()
        .input_for(GENERIC_PAGE, key)
        .expect("fixture input")
}

fn input_text(input: &Entity<InputState>, cx: &gpui_kit::App) -> String {
    input.read(cx).value().to_string()
}

#[gpui_kit::test]
fn settings_validation_switches_to_the_failing_page_and_keeps_the_window_open(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("invalid");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&VendorFixturePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "look-feel");
        let input = generic_input(view.read(cx), "limit", cx);
        set_input(window, cx, &input, "99");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), GENERIC_PAGE);
        assert!(window.try_find("settings-root").is_some());
        assert_eq!(view.read(cx).error_page(), Some(GENERIC_PAGE));
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("1–32"),
            "校验错误应显示范围提示: {message}"
        );
        assert_eq!(
            window
                .find("settings-modified-vendor.fixture.settings")
                .label(),
            Some("错误"),
            "校验失败页在树中显示错误标记"
        );
        assert_eq!(input_text(&input, cx), "99");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
#[gpui_kit::test]
fn settings_window_consumes_external_change_events_for_clean_drafts(cx: &mut TestAppContext) {
    use keyide_platform::serde_json::json;
    use keyide_platform::settings::SettingScope;

    let (root, config) = temp_base("external-change");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&VendorFixturePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.select_page(GENERIC_PAGE, true, cx));
        window.render_frame(cx);
        let input = generic_input(view.read(cx), "label", cx);
        assert_eq!(input_text(&input, cx), "local");
    });
    project
        .settings_service()
        .set_raw(
            "idea.settings.vendor.fixture.settings.label",
            SettingScope::Application,
            json!("remote"),
        )
        .expect("外部写入");

    cx.update(|window, cx| {
        window.render_frame(cx);
        let input = generic_input(view.read(cx), "label", cx);
        assert_eq!(input_text(&input, cx), "remote");
        assert!(!view.read(cx).is_dirty(cx));
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
#[gpui_kit::test]
fn configurable_validation_blocks_settings_apply(cx: &mut TestAppContext) {
    use keyide_platform::settings::SettingScope;

    let (root, config) = temp_base("configurable-validate");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&SchemaSettingsPlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.select_page(SCHEMA_PAGE, true, cx));
        window.render_frame(cx);
        let limit = view
            .read(cx)
            .schema_form_input(SCHEMA_PAGE, "limit")
            .expect("整数输入");
        set_input(window, cx, &limit, "99");
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx), "单独修改整数也应启用应用");
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).error_page(), Some(SCHEMA_PAGE));
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(message.contains("1–32"), "{message}");
        assert_eq!(input_text(&limit, cx), "99", "校验失败保留草稿");

        window.click("settings-schema-vendor.fixture.schema-enabled", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).error_page(), Some(SCHEMA_PAGE));
        assert_eq!(
            window
                .find("settings-schema-vendor.fixture.schema-enabled")
                .label(),
            Some("已勾选"),
            "校验失败保留其他字段的草稿"
        );
        let settings = view.read(cx).project().expect("工程").settings_service();
        for key in [
            "vendor.fixture.schema.limit",
            "vendor.fixture.schema.enabled",
        ] {
            assert_eq!(
                settings
                    .get_raw_in(key, SettingScope::Application)
                    .expect("读取应用层"),
                None,
                "校验失败不得写入 {key}"
            );
        }
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_escape_clears_search_then_closes_window(cx: &mut TestAppContext) {
    let (root, config) = temp_base("escape");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        let focus = view.read(cx).search_input().read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    });
    cx.simulate_input("终端");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).search_input().read(cx).value().as_ref(),
            "终端"
        );
        assert_eq!(window.find("settings-title").label(), Some("终端"));
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).search_input().read(cx).value().as_ref(), "");
        assert!(
            window.try_find("settings-root").is_some(),
            "第一次 Esc 仅清搜索，不关闭窗口"
        );
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.windows().is_empty(), "搜索为空时 Esc 关闭设置窗口");
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
#[gpui_kit::test]
fn plugin_configurable_schema_fields_edit_apply_and_reset(cx: &mut TestAppContext) {
    use keyide_platform::settings::SettingScope;
    use serde_json::Value;

    let (root, config) = temp_base("plugin-schema");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&SchemaSettingsPlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let application = cx.update(|cx| {
        keyide_ui::api::host::current_application(cx)
            .expect("应用")
            .clone()
    });
    let project = cx.update(|cx| {
        crate::workspace_runtime::active_project(cx)
            .expect("工程")
            .clone()
    });

    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let path = tree::path_ids(view.tree(), SCHEMA_PAGE).expect("插件设置页应进入分类树");
            assert_eq!(path, ["group.appearance", SCHEMA_PAGE]);
            view.select_page("group.appearance", true, cx);
        });
        window.render_frame(cx);
        window.click("settings-link-vendor.fixture.schema", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), SCHEMA_PAGE);
        assert!(
            window
                .try_find("settings-schema-form-vendor.fixture.schema")
                .is_some()
        );
        let enabled = "settings-schema-vendor.fixture.schema-enabled";
        let mode = "settings-schema-vendor.fixture.schema-mode";
        let limit = view
            .read(cx)
            .schema_form_input(SCHEMA_PAGE, "limit")
            .expect("整数输入");
        assert_eq!(window.find(enabled).label(), Some("未勾选"));
        assert_eq!(window.find(mode).label(), Some("fast"));
        assert_eq!(input_text(&limit, cx), "5");
        assert!(!view.read(cx).is_dirty(cx));

        window.click(enabled, cx);
        window.click(mode, cx);
        set_input(window, cx, &limit, "12");
        window.render_frame(cx);
        assert_eq!(window.find(enabled).label(), Some("已勾选"));
        assert_eq!(window.find(mode).label(), Some("safe"));
        assert!(
            window
                .try_find("settings-modified-vendor.fixture.schema")
                .is_some(),
            "未保存的插件字段应在分类树显示修改标记"
        );

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
        assert!(!view.read(cx).is_dirty(cx));
        assert!(
            window
                .try_find("settings-modified-vendor.fixture.schema")
                .is_none()
        );

        // Reset 丢弃草稿、恢复已保存的值，不是清空已保存的应用层设置。
        window.click(enabled, cx);
        window.click(mode, cx);
        set_input(window, cx, &limit, "20");
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));
        window.click("settings-schema-reset-vendor.fixture.schema", cx);
        window.render_frame(cx);
        assert!(!view.read(cx).is_dirty(cx));
        assert_eq!(window.find(enabled).label(), Some("已勾选"));
        assert_eq!(window.find(mode).label(), Some("safe"));
        assert_eq!(input_text(&limit, cx), "12");
        assert_eq!(
            application
                .settings_service()
                .get_raw("vendor.fixture.schema.limit")
                .expect("读取已保存的整数"),
            Value::from(12)
        );

        set_input(window, cx, &limit, "6");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert!(!view.read(cx).is_dirty(cx));
    });
    for (key, expected) in [
        ("vendor.fixture.schema.enabled", Value::Bool(true)),
        ("vendor.fixture.schema.mode", Value::from("safe")),
        ("vendor.fixture.schema.limit", Value::from(6)),
    ] {
        assert_eq!(
            application
                .settings_service()
                .get_raw(key)
                .expect("读取应用层"),
            expected
        );
    }
    assert_eq!(
        project
            .settings_service()
            .get_raw_in("vendor.fixture.schema.enabled", SettingScope::Application)
            .expect("工程服务读应用层"),
        Some(Value::Bool(true))
    );
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn unsaved_changes_prompt_before_switching_pages_and_restore_drafts_on_discard(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("leave-confirm");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&SchemaSettingsPlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page(SCHEMA_PAGE, true, cx));
        window.render_frame(cx);
        let input = view
            .read(cx)
            .schema_form_input(SCHEMA_PAGE, "limit")
            .expect("整数输入");
        let original = input_text(&input, cx);
        set_input(window, cx, &input, "12");
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        // 点击分类树里的“通知”→ 进入确认态而不直接切页。
        window.click("settings-page-notifications", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), SCHEMA_PAGE);
        assert_eq!(view.read(cx).pending_switch_target(), Some("notifications"));
        assert!(window.try_find("settings-leave-confirm").is_some());
        assert!(
            window
                .find("settings-leave-message")
                .label()
                .is_some_and(|text| text.contains("通知")),
            "确认框说明目标页与放弃后果"
        );
        assert!(window.find("settings-leave-discard").label() == Some("放弃更改"));
        assert!(window.find("settings-leave-cancel").label() == Some("取消"));

        // 取消：留在当前页、草稿保留。
        window.click("settings-leave-cancel", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-leave-confirm").is_none());
        assert_eq!(view.read(cx).pending_switch_target(), None);
        assert_eq!(view.read(cx).selected_page(), SCHEMA_PAGE);
        assert!(view.read(cx).is_dirty(cx));

        // 再次切页并放弃：切到通知页，插件草稿恢复为原值。
        window.click("settings-page-notifications", cx);
        window.render_frame(cx);
        window.click("settings-leave-discard", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("通知"));
        assert!(window.try_find("settings-leave-confirm").is_none());
        assert!(!view.read(cx).is_dirty(cx));
        view.update(cx, |view, cx| view.select_page(SCHEMA_PAGE, true, cx));
        window.render_frame(cx);
        let input = view
            .read(cx)
            .schema_form_input(SCHEMA_PAGE, "limit")
            .expect("整数输入");
        assert_eq!(input_text(&input, cx), original, "放弃更改后草稿恢复原值");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
#[gpui_kit::test]
fn settings_controls_keep_dark_and_light_theme_tokens_consistent(cx: &mut TestAppContext) {
    let (root, config) = temp_base("theme-tokens");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&VendorFixturePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| view.select_page(GENERIC_PAGE, true, cx));
        let input = generic_input(view.read(cx), "limit", cx);
        set_input(window, cx, &input, "99");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-modified-vendor.fixture.settings")
                .label(),
            Some("错误"),
            "暗色主题校验失败页显示错误标记"
        );
    });

    cx.update(|_, cx| {
        crate::theme::activate_theme("IDEA Islands Light", cx).expect("切换亮色主题");
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-root").is_some());
        assert_eq!(
            window
                .find("settings-modified-vendor.fixture.settings")
                .label(),
            Some("错误"),
            "亮色主题校验失败页显示错误标记"
        );
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("1–32"),
            "亮色主题错误提示应保留: {message}"
        );
        let light = crate::theme::settings(cx);
        assert_ne!(light.error, light.text, "亮色错误色区别于正文色");
        assert_ne!(light.sidebar_bg, light.text, "亮色设置背景区别于正文色");
    });
    cx.update(|_, cx| {
        crate::theme::activate_theme("IDEA Islands Dark", cx).expect("切回暗色主题");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
