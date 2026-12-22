//! `vcs.confirmation`（确认 / Confirmation）页行为/持久化/校验与几何测试。
//!
//! 参考：`.scratch/idea-ref/settings/vcs.confirmation.png`（884×692 真实页）与
//! `.scratch/specs/vcs-confirmation.md`；使用公共框架 `SettingsHarness` + 声明式 `form` 页。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;

const PAGE_ID: &str = "vcs.confirmation";
const PREFIX: &str = "idea.settings.vcs.confirmation";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-confirmation-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn select_combo(h: &SettingsHarness, cx: &mut TestAppContext, field: &str, option: &str) {
    h.click(cx, &elem(field));
    h.click(cx, &elem(&format!("{field}-option-{option}")));
}

#[gpui_kit::test]
fn vcs_confirmation_page_defaults_combos_and_disabled_linkage(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);
    assert!(h.exists(cx, &elem("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.confirmation"));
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
        assert_eq!(h.field(cx, name), expected, "默认字段 {name}");
    }
    assert_eq!(h.input_text(cx, "changed_on_server_interval"), "60");
    assert_eq!(h.input_text(cx, "changed_in_last_days"), "31");
    assert_eq!(h.input_text(cx, "maximum_history_rows"), "1000");
    for (id, text) in [
        ("add_confirmation", "询问"),
        ("remove_confirmation", "询问"),
        ("show_patch_in_explorer", "询问"),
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
        assert_eq!(h.label(cx, &elem(id)).as_deref(), Some(text), "文本 {id}");
    }
    for (id, state) in [
        ("add_external_files_silently", "未勾选"),
        ("option-Update", "已勾选"),
        ("readonly_show_dialog", "已勾选"),
        ("show_drop_commit_dialog", "已勾选"),
        ("check_locally_changed_conflicts_in_background", "未勾选"),
        ("show_changed_in_last", "未勾选"),
        ("show_dirty_recursively", "未勾选"),
        ("reload_context", "已勾选"),
        ("limit_history", "已勾选"),
        ("show_lst_gutter_markers", "已勾选"),
        ("show_lst_error_stripe_markers", "已勾选"),
        ("show_whitespaces_in_lst", "已勾选"),
    ] {
        assert_eq!(
            h.label(cx, &elem(id)).as_deref(),
            Some(state),
            "勾选态 {id}"
        );
    }
    for other in ["Add", "Remove", "Checkout", "Status", "Edit"] {
        assert!(!h.exists(cx, &elem(&format!("option-{other}"))));
    }
    assert!(!h.dirty(cx));

    // 禁用复选与禁用 spinner 箭头不可交互。
    h.click(cx, &elem("add_external_files_silently"));
    h.click(cx, &elem("changed_on_server_interval-up"));
    h.click(cx, &elem("changed_in_last_days-down"));
    assert_eq!(
        h.label(cx, &elem("add_external_files_silently")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(h.input_text(cx, "changed_on_server_interval"), "60");
    assert_eq!(h.input_text(cx, "changed_in_last_days"), "31");
    assert!(!h.dirty(cx));

    // 删除下拉顺序与净变化脏态。
    h.click(cx, &elem("remove_confirmation"));
    assert!(h.exists(cx, &elem("remove_confirmation-menu")));
    for (key, text) in [
        ("ask", "询问"),
        ("do_nothing_silently", "不移除"),
        ("do_action_silently", "无提示移除"),
    ] {
        assert_eq!(
            h.label(cx, &elem(&format!("remove_confirmation-option-{key}")))
                .as_deref(),
            Some(text)
        );
    }
    h.click(cx, &elem("remove_confirmation-option-do_action_silently"));
    assert_eq!(
        h.label(cx, &elem("remove_confirmation")).as_deref(),
        Some("无提示移除")
    );
    assert!(h.dirty(cx));
    select_combo(&h, cx, "remove_confirmation", "ask");
    assert_eq!(
        h.label(cx, &elem("remove_confirmation")).as_deref(),
        Some("询问")
    );
    assert!(!h.dirty(cx));

    // 补丁下拉顺序与 net-zero 脏态。
    h.click(cx, &elem("show_patch_in_explorer"));
    for (key, text) in [
        ("ask", "询问"),
        ("no", "不执行任何操作"),
        ("yes", "在 资源管理器 中显示"),
    ] {
        assert_eq!(
            h.label(cx, &elem(&format!("show_patch_in_explorer-option-{key}")))
                .as_deref(),
            Some(text)
        );
    }
    h.click(cx, &elem("show_patch_in_explorer-option-yes"));
    assert_eq!(
        h.label(cx, &elem("show_patch_in_explorer")).as_deref(),
        Some("在 资源管理器 中显示")
    );
    assert!(h.dirty(cx));
    select_combo(&h, cx, "show_patch_in_explorer", "ask");
    assert!(!h.dirty(cx));

    // 创建下拉顺序、外部文件复选联动与禁用保值。
    h.click(cx, &elem("add_confirmation"));
    for (key, text) in [
        ("ask", "询问"),
        ("do_nothing_silently", "不添加"),
        ("do_action_silently", "无提示添加"),
    ] {
        assert_eq!(
            h.label(cx, &elem(&format!("add_confirmation-option-{key}")))
                .as_deref(),
            Some(text)
        );
    }
    h.click(cx, &elem("add_confirmation-option-do_action_silently"));
    h.click(cx, &elem("add_external_files_silently"));
    assert_eq!(
        h.label(cx, &elem("add_external_files_silently")).as_deref(),
        Some("已勾选")
    );
    select_combo(&h, cx, "add_confirmation", "do_nothing_silently");
    assert_eq!(
        h.label(cx, &elem("add_external_files_silently")).as_deref(),
        Some("已勾选")
    );
    h.click(cx, &elem("add_external_files_silently"));
    assert_eq!(
        h.label(cx, &elem("add_external_files_silently")).as_deref(),
        Some("已勾选")
    );
    select_combo(&h, cx, "add_confirmation", "do_action_silently");
    h.click(cx, &elem("add_external_files_silently"));
    assert_eq!(
        h.label(cx, &elem("add_external_files_silently")).as_deref(),
        Some("未勾选")
    );
    select_combo(&h, cx, "add_confirmation", "ask");
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("add_confirmation")).as_deref(),
        Some("询问")
    );
    assert_eq!(
        h.label(cx, &elem("add_external_files_silently")).as_deref(),
        Some("未勾选")
    );
    assert!(!h.dirty(cx));
    h.finish();
}

#[gpui_kit::test]
fn vcs_confirmation_checkboxes_spinners_apply_persist_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 900.);
    h.render(cx);

    // Spinner 步进/边界/允许非 step 倍数。
    h.click(cx, &elem("check_locally_changed_conflicts_in_background"));
    h.click(cx, &elem("changed_on_server_interval-up"));
    assert_eq!(h.input_text(cx, "changed_on_server_interval"), "65");
    h.click(cx, &elem("changed_on_server_interval-down"));
    assert_eq!(h.input_text(cx, "changed_on_server_interval"), "60");
    h.set_page_input(cx, "changed_on_server_interval", "28800");
    h.click(cx, &elem("changed_on_server_interval-up"));
    assert_eq!(h.input_text(cx, "changed_on_server_interval"), "28800");
    h.set_page_input(cx, "changed_on_server_interval", "5");
    h.click(cx, &elem("changed_on_server_interval-down"));
    assert_eq!(h.input_text(cx, "changed_on_server_interval"), "5");
    h.set_page_input(cx, "changed_on_server_interval", "61");

    h.click(cx, &elem("show_changed_in_last"));
    h.set_page_input(cx, "changed_in_last_days", "7");

    // 历史限制关闭时 spinner 禁用保值，恢复后可编辑。
    h.click(cx, &elem("limit_history"));
    h.click(cx, &elem("maximum_history_rows-up"));
    assert_eq!(h.input_text(cx, "maximum_history_rows"), "1000");
    h.click(cx, &elem("limit_history"));
    h.set_page_input(cx, "maximum_history_rows", "2500");

    for (id, expected) in [
        ("reload_context", "未勾选"),
        ("readonly_show_dialog", "未勾选"),
        ("show_drop_commit_dialog", "未勾选"),
        ("show_dirty_recursively", "已勾选"),
        ("option-Update", "未勾选"),
    ] {
        h.click(cx, &elem(id));
        assert_eq!(h.label(cx, &elem(id)).as_deref(), Some(expected), "{id}");
    }
    select_combo(&h, cx, "show_patch_in_explorer", "yes");

    // Gutter 首项联动子项禁用保值，恢复后改子项。
    h.click(cx, &elem("show_lst_gutter_markers"));
    h.click(cx, &elem("show_lst_error_stripe_markers"));
    h.click(cx, &elem("show_whitespaces_in_lst"));
    assert_eq!(
        h.label(cx, &elem("show_lst_error_stripe_markers"))
            .as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("show_whitespaces_in_lst")).as_deref(),
        Some("已勾选")
    );
    h.click(cx, &elem("show_lst_gutter_markers"));
    h.click(cx, &elem("show_lst_error_stripe_markers"));
    h.click(cx, &elem("show_whitespaces_in_lst"));
    assert_eq!(
        h.label(cx, &elem("show_lst_error_stripe_markers"))
            .as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("show_whitespaces_in_lst")).as_deref(),
        Some("未勾选")
    );

    // 非法 spinner 文本阻止 Apply，不写盘；修正后应用成功。
    assert!(h.dirty(cx));
    h.set_page_input(cx, "changed_on_server_interval", "abc");
    assert_eq!(h.apply(cx).as_deref(), Some("请输入数字"));
    assert_eq!(
        h.raw_project(cx, &page_key("changed_on_server_interval")),
        None
    );
    h.set_page_input(cx, "changed_on_server_interval", "99999");
    assert_eq!(h.apply(cx).as_deref(), Some("请输入 5 到 28800 的数字"));
    assert_eq!(
        h.raw_project(cx, &page_key("changed_on_server_interval")),
        None
    );
    h.set_page_input(cx, "changed_on_server_interval", "61");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));

    for (name, expected) in [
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
            h.raw_project(cx, &page_key(name)),
            Some(expected),
            "Project {name}"
        );
    }
    for name in [
        "add_confirmation",
        "remove_confirmation",
        "add_external_files_silently",
        "limit_history",
    ] {
        assert_eq!(h.raw_project(cx, &page_key(name)), None, "稀疏写 {name}");
    }
    for (name, expected) in [
        ("show_drop_commit_dialog", json!(false)),
        ("show_lst_error_stripe_markers", json!(false)),
        ("show_whitespaces_in_lst", json!(false)),
    ] {
        assert_eq!(
            h.raw_application(cx, &page_key(name)),
            Some(expected),
            "App {name}"
        );
        assert_eq!(
            h.raw_project(cx, &page_key(name)),
            None,
            "App 键不写 Project {name}"
        );
    }
    assert_eq!(
        h.raw_application(cx, &page_key("show_lst_gutter_markers")),
        None
    );
    assert_eq!(
        h.raw_application(cx, &page_key("changed_on_server_interval")),
        None
    );

    // 修改后 discard 恢复已持久化值（含 spinner 文本）。
    h.click(cx, &elem("reload_context"));
    h.set_page_input(cx, "maximum_history_rows", "999");
    select_combo(&h, cx, "show_patch_in_explorer", "no");
    assert!(h.dirty(cx));
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("reload_context")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("show_patch_in_explorer")).as_deref(),
        Some("在 资源管理器 中显示")
    );
    assert_eq!(h.input_text(cx, "maximum_history_rows"), "2500");
    assert!(!h.dirty(cx));

    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(
        reopened
            .label(cx, &elem("check_locally_changed_conflicts_in_background"))
            .as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        reopened.label(cx, &elem("reload_context")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        reopened.label(cx, &elem("option-Update")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("show_lst_error_stripe_markers"))
            .as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("show_patch_in_explorer"))
            .as_deref(),
        Some("在 资源管理器 中显示")
    );
    assert_eq!(reopened.input_text(cx, "changed_on_server_interval"), "61");
    assert_eq!(reopened.input_text(cx, "maximum_history_rows"), "2500");
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_confirmation_options_visibility_schema_and_plugin_state(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);

    // 预置 options_before：Update 未勾选、Add 不可见但保留。
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        project
            .settings_service()
            .set_raw(
                &page_key("options_before"),
                SettingScope::Project,
                json!({"Update": false, "Add": false}),
            )
            .expect("预置 options_before");
    });
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("option-Update")).as_deref(),
        Some("未勾选")
    );
    assert!(!h.exists(cx, &elem("option-Add")));
    assert_eq!(
        h.field(cx, "options_before").parse::<Value>().unwrap(),
        json!({"Update": false, "Add": false})
    );
    assert!(!h.dirty(cx));
    h.click(cx, &elem("option-Update"));
    h.click(cx, &elem("show_dirty_recursively"));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(cx, &page_key("options_before")),
        Some(json!({"Add": false}))
    );

    // schema 拒绝非法值、接受边界值。
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for (field, scope, value) in [
            ("add_confirmation", SettingScope::Project, json!("bogus")),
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
                json!(28801),
            ),
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!(60.5),
            ),
            ("changed_in_last_days", SettingScope::Project, json!(0)),
            ("changed_in_last_days", SettingScope::Project, json!(32)),
            ("maximum_history_rows", SettingScope::Project, json!(9)),
            (
                "maximum_history_rows",
                SettingScope::Project,
                json!(1000001),
            ),
            ("options_before", SettingScope::Project, json!([])),
            (
                "options_before",
                SettingScope::Project,
                json!({"Update": 1}),
            ),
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
        ] {
            assert!(
                service
                    .set_raw(&page_key(field), scope, value.clone())
                    .is_err(),
                "非法值应拒绝: {field}={value}"
            );
        }
        for (field, scope, value) in [
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!(5),
            ),
            (
                "changed_on_server_interval",
                SettingScope::Project,
                json!(28800),
            ),
            ("changed_in_last_days", SettingScope::Project, json!(1)),
            ("changed_in_last_days", SettingScope::Project, json!(31)),
            ("maximum_history_rows", SettingScope::Project, json!(10)),
            (
                "maximum_history_rows",
                SettingScope::Project,
                json!(1000000),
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
        ] {
            service
                .set_raw(&page_key(field), scope, value.clone())
                .unwrap_or_else(|error| panic!("合法值 {field}={value}: {error}"));
        }
    });

    // Git 插件禁用：drop commits 与 Update 选项隐藏；恢复后重现。
    h.update_window(cx, |_, cx, _| {
        keyide_ui::api::host::host_application(cx)
            .expect("应用")
            .set_plugin_enabled("git", false)
            .expect("禁用 Git");
    });
    h.discard(cx);
    assert!(!h.exists(cx, &elem("show_drop_commit_dialog")));
    assert!(!h.exists(cx, &elem("drop-comment")));
    assert!(!h.exists(cx, &elem("option-Update")));
    assert!(h.exists(cx, &elem("readonly_show_dialog")));
    assert!(h.exists(cx, &elem("check_locally_changed_conflicts_in_background")));
    h.update_window(cx, |_, cx, _| {
        keyide_ui::api::host::host_application(cx)
            .expect("应用")
            .set_plugin_enabled("git", true)
            .expect("恢复 Git");
    });
    h.discard(cx);
    assert!(h.exists(cx, &elem("show_drop_commit_dialog")));
    assert!(h.exists(cx, &elem("option-Update")));
    h.finish();
}

#[gpui_kit::test]
fn vcs_confirmation_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!((width, height), (582., 720.));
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
                    "settings-vcs-confirmation-add_confirmation",
                    (172., 29., 113., 28.),
                ),
                (
                    "settings-vcs-confirmation-remove_confirmation",
                    (172., 69., 136., 28.),
                ),
                (
                    "settings-vcs-confirmation-show_patch_in_explorer",
                    (146., 435., 141., 28.),
                ),
                (
                    "settings-vcs-confirmation-add_external_files_silently",
                    (301., 35., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-option-Update",
                    (208., 109., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-readonly_show_dialog",
                    (31., 138., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-show_drop_commit_dialog",
                    (31., 167., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-check_locally_changed_conflicts_in_background",
                    (31., 273., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-show_changed_in_last",
                    (31., 313., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-show_dirty_recursively",
                    (31., 386., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-reload_context",
                    (7., 475., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-limit_history",
                    (7., 547., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-show_lst_gutter_markers",
                    (31., 625., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-show_lst_error_stripe_markers",
                    (55., 654., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-show_whitespaces_in_lst",
                    (55., 683., 16., 16.),
                ),
                (
                    "settings-vcs-confirmation-changed_on_server_interval",
                    (292., 268., 93., 28.),
                ),
                (
                    "settings-vcs-confirmation-changed_in_last_days",
                    (254., 308., 82., 28.),
                ),
                (
                    "settings-vcs-confirmation-maximum_history_rows",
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
                    "settings-vcs-confirmation-changed_on_server_interval-unit",
                    (391., 274., 60., 16.),
                ),
                (
                    "settings-vcs-confirmation-changed_in_last_days-unit",
                    (342., 314., 40., 16.),
                ),
                (
                    "settings-vcs-confirmation-maximum_history_rows-unit",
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
        for (id, pos) in [
            ("settings-vcs-confirmation-confirmation-title", (7., 0.)),
            ("settings-vcs-confirmation-changes-title", (7., 239.)),
            ("settings-vcs-confirmation-gutter-title", (7., 590.)),
        ] {
            let (x, y, _, height) = h.rel_bounds(window, id);
            assert_eq!((x, y, height), (pos.0, pos.1, 16.), "{id}");
        }
    });
    h.finish();
}
