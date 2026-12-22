//! 设置表单与 Esc 测试（P7.1/P7.2）：保存并 reload runtime、校验切页与错误标记、Esc 行为。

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

type IdeaSettingsPages = keyide_ui::api::settings::pages::SettingsPagesHost;
type IdeaSettingsPagesController = keyide_ui::api::settings::pages::SettingsPagesHostController;

fn idea_pages(view: &SettingsView, _cx: &gpui_kit::App) -> Entity<IdeaSettingsPages> {
    let controller = view.pages_controller();
    let controller = controller.borrow();
    controller
        .as_any()
        .downcast_ref::<IdeaSettingsPagesController>()
        .expect("IDEA settings pages controller")
        .pages_entity()
        .clone()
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
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&GenericPageFixturePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            view.select_page("language.mermaid", true, cx)
        });
        let pages = idea_pages(view.read(cx), cx);
        let input = pages
            .read(cx)
            .generic_pages()
            .input_for("language.mermaid", "max_width")
            .expect("最大宽度输入框");
        set_input(window, cx, &input, "9999");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("Mermaid"));
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("2000") || message.contains("200–2000"),
            "校验错误应显示范围提示: {message}"
        );
        assert_eq!(
            window.find("settings-modified-language.mermaid").label(),
            Some("错误"),
            "校验失败页在树中显示错误标记"
        );
        view.update(cx, |view, cx| {
            assert_eq!(view.error_page(), Some("language.mermaid"));
            let error = view.apply_all(cx).expect_err("越界值应校验失败");
            assert_eq!(error.0, "language.mermaid");
            assert!(
                error.1.contains("2000") || error.1.contains("200–2000"),
                "{}",
                error.1
            );
        });
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
#[gpui_kit::test]
fn settings_window_consumes_external_change_events_for_clean_drafts(cx: &mut TestAppContext) {
    use keyide_platform::serde_json::json;
    use keyide_platform::settings::SettingScope;

    let (root, config) = temp_base("external-change");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&GenericPageFixturePlugin])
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
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            view.select_page("language.mermaid", true, cx)
        });
        window.render_frame(cx);
    });
    let original = cx.update(|_, cx| {
        let pages = idea_pages(view.read(cx), cx);
        let input = pages
            .read(cx)
            .generic_pages()
            .input_for("language.mermaid", "max_width")
            .expect("最大宽度输入框");
        input.read(cx).value().to_string()
    });
    let external = if original == "1234" { 1500 } else { 1234 };
    project
        .settings_service()
        .set_raw(
            "idea.settings.language.mermaid.max_width",
            SettingScope::Application,
            json!(external),
        )
        .expect("外部写入");

    cx.update(|window, cx| {
        window.render_frame(cx);
        let pages = idea_pages(view.read(cx), cx);
        let input = pages
            .read(cx)
            .generic_pages()
            .input_for("language.mermaid", "max_width")
            .expect("最大宽度输入框");
        assert_eq!(input.read(cx).value().as_ref(), external.to_string());
        assert!(!view.read(cx).is_dirty(cx));
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
#[gpui_kit::test]
fn configurable_validation_blocks_settings_apply(cx: &mut TestAppContext) {
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

    struct InvalidSettingsPage;

    fn invalid_page() -> Result<(), String> {
        Err("插件页校验失败".to_owned())
    }

    impl Plugin for InvalidSettingsPage {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("invalid.settings", "Invalid Settings", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            crate::settings_pages::contribute(
                host,
                crate::settings_pages::Configurable::new("bad.page", "坏设置页")
                    .with_validate(invalid_page),
            );
        }
    }

    let (root, config) = temp_base("configurable-validate");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&InvalidSettingsPage])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            let (page, message) = view.apply_all(cx).expect_err("Configurable 校验应阻断应用");
            assert_eq!(page, "plugin:bad.page");
            assert!(message.contains("插件页校验失败"), "{message}");
        });
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn settings_escape_clears_search_then_closes_window(cx: &mut TestAppContext) {
    let (root, config) = temp_base("escape");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&GenericPageFixturePlugin])
            .expect("装配工程");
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
struct SchemaSettingsPlugin;

fn schema_validate() -> Result<(), String> {
    Ok(())
}

fn schema_reset(application: &keyide_platform::Application) -> Result<(), String> {
    let service = application.settings_service();
    for key in [
        "plugin.file.enabled",
        "plugin.file.mode",
        "plugin.file.limit",
    ] {
        service
            .reset_raw(key, keyide_platform::settings::SettingScope::Application)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

impl keyide_platform::plugin::Plugin for SchemaSettingsPlugin {
    fn descriptor(&self) -> keyide_platform::plugin::PluginDescriptor {
        keyide_platform::plugin::PluginDescriptor::new(
            "schema-settings-plugin",
            "Schema Settings",
            "1.0",
        )
    }

    fn contribute(&self, host: &mut keyide_platform::plugin::PluginHost<'_>) {
        use keyide_platform::settings::{SettingKey, SettingScope};
        let service = host.settings_service();
        service
            .register(&SettingKey::new(
                "plugin.file.enabled",
                "plugin-settings",
                SettingScope::Application,
                false,
            ))
            .expect("注册 bool 字段");
        service
            .register(&SettingKey::new(
                "plugin.file.mode",
                "plugin-settings",
                SettingScope::Application,
                "fast".to_owned(),
            ))
            .expect("注册 choice 字段");
        service
            .register(&SettingKey::new(
                "plugin.file.limit",
                "plugin-settings",
                SettingScope::Application,
                5i32,
            ))
            .expect("注册 integer 字段");
        crate::settings_pages::contribute(
            host,
            crate::settings_pages::Configurable::new("plugin.settings", "插件设置页")
                .with_description("Schema 驱动的插件设置页")
                .with_keywords(&["schema", "plugin"])
                .with_parent("group.appearance")
                .with_field(
                    crate::settings_pages::SettingsField::boolean(
                        "plugin.file.enabled",
                        "启用文件钩子",
                    )
                    .with_description("是否启用插件文件钩子"),
                )
                .with_field(crate::settings_pages::SettingsField::choice(
                    "plugin.file.mode",
                    "运行模式",
                    &["fast", "safe"],
                ))
                .with_field(crate::settings_pages::SettingsField::integer(
                    "plugin.file.limit",
                    "上限",
                ))
                .with_validate(schema_validate)
                .with_reset(schema_reset),
        );
    }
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
            let path = tree::path_ids(view.tree(), "plugin:plugin.settings")
                .expect("插件设置页应进入分类树");
            assert_eq!(
                path.first().map(String::as_str),
                Some("group.appearance"),
                "with_parent 应把插件页挂到指定分组: {path:?}"
            );
            view.select_page("plugin:plugin.settings", true, cx);
        });
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("插件设置页"));
        assert!(
            window
                .try_find("settings-plugin-reset-plugin.settings")
                .is_some()
        );
        assert!(!view.read(cx).is_dirty(cx));

        window.click(
            "settings-plugin-plugin.settings-field-plugin.file.enabled",
            cx,
        );
        window.click(
            "settings-plugin-choice-plugin.settings-plugin.file.mode-safe",
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            window
                .find("settings-plugin-plugin.settings-field-plugin.file.enabled")
                .label(),
            Some("启用文件钩子：已启用")
        );
        assert!(
            window
                .try_find("settings-modified-plugin:plugin.settings")
                .is_some(),
            "未保存的插件字段应在分类树显示修改标记"
        );
        let pages = idea_pages(view.read(cx), cx);
        let limit = pages
            .read(cx)
            .plugin_field_input("plugin.settings", "plugin.file.limit")
            .expect("integer 字段输入框");
        limit.update(cx, |input, cx| input.set_value("12", window, cx));
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
        assert!(
            window
                .try_find("settings-modified-plugin:plugin.settings")
                .is_none()
        );
    });
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.enabled")
            .expect("bool 字段"),
        Value::Bool(true)
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.mode")
            .expect("choice 字段"),
        Value::String("safe".to_owned())
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.limit")
            .expect("integer 字段"),
        Value::from(12)
    );
    assert_eq!(
        project
            .settings_service()
            .get_raw_in("plugin.file.enabled", SettingScope::Application)
            .expect("工程服务读应用层"),
        Some(Value::Bool(true))
    );

    // 页面 reset 钩子清除持久化值并把草稿控件刷新回默认。
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("settings-plugin-reset-plugin.settings", cx);
        window.render_frame(cx);
        assert!(
            view.read(cx)
                .message()
                .is_some_and(|message| message.contains("已重置"))
        );
        assert!(!view.read(cx).is_dirty(cx));
        assert_eq!(
            window
                .find("settings-plugin-plugin.settings-field-plugin.file.enabled")
                .label(),
            Some("启用文件钩子：未启用")
        );
        let pages = idea_pages(view.read(cx), cx);
        let limit = pages
            .read(cx)
            .plugin_field_input("plugin.settings", "plugin.file.limit")
            .expect("integer 字段输入框");
        assert_eq!(limit.read(cx).value().as_ref(), "5");
    });
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.enabled")
            .expect("reset 后默认值"),
        Value::Bool(false)
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.mode")
            .expect("reset 后默认值"),
        Value::String("fast".to_owned())
    );
    assert_eq!(
        application
            .settings_service()
            .get_raw("plugin.file.limit")
            .expect("reset 后默认值"),
        Value::from(5)
    );
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}

#[gpui_kit::test]
fn unsaved_changes_prompt_before_switching_pages_and_restore_drafts_on_discard(
    cx: &mut TestAppContext,
) {
    let (root, config) = temp_base("leave-confirm");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&GenericPageFixturePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            view.select_page("language.mermaid", true, cx)
        });
        let pages = idea_pages(view.read(cx), cx);
        let input = pages
            .read(cx)
            .generic_pages()
            .input_for("language.mermaid", "max_width")
            .expect("最大宽度输入框");
        let original = input_text(&input, cx);
        set_input(window, cx, &input, "1200");
        window.render_frame(cx);
        assert!(view.read(cx).is_dirty(cx));

        // 点击分类树里的“通知”→ 进入确认态而不直接切页。
        window.click("settings-page-notifications", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("Mermaid"));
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
        assert_eq!(window.find("settings-title").label(), Some("Mermaid"));
        assert!(view.read(cx).is_dirty(cx));

        // 再次切页并放弃：切到通知页，Mermaid 草稿恢复为原值。
        window.click("settings-page-notifications", cx);
        window.render_frame(cx);
        window.click("settings-leave-discard", cx);
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("通知"));
        assert!(window.try_find("settings-leave-confirm").is_none());
        assert!(!view.read(cx).is_dirty(cx));
        view.update(cx, |view, cx| {
            view.select_page("language.mermaid", true, cx)
        });
        window.render_frame(cx);
        let pages = idea_pages(view.read(cx), cx);
        let input = pages
            .read(cx)
            .generic_pages()
            .input_for("language.mermaid", "max_width")
            .expect("最大宽度输入框");
        assert_eq!(input_text(&input, cx), original, "放弃更改后草稿恢复原值");
    });
    std::fs::remove_dir_all(root.parent().expect("临时目录")).ok();
}
#[gpui_kit::test]
fn settings_controls_keep_dark_and_light_theme_tokens_consistent(cx: &mut TestAppContext) {
    let (root, config) = temp_base("theme-tokens");
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[&GenericPageFixturePlugin])
            .expect("装配工程");
    });
    cx.run_until_parked();
    let (view, cx) = cx.add_window_view(SettingsView::new);
    cx.update(|window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            view.select_page("language.mermaid", true, cx)
        });
        let pages = idea_pages(view.read(cx), cx);
        let input = pages
            .read(cx)
            .generic_pages()
            .input_for("language.mermaid", "max_width")
            .expect("最大宽度输入框");
        set_input(window, cx, &input, "9999");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-modified-language.mermaid").label(),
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
            window.find("settings-modified-language.mermaid").label(),
            Some("错误"),
            "亮色主题校验失败页显示错误标记"
        );
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("2000") || message.contains("200–2000"),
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
