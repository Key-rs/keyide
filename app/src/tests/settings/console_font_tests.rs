use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, point, px,
    size,
};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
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

fn add_console_font_window(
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
        view.update(cx, |view, cx| {
            view.select_page("editor.console-font", true, cx)
        });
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

fn open_console_font_window(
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
        "keyide-settings-console-font-{}-{tag}",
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
    add_console_font_window(cx, width, height)
}

fn storage_key(field: &str) -> String {
    format!("idea.settings.console-font.{field}")
}

fn persisted(cx: &gpui_kit::App, field: &str) -> Value {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw(&storage_key(field))
        .unwrap_or(Value::Null)
}

fn persisted_explicit(cx: &gpui_kit::App, field: &str) -> Option<Value> {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw_in(&storage_key(field), SettingScope::Application)
        .unwrap_or(None)
}

fn write_raw_setting(cx: &gpui_kit::App, field: &str, value: Value) {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    let path = application
        .config_dir()
        .join("settings")
        .join(format!("{}.json", storage_key(field)));
    std::fs::create_dir_all(path.parent().expect("设置目录")).unwrap();
    std::fs::write(
        &path,
        json!({
            "$version": 1,
            "value": value,
        })
        .to_string(),
    )
    .unwrap();
}

fn set_input(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    value: &str,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let input = pages
        .read(cx)
        .console_font_input(field, cx)
        .unwrap_or_else(|| panic!("缺少 console-font 输入框 {field}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

fn input_value(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    cx: &gpui_kit::App,
) -> String {
    pages
        .read(cx)
        .console_font_input(field, cx)
        .map(|input| input.read(cx).value().to_string())
        .unwrap_or_default()
}

fn value(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    cx: &gpui_kit::App,
) -> Option<String> {
    pages.read(cx).console_font_value(field, cx)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn rel_bounds(
    window: &Window,
    origin_x: f32,
    origin_y: f32,
    id: &'static str,
) -> (f32, f32, f32, f32) {
    let b = window
        .try_find(id)
        .unwrap_or_else(|| panic!("缺少 {id}"))
        .bounds();
    (
        f32::from(b.origin.x) - origin_x,
        f32::from(b.origin.y) - origin_y,
        f32::from(b.size.width),
        f32::from(b.size.height),
    )
}

fn rel_clipped(
    window: &Window,
    origin_x: f32,
    origin_y: f32,
    page_width: f32,
    id: &'static str,
) -> (f32, f32, f32, f32) {
    let (x, y, w, h) = rel_bounds(window, origin_x, origin_y, id);
    (x, y, (page_width - x).clamp(0., w), h)
}

fn page_origin(window: &Window) -> (f32, f32) {
    let page = window
        .try_find("settings-console-font-page")
        .expect("console-font 页")
        .bounds();
    (f32::from(page.origin.x), f32::from(page.origin.y))
}

#[gpui_kit::test]
fn console_font_page_default_delegation_controls_menu_and_preview(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_console_font_window(cx, 884., 692., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-console-font-page").is_some());
        for id in [
            "settings-console-font-scheme",
            "settings-console-font-scheme-gear",
            "settings-console-font-scheme-link",
            "settings-console-font-scheme-help",
            "settings-console-font-divider",
            "settings-console-font-use",
            "settings-console-font-use-text",
            "settings-console-font-default-link",
            "settings-console-font-base-info",
            "settings-console-font-font",
            "settings-console-font-fallback",
            "settings-console-font-fallback-desc",
            "settings-console-font-mono",
            "settings-console-font-size",
            "settings-console-font-line-height",
            "settings-console-font-letter-spacing",
            "settings-console-font-letter-help",
            "settings-console-font-ligatures",
            "settings-console-font-lig-help",
            "settings-console-font-reader-comment",
            "settings-console-font-reader-link",
            "settings-console-font-preview",
            "settings-console-font-preview-line-0",
            "settings-console-font-preview-glyph-0",
            "settings-console-font-preview-margin",
            "settings-console-font-preview-scrollbar",
            "settings-console-font-preview-hint",
        ] {
            assert!(
                window.try_find(id).is_some(),
                "缺少 console-font 页控件 {id}"
            );
        }

        // 默认：委托编辑器字体、基础值来自主题 mono 与编辑器默认 13.0/1.2/0.00。
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.console_font_value("use_console_font", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.console_font_value("font_family", cx).as_deref(),
                Some("JetBrains Mono")
            );
            assert_eq!(
                pages.console_font_value("fallback_family", cx).as_deref(),
                Some("")
            );
            assert_eq!(
                pages.console_font_value("ligatures", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .console_font_value("show_only_monospaced_fonts", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.console_font_value("scheme", cx).as_deref(),
                Some("Islands Dark")
            );
            assert_eq!(
                pages.console_font_value("base_font_info", cx).as_deref(),
                Some("(JetBrains Mono,13)")
            );
            assert_eq!(pages.console_font_value("open_menu", cx), None);
            assert!(!pages.console_font_is_dirty(cx));
        }
        assert_eq!(input_value(&pages_entity, "font_size", cx), "13.0");
        assert_eq!(input_value(&pages_entity, "line_height", cx), "1.2");
        assert_eq!(input_value(&pages_entity, "letter_spacing", cx), "0.00");
        let (ox, oy) = page_origin(window);
        let line0 = rel_bounds(window, ox, oy, "settings-console-font-preview-line-0");
        assert_eq!((line0.1, line0.3), (349., 22.));
        let glyph = rel_bounds(window, ox, oy, "settings-console-font-preview-glyph-0");
        assert!(
            (glyph.2 - 13.0 * 0.62).abs() < 0.1,
            "默认字形步进 {}",
            glyph.2
        );

        // 未勾选自定义时字体下拉禁用，点击不打开菜单。
        window.click("settings-console-font-font", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).console_font_value("open_menu", cx),
            None
        );

        // 勾选使用控制台字体：启用字体区并进入脏态。
        window.click("settings-console-font-use", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .console_font_value("use_console_font", cx)
                .as_deref(),
            Some("true")
        );
        assert!(pages_entity.read(cx).console_font_is_dirty(cx));
        assert_eq!(
            value(&pages_entity, "font_family", cx).as_deref(),
            Some("JetBrains Mono")
        );
        assert_eq!(input_value(&pages_entity, "font_size", cx), "13.0");

        // 字体菜单只列真实可用且符合等宽过滤的字体（默认只显示等宽）。
        window.click("settings-console-font-font", cx);
        window.render_frame(cx);
        assert_eq!(
            value(&pages_entity, "open_menu", cx).as_deref(),
            Some("font")
        );
        assert!(window.try_find("settings-console-font-font-menu").is_some());
        for id in [
            "settings-console-font-font-option-jetbrains-mono",
            "settings-console-font-font-option-consolas",
        ] {
            assert!(window.try_find(id).is_some(), "缺少字体菜单项 {id}");
        }
        for id in [
            "settings-console-font-font-option-segoe-ui",
            "settings-console-font-font-option-microsoft-yahei-ui",
        ] {
            assert!(window.try_find(id).is_none(), "等宽过滤不应显示 {id}");
        }
        window.click("settings-console-font-font-option-consolas", cx);
        window.render_frame(cx);
        assert_eq!(
            value(&pages_entity, "font_family", cx).as_deref(),
            Some("Consolas")
        );
        assert_eq!(value(&pages_entity, "open_menu", cx), None);

        // 回滚字体菜单含 <无> 与真实字体，选择后更新草稿。
        window.click_at(
            "settings-console-font-fallback",
            point(px(10.), px(14.)),
            cx,
        );
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-console-font-fallback-menu")
                .is_some()
        );
        for id in [
            "settings-console-font-fallback-option-none",
            "settings-console-font-fallback-option-jetbrains-mono",
            "settings-console-font-fallback-option-consolas",
        ] {
            assert!(window.try_find(id).is_some(), "缺少回滚字体菜单项 {id}");
        }
        assert!(
            window
                .try_find("settings-console-font-fallback-option-segoe-ui")
                .is_none()
        );
        window.click_at(
            "settings-console-font-fallback-option-jetbrains-mono",
            point(px(10.), px(12.)),
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            value(&pages_entity, "fallback_family", cx).as_deref(),
            Some("JetBrains Mono")
        );

        // 取消等宽过滤后菜单列出全部真实字体族；遮罩点击关闭菜单。
        window.click("settings-console-font-mono", cx);
        window.render_frame(cx);
        assert_eq!(
            value(&pages_entity, "show_only_monospaced_fonts", cx).as_deref(),
            Some("false")
        );
        window.click("settings-console-font-font", cx);
        window.render_frame(cx);
        for id in [
            "settings-console-font-font-option-segoe-ui",
            "settings-console-font-font-option-microsoft-yahei-ui",
        ] {
            assert!(window.try_find(id).is_some(), "取消等宽过滤后缺少 {id}");
        }
        window.click("settings-console-font-menu-backdrop", cx);
        window.render_frame(cx);
        assert_eq!(value(&pages_entity, "open_menu", cx), None);
        window.click("settings-console-font-mono", cx);
        window.render_frame(cx);
        assert_eq!(
            value(&pages_entity, "show_only_monospaced_fonts", cx).as_deref(),
            Some("true")
        );

        // 字号/行高/字距输入实时改变预览行距与字形步进（20px × 2.0 → 56px pitch）。
        set_input(&pages_entity, "font_size", "20", window, cx);
        set_input(&pages_entity, "line_height", "2.0", window, cx);
        set_input(&pages_entity, "letter_spacing", "0.05", window, cx);
        window.render_frame(cx);
        let (ox, oy) = page_origin(window);
        let line0 = rel_bounds(window, ox, oy, "settings-console-font-preview-line-0");
        assert_eq!(line0.3, 56.0);
        let glyph = rel_bounds(window, ox, oy, "settings-console-font-preview-glyph-0");
        let expected_advance = 20.0 * 0.62 + 0.05 * 20.0;
        assert!(
            (glyph.2 - expected_advance).abs() < 0.26,
            "字距步进 {} != {}",
            glyph.2,
            expected_advance
        );
        window.click("settings-console-font-ligatures", cx);
        window.render_frame(cx);
        assert_eq!(
            value(&pages_entity, "ligatures", cx).as_deref(),
            Some("true")
        );

        // 取消勾选：恢复基础编辑器字体、禁用字段且回到 clean（未改字段语义）。
        window.click("settings-console-font-use", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.console_font_value("use_console_font", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.console_font_value("font_family", cx).as_deref(),
                Some("JetBrains Mono")
            );
            assert_eq!(
                pages.console_font_value("fallback_family", cx).as_deref(),
                Some("")
            );
            assert_eq!(
                pages.console_font_value("ligatures", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .console_font_value("show_only_monospaced_fonts", cx)
                    .as_deref(),
                Some("true")
            );
            assert!(!pages.console_font_is_dirty(cx));
        }
        assert_eq!(input_value(&pages_entity, "font_size", cx), "13.0");
        assert_eq!(input_value(&pages_entity, "line_height", cx), "1.2");
        assert_eq!(input_value(&pages_entity, "letter_spacing", cx), "0.00");
        let (ox, oy) = page_origin(window);
        let line0 = rel_bounds(window, ox, oy, "settings-console-font-preview-line-0");
        assert_eq!(line0.3, 22.0);
        window.click("settings-console-font-font", cx);
        window.render_frame(cx);
        assert_eq!(value(&pages_entity, "open_menu", cx), None);

        // Scheme 下拉：真实可用主题（Islands Dark/Light），当前方案与「主题默认」后缀。
        window.click("settings-console-font-scheme", cx);
        window.render_frame(cx);
        assert_eq!(
            value(&pages_entity, "open_menu", cx).as_deref(),
            Some("scheme")
        );
        assert!(
            window
                .try_find("settings-console-font-scheme-menu")
                .is_some()
        );
        for id in [
            "settings-console-font-scheme-option-idea-islands-dark",
            "settings-console-font-scheme-option-idea-islands-light",
        ] {
            assert!(window.try_find(id).is_some(), "缺少真实主题方案项 {id}");
        }
        window.click("settings-console-font-scheme-option-idea-islands-dark", cx);
        window.render_frame(cx);
        assert_eq!(value(&pages_entity, "open_menu", cx), None);
        assert_eq!(
            value(&pages_entity, "scheme", cx).as_deref(),
            Some("Islands Dark")
        );
        assert!(!pages_entity.read(cx).console_font_is_dirty(cx));

        // 齿轮菜单只提供真实动作。
        window.click("settings-console-font-scheme-gear", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-console-font-scheme-gear-menu")
                .is_some()
        );
        for id in [
            "settings-console-font-gear-open-theme",
            "settings-console-font-gear-reset-default",
        ] {
            assert!(window.try_find(id).is_some(), "缺少齿轮菜单动作 {id}");
        }
        window.click("settings-console-font-menu-backdrop", cx);
        window.render_frame(cx);
        assert_eq!(value(&pages_entity, "open_menu", cx), None);
    })
    .unwrap();

    // 链接跳转走真实设置页（default → editor.font；主题链接 → look-feel；Reader mode）。
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-console-font-default-link", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("字体"));
        view.update(cx, |view, cx| {
            view.select_page("editor.console-font", true, cx)
        });
        window.render_frame(cx);
        window.click("settings-console-font-scheme-link", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("外观"));
        view.update(cx, |view, cx| {
            view.select_page("editor.console-font", true, cx)
        });
        window.render_frame(cx);
        window.click("settings-console-font-reader-link", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("settings-title").label(), Some("阅读器模式"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn console_font_validation_clamping_apply_persist_reset_and_schema(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) = open_console_font_window(cx, 884., 692., "validation");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-console-font-use", cx);
        window.render_frame(cx);
        window.click("settings-console-font-font", cx);
        window.render_frame(cx);
        window.click("settings-console-font-font-option-consolas", cx);
        window.render_frame(cx);
        window.click_at(
            "settings-console-font-fallback",
            point(px(10.), px(14.)),
            cx,
        );
        window.render_frame(cx);
        window.click_at(
            "settings-console-font-fallback-option-jetbrains-mono",
            point(px(10.), px(12.)),
            cx,
        );
        window.render_frame(cx);
        set_input(&pages_entity, "font_size", "14.5", window, cx);
        set_input(&pages_entity, "line_height", "1.25", window, cx);
        set_input(&pages_entity, "letter_spacing", "0.05", window, cx);
        window.click("settings-console-font-ligatures", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).console_font_is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).console_font_is_dirty(cx));
    })
    .unwrap();
    assert_eq!(cx.read(|cx| persisted(cx, "use_console_font")), json!(true));
    assert_eq!(
        cx.read(|cx| persisted_explicit(cx, "use_console_font")),
        Some(json!(true))
    );
    assert_eq!(
        cx.read(|cx| persisted(cx, "font_family")),
        json!("Consolas")
    );
    assert_eq!(
        cx.read(|cx| persisted(cx, "fallback_family")),
        json!("JetBrains Mono")
    );
    assert_eq!(cx.read(|cx| persisted(cx, "font_size")), json!(14.5));
    assert_eq!(cx.read(|cx| persisted(cx, "line_height")), json!(1.25));
    assert_eq!(cx.read(|cx| persisted(cx, "letter_spacing")), json!(0.05));
    assert_eq!(cx.read(|cx| persisted(cx, "ligatures")), json!(true));
    assert_eq!(
        cx.read(|cx| persisted(cx, "show_only_monospaced_fonts")),
        json!(true)
    );

    // 重开读回持久值；放弃草稿恢复保存值。
    let (handle2, view2, pages2) = add_console_font_window(cx, 884., 692.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert_eq!(
                pages.console_font_value("use_console_font", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.console_font_value("font_family", cx).as_deref(),
                Some("Consolas")
            );
            assert_eq!(
                pages.console_font_value("fallback_family", cx).as_deref(),
                Some("JetBrains Mono")
            );
            assert_eq!(
                pages.console_font_value("ligatures", cx).as_deref(),
                Some("true")
            );
            assert!(!pages.console_font_is_dirty(cx));
        }
        assert_eq!(input_value(&pages2, "font_size", cx), "14.5");
        assert_eq!(input_value(&pages2, "line_height", cx), "1.25");
        assert_eq!(input_value(&pages2, "letter_spacing", cx), "0.05");

        set_input(&pages2, "font_size", "100", window, cx);
        set_input(&pages2, "line_height", "9", window, cx);
        window.render_frame(cx);
        assert!(pages2.read(cx).console_font_is_dirty(cx));
        view2.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.console-font", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(input_value(&pages2, "font_size", cx), "14.5");
        assert_eq!(input_value(&pages2, "line_height", cx), "1.25");
        assert!(!pages2.read(cx).console_font_is_dirty(cx));

        // 字距非法/越界：阻止 Apply、保留草稿与持久值，错误文案进入设置壳。
        for invalid in ["2", "-0.6", "abc"] {
            set_input(&pages2, "letter_spacing", invalid, window, cx);
            window.render_frame(cx);
            window.click("settings-apply", cx);
            window.render_frame(cx);
            assert_eq!(
                view_message(window),
                Some("Enter a number from -0.50 to 1.00".to_string()),
                "非法字距 {invalid} 应被拒绝"
            );
            assert_eq!(view2.read(cx).error_page(), Some("editor.console-font"));
            assert_eq!(persisted(cx, "letter_spacing"), json!(0.05));
            assert_eq!(input_value(&pages2, "letter_spacing", cx), invalid);
            assert!(pages2.read(cx).console_font_is_dirty(cx));
        }

        // 字号/行高夹取到 40/3.0；字距 0.025 接受并按 0.025 持久化（DecimalFormat 0.00#）。
        set_input(&pages2, "font_size", "100", window, cx);
        set_input(&pages2, "line_height", "9", window, cx);
        set_input(&pages2, "letter_spacing", "0.025", window, cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages2.read(cx).console_font_is_dirty(cx));
        assert_eq!(persisted(cx, "font_size"), json!(40.0));
        assert_eq!(persisted(cx, "line_height"), json!(3.0));
        assert_eq!(persisted(cx, "letter_spacing"), json!(0.025));

        // 放弃后从持久值重新载入规范化显示。
        view2.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.console-font", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(input_value(&pages2, "font_size", cx), "40.0");
        assert_eq!(input_value(&pages2, "line_height", cx), "3.0");
        assert_eq!(input_value(&pages2, "letter_spacing", cx), "0.025");

        // 下界夹取：0→4；0.1→0.6；-0.05 接受并显示 -0.05。
        set_input(&pages2, "font_size", "0", window, cx);
        set_input(&pages2, "line_height", "0.1", window, cx);
        set_input(&pages2, "letter_spacing", "-0.05", window, cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted(cx, "font_size"), json!(4.0));
        assert_eq!(persisted(cx, "line_height"), json!(0.6));
        assert_eq!(persisted(cx, "letter_spacing"), json!(-0.05));
        view2.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.console-font", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(input_value(&pages2, "font_size", cx), "4.0");
        assert_eq!(input_value(&pages2, "line_height", cx), "0.6");
        assert_eq!(input_value(&pages2, "letter_spacing", cx), "-0.05");

        // 非法文本：字号回退 12.0、行高回退 1.0、字距 0.00 持久化 0.0。
        set_input(&pages2, "font_size", "abc", window, cx);
        set_input(&pages2, "line_height", "abc", window, cx);
        set_input(&pages2, "letter_spacing", "0.00", window, cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted(cx, "font_size"), json!(12.0));
        assert_eq!(persisted(cx, "line_height"), json!(1.0));
        assert_eq!(persisted(cx, "letter_spacing"), json!(0.0));
        view2.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.console-font", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(input_value(&pages2, "font_size", cx), "12.0");
        assert_eq!(input_value(&pages2, "line_height", cx), "1.0");
        assert_eq!(input_value(&pages2, "letter_spacing", cx), "0.00");

        // 取消勾选并 Apply：只写 use_console_font=false，自定义字段保留磁盘原值。
        window.click("settings-console-font-use", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages2.read(cx).console_font_is_dirty(cx));
        assert_eq!(persisted(cx, "use_console_font"), json!(false));
        assert_eq!(persisted(cx, "font_family"), json!("Consolas"));
        assert_eq!(persisted(cx, "font_size"), json!(12.0));
    })
    .unwrap();

    // 重新打开：委托态显示基础编辑器字体；再次勾选覆盖为编辑器默认并写全 8 键。
    let (handle3, _view3, pages3) = add_console_font_window(cx, 884., 692.);
    cx.update_window(handle3, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages3.read(cx);
            assert_eq!(
                pages.console_font_value("use_console_font", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.console_font_value("font_family", cx).as_deref(),
                Some("JetBrains Mono")
            );
            assert_eq!(
                pages.console_font_value("fallback_family", cx).as_deref(),
                Some("")
            );
            assert_eq!(
                pages.console_font_value("ligatures", cx).as_deref(),
                Some("false")
            );
            assert!(!pages.console_font_is_dirty(cx));
        }
        assert_eq!(input_value(&pages3, "font_size", cx), "13.0");
        assert_eq!(input_value(&pages3, "line_height", cx), "1.2");
        assert_eq!(input_value(&pages3, "letter_spacing", cx), "0.00");

        window.click("settings-console-font-use", cx);
        window.render_frame(cx);
        assert!(pages3.read(cx).console_font_is_dirty(cx));
        assert_eq!(
            pages3
                .read(cx)
                .console_font_value("font_family", cx)
                .as_deref(),
            Some("JetBrains Mono")
        );
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages3.read(cx).console_font_is_dirty(cx));
    })
    .unwrap();
    assert_eq!(cx.read(|cx| persisted(cx, "use_console_font")), json!(true));
    assert_eq!(
        cx.read(|cx| persisted(cx, "font_family")),
        json!("JetBrains Mono")
    );
    assert_eq!(cx.read(|cx| persisted(cx, "fallback_family")), json!(""));
    assert_eq!(cx.read(|cx| persisted(cx, "font_size")), json!(13.0));
    assert_eq!(cx.read(|cx| persisted(cx, "line_height")), json!(1.2));
    assert_eq!(cx.read(|cx| persisted(cx, "letter_spacing")), json!(0.0));
    assert_eq!(cx.read(|cx| persisted(cx, "ligatures")), json!(false));
    assert_eq!(
        cx.read(|cx| persisted(cx, "show_only_monospaced_fonts")),
        json!(true)
    );

    // schema 校验：8 键严格类型/范围；非法写入被拒绝且不改已有值。
    cx.update_window(handle3, |_, window, cx| {
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        for (key, invalid) in [
            ("use_console_font", json!("yes")),
            ("use_console_font", json!(1)),
            ("font_family", json!(1)),
            ("font_family", json!("   ")),
            ("fallback_family", json!(1)),
            ("font_size", json!("14")),
            ("font_size", json!(3.9)),
            ("font_size", json!(40.1)),
            ("line_height", json!("1.2")),
            ("line_height", json!(0.5)),
            ("line_height", json!(3.1)),
            ("letter_spacing", json!("0.0")),
            ("letter_spacing", json!(-0.6)),
            ("letter_spacing", json!(1.1)),
            ("ligatures", json!("true")),
            ("show_only_monospaced_fonts", json!(0)),
        ] {
            assert!(
                service
                    .set_raw(
                        &storage_key(key),
                        SettingScope::Application,
                        invalid.clone()
                    )
                    .is_err(),
                "{key} 写入非法值应被 schema 拒绝"
            );
        }
        assert_eq!(persisted(cx, "font_size"), json!(13.0));
        assert_eq!(persisted(cx, "letter_spacing"), json!(0.0));
        window.render_frame(cx);
    })
    .unwrap();

    // 预先写入非法 raw 类型：重新加载回退默认（不 panic、不破坏页面）。
    cx.update(|cx| {
        write_raw_setting(cx, "font_size", json!("huge"));
        write_raw_setting(cx, "line_height", json!("abc"));
        write_raw_setting(cx, "letter_spacing", json!("oops"));
    });
    let (handle4, _view4, pages4) = add_console_font_window(cx, 884., 692.);
    cx.update_window(handle4, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(input_value(&pages4, "font_size", cx), "13.0");
        assert_eq!(input_value(&pages4, "line_height", cx), "1.2");
        assert_eq!(input_value(&pages4, "letter_spacing", cx), "0.00");
        assert_eq!(
            pages4
                .read(cx)
                .console_font_value("use_console_font", cx)
                .as_deref(),
            Some("true")
        );
        assert!(!pages4.read(cx).console_font_is_dirty(cx));
    })
    .unwrap();
}

#[gpui_kit::test]
fn console_font_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/editor.console-font.png`（884×692，页面原点 272,85）。
    let (handle, view, _pages) = open_console_font_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("editor.console-font")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-console-font-page")
            .expect("控制台字体页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |window: &Window, id: &'static str| rel_bounds(window, ox, oy, id);

        // 顶部 Scheme 行。
        assert_eq!(
            rel(window, "settings-console-font-scheme"),
            (61., 3., 194., 28.)
        );
        let scheme_label = rel(window, "settings-console-font-scheme-label");
        assert_eq!(
            (scheme_label.0, scheme_label.1, scheme_label.3),
            (0., 3., 28.)
        );
        assert!(scheme_label.2 > 0.);
        assert_eq!(
            rel(window, "settings-console-font-scheme-gear"),
            (268., 10., 16., 16.)
        );
        assert_eq!(
            rel(window, "settings-console-font-scheme-link"),
            (298., 9., 131., 16.)
        );
        assert_eq!(
            rel(window, "settings-console-font-scheme-help"),
            (425., 10., 14., 14.)
        );
        assert_eq!(
            rel(window, "settings-console-font-divider"),
            (0., 35., 596., 1.)
        );

        // 复选框行。
        assert_eq!(
            rel(window, "settings-console-font-use"),
            (14., 56., 16., 16.)
        );
        let use_text = rel(window, "settings-console-font-use-text");
        assert_eq!((use_text.0, use_text.1, use_text.3), (38., 56., 16.));
        assert!(use_text.2 > 0.);
        assert_eq!(
            rel(window, "settings-console-font-default-link"),
            (226., 58., 40., 10.)
        );
        assert_eq!(
            rel(window, "settings-console-font-base-info"),
            (271., 58., 116., 12.)
        );

        // 字体设置区：全部禁用态盒子位置不因字体/文案宽度变化而偏移。
        let font_label = rel(window, "settings-console-font-font-label");
        assert_eq!((font_label.0, font_label.1, font_label.3), (35., 96., 28.));
        assert_eq!(
            rel(window, "settings-console-font-font"),
            (128., 96., 266., 28.)
        );
        let fallback_label = rel(window, "settings-console-font-fallback-label");
        assert_eq!(
            (fallback_label.0, fallback_label.1, fallback_label.3),
            (418., 93., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-fallback"),
            (502., 96., 266., 28.)
        );
        assert_eq!(
            rel_clipped(window, ox, oy, 596., "settings-console-font-fallback"),
            (502., 96., 94., 28.)
        );
        assert_eq!(
            rel_clipped(window, ox, oy, 596., "settings-console-font-fallback-desc"),
            (502., 132., 94., 30.)
        );
        assert_eq!(
            rel(window, "settings-console-font-mono"),
            (134., 136., 16., 16.)
        );
        let mono_text = rel(window, "settings-console-font-mono-text");
        assert_eq!((mono_text.0, mono_text.1, mono_text.3), (158., 137., 16.));
        let size_label = rel(window, "settings-console-font-size-label");
        assert_eq!((size_label.0, size_label.1, size_label.3), (35., 168., 28.));
        let line_label = rel(window, "settings-console-font-line-height-label");
        assert_eq!(
            (line_label.0, line_label.1, line_label.3),
            (196., 168., 28.)
        );
        let letter_label = rel(window, "settings-console-font-letter-spacing-label");
        assert_eq!(
            (letter_label.0, letter_label.1, letter_label.3),
            (35., 217., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-size"),
            (128., 169., 44., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-line-height"),
            (264., 169., 44., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-letter-spacing"),
            (128., 218., 66., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-letter-help"),
            (203., 225., 14., 14.)
        );
        assert_eq!(
            rel(window, "settings-console-font-ligatures"),
            (39., 275., 16., 16.)
        );
        let ligatures_text = rel(window, "settings-console-font-ligatures-text");
        assert_eq!(
            (ligatures_text.0, ligatures_text.1, ligatures_text.3),
            (63., 275., 16.)
        );
        assert!(ligatures_text.2 > 0.);
        assert_eq!(
            rel(window, "settings-console-font-lig-help"),
            (162., 276., 14., 14.)
        );
        let reader_comment = rel(window, "settings-console-font-reader-comment");
        assert_eq!(
            (reader_comment.0, reader_comment.1, reader_comment.3),
            (35., 318., 16.)
        );
        let reader_link = rel(window, "settings-console-font-reader-link");
        assert!(reader_link.0 > 35. && reader_link.2 > 0.);

        // 预览区 596×192，首行 22px 高亮、右边距线、提示带与滚动条槽。
        assert_eq!(
            rel(window, "settings-console-font-preview"),
            (0., 348., 596., 192.)
        );
        assert_eq!(
            rel(window, "settings-console-font-preview-viewport"),
            (1., 349., 594., 155.)
        );
        assert_eq!(
            rel(window, "settings-console-font-preview-line-0"),
            (1., 349., 594., 22.)
        );
        let glyph = rel(window, "settings-console-font-preview-glyph-0");
        assert_eq!((glyph.0, glyph.1), (12., 349.));
        assert!((glyph.2 - 13.0 * 0.62).abs() < 0.1);
        assert_eq!(
            rel(window, "settings-console-font-preview-margin"),
            (492., 349., 1., 155.)
        );
        assert_eq!(
            rel(window, "settings-console-font-preview-scrollbar"),
            (584., 366., 9., 138.)
        );
        let hint = rel(window, "settings-console-font-preview-hint");
        assert_eq!((hint.0, hint.1, hint.3), (16., 514., 15.));
        assert!(hint.2 > 0.);

        // 启用自定义字体后关键控件几何保持 0 偏移。
        window.click("settings-console-font-use", cx);
        window.render_frame(cx);
        assert_eq!(
            rel(window, "settings-console-font-font"),
            (128., 96., 266., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-size"),
            (128., 169., 44., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-line-height"),
            (264., 169., 44., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-letter-spacing"),
            (128., 218., 66., 28.)
        );
        assert_eq!(
            rel(window, "settings-console-font-preview"),
            (0., 348., 596., 192.)
        );
        assert_eq!(
            rel(window, "settings-console-font-preview-line-0"),
            (1., 349., 594., 22.)
        );
    })
    .unwrap();
}
