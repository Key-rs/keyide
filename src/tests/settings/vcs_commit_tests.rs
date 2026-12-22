//! `vcs.commit`（提交 / Commit）页行为/持久化/校验/弹层与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::execution::RunConfiguration;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;

const PAGE_ID: &str = "vcs.commit";
const PREFIX: &str = "idea.settings.vcs-commit";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-commit-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

#[gpui_kit::test]
fn vcs_commit_page_defaults_inspections_apply_schema_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);
    assert!(h.exists(cx, &elem("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.commit"));
    assert_eq!(
        h.label(cx, &elem("clear-initial-message")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("inspections-label")).as_deref(),
        Some("提交消息检查:")
    );
    for (index, name) in ["主题与正文之间的空白行", "限制正文行", "限制主题行"]
        .iter()
        .enumerate()
    {
        assert_eq!(
            h.label(cx, &elem(&format!("inspection-row-{index}")))
                .as_deref(),
            Some(*name)
        );
        assert_eq!(
            h.label(cx, &elem(&format!("inspection-enabled-{index}")))
                .as_deref(),
            Some("未勾选")
        );
    }
    assert_eq!(
        h.label(cx, &elem("severity-combo")).as_deref(),
        Some("警告")
    );
    // 默认选中 row0 且未启用：详情控件禁用（点击不弹菜单/不出现边距控件）。
    h.click(cx, &elem("severity-combo"));
    assert!(!h.exists(cx, &elem("severity-menu")));
    assert!(!h.exists(cx, &elem("right-margin-label")));
    assert!(!h.exists(cx, &elem("body-right-margin")));

    for (id, state) in [
        ("reformat", "未勾选"),
        ("rearrange", "未勾选"),
        ("optimize-imports", "未勾选"),
        ("cleanup", "未勾选"),
        ("update-copyright", "未勾选"),
        ("analyze-code", "已勾选"),
        ("check-todo", "已勾选"),
        ("run-configuration", "未勾选"),
        ("postpone-slow-checks", "已勾选"),
    ] {
        assert_eq!(
            h.label(cx, &elem(id)).as_deref(),
            Some(state),
            "默认勾选 {id}"
        );
    }
    assert_eq!(
        h.label(cx, &elem("cleanup-profile-link")).as_deref(),
        Some("选择配置文件")
    );
    assert_eq!(
        h.label(cx, &elem("todo-configure-link")).as_deref(),
        Some("配置")
    );
    assert_eq!(
        h.label(cx, &elem("run-configuration-link")).as_deref(),
        Some("选择配置")
    );
    assert_eq!(
        h.label(cx, &elem("postpone-comment")).as_deref(),
        Some("失败的检查不会阻止提交")
    );
    assert_eq!(
        h.label(cx, &elem("commit-checks-title")).as_deref(),
        Some("Commit检查")
    );
    assert_eq!(
        h.label(cx, &elem("advanced-checks-title")).as_deref(),
        Some("高级 Commit 检查")
    );
    assert!(!h.dirty(cx));

    // 真实空数据源弹层：profile / TODO 显示真实空态。
    h.click(cx, &elem("cleanup-profile-link"));
    assert_eq!(
        h.label(cx, &elem("profile-menu")).as_deref(),
        Some("没有可用的配置文件")
    );
    h.click(cx, &elem("menu-backdrop"));
    assert!(!h.exists(cx, &elem("profile-menu")));

    // 选中 row1：出现正文 spinner/两个复选，仍全部禁用。
    h.click(cx, &elem("inspection-row-1"));
    assert_eq!(h.input_text(cx, "body_right_margin"), "72");
    assert_eq!(
        h.label(cx, &elem("show-right-margin")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("wrap-when-typing")).as_deref(),
        Some("未勾选")
    );
    h.click(cx, &elem("show-right-margin"));
    h.click(cx, &elem("wrap-when-typing"));
    assert_eq!(
        h.label(cx, &elem("show-right-margin")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("wrap-when-typing")).as_deref(),
        Some("未勾选")
    );
    assert!(!h.dirty(cx));

    // 启用 row1 后详情控件可用：severity 菜单、弱警告、spinner 输入与箭头。
    h.click(cx, &elem("inspection-enabled-1"));
    assert_eq!(
        h.label(cx, &elem("inspection-enabled-1")).as_deref(),
        Some("已勾选")
    );
    h.click(cx, &elem("severity-combo"));
    assert!(h.exists(cx, &elem("severity-menu")));
    assert_eq!(
        h.label(cx, &elem("severity-option-error")).as_deref(),
        Some("错误")
    );
    assert_eq!(
        h.label(cx, &elem("severity-option-warning")).as_deref(),
        Some("警告")
    );
    assert_eq!(
        h.label(cx, &elem("severity-option-weak_warning"))
            .as_deref(),
        Some("弱警告")
    );
    h.click(cx, &elem("severity-option-weak_warning"));
    assert!(!h.exists(cx, &elem("severity-menu")));
    assert_eq!(
        h.label(cx, &elem("severity-combo")).as_deref(),
        Some("弱警告")
    );
    h.click(cx, &elem("body-right-margin-up"));
    assert_eq!(h.input_text(cx, "body_right_margin"), "73");
    h.set_page_input(cx, "body_right_margin", "80");
    h.click(cx, &elem("show-right-margin"));
    h.click(cx, &elem("wrap-when-typing"));
    assert_eq!(
        h.label(cx, &elem("show-right-margin")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("wrap-when-typing")).as_deref(),
        Some("已勾选")
    );

    // 选中 row2：仅 subject spinner，无 Show/Wrap。
    h.click(cx, &elem("inspection-row-2"));
    assert!(h.exists(cx, &elem("subject-right-margin")));
    assert!(!h.exists(cx, &elem("body-right-margin")));
    assert!(!h.exists(cx, &elem("show-right-margin")));
    h.set_page_input(cx, "subject_right_margin", "90");

    // 顶部与检查组复选修改。
    h.click(cx, &elem("clear-initial-message"));
    h.click(cx, &elem("reformat"));
    h.click(cx, &elem("cleanup"));
    h.click(cx, &elem("analyze-code"));
    h.click(cx, &elem("check-todo"));
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));

    let config = h
        .raw_project(cx, &page_key("configuration"))
        .expect("Project 应写入 configuration");
    assert_eq!(config["clear_initial_commit_message"], json!(true));
    assert_eq!(config["reformat_before_commit"], json!(true));
    assert_eq!(config["cleanup_before_commit"], json!(true));
    assert_eq!(config["analyze_code_before_commit"], json!(false));
    assert_eq!(config["check_todo"], json!(false));
    assert_eq!(config["use_commit_message_margin"], json!(false));
    assert_eq!(config["wrap_when_typing_reaches_right_margin"], json!(true));
    assert_eq!(config["postpone_slow_checks"], json!(true));
    assert_eq!(config["rearrange_before_commit"], json!(false));
    let profile = h
        .raw_project(cx, &page_key("inspection-profile"))
        .expect("Project 应写入 inspection-profile");
    assert_eq!(profile["version"], json!(1));
    assert_eq!(
        profile["inspections"]["body_limit"],
        json!({"enabled": true, "severity": "weak_warning", "right_margin": 80})
    );
    assert_eq!(
        profile["inspections"]["subject_limit"]["right_margin"],
        json!(90)
    );
    assert_eq!(
        profile["inspections"]["subject_limit"]["enabled"],
        json!(false)
    );
    assert_eq!(
        profile["inspections"]["subject_body_separation"]["severity"],
        json!("warning")
    );
    assert_eq!(h.raw_application(cx, &page_key("configuration")), None);

    // schema：非法 configuration/profile raw 值被拒绝；合法边界值接受。
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for (key, scope, bad) in [
            (
                page_key("configuration"),
                SettingScope::Project,
                json!({"clear_initial_commit_message": "yes"}),
            ),
            (
                page_key("configuration"),
                SettingScope::Project,
                json!({"cleanup_profile": 1}),
            ),
            (
                page_key("configuration"),
                SettingScope::Project,
                json!({"run_configuration_id": "a"}),
            ),
            (
                page_key("inspection-profile"),
                SettingScope::Project,
                json!({"version": 2}),
            ),
            (
                page_key("inspection-profile"),
                SettingScope::Project,
                json!({"inspections": {"body_limit": {"severity": "fatal"}}}),
            ),
            (
                page_key("inspection-profile"),
                SettingScope::Project,
                json!({"inspections": {"subject_limit": {"right_margin": 10001}}}),
            ),
        ] {
            assert!(
                service.set_raw(&key, scope, bad.clone()).is_err(),
                "非法值应拒绝 {key}={bad}"
            );
        }
        service
            .set_raw(
                &page_key("inspection-profile"),
                SettingScope::Project,
                json!({"inspections": {"subject_limit": {"right_margin": 0}}}),
            )
            .expect("0 为合法右边距");
    });
    // 还原 schema 测试直接写入的值，保持后续 discard 基线。
    h.write_raw_project(cx, &page_key("inspection-profile"), profile.clone());

    // discard 恢复复选与检查面板草稿（选中回到 row0；重开窗口读回持久化）。
    h.click(cx, &elem("clear-initial-message"));
    h.click(cx, &elem("reformat"));
    h.click(cx, &elem("inspection-row-1"));
    h.click(cx, &elem("inspection-enabled-1"));
    assert!(h.dirty(cx));
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.label(cx, &elem("clear-initial-message")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(h.label(cx, &elem("reformat")).as_deref(), Some("已勾选"));
    assert_eq!(
        h.label(cx, &elem("severity-combo")).as_deref(),
        Some("警告")
    );
    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(
        reopened
            .label(cx, &elem("clear-initial-message"))
            .as_deref(),
        Some("已勾选")
    );
    reopened.click(cx, &elem("inspection-row-1"));
    assert_eq!(
        reopened.label(cx, &elem("inspection-enabled-1")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        reopened.label(cx, &elem("severity-combo")).as_deref(),
        Some("弱警告")
    );
    assert_eq!(reopened.input_text(cx, "body_right_margin"), "80");
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_commit_page_links_todo_profile_and_real_run_configuration(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);

    // TODO 真实空态。
    h.click(cx, &elem("todo-configure-link"));
    assert_eq!(
        h.label(cx, &elem("todo-menu")).as_deref(),
        Some("没有可用的筛选器")
    );
    h.click(cx, &elem("menu-backdrop"));

    // 真实运行配置列表来自 Project::run_manager()。
    h.click(cx, &elem("run-configuration-link"));
    assert_eq!(
        h.label(cx, &elem("run-configuration-menu")).as_deref(),
        Some("没有可用的运行配置")
    );
    h.click(cx, &elem("menu-backdrop"));
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        project
            .run_manager()
            .add(RunConfiguration::new("cfg1", "构建任务", "echo"))
            .expect("添加真实运行配置");
    });
    h.render(cx);
    h.click(cx, &elem("run-configuration-link"));
    assert_eq!(
        h.label(cx, &elem("run-configuration-option-cfg1"))
            .as_deref(),
        Some("构建任务")
    );
    h.click(cx, &elem("run-configuration-option-cfg1"));
    assert!(!h.exists(cx, &elem("run-configuration-menu")));
    assert_eq!(
        h.label(cx, &elem("run-configuration")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("run-configuration-link")).as_deref(),
        Some("选择配置")
    );
    assert!(h.dirty(cx));

    // 预置已存 TODO 过滤名与 cleanup profile 时，弹层提供清除入口并更新文案。
    let mut config = h
        .raw_project(cx, &page_key("configuration"))
        .unwrap_or_else(|| json!({}));
    config["todo_filter_name"] = json!("My TODO");
    config["cleanup_profile"] = json!("Strict");
    h.write_raw_project(cx, &page_key("configuration"), config);
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("cleanup-label")).as_deref(),
        Some("使用 'Strict' 配置文件清理(&L)")
    );
    assert_eq!(
        h.label(cx, &elem("check-todo-label")).as_deref(),
        Some("检查 TODO (筛选器: My TODO)")
    );
    h.click(cx, &elem("cleanup-profile-link"));
    assert_eq!(
        h.label(cx, &elem("profile-option-default")).as_deref(),
        Some("使用默认配置文件")
    );
    h.click(cx, &elem("profile-option-default"));
    assert_eq!(
        h.label(cx, &elem("cleanup-label")).as_deref(),
        Some("清理(&L)")
    );
    h.click(cx, &elem("todo-configure-link"));
    assert_eq!(
        h.label(cx, &elem("todo-option-clear")).as_deref(),
        Some("清除筛选器")
    );
    h.click(cx, &elem("todo-option-clear"));
    assert_eq!(
        h.label(cx, &elem("check-todo-label")).as_deref(),
        Some("检查 TODO")
    );

    h.click(cx, &elem("run-configuration-link"));
    h.click(cx, &elem("run-configuration-option-cfg1"));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    let config = h
        .raw_project(cx, &page_key("configuration"))
        .expect("configuration");
    assert_eq!(config["run_configuration_enabled"], json!(true));
    assert_eq!(config["run_configuration_id"], json!("cfg1"));
    assert_eq!(config["run_configuration_name"], json!("构建任务"));
    assert!(config["cleanup_profile"].is_null());
    assert!(config["todo_filter_name"].is_null());
    h.finish();
}

#[gpui_kit::test]
fn vcs_commit_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!((width, height), (582., 579.));
        h.assert_geometry(
            window,
            &[
                (
                    "settings-vcs-commit-clear-initial-message",
                    (0., 0., 16., 16.),
                ),
                (
                    "settings-vcs-commit-inspections-label",
                    (0., 49., 240., 16.),
                ),
                ("settings-vcs-commit-inspection-tree", (0., 72., 288., 120.)),
                ("settings-vcs-commit-inspection-row-0", (1., 73., 286., 24.)),
                ("settings-vcs-commit-inspection-row-1", (1., 97., 286., 24.)),
                (
                    "settings-vcs-commit-inspection-row-2",
                    (1., 121., 286., 24.),
                ),
                (
                    "settings-vcs-commit-inspection-enabled-0",
                    (268., 77., 16., 16.),
                ),
                (
                    "settings-vcs-commit-inspection-enabled-1",
                    (268., 101., 16., 16.),
                ),
                (
                    "settings-vcs-commit-inspection-enabled-2",
                    (268., 125., 16., 16.),
                ),
                ("settings-vcs-commit-severity-label", (295., 84., 76., 16.)),
                ("settings-vcs-commit-severity-combo", (378., 78., 100., 22.)),
                ("settings-vcs-commit-reformat", (24., 247., 16., 16.)),
                ("settings-vcs-commit-rearrange", (24., 276., 16., 16.)),
                (
                    "settings-vcs-commit-optimize-imports",
                    (24., 305., 16., 16.),
                ),
                ("settings-vcs-commit-cleanup", (24., 334., 16., 16.)),
                (
                    "settings-vcs-commit-update-copyright",
                    (24., 363., 16., 16.),
                ),
                ("settings-vcs-commit-analyze-code", (24., 441., 16., 16.)),
                ("settings-vcs-commit-check-todo", (24., 470., 16., 16.)),
                (
                    "settings-vcs-commit-run-configuration",
                    (24., 499., 16., 16.),
                ),
                (
                    "settings-vcs-commit-postpone-slow-checks",
                    (24., 541., 16., 16.),
                ),
                (
                    "settings-vcs-commit-postpone-comment",
                    (48., 564., 320., 15.),
                ),
            ],
        );
        window.click("settings-vcs-commit-inspection-row-1", cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-commit-severity-label", (295., 84., 76., 16.)),
                ("settings-vcs-commit-severity-combo", (378., 78., 100., 22.)),
                (
                    "settings-vcs-commit-right-margin-label",
                    (295., 121., 76., 16.),
                ),
                (
                    "settings-vcs-commit-body-right-margin",
                    (378., 112., 93., 28.),
                ),
                (
                    "settings-vcs-commit-show-right-margin",
                    (299., 152., 16., 16.),
                ),
                (
                    "settings-vcs-commit-wrap-when-typing",
                    (299., 181., 16., 16.),
                ),
            ],
        );
        window.click("settings-vcs-commit-inspection-row-2", cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[(
                "settings-vcs-commit-subject-right-margin",
                (378., 112., 93., 28.),
            )],
        );
    });
    h.finish();
}
