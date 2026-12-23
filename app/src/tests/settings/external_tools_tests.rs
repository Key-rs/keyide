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

const GROUPS_KEY: &str = "idea.settings.tools.external-tools.groups";

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_external_tools_window(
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
            view.select_page("tools.external-tools", true, cx)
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

fn open_external_tools_window(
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
        "keyide-settings-external-tools-{}-{tag}",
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
    add_external_tools_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn persisted_groups(cx: &mut gpui_kit::App) -> Value {
    let application = keyide_ui::api::host::host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw(GROUPS_KEY)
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

fn set_input(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    value: &str,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let input = pages
        .read(cx)
        .external_tools_input(field, cx)
        .unwrap_or_else(|| panic!("缺少外部工具输入框 {field}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

fn input_value(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    cx: &gpui_kit::App,
) -> String {
    pages
        .read(cx)
        .external_tools_input(field, cx)
        .unwrap_or_else(|| panic!("缺少外部工具输入框 {field}"))
        .read(cx)
        .value()
        .to_string()
}

fn ensure_advanced_expanded(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    if !pages.read(cx).external_tools_dialog_advanced_expanded(cx) {
        window.click("settings-external-tools-dialog-advanced", cx);
        window.render_frame(cx);
    }
}

#[gpui_kit::test]
fn external_tools_page_add_edit_copy_toggle_move_remove_apply_persist_and_reset(
    cx: &mut TestAppContext,
) {
    let (handle, view, pages_entity) = open_external_tools_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-external-tools-page").is_some());
        for id in [
            "settings-external-tools-box",
            "settings-external-tools-toolbar",
            "settings-external-tools-add",
            "settings-external-tools-remove",
            "settings-external-tools-edit",
            "settings-external-tools-move-up",
            "settings-external-tools-move-down",
            "settings-external-tools-copy",
            "settings-external-tools-body",
            "settings-external-tools-empty",
        ] {
            assert!(window.try_find(id).is_some(), "缺少外部工具页控件 {id}");
        }
        assert_eq!(
            window.find("settings-external-tools-empty").label(),
            Some("未配置外部工具")
        );
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 0);
            assert_eq!(pages.external_tools_selected(cx), None);
            assert!(!pages.external_tools_is_dirty(cx));
            assert!(!pages.external_tools_dialog_open(cx));
            assert!(!pages.external_tools_confirm_open(cx));
            assert_eq!(pages.external_tools_action_enabled("add", cx), Some(true));
            for action in ["remove", "edit", "move_up", "move_down", "copy"] {
                assert_eq!(
                    pages.external_tools_action_enabled(action, cx),
                    Some(false),
                    "空态 {action} 应禁用"
                );
            }
        }

        // 空态点击其余 5 个禁用按钮无效。
        for id in [
            "settings-external-tools-remove",
            "settings-external-tools-edit",
            "settings-external-tools-move-up",
            "settings-external-tools-move-down",
            "settings-external-tools-copy",
        ] {
            window.click(id, cx);
        }
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 0);
            assert!(!pages.external_tools_dialog_open(cx));
            assert!(!pages.external_tools_confirm_open(cx));
            assert!(!pages.external_tools_is_dirty(cx));
        }

        // ---------- 添加工具 1：校验、高级选项联动、⏎ 分隔筛选器 ----------
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        for id in [
            "settings-external-tools-dialog-layer",
            "settings-external-tools-dialog-backdrop",
            "settings-external-tools-dialog",
            "settings-external-tools-dialog-title",
            "settings-external-tools-dialog-name",
            "settings-external-tools-dialog-group",
            "settings-external-tools-dialog-group-toggle",
            "settings-external-tools-dialog-description",
            "settings-external-tools-dialog-section-tools",
            "settings-external-tools-dialog-program",
            "settings-external-tools-dialog-arguments",
            "settings-external-tools-dialog-working-directory",
            "settings-external-tools-dialog-advanced",
            "settings-external-tools-dialog-cancel",
            "settings-external-tools-dialog-ok",
        ] {
            assert!(window.try_find(id).is_some(), "缺少创建工具弹层 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert!(pages.external_tools_dialog_open(cx));
            assert_eq!(pages.external_tools_dialog_mode(cx), Some("add"));
            assert_eq!(pages.external_tools_dialog_title(cx), Some("创建工具"));
            assert!(!pages.external_tools_dialog_advanced_expanded(cx));
            assert_eq!(pages.external_tools_dialog_error(cx), None);
            assert_eq!(pages.external_tools_dialog_use_console(cx), Some(true));
            assert_eq!(pages.external_tools_dialog_show_stdout(cx), Some(false));
            assert_eq!(
                pages.external_tools_dialog_synchronize_after_run(cx),
                Some(true)
            );
        }
        assert_eq!(input_value(&pages_entity, "group", cx), "外部工具");

        // 名称为空 / 纯空白被阻止并显示「指定工具名称」。
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.external_tools_dialog_open(cx));
            assert_eq!(
                pages.external_tools_dialog_name_error(cx).as_deref(),
                Some("指定工具名称")
            );
            assert_eq!(pages.external_tools_group_count(cx), 0);
        }
        set_input(&pages_entity, "name", "   ", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.external_tools_dialog_open(cx));
            assert_eq!(
                pages.external_tools_dialog_name_error(cx).as_deref(),
                Some("指定工具名称")
            );
            assert_eq!(pages.external_tools_group_count(cx), 0);
            assert!(!pages.external_tools_is_dirty(cx));
        }

        // 展开高级选项，验证 useConsole 联动与禁用时保留值。
        window.click("settings-external-tools-dialog-advanced", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-external-tools-dialog-output-filters")
                .is_some()
        );
        assert_eq!(
            window
                .find("settings-external-tools-dialog-output-filters-helper")
                .label(),
            Some("每行都是一个正则表达式，可用的宏: $FILE_PATH$、$LINE$ 和 $COLUMN$")
        );
        window.click("settings-external-tools-dialog-stdout-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_show_stdout(cx),
            Some(true)
        );
        window.click("settings-external-tools-dialog-use-console-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_use_console(cx),
            Some(false)
        );
        // 禁用态点击 stdout/stderr 不改变且保留已选值。
        window.click("settings-external-tools-dialog-stdout-checkbox", cx);
        window.click("settings-external-tools-dialog-stderr-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_show_stdout(cx),
            Some(true)
        );
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_show_stderr(cx),
            Some(false)
        );
        window.click("settings-external-tools-dialog-use-console-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_use_console(cx),
            Some(true)
        );
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_show_stdout(cx),
            Some(true)
        );
        window.click("settings-external-tools-dialog-stdout-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_show_stdout(cx),
            Some(false)
        );

        // 输出筛选器缺少 $FILE_PATH$ 被阻止。
        set_input(&pages_entity, "name", " Tool One ", window, cx);
        set_input(&pages_entity, "output_filters", "not-a-macro", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.external_tools_dialog_open(cx));
            assert_eq!(
                pages.external_tools_dialog_filter_error(cx).as_deref(),
                Some("每个输出筛选器必须包含 $FILE_PATH$ 宏")
            );
            assert_eq!(pages.external_tools_group_count(cx), 0);
        }

        // 填入工具 1 全部字段；工作目录 \ 归一为 /，非空字段不 trim。
        set_input(&pages_entity, "description", "  desc one  ", window, cx);
        set_input(&pages_entity, "program", "cmd", window, cx);
        set_input(&pages_entity, "arguments", " /c echo hi ", window, cx);
        set_input(
            &pages_entity,
            "working_directory",
            "C:\\work\\dir",
            window,
            cx,
        );
        set_input(
            &pages_entity,
            "output_filters",
            "$FILE_PATH$:($LINE$)\u{23CE}$FILE_PATH$:($COLUMN$)",
            window,
            cx,
        );
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.external_tools_dialog_open(cx));
            assert_eq!(pages.external_tools_group_count(cx), 1);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("外部工具")
            );
            assert_eq!(
                pages.external_tools_tool_names(0, cx),
                vec![" Tool One ".to_string()]
            );
            assert_eq!(pages.external_tools_selected(cx), Some((0, Some(0))));
            assert!(pages.external_tools_is_dirty(cx));
            assert_eq!(
                pages.external_tools_tool_snapshot(0, 0, cx),
                Some((
                    Some(" Tool One ".to_string()),
                    Some("  desc one  ".to_string()),
                    true,
                    true,
                    false,
                    false,
                    true,
                    Some("C:/work/dir".to_string()),
                    Some("cmd".to_string()),
                    Some(" /c echo hi ".to_string()),
                    vec![
                        "$FILE_PATH$:($LINE$)".to_string(),
                        "$FILE_PATH$:($COLUMN$)".to_string()
                    ],
                ))
            );
        }
        assert!(!window.try_find("settings-external-tools-empty").is_some());

        // ---------- 添加工具 2 到新组「构建」 ----------
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "name", "Tool Two", window, cx);
        set_input(&pages_entity, "group", "构建", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 2);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("外部工具")
            );
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("构建")
            );
            assert_eq!(
                pages.external_tools_tool_names(1, cx),
                vec!["Tool Two".to_string()]
            );
            assert_eq!(pages.external_tools_selected(cx), Some((1, Some(0))));
            assert_eq!(
                pages.external_tools_tool_snapshot(1, 0, cx),
                Some((
                    Some("Tool Two".to_string()),
                    None,
                    true,
                    true,
                    false,
                    false,
                    true,
                    None,
                    None,
                    None,
                    Vec::new(),
                ))
            );
        }

        // 组输入下拉列出真实现有组。
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-group-toggle", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-external-tools-dialog-group-dropdown")
                .is_some()
        );
        for id in [
            "settings-external-tools-dialog-group-option-0",
            "settings-external-tools-dialog-group-option-1",
        ] {
            assert!(window.try_find(id).is_some(), "缺少分组选项 {id}");
        }
        window.click("settings-external-tools-dialog-group-option-1", cx);
        window.render_frame(cx);
        assert_eq!(input_value(&pages_entity, "group", cx), "构建");
        window.click("settings-external-tools-dialog-cancel", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).external_tools_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).external_tools_group_count(cx), 2);

        // ---------- 复制工具（继承 enabled；取消不改动） ----------
        window.click("settings-external-tools-tool-0-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_selected(cx),
            Some((0, Some(0)))
        );
        window.click("settings-external-tools-tool-checkbox-0-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_tool_enabled(0, 0, cx),
            Some(false)
        );
        assert_eq!(
            pages_entity.read(cx).external_tools_selected(cx),
            Some((0, Some(0)))
        );
        window.click("settings-external-tools-copy", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_dialog_mode(cx), Some("copy"));
            assert_eq!(pages.external_tools_dialog_title(cx), Some("复制工具"));
        }
        assert_eq!(input_value(&pages_entity, "name", cx), " Tool One ");
        assert_eq!(input_value(&pages_entity, "group", cx), "外部工具");
        assert_eq!(
            input_value(&pages_entity, "description", cx),
            "  desc one  "
        );
        assert_eq!(input_value(&pages_entity, "program", cx), "cmd");
        assert_eq!(input_value(&pages_entity, "arguments", cx), " /c echo hi ");
        assert_eq!(
            input_value(&pages_entity, "output_filters", cx),
            "$FILE_PATH$:($LINE$)\u{23CE}$FILE_PATH$:($COLUMN$)"
        );
        window.click("settings-external-tools-dialog-cancel", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_tool_names(0, cx).len(),
            1
        );
        assert_eq!(
            pages_entity.read(cx).external_tools_selected(cx),
            Some((0, Some(0)))
        );

        window.click("settings-external-tools-copy", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "name", "Tool Copy", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.external_tools_tool_names(0, cx),
                vec![" Tool One ".to_string(), "Tool Copy".to_string()]
            );
            assert_eq!(pages.external_tools_tool_enabled(0, 1, cx), Some(false));
            assert_eq!(pages.external_tools_selected(cx), Some((0, Some(1))));
        }

        // 双击工具行打开编辑弹层并预填；取消不改草稿。
        window.double_click("settings-external-tools-tool-0-0", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_dialog_mode(cx), Some("edit"));
            assert_eq!(pages.external_tools_selected(cx), Some((0, Some(0))));
        }
        window.click("settings-external-tools-dialog-cancel", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_tool_names(0, cx).len(),
            2
        );

        // ---------- 复选框聚合与工具栏启用态 ----------
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_check_state(0, cx), Some("off"));
        }
        window.click("settings-external-tools-group-checkbox-0", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_selected(cx), Some((0, None)));
            assert_eq!(pages.external_tools_tool_enabled(0, 0, cx), Some(true));
            assert_eq!(pages.external_tools_tool_enabled(0, 1, cx), Some(true));
            assert_eq!(pages.external_tools_group_check_state(0, cx), Some("on"));
            assert_eq!(pages.external_tools_action_enabled("add", cx), Some(true));
            assert_eq!(
                pages.external_tools_action_enabled("remove", cx),
                Some(true)
            );
            assert_eq!(pages.external_tools_action_enabled("edit", cx), Some(false));
            assert_eq!(pages.external_tools_action_enabled("copy", cx), Some(false));
            assert_eq!(
                pages.external_tools_action_enabled("move_up", cx),
                Some(false)
            );
            assert_eq!(
                pages.external_tools_action_enabled("move_down", cx),
                Some(true)
            );
        }
        window.click("settings-external-tools-tool-checkbox-0-1", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_selected(cx), Some((0, Some(1))));
            assert_eq!(pages.external_tools_tool_enabled(0, 0, cx), Some(true));
            assert_eq!(pages.external_tools_tool_enabled(0, 1, cx), Some(false));
            assert_eq!(
                pages.external_tools_group_check_state(0, cx),
                Some("partial")
            );
            assert_eq!(pages.external_tools_action_enabled("edit", cx), Some(true));
            assert_eq!(pages.external_tools_action_enabled("copy", cx), Some(true));
            assert_eq!(
                pages.external_tools_action_enabled("remove", cx),
                Some(true)
            );
            assert_eq!(
                pages.external_tools_action_enabled("move_up", cx),
                Some(true)
            );
            assert_eq!(
                pages.external_tools_action_enabled("move_down", cx),
                Some(false)
            );
        }
        window.click("settings-external-tools-group-checkbox-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .external_tools_group_check_state(0, cx),
            Some("on")
        );
        assert_eq!(
            pages_entity.read(cx).external_tools_tool_enabled(0, 1, cx),
            Some(true)
        );
        window.click("settings-external-tools-group-checkbox-0", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_check_state(0, cx), Some("off"));
            assert_eq!(pages.external_tools_tool_enabled(0, 0, cx), Some(false));
            assert_eq!(pages.external_tools_tool_enabled(0, 1, cx), Some(false));
        }
        window.click("settings-external-tools-group-checkbox-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .external_tools_group_check_state(0, cx),
            Some("on")
        );

        // ---------- 移动工具/组 ----------
        window.click("settings-external-tools-tool-0-1", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_selected(cx),
            Some((0, Some(1)))
        );
        window.click("settings-external-tools-move-down", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_selected(cx),
            Some((0, Some(1)))
        );
        window.click("settings-external-tools-move-up", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.external_tools_tool_names(0, cx),
                vec!["Tool Copy".to_string(), " Tool One ".to_string()]
            );
            assert_eq!(pages.external_tools_selected(cx), Some((0, Some(0))));
        }
        window.click("settings-external-tools-move-down", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.external_tools_tool_names(0, cx),
                vec![" Tool One ".to_string(), "Tool Copy".to_string()]
            );
            assert_eq!(pages.external_tools_selected(cx), Some((0, Some(1))));
        }
        window.click("settings-external-tools-group-1", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_selected(cx), Some((1, None)));
            assert_eq!(pages.external_tools_action_enabled("edit", cx), Some(false));
            assert_eq!(pages.external_tools_action_enabled("copy", cx), Some(false));
            assert_eq!(
                pages.external_tools_action_enabled("move_up", cx),
                Some(true)
            );
            assert_eq!(
                pages.external_tools_action_enabled("move_down", cx),
                Some(false)
            );
        }
        window.click("settings-external-tools-move-up", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("构建")
            );
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("外部工具")
            );
            assert_eq!(pages.external_tools_selected(cx), Some((0, None)));
        }
        window.click("settings-external-tools-move-down", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("外部工具")
            );
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("构建")
            );
            assert_eq!(pages.external_tools_selected(cx), Some((1, None)));
        }

        // ---------- 编辑工具：预填、取消、改到新组并保留 enabled ----------
        window.click("settings-external-tools-tool-0-0", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-tool-checkbox-0-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_tool_enabled(0, 0, cx),
            Some(false)
        );
        window.click("settings-external-tools-edit", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_dialog_mode(cx), Some("edit"));
            assert_eq!(pages.external_tools_dialog_title(cx), Some("编辑工具"));
        }
        assert_eq!(input_value(&pages_entity, "name", cx), " Tool One ");
        assert_eq!(input_value(&pages_entity, "group", cx), "外部工具");
        assert_eq!(
            input_value(&pages_entity, "description", cx),
            "  desc one  "
        );
        assert_eq!(input_value(&pages_entity, "program", cx), "cmd");
        assert_eq!(input_value(&pages_entity, "arguments", cx), " /c echo hi ");
        let expected_workdir = if cfg!(windows) {
            "C:\\work\\dir"
        } else {
            "C:/work/dir"
        };
        assert_eq!(
            input_value(&pages_entity, "working_directory", cx),
            expected_workdir
        );
        assert_eq!(
            input_value(&pages_entity, "output_filters", cx),
            "$FILE_PATH$:($LINE$)\u{23CE}$FILE_PATH$:($COLUMN$)"
        );
        window.click("settings-external-tools-dialog-cancel", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_tool_names(0, cx),
            vec![" Tool One ".to_string(), "Tool Copy".to_string()]
        );

        window.click("settings-external-tools-edit", cx);
        window.render_frame(cx);
        ensure_advanced_expanded(&pages_entity, window, cx);
        set_input(&pages_entity, "name", "Tool One Edited", window, cx);
        set_input(&pages_entity, "group", "测试组", window, cx);
        set_input(&pages_entity, "description", "edited", window, cx);
        set_input(&pages_entity, "program", "cmd2", window, cx);
        set_input(&pages_entity, "arguments", "/c echo edited", window, cx);
        set_input(
            &pages_entity,
            "working_directory",
            "D:\\new\\dir",
            window,
            cx,
        );
        set_input(
            &pages_entity,
            "output_filters",
            "$FILE_PATH$\u{23CE}$FILE_PATH$:1",
            window,
            cx,
        );
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 3);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("外部工具")
            );
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("构建")
            );
            assert_eq!(
                pages.external_tools_group_name(2, cx).as_deref(),
                Some("测试组")
            );
            assert_eq!(
                pages.external_tools_tool_names(0, cx),
                vec!["Tool Copy".to_string()]
            );
            assert_eq!(
                pages.external_tools_tool_names(2, cx),
                vec!["Tool One Edited".to_string()]
            );
            assert_eq!(pages.external_tools_selected(cx), Some((2, Some(0))));
            assert_eq!(
                pages.external_tools_tool_snapshot(2, 0, cx),
                Some((
                    Some("Tool One Edited".to_string()),
                    Some("edited".to_string()),
                    false,
                    true,
                    false,
                    false,
                    true,
                    Some("D:/new/dir".to_string()),
                    Some("cmd2".to_string()),
                    Some("/c echo edited".to_string()),
                    vec!["$FILE_PATH$".to_string(), "$FILE_PATH$:1".to_string()],
                ))
            );
        }

        // 同组编辑原位替换并保持选中。
        window.click("settings-external-tools-tool-0-0", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-edit", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "description", "copy desc", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 3);
            assert_eq!(pages.external_tools_selected(cx), Some((0, Some(0))));
            assert_eq!(
                pages
                    .external_tools_tool_field(0, 0, "description", cx)
                    .as_deref(),
                Some("copy desc")
            );
            assert_eq!(pages.external_tools_tool_enabled(0, 0, cx), Some(true));
        }

        // ---------- 删除确认：取消 / 遮罩 / 确认 ----------
        window.click("settings-external-tools-tool-0-0", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-remove", cx);
        window.render_frame(cx);
        for id in [
            "settings-external-tools-confirm-layer",
            "settings-external-tools-confirm-backdrop",
            "settings-external-tools-confirm",
            "settings-external-tools-confirm-title",
            "settings-external-tools-confirm-message",
            "settings-external-tools-confirm-cancel",
            "settings-external-tools-confirm-ok",
        ] {
            assert!(window.try_find(id).is_some(), "缺少删除确认控件 {id}");
        }
        assert_eq!(
            window.find("settings-external-tools-confirm-title").label(),
            Some("删除工具")
        );
        assert_eq!(
            window
                .find("settings-external-tools-confirm-message")
                .label(),
            Some("是否要删除外部工具?")
        );
        window.click("settings-external-tools-confirm-cancel", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.external_tools_confirm_open(cx));
            assert_eq!(pages.external_tools_tool_names(0, cx).len(), 1);
            assert_eq!(pages.external_tools_selected(cx), Some((0, Some(0))));
        }
        window.click("settings-external-tools-remove", cx);
        window.render_frame(cx);
        window.click_at(
            "settings-external-tools-confirm-backdrop",
            point(px(5.), px(5.)),
            cx,
        );
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.external_tools_confirm_open(cx));
            assert_eq!(pages.external_tools_tool_names(0, cx).len(), 1);
        }
        // 确认删除工具（所在组最后一个工具 → 组一并移除）。
        window.click("settings-external-tools-remove", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-confirm-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.external_tools_confirm_open(cx));
            assert_eq!(pages.external_tools_group_count(cx), 2);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("构建")
            );
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("测试组")
            );
            assert_eq!(pages.external_tools_selected(cx), None);
            assert!(pages.external_tools_is_dirty(cx));
        }
        // 选中组删除整组及其工具。
        window.click("settings-external-tools-group-0", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-remove", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-confirm-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 1);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("测试组")
            );
            assert_eq!(pages.external_tools_selected(cx), None);
        }

        // ---------- 添加空白字段工具并 Apply ----------
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "name", "Tool Nulls", window, cx);
        set_input(&pages_entity, "description", "   ", window, cx);
        set_input(&pages_entity, "program", "   ", window, cx);
        set_input(&pages_entity, "arguments", "   ", window, cx);
        set_input(&pages_entity, "working_directory", "   ", window, cx);
        set_input(&pages_entity, "output_filters", "", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 2);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("测试组")
            );
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("外部工具")
            );
            assert_eq!(
                pages.external_tools_tool_names(1, cx),
                vec!["Tool Nulls".to_string()]
            );
            assert_eq!(pages.external_tools_selected(cx), Some((1, Some(0))));
            assert_eq!(
                pages.external_tools_tool_snapshot(1, 0, cx),
                Some((
                    Some("Tool Nulls".to_string()),
                    None,
                    true,
                    true,
                    false,
                    false,
                    true,
                    None,
                    None,
                    None,
                    Vec::new(),
                ))
            );
        }

        let expected_groups = json!([
            {
                "name": "测试组",
                "tools": [{
                    "name": "Tool One Edited",
                    "description": "edited",
                    "enabled": false,
                    "use_console": true,
                    "show_console_on_stdout": false,
                    "show_console_on_stderr": false,
                    "synchronize_after_run": true,
                    "working_directory": "D:/new/dir",
                    "program": "cmd2",
                    "parameters": "/c echo edited",
                    "output_filters": ["$FILE_PATH$", "$FILE_PATH$:1"]
                }]
            },
            {
                "name": "外部工具",
                "tools": [{
                    "name": "Tool Nulls",
                    "description": null,
                    "enabled": true,
                    "use_console": true,
                    "show_console_on_stdout": false,
                    "show_console_on_stderr": false,
                    "synchronize_after_run": true,
                    "working_directory": null,
                    "program": null,
                    "parameters": null,
                    "output_filters": []
                }]
            }
        ]);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).external_tools_is_dirty(cx));
        assert_eq!(
            pages_entity.read(cx).external_tools_selected(cx),
            Some((1, Some(0)))
        );
        assert_eq!(persisted_groups(cx), expected_groups);

        // 无改动时 Apply 按钮禁用（真实设置壳语义），持久化不变。
        assert!(!pages_entity.read(cx).external_tools_is_dirty(cx));
        assert_eq!(persisted_groups(cx), expected_groups);

        // ---------- 放弃草稿恢复已保存值并选中第一组 ----------
        window.click("settings-external-tools-tool-0-0", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-tool-checkbox-0-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_tool_enabled(0, 0, cx),
            Some(true)
        );
        assert!(pages_entity.read(cx).external_tools_is_dirty(cx));
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).external_tools_dialog_open(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("tools.external-tools", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.external_tools_dialog_open(cx));
            assert!(!pages.external_tools_confirm_open(cx));
            assert!(!pages.external_tools_is_dirty(cx));
            assert_eq!(pages.external_tools_group_count(cx), 2);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("测试组")
            );
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("外部工具")
            );
            assert_eq!(pages.external_tools_selected(cx), Some((0, None)));
            assert_eq!(pages.external_tools_tool_enabled(0, 0, cx), Some(false));
            assert_eq!(
                pages.external_tools_action_enabled("remove", cx),
                Some(true)
            );
            assert_eq!(pages.external_tools_action_enabled("edit", cx), Some(false));
            assert_eq!(pages.external_tools_action_enabled("copy", cx), Some(false));
            assert_eq!(
                pages.external_tools_action_enabled("move_up", cx),
                Some(false)
            );
            assert_eq!(
                pages.external_tools_action_enabled("move_down", cx),
                Some(true)
            );
        }
    })
    .unwrap();

    // 重开窗口读回 Application 作用域持久化值，reset 选中第一组。
    let (handle2, _view2, pages2) = add_external_tools_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let pages = pages2.read(cx);
        assert_eq!(pages.external_tools_group_count(cx), 2);
        assert_eq!(
            pages.external_tools_group_name(0, cx).as_deref(),
            Some("测试组")
        );
        assert_eq!(
            pages.external_tools_group_name(1, cx).as_deref(),
            Some("外部工具")
        );
        assert_eq!(
            pages.external_tools_tool_names(0, cx),
            vec!["Tool One Edited".to_string()]
        );
        assert_eq!(
            pages.external_tools_tool_names(1, cx),
            vec!["Tool Nulls".to_string()]
        );
        assert_eq!(pages.external_tools_selected(cx), Some((0, None)));
        assert!(!pages.external_tools_is_dirty(cx));
        assert!(!pages.external_tools_dialog_open(cx));
        assert!(!pages.external_tools_confirm_open(cx));
        assert_eq!(pages.external_tools_action_enabled("edit", cx), Some(false));
        assert_eq!(pages.external_tools_action_enabled("copy", cx), Some(false));
        assert_eq!(
            pages.external_tools_action_enabled("remove", cx),
            Some(true)
        );
        assert_eq!(
            pages.external_tools_action_enabled("move_up", cx),
            Some(false)
        );
        assert_eq!(
            pages.external_tools_action_enabled("move_down", cx),
            Some(true)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn external_tools_dialog_validation_filters_schema_and_reload(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_external_tools_window(cx, 1040., 800., "validation");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).external_tools_group_count(cx), 0);

        // 名称校验：空与纯空白均报「指定工具名称」。
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.external_tools_dialog_advanced_expanded(cx));
            assert_eq!(pages.external_tools_dialog_error(cx), None);
        }
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .external_tools_dialog_name_error(cx)
                .as_deref(),
            Some("指定工具名称")
        );
        set_input(&pages_entity, "name", "   ", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .external_tools_dialog_name_error(cx)
                .as_deref(),
            Some("指定工具名称")
        );
        assert_eq!(pages_entity.read(cx).external_tools_group_count(cx), 0);

        // 名称有效；展开高级选项验证 useConsole 联动。
        set_input(&pages_entity, "name", "Valid", window, cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_name_error(cx),
            None
        );
        window.click("settings-external-tools-dialog-advanced", cx);
        window.render_frame(cx);
        assert!(
            pages_entity
                .read(cx)
                .external_tools_dialog_advanced_expanded(cx)
        );
        window.click("settings-external-tools-dialog-use-console-checkbox", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_dialog_use_console(cx), Some(false));
        }
        window.click("settings-external-tools-dialog-stdout-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_show_stdout(cx),
            Some(false)
        );
        window.click("settings-external-tools-dialog-use-console-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_use_console(cx),
            Some(true)
        );
        window.click("settings-external-tools-dialog-stdout-checkbox", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).external_tools_dialog_show_stdout(cx),
            Some(true)
        );

        // 输出筛选器：缺少 $FILE_PATH$、纯空白均报错；空文本合法。
        set_input(&pages_entity, "output_filters", "foo", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.external_tools_dialog_open(cx));
            assert_eq!(
                pages.external_tools_dialog_filter_error(cx).as_deref(),
                Some("每个输出筛选器必须包含 $FILE_PATH$ 宏")
            );
            assert_eq!(pages.external_tools_group_count(cx), 0);
        }
        set_input(&pages_entity, "output_filters", "   ", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .external_tools_dialog_filter_error(cx)
                .as_deref(),
            Some("每个输出筛选器必须包含 $FILE_PATH$ 宏")
        );
        assert_eq!(pages_entity.read(cx).external_tools_group_count(cx), 0);

        // ⏎ 分隔解析：连续/尾随分隔符产生空段丢弃，段内不 trim。
        set_input(&pages_entity, "name", "Filtered", window, cx);
        set_input(
            &pages_entity,
            "output_filters",
            "$FILE_PATH$:1\u{23CE}\u{23CE}$FILE_PATH$:2\u{23CE}",
            window,
            cx,
        );
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.external_tools_dialog_open(cx));
            assert_eq!(pages.external_tools_group_count(cx), 1);
            assert_eq!(pages.external_tools_tool_count(0, cx), 1);
            assert_eq!(
                pages.external_tools_tool_output_filters(0, 0, cx),
                vec!["$FILE_PATH$:1".to_string(), "$FILE_PATH$:2".to_string()]
            );
            assert!(pages.external_tools_is_dirty(cx));
        }

        // 段内空格保留、整段首尾 trim；空白字段→null；非空组名原样保留。
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        assert!(
            pages_entity
                .read(cx)
                .external_tools_dialog_advanced_expanded(cx)
        );
        set_input(&pages_entity, "name", "Trimmed", window, cx);
        set_input(&pages_entity, "group", "  custom  ", window, cx);
        set_input(&pages_entity, "description", "   ", window, cx);
        set_input(&pages_entity, "program", "   ", window, cx);
        set_input(&pages_entity, "arguments", "   ", window, cx);
        set_input(&pages_entity, "working_directory", "   ", window, cx);
        set_input(
            &pages_entity,
            "output_filters",
            "  $FILE_PATH$:3  ",
            window,
            cx,
        );
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.external_tools_dialog_open(cx));
            assert_eq!(pages.external_tools_group_count(cx), 2);
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("  custom  ")
            );
            assert_eq!(
                pages.external_tools_tool_snapshot(1, 0, cx),
                Some((
                    Some("Trimmed".to_string()),
                    None,
                    true,
                    true,
                    false,
                    false,
                    true,
                    None,
                    None,
                    None,
                    vec!["$FILE_PATH$:3".to_string()],
                ))
            );
        }

        // 段间边界空格保留（整段 trim 仅影响首尾）。
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "name", "Spaced", window, cx);
        set_input(
            &pages_entity,
            "output_filters",
            "$FILE_PATH$:1 \u{23CE} $FILE_PATH$:2",
            window,
            cx,
        );
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .external_tools_tool_output_filters(0, 1, cx),
            vec!["$FILE_PATH$:1 ".to_string(), " $FILE_PATH$:2".to_string()]
        );

        // 重名允许（无唯一性校验）。
        for _ in 0..2 {
            window.click("settings-external-tools-add", cx);
            window.render_frame(cx);
            set_input(&pages_entity, "name", "Dup", window, cx);
            set_input(&pages_entity, "output_filters", "", window, cx);
            window.render_frame(cx);
            window.click("settings-external-tools-dialog-ok", cx);
            window.render_frame(cx);
            assert!(!pages_entity.read(cx).external_tools_dialog_open(cx));
        }
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 2);
            assert_eq!(
                pages.external_tools_tool_names(0, cx),
                vec![
                    "Filtered".to_string(),
                    "Spaced".to_string(),
                    "Dup".to_string(),
                    "Dup".to_string()
                ]
            );
        }

        // 空白组名→默认组「外部工具」；空筛选器文本合法。
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "name", "BlankGroup", window, cx);
        set_input(&pages_entity, "group", "   ", window, cx);
        set_input(&pages_entity, "output_filters", "", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 2);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("外部工具")
            );
            assert_eq!(
                pages.external_tools_tool_names(0, cx),
                vec![
                    "Filtered".to_string(),
                    "Spaced".to_string(),
                    "Dup".to_string(),
                    "Dup".to_string(),
                    "BlankGroup".to_string()
                ]
            );
        }
        assert!(pages_entity.read(cx).external_tools_is_dirty(cx));

        // ---------- schema 非法类型拒绝且不写入 ----------
        {
            let application = keyide_ui::api::host::host_application(cx).expect("应用");
            let service = application.settings_service();
            let before = service.get_raw(GROUPS_KEY).unwrap_or(json!([]));
            let invalid_cases = [
                ("顶层非数组对象", json!({})),
                ("顶层字符串", json!("bad")),
                ("顶层 null", json!(null)),
                ("组非对象", json!([1])),
                ("组缺少 name", json!([{"tools": []}])),
                ("组 name 非字符串", json!([{"name": 5, "tools": []}])),
                ("组缺少 tools", json!([{"name": "G"}])),
                ("组 tools 非数组", json!([{"name": "G", "tools": {}}])),
                ("工具非对象", json!([{"name": "G", "tools": [1]}])),
                (
                    "工具 name 非字符串",
                    json!([{"name": "G", "tools": [{"name": 5}]}]),
                ),
                (
                    "工具 description 非字符串",
                    json!([{"name": "G", "tools": [{"description": 1}]}]),
                ),
                (
                    "工具 working_directory 非字符串",
                    json!([{"name": "G", "tools": [{"working_directory": true}]}]),
                ),
                (
                    "工具 program 非字符串",
                    json!([{"name": "G", "tools": [{"program": 1}]}]),
                ),
                (
                    "工具 parameters 非字符串",
                    json!([{"name": "G", "tools": [{"parameters": []}]}]),
                ),
                (
                    "enabled 非布尔",
                    json!([{"name": "G", "tools": [{"enabled": "yes"}]}]),
                ),
                (
                    "use_console 非布尔",
                    json!([{"name": "G", "tools": [{"use_console": 1}]}]),
                ),
                (
                    "show_console_on_stdout 非布尔",
                    json!([{"name": "G", "tools": [{"show_console_on_stdout": "no"}]}]),
                ),
                (
                    "show_console_on_stderr 非布尔",
                    json!([{"name": "G", "tools": [{"show_console_on_stderr": 0}]}]),
                ),
                (
                    "synchronize_after_run 非布尔",
                    json!([{"name": "G", "tools": [{"synchronize_after_run": null}]}]),
                ),
                (
                    "output_filters 非数组",
                    json!([{"name": "G", "tools": [{"output_filters": "x"}]}]),
                ),
                (
                    "output_filters 含非字符串",
                    json!([{"name": "G", "tools": [{"output_filters": ["$FILE_PATH$", 1]}]}]),
                ),
            ];
            for (label, value) in invalid_cases {
                assert!(
                    service
                        .set_raw(GROUPS_KEY, SettingScope::Application, value)
                        .is_err(),
                    "{label} 应被 schema 拒绝"
                );
                assert_eq!(
                    service.get_raw(GROUPS_KEY).unwrap_or(json!([])),
                    before,
                    "{label} 拒绝后不应写入"
                );
            }
        }

        // ---------- 合法预置多组数据加载、顺序保留、无改动 Apply、重开读回 ----------
        let valid_groups = json!([
            {
                "name": "构建",
                "tools": [{
                    "name": "B1",
                    "description": "build it",
                    "enabled": true,
                    "use_console": false,
                    "show_console_on_stdout": true,
                    "show_console_on_stderr": true,
                    "synchronize_after_run": false,
                    "working_directory": "C:/build",
                    "program": "make",
                    "parameters": "all",
                    "output_filters": ["$FILE_PATH$:($LINE$)"]
                }]
            },
            {
                "name": "其他",
                "tools": [
                    {"name": "O1"},
                    {"name": "O2", "enabled": true, "output_filters": []}
                ]
            }
        ]);
        {
            let application = keyide_ui::api::host::host_application(cx).expect("应用");
            application
                .settings_service()
                .set_raw(GROUPS_KEY, SettingScope::Application, valid_groups.clone())
                .expect("写入合法外部工具数据");
        }
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("tools.external-tools", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.external_tools_group_count(cx), 2);
            assert_eq!(
                pages.external_tools_group_name(0, cx).as_deref(),
                Some("构建")
            );
            assert_eq!(
                pages.external_tools_group_name(1, cx).as_deref(),
                Some("其他")
            );
            assert_eq!(
                pages.external_tools_tool_names(0, cx),
                vec!["B1".to_string()]
            );
            assert_eq!(
                pages.external_tools_tool_names(1, cx),
                vec!["O1".to_string(), "O2".to_string()]
            );
            assert_eq!(pages.external_tools_selected(cx), Some((0, None)));
            assert!(!pages.external_tools_is_dirty(cx));
            assert_eq!(
                pages.external_tools_tool_snapshot(0, 0, cx),
                Some((
                    Some("B1".to_string()),
                    Some("build it".to_string()),
                    true,
                    false,
                    true,
                    true,
                    false,
                    Some("C:/build".to_string()),
                    Some("make".to_string()),
                    Some("all".to_string()),
                    vec!["$FILE_PATH$:($LINE$)".to_string()],
                ))
            );
            // 缺失布尔/字符串字段按默认 false/None 读取。
            assert_eq!(
                pages.external_tools_tool_snapshot(1, 0, cx),
                Some((
                    Some("O1".to_string()),
                    None,
                    false,
                    false,
                    false,
                    false,
                    false,
                    None,
                    None,
                    None,
                    Vec::new(),
                ))
            );
            assert_eq!(pages.external_tools_tool_enabled(1, 1, cx), Some(true));
        }
        // 无改动时 Apply 按钮禁用（真实设置壳语义），不重写原始预置值（缺省字段保持原样）。
        assert!(!pages_entity.read(cx).external_tools_is_dirty(cx));
        assert_eq!(persisted_groups(cx), valid_groups);
    })
    .unwrap();

    // 重开窗口读回合法预置值。
    let (handle2, _view2, pages2) = add_external_tools_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let pages = pages2.read(cx);
        assert_eq!(pages.external_tools_group_count(cx), 2);
        assert_eq!(
            pages.external_tools_group_name(0, cx).as_deref(),
            Some("构建")
        );
        assert_eq!(
            pages.external_tools_group_name(1, cx).as_deref(),
            Some("其他")
        );
        assert_eq!(
            pages.external_tools_tool_names(1, cx),
            vec!["O1".to_string(), "O2".to_string()]
        );
        assert_eq!(pages.external_tools_selected(cx), Some((0, None)));
        assert!(!pages.external_tools_is_dirty(cx));
    })
    .unwrap();
}

#[gpui_kit::test]
fn external_tools_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/tools.external-tools.png`（884×692；keyide 归一化页面
    // 原点 (272,85)、596×540；参考图侧栏 286 时页面 565×540，本页按面板相对坐标换算）。
    let (handle, view, pages_entity) = open_external_tools_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("tools.external-tools")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-external-tools-page")
            .expect("外部工具页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-box"),
            (0., 0., 596., 540.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-toolbar"),
            (1., 1., 594., 25.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-add"),
            (2., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-remove"),
            (28., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-edit"),
            (54., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-move-up"),
            (80., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-move-down"),
            (106., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-copy"),
            (132., 1., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-body"),
            (1., 26., 594., 513.)
        );
        let empty = rel_bounds(window, ox, oy, "settings-external-tools-empty");
        assert_eq!((empty.1, empty.3), (192., 16.));
        assert!((empty.0 + empty.2 / 2. - 298.).abs() <= 1.0);
        assert_eq!(
            window.find("settings-external-tools-empty").label(),
            Some("未配置外部工具")
        );

        // 创建工具弹层：覆盖整页的 layer/backdrop 与面板/字段相对坐标。
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog-layer"),
            (0., 0., 596., 540.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog-backdrop"),
            (0., 0., 596., 540.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog"),
            (68., 6., 460., 528.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog-name"),
            (175., 39., 340., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog-group"),
            (175., 71., 340., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog-description"),
            (175., 103., 340., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog-program"),
            (175., 155., 340., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog-arguments"),
            (175., 187., 340., 28.)
        );
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-external-tools-dialog-working-directory"
            ),
            (175., 219., 340., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-dialog-advanced"),
            (81., 251., 434., 24.)
        );
        window.click("settings-external-tools-dialog-advanced", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(
                window,
                ox,
                oy,
                "settings-external-tools-dialog-output-filters"
            ),
            (175., 367., 340., 28.)
        );

        // 弹层遮挡：点击底层 `+` 区域命中遮罩并关闭弹层，不新增工具。
        window.click_at("settings-external-tools-page", point(px(14.), px(13.)), cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).external_tools_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).external_tools_group_count(cx), 0);

        // 添加一条工具后：组行/工具行从 body 顶部 y=26 起，行高 24、宽 594。
        window.click("settings-external-tools-add", cx);
        window.render_frame(cx);
        set_input(&pages_entity, "name", "Row Tool", window, cx);
        window.render_frame(cx);
        window.click("settings-external-tools-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-group-0"),
            (1., 26., 594., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-tool-0-0"),
            (1., 50., 594., 24.)
        );

        // 删除确认弹层相对坐标。
        window.click("settings-external-tools-group-0", cx);
        window.render_frame(cx);
        window.click("settings-external-tools-remove", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-confirm-layer"),
            (0., 0., 596., 540.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-external-tools-confirm"),
            (118., 180., 360., 140.)
        );
        window.click("settings-external-tools-confirm-cancel", cx);
        window.render_frame(cx);
    })
    .unwrap();
}
