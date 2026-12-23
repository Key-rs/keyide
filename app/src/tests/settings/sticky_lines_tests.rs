//! `editor.general.sticky-lines`（粘性行）页行为/持久化/校验/几何测试。
//!
//! 规格依据：`.scratch/specs/editor-general-sticky-lines.md` 与本机参考截图
//! `.scratch/idea-ref/settings/editor.general.sticky-lines.png`（884×692，页面原点 (272,85)，
//! 页面 596×540，Islands Dark）。
//!
//! 测试覆盖：
//! 1. 默认值（Show=true、max=5、真实 `LanguageRegistry` 过滤排序后的 C/C++/Markdown/Rust 全选）、
//!    控件存在、Show 禁用联动、语言草稿与 `Manage colors` 导航 `editor.colors`（含 BHV-06 脏页
//!    离开确认）；
//! 2. 最大行数校验（0/21/-1 越界与空/非整数/带空格/小数非法阻断并保留草稿、1/20 合法）、
//!    Application raw key Apply 持久化/放弃/重开读回/schema 拒绝非法类型、语言 map 缺省 true/
//!    显式 true/未知 id 保留、损坏持久值回退默认；
//! 3. 页面与控件几何（页面原点/尺寸、Show 复选框与标签、最大行数标签/输入框、语言标签/2 行
//!    列优先网格/行距 29/列距 60/标签偏移 24、链接 y=164）与禁用态几何稳定性。

use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::language::LanguageRegistry;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::ui::SettingsView;

const PAGE_ID: &str = "editor.general.sticky-lines";

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_sticky_lines_window(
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
        view.update(cx, |view, cx| view.select_page(PAGE_ID, true, cx));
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

fn open_sticky_lines_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    std::path::PathBuf,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-sticky-lines-{}-{tag}",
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
    let (handle, view, pages) = add_sticky_lines_window(cx, width, height);
    (handle, view, pages, base)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn storage_key(field: &str) -> String {
    format!("idea.settings.editor.sticky-lines.{field}")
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

fn set_max_input(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    value: &str,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let input = pages
        .read(cx)
        .sticky_lines_input("max_lines", cx)
        .expect("最大行数输入框");
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

fn max_input_value(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    cx: &gpui_kit::App,
) -> String {
    pages
        .read(cx)
        .sticky_lines_input("max_lines", cx)
        .map(|input| input.read(cx).value().to_string())
        .unwrap_or_default()
}

fn rel_bounds(window: &Window, origin_x: f32, origin_y: f32, id: &str) -> (f32, f32, f32, f32) {
    let b = window
        .try_find(id.to_string())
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
fn sticky_lines_page_controls_linkage_languages_and_manage_colors(cx: &mut TestAppContext) {
    let (handle, view, pages_entity, base) = open_sticky_lines_window(cx, 1040., 800., "behavior");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller().borrow().page_content_width(PAGE_ID)
        }),
        None
    );

    // 真实 LanguageRegistry：默认产品 8 项语言，页面只展示带语法能力（syntax_language）的 4 项。
    let (registry_names, registry_total) = {
        let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).expect("应用"));
        let registry = application
            .services()
            .get::<LanguageRegistry>()
            .expect("LanguageRegistry");
        let descriptors = registry.descriptors();
        let names: std::collections::BTreeSet<String> = descriptors
            .iter()
            .filter(|descriptor| descriptor.syntax_language.is_some())
            .map(|descriptor| descriptor.name.clone())
            .collect();
        (names, descriptors.len())
    };
    assert!(
        registry_total > 4,
        "产品语言注册表应含无语法能力的语言（JSON/TOML/Plain Text/Shell），页面需过滤"
    );

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-sticky-lines-page").is_some());
        for id in [
            "settings-sticky-lines-show",
            "settings-sticky-lines-show-label",
            "settings-sticky-lines-max-label",
            "settings-sticky-lines-max-input",
            "settings-sticky-lines-languages-label",
            "settings-sticky-lines-languages",
            "settings-sticky-lines-lang-c",
            "settings-sticky-lines-lang-c-label",
            "settings-sticky-lines-lang-cpp",
            "settings-sticky-lines-lang-cpp-label",
            "settings-sticky-lines-lang-markdown",
            "settings-sticky-lines-lang-markdown-label",
            "settings-sticky-lines-lang-rust",
            "settings-sticky-lines-lang-rust-label",
            "settings-sticky-lines-manage-colors",
        ] {
            assert!(window.try_find(id).is_some(), "缺少粘性行页控件 {id}");
        }
        assert!(
            window
                .try_find("settings-generic-page-editor.general.sticky-lines")
                .is_none()
        );
        // 不硬编码参考截图 7 项语言，也不显示被过滤的无语法能力语言。
        for slug in [
            "html", "java", "json", "xhtml", "xml", "yaml", "toml", "text", "shell",
        ] {
            assert!(
                window
                    .try_find(format!("settings-sticky-lines-lang-{slug}"))
                    .is_none(),
                "不应出现未注册/被过滤语言 {slug}"
            );
        }

        // 默认值：Show=true、max=5、真实语言列表（C/C++/Markdown/Rust）全选、无 dirty。
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.sticky_lines_value("show_sticky_lines", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.sticky_lines_value("max_lines", cx).as_deref(),
                Some("5")
            );
            assert_eq!(
                pages.sticky_lines_languages(cx),
                vec![
                    "C".to_string(),
                    "C++".to_string(),
                    "Markdown".to_string(),
                    "Rust".to_string()
                ]
            );
            for name in pages.sticky_lines_languages(cx) {
                assert!(
                    registry_names.contains(&name),
                    "语言 {name} 必须来自真实 LanguageRegistry"
                );
            }
            for id in ["c", "cpp", "markdown", "rust"] {
                assert_eq!(
                    pages
                        .sticky_lines_value(&format!("language:{id}"), cx)
                        .as_deref(),
                    Some("true"),
                    "默认语言 {id} 应勾选"
                );
            }
            assert_eq!(pages.sticky_lines_value("language:html", cx), None);
            assert!(!pages.sticky_lines_is_dirty(cx));
        }
        assert_eq!(max_input_value(&pages_entity, cx), "5");
        assert_eq!(
            window.find("settings-sticky-lines-show").label(),
            Some("已勾选")
        );
        for id in ["c", "cpp", "markdown", "rust"] {
            assert_eq!(
                window
                    .find(format!("settings-sticky-lines-lang-{id}"))
                    .label(),
                Some("已勾选")
            );
        }
        assert_eq!(
            window.find("settings-sticky-lines-show-label").label(),
            Some("滚动时显示粘性行")
        );
        assert_eq!(
            window.find("settings-sticky-lines-languages-label").label(),
            Some("语言:")
        );
        assert_eq!(
            window.find("settings-sticky-lines-manage-colors").label(),
            Some("管理颜色")
        );

        // 取消 Show：进入 dirty，缩进区禁用；点击输入框/语言不改变草稿，管理颜色仍可用。
        window.click("settings-sticky-lines-show", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("settings-sticky-lines-show").label(),
            Some("未勾选")
        );
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.sticky_lines_value("show_sticky_lines", cx).as_deref(),
                Some("false")
            );
            assert!(pages.sticky_lines_is_dirty(cx));
        }
        window.click("settings-sticky-lines-max-input", cx);
        window.input("9", cx);
        window.click("settings-sticky-lines-lang-markdown", cx);
        window.render_frame(cx);
        assert_eq!(max_input_value(&pages_entity, cx), "5");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.sticky_lines_value("language:markdown", cx).as_deref(),
                Some("true")
            );
        }
        assert!(
            window
                .try_find("settings-sticky-lines-manage-colors")
                .is_some()
        );

        // 重新勾选 Show：草稿保留，未改其他控件时 dirty 归零；恢复交互后语言可切换。
        window.click("settings-sticky-lines-show", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.sticky_lines_value("show_sticky_lines", cx).as_deref(),
                Some("true")
            );
            assert!(!pages.sticky_lines_is_dirty(cx));
        }
        assert_eq!(
            window.find("settings-sticky-lines-show").label(),
            Some("已勾选")
        );
        window.click("settings-sticky-lines-lang-markdown", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .sticky_lines_value("language:markdown", cx)
                .as_deref(),
            Some("false")
        );
        assert!(pages_entity.read(cx).sticky_lines_is_dirty(cx));
        window.click("settings-sticky-lines-lang-markdown", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).sticky_lines_is_dirty(cx));

        // 干净态点击管理颜色 → 延迟导航到 editor.colors。
        window.click("settings-sticky-lines-manage-colors", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "editor.colors");

        // 回到粘性行页；脏态点击管理颜色进入 BHV-06 离开确认而非丢草稿。
        view.update(cx, |view, cx| view.select_page(PAGE_ID, true, cx));
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), PAGE_ID);
        window.click("settings-sticky-lines-show", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).sticky_lines_is_dirty(cx));
        window.click("settings-sticky-lines-manage-colors", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), PAGE_ID);
        assert_eq!(view.read(cx).pending_switch_target(), Some("editor.colors"));
        assert!(pages_entity.read(cx).sticky_lines_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.resolve_pending_switch(false, window, cx);
        });
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), PAGE_ID);
        assert!(pages_entity.read(cx).sticky_lines_is_dirty(cx));
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn sticky_lines_validation_apply_persist_discard_reopen_and_schema(cx: &mut TestAppContext) {
    let (handle, view, pages_entity, base) = open_sticky_lines_window(cx, 1040., 800., "apply");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        // 默认 {} 语言映射：勾选再勾回不脏；无变化 Apply 不写任何 raw key。
        window.click("settings-sticky-lines-lang-markdown", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).sticky_lines_is_dirty(cx));
        window.click("settings-sticky-lines-lang-markdown", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).sticky_lines_is_dirty(cx));
        // 干净态 Apply 按钮禁用（真实设置壳语义），不触发消息也不写任何键。
        assert_eq!(persisted_explicit(cx, "show_sticky_lines"), None);
        assert_eq!(persisted_explicit(cx, "max_lines"), None);
        assert_eq!(persisted_explicit(cx, "language_sticky_lines"), None);

        // 非法最大行数：Apply 阻断、显示页面级错误、保留草稿且不写任何键。
        for (text, expected_error) in [
            ("0", "请输入 1 到 20 的数字"),
            ("21", "请输入 1 到 20 的数字"),
            ("-1", "请输入 1 到 20 的数字"),
            ("", "请输入数字"),
            ("abc", "请输入数字"),
            (" 5", "请输入数字"),
            ("1.5", "请输入数字"),
        ] {
            set_max_input(&pages_entity, text, window, cx);
            window.render_frame(cx);
            assert!(
                pages_entity.read(cx).sticky_lines_is_dirty(cx),
                "输入 {text:?} 应为脏"
            );
            window.click("settings-apply", cx);
            window.render_frame(cx);
            assert_eq!(
                view_message(window),
                Some(expected_error.to_string()),
                "输入 {text:?}"
            );
            assert_eq!(view.read(cx).error_page(), Some(PAGE_ID));
            assert_eq!(max_input_value(&pages_entity, cx), text, "非法草稿应保留");
            assert_eq!(persisted_explicit(cx, "max_lines"), None);
            assert_eq!(persisted_explicit(cx, "show_sticky_lines"), None);
            assert_eq!(persisted_explicit(cx, "language_sticky_lines"), None);
            assert!(pages_entity.read(cx).sticky_lines_is_dirty(cx));
        }

        // 边界合法值 1 / 20：Apply 成功持久化并清脏。
        for value in ["1", "20"] {
            let expected = value.parse::<i64>().expect("整数字面量");
            set_max_input(&pages_entity, value, window, cx);
            window.render_frame(cx);
            window.click("settings-apply", cx);
            window.render_frame(cx);
            assert_eq!(view_message(window), Some("设置已应用".to_string()));
            assert_eq!(view.read(cx).error_page(), None);
            assert_eq!(persisted(cx, "max_lines"), json!(expected));
            assert_eq!(persisted_explicit(cx, "max_lines"), Some(json!(expected)));
            assert!(!pages_entity.read(cx).sticky_lines_is_dirty(cx));
            assert_eq!(max_input_value(&pages_entity, cx), value);
        }

        // 禁用块草稿仍参与 dirty/Apply（对齐源码 applyIfEnabled 默认 false）：
        // 取消 markdown、改 max=7、再取消 Show 后 Apply，三项均落盘。
        window.click("settings-sticky-lines-lang-markdown", cx);
        window.render_frame(cx);
        set_max_input(&pages_entity, "7", window, cx);
        window.render_frame(cx);
        window.click("settings-sticky-lines-show", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).sticky_lines_is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).sticky_lines_is_dirty(cx));
        assert_eq!(persisted(cx, "show_sticky_lines"), json!(false));
        assert_eq!(
            persisted_explicit(cx, "show_sticky_lines"),
            Some(json!(false))
        );
        assert_eq!(persisted(cx, "max_lines"), json!(7));
        assert_eq!(
            persisted(cx, "language_sticky_lines"),
            json!({"markdown": false})
        );
    })
    .unwrap();

    // 重开窗口读回持久化值（Show 未选、max=7、markdown 未选）。
    let (handle2, view2, pages2) = add_sticky_lines_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(!pages.sticky_lines_is_dirty(cx));
            assert_eq!(
                pages.sticky_lines_value("show_sticky_lines", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.sticky_lines_value("max_lines", cx).as_deref(),
                Some("7")
            );
            assert_eq!(
                pages.sticky_lines_value("language:markdown", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.sticky_lines_value("language:c", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.sticky_lines_value("language:cpp", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.sticky_lines_value("language:rust", cx).as_deref(),
                Some("true")
            );
        }
        assert_eq!(max_input_value(&pages2, cx), "7");
        assert_eq!(
            window.find("settings-sticky-lines-show").label(),
            Some("未勾选")
        );
        assert_eq!(
            window.find("settings-sticky-lines-lang-markdown").label(),
            Some("未勾选")
        );
        assert_eq!(
            window.find("settings-sticky-lines-lang-c").label(),
            Some("已勾选")
        );

        // 禁用态点击/输入不改草稿。
        window.click("settings-sticky-lines-max-input", cx);
        window.input("9", cx);
        window.click("settings-sticky-lines-lang-c", cx);
        window.render_frame(cx);
        assert_eq!(max_input_value(&pages2, cx), "7");
        assert_eq!(
            pages2
                .read(cx)
                .sticky_lines_value("language:c", cx)
                .as_deref(),
            Some("true")
        );

        // 修改后放弃：恢复持久值、清脏、恢复禁用联动。
        window.click("settings-sticky-lines-show", cx);
        window.render_frame(cx);
        window.click("settings-sticky-lines-lang-markdown", cx);
        window.render_frame(cx);
        set_max_input(&pages2, "9", window, cx);
        window.render_frame(cx);
        assert!(pages2.read(cx).sticky_lines_is_dirty(cx));
        view2.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(!pages.sticky_lines_is_dirty(cx));
            assert_eq!(
                pages.sticky_lines_value("show_sticky_lines", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.sticky_lines_value("max_lines", cx).as_deref(),
                Some("7")
            );
            assert_eq!(
                pages.sticky_lines_value("language:markdown", cx).as_deref(),
                Some("false")
            );
        }
        assert_eq!(max_input_value(&pages2, cx), "7");

        // schema 严格校验类型/范围；非法写入被拒绝且不改已有值。
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        for value in [json!(1), json!("true"), json!(null), json!([])] {
            assert!(
                service
                    .set_raw(
                        &storage_key("show_sticky_lines"),
                        SettingScope::Application,
                        value.clone(),
                    )
                    .is_err(),
                "show_sticky_lines 应拒绝 {value}"
            );
        }
        for value in [
            json!("5"),
            json!(0),
            json!(21),
            json!(5.5),
            json!(true),
            json!(null),
        ] {
            assert!(
                service
                    .set_raw(
                        &storage_key("max_lines"),
                        SettingScope::Application,
                        value.clone(),
                    )
                    .is_err(),
                "max_lines 应拒绝 {value}"
            );
        }
        for value in [
            json!(["rust"]),
            json!("rust"),
            json!({"rust": "false"}),
            json!({"rust": 1}),
            json!(null),
        ] {
            assert!(
                service
                    .set_raw(
                        &storage_key("language_sticky_lines"),
                        SettingScope::Application,
                        value.clone(),
                    )
                    .is_err(),
                "language_sticky_lines 应拒绝 {value}"
            );
        }
        assert_eq!(persisted(cx, "show_sticky_lines"), json!(false));
        assert_eq!(persisted(cx, "max_lines"), json!(7));
        assert!(
            service
                .set_raw(
                    &storage_key("max_lines"),
                    SettingScope::Application,
                    json!(1),
                )
                .is_ok()
        );
        assert!(
            service
                .set_raw(
                    &storage_key("max_lines"),
                    SettingScope::Application,
                    json!(20),
                )
                .is_ok()
        );
        assert!(
            service
                .set_raw(
                    &storage_key("language_sticky_lines"),
                    SettingScope::Application,
                    json!({"rust": false}),
                )
                .is_ok()
        );

        // 未知语言 id 保留；页面不显示未知语言；把 rust false→true 写显式 true。
        service
            .set_raw(
                &storage_key("show_sticky_lines"),
                SettingScope::Application,
                json!(true),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("max_lines"),
                SettingScope::Application,
                json!(20),
            )
            .unwrap();
        service
            .set_raw(
                &storage_key("language_sticky_lines"),
                SettingScope::Application,
                json!({"rust": false, "python": false, "c": true}),
            )
            .unwrap();
        view2.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert_eq!(
                pages.sticky_lines_value("show_sticky_lines", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.sticky_lines_value("max_lines", cx).as_deref(),
                Some("20")
            );
            assert_eq!(
                pages.sticky_lines_value("language:rust", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.sticky_lines_value("language:c", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.sticky_lines_value("language:markdown", cx).as_deref(),
                Some("true")
            );
            assert_eq!(pages.sticky_lines_value("language:python", cx), None);
            assert!(!pages.sticky_lines_is_dirty(cx));
        }
        assert_eq!(max_input_value(&pages2, cx), "20");
        assert!(
            window
                .try_find("settings-sticky-lines-lang-python")
                .is_none()
        );
        window.click("settings-sticky-lines-lang-rust", cx);
        window.render_frame(cx);
        assert!(pages2.read(cx).sticky_lines_is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted(cx, "language_sticky_lines"),
            json!({"rust": true, "python": false, "c": true})
        );
        assert!(!pages2.read(cx).sticky_lines_is_dirty(cx));
        assert_eq!(
            pages2
                .read(cx)
                .sticky_lines_value("language:rust", cx)
                .as_deref(),
            Some("true")
        );

        // 取消显示语言 c 后 Apply：未知 python 仍保留。
        window.click("settings-sticky-lines-lang-c", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted(cx, "language_sticky_lines"),
            json!({"rust": true, "python": false, "c": false})
        );

        // 损坏/非法持久值绕过 schema 时页面回退默认且不 panic。
        write_raw_setting(cx, "show_sticky_lines", json!("not-a-bool"));
        write_raw_setting(cx, "max_lines", json!(99));
        write_raw_setting(cx, "language_sticky_lines", json!({"rust": "no"}));
        view2.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert_eq!(
                pages.sticky_lines_value("show_sticky_lines", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.sticky_lines_value("max_lines", cx).as_deref(),
                Some("5")
            );
            for id in ["c", "cpp", "markdown", "rust"] {
                assert_eq!(
                    pages
                        .sticky_lines_value(&format!("language:{id}"), cx)
                        .as_deref(),
                    Some("true")
                );
            }
            assert!(!pages.sticky_lines_is_dirty(cx));
        }
        assert_eq!(max_input_value(&pages2, cx), "5");
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn sticky_lines_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/editor.general.sticky-lines.png`（884×692，页面原点 272,85）。
    let (handle, view, _pages, base) = open_sticky_lines_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller().borrow().page_content_width(PAGE_ID)
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-sticky-lines-page")
            .expect("粘性行页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |window: &Window, id: &str| rel_bounds(window, ox, oy, id);

        assert_eq!(
            rel(window, "settings-sticky-lines-show"),
            (0., 0., 16., 16.)
        );
        let show_label = rel(window, "settings-sticky-lines-show-label");
        assert_eq!((show_label.0, show_label.1, show_label.3), (24., 0., 16.));
        assert!(show_label.2 > 0.);
        let max_label = rel(window, "settings-sticky-lines-max-label");
        assert_eq!((max_label.0, max_label.1, max_label.3), (24., 29., 28.));
        assert!(max_label.2 > 0.);
        assert_eq!(
            rel(window, "settings-sticky-lines-max-input"),
            (185., 29., 43., 28.)
        );
        let languages_label = rel(window, "settings-sticky-lines-languages-label");
        assert_eq!(
            (languages_label.0, languages_label.1, languages_label.3),
            (24., 70., 16.)
        );
        assert!(languages_label.2 > 0.);

        // 语言网格：2 行（C/C++ 列 1，Markdown/Rust 列 2），行距 29、列距 60、标签偏移 24。
        let grid = rel(window, "settings-sticky-lines-languages");
        assert_eq!((grid.0, grid.1), (24., 98.));
        assert!(grid.2 > 0.);
        assert_eq!(
            rel(window, "settings-sticky-lines-lang-c"),
            (24., 98., 16., 16.)
        );
        assert_eq!(
            rel(window, "settings-sticky-lines-lang-cpp"),
            (24., 127., 16., 16.)
        );
        let c_label = rel(window, "settings-sticky-lines-lang-c-label");
        assert_eq!((c_label.0, c_label.1, c_label.3), (48., 98., 16.));
        assert!(c_label.2 > 0.);
        let cpp_label = rel(window, "settings-sticky-lines-lang-cpp-label");
        assert_eq!((cpp_label.0, cpp_label.1, cpp_label.3), (48., 127., 16.));
        assert!(cpp_label.2 > 0.);

        let column0 = rel(window, "settings-sticky-lines-lang-column-0");
        let column1 = rel(window, "settings-sticky-lines-lang-column-1");
        assert_eq!((column0.0, column0.1, column0.3), (24., 98., 45.));
        assert_eq!((column1.1, column1.3), (98., 45.));
        assert!(
            (column1.0 - (column0.0 + column0.2 + 60.)).abs() < 0.01,
            "语言列间距应为 60：col0={column0:?} col1={column1:?}"
        );
        assert!(
            window
                .try_find("settings-sticky-lines-lang-column-2")
                .is_none()
        );
        assert_eq!(
            rel(window, "settings-sticky-lines-lang-markdown"),
            (column1.0, 98., 16., 16.)
        );
        assert_eq!(
            rel(window, "settings-sticky-lines-lang-rust"),
            (column1.0, 127., 16., 16.)
        );
        let markdown_label = rel(window, "settings-sticky-lines-lang-markdown-label");
        assert_eq!(
            (markdown_label.0, markdown_label.1, markdown_label.3),
            (column1.0 + 24., 98., 16.)
        );
        assert!(markdown_label.2 > 0.);
        let rust_label = rel(window, "settings-sticky-lines-lang-rust-label");
        assert_eq!(
            (rust_label.0, rust_label.1, rust_label.3),
            (column1.0 + 24., 127., 16.)
        );
        assert!(rust_label.2 > 0.);

        // 链接：2 行网格底 143 + 21 = 164（参考 3 行网格时为 193）。
        let manage = rel(window, "settings-sticky-lines-manage-colors");
        assert_eq!((manage.0, manage.1, manage.3), (0., 164., 16.));
        assert!(manage.2 > 0.);
        assert!(
            window
                .try_find("settings-generic-page-editor.general.sticky-lines")
                .is_none()
        );
        assert_eq!(
            window.find("settings-sticky-lines-manage-colors").label(),
            Some("管理颜色")
        );

        // 取消 Show：禁用块几何保持不变（不隐藏、不清空）。
        window.click("settings-sticky-lines-show", cx);
        window.render_frame(cx);
        assert_eq!(
            rel(window, "settings-sticky-lines-show"),
            (0., 0., 16., 16.)
        );
        assert_eq!(rel(window, "settings-sticky-lines-max-label").0, 24.);
        assert_eq!(
            rel(window, "settings-sticky-lines-max-input"),
            (185., 29., 43., 28.)
        );
        assert_eq!(rel(window, "settings-sticky-lines-languages-label").1, 70.);
        assert_eq!(
            rel(window, "settings-sticky-lines-lang-c"),
            (24., 98., 16., 16.)
        );
        let manage = rel(window, "settings-sticky-lines-manage-colors");
        assert_eq!((manage.0, manage.1, manage.3), (0., 164., 16.));
    })
    .unwrap();
    std::fs::remove_dir_all(&base).ok();
}
