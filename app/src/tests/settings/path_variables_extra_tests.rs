//! `path-variables` 设置页高信号边界测试（主行为/几何测试见 `path_variables_tests.rs`）。
//!
//! 覆盖：
//! 1. 持久化空白值行（`{"ZERO":"", "OK":"C:/ok"}`）在 Apply 时按源码 `PathMacroTable.commit()`
//!    跳过空白值（等价删除），并同步清理草稿、持久对象只含 `OK`，discard/重开读回一致；
//! 2. 编辑改名后的排序/选中（keyide `path_variables_confirm_dialog` 保留原下标
//!    `target.min(len-1)`），以及源码允许编辑重名（`EditValidator.isOK` 不查重）时
//!    JSON 对象键覆盖的持久语义；
//! 3. 新增弹层打开不改变 dirty、遮罩点击取消、空输入不落盘、重名确认保持弹层打开且取消不改变条目。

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

/// 持久对象中的值统一为 `/` 分隔；显示值按 `path_variables_page::display_value`
/// （源码 `FileUtilRt.toSystemDependentName`）在 Windows 上转为 `\`。
fn shown(stored: &str) -> String {
    if cfg!(windows) {
        stored.replace('/', "\\")
    } else {
        stored.to_string()
    }
}

fn set_dialog_value(
    window: &mut Window,
    cx: &mut gpui_kit::App,
    pages_entity: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    value: &str,
) {
    let input = pages_entity
        .read(cx)
        .path_variables_input(field, cx)
        .unwrap_or_else(|| panic!("缺少路径变量对话框输入 {field}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

fn add_path_variable(
    window: &mut Window,
    cx: &mut gpui_kit::App,
    pages_entity: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    name: &str,
    value: &str,
) {
    window.click("settings-path-variables-add", cx);
    window.render_frame(cx);
    {
        let pages = pages_entity.read(cx);
        assert!(pages.path_variables_dialog_open(cx));
        assert_eq!(pages.path_variables_dialog_title(cx), Some("添加变量"));
    }
    set_dialog_value(window, cx, pages_entity, "dialog_name", name);
    set_dialog_value(window, cx, pages_entity, "dialog_value", value);
    window.render_frame(cx);
    window.click("settings-path-variables-dialog-ok", cx);
    window.render_frame(cx);
    assert!(
        !pages_entity.read(cx).path_variables_dialog_open(cx),
        "合法新增应关闭对话框"
    );
}

#[gpui_kit::test]
fn path_variables_blank_value_rows_are_skipped_on_apply_and_reload(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) =
        open_path_variables_window(cx, 1040., 800., "blank-value-rows");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // 预置 Application 作用域持久对象：空白值行 ZERO + 正常行 OK（raw 顺序与名称排序不同）。
        {
            let application = keyide_ui::api::host::host_application(cx).expect("应用");
            application
                .settings_service()
                .set_raw(
                    "idea.settings.path-variables.user_macros",
                    SettingScope::Application,
                    json!({"ZERO": "", "OK": "C:/ok"}),
                )
                .expect("写入预置路径变量");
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
                Some(("OK".to_string(), shown("C:/ok")))
            );
            assert_eq!(
                pages.path_variables_item(1, cx),
                Some(("ZERO".to_string(), String::new()))
            );
            assert_eq!(pages.path_variables_selected(cx), None);
            assert!(!pages.path_variables_is_dirty(cx));
        }
        assert!(window.try_find("settings-path-variables-row-0").is_some());
        assert!(window.try_find("settings-path-variables-row-1").is_some());

        // clean 时页脚 Apply 禁用（未挂点击处理），点击不会重写/清理持久对象。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-message").is_none());
        assert_eq!(
            persisted_user_macros(cx),
            json!({"ZERO": "", "OK": "C:/ok"})
        );

        // 加载后草稿与持久值一致（dirty=false）；把 OK 改成等价归一化文本 `C:/ok/` 使页面变脏，
        // 这样 Apply 才可点击并走保存路径。
        window.click("settings-path-variables-row-0", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).path_variables_selected(cx), Some(0));
        window.click("settings-path-variables-edit", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).path_variables_dialog_title(cx),
            Some("编辑变量")
        );
        set_dialog_value(window, cx, &pages_entity, "dialog_value", "C:/ok/");
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_len(cx), 2);
            assert!(pages.path_variables_is_dirty(cx));
        }

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        // 空白值行 ZERO 被跳过（等价删除）：持久对象只剩 OK；页面 mark_saved 后草稿同步清理。
        assert_eq!(persisted_user_macros(cx), json!({"OK": "C:/ok"}));
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("OK".to_string(), shown("C:/ok")))
            );
            assert_eq!(pages.path_variables_selected(cx), None);
            assert!(!pages.path_variables_dialog_open(cx));
            assert!(!pages.path_variables_is_dirty(cx));
        }
        assert!(window.try_find("settings-path-variables-row-0").is_some());
        assert!(window.try_find("settings-path-variables-row-1").is_none());

        // 放弃草稿后从持久值重载：与 Apply 后一致，ZERO 行不再出现。
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("path-variables", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("OK".to_string(), shown("C:/ok")))
            );
            assert_eq!(pages.path_variables_selected(cx), None);
            assert!(!pages.path_variables_is_dirty(cx));
        }
    })
    .unwrap();

    // 重开设置窗口（同一应用状态）：读回一致，仅一行 OK。
    let (handle2, _view2, pages2) = add_path_variables_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let pages = pages2.read(cx);
        assert_eq!(pages.path_variables_len(cx), 1);
        assert_eq!(
            pages.path_variables_item(0, cx),
            Some(("OK".to_string(), shown("C:/ok")))
        );
        assert_eq!(pages.path_variables_selected(cx), None);
        assert!(!pages.path_variables_is_dirty(cx));
    })
    .unwrap();
}

#[gpui_kit::test]
fn path_variables_edit_rename_reorders_and_keeps_source_duplicate_semantics(
    cx: &mut TestAppContext,
) {
    let (handle, view, pages_entity) =
        open_path_variables_window(cx, 1040., 800., "edit-rename-duplicate");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        // 添加两个变量：按名称排序 BETA(0), GAMMA(1)。
        add_path_variable(window, cx, &pages_entity, "BETA", "C:\\b");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("BETA".to_string(), "C:\\b".to_string()))
            );
            assert_eq!(pages.path_variables_selected(cx), Some(0));
        }
        add_path_variable(window, cx, &pages_entity, "GAMMA", "C:\\g");
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 2);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("BETA".to_string(), "C:\\b".to_string()))
            );
            assert_eq!(
                pages.path_variables_item(1, cx),
                Some(("GAMMA".to_string(), "C:\\g".to_string()))
            );
            assert_eq!(pages.path_variables_selected(cx), Some(1));
        }

        // 选中第 1 行 GAMMA 编辑为 ALPHA + D:\a：确认后排序为 [ALPHA, BETA]。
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
                "GAMMA"
            );
            assert_eq!(
                pages
                    .path_variables_input("dialog_value", cx)
                    .expect("值输入")
                    .read(cx)
                    .value()
                    .as_ref(),
                "C:\\g"
            );
        }
        set_dialog_value(window, cx, &pages_entity, "dialog_name", "ALPHA");
        set_dialog_value(window, cx, &pages_entity, "dialog_value", "D:\\a");
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_len(cx), 2);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("ALPHA".to_string(), "D:\\a".to_string()))
            );
            assert_eq!(
                pages.path_variables_item(1, cx),
                Some(("BETA".to_string(), "C:\\b".to_string()))
            );
            // 实现 `path_variables_confirm_dialog` 编辑分支：`target=Some(1)` 移除原行后排序，
            // 选中设为 `target.unwrap_or(0).min(len - 1) = min(1, 1) = 1`（指向 BETA）；
            // IDEA 源码 `editMacro` 未显式重设选中行。
            assert_eq!(pages.path_variables_selected(cx), Some(1));
            assert!(pages.path_variables_is_dirty(cx));
        }

        // 源码允许编辑重名（`EditValidator.isOK` 仅校验名称格式/非系统宏，不查用户宏重名；
        // 仅添加时 `AddValidator.isOK` 报已存在）：把已选中的 BETA 改为已存在的 ALPHA。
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
                "BETA"
            );
            assert_eq!(
                pages
                    .path_variables_input("dialog_value", cx)
                    .expect("值输入")
                    .read(cx)
                    .value()
                    .as_ref(),
                "C:\\b"
            );
        }
        set_dialog_value(window, cx, &pages_entity, "dialog_name", "ALPHA");
        set_dialog_value(window, cx, &pages_entity, "dialog_value", "E:\\dup");
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_dialog_error(cx), None);
            // 编辑先移除原 BETA 再追加 ALPHA：总行数仍为 2（两个同名 ALPHA）。
            // `sort_by` 稳定排序保留同键先后：旧 ALPHA(D:\a) 在 0，新 ALPHA(E:\dup) 在 1；
            // 选中继续取 target.min(len-1) = 1。
            assert_eq!(pages.path_variables_len(cx), 2);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("ALPHA".to_string(), "D:\\a".to_string()))
            );
            assert_eq!(
                pages.path_variables_item(1, cx),
                Some(("ALPHA".to_string(), "E:\\dup".to_string()))
            );
            assert_eq!(pages.path_variables_selected(cx), Some(1));
        }

        // Apply：cleaned_macros 按草稿顺序逐条写入 JSON 对象，同名键后写覆盖先写
        // （对应源码 commit 逐条 PathMacros.setMacro 的 map 覆盖语义），持久对象只保留一个 ALPHA。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(persisted_user_macros(cx), json!({"ALPHA": "E:/dup"}));
        {
            let pages = pages_entity.read(cx);
            // cleaned_macros 按 JSON 对象语义去重（同名后者覆盖前者），mark_saved 以归一化结果
            // 重建草稿/基线，因此草稿与持久对象一致、dirty 清空且只剩最后写入的 ALPHA。
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("ALPHA".to_string(), shown("E:/dup")))
            );
            assert_eq!(pages.path_variables_selected(cx), None);
            assert!(!pages.path_variables_is_dirty(cx));
        }

        // 放弃草稿从持久对象重载：JSON 对象只有一个 ALPHA（最后写入的 E:/dup）。
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("path-variables", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("ALPHA".to_string(), shown("E:/dup")))
            );
            assert_eq!(pages.path_variables_selected(cx), None);
            assert!(!pages.path_variables_is_dirty(cx));
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn path_variables_add_dialog_cancel_backdrop_and_clean_dirty_state(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) =
        open_path_variables_window(cx, 1040., 800., "dialog-backdrop-error");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 0);
        assert!(!pages_entity.read(cx).path_variables_is_dirty(cx));

        // 打开新增弹层并输入合法内容不改变 draft/dirty；点击遮罩关闭不新增条目。
        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).path_variables_dialog_open(cx));
        assert!(!pages_entity.read(cx).path_variables_is_dirty(cx));
        set_dialog_value(window, cx, &pages_entity, "dialog_name", "TEMP");
        set_dialog_value(window, cx, &pages_entity, "dialog_value", "C:\\temp");
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).path_variables_is_dirty(cx));
        window.click_at(
            "settings-path-variables-dialog-backdrop",
            point(px(5.), px(5.)),
            cx,
        );
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_len(cx), 0);
            assert!(!pages.path_variables_is_dirty(cx));
        }

        // 空名称/值点 OK：弹层保持打开，不产生条目也不改变 dirty。
        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).path_variables_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 0);
        assert!(!pages_entity.read(cx).path_variables_is_dirty(cx));

        // 重名确认保持弹层打开并显示错误；取消关闭弹层后原条目不变、页面仍为 dirty。
        set_dialog_value(window, cx, &pages_entity, "dialog_name", "DUP");
        set_dialog_value(window, cx, &pages_entity, "dialog_value", "C:\\one");
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).path_variables_dialog_open(cx));
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 1);
        assert_eq!(
            pages_entity.read(cx).path_variables_item(0, cx),
            Some(("DUP".to_string(), "C:\\one".to_string()))
        );

        window.click("settings-path-variables-add", cx);
        window.render_frame(cx);
        set_dialog_value(window, cx, &pages_entity, "dialog_name", "DUP");
        set_dialog_value(window, cx, &pages_entity, "dialog_value", "C:\\two");
        window.render_frame(cx);
        window.click("settings-path-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).path_variables_dialog_open(cx));
        assert_eq!(
            pages_entity.read(cx).path_variables_dialog_error(cx),
            Some("名称为 DUP 的变量已存在".to_string())
        );
        assert_eq!(pages_entity.read(cx).path_variables_len(cx), 1);

        window.click("settings-path-variables-dialog-cancel", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.path_variables_dialog_open(cx));
            assert_eq!(pages.path_variables_len(cx), 1);
            assert_eq!(
                pages.path_variables_item(0, cx),
                Some(("DUP".to_string(), "C:\\one".to_string()))
            );
            assert!(pages.path_variables_is_dirty(cx));
        }
    })
    .unwrap();
}
