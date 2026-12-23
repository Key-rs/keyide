use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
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

fn add_presentation_assistant_window(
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
            view.select_page("presentation-assistant", true, cx)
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

fn open_presentation_assistant_window(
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
        "keyide-settings-presentation-assistant-{}-{tag}",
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
    add_presentation_assistant_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn storage_key(field: &str) -> String {
    format!("idea.settings.presentation-assistant.{field}")
}

fn persisted(cx: &mut gpui_kit::App, field: &str) -> Value {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw(&storage_key(field))
        .unwrap_or(Value::Null)
}

fn persisted_explicit(cx: &mut gpui_kit::App, field: &str) -> Option<Value> {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw_in(&storage_key(field), SettingScope::Application)
        .unwrap_or(None)
}

fn write_raw_setting(cx: &mut gpui_kit::App, field: &str, value: Value) {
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
        .presentation_assistant_input(field, cx)
        .unwrap_or_else(|| panic!("缺少 presentation-assistant 输入框 {field}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

fn input_value(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    cx: &gpui_kit::App,
) -> String {
    pages
        .read(cx)
        .presentation_assistant_input(field, cx)
        .map(|input| input.read(cx).value().to_string())
        .unwrap_or_default()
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

#[gpui_kit::test]
fn presentation_assistant_page_controls_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) =
        open_presentation_assistant_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-presentation-assistant-page")
                .is_some()
        );
        for id in [
            "settings-presentation-assistant-toggle",
            "settings-presentation-assistant-popup-size",
            "settings-presentation-assistant-duration",
            "settings-presentation-assistant-seconds",
            "settings-presentation-assistant-position",
            "settings-presentation-assistant-keymaps-header",
            "settings-presentation-assistant-keymaps-line",
            "settings-presentation-assistant-main-keymap",
            "settings-presentation-assistant-main-label",
            "settings-presentation-assistant-additional",
            "settings-presentation-assistant-alternative-keymap",
            "settings-presentation-assistant-alternative-label",
        ] {
            assert!(
                window.try_find(id).is_some(),
                "缺少 presentation-assistant 页控件 {id}"
            );
        }
        assert!(
            window
                .try_find("settings-generic-page-presentation-assistant")
                .is_none()
        );
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages
                    .presentation_assistant_value("show_action_descriptions", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_size", cx)
                    .as_deref(),
                Some("medium")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_alignment", cx)
                    .as_deref(),
                Some("bottom_center")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("main_keymap", cx)
                    .as_deref(),
                Some("$default")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("show_alternative_keymap", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("alternative_keymap", cx)
                    .as_deref(),
                Some("Mac OS X 10.5+")
            );
            assert_eq!(pages.presentation_assistant_value("open_menu", cx), None);
            assert_eq!(pages.presentation_assistant_menu_open(cx), None);
            assert!(!pages.presentation_assistant_is_dirty(cx));
        }
        assert_eq!(input_value(&pages_entity, "duration", cx), "4");
        assert_eq!(input_value(&pages_entity, "main_label", cx), "Win/Linux");
        assert_eq!(input_value(&pages_entity, "alternative_label", cx), "macOS");

        // Additional 复选框：启用附加下拉菜单，取消后禁用且保留原值。
        window.click("settings-presentation-assistant-additional", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_value("show_alternative_keymap", cx)
                .as_deref(),
            Some("true")
        );
        window.click("settings-presentation-assistant-alternative-keymap", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_menu_open(cx)
                .as_deref(),
            Some("alternative_keymap")
        );
        for id in [
            "settings-presentation-assistant-alternative-keymap-option-mac-os-x-10-5",
            "settings-presentation-assistant-alternative-keymap-option-default",
            "settings-presentation-assistant-alternative-keymap-option-eclipse",
            "settings-presentation-assistant-alternative-keymap-option-emacs",
            "settings-presentation-assistant-alternative-keymap-option-netbeans-6-5",
            "settings-presentation-assistant-alternative-keymap-option-sublime-text",
            "settings-presentation-assistant-alternative-keymap-option-visual-studio",
        ] {
            assert!(window.try_find(id).is_some(), "缺少附加键位菜单项 {id}");
        }
        // 点击页面其他区域（遮罩）关闭菜单。
        window.click("settings-presentation-assistant-menu-backdrop", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).presentation_assistant_menu_open(cx),
            None
        );
        window.click("settings-presentation-assistant-additional", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_value("show_alternative_keymap", cx)
                .as_deref(),
            Some("false")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_value("alternative_keymap", cx)
                .as_deref(),
            Some("Mac OS X 10.5+")
        );
        assert_eq!(input_value(&pages_entity, "alternative_label", cx), "macOS");
        // 禁用态点击下拉不打开菜单。
        window.click("settings-presentation-assistant-alternative-keymap", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).presentation_assistant_menu_open(cx),
            None
        );

        // Main 键位菜单选择 Emacs：自动回填满载标签并关闭菜单。
        window.click("settings-presentation-assistant-main-keymap", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_menu_open(cx)
                .as_deref(),
            Some("main_keymap")
        );
        for id in [
            "settings-presentation-assistant-main-keymap-option-default",
            "settings-presentation-assistant-main-keymap-option-eclipse",
            "settings-presentation-assistant-main-keymap-option-emacs",
            "settings-presentation-assistant-main-keymap-option-netbeans-6-5",
            "settings-presentation-assistant-main-keymap-option-sublime-text",
            "settings-presentation-assistant-main-keymap-option-visual-studio",
        ] {
            assert!(window.try_find(id).is_some(), "缺少主键位菜单项 {id}");
        }
        window.click(
            "settings-presentation-assistant-main-keymap-option-emacs",
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).presentation_assistant_menu_open(cx),
            None
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_value("main_keymap", cx)
                .as_deref(),
            Some("Emacs")
        );
        assert_eq!(input_value(&pages_entity, "main_label", cx), "Emacs");
        assert!(pages_entity.read(cx).presentation_assistant_is_dirty(cx));

        // 手工改主标签；再依次改大小、位置、持续时间、附加键位与标签。
        set_input(&pages_entity, "main_label", "自定义标签", window, cx);
        window.render_frame(cx);

        window.click("settings-presentation-assistant-popup-size", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_menu_open(cx)
                .as_deref(),
            Some("popup_size")
        );
        for id in [
            "settings-presentation-assistant-popup-size-option-small",
            "settings-presentation-assistant-popup-size-option-medium",
            "settings-presentation-assistant-popup-size-option-large",
        ] {
            assert!(window.try_find(id).is_some(), "缺少大小菜单项 {id}");
        }
        window.click(
            "settings-presentation-assistant-popup-size-option-large",
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).presentation_assistant_menu_open(cx),
            None
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_value("popup_size", cx)
                .as_deref(),
            Some("large")
        );

        window.click("settings-presentation-assistant-position", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_menu_open(cx)
                .as_deref(),
            Some("position")
        );
        for id in [
            "settings-presentation-assistant-position-option-top-left",
            "settings-presentation-assistant-position-option-top-center",
            "settings-presentation-assistant-position-option-top-right",
            "settings-presentation-assistant-position-option-bottom-left",
            "settings-presentation-assistant-position-option-bottom-center",
            "settings-presentation-assistant-position-option-bottom-right",
        ] {
            assert!(window.try_find(id).is_some(), "缺少位置菜单项 {id}");
        }
        // 再次点击控件（经遮罩）关闭菜单；重新打开后选择顶部居中。
        window.click("settings-presentation-assistant-position", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).presentation_assistant_menu_open(cx),
            None
        );
        window.click("settings-presentation-assistant-position", cx);
        window.render_frame(cx);
        window.click(
            "settings-presentation-assistant-position-option-top-center",
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_value("popup_alignment", cx)
                .as_deref(),
            Some("top_center")
        );
        assert_eq!(
            pages_entity.read(cx).presentation_assistant_menu_open(cx),
            None
        );

        set_input(&pages_entity, "duration", "7", window, cx);
        window.render_frame(cx);

        window.click("settings-presentation-assistant-additional", cx);
        window.render_frame(cx);
        window.click("settings-presentation-assistant-alternative-keymap", cx);
        window.render_frame(cx);
        window.click(
            "settings-presentation-assistant-alternative-keymap-option-default",
            cx,
        );
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_value("alternative_keymap", cx)
                .as_deref(),
            Some("$default")
        );
        assert_eq!(
            input_value(&pages_entity, "alternative_label", cx),
            "Win/Linux"
        );
        set_input(&pages_entity, "alternative_label", "Alt", window, cx);
        window.render_frame(cx);

        // Apply：只写变化字段并向 Application scope 持久化。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).presentation_assistant_is_dirty(cx));
        assert_eq!(
            pages_entity.read(cx).presentation_assistant_menu_open(cx),
            None
        );
        assert_eq!(persisted(cx, "show_action_descriptions"), json!(false));
        assert_eq!(persisted_explicit(cx, "show_action_descriptions"), None);
        assert_eq!(persisted(cx, "popup_size"), json!("large"));
        assert_eq!(persisted_explicit(cx, "popup_size"), Some(json!("large")));
        assert_eq!(persisted(cx, "popup_duration_millis"), json!(7000));
        assert_eq!(
            persisted_explicit(cx, "popup_duration_millis"),
            Some(json!(7000))
        );
        assert_eq!(persisted(cx, "popup_alignment"), json!("top_center"));
        assert_eq!(persisted(cx, "main_keymap_name"), json!("Emacs"));
        assert_eq!(persisted(cx, "main_keymap_label"), json!("自定义标签"));
        assert_eq!(persisted(cx, "show_alternative_keymap"), json!(true));
        assert_eq!(persisted(cx, "alternative_keymap_name"), json!("$default"));
        assert_eq!(persisted(cx, "alternative_keymap_label"), json!("Alt"));

        // 修改后放弃草稿：恢复上次 Apply 的值且不改磁盘。
        window.click("settings-presentation-assistant-popup-size", cx);
        window.render_frame(cx);
        window.click(
            "settings-presentation-assistant-popup-size-option-small",
            cx,
        );
        window.render_frame(cx);
        set_input(&pages_entity, "duration", "9", window, cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).presentation_assistant_is_dirty(cx));
        assert_eq!(
            pages_entity
                .read(cx)
                .presentation_assistant_value("popup_size", cx)
                .as_deref(),
            Some("small")
        );
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("presentation-assistant", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.presentation_assistant_is_dirty(cx));
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_size", cx)
                    .as_deref(),
                Some("large")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_alignment", cx)
                    .as_deref(),
                Some("top_center")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("main_keymap", cx)
                    .as_deref(),
                Some("Emacs")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("show_alternative_keymap", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("alternative_keymap", cx)
                    .as_deref(),
                Some("$default")
            );
            assert_eq!(pages.presentation_assistant_menu_open(cx), None);
        }
        assert_eq!(input_value(&pages_entity, "duration", cx), "7");
        assert_eq!(input_value(&pages_entity, "main_label", cx), "自定义标签");
        assert_eq!(input_value(&pages_entity, "alternative_label", cx), "Alt");
        assert_eq!(persisted(cx, "popup_size"), json!("large"));
        assert_eq!(persisted(cx, "popup_duration_millis"), json!(7000));
    })
    .unwrap();

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_presentation_assistant_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(!pages.presentation_assistant_is_dirty(cx));
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_size", cx)
                    .as_deref(),
                Some("large")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_alignment", cx)
                    .as_deref(),
                Some("top_center")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("main_keymap", cx)
                    .as_deref(),
                Some("Emacs")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("show_alternative_keymap", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("alternative_keymap", cx)
                    .as_deref(),
                Some("$default")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("show_action_descriptions", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(pages.presentation_assistant_menu_open(cx), None);
        }
        assert_eq!(input_value(&pages2, "duration", cx), "7");
        assert_eq!(input_value(&pages2, "main_label", cx), "自定义标签");
        assert_eq!(input_value(&pages2, "alternative_label", cx), "Alt");
    })
    .unwrap();
}

#[gpui_kit::test]
fn presentation_assistant_schema_validation_and_empty_label(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) =
        open_presentation_assistant_window(cx, 1040., 800., "validation");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        // 非法持续时间文本：Apply 显示页面级错误、保留草稿且不写持久值。
        set_input(&pages_entity, "duration", "abc", window, cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).presentation_assistant_is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("显示时间需要整数".to_string()));
        assert_eq!(view.read(cx).error_page(), Some("presentation-assistant"));
        assert_eq!(persisted(cx, "popup_duration_millis"), json!(4000));
        assert_eq!(persisted_explicit(cx, "popup_duration_millis"), None);
        assert_eq!(input_value(&pages_entity, "duration", cx), "abc");
        assert!(pages_entity.read(cx).presentation_assistant_is_dirty(cx));

        // 乘 1000 溢出同样按非法持续时间处理。
        set_input(&pages_entity, "duration", "9223372036854775807", window, cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("显示时间需要整数".to_string()));
        assert_eq!(persisted(cx, "popup_duration_millis"), json!(4000));
        assert!(pages_entity.read(cx).presentation_assistant_is_dirty(cx));

        // 改为合法秒数后 Apply 成功：4000 → 5000 毫秒。
        set_input(&pages_entity, "duration", "5", window, cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(view.read(cx).error_page(), None);
        assert_eq!(persisted(cx, "popup_duration_millis"), json!(5000));
        assert_eq!(
            persisted_explicit(cx, "popup_duration_millis"),
            Some(json!(5000))
        );
        assert!(!pages_entity.read(cx).presentation_assistant_is_dirty(cx));

        // 空标签合法：主/附加标签均允许保存为空串。
        window.click("settings-presentation-assistant-additional", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "main_label", "", window, cx);
        set_input(&pages_entity, "alternative_label", "", window, cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).presentation_assistant_is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted(cx, "main_keymap_label"), json!(""));
        assert_eq!(persisted(cx, "alternative_keymap_label"), json!(""));
        assert_eq!(persisted(cx, "show_alternative_keymap"), json!(true));
        assert!(!pages_entity.read(cx).presentation_assistant_is_dirty(cx));

        // schema 严格按类型/枚举校验：非法写入被 set_raw 拒绝且不改已有值。
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        assert!(
            service
                .set_raw(
                    &storage_key("show_action_descriptions"),
                    SettingScope::Application,
                    json!("yes"),
                )
                .is_err()
        );
        assert!(
            service
                .set_raw(
                    &storage_key("show_action_descriptions"),
                    SettingScope::Application,
                    json!(1),
                )
                .is_err()
        );
        assert!(
            service
                .set_raw(
                    &storage_key("popup_size"),
                    SettingScope::Application,
                    json!("huge"),
                )
                .is_err()
        );
        assert!(
            service
                .set_raw(
                    &storage_key("popup_alignment"),
                    SettingScope::Application,
                    json!("center"),
                )
                .is_err()
        );
        assert!(
            service
                .set_raw(
                    &storage_key("popup_duration_millis"),
                    SettingScope::Application,
                    json!("4000"),
                )
                .is_err()
        );
        assert!(
            service
                .set_raw(
                    &storage_key("main_keymap_label"),
                    SettingScope::Application,
                    json!(1),
                )
                .is_err()
        );
        assert_eq!(persisted(cx, "popup_duration_millis"), json!(5000));
        assert_eq!(persisted(cx, "show_alternative_keymap"), json!(true));

        // 合法预置值 + discard 重载后读回。
        service
            .set_raw(
                &storage_key("show_action_descriptions"),
                SettingScope::Application,
                json!(true),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("popup_size"),
                SettingScope::Application,
                json!("small"),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("popup_duration_millis"),
                SettingScope::Application,
                json!(9000),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("popup_alignment"),
                SettingScope::Application,
                json!("top_right"),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("main_keymap_name"),
                SettingScope::Application,
                json!("Eclipse"),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("main_keymap_label"),
                SettingScope::Application,
                json!("Eclipse 标签"),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("show_alternative_keymap"),
                SettingScope::Application,
                json!(false),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("alternative_keymap_name"),
                SettingScope::Application,
                json!("Emacs"),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("alternative_keymap_label"),
                SettingScope::Application,
                json!("Alt 标签"),
            )
            .unwrap();
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("presentation-assistant", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.presentation_assistant_is_dirty(cx));
            assert_eq!(
                pages
                    .presentation_assistant_value("show_action_descriptions", cx)
                    .as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_size", cx)
                    .as_deref(),
                Some("small")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_alignment", cx)
                    .as_deref(),
                Some("top_right")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("main_keymap", cx)
                    .as_deref(),
                Some("Eclipse")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("show_alternative_keymap", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("alternative_keymap", cx)
                    .as_deref(),
                Some("Emacs")
            );
            assert_eq!(pages.presentation_assistant_menu_open(cx), None);
        }
        assert_eq!(input_value(&pages_entity, "duration", cx), "9");
        assert_eq!(input_value(&pages_entity, "main_label", cx), "Eclipse 标签");
        assert_eq!(
            input_value(&pages_entity, "alternative_label", cx),
            "Alt 标签"
        );

        // 未知枚举存储值读回回退默认；未知键位名回退各目录首项（主=Windows，附加=macOS），
        // 且未改选时不误写回默认值。
        write_raw_setting(cx, "popup_size", json!("gigantic"));
        write_raw_setting(cx, "popup_alignment", json!("centerish"));
        write_raw_setting(cx, "popup_duration_millis", json!("not-an-int"));
        service
            .set_raw(
                &storage_key("main_keymap_name"),
                SettingScope::Application,
                json!("UnknownKeymap"),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("alternative_keymap_name"),
                SettingScope::Application,
                json!("UnknownAltKeymap"),
            )
            .unwrap();
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("presentation-assistant", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.presentation_assistant_is_dirty(cx));
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_size", cx)
                    .as_deref(),
                Some("medium")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("popup_alignment", cx)
                    .as_deref(),
                Some("bottom_center")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("main_keymap", cx)
                    .as_deref(),
                Some("$default")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("alternative_keymap", cx)
                    .as_deref(),
                Some("Mac OS X 10.5+")
            );
            assert_eq!(
                pages
                    .presentation_assistant_value("show_action_descriptions", cx)
                    .as_deref(),
                Some("true")
            );
        }
        assert_eq!(input_value(&pages_entity, "duration", cx), "4");
        assert_eq!(input_value(&pages_entity, "main_label", cx), "Eclipse 标签");
        assert_eq!(
            input_value(&pages_entity, "alternative_label", cx),
            "Alt 标签"
        );

        // 只改持续时间并 Apply：未知键位/未知枚举原始存储值不被默认回退值覆盖。
        set_input(&pages_entity, "duration", "6", window, cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted(cx, "popup_duration_millis"), json!(6000));
        assert_eq!(persisted(cx, "main_keymap_name"), json!("UnknownKeymap"));
        assert_eq!(
            persisted(cx, "alternative_keymap_name"),
            json!("UnknownAltKeymap")
        );
        {
            let application = keyide_ui::api::host::host_application(cx).expect("应用");
            let service = application.settings_service();
            assert!(
                service.get_raw(&storage_key("popup_size")).is_err(),
                "未改选的未知枚举值不应被回退默认值覆盖"
            );
            assert!(
                service.get_raw(&storage_key("popup_alignment")).is_err(),
                "未改选的未知位置值不应被回退默认值覆盖"
            );
        }
        assert!(!pages_entity.read(cx).presentation_assistant_is_dirty(cx));
    })
    .unwrap();
}

#[gpui_kit::test]
fn presentation_assistant_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/presentation-assistant.png`（884×692，页面原点 272,85）。
    let (handle, view, _pages) = open_presentation_assistant_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("presentation-assistant")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-presentation-assistant-page")
            .expect("Presentation Assistant 页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |window: &Window, id: &'static str| rel_bounds(window, ox, oy, id);
        assert_eq!(
            rel(window, "settings-presentation-assistant-toggle"),
            (0., 0., 16., 16.)
        );
        assert_eq!(
            rel(window, "settings-presentation-assistant-popup-size"),
            (116., 29., 94., 28.)
        );
        assert_eq!(
            rel(window, "settings-presentation-assistant-duration"),
            (116., 69., 66., 28.)
        );
        let seconds = rel(window, "settings-presentation-assistant-seconds");
        assert_eq!((seconds.0, seconds.1, seconds.3), (189., 69., 28.));
        assert!(seconds.2 > 0.);
        assert_eq!(
            rel(window, "settings-presentation-assistant-position"),
            (116., 109., 131., 28.)
        );
        let header = rel(window, "settings-presentation-assistant-keymaps-header");
        assert_eq!((header.0, header.1, header.3), (24., 170., 16.));
        assert!(header.2 > 0.);
        assert_eq!(
            rel(window, "settings-presentation-assistant-keymaps-line"),
            (83., 178., 513., 1.)
        );
        assert_eq!(
            rel(window, "settings-presentation-assistant-main-keymap"),
            (86., 198., 121., 28.)
        );
        assert_eq!(
            rel(window, "settings-presentation-assistant-main-label"),
            (263., 199., 198., 28.)
        );
        assert_eq!(
            rel(window, "settings-presentation-assistant-additional"),
            (48., 245., 16., 16.)
        );
        assert_eq!(
            rel(window, "settings-presentation-assistant-alternative-keymap"),
            (140., 239., 121., 28.)
        );
        assert_eq!(
            rel(window, "settings-presentation-assistant-alternative-label"),
            (317., 240., 198., 28.)
        );
        assert!(
            window
                .try_find("settings-generic-page-presentation-assistant")
                .is_none()
        );

        // 默认附加键位禁用态盒子占位不变；点击 Additional 启用后盒子仍不变且菜单可开。
        window.click("settings-presentation-assistant-additional", cx);
        window.render_frame(cx);
        assert_eq!(
            rel(window, "settings-presentation-assistant-alternative-keymap"),
            (140., 239., 121., 28.)
        );
        assert_eq!(
            rel(window, "settings-presentation-assistant-alternative-label"),
            (317., 240., 198., 28.)
        );
        window.click("settings-presentation-assistant-alternative-keymap", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-presentation-assistant-alternative-keymap-menu")
                .is_some()
        );
    })
    .unwrap();
}
