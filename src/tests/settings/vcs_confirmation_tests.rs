//! `vcs.confirmation`（确认 / Confirmation）页行为/持久化/校验与几何测试。
//!
//! 参考：`.scratch/idea-ref/settings/vcs.confirmation.png`（884×692 真实页）与
//! `.scratch/specs/vcs-confirmation.md`；使用公共框架 `SettingsHarness`。

use super::support::SettingsHarness;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, Entity, TestAppContext, Window};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_product_idea::settings_pages::IdeaSettingsPages;
use keyide_ui::settings::ui::SettingsPagesController as _;

const PAGE_ID: &str = "vcs.confirmation";
const PREFIX: &str = "idea.settings.vcs.confirmation";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-confirmation-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn field(pages: &Entity<IdeaSettingsPages>, cx: &App, name: &str) -> String {
    pages
        .read(cx)
        .form_field_value(PAGE_ID, name)
        .unwrap_or_default()
}

fn label_of(window: &Window, id: &str) -> Option<String> {
    window
        .try_find(id.to_string())
        .and_then(|snapshot| snapshot.label().map(str::to_string))
}

fn page_dirty(harness: &SettingsHarness, cx: &App) -> bool {
    let controller = harness.view.read(cx).pages_controller();
    controller.borrow().page_dirty(PAGE_ID, cx)
}

fn input_value(
    window: &Window,
    cx: &App,
    pages: &Entity<IdeaSettingsPages>,
    field_name: &str,
) -> String {
    let _ = window;
    let input = pages
        .read(cx)
        .form_input(PAGE_ID, field_name)
        .unwrap_or_else(|| panic!("缺少输入框 {field_name}"));
    input.read(cx).value().to_string()
}

fn set_field(
    window: &mut Window,
    cx: &mut App,
    pages: &Entity<IdeaSettingsPages>,
    field_name: &str,
    value: &str,
) {
    let input = pages
        .read(cx)
        .form_input(PAGE_ID, field_name)
        .unwrap_or_else(|| panic!("缺少输入框 {field_name}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
    window.render_frame(cx);
}

fn click_in(window: &mut Window, cx: &mut App, id: &str) {
    window.click(id.to_string(), cx);
    window.render_frame(cx);
}

fn select_combo_in(
    window: &mut Window,
    cx: &mut App,
    combo: &str,
    option_prefix: &str,
    index: usize,
) {
    click_in(window, cx, &elem(combo));
    click_in(
        window,
        cx,
        &elem(&format!("{option_prefix}-option-{index}")),
    );
}

fn discard_in(window: &mut Window, cx: &mut App, harness: &SettingsHarness) {
    harness
        .view
        .read(cx)
        .pages_controller()
        .borrow_mut()
        .discard_page(PAGE_ID, window, cx);
    window.render_frame(cx);
}

fn persisted_project(cx: &mut App, key: &str) -> Option<Value> {
    let project = keyide_ui::host::host_project(cx).expect("已打开工程");
    project
        .settings_service()
        .get_raw_in(key, SettingScope::Project)
        .unwrap_or_else(|error| panic!("读取 Project 设置 {key} 失败: {error}"))
}

fn persisted_application(cx: &mut App, key: &str) -> Option<Value> {
    let application = keyide_ui::host::host_application(cx).expect("已装配应用");
    application
        .settings_service()
        .get_raw_in(key, SettingScope::Application)
        .unwrap_or_else(|error| panic!("读取 Application 设置 {key} 失败: {error}"))
}

#[gpui_kit::test]
fn vcs_confirmation_page_defaults_combos_and_disabled_linkage(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert!(window.try_find(elem("page")).is_some());
        assert!(
            window
                .try_find("settings-generic-page-vcs.confirmation")
                .is_none()
        );
        assert!(
            h.view
                .read(cx)
                .pages_controller()
                .borrow()
                .page_content_width(PAGE_ID)
                .is_none()
        );

        for (name, expected) in [
            ("add_confirmation", "ask"),
            ("remove_confirmation", "ask"),
            ("add_external_files_silently", "false"),
            ("options_before", "{}"),
            ("readonly_show_dialog", "true"),
            ("check_locally_changed_conflicts_in_background", "false"),
            ("changed_on_server_interval", "60"),
            ("show_changed_in_last", "false"),
            ("changed_in_last_days", "31"),
            ("show_dirty_recursively", "false"),
            ("show_patch_in_explorer", "ask"),
            ("reload_context", "true"),
            ("limit_history", "true"),
            ("maximum_history_rows", "1000"),
            ("show_drop_commit_dialog", "true"),
            ("show_lst_gutter_markers", "true"),
            ("show_lst_error_stripe_markers", "true"),
            ("show_whitespaces_in_lst", "true"),
        ] {
            assert_eq!(field(&h.pages, cx, name), expected, "默认字段 {name}");
        }
        assert_eq!(
            field(&h.pages, cx, "options_visible"),
            "Update:更新:适用于 Git"
        );
        assert_eq!(field(&h.pages, cx, "git_extension_visible"), "true");
        assert_eq!(field(&h.pages, cx, "combo_open"), "none");
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_on_server_interval"),
            "60"
        );
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_in_last_days"),
            "31"
        );
        assert_eq!(
            input_value(window, cx, &h.pages, "maximum_history_rows"),
            "1000"
        );

        for (id, text) in [
            ("add-combo", "询问"),
            ("remove-combo", "询问"),
            ("patch-combo", "询问"),
            ("drop-comment", "适用于 Git"),
            (
                "changed-comment",
                "修改的文件将在外部堆栈跟踪和调试时高亮显示。",
            ),
            (
                "reload-comment",
                "工作区是一组打开的文件、当前运行配置以及与分支关联的断点。",
            ),
        ] {
            assert_eq!(
                label_of(window, &elem(id)).as_deref(),
                Some(text),
                "文本 {id}"
            );
        }
        for (id, state) in [
            ("add-external", "未勾选"),
            ("option-Update", "已勾选"),
            ("readonly", "已勾选"),
            ("drop-commit", "已勾选"),
            ("conflicts", "未勾选"),
            ("changed-last", "未勾选"),
            ("dirty-recursively", "未勾选"),
            ("reload-context", "已勾选"),
            ("limit-history", "已勾选"),
            ("lst-gutter", "已勾选"),
            ("lst-error", "已勾选"),
            ("lst-whitespaces", "已勾选"),
        ] {
            assert_eq!(
                label_of(window, &elem(id)).as_deref(),
                Some(state),
                "勾选态 {id}"
            );
        }
        for other in ["Add", "Remove", "Checkout", "Status", "Edit"] {
            assert!(
                window.try_find(elem(&format!("option-{other}"))).is_none(),
                "无适用 VCS 的标准选项 {other} 不应显示"
            );
        }
        assert!(!page_dirty(h, cx));

        // 禁用复选与禁用 spinner 箭头不可交互，值保留。
        window.click(elem("add-external"), cx);
        window.click(elem("interval-spinner-up"), cx);
        window.click(elem("days-spinner-down"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("add-external")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_on_server_interval"),
            "60"
        );
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_in_last_days"),
            "31"
        );
        assert_eq!(field(&h.pages, cx, "changed_on_server_interval"), "60");

        // 删除下拉三项顺序与净变化脏态。
        window.click(elem("remove-combo"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "combo_open"), "remove");
        assert!(window.try_find(elem("combo-menu")).is_some());
        for (index, text) in [(0, "询问"), (1, "不移除"), (2, "无提示移除")] {
            assert_eq!(
                label_of(window, &elem(&format!("remove-option-{index}"))).as_deref(),
                Some(text),
                "删除下拉项 {index}"
            );
        }
        window.click(elem("remove-option-2"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("remove-combo")).as_deref(),
            Some("无提示移除")
        );
        assert_eq!(field(&h.pages, cx, "combo_open"), "none");
        assert!(page_dirty(h, cx));
        select_combo_in(window, cx, "remove-combo", "remove", 0);
        assert_eq!(
            label_of(window, &elem("remove-combo")).as_deref(),
            Some("询问")
        );
        assert!(!page_dirty(h, cx), "恢复原值后不应保持脏态");

        // 补丁下拉顺序与 net-zero 脏态。
        window.click(elem("patch-combo"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "combo_open"), "patch");
        for (index, text) in [
            (0, "询问"),
            (1, "不执行任何操作"),
            (2, "在 资源管理器 中显示"),
        ] {
            assert_eq!(
                label_of(window, &elem(&format!("patch-option-{index}"))).as_deref(),
                Some(text),
                "补丁下拉项 {index}"
            );
        }
        window.click(elem("patch-option-2"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("patch-combo")).as_deref(),
            Some("在 资源管理器 中显示")
        );
        assert!(page_dirty(h, cx));
        select_combo_in(window, cx, "patch-combo", "patch", 0);
        assert_eq!(
            label_of(window, &elem("patch-combo")).as_deref(),
            Some("询问")
        );
        assert!(!page_dirty(h, cx));

        // 创建下拉顺序、外部文件复选联动与禁用保值。
        window.click(elem("add-combo"), cx);
        window.render_frame(cx);
        for (index, text) in [(0, "询问"), (1, "不添加"), (2, "无提示添加")] {
            assert_eq!(
                label_of(window, &elem(&format!("add-option-{index}"))).as_deref(),
                Some(text),
                "创建下拉项 {index}"
            );
        }
        window.click(elem("add-option-2"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("add-combo")).as_deref(),
            Some("无提示添加")
        );
        window.click(elem("add-external"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("add-external")).as_deref(),
            Some("已勾选")
        );
        assert!(page_dirty(h, cx));
        select_combo_in(window, cx, "add-combo", "add", 1);
        assert_eq!(
            label_of(window, &elem("add-external")).as_deref(),
            Some("已勾选"),
            "切到禁用态后值应保留"
        );
        window.click(elem("add-external"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("add-external")).as_deref(),
            Some("已勾选")
        );
        select_combo_in(window, cx, "add-combo", "add", 2);
        window.click(elem("add-external"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("add-external")).as_deref(),
            Some("未勾选")
        );

        // 放弃草稿恢复默认。
        select_combo_in(window, cx, "add-combo", "add", 0);
        discard_in(window, cx, h);
        assert_eq!(
            label_of(window, &elem("add-combo")).as_deref(),
            Some("询问")
        );
        assert_eq!(
            label_of(window, &elem("add-external")).as_deref(),
            Some("未勾选")
        );
        assert!(!page_dirty(h, cx));
    });
    harness.finish();
}

#[gpui_kit::test]
fn vcs_confirmation_checkboxes_spinners_apply_persist_and_discard(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 900.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);

        // 冲突检查复选 → interval spinner 启用、步进 5、边界 clamp、允许非 step 倍数。
        window.click(elem("conflicts"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("conflicts")).as_deref(),
            Some("已勾选")
        );
        window.click(elem("interval-spinner-up"), cx);
        window.render_frame(cx);
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_on_server_interval"),
            "65"
        );
        window.click(elem("interval-spinner-down"), cx);
        window.render_frame(cx);
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_on_server_interval"),
            "60"
        );
        set_field(window, cx, &h.pages, "changed_on_server_interval", "28800");
        window.click(elem("interval-spinner-up"), cx);
        window.render_frame(cx);
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_on_server_interval"),
            "28800"
        );
        set_field(window, cx, &h.pages, "changed_on_server_interval", "5");
        window.click(elem("interval-spinner-down"), cx);
        window.render_frame(cx);
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_on_server_interval"),
            "5"
        );
        set_field(window, cx, &h.pages, "changed_on_server_interval", "61");
        assert_eq!(field(&h.pages, cx, "changed_on_server_interval"), "61");

        // 最近更改复选与天数 spinner。
        window.click(elem("changed-last"), cx);
        window.render_frame(cx);
        set_field(window, cx, &h.pages, "changed_in_last_days", "7");
        assert_eq!(field(&h.pages, cx, "changed_in_last_days"), "7");

        // 历史限制关闭时 spinner 禁用保值，重新开启后可编辑。
        window.click(elem("limit-history"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("limit-history")).as_deref(),
            Some("未勾选")
        );
        window.click(elem("rows-spinner-up"), cx);
        window.render_frame(cx);
        assert_eq!(
            input_value(window, cx, &h.pages, "maximum_history_rows"),
            "1000"
        );
        window.click(elem("limit-history"), cx);
        window.render_frame(cx);
        set_field(window, cx, &h.pages, "maximum_history_rows", "2500");
        assert_eq!(field(&h.pages, cx, "maximum_history_rows"), "2500");

        // 复选与下拉。
        window.click(elem("reload-context"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("reload-context")).as_deref(),
            Some("未勾选")
        );
        window.click(elem("readonly"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("readonly")).as_deref(),
            Some("未勾选")
        );
        window.click(elem("drop-commit"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("drop-commit")).as_deref(),
            Some("未勾选")
        );
        window.click(elem("dirty-recursively"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("dirty-recursively")).as_deref(),
            Some("已勾选")
        );
        window.click(elem("option-Update"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("option-Update")).as_deref(),
            Some("未勾选")
        );
        select_combo_in(window, cx, "patch-combo", "patch", 2);

        // Gutter：首项联动子项禁用，值保留；恢复后改子项。
        window.click(elem("lst-gutter"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("lst-gutter")).as_deref(),
            Some("未勾选")
        );
        window.click(elem("lst-error"), cx);
        window.click(elem("lst-whitespaces"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("lst-error")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("lst-whitespaces")).as_deref(),
            Some("已勾选")
        );
        window.click(elem("lst-gutter"), cx);
        window.render_frame(cx);
        window.click(elem("lst-error"), cx);
        window.click(elem("lst-whitespaces"), cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("lst-error")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("lst-whitespaces")).as_deref(),
            Some("未勾选")
        );

        // 非法 spinner 文本阻止 Apply，不写盘；修正后应用成功。
        assert!(page_dirty(h, cx));
        set_field(window, cx, &h.pages, "changed_on_server_interval", "abc");
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert!(
            h.view_message(window)
                .unwrap_or_default()
                .contains("检查与服务器冲突的时间间隔")
        );
        assert_eq!(
            persisted_project(cx, &page_key("changed_on_server_interval")),
            None
        );
        set_field(window, cx, &h.pages, "changed_on_server_interval", "61");
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert!(!page_dirty(h, cx));

        // Project / Application 作用域精确持久化 + 稀疏写。
        for (field_name, expected) in [
            ("options_before", json!({"Update": false})),
            ("readonly_show_dialog", json!(false)),
            ("check_locally_changed_conflicts_in_background", json!(true)),
            ("changed_on_server_interval", json!(61)),
            ("show_changed_in_last", json!(true)),
            ("changed_in_last_days", json!(7)),
            ("show_dirty_recursively", json!(true)),
            ("show_patch_in_explorer", json!("yes")),
            ("reload_context", json!(false)),
            ("maximum_history_rows", json!(2500)),
        ] {
            assert_eq!(
                persisted_project(cx, &page_key(field_name)),
                Some(expected),
                "Project 持久化 {field_name}"
            );
        }
        for field_name in [
            "add_confirmation",
            "remove_confirmation",
            "add_external_files_silently",
            "limit_history",
        ] {
            assert_eq!(
                persisted_project(cx, &page_key(field_name)),
                None,
                "未变化键 {field_name} 稀疏写不应落盘"
            );
        }
        for (field_name, expected) in [
            ("show_drop_commit_dialog", json!(false)),
            ("show_lst_error_stripe_markers", json!(false)),
            ("show_whitespaces_in_lst", json!(false)),
        ] {
            assert_eq!(
                persisted_application(cx, &page_key(field_name)),
                Some(expected),
                "Application 持久化 {field_name}"
            );
            assert_eq!(
                persisted_project(cx, &page_key(field_name)),
                None,
                "Application 键不应写到 Project 层 {field_name}"
            );
        }
        assert_eq!(
            persisted_application(cx, &page_key("show_lst_gutter_markers")),
            None,
            "Gutter 首项回滚到默认值后不应写盘"
        );
        assert_eq!(
            persisted_application(cx, &page_key("changed_on_server_interval")),
            None,
            "Project 键不应写到 Application 层"
        );

        // 修改后 discard 恢复已持久化值（含 spinner 文本）。
        window.click(elem("reload-context"), cx);
        window.render_frame(cx);
        set_field(window, cx, &h.pages, "maximum_history_rows", "999");
        select_combo_in(window, cx, "patch-combo", "patch", 1);
        assert!(page_dirty(h, cx));
        h.view
            .read(cx)
            .pages_controller()
            .borrow_mut()
            .discard_page(PAGE_ID, window, cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("reload-context")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("patch-combo")).as_deref(),
            Some("在 资源管理器 中显示")
        );
        assert_eq!(
            input_value(window, cx, &h.pages, "maximum_history_rows"),
            "2500"
        );
        assert!(!page_dirty(h, cx));
    });

    let reopened = harness.open_again(cx);
    reopened.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("conflicts")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("reload-context")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("option-Update")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("lst-error")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("patch-combo")).as_deref(),
            Some("在 资源管理器 中显示")
        );
        assert_eq!(
            input_value(window, cx, &h.pages, "changed_on_server_interval"),
            "61"
        );
        assert_eq!(
            input_value(window, cx, &h.pages, "maximum_history_rows"),
            "2500"
        );
    });
    reopened.finish();
    harness.cleanup();
}

#[gpui_kit::test]
fn vcs_confirmation_options_visibility_schema_and_plugin_state(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        let project = keyide_ui::host::host_project(cx).expect("已打开工程");
        let service = project.settings_service();

        // 预置 options_before：Update 未勾选、Add 非标准可见但值保留。
        service
            .set_raw(
                &page_key("options_before"),
                SettingScope::Project,
                json!({"Update": false, "Add": false}),
            )
            .expect("预置 options_before");
        h.view
            .read(cx)
            .pages_controller()
            .borrow_mut()
            .discard_page(PAGE_ID, window, cx);
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("option-Update")).as_deref(),
            Some("未勾选")
        );
        assert!(window.try_find(elem("option-Add")).is_none());
        assert_eq!(
            field(&h.pages, cx, "options_before"),
            r#"{"Add":false,"Update":false}"#
        );
        assert!(!page_dirty(h, cx));

        // 勾回 Update 并改其他项：Apply 保留不可见的 Add:false。
        window.click(elem("option-Update"), cx);
        window.click(elem("dirty-recursively"), cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted_project(cx, &page_key("options_before")),
            Some(json!({"Add": false}))
        );

        // Schema 直接写入拒绝非法值、接受边界值。
        let invalid_cases: Vec<(&str, SettingScope, Value)> = vec![
            ("add_confirmation", SettingScope::Project, json!("bogus")),
            (
                "remove_confirmation",
                SettingScope::Project,
                json!("DO_ACTION_SILENTLY"),
            ),
            (
                "add_external_files_silently",
                SettingScope::Project,
                json!(1),
            ),
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!(4),
            ),
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!(28_801),
            ),
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!(60.5),
            ),
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!("60"),
            ),
            ("changed_in_last_days", SettingScope::Project, json!(0)),
            ("changed_in_last_days", SettingScope::Project, json!(32)),
            ("maximum_history_rows", SettingScope::Project, json!(9)),
            (
                "maximum_history_rows",
                SettingScope::Project,
                json!(1_000_001),
            ),
            ("options_before", SettingScope::Project, json!([])),
            (
                "options_before",
                SettingScope::Project,
                json!({"Update": 1}),
            ),
            ("options_before", SettingScope::Project, json!({"": false})),
            (
                "show_patch_in_explorer",
                SettingScope::Project,
                json!("maybe"),
            ),
            (
                "show_drop_commit_dialog",
                SettingScope::Application,
                json!("false"),
            ),
        ];
        for (field_name, scope, value) in invalid_cases {
            assert!(
                service
                    .set_raw(&page_key(field_name), scope, value.clone())
                    .is_err(),
                "非法值应被拒绝: {field_name} = {value}"
            );
        }
        let valid_cases: Vec<(&str, SettingScope, Value)> = vec![
            (
                "add_confirmation",
                SettingScope::Project,
                json!("do_action_silently"),
            ),
            (
                "remove_confirmation",
                SettingScope::Project,
                json!("do_nothing_silently"),
            ),
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!(5),
            ),
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!(28_800),
            ),
            ("changed_in_last_days", SettingScope::Project, json!(1)),
            ("changed_in_last_days", SettingScope::Project, json!(31)),
            ("maximum_history_rows", SettingScope::Project, json!(10)),
            (
                "maximum_history_rows",
                SettingScope::Project,
                json!(1_000_000),
            ),
            (
                "options_before",
                SettingScope::Project,
                json!({"Update": false}),
            ),
            ("show_patch_in_explorer", SettingScope::Project, json!("no")),
            (
                "show_drop_commit_dialog",
                SettingScope::Application,
                json!(false),
            ),
        ];
        for (field_name, scope, value) in valid_cases {
            service
                .set_raw(&page_key(field_name), scope, value.clone())
                .unwrap_or_else(|error| panic!("合法值 {field_name}={value} 应成功: {error}"));
        }

        // Git 插件禁用：drop commits 行与 Show options before 的 Update 消失，其余页保持。
        let application = keyide_ui::host::host_application(cx).expect("已装配应用");
        application
            .set_plugin_enabled("git", false)
            .expect("禁用 Git 插件设置");
        h.view
            .read(cx)
            .pages_controller()
            .borrow_mut()
            .discard_page(PAGE_ID, window, cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "git_extension_visible"), "false");
        assert!(window.try_find(elem("drop-commit")).is_none());
        assert!(window.try_find(elem("drop-comment")).is_none());
        assert!(window.try_find(elem("option-Update")).is_none());
        assert_eq!(field(&h.pages, cx, "options_visible"), "");
        assert!(window.try_find(elem("readonly")).is_some());
        assert!(window.try_find(elem("conflicts")).is_some());

        application
            .set_plugin_enabled("git", true)
            .expect("恢复 Git 插件设置");
        h.view
            .read(cx)
            .pages_controller()
            .borrow_mut()
            .discard_page(PAGE_ID, window, cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "git_extension_visible"), "true");
        assert!(window.try_find(elem("drop-commit")).is_some());
        assert!(window.try_find(elem("option-Update")).is_some());
        assert_eq!(
            field(&h.pages, cx, "options_visible"),
            "Update:更新:适用于 Git"
        );
    });
    harness.finish();
}

#[gpui_kit::test]
fn vcs_confirmation_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, page_w, page_h) = h.page_bounds(window);
        assert_eq!(page_w, 582.);
        assert_eq!(page_h, 720.);
        assert!(
            h.view
                .read(cx)
                .pages_controller()
                .borrow()
                .page_content_width(PAGE_ID)
                .is_none()
        );
        h.assert_geometry(
            window,
            &[
                (
                    "settings-vcs-confirmation-confirmation-line",
                    (88., 9., 494., 1.),
                ),
                (
                    "settings-vcs-confirmation-changes-line",
                    (63., 248., 519., 1.),
                ),
                (
                    "settings-vcs-confirmation-gutter-line",
                    (50., 599., 532., 1.),
                ),
                (
                    "settings-vcs-confirmation-add-combo",
                    (172., 29., 113., 28.),
                ),
                (
                    "settings-vcs-confirmation-remove-combo",
                    (172., 69., 136., 28.),
                ),
                (
                    "settings-vcs-confirmation-patch-combo",
                    (146., 435., 141., 28.),
                ),
                (
                    "settings-vcs-confirmation-add-external",
                    (301., 35., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-option-Update",
                    (208., 109., 16., 16.),
                ),
                ("settings-vcs-confirmation-readonly", (31., 138., 16., 16.)),
                (
                    "settings-vcs-confirmation-drop-commit",
                    (31., 167., 16., 16.),
                ),
                ("settings-vcs-confirmation-conflicts", (31., 273., 16., 16.)),
                (
                    "settings-vcs-confirmation-changed-last",
                    (31., 313., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-dirty-recursively",
                    (31., 386., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-reload-context",
                    (7., 475., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-limit-history",
                    (7., 547., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-lst-gutter",
                    (31., 625., 16., 16.),
                ),
                ("settings-vcs-confirmation-lst-error", (55., 654., 16., 16.)),
                (
                    "settings-vcs-confirmation-lst-whitespaces",
                    (55., 683., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-interval-spinner",
                    (292., 268., 93., 28.),
                ),
                (
                    "settings-vcs-confirmation-days-spinner",
                    (254., 308., 82., 28.),
                ),
                (
                    "settings-vcs-confirmation-rows-spinner",
                    (123., 542., 115., 28.),
                ),
                (
                    "settings-vcs-confirmation-when-created-label",
                    (31., 35., 140., 16.),
                ),
                (
                    "settings-vcs-confirmation-when-deleted-label",
                    (31., 75., 140., 16.),
                ),
                (
                    "settings-vcs-confirmation-show-options-label",
                    (31., 109., 172., 16.),
                ),
                (
                    "settings-vcs-confirmation-patch-label",
                    (7., 441., 140., 16.),
                ),
                (
                    "settings-vcs-confirmation-minutes-label",
                    (391., 274., 60., 16.),
                ),
                (
                    "settings-vcs-confirmation-days-label",
                    (342., 314., 40., 16.),
                ),
                (
                    "settings-vcs-confirmation-rows-label",
                    (244., 548., 40., 16.),
                ),
                (
                    "settings-vcs-confirmation-drop-comment",
                    (55., 190., 200., 15.),
                ),
                (
                    "settings-vcs-confirmation-changed-comment",
                    (55., 342., 380., 30.),
                ),
                (
                    "settings-vcs-confirmation-reload-comment",
                    (31., 498., 380., 30.),
                ),
            ],
        );
        for id in [
            "settings-vcs-confirmation-confirmation-title",
            "settings-vcs-confirmation-changes-title",
            "settings-vcs-confirmation-gutter-title",
        ] {
            let (x, y, _, height) = h.rel_bounds(window, id);
            assert!(x > 0., "{id} x");
            assert!(y >= 0., "{id} y");
            assert_eq!(height, 16., "{id} 行高");
        }
        let title = h.rel_bounds(window, "settings-vcs-confirmation-confirmation-title");
        assert_eq!((title.0, title.1), (7., 0.));
        let changes = h.rel_bounds(window, "settings-vcs-confirmation-changes-title");
        assert_eq!((changes.0, changes.1), (7., 239.));
        let gutter = h.rel_bounds(window, "settings-vcs-confirmation-gutter-title");
        assert_eq!((gutter.0, gutter.1), (7., 590.));
    });
    harness.finish();
}
