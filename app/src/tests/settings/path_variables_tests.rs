use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, point, px,
    size,
};
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::ui::SettingsView;

fn system_display(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_path_variables_window(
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
        view.update(cx, |view, cx| view.select_page("path-variables", true, cx));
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

fn open_path_variables_window(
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
        "keyide-settings-path-variables-{}-{tag}",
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
    add_path_variables_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn persisted_user_macros(cx: &mut gpui_kit::App) -> keyide_platform::serde_json::Value {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw("idea.settings.path-variables.user_macros")
        .unwrap_or(json!({}))
}

fn persisted_ignored(cx: &mut gpui_kit::App) -> keyide_platform::serde_json::Value {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw("idea.settings.path-variables.ignored_variables")
        .unwrap_or(json!([]))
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
fn path_variables_page_add_edit_remove_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_path_variables_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-path-variables-page").is_some());
        for id in [
            "settings-path-variables-box",
            "settings-path-variables-toolbar",
            "settings-path-variables-add",
            "settings-path-variables-remove",
            "settings-path-variables-edit",
            "settings-path-variables-header",
            "settings-path-variables-divider",
            "settings-path-variables-header-name",
            "settings-path-variables-header-value",
            "settings-path-variables-body",
            "settings-path-variables-empty",
            "settings-path-variables-ignored-label",
            "settings-path-variables-ignored-input",
            "settings-path-variables-ignored-helper",
        ] {
            assert!(window.try_find(id).is_some(), "缺少路径变量页控件 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 0);
            assert_eq!(pages.path_variables_selected(cx), None);
            assert!(!pages.path_variables_is_dirty(cx));
            assert!(!pages.path_variables_dialog_open(cx));
            let ignored = pages
                .path_variables_input("ignored", cx)
                .expect("忽略的变量输入");
            assert_eq!(ignored.read(cx).value().as_ref(), "");
        }

        // 空态禁用按钮点击无效。
        window.click("settings-path-variables-remove", cx);
        window.click("settings-path-variables-edit", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 0);
        assert!(!pages_entity.read(cx).path_variables_dialog_open(cx));

        // 打开添加对话框后取消不产生条目。
        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_dialog_title(cx), Some("添加变量"));
        }
        for id in [
            "settings-path-variables-dialog",
            "settings-path-variables-dialog-title",
            "settings-path-variables-dialog-name-label",
            "settings-path-variables-dialog-name",
            "settings-path-variables-dialog-value-label",
            "settings-path-variables-dialog-value",
            "settings-path-variables-dialog-cancel",
            "settings-path-variables-dialog-ok",
        ] {
            assert!(window.try_find(id).is_some(), "缺少路径变量对话框 {id}");
        }
        window.click("settings-path-variables-dialog-cancel", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).path_variables_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 0);

        // 添加 MAVEN_REPOSITORY：确认后按名称排序并选中新增行。
        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        name_input.update(cx, |input, cx| {
            input.set_value("MAVEN_REPOSITORY", window, cx)
        });
        value_input.update(cx, |input, cx| {
            input.set_value("C:\\Users\\ASUS\\.m2\\repository", window, cx)
        });
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(pages.path_variables_selected(cx), Some(0));
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some((
                    "MAVEN_REPOSITORY".to_string(),
                    "C:\\Users\\ASUS\\.m2\\repository".to_string()
                ))
            );
            assert!(pages.path_variables_is_dirty(cx));
        }
        assert!(window.try_find("settings-path-variables-row-0").is_some());
        assert!(!window.try_find("settings-path-variables-empty").is_some());

        // 添加 APP_HOME（按名称排在前面），选中新行。
        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        name_input.update(cx, |input, cx| input.set_value("APP_HOME", window, cx));
        value_input.update(cx, |input, cx| {
            input.set_value("C:\\Apps\\home\\", window, cx)
        });
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 2);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("APP_HOME".to_string(), "C:\\Apps\\home\\".to_string()))
            );
            assert_eq!(
                pages.path_variables_item(1, cx),
                Some((
                    "MAVEN_REPOSITORY".to_string(),
                    "C:\\Users\\ASUS\\.m2\\repository".to_string()
                ))
            );
            assert_eq!(pages.path_variables_selected(cx), Some(0));
        }

        // 重名与系统宏：添加时 OK 可用但确认报「名称为 X 的变量已存在」，修改名称后错误消失。
        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        name_input.update(cx, |input, cx| input.set_value("APP_HOME", window, cx));
        value_input.update(cx, |input, cx| input.set_value("C:\\X", window, cx));
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.path_variables_dialog_open(cx));
            assert_eq!(
                pages.path_variables_dialog_error(cx),
                Some("名称为 APP_HOME 的变量已存在".to_string())
            );
            assert_eq!(pages.path_variables_len(cx), 2);
        }
        assert!(
            window
                .try_find("settings-path-variables-dialog-error")
                .is_some()
        );
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        name_input.update(cx, |input, cx| input.set_value("USER_HOME", window, cx));
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).path_variables_dialog_error(cx),
            Some("名称为 USER_HOME 的变量已存在".to_string())
        );
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        name_input.update(cx, |input, cx| input.set_value("MY_VAR", window, cx));
        value_input.update(cx, |input, cx| input.set_value("D:\\Data\\", window, cx));
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_len(cx), 3);
            assert_eq!(
                pages.path_variables_item(2, cx),
                Some(("MY_VAR".to_string(), "D:\\Data\\".to_string()))
            );
            assert_eq!(pages.path_variables_selected(cx), Some(2));
        }

        // 编辑 MAVEN_REPOSITORY：预填当前名称与值，保存后替换并保持原下标选中。
        window.click("settings-path-variables-row-1", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).path_variables_selected(cx), Some(1));
        window.click("settings-path-variables-edit", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_dialog_title(cx), Some("编辑变量"));
            assert_eq!(
                pages
                    .path_variables_input("dialog_name", cx)
                    .expect("名称输入")
                    .read(cx)
                    .value()
                    .as_ref(),
                "MAVEN_REPOSITORY"
            );
            assert_eq!(
                pages
                    .path_variables_input("dialog_value", cx)
                    .expect("值输入")
                    .read(cx)
                    .value()
                    .as_ref(),
                "C:\\Users\\ASUS\\.m2\\repository"
            );
        }
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        value_input.update(cx, |input, cx| {
            input.set_value("E:\\m2\\repo\\", window, cx)
        });
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 3);
            assert_eq!(
                pages.path_variables_item(1, cx),
                Some(("MAVEN_REPOSITORY".to_string(), "E:\\m2\\repo\\".to_string()))
            );
            assert_eq!(pages.path_variables_selected(cx), Some(1));
        }

        // 移除选中行：优先选中原下标，尾部则选末行。
        window.click("settings-path-variables-remove", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 2);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("APP_HOME".to_string(), "C:\\Apps\\home\\".to_string()))
            );
            assert_eq!(
                pages.path_variables_item(1, cx),
                Some(("MY_VAR".to_string(), "D:\\Data\\".to_string()))
            );
            assert_eq!(pages.path_variables_selected(cx), Some(1));
        }
        window.click("settings-path-variables-row-0", cx);
        window.render_frame(cx);
        window.click("settings-path-variables-remove", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("MY_VAR".to_string(), "D:\\Data\\".to_string()))
            );
            assert_eq!(pages.path_variables_selected(cx), Some(0));
        }

        // 忽略的变量：`;` 分隔、丢弃空段并 trim；Apply 持久化归一化路径与忽略列表。
        let ignored_input = pages_entity
            .read(cx)
            .path_variables_input("ignored", cx)
            .expect("忽略的变量输入");
        ignored_input.update(cx, |input, cx| {
            input.set_value("FOO; BAR ;;BAZ;", window, cx)
        });
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_is_dirty(cx));
            assert_eq!(pages.path_variables_selected(cx), None);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("MY_VAR".to_string(), system_display("D:/Data")))
            );
        }
        assert_eq!(persisted_user_macros(cx), json!({"MY_VAR": "D:/Data"}));
        assert_eq!(persisted_ignored(cx), json!(["FOO", "BAR", "BAZ"]));

        // 修改后放弃草稿恢复已保存值与输入框文本。
        let ignored_input = pages_entity
            .read(cx)
            .path_variables_input("ignored", cx)
            .expect("忽略的变量输入");
        ignored_input.update(cx, |input, cx| input.set_value("CHANGED", window, cx));
        window.render_frame(cx);
        assert!(pages_entity.read(cx).path_variables_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("path-variables", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_is_dirty(cx));
            assert_eq!(pages.path_variables_selected(cx), None);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("MY_VAR".to_string(), system_display("D:/Data")))
            );
            assert_eq!(
                pages
                    .path_variables_input("ignored", cx)
                    .expect("忽略的变量输入")
                    .read(cx)
                    .value()
                    .as_ref(),
                "FOO;BAR;BAZ"
            );
        }
    })
    .unwrap();

    // 重开窗口读回 Application 作用域持久化值。
    let (handle2, _view2, pages2) = add_path_variables_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let pages = pages2.read(cx);
        assert_eq!(pages.path_variables_len(cx), 1);
        assert_eq!(pages.path_variables_selected(cx), None);
        assert!(!pages.path_variables_is_dirty(cx));
        assert_eq!(
            pages.path_variables_item(0, cx),
            Some(("MY_VAR".to_string(), system_display("D:/Data")))
        );
        assert_eq!(
            pages
                .path_variables_input("ignored", cx)
                .expect("忽略的变量输入")
                .read(cx)
                .value()
                .as_ref(),
            "FOO;BAR;BAZ"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn path_variables_dialog_validation_ignored_parsing_and_schema(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_path_variables_window(cx, 1040., 800., "validation");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        // OK 启用条件：名称匹配宏模式 + 值非空且不为 `/`。
        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        name_input.update(cx, |input, cx| input.set_value("$BAD", window, cx));
        value_input.update(cx, |input, cx| {
            input.set_value("C:\\Temp\\good", window, cx)
        });
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).path_variables_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 0);

        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        name_input.update(cx, |input, cx| input.set_value("GOOD", window, cx));
        value_input.update(cx, |input, cx| input.set_value("   ", window, cx));
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).path_variables_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 0);

        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        value_input.update(cx, |input, cx| input.set_value("/", window, cx));
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).path_variables_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 0);

        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        value_input.update(cx, |input, cx| {
            input.set_value("C:\\Temp\\good", window, cx)
        });
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("GOOD".to_string(), "C:\\Temp\\good".to_string()))
            );
        }

        // 编辑时系统宏名不可用（OK 禁用），改名后可保存；遮罩点击取消不修改。
        window.click("settings-path-variables-row-0", cx);
        window.render_frame(cx);
        window.click("settings-path-variables-edit", cx);
        window.render_frame(cx);
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        name_input.update(cx, |input, cx| input.set_value("PROJECT_DIR", window, cx));
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.path_variables_dialog_open(cx));
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("GOOD".to_string(), "C:\\Temp\\good".to_string()))
            );
        }
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        name_input.update(cx, |input, cx| input.set_value("GOOD2", window, cx));
        value_input.update(cx, |input, cx| {
            input.set_value("C:\\Temp\\good2", window, cx)
        });
        window.render_frame(cx);
        window.click_at(
            "settings-path-variables-dialog-backdrop",
            point(px(5.), px(5.)),
            cx,
        );
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).path_variables_dialog_open(cx));
        assert_eq!(
            pages_entity.read(cx).path_variables_item(0, cx),
            Some(("GOOD".to_string(), "C:\\Temp\\good".to_string()))
        );

        // 忽略列表解析：尾部/中间空段丢弃、逐段 trim，与持久值等价不脏。
        let ignored_input = pages_entity
            .read(cx)
            .path_variables_input("ignored", cx)
            .expect("忽略的变量输入");
        ignored_input.update(cx, |input, cx| {
            input.set_value("FOO; BAR ;;BAZ;", window, cx)
        });
        window.render_frame(cx);
        assert!(pages_entity.read(cx).path_variables_is_dirty(cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted_ignored(cx), json!(["FOO", "BAR", "BAZ"]));
        assert!(!pages_entity.read(cx).path_variables_is_dirty(cx));

        let ignored_input = pages_entity
            .read(cx)
            .path_variables_input("ignored", cx)
            .expect("忽略的变量输入");
        ignored_input.update(cx, |input, cx| {
            input.set_value(" FOO ;BAR;BAZ;", window, cx)
        });
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).path_variables_is_dirty(cx));

        // 非法层级/类型被 schema 拒绝；合法预置值在重载后按名称排序并展示系统分隔符。
        {
            let application = keyide_ui::api::host::host_application(cx).expect("应用");
            let service = application.settings_service();
            assert!(
                service
                    .set_raw(
                        "idea.settings.path-variables.user_macros",
                        SettingScope::Application,
                        json!(["A=B"])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        "idea.settings.path-variables.user_macros",
                        SettingScope::Application,
                        json!({"A": 5})
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        "idea.settings.path-variables.ignored_variables",
                        SettingScope::Application,
                        json!("FOO")
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        "idea.settings.path-variables.ignored_variables",
                        SettingScope::Application,
                        json!([1])
                    )
                    .is_err()
            );
            service
                .set_raw(
                    "idea.settings.path-variables.user_macros",
                    SettingScope::Application,
                    json!({"B_VAR": "C:/b", "A_VAR": "C:/a/b/"}),
                )
                .expect("写入合法路径变量");
            service
                .set_raw(
                    "idea.settings.path-variables.ignored_variables",
                    SettingScope::Application,
                    json!(["Y", "Z"]),
                )
                .expect("写入合法忽略变量");
        }
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("path-variables", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 2);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("A_VAR".to_string(), system_display("C:/a/b/")))
            );
            assert_eq!(
                pages.path_variables_item(1, cx),
                Some(("B_VAR".to_string(), system_display("C:/b")))
            );
            assert_eq!(pages.path_variables_selected(cx), None);
            assert!(!pages.path_variables_is_dirty(cx));
            assert_eq!(
                pages
                    .path_variables_input("ignored", cx)
                    .expect("忽略的变量输入")
                    .read(cx)
                    .value()
                    .as_ref(),
                "Y;Z"
            );
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn path_variables_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/path-variables.png`（884×692，页面原点 272,85）。
    let (handle, view, pages_entity) = open_path_variables_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("path-variables")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-path-variables-page")
            .expect("路径变量页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-box"),
            (0., 0., 596., 479.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-toolbar"),
            (1., 1., 594., 25.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-add"),
            (2., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-remove"),
            (28., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-edit"),
            (54., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-header"),
            (1., 26., 594., 25.)
        );
        let header_name = rel_bounds(window, ox, oy, "settings-path-variables-header-name");
        assert_eq!(
            (header_name.0, header_name.1, header_name.3),
            (9., 26., 24.)
        );
        let header_value = rel_bounds(window, ox, oy, "settings-path-variables-header-value");
        assert_eq!(
            (header_value.0, header_value.1, header_value.3),
            (306., 26., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-divider"),
            (298., 27., 1., 23.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-body"),
            (1., 51., 594., 427.)
        );
        let empty = rel_bounds(window, ox, oy, "settings-path-variables-empty");
        assert_eq!((empty.1, empty.3), (188., 16.));
        assert!((empty.0 + empty.2 / 2. - 298.).abs() <= 1.0);

        let ignored_label = rel_bounds(window, ox, oy, "settings-path-variables-ignored-label");
        assert_eq!(
            (ignored_label.0, ignored_label.1, ignored_label.3),
            (0., 491., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-ignored-input"),
            (114., 491., 482., 28.)
        );
        let helper = rel_bounds(window, ox, oy, "settings-path-variables-ignored-helper");
        assert_eq!((helper.0, helper.1, helper.3), (114., 526., 16.));

        // 添加一行后：行顶与表体顶对齐（y51），行高 24、内宽 594。
        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        let name_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_name", cx)
            .expect("名称输入");
        let value_input = pages_entity
            .read(cx)
            .path_variables_input("dialog_value", cx)
            .expect("值输入");
        name_input.update(cx, |input, cx| {
            input.set_value("MAVEN_REPOSITORY", window, cx)
        });
        value_input.update(cx, |input, cx| {
            input.set_value("C:\\Users\\ASUS\\.m2\\repository", window, cx)
        });
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-path-variables-row-0"),
            (1., 51., 594., 24.)
        );
    })
    .unwrap();
}
