use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::serde_json::json;
use keyide_platform::settings::{SettingScope, SettingsError};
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

fn add_editor_import_window(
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
            view.select_page("editor.general.import", true, cx)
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

fn open_editor_import_window(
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
        "keyide-settings-editor-general-import-{}-{tag}",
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
    add_editor_import_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn click(cx: &mut gpui_kit::App, window: &mut Window, id: &'static str) {
    window.click(id, cx);
    window.render_frame(cx);
}

fn set_row_input(
    cx: &mut gpui_kit::App,
    window: &mut Window,
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    value: &str,
) {
    let input = {
        let pages = pages.read(cx);
        pages
            .editor_import_input(field, cx)
            .unwrap_or_else(|| panic!("缺少行输入框 {field}"))
    };
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

fn set_row(
    cx: &mut gpui_kit::App,
    window: &mut Window,
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    value: &str,
) {
    set_row_input(cx, window, pages, field, value);
    window.render_frame(cx);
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

fn full_key(name: &str) -> String {
    format!("idea.settings.editor.general.import.{name}")
}

#[gpui_kit::test]
fn editor_import_page_controls_tables_and_scope_switching(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) = open_editor_import_window(cx, 1040., 800., "controls");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-editor-general-import-page")
                .is_some()
        );
        for id in [
            "settings-editor-general-import-xml-header",
            "settings-editor-general-import-show-xml-tooltip",
            "settings-editor-general-import-java-header",
            "settings-editor-general-import-classes",
            "settings-editor-general-import-static-fields",
            "settings-editor-general-import-insert-on-paste",
            "settings-editor-general-import-add-unambiguous",
            "settings-editor-general-import-help-add-unambiguous",
            "settings-editor-general-import-optimize",
            "settings-editor-general-import-help-optimize",
            "settings-editor-general-import-project-icon",
            "settings-editor-general-import-static-label",
            "settings-editor-general-import-static-box",
            "settings-editor-general-import-static-toolbar",
            "settings-editor-general-import-static-add",
            "settings-editor-general-import-static-remove",
            "settings-editor-general-import-static-body",
            "settings-editor-general-import-static-empty",
            "settings-editor-general-import-static-comment",
            "settings-editor-general-import-exclude-label",
            "settings-editor-general-import-exclude-box",
            "settings-editor-general-import-exclude-toolbar",
            "settings-editor-general-import-exclude-add",
            "settings-editor-general-import-exclude-remove",
            "settings-editor-general-import-exclude-body",
            "settings-editor-general-import-exclude-empty",
            "settings-editor-general-import-exclude-comment",
        ] {
            assert!(window.try_find(id).is_some(), "缺少自动导入页控件 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.editor_import_is_dirty(cx));
            assert_eq!(
                pages.editor_import_value("show_xml_tooltip", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.editor_import_value("classes", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.editor_import_value("static_methods", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages
                    .editor_import_value("insert_imports_on_paste", cx)
                    .as_deref(),
                Some("always")
            );
            assert_eq!(
                pages.editor_import_value("add_unambiguous", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_import_value("optimize", cx).as_deref(),
                Some("false")
            );
            assert_eq!(pages.editor_import_rows("static", cx), Vec::<String>::new());
            assert_eq!(
                pages.editor_import_rows("exclude", cx),
                Vec::<String>::new()
            );
            assert_eq!(pages.editor_import_selected("static", cx), None);
            assert_eq!(pages.editor_import_selected("exclude", cx), None);
        }
        assert_eq!(
            window
                .find("settings-editor-general-import-show-xml-tooltip")
                .label(),
            Some("已勾选")
        );

        // 复选框各自切换并进入脏态。
        click(
            cx,
            window,
            "settings-editor-general-import-show-xml-tooltip",
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_value("show_xml_tooltip", cx)
                .as_deref(),
            Some("false")
        );
        assert_eq!(
            window
                .find("settings-editor-general-import-show-xml-tooltip")
                .label(),
            Some("未勾选")
        );
        assert!(pages_entity.read(cx).editor_import_is_dirty(cx));
        click(cx, window, "settings-editor-general-import-classes");
        click(cx, window, "settings-editor-general-import-static-fields");
        click(cx, window, "settings-editor-general-import-add-unambiguous");
        click(cx, window, "settings-editor-general-import-optimize");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_import_value("classes", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_import_value("static_methods", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_import_value("add_unambiguous", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.editor_import_value("optimize", cx).as_deref(),
                Some("true")
            );
        }

        // 粘贴时导入下拉：Always / Never / Ask 顺序与选择。
        click(cx, window, "settings-editor-general-import-insert-on-paste");
        for (id, label) in [
            ("settings-editor-general-import-insert-on-paste-all", "始终"),
            (
                "settings-editor-general-import-insert-on-paste-none",
                "从不",
            ),
            ("settings-editor-general-import-insert-on-paste-ask", "询问"),
        ] {
            assert!(window.try_find(id).is_some(), "缺少下拉项 {id}");
            assert_eq!(window.find(id).label(), Some(label));
        }
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_value("open_menu", cx)
                .as_deref(),
            Some("insert_on_paste")
        );
        click(
            cx,
            window,
            "settings-editor-general-import-insert-on-paste-none",
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_value("insert_imports_on_paste", cx)
                .as_deref(),
            Some("never")
        );
        assert!(
            window
                .try_find("settings-editor-general-import-insert-on-paste-menu")
                .is_none()
        );
        click(cx, window, "settings-editor-general-import-insert-on-paste");
        click(
            cx,
            window,
            "settings-editor-general-import-insert-on-paste-ask",
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_value("insert_imports_on_paste", cx)
                .as_deref(),
            Some("ask")
        );
        click(cx, window, "settings-editor-general-import-insert-on-paste");
        click(
            cx,
            window,
            "settings-editor-general-import-insert-on-paste-all",
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_value("insert_imports_on_paste", cx)
                .as_deref(),
            Some("always")
        );

        // 静态成员表：+ 追加空行并选中；最后一行已为空时 + 不追加；名称写入 / Scope 切换 / − 删除。
        click(cx, window, "settings-editor-general-import-static-add");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.editor_import_rows("static", cx), vec![String::new()]);
            assert_eq!(pages.editor_import_selected("static", cx), Some(0));
            let input = pages
                .editor_import_input("static:0", cx)
                .expect("静态成员行 0 输入框");
            assert_eq!(input.read(cx).value().as_ref(), "");
        }
        assert!(
            window
                .try_find("settings-editor-general-import-static-row-0")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-editor-general-import-static-empty")
                .is_none()
        );
        click(cx, window, "settings-editor-general-import-static-add");
        assert_eq!(
            pages_entity.read(cx).editor_import_rows("static", cx),
            vec![String::new()]
        );
        set_row(cx, window, &pages_entity, "static:0", "java.util.Objects");
        assert_eq!(
            pages_entity.read(cx).editor_import_rows("static", cx),
            vec!["java.util.Objects".to_string()]
        );
        click(cx, window, "settings-editor-general-import-static-add");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_import_rows("static", cx),
                vec!["java.util.Objects".to_string(), String::new()]
            );
            assert_eq!(pages.editor_import_selected("static", cx), Some(1));
        }
        set_row(
            cx,
            window,
            &pages_entity,
            "static:1",
            "-java.util.Objects.requireNonNull*",
        );
        click(cx, window, "settings-editor-general-import-static-scope-1");
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_row_scope("static", 1, cx),
            Some("Project")
        );
        click(cx, window, "settings-editor-general-import-static-scope-1");
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_row_scope("static", 1, cx),
            Some("IDE")
        );
        click(cx, window, "settings-editor-general-import-static-scope-1");
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_row_scope("static", 1, cx),
            Some("Project")
        );
        click(cx, window, "settings-editor-general-import-static-remove");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_import_rows("static", cx),
                vec!["java.util.Objects".to_string()]
            );
            assert_eq!(pages.editor_import_selected("static", cx), Some(0));
        }
        assert!(
            window
                .try_find("settings-editor-general-import-static-row-1")
                .is_none()
        );

        // 排除表：新增两行、Scope 切换、末尾空行、− 删除与选中回落。
        click(cx, window, "settings-editor-general-import-exclude-add");
        set_row(cx, window, &pages_entity, "exclude:0", "com.example.*");
        click(cx, window, "settings-editor-general-import-exclude-scope-0");
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_row_scope("exclude", 0, cx),
            Some("Project")
        );
        click(cx, window, "settings-editor-general-import-exclude-add");
        set_row(cx, window, &pages_entity, "exclude:1", "java.util.List");
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_row_scope("exclude", 1, cx),
            Some("IDE")
        );
        click(cx, window, "settings-editor-general-import-exclude-add");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_import_rows("exclude", cx),
                vec![
                    "com.example.*".to_string(),
                    "java.util.List".to_string(),
                    String::new()
                ]
            );
            assert_eq!(pages.editor_import_selected("exclude", cx), Some(2));
        }
        click(cx, window, "settings-editor-general-import-exclude-remove");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_import_rows("exclude", cx),
                vec!["com.example.*".to_string(), "java.util.List".to_string()]
            );
            assert_eq!(pages.editor_import_selected("exclude", cx), Some(1));
        }
        click(cx, window, "settings-editor-general-import-exclude-remove");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.editor_import_rows("exclude", cx),
                vec!["com.example.*".to_string()]
            );
            assert_eq!(pages.editor_import_selected("exclude", cx), Some(0));
            assert_eq!(
                pages.editor_import_row_scope("exclude", 0, cx),
                Some("Project")
            );
            assert!(pages.editor_import_is_dirty(cx));
        }
        assert!(
            window
                .try_find("settings-editor-general-import-exclude-empty")
                .is_none()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn editor_import_apply_persist_discard_reopen_validation_and_schema(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_editor_import_window(cx, 1040., 800., "apply");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        // 修改全部标量与两表（Application + Project 双作用域、含空行）。
        click(
            cx,
            window,
            "settings-editor-general-import-show-xml-tooltip",
        );
        click(cx, window, "settings-editor-general-import-classes");
        click(cx, window, "settings-editor-general-import-static-fields");
        click(cx, window, "settings-editor-general-import-add-unambiguous");
        click(cx, window, "settings-editor-general-import-optimize");
        click(cx, window, "settings-editor-general-import-insert-on-paste");
        click(
            cx,
            window,
            "settings-editor-general-import-insert-on-paste-none",
        );
        click(cx, window, "settings-editor-general-import-insert-on-paste");
        click(
            cx,
            window,
            "settings-editor-general-import-insert-on-paste-ask",
        );

        click(cx, window, "settings-editor-general-import-static-add");
        set_row(cx, window, &pages_entity, "static:0", "java.util.Objects");
        click(cx, window, "settings-editor-general-import-static-add");
        set_row(
            cx,
            window,
            &pages_entity,
            "static:1",
            "-java.util.Objects.requireNonNull*",
        );
        click(cx, window, "settings-editor-general-import-static-scope-1");
        assert_eq!(
            pages_entity
                .read(cx)
                .editor_import_row_scope("static", 1, cx),
            Some("Project")
        );

        click(cx, window, "settings-editor-general-import-exclude-add");
        set_row(cx, window, &pages_entity, "exclude:0", "com.example.*");
        click(cx, window, "settings-editor-general-import-exclude-scope-0");
        click(cx, window, "settings-editor-general-import-exclude-add");
        set_row(cx, window, &pages_entity, "exclude:1", "java.util.List");
        click(cx, window, "settings-editor-general-import-exclude-add");
        assert_eq!(
            pages_entity.read(cx).editor_import_rows("exclude", cx),
            vec![
                "com.example.*".to_string(),
                "java.util.List".to_string(),
                String::new()
            ]
        );
        assert!(pages_entity.read(cx).editor_import_is_dirty(cx));

        click(cx, window, "settings-apply");
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.editor_import_is_dirty(cx));
            // 源码 Apply 不重建表模型：选中行保留。
            assert_eq!(pages.editor_import_selected("static", cx), Some(1));
            assert_eq!(pages.editor_import_selected("exclude", cx), Some(2));
        }

        // 双作用域持久化断言：5 个 Application 标量 + Project optimize + 4 个按 scope 分层的数组。
        {
            let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
            let service = project.settings_service();
            let app_value = |name: &str| {
                service
                    .get_raw_in(&full_key(name), SettingScope::Application)
                    .expect("读取 Application 设置")
            };
            let project_value = |name: &str| {
                service
                    .get_raw_in(&full_key(name), SettingScope::Project)
                    .expect("读取 Project 设置")
            };
            assert_eq!(
                app_value("show_xml_auto_import_tooltip"),
                Some(json!(false))
            );
            assert_eq!(
                app_value("show_java_auto_import_tooltip_for_classes"),
                Some(json!(false))
            );
            assert_eq!(
                app_value("show_java_auto_import_tooltip_for_static_members"),
                Some(json!(false))
            );
            assert_eq!(app_value("insert_imports_on_paste"), Some(json!("ask")));
            assert_eq!(
                app_value("add_unambiguous_imports_on_the_fly"),
                Some(json!(true))
            );
            assert_eq!(
                project_value("optimize_imports_on_the_fly"),
                Some(json!(true))
            );
            assert_eq!(
                app_value("included_auto_static_names_ide"),
                Some(json!(["java.util.Objects"]))
            );
            assert_eq!(
                project_value("included_auto_static_names_project"),
                Some(json!(["-java.util.Objects.requireNonNull*"]))
            );
            assert_eq!(
                app_value("excluded_packages_ide"),
                Some(json!(["", "java.util.List"]))
            );
            assert_eq!(
                project_value("excluded_names_project"),
                Some(json!(["com.example.*"]))
            );
            // 作用域不串层：工程键不落 Application，应用键不落 Project。
            assert_eq!(
                service
                    .get_raw_in(
                        &full_key("optimize_imports_on_the_fly"),
                        SettingScope::Application
                    )
                    .expect("读取 Application 设置"),
                None
            );
            assert_eq!(
                service
                    .get_raw_in(
                        &full_key("show_xml_auto_import_tooltip"),
                        SettingScope::Project
                    )
                    .expect("读取 Project 设置"),
                None
            );
        }

        // 放弃草稿：恢复已保存标量与两表（合并排序、scope 还原、选择清空）。
        click(
            cx,
            window,
            "settings-editor-general-import-show-xml-tooltip",
        );
        click(cx, window, "settings-editor-general-import-add-unambiguous");
        assert!(pages_entity.read(cx).editor_import_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.general.import", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.editor_import_is_dirty(cx));
            assert_eq!(
                pages.editor_import_value("show_xml_tooltip", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_import_value("classes", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages.editor_import_value("static_methods", cx).as_deref(),
                Some("false")
            );
            assert_eq!(
                pages
                    .editor_import_value("insert_imports_on_paste", cx)
                    .as_deref(),
                Some("ask")
            );
            assert_eq!(
                pages.editor_import_value("add_unambiguous", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.editor_import_value("optimize", cx).as_deref(),
                Some("true")
            );
            assert_eq!(
                pages.editor_import_rows("static", cx),
                vec![
                    "-java.util.Objects.requireNonNull*".to_string(),
                    "java.util.Objects".to_string()
                ]
            );
            assert_eq!(
                pages.editor_import_row_scope("static", 0, cx),
                Some("Project")
            );
            assert_eq!(pages.editor_import_row_scope("static", 1, cx), Some("IDE"));
            assert_eq!(
                pages.editor_import_rows("exclude", cx),
                vec![
                    String::new(),
                    "com.example.*".to_string(),
                    "java.util.List".to_string()
                ]
            );
            assert_eq!(pages.editor_import_row_scope("exclude", 0, cx), Some("IDE"));
            assert_eq!(
                pages.editor_import_row_scope("exclude", 1, cx),
                Some("Project")
            );
            assert_eq!(pages.editor_import_row_scope("exclude", 2, cx), Some("IDE"));
            assert_eq!(pages.editor_import_selected("static", cx), None);
            assert_eq!(pages.editor_import_selected("exclude", cx), None);
        }

        // 单元格校验规则（源码正则与 static 表单个前导 `-`、空串/`-` 边界）。
        for (value, expected) in [
            ("-java.util.Objects.requireNonNull*", None),
            ("java.util.Objects", None),
            ("-com.foo.Bar", None),
            ("*", None),
            ("com.*.Bar", None),
            ("a_b.C1", None),
            ("", None),
            ("-", None),
            ("bad name", Some("非法名称: bad name")),
            ("a/b", Some("非法名称: a/b")),
            ("a$b", Some("非法名称: a$b")),
            ("foo..bar", Some("非法名称: foo..bar")),
            (".foo", Some("非法名称: .foo")),
            ("foo.", Some("非法名称: foo.")),
            ("a-b", Some("非法名称: a-b")),
            ("--x", Some("非法名称: --x")),
        ] {
            set_row_input(cx, window, &pages_entity, "static:0", value);
            let actual = pages_entity
                .read(cx)
                .editor_import_row_error("static", 0, cx);
            assert_eq!(actual.as_deref(), expected, "static 校验 {value:?}");
        }
        set_row(cx, window, &pages_entity, "static:0", "bad name");
        assert_eq!(
            window
                .find("settings-editor-general-import-static-error-0")
                .label(),
            Some("非法名称: bad name")
        );
        set_row(
            cx,
            window,
            &pages_entity,
            "static:0",
            "-java.util.Objects.requireNonNull*",
        );
        assert!(
            window
                .try_find("settings-editor-general-import-static-error-0")
                .is_none()
        );
        for (value, expected) in [
            ("com.*.Bar", None),
            ("", None),
            ("-x", Some("非法名称: -x")),
            ("bad name", Some("非法名称: bad name")),
        ] {
            set_row_input(cx, window, &pages_entity, "exclude:2", value);
            let actual = pages_entity
                .read(cx)
                .editor_import_row_error("exclude", 2, cx);
            assert_eq!(actual.as_deref(), expected, "exclude 校验 {value:?}");
        }

        // 源码非阻断：非法名称与空行原样写入（不 trim/不删空行/不因单元格错误阻断 Apply）。
        set_row(cx, window, &pages_entity, "exclude:2", "bad name");
        assert!(
            window
                .try_find("settings-editor-general-import-exclude-error-2")
                .is_some()
        );
        click(cx, window, "settings-apply");
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).editor_import_is_dirty(cx));
        {
            let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
            let service = project.settings_service();
            assert_eq!(
                service
                    .get_raw_in(
                        &full_key("excluded_packages_ide"),
                        SettingScope::Application
                    )
                    .expect("读取 Application 设置"),
                Some(json!(["", "bad name"]))
            );
            assert_eq!(
                service
                    .get_raw_in(&full_key("excluded_names_project"), SettingScope::Project)
                    .expect("读取 Project 设置"),
                Some(json!(["com.example.*"]))
            );
            assert_eq!(
                service
                    .get_raw_in(
                        &full_key("included_auto_static_names_ide"),
                        SettingScope::Application
                    )
                    .expect("读取 Application 设置"),
                Some(json!(["java.util.Objects"]))
            );
        }

        // schema 拒绝非法类型/非法枚举/数组非字符串。
        {
            let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
            let service = project.settings_service();
            for (name, scope, value) in [
                (
                    "show_xml_auto_import_tooltip",
                    SettingScope::Application,
                    json!("true"),
                ),
                (
                    "show_java_auto_import_tooltip_for_classes",
                    SettingScope::Application,
                    json!(1),
                ),
                (
                    "show_java_auto_import_tooltip_for_static_members",
                    SettingScope::Application,
                    json!(null),
                ),
                (
                    "insert_imports_on_paste",
                    SettingScope::Application,
                    json!("bogus"),
                ),
                (
                    "add_unambiguous_imports_on_the_fly",
                    SettingScope::Application,
                    json!("false"),
                ),
                (
                    "optimize_imports_on_the_fly",
                    SettingScope::Project,
                    json!(1),
                ),
                (
                    "included_auto_static_names_ide",
                    SettingScope::Application,
                    json!("java.util.Objects"),
                ),
                (
                    "included_auto_static_names_ide",
                    SettingScope::Application,
                    json!([1]),
                ),
                (
                    "included_auto_static_names_project",
                    SettingScope::Project,
                    json!([{"class": "x"}]),
                ),
                (
                    "excluded_packages_ide",
                    SettingScope::Application,
                    json!([null]),
                ),
                (
                    "excluded_names_project",
                    SettingScope::Project,
                    json!([true]),
                ),
            ] {
                let result = service.set_raw(&full_key(name), scope, value);
                assert!(
                    matches!(&result, Err(SettingsError::Validation { .. })),
                    "schema 应拒绝非法类型 {name}: {result:?}"
                );
            }
            // 拒绝后持久值保持不变。
            assert_eq!(
                service
                    .get_raw_in(
                        &full_key("excluded_packages_ide"),
                        SettingScope::Application
                    )
                    .expect("读取 Application 设置"),
                Some(json!(["", "bad name"]))
            );
            assert_eq!(
                service
                    .get_raw_in(
                        &full_key("insert_imports_on_paste"),
                        SettingScope::Application
                    )
                    .expect("读取 Application 设置"),
                Some(json!("ask"))
            );
        }
    })
    .unwrap();

    // 重开窗口读回全部持久化值（标量 + 双作用域数组，按 Reset 语义合并排序）。
    let (handle2, _view2, pages2) = add_editor_import_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let pages = pages2.read(cx);
        assert!(!pages.editor_import_is_dirty(cx));
        assert_eq!(
            pages.editor_import_value("show_xml_tooltip", cx).as_deref(),
            Some("false")
        );
        assert_eq!(
            pages.editor_import_value("classes", cx).as_deref(),
            Some("false")
        );
        assert_eq!(
            pages.editor_import_value("static_methods", cx).as_deref(),
            Some("false")
        );
        assert_eq!(
            pages
                .editor_import_value("insert_imports_on_paste", cx)
                .as_deref(),
            Some("ask")
        );
        assert_eq!(
            pages.editor_import_value("add_unambiguous", cx).as_deref(),
            Some("true")
        );
        assert_eq!(
            pages.editor_import_value("optimize", cx).as_deref(),
            Some("true")
        );
        assert_eq!(
            pages.editor_import_rows("static", cx),
            vec![
                "-java.util.Objects.requireNonNull*".to_string(),
                "java.util.Objects".to_string()
            ]
        );
        assert_eq!(
            pages.editor_import_row_scope("static", 0, cx),
            Some("Project")
        );
        assert_eq!(pages.editor_import_row_scope("static", 1, cx), Some("IDE"));
        assert_eq!(
            pages.editor_import_rows("exclude", cx),
            vec![
                String::new(),
                "bad name".to_string(),
                "com.example.*".to_string()
            ]
        );
        assert_eq!(pages.editor_import_row_scope("exclude", 0, cx), Some("IDE"));
        assert_eq!(pages.editor_import_row_scope("exclude", 1, cx), Some("IDE"));
        assert_eq!(
            pages.editor_import_row_scope("exclude", 2, cx),
            Some("Project")
        );
        assert_eq!(pages.editor_import_selected("static", cx), None);
        assert_eq!(pages.editor_import_selected("exclude", cx), None);
    })
    .unwrap();
}

#[gpui_kit::test]
fn editor_import_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/editor.general.import.png`（884×692，页面原点 272,85）。
    let (handle, view, _pages) = open_editor_import_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("editor.general.import")
        }),
        Some(582.)
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-editor-general-import-page")
            .expect("自动导入页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (582., 590.)
        );

        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-xml-header"),
            (0., 1., 582., 16.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-show-xml-tooltip"
            ),
            (24., 29., 16., 16.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-java-header"),
            (0., 79., 582., 16.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-classes"),
            (211., 107., 16., 16.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-static-fields"
            ),
            (294., 107., 16., 16.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-insert-on-paste"
            ),
            (170., 136., 86., 28.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-add-unambiguous"
            ),
            (24., 176., 16., 16.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-help-add-unambiguous"
            ),
            (269., 177., 14., 14.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-optimize"),
            (24., 205., 16., 16.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-help-optimize"
            ),
            (214., 206., 14., 14.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-project-icon"
            ),
            (235., 209., 9., 9.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-static-label"
            ),
            (24., 234., 558., 16.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-static-box"),
            (24., 257., 558., 117.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-static-toolbar"
            ),
            (25., 258., 556., 25.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-static-add"),
            (26., 258., 24., 24.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-static-remove"
            ),
            (52., 258., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-static-body"),
            (25., 283., 556., 90.)
        );
        let static_empty = rel_bounds(
            window,
            ox,
            oy,
            "settings-editor-general-import-static-empty",
        );
        assert_eq!((static_empty.1, static_empty.3), (308., 16.));
        assert!((static_empty.0 + static_empty.2 / 2. - 302.5).abs() <= 1.0);
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-static-comment"
            ),
            (24., 380., 558., 30.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-exclude-label"
            ),
            (24., 424., 558., 16.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-exclude-box"),
            (24., 447., 558., 117.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-exclude-toolbar"
            ),
            (25., 448., 556., 25.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-editor-general-import-exclude-add"),
            (26., 448., 24., 24.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-exclude-remove"
            ),
            (52., 448., 24., 24.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-exclude-body"
            ),
            (25., 473., 556., 90.)
        );
        let exclude_empty = rel_bounds(
            window,
            ox,
            oy,
            "settings-editor-general-import-exclude-empty",
        );
        assert_eq!((exclude_empty.1, exclude_empty.3), (498., 16.));
        assert!((exclude_empty.0 + exclude_empty.2 / 2. - 302.5).abs() <= 1.0);
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-exclude-comment"
            ),
            (24., 570., 558., 15.)
        );

        // 页面 `isProjectLevel() == false`：页头与侧栏均无工程作用域图标。
        assert!(window.try_find("settings-header-scope").is_none());
        assert!(
            window
                .try_find("settings-scope-editor.general.import")
                .is_none()
        );

        // 有行状态：行高 24、行顶与表体顶对齐（y283），名称列宽 460、Scope 列宽 96。
        click(cx, window, "settings-editor-general-import-static-add");
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-static-row-0"
            ),
            (25., 283., 556., 24.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-editor-general-import-static-scope-0"
            ),
            (485., 283., 96., 24.)
        );
    })
    .unwrap();
}
