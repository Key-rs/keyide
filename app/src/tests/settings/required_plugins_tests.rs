use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::serde_json::json;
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

fn add_required_plugins_window(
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
            view.select_page("required-plugins", true, cx)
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

fn open_required_plugins_window(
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
        "keyide-settings-required-plugins-{}-{tag}",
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
    add_required_plugins_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn required_plugins_persisted(cx: &mut gpui_kit::App) -> keyide_platform::serde_json::Value {
    let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
    project
        .settings_service()
        .get_raw_in(
            "idea.settings.required-plugins.dependencies",
            SettingScope::Project,
        )
        .expect("读取必需插件设置")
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
fn required_plugins_page_dialog_versions_edit_remove_apply_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_required_plugins_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-required-plugins-page").is_some());
        for id in [
            "settings-required-plugins-title",
            "settings-required-plugins-box",
            "settings-required-plugins-toolbar",
            "settings-required-plugins-add",
            "settings-required-plugins-remove",
            "settings-required-plugins-edit",
            "settings-required-plugins-empty",
        ] {
            assert!(window.try_find(id).is_some(), "缺少必需插件页控件 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.required_plugins_len(cx), 0);
            assert_eq!(pages.required_plugins_selected(cx), None);
            assert!(!pages.required_plugins_is_dirty(cx));
            assert!(!pages.required_plugins_dialog_open(cx));
        }

        // 空态点击禁用的移除/编辑按钮不产生条目。
        window.click("settings-required-plugins-remove", cx);
        window.click("settings-required-plugins-edit", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).required_plugins_len(cx), 0);
        assert!(!pages_entity.read(cx).required_plugins_dialog_open(cx));

        // + 打开「必需插件」对话框：默认选中真实插件目录首项 CMake，OK 可用。
        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.required_plugins_dialog_open(cx));
            assert_eq!(
                pages.required_plugins_dialog_selected_plugin(cx),
                Some("cmake".to_string())
            );
        }
        for id in [
            "settings-required-plugins-dialog",
            "settings-required-plugins-dialog-plugin-label",
            "settings-required-plugins-dialog-plugin",
            "settings-required-plugins-dialog-min-label",
            "settings-required-plugins-dialog-min-version",
            "settings-required-plugins-dialog-max-label",
            "settings-required-plugins-dialog-max-version",
            "settings-required-plugins-dialog-cancel",
            "settings-required-plugins-dialog-ok",
        ] {
            assert!(window.try_find(id).is_some(), "缺少必需插件对话框 {id}");
        }
        let min_input = pages_entity
            .read(cx)
            .required_plugins_input("min", cx)
            .expect("最低版本输入");
        let max_input = pages_entity
            .read(cx)
            .required_plugins_input("max", cx)
            .expect("最高版本输入");
        min_input.update(cx, |input, cx| input.set_value("1.2", window, cx));
        max_input.update(cx, |input, cx| input.set_value("2.0", window, cx));
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.required_plugins_dialog_open(cx));
            assert_eq!(pages.required_plugins_len(cx), 1);
            assert_eq!(pages.required_plugins_selected(cx), Some(0));
            assert_eq!(
                pages.required_plugins_item(0, cx),
                Some((
                    "cmake".to_string(),
                    Some("1.2".to_string()),
                    Some("2.0".to_string())
                ))
            );
            assert_eq!(
                pages.required_plugins_row_text(0, cx).as_deref(),
                Some("CMake，'1.2' 和 '2.0' 之间的版本")
            );
            assert!(pages.required_plugins_is_dirty(cx));
        }
        assert!(window.try_find("settings-required-plugins-row-0").is_some());
        assert!(!window.try_find("settings-required-plugins-empty").is_some());

        // 通过插件下拉选择真实插件 Git（仅最低版本）与 Terminal（仅最高版本）、Platform（精确版本）。
        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-plugin", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-required-plugins-dialog-plugin-dropdown")
                .is_some()
        );
        for id in [
            "settings-required-plugins-dialog-plugin-option-cmake",
            "settings-required-plugins-dialog-plugin-option-git",
            "settings-required-plugins-dialog-plugin-option-vcs-github",
            "settings-required-plugins-dialog-plugin-option-platform",
            "settings-required-plugins-dialog-plugin-option-terminal",
        ] {
            assert!(window.try_find(id).is_some(), "缺少插件选项 {id}");
        }
        window.click("settings-required-plugins-dialog-plugin-option-git", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.required_plugins_dialog_selected_plugin(cx),
                Some("git".to_string())
            );
        }
        let git_min = pages_entity
            .read(cx)
            .required_plugins_input("min", cx)
            .expect("最低版本输入");
        let git_max = pages_entity
            .read(cx)
            .required_plugins_input("max", cx)
            .expect("最高版本输入");
        git_min.update(cx, |input, cx| input.set_value("2.0", window, cx));
        git_max.update(cx, |input, cx| input.set_value("", window, cx));
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .required_plugins_row_text(1, cx)
                .as_deref(),
            Some("Git，版本至少为 '2.0'")
        );

        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-plugin", cx);
        window.render_frame(cx);
        window.click(
            "settings-required-plugins-dialog-plugin-option-terminal",
            cx,
        );
        window.render_frame(cx);
        let min_input = pages_entity
            .read(cx)
            .required_plugins_input("min", cx)
            .expect("最低版本输入");
        let max_input = pages_entity
            .read(cx)
            .required_plugins_input("max", cx)
            .expect("最高版本输入");
        min_input.update(cx, |input, cx| input.set_value("", window, cx));
        max_input.update(cx, |input, cx| input.set_value("3.0", window, cx));
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .required_plugins_row_text(2, cx)
                .as_deref(),
            Some("Terminal，版本最高为 '3.0'")
        );

        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-plugin", cx);
        window.render_frame(cx);
        window.click(
            "settings-required-plugins-dialog-plugin-option-platform",
            cx,
        );
        window.render_frame(cx);
        let min_input = pages_entity
            .read(cx)
            .required_plugins_input("min", cx)
            .expect("最低版本输入");
        let max_input = pages_entity
            .read(cx)
            .required_plugins_input("max", cx)
            .expect("最高版本输入");
        min_input.update(cx, |input, cx| input.set_value("1.5", window, cx));
        max_input.update(cx, |input, cx| input.set_value("1.5", window, cx));
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .required_plugins_row_text(3, cx)
                .as_deref(),
            Some("Platform，版本 '1.5'")
        );
        assert_eq!(pages_entity.read(cx).required_plugins_len(cx), 4);

        // 编辑第一条（CMake）：编辑按钮预填原值；确认后同 plugin_id 旧项被替换并追加到末尾。
        window.click("settings-required-plugins-row-0", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).required_plugins_selected(cx), Some(0));
        window.click("settings-required-plugins-edit", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.required_plugins_dialog_open(cx));
            assert_eq!(
                pages.required_plugins_dialog_selected_plugin(cx),
                Some("cmake".to_string())
            );
            assert_eq!(
                pages
                    .required_plugins_input("min", cx)
                    .unwrap()
                    .read(cx)
                    .value(),
                "1.2"
            );
            assert_eq!(
                pages
                    .required_plugins_input("max", cx)
                    .unwrap()
                    .read(cx)
                    .value(),
                "2.0"
            );
        }
        let min_input = pages_entity
            .read(cx)
            .required_plugins_input("min", cx)
            .expect("最低版本输入");
        let max_input = pages_entity
            .read(cx)
            .required_plugins_input("max", cx)
            .expect("最高版本输入");
        min_input.update(cx, |input, cx| input.set_value("1.5", window, cx));
        max_input.update(cx, |input, cx| input.set_value("1.5", window, cx));
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.required_plugins_len(cx), 4);
            assert_eq!(pages.required_plugins_selected(cx), Some(3));
            assert_eq!(
                pages.required_plugins_item(0, cx),
                Some(("git".to_string(), Some("2.0".to_string()), None))
            );
            assert_eq!(
                pages.required_plugins_item(3, cx),
                Some((
                    "cmake".to_string(),
                    Some("1.5".to_string()),
                    Some("1.5".to_string())
                ))
            );
            assert_eq!(
                pages.required_plugins_row_text(3, cx).as_deref(),
                Some("CMake，版本 '1.5'")
            );
        }

        // 再次打开对话框后取消，不改变草稿。
        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-cancel", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).required_plugins_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).required_plugins_len(cx), 4);

        // Apply 持久化到 Project 作用域并按 plugin_id 排序。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).required_plugins_is_dirty(cx));
        assert_eq!(
            required_plugins_persisted(cx),
            json!([
                {
                    "plugin_id": "cmake",
                    "min_version": "1.5",
                    "max_version": "1.5"
                },
                {
                    "plugin_id": "git",
                    "min_version": "2.0",
                    "max_version": null
                },
                {
                    "plugin_id": "platform",
                    "min_version": "1.5",
                    "max_version": "1.5"
                },
                {
                    "plugin_id": "terminal",
                    "min_version": null,
                    "max_version": "3.0"
                }
            ])
        );
        // Apply 后内存列表也按管理器排序，选中项按身份保留（CMake 移到 index 2）。
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.required_plugins_item(0, cx),
                Some((
                    "cmake".to_string(),
                    Some("1.5".to_string()),
                    Some("1.5".to_string())
                ))
            );
            assert_eq!(pages.required_plugins_selected(cx), Some(0));
        }

        // schema 校验：非法层级/类型被拒绝。
        {
            let project = keyide_ui::api::host::host_project(cx).expect("已打开工程");
            let service = project.settings_service();
            assert!(
                service
                    .set_raw(
                        "idea.settings.required-plugins.dependencies",
                        SettingScope::Project,
                        json!([{"plugin_id": 5, "min_version": null, "max_version": null}])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        "idea.settings.required-plugins.dependencies",
                        SettingScope::Project,
                        json!([{"plugin_id": "x", "min_version": 1.2, "max_version": null}])
                    )
                    .is_err()
            );
        }

        // 放弃草稿恢复已保存列表（按持久化排序后的顺序），选中清空。
        window.click("settings-required-plugins-row-1", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-remove", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).required_plugins_len(cx), 3);
        assert!(pages_entity.read(cx).required_plugins_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("required-plugins", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.required_plugins_len(cx), 4);
            assert_eq!(pages.required_plugins_selected(cx), None);
            assert!(!pages.required_plugins_is_dirty(cx));
            assert_eq!(
                pages.required_plugins_item(0, cx),
                Some((
                    "cmake".to_string(),
                    Some("1.5".to_string()),
                    Some("1.5".to_string())
                ))
            );
        }
    })
    .unwrap();

    // 重开窗口读回 Project 作用域持久化值。
    let (handle2, _view2, pages2) = add_required_plugins_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let pages = pages2.read(cx);
        assert_eq!(pages.required_plugins_len(cx), 4);
        assert_eq!(pages.required_plugins_selected(cx), None);
        assert!(!pages.required_plugins_is_dirty(cx));
        assert_eq!(
            pages.required_plugins_item(0, cx),
            Some((
                "cmake".to_string(),
                Some("1.5".to_string()),
                Some("1.5".to_string())
            ))
        );
        assert_eq!(
            pages.required_plugins_item(3, cx),
            Some(("terminal".to_string(), None, Some("3.0".to_string())))
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn required_plugins_cancel_trim_replace_and_empty_apply(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) = open_required_plugins_window(cx, 1040., 800., "empty");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // 打开后取消不产生任何条目。
        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-cancel", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).required_plugins_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).required_plugins_len(cx), 0);
        assert!(!pages_entity.read(cx).required_plugins_is_dirty(cx));

        // 添加后立即移除：集合与基线一致，不脏。
        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).required_plugins_item(0, cx),
            Some(("cmake".to_string(), None, None))
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .required_plugins_row_text(0, cx)
                .as_deref(),
            Some("CMake")
        );
        assert!(pages_entity.read(cx).required_plugins_is_dirty(cx));
        window.click("settings-required-plugins-remove", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).required_plugins_len(cx), 0);
        assert!(!pages_entity.read(cx).required_plugins_is_dirty(cx));

        // 添加并 Apply：无条件版本持久化为 null。
        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            required_plugins_persisted(cx),
            json!([{
                "plugin_id": "cmake",
                "min_version": null,
                "max_version": null
            }])
        );

        // 双击行打开编辑对话框并预填；空白最低版本 trim 为 null，最高版本 trim 后保留。
        window.double_click("settings-required-plugins-row-0", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).required_plugins_dialog_open(cx));
        assert_eq!(
            pages_entity
                .read(cx)
                .required_plugins_dialog_selected_plugin(cx),
            Some("cmake".to_string())
        );
        let min_input = pages_entity
            .read(cx)
            .required_plugins_input("min", cx)
            .expect("最低版本输入");
        let max_input = pages_entity
            .read(cx)
            .required_plugins_input("max", cx)
            .expect("最高版本输入");
        min_input.update(cx, |input, cx| input.set_value("   ", window, cx));
        max_input.update(cx, |input, cx| input.set_value(" 2.0 ", window, cx));
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.required_plugins_len(cx), 1);
            assert_eq!(
                pages.required_plugins_item(0, cx),
                Some(("cmake".to_string(), None, Some("2.0".to_string())))
            );
            assert_eq!(
                pages.required_plugins_row_text(0, cx).as_deref(),
                Some("CMake，版本最高为 '2.0'")
            );
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            required_plugins_persisted(cx),
            json!([{
                "plugin_id": "cmake",
                "min_version": null,
                "max_version": "2.0"
            }])
        );

        // 移除并 Apply：持久化空数组。
        window.click("settings-required-plugins-row-0", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-remove", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).required_plugins_len(cx), 0);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(required_plugins_persisted(cx), json!([]));
        assert!(window.try_find("settings-required-plugins-empty").is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn required_plugins_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/required-plugins.png`（884×692，页面原点 272,85）与实时
    // IDEA 添加依赖后的列表行（行高 24、图标左距 7、文字间距 3、选中行 #2A4371）。
    let (handle, view, _pages) = open_required_plugins_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("required-plugins")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-required-plugins-page")
            .expect("必需插件页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |id: &'static str| rel_bounds(window, ox, oy, id);
        assert_eq!(rel("settings-required-plugins-title"), (1., 1., 596., 34.));
        assert_eq!(rel("settings-required-plugins-box"), (0., 43., 596., 497.));
        assert_eq!(
            rel("settings-required-plugins-toolbar"),
            (1., 44., 594., 25.)
        );
        assert_eq!(rel("settings-required-plugins-add"), (2., 44., 24., 24.));
        assert_eq!(
            rel("settings-required-plugins-remove"),
            (28., 44., 24., 24.)
        );
        assert_eq!(rel("settings-required-plugins-edit"), (54., 44., 24., 24.));
        let empty = rel("settings-required-plugins-empty");
        assert_eq!((empty.1, empty.3), (221., 16.));
        assert!((empty.0 + empty.2 / 2. - 298.).abs() <= 1.0);

        // 对话框与插件下拉几何。
        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-required-plugins-dialog"),
            (88., 40., 420., 236.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-required-plugins-dialog-plugin"),
            (193., 77., 302., 28.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-required-plugins-dialog-min-version"
            ),
            (193., 113., 302., 28.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-required-plugins-dialog-max-version"
            ),
            (193., 149., 302., 28.)
        );
        window.click("settings-required-plugins-dialog-plugin", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-required-plugins-dialog-plugin-dropdown"
            ),
            (193., 106., 302., 168.)
        );
        window.click("settings-required-plugins-dialog-plugin", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-cancel", cx);
        window.render_frame(cx);

        // 添加依赖后的列表行：盒内列表区顶 4px，行高 24，贯穿内宽。
        window.click("settings-required-plugins-add", cx);
        window.render_frame(cx);
        window.click("settings-required-plugins-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-required-plugins-row-0"),
            (1., 73., 594., 24.)
        );
    })
    .unwrap();
}
