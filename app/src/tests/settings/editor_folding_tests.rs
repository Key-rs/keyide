use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, IntoElement, Render, TestAppContext, Window, div, px,
    size,
};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::ui::SettingsView;

const YAML_LENGTH_ERROR: &str = "折叠长度限制必须为 1 到 2147483647 之间的整数";

/// 33 个布尔设置（32 个复选框 + 1 个下拉映射的 `hover`）的源码默认值（规格 §2.3）。
const BOOL_DEFAULTS: [(&str, bool); 33] = [
    ("show_folding_arrows", true),
    ("folding_outline_shown_only_on_hover", true),
    ("show_bottom_arrows", false),
    ("collapse_file_header", true),
    ("collapse_imports", true),
    ("collapse_doc_comments", false),
    ("collapse_methods", false),
    ("collapse_custom_folding_regions", false),
    ("collapse_one_line_methods", true),
    ("collapse_accessors", false),
    ("collapse_inner_classes", false),
    ("collapse_anonymous_classes", false),
    ("collapse_annotations", false),
    ("collapse_closures", true),
    ("collapse_constructor_generic_parameters", true),
    ("replace_var_with_inferred_type", false),
    ("collapse_i18n_messages", true),
    ("collapse_suppress_warnings", true),
    ("collapse_end_of_line_comments", false),
    ("collapse_multiline_comments", false),
    ("json_show_key_count", true),
    ("json_show_first_key", false),
    ("markdown_collapse_front_matter", true),
    ("markdown_collapse_links", true),
    ("markdown_collapse_tables", false),
    ("markdown_collapse_code_fences", false),
    ("markdown_collapse_table_of_contents", true),
    ("markdown_collapse_details", true),
    ("xml_collapse_tags", false),
    ("xml_collapse_html_style_attribute", true),
    ("xml_collapse_entities", true),
    ("xml_collapse_data_uri", true),
    ("yaml_use_abbreviation", true),
];

/// 32 个复选框元素 id；点击顺序把「显示底部箭头」放在「显示代码折叠箭头」之前，
/// 以便在顶部箭头仍勾选（底部箭头启用）时先翻转底部箭头。
const CHECKBOX_IDS: [&str; 32] = [
    "settings-editor-code-folding-show-bottom-arrows",
    "settings-editor-code-folding-collapse-file-header",
    "settings-editor-code-folding-collapse-imports",
    "settings-editor-code-folding-collapse-doc-comments",
    "settings-editor-code-folding-collapse-methods",
    "settings-editor-code-folding-collapse-custom-regions",
    "settings-editor-code-folding-collapse-one-line-methods",
    "settings-editor-code-folding-collapse-accessors",
    "settings-editor-code-folding-collapse-inner-classes",
    "settings-editor-code-folding-collapse-anonymous-classes",
    "settings-editor-code-folding-collapse-annotations",
    "settings-editor-code-folding-collapse-closures",
    "settings-editor-code-folding-collapse-generic-constructor-parameters",
    "settings-editor-code-folding-replace-var-inferred-type",
    "settings-editor-code-folding-collapse-i18n-messages",
    "settings-editor-code-folding-collapse-suppress-warnings",
    "settings-editor-code-folding-collapse-eol-comments",
    "settings-editor-code-folding-collapse-multiline-comments",
    "settings-editor-code-folding-json-show-key-count",
    "settings-editor-code-folding-json-show-first-key",
    "settings-editor-code-folding-markdown-collapse-front-matter",
    "settings-editor-code-folding-markdown-collapse-links",
    "settings-editor-code-folding-markdown-collapse-tables",
    "settings-editor-code-folding-markdown-collapse-code-fences",
    "settings-editor-code-folding-markdown-collapse-table-of-contents",
    "settings-editor-code-folding-markdown-collapse-details",
    "settings-editor-code-folding-xml-collapse-tags",
    "settings-editor-code-folding-xml-collapse-html-style-attribute",
    "settings-editor-code-folding-xml-collapse-entities",
    "settings-editor-code-folding-xml-collapse-data-uri",
    "settings-editor-code-folding-yaml-use-abbreviation",
    "settings-editor-code-folding-show-arrows",
];

const GENERAL_CHECKBOX_IDS: [&str; 5] = [
    "settings-editor-code-folding-collapse-file-header",
    "settings-editor-code-folding-collapse-imports",
    "settings-editor-code-folding-collapse-doc-comments",
    "settings-editor-code-folding-collapse-methods",
    "settings-editor-code-folding-collapse-custom-regions",
];

const JAVA_CHECKBOX_IDS: [&str; 12] = [
    "settings-editor-code-folding-collapse-one-line-methods",
    "settings-editor-code-folding-collapse-accessors",
    "settings-editor-code-folding-collapse-inner-classes",
    "settings-editor-code-folding-collapse-anonymous-classes",
    "settings-editor-code-folding-collapse-annotations",
    "settings-editor-code-folding-collapse-closures",
    "settings-editor-code-folding-collapse-generic-constructor-parameters",
    "settings-editor-code-folding-replace-var-inferred-type",
    "settings-editor-code-folding-collapse-i18n-messages",
    "settings-editor-code-folding-collapse-suppress-warnings",
    "settings-editor-code-folding-collapse-eol-comments",
    "settings-editor-code-folding-collapse-multiline-comments",
];

const JSON_CHECKBOX_IDS: [&str; 2] = [
    "settings-editor-code-folding-json-show-key-count",
    "settings-editor-code-folding-json-show-first-key",
];

const MARKDOWN_CHECKBOX_IDS: [&str; 6] = [
    "settings-editor-code-folding-markdown-collapse-front-matter",
    "settings-editor-code-folding-markdown-collapse-links",
    "settings-editor-code-folding-markdown-collapse-tables",
    "settings-editor-code-folding-markdown-collapse-code-fences",
    "settings-editor-code-folding-markdown-collapse-table-of-contents",
    "settings-editor-code-folding-markdown-collapse-details",
];

const XML_CHECKBOX_IDS: [&str; 4] = [
    "settings-editor-code-folding-xml-collapse-tags",
    "settings-editor-code-folding-xml-collapse-html-style-attribute",
    "settings-editor-code-folding-xml-collapse-entities",
    "settings-editor-code-folding-xml-collapse-data-uri",
];

struct Harness {
    view: Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_editor_folding_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (
    AnyWindowHandle,
    Entity<SettingsView>,
    Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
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
            view.select_page("editor.code.folding", true, cx)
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

fn open_editor_folding_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    Entity<SettingsView>,
    Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-editor-code-folding-{}-{tag}",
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
    add_editor_folding_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn storage_key(field: &str) -> String {
    format!("idea.settings.editor.code.folding.{field}")
}

fn persisted_explicit(cx: &mut gpui_kit::App, field: &str) -> Option<Value> {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw_in(&storage_key(field), SettingScope::Application)
        .unwrap_or(None)
}

fn set_input(
    pages: &Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    value: &str,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let input = pages
        .read(cx)
        .editor_folding_input(field, cx)
        .unwrap_or_else(|| panic!("缺少 editor.code.folding 输入框 {field}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

fn input_value(
    pages: &Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    cx: &gpui_kit::App,
) -> String {
    pages
        .read(cx)
        .editor_folding_input(field, cx)
        .map(|input| input.read(cx).value().to_string())
        .unwrap_or_default()
}

#[gpui_kit::test]
fn editor_folding_page_defaults_linkage_and_validation(cx: &mut TestAppContext) {
    // 高度放大到 1500 让全页 34 项（含折叠线下方各组）都在视口内可点击；
    // 页面宽度与壳布局不变，行为与 884×692 首屏一致。
    let (handle, view, pages_entity) = open_editor_folding_window(cx, 1040., 1500., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-editor-code-folding-page")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-generic-page-editor.code.folding")
                .is_none()
        );
        for id in CHECKBOX_IDS {
            assert!(window.try_find(id).is_some(), "缺少代码折叠页控件 {id}");
        }
        for id in [
            "settings-editor-code-folding-arrows-mode",
            "settings-editor-code-folding-yaml-length-limit",
            "settings-editor-code-folding-yaml-length-units",
        ] {
            assert!(window.try_find(id).is_some(), "缺少代码折叠页控件 {id}");
        }

        // 默认值：32 复选 + 下拉 + YAML 整数框，全部对齐 IDEA 源码默认。
        {
            let pages = pages_entity.read(cx);
            for (key, default) in BOOL_DEFAULTS {
                assert_eq!(
                    pages.editor_folding_value(key, cx).as_deref(),
                    Some(if default { "true" } else { "false" }),
                    "默认值不符: {key}"
                );
            }
            assert_eq!(
                pages.editor_folding_value("arrows_mode", cx).as_deref(),
                Some("on_hover")
            );
            assert_eq!(
                pages
                    .editor_folding_value("arrows_mode_label", cx)
                    .as_deref(),
                Some("鼠标悬停时")
            );
            assert_eq!(
                pages.editor_folding_value("yaml_units", cx).as_deref(),
                Some("字符")
            );
            assert_eq!(pages.editor_folding_value("open_menu", cx), None);
            assert!(!pages.editor_folding_is_dirty(cx));
        }
        assert_eq!(input_value(&pages_entity, "yaml_length_limit", cx), "20");

        // 顶部箭头取消：底部箭头禁用且点击无效，值保持 false；下拉不受影响。
        window.click("settings-editor-code-folding-show-arrows", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).editor_folding_is_dirty(cx));
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("show_folding_arrows", cx)
                .as_deref(),
            Some("false")
        );
        window.click("settings-editor-code-folding-show-bottom-arrows", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("show_bottom_arrows", cx)
                .as_deref(),
            Some("false")
        );

        // 下拉菜单顺序：始终 → 鼠标悬停时；打开菜单并选择「始终」。
        window.click("settings-editor-code-folding-arrows-mode", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_menu_open(cx)
                .as_deref(),
            Some("arrows_mode")
        );
        for id in [
            "settings-editor-code-folding-arrows-mode-menu",
            "settings-editor-code-folding-arrows-mode-item-always",
            "settings-editor-code-folding-arrows-mode-item-hover",
        ] {
            assert!(window.try_find(id).is_some(), "缺少下拉菜单节点 {id}");
        }
        window.click("settings-editor-code-folding-arrows-mode-item-always", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("arrows_mode", cx)
                .as_deref(),
            Some("always")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("arrows_mode_label", cx)
                .as_deref(),
            Some("始终")
        );
        assert_eq!(pages_entity.read(cx).editor_folding_menu_open(cx), None);

        // 点击遮罩关闭菜单且不改值。
        window.click("settings-editor-code-folding-arrows-mode", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-editor-code-folding-menu-backdrop")
                .is_some()
        );
        window.click("settings-editor-code-folding-menu-backdrop", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).editor_folding_menu_open(cx), None);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("arrows_mode", cx)
                .as_deref(),
            Some("always")
        );

        // 选回「鼠标悬停时」，再恢复顶部箭头 → 回到默认、不脏。
        window.click("settings-editor-code-folding-arrows-mode", cx);
        window.render_frame(cx);
        window.click("settings-editor-code-folding-arrows-mode-item-hover", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("arrows_mode", cx)
                .as_deref(),
            Some("on_hover")
        );
        window.click("settings-editor-code-folding-show-arrows", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).editor_folding_is_dirty(cx));

        // 底部箭头：勾选后取消顶部箭头 → 底部箭头禁用但值保留；重新勾选顶部箭头后恢复可用。
        window.click("settings-editor-code-folding-show-bottom-arrows", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("show_bottom_arrows", cx)
                .as_deref(),
            Some("true")
        );
        assert!(pages_entity.read(cx).editor_folding_is_dirty(cx));
        window.click("settings-editor-code-folding-show-arrows", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("show_bottom_arrows", cx)
                .as_deref(),
            Some("true")
        );
        window.click("settings-editor-code-folding-show-bottom-arrows", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("show_bottom_arrows", cx)
                .as_deref(),
            Some("true")
        );
        window.click("settings-editor-code-folding-show-arrows", cx);
        window.render_frame(cx);
        window.click("settings-editor-code-folding-show-bottom-arrows", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).editor_folding_is_dirty(cx));

        // YAML 复选联动：取消勾选后整数框禁用，点击/输入不改变草稿值；重新勾选恢复启用。
        window.click("settings-editor-code-folding-yaml-use-abbreviation", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("yaml_use_abbreviation", cx)
                .as_deref(),
            Some("false")
        );
        assert!(pages_entity.read(cx).editor_folding_is_dirty(cx));
        window.click("settings-editor-code-folding-yaml-length-limit", cx);
        window.render_frame(cx);
        assert_eq!(input_value(&pages_entity, "yaml_length_limit", cx), "20");
        window.click("settings-editor-code-folding-yaml-use-abbreviation", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).editor_folding_is_dirty(cx));

        // YAML 整数校验：非整数 / 0 / 越界均阻止 Apply、定位到本页并保留草稿。
        set_input(&pages_entity, "yaml_length_limit", "abc", window, cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).editor_folding_is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some(YAML_LENGTH_ERROR.to_string()));
        assert_eq!(view.read(cx).error_page(), Some("editor.code.folding"));
        assert!(pages_entity.read(cx).editor_folding_is_dirty(cx));
        assert_eq!(
            persisted_explicit(cx, "yaml_abbreviation_length_limit"),
            None
        );

        for invalid in ["0", "2147483648"] {
            set_input(&pages_entity, "yaml_length_limit", invalid, window, cx);
            window.render_frame(cx);
            window.click("settings-apply", cx);
            window.render_frame(cx);
            assert_eq!(view_message(window), Some(YAML_LENGTH_ERROR.to_string()));
            assert_eq!(view.read(cx).error_page(), Some("editor.code.folding"));
            assert!(pages_entity.read(cx).editor_folding_is_dirty(cx));
            assert_eq!(
                persisted_explicit(cx, "yaml_abbreviation_length_limit"),
                None
            );
        }

        // 改为合法值 32 后 Apply 成功并落盘。
        set_input(&pages_entity, "yaml_length_limit", "32", window, cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(view.read(cx).error_page(), None);
        assert!(!pages_entity.read(cx).editor_folding_is_dirty(cx));
        assert_eq!(
            persisted_explicit(cx, "yaml_abbreviation_length_limit"),
            Some(json!(32))
        );
        assert_eq!(input_value(&pages_entity, "yaml_length_limit", cx), "32");
    })
    .unwrap();
}

#[gpui_kit::test]
fn editor_folding_page_apply_persist_discard_reopen_and_schema(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_editor_folding_window(cx, 1040., 1500., "persist");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        // 先把 YAML 整数框改为 32（此时复选仍勾选、输入框启用），再翻转全部 32 个复选框，
        // 最后把下拉改为「始终」：全部 34 个键都偏离默认值。
        set_input(&pages_entity, "yaml_length_limit", "32", window, cx);
        window.render_frame(cx);
        for id in CHECKBOX_IDS {
            window.click(id, cx);
            window.render_frame(cx);
        }
        window.click("settings-editor-code-folding-arrows-mode", cx);
        window.render_frame(cx);
        window.click("settings-editor-code-folding-arrows-mode-item-always", cx);
        window.render_frame(cx);

        assert!(pages_entity.read(cx).editor_folding_is_dirty(cx));
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("arrows_mode", cx)
                .as_deref(),
            Some("always")
        );
        assert_eq!(persisted_explicit(cx, "collapse_imports"), None);

        // Apply：全部 34 个变化键写入 Application 作用域。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(view.read(cx).error_page(), None);
        assert!(!pages_entity.read(cx).editor_folding_is_dirty(cx));
        for (key, default) in BOOL_DEFAULTS {
            let expected = !default;
            assert_eq!(
                persisted_explicit(cx, key),
                Some(json!(expected)),
                "持久化布尔键不符: {key}"
            );
            assert_eq!(
                pages_entity
                    .read(cx)
                    .editor_folding_value(key, cx)
                    .as_deref(),
                Some(if expected { "true" } else { "false" }),
                "应用后草稿值不符: {key}"
            );
        }
        assert_eq!(
            persisted_explicit(cx, "yaml_abbreviation_length_limit"),
            Some(json!(32))
        );
        assert_eq!(input_value(&pages_entity, "yaml_length_limit", cx), "32");
        {
            let application = keyide_ui::api::host::host_application(cx).expect("应用");
            let service = application.settings_service();
            assert_eq!(
                service
                    .get_raw_in(&storage_key("collapse_imports"), SettingScope::Project)
                    .unwrap_or(None),
                None
            );
            assert_eq!(
                service
                    .get_raw_in(
                        &storage_key("yaml_abbreviation_length_limit"),
                        SettingScope::Project
                    )
                    .unwrap_or(None),
                None
            );
        }

        // 修改后放弃草稿：恢复上次 Apply 的值且关闭菜单。
        window.click("settings-editor-code-folding-collapse-file-header", cx);
        window.render_frame(cx);
        window.click("settings-editor-code-folding-arrows-mode", cx);
        window.render_frame(cx);
        window.click("settings-editor-code-folding-arrows-mode-item-hover", cx);
        window.render_frame(cx);
        window.click("settings-editor-code-folding-yaml-use-abbreviation", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "yaml_length_limit", "99", window, cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).editor_folding_is_dirty(cx));
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("arrows_mode", cx)
                .as_deref(),
            Some("on_hover")
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_folding_value("yaml_use_abbreviation", cx)
                .as_deref(),
            Some("true")
        );
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.code.folding", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.editor_folding_is_dirty(cx));
            assert_eq!(
                pages.editor_folding_value("arrows_mode", cx).as_deref(),
                Some("always")
            );
            assert_eq!(
                pages
                    .editor_folding_value("collapse_file_header", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .editor_folding_value("yaml_use_abbreviation", cx)
                    .as_deref(),
                Some("false")
            );
            assert_eq!(pages.editor_folding_value("open_menu", cx), None);
        }
        assert_eq!(input_value(&pages_entity, "yaml_length_limit", cx), "32");

        // schema 严格按类型/范围校验：非法写入被 set_raw 拒绝且不改已有值。
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        for (key, _) in BOOL_DEFAULTS {
            assert!(
                service
                    .set_raw(&storage_key(key), SettingScope::Application, json!("true"))
                    .is_err(),
                "布尔键应拒绝字符串: {key}"
            );
            assert!(
                service
                    .set_raw(&storage_key(key), SettingScope::Application, json!(1))
                    .is_err(),
                "布尔键应拒绝整数: {key}"
            );
        }
        for invalid in [
            json!(0),
            json!(2_147_483_648i64),
            json!("20"),
            json!(20.5),
            json!(-1),
            json!(true),
        ] {
            assert!(
                service
                    .set_raw(
                        &storage_key("yaml_abbreviation_length_limit"),
                        SettingScope::Application,
                        invalid.clone(),
                    )
                    .is_err(),
                "YAML 长度限制应拒绝: {invalid}"
            );
        }
        assert_eq!(
            persisted_explicit(cx, "yaml_abbreviation_length_limit"),
            Some(json!(32))
        );
        assert_eq!(
            persisted_explicit(cx, "collapse_imports"),
            Some(json!(false))
        );
        // 合法边界值与布尔写入成功。
        service
            .set_raw(
                &storage_key("yaml_abbreviation_length_limit"),
                SettingScope::Application,
                json!(1),
            )
            .unwrap();
        assert_eq!(
            persisted_explicit(cx, "yaml_abbreviation_length_limit"),
            Some(json!(1))
        );
        service
            .set_raw(
                &storage_key("yaml_abbreviation_length_limit"),
                SettingScope::Application,
                json!(2_147_483_647i64),
            )
            .unwrap();
        assert_eq!(
            persisted_explicit(cx, "yaml_abbreviation_length_limit"),
            Some(json!(2_147_483_647i64))
        );
        service
            .set_raw(
                &storage_key("yaml_abbreviation_length_limit"),
                SettingScope::Application,
                json!(32),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("collapse_imports"),
                SettingScope::Application,
                json!(true),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("collapse_imports"),
                SettingScope::Application,
                json!(false),
            )
            .unwrap();
        assert_eq!(
            persisted_explicit(cx, "collapse_imports"),
            Some(json!(false))
        );
    })
    .unwrap();

    // 重开窗口读回持久化值（含禁用联动状态）。
    let (handle2, _view2, pages2) = add_editor_folding_window(cx, 1040., 1500.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(!pages.editor_folding_is_dirty(cx));
            for (key, default) in BOOL_DEFAULTS {
                let expected = !default;
                assert_eq!(
                    pages.editor_folding_value(key, cx).as_deref(),
                    Some(if expected { "true" } else { "false" }),
                    "重开读回不符: {key}"
                );
            }
            assert_eq!(
                pages.editor_folding_value("arrows_mode", cx).as_deref(),
                Some("always")
            );
            assert_eq!(
                pages
                    .editor_folding_value("arrows_mode_label", cx)
                    .as_deref(),
                Some("始终")
            );
            assert_eq!(
                pages.editor_folding_value("yaml_units", cx).as_deref(),
                Some("字符")
            );
        }
        assert_eq!(input_value(&pages2, "yaml_length_limit", cx), "32");
        // show_folding_arrows 持久化为 false → 底部箭头禁用，点击不改变值且不进入脏态。
        window.click("settings-editor-code-folding-show-bottom-arrows", cx);
        window.render_frame(cx);
        assert_eq!(
            pages2
                .read(cx)
                .editor_folding_value("show_bottom_arrows", cx)
                .as_deref(),
            Some("true")
        );
        assert!(!pages2.read(cx).editor_folding_is_dirty(cx));
    })
    .unwrap();
}

#[gpui_kit::test]
fn editor_folding_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/editor.code.folding.png`（客户区 884×692）实测：
    // 页面原点 (272,85)、内容宽 582；窗口高度放大到 1500 以保证折叠线下方各行同样完成绘制
    // 与登记，宽度/壳内边距不变，页面原点与页内相对坐标不受窗口高度影响。
    let (handle, view, _pages) = open_editor_folding_window(cx, 884., 1500., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("editor.code.folding")
        }),
        Some(582.)
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-editor-code-folding-page")
            .expect("代码折叠页")
            .bounds();
        let origin_x = f32::from(page.origin.x);
        let origin_y = f32::from(page.origin.y);
        assert_eq!((origin_x, origin_y), (272., 85.));
        assert_eq!(f32::from(page.size.width), 582.0);
        let page_height = f32::from(page.size.height);
        assert!(
            (1200.0..1500.0).contains(&page_height),
            "页面应为自然高度（参考反推 1300±60），实际 {page_height}"
        );
        let rel = |id: &'static str| {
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
        };

        // 顶部控件：复选框 (0,6)、下拉 (183,0) 143×28、缩进底部箭头 (24,40)。
        assert_eq!(
            rel("settings-editor-code-folding-show-arrows"),
            (0., 6., 16., 16.)
        );
        assert_eq!(
            rel("settings-editor-code-folding-arrows-mode"),
            (183., 0., 143., 28.)
        );
        assert_eq!(
            rel("settings-editor-code-folding-show-bottom-arrows"),
            (24., 40., 16., 16.)
        );
        let fold_label = rel("settings-editor-code-folding-fold-label");
        assert_eq!((fold_label.0, fold_label.1, fold_label.3), (0., 90., 16.));

        // 分组标题（x24）与分隔线（y=标题行+8，右缘 582）。
        for (title_id, line_id, title_y, line_y) in [
            (
                "settings-editor-code-folding-group-general-title",
                "settings-editor-code-folding-group-general-line",
                119.,
                127.,
            ),
            (
                "settings-editor-code-folding-group-java-title",
                "settings-editor-code-folding-group-java-line",
                313.,
                321.,
            ),
            (
                "settings-editor-code-folding-group-json-title",
                "settings-editor-code-folding-group-json-line",
                710.,
                718.,
            ),
            (
                "settings-editor-code-folding-group-markdown-title",
                "settings-editor-code-folding-group-markdown-line",
                817.,
                825.,
            ),
            (
                "settings-editor-code-folding-group-xml-title",
                "settings-editor-code-folding-group-xml-line",
                1040.,
                1048.,
            ),
            (
                "settings-editor-code-folding-group-yaml-title",
                "settings-editor-code-folding-group-yaml-line",
                1205.,
                1213.,
            ),
        ] {
            let title = rel(title_id);
            assert_eq!(
                (title.0, title.1, title.3),
                (24., title_y, 16.),
                "分组标题几何不符: {title_id}"
            );
            let line = rel(line_id);
            assert_eq!(
                (line.1, line.3),
                (line_y, 1.),
                "分组分隔线 y/高不符: {line_id}"
            );
            assert!(
                (line.0 + line.2 - 582.).abs() < 0.5,
                "分组分隔线右缘应为 582: {line_id} 实际 {}",
                line.0 + line.2
            );
        }

        // 行槽高 28、行距 29（行间 1px）；复选框在行槽内 top +6。
        assert_eq!(
            rel("settings-editor-code-folding-row-collapse-file-header"),
            (0., 141., 582., 28.)
        );
        assert_eq!(
            rel("settings-editor-code-folding-row-collapse-imports"),
            (0., 170., 582., 28.)
        );
        for (index, id) in GENERAL_CHECKBOX_IDS.into_iter().enumerate() {
            assert_eq!(
                rel(id),
                (48., 147. + 29. * index as f32, 16., 16.),
                "General 行 {} 复选框几何不符",
                index + 1
            );
        }
        assert_eq!(
            rel("settings-editor-code-folding-row-collapse-one-line-methods"),
            (0., 335., 582., 28.)
        );
        assert_eq!(
            rel("settings-editor-code-folding-row-collapse-accessors"),
            (0., 364., 582., 28.)
        );
        for (index, id) in JAVA_CHECKBOX_IDS.into_iter().enumerate() {
            assert_eq!(
                rel(id),
                (48., 341. + 29. * index as f32, 16., 16.),
                "Java 行 {} 复选框几何不符",
                index + 1
            );
        }
        for (index, id) in JSON_CHECKBOX_IDS.into_iter().enumerate() {
            assert_eq!(
                rel(id),
                (48., 738. + 29. * index as f32, 16., 16.),
                "JSON 行 {} 复选框几何不符",
                index + 1
            );
        }
        for (index, id) in MARKDOWN_CHECKBOX_IDS.into_iter().enumerate() {
            assert_eq!(
                rel(id),
                (48., 845. + 29. * index as f32, 16., 16.),
                "Markdown 行 {} 复选框几何不符",
                index + 1
            );
        }
        for (index, id) in XML_CHECKBOX_IDS.into_iter().enumerate() {
            assert_eq!(
                rel(id),
                (48., 1068. + 29. * index as f32, 16., 16.),
                "XML 行 {} 复选框几何不符",
                index + 1
            );
        }

        // YAML 行：复选框 (48,1233)、整数框 64×28、单位标签同行。
        assert_eq!(
            rel("settings-editor-code-folding-row-yaml-use-abbreviation"),
            (0., 1227., 582., 28.)
        );
        assert_eq!(
            rel("settings-editor-code-folding-yaml-use-abbreviation"),
            (48., 1233., 16., 16.)
        );
        let yaml_limit = rel("settings-editor-code-folding-yaml-length-limit");
        assert_eq!(
            (yaml_limit.1, yaml_limit.2, yaml_limit.3),
            (1227., 64., 28.)
        );
        assert!(yaml_limit.0 > 72.);
        let yaml_units = rel("settings-editor-code-folding-yaml-length-units");
        assert_eq!((yaml_units.1, yaml_units.3), (1227., 28.));
        assert!(yaml_units.0 > yaml_limit.0 + yaml_limit.2);
    })
    .unwrap();
}
