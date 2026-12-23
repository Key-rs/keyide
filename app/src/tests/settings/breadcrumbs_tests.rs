//! `editor.general.breadcrumbs`（路径导航）页行为/持久化/校验/几何测试。
//!
//! 规格依据：`.scratch/specs/editor-general-breadcrumbs.md` 与本机参考截图
//! `.scratch/idea-ref/settings/editor.general.breadcrumbs.png`（884×692，页面原点 (272,85)，
//! 页面 596×540）。
//!
//! 测试覆盖：
//! 1. 默认值（Show=true、Bottom、7 语言未勾选）、全部控件存在、Show 禁用联动、语言/单选草稿、
//!    放弃草稿与 `Manage colors` 导航到 `editor.colors`；
//! 2. Apply 稀疏持久化三个 Application raw key（`idea.settings.editor.general.breadcrumbs.*`）、
//!    放弃恢复、重开读回、显式 false 覆盖、schema 非法类型拒绝、未知语言键保留、禁用块草稿参与
//!    dirty/Apply；
//! 3. 页面与控件几何（页面原点/尺寸、Show 复选框、Placement 标签/单选槽、语言列坐标与 29px
//!    行距、Manage colors 位置）与禁用态布局稳定性。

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

const PAGE_ID: &str = "editor.general.breadcrumbs";

const LANGUAGE_SLUGS: [&str; 7] = ["html", "java", "json", "markdown", "xhtml", "xml", "yaml"];

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_breadcrumbs_window(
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

fn open_breadcrumbs_window(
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
        "keyide-settings-breadcrumbs-{}-{tag}",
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
    add_breadcrumbs_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn storage_key(field: &str) -> String {
    format!("idea.settings.editor.general.breadcrumbs.{field}")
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
fn breadcrumbs_page_controls_defaults_linkage_and_manage_colors(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_breadcrumbs_window(cx, 1040., 800., "behavior");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller().borrow().page_content_width(PAGE_ID)
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-breadcrumbs-page").is_some());
        for id in [
            "settings-breadcrumbs-show",
            "settings-breadcrumbs-show-label",
            "settings-breadcrumbs-placement-label",
            "settings-breadcrumbs-placement-top",
            "settings-breadcrumbs-placement-bottom",
            "settings-breadcrumbs-languages-label",
            "settings-breadcrumbs-language-html",
            "settings-breadcrumbs-language-java",
            "settings-breadcrumbs-language-json",
            "settings-breadcrumbs-language-markdown",
            "settings-breadcrumbs-language-xhtml",
            "settings-breadcrumbs-language-xml",
            "settings-breadcrumbs-language-yaml",
            "settings-breadcrumbs-manage-colors",
        ] {
            assert!(window.try_find(id).is_some(), "缺少路径导航页控件 {id}");
        }
        assert!(
            window
                .try_find("settings-generic-page-editor.general.breadcrumbs")
                .is_none()
        );

        // 默认值：Show=true、Bottom 选中、7 语言全未勾选、无 dirty。
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.breadcrumbs_value("show", cx).as_deref(), Some("true"));
            assert_eq!(
                pages.breadcrumbs_value("placement", cx).as_deref(),
                Some("bottom")
            );
            for slug in LANGUAGE_SLUGS {
                assert_eq!(
                    pages
                        .breadcrumbs_value(&format!("language:{slug}"), cx)
                        .as_deref(),
                    Some("false"),
                    "默认语言 {slug} 应为未勾选"
                );
            }
            assert_eq!(pages.breadcrumbs_value("language:unknown", cx), None);
            assert_eq!(pages.breadcrumbs_value("placement-unknown", cx), None);
            assert!(!pages.breadcrumbs_is_dirty(cx));
        }

        // 取消 Show：进入 dirty，indent 块禁用；点击语言/单选不改变草稿；Manage colors 仍在。
        window.click("settings-breadcrumbs-show", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.breadcrumbs_value("show", cx).as_deref(),
                Some("false")
            );
            assert!(pages.breadcrumbs_is_dirty(cx));
        }
        window.click("settings-breadcrumbs-language-html", cx);
        window.click("settings-breadcrumbs-placement-top", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.breadcrumbs_value("language:HTML", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.breadcrumbs_value("placement", cx).as_deref(),
                Some("bottom")
            );
        }
        assert!(
            window
                .try_find("settings-breadcrumbs-manage-colors")
                .is_some()
        );

        // 重新打开 Show 后勾选 HTML；再次关闭 Show 保留草稿；恢复后继续。
        window.click("settings-breadcrumbs-show", cx);
        window.render_frame(cx);
        window.click("settings-breadcrumbs-language-html", cx);
        window.render_frame(cx);
        window.click("settings-breadcrumbs-show", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.breadcrumbs_value("show", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:html", cx).as_deref(),
                Some("true")
            );
        }
        window.click("settings-breadcrumbs-show", cx);
        window.render_frame(cx);
        window.click("settings-breadcrumbs-placement-top", cx);
        window.click("settings-breadcrumbs-language-json", cx);
        window.click("settings-breadcrumbs-language-xhtml", cx);
        window.render_frame(cx);
        window.click("settings-breadcrumbs-language-xhtml", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.breadcrumbs_value("show", cx).as_deref(), Some("true"));
            assert_eq!(
                pages.breadcrumbs_value("placement", cx).as_deref(),
                Some("top")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:html", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:JSON", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:xhtml", cx).as_deref(),
                Some("false")
            );
            assert!(pages.breadcrumbs_is_dirty(cx));
        }
        // 点击已选中的 Top 不改变状态。
        window.click("settings-breadcrumbs-placement-top", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .breadcrumbs_value("placement", cx)
                .as_deref(),
            Some("top")
        );

        // 放弃草稿恢复默认值。
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.breadcrumbs_value("show", cx).as_deref(), Some("true"));
            assert_eq!(
                pages.breadcrumbs_value("placement", cx).as_deref(),
                Some("bottom")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:html", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:json", cx).as_deref(),
                Some("false")
            );
            assert!(!pages.breadcrumbs_is_dirty(cx));
        }

        // Manage colors 导航到 editor.colors。
        window.click("settings-breadcrumbs-manage-colors", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).selected_page(), "editor.colors");
    })
    .unwrap();
}

#[gpui_kit::test]
fn breadcrumbs_page_apply_persist_discard_reopen_and_schema_validation(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_breadcrumbs_window(cx, 1040., 800., "apply");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        // 1) 关闭 Show 后 Apply：只写 show_breadcrumbs；above/overrides 不写。
        window.click("settings-breadcrumbs-show", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).breadcrumbs_is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).breadcrumbs_is_dirty(cx));
        assert_eq!(persisted(cx, "show_breadcrumbs"), json!(false));
        assert_eq!(
            persisted_explicit(cx, "show_breadcrumbs"),
            Some(json!(false))
        );
        assert_eq!(persisted_explicit(cx, "show_breadcrumbs_above"), None);
        assert_eq!(persisted_explicit(cx, "language_overrides"), None);
        assert_eq!(persisted(cx, "show_breadcrumbs_above"), json!(false));
        assert_eq!(persisted(cx, "language_overrides"), json!({}));

        // 2) 重新打开 Show、选 Top、勾选 HTML/JSON、XHTML 勾选再取消 → Apply 只写变化项。
        window.click("settings-breadcrumbs-show", cx);
        window.render_frame(cx);
        window.click("settings-breadcrumbs-placement-top", cx);
        window.click("settings-breadcrumbs-language-html", cx);
        window.click("settings-breadcrumbs-language-json", cx);
        window.click("settings-breadcrumbs-language-xhtml", cx);
        window.render_frame(cx);
        window.click("settings-breadcrumbs-language-xhtml", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).breadcrumbs_is_dirty(cx));
        assert_eq!(persisted(cx, "show_breadcrumbs"), json!(true));
        assert_eq!(persisted(cx, "show_breadcrumbs_above"), json!(true));
        assert_eq!(
            persisted(cx, "language_overrides"),
            json!({"HTML": true, "JSON": true})
        );
        assert_eq!(
            persisted_explicit(cx, "show_breadcrumbs_above"),
            Some(json!(true))
        );
        assert_eq!(
            persisted_explicit(cx, "language_overrides"),
            Some(json!({"HTML": true, "JSON": true}))
        );

        // 3) 放弃草稿：恢复上次 Apply 值且不改磁盘。
        window.click("settings-breadcrumbs-placement-bottom", cx);
        window.click("settings-breadcrumbs-language-html", cx);
        window.click("settings-breadcrumbs-language-yaml", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).breadcrumbs_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.breadcrumbs_is_dirty(cx));
            assert_eq!(pages.breadcrumbs_value("show", cx).as_deref(), Some("true"));
            assert_eq!(
                pages.breadcrumbs_value("placement", cx).as_deref(),
                Some("top")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:html", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:json", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:yaml", cx).as_deref(),
                Some("false")
            );
        }
        assert_eq!(
            persisted(cx, "language_overrides"),
            json!({"HTML": true, "JSON": true})
        );
    })
    .unwrap();

    // 4) 重开窗口读回持久化值。
    let (handle2, view2, pages2) = add_breadcrumbs_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(!pages.breadcrumbs_is_dirty(cx));
            assert_eq!(pages.breadcrumbs_value("show", cx).as_deref(), Some("true"));
            assert_eq!(
                pages.breadcrumbs_value("placement", cx).as_deref(),
                Some("top")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:html", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:json", cx).as_deref(),
                Some("true")
            );
            for slug in ["java", "markdown", "xhtml", "xml", "yaml"] {
                assert_eq!(
                    pages
                        .breadcrumbs_value(&format!("language:{slug}"), cx)
                        .as_deref(),
                    Some("false"),
                    "未改动语言 {slug} 应保持默认未勾选"
                );
            }
        }

        // 5) 显式 false 覆盖：取消 HTML 并 Apply，保留键并写入 false。
        window.click("settings-breadcrumbs-language-html", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted(cx, "language_overrides"),
            json!({"HTML": false, "JSON": true})
        );
        assert!(!pages2.read(cx).breadcrumbs_is_dirty(cx));

        // 6) schema 严格按类型校验：非法类型被 set_raw 拒绝，合法对象接受。
        let application = keyide_ui::api::host::host_application(cx).expect("应用");
        let service = application.settings_service();
        for value in [json!("true"), json!(1), json!(null)] {
            assert!(
                service
                    .set_raw(
                        &storage_key("show_breadcrumbs"),
                        SettingScope::Application,
                        value.clone(),
                    )
                    .is_err(),
                "show_breadcrumbs 应拒绝 {value}"
            );
        }
        for value in [json!("false"), json!([])] {
            assert!(
                service
                    .set_raw(
                        &storage_key("show_breadcrumbs_above"),
                        SettingScope::Application,
                        value.clone(),
                    )
                    .is_err(),
                "show_breadcrumbs_above 应拒绝 {value}"
            );
        }
        for value in [
            json!(["HTML"]),
            json!("HTML"),
            json!({"HTML": "yes"}),
            json!({"HTML": 1}),
            json!({"HTML": null}),
            json!(null),
        ] {
            assert!(
                service
                    .set_raw(
                        &storage_key("language_overrides"),
                        SettingScope::Application,
                        value.clone(),
                    )
                    .is_err(),
                "language_overrides 应拒绝 {value}"
            );
        }
        service
            .set_raw(
                &storage_key("language_overrides"),
                SettingScope::Application,
                json!({"HTML": false, "JAVA": true}),
            )
            .expect("合法语言覆盖应被接受");
        assert_eq!(
            persisted(cx, "language_overrides"),
            json!({"HTML": false, "JAVA": true})
        );
        // 恢复为当前页面已保存值，避免影响后续步骤。
        service
            .set_raw(
                &storage_key("language_overrides"),
                SettingScope::Application,
                json!({"HTML": false, "JSON": true}),
            )
            .unwrap();

        // 7) 未知语言键保留：预置 LESS + HTML，reload 后取消 HTML，Apply 保留 LESS。
        service
            .set_raw(
                &storage_key("language_overrides"),
                SettingScope::Application,
                json!({"LESS": true, "HTML": true}),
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
                pages.breadcrumbs_value("language:HTML", cx).as_deref(),
                Some("true")
            );
            assert_eq!(pages.breadcrumbs_value("language:less", cx), None);
            assert!(!pages.breadcrumbs_is_dirty(cx));
        }
        window.click("settings-breadcrumbs-language-html", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted(cx, "language_overrides"),
            json!({"HTML": false, "LESS": true})
        );

        // 8) 禁用块中的草稿仍参与 dirty/Apply：勾选 YAML 后取消 Show，Apply 仍写 YAML。
        window.click("settings-breadcrumbs-language-yaml", cx);
        window.click("settings-breadcrumbs-show", cx);
        window.render_frame(cx);
        assert!(pages2.read(cx).breadcrumbs_is_dirty(cx));
        // 禁用后点击 Placement/语言不改变草稿。
        window.click("settings-breadcrumbs-placement-bottom", cx);
        window.click("settings-breadcrumbs-language-java", cx);
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert_eq!(
                pages.breadcrumbs_value("placement", cx).as_deref(),
                Some("top")
            );
            assert_eq!(
                pages.breadcrumbs_value("language:java", cx).as_deref(),
                Some("false")
            );
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted(cx, "show_breadcrumbs"), json!(false));
        assert_eq!(persisted(cx, "show_breadcrumbs_above"), json!(true));
        assert_eq!(
            persisted(cx, "language_overrides"),
            json!({"HTML": false, "LESS": true, "YAML": true})
        );
        assert!(!pages2.read(cx).breadcrumbs_is_dirty(cx));
    })
    .unwrap();
}

#[gpui_kit::test]
fn breadcrumbs_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/editor.general.breadcrumbs.png`（884×692，页面原点 272,85）。
    let (handle, view, _pages) = open_breadcrumbs_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller().borrow().page_content_width(PAGE_ID)
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-breadcrumbs-page")
            .expect("路径导航页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |window: &Window, id: &'static str| rel_bounds(window, ox, oy, id);

        assert_eq!(rel(window, "settings-breadcrumbs-show"), (0., 0., 16., 16.));
        let show_label = rel(window, "settings-breadcrumbs-show-label");
        assert_eq!((show_label.0, show_label.1, show_label.3), (24., 0., 16.));
        assert!(show_label.2 > 0.);
        assert_eq!(
            rel(window, "settings-breadcrumbs-placement-label"),
            (24., 29., 78., 16.)
        );
        assert_eq!(
            rel(window, "settings-breadcrumbs-placement-top"),
            (102., 29., 16., 16.)
        );
        assert_eq!(
            rel(window, "settings-breadcrumbs-placement-bottom"),
            (165., 29., 16., 16.)
        );
        let languages_label = rel(window, "settings-breadcrumbs-languages-label");
        assert_eq!(
            (languages_label.0, languages_label.1, languages_label.3),
            (24., 58., 16.)
        );
        assert!(languages_label.2 > 0.);

        // 语言网格：列优先 3 行，列 x=24/142/289，行 y=87/116/145（行距 29）。
        for (id, expected) in [
            ("settings-breadcrumbs-language-html", (24., 87., 16., 16.)),
            (
                "settings-breadcrumbs-language-markdown",
                (142., 87., 16., 16.),
            ),
            ("settings-breadcrumbs-language-yaml", (289., 87., 16., 16.)),
            ("settings-breadcrumbs-language-java", (24., 116., 16., 16.)),
            (
                "settings-breadcrumbs-language-xhtml",
                (142., 116., 16., 16.),
            ),
            ("settings-breadcrumbs-language-json", (24., 145., 16., 16.)),
            ("settings-breadcrumbs-language-xml", (142., 145., 16., 16.)),
        ] {
            assert_eq!(rel(window, id), expected, "语言复选框 {id} 坐标偏移");
        }
        let manage = rel(window, "settings-breadcrumbs-manage-colors");
        assert_eq!((manage.0, manage.1, manage.3), (0., 182., 16.));
        assert!(manage.2 > 0.);
        assert!(
            window
                .try_find("settings-generic-page-editor.general.breadcrumbs")
                .is_none()
        );

        // 取消 Show 后禁用块几何保持不变。
        window.click("settings-breadcrumbs-show", cx);
        window.render_frame(cx);
        assert_eq!(rel(window, "settings-breadcrumbs-show"), (0., 0., 16., 16.));
        assert_eq!(
            rel(window, "settings-breadcrumbs-placement-label"),
            (24., 29., 78., 16.)
        );
        assert_eq!(
            rel(window, "settings-breadcrumbs-placement-top"),
            (102., 29., 16., 16.)
        );
        assert_eq!(
            rel(window, "settings-breadcrumbs-placement-bottom"),
            (165., 29., 16., 16.)
        );
        assert_eq!(
            rel(window, "settings-breadcrumbs-language-html"),
            (24., 87., 16., 16.)
        );
        let manage = rel(window, "settings-breadcrumbs-manage-colors");
        assert_eq!((manage.0, manage.1, manage.3), (0., 182., 16.));
    })
    .unwrap();
}
