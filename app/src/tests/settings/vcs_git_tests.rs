//! `vcs.git`（Git）页行为/持久化/校验/弹层与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;

const PAGE_ID: &str = "vcs.git";
const PREFIX: &str = "idea.settings.vcs.git";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-git-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

#[gpui_kit::test]
fn vcs_git_page_defaults_controls_apply_schema_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 1140.);
    h.render(cx);
    assert!(h.exists(cx, &elem("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.git"));
    assert_eq!(h.input_text(cx, "git_path"), "");
    assert_eq!(
        h.label(cx, &elem("project-override")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(h.label(cx, &elem("gpg")).as_deref(), Some("配置 GPG 密钥…"));
    assert_eq!(
        h.label(cx, &elem("gpg-status")).as_deref(),
        Some("项目中没有 Git 根")
    );
    assert_eq!(h.input_text(cx, "protected_branches"), "master;main");
    assert_eq!(h.input_text(cx, "warn_about_large_files_limit_mb"), "50");
    for (id, state) in [
        ("exclude_ignored_directories", "未勾选"),
        ("enable_staging_area", "未勾选"),
        ("warn_about_crlf", "已勾选"),
        ("warn_about_detached_head", "已勾选"),
        ("warn_about_large_files", "已勾选"),
        ("warn_about_bad_file_names", "已勾选"),
        ("add_suffix_to_cherry_picks", "已勾选"),
        ("push_auto_update", "未勾选"),
        ("preview_push_on_commit_and_push", "已勾选"),
        ("preview_push_protected_only", "未勾选"),
        ("synchronize_branch_protection_rules", "已勾选"),
        ("use_credential_helper", "未勾选"),
        ("combine_stashes_and_shelves", "未勾选"),
    ] {
        assert_eq!(
            h.label(cx, &elem(id)).as_deref(),
            Some(state),
            "默认复选 {id}"
        );
    }
    assert_eq!(
        h.label(cx, &elem("fetch_tags_mode")).as_deref(),
        Some("自动")
    );
    assert_eq!(
        h.label(cx, &elem("update-method-merge")).as_deref(),
        Some("已选择")
    );
    assert_eq!(
        h.label(cx, &elem("update-method-rebase")).as_deref(),
        Some("未选择")
    );
    assert_eq!(
        h.label(cx, &elem("save-policy-stash")).as_deref(),
        Some("未选择")
    );
    assert_eq!(
        h.label(cx, &elem("save-policy-shelve")).as_deref(),
        Some("已选择")
    );
    assert_eq!(h.label(cx, &elem("auto-fetch")).as_deref(), Some("未勾选"));
    assert_eq!(
        h.label(cx, &elem("check-remote")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("sync-branches")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("stash-compare-local")).as_deref(),
        Some("已选择")
    );
    assert_eq!(
        h.label(cx, &elem("stash-compare-head")).as_deref(),
        Some("未选择")
    );
    assert!(!h.dirty(cx));

    // 修改主要控件与联动。
    for id in [
        "exclude_ignored_directories",
        "enable_staging_area",
        "warn_about_crlf",
        "warn_about_detached_head",
        "warn_about_bad_file_names",
        "add_suffix_to_cherry_picks",
        "push_auto_update",
        "preview_push_protected_only",
        "synchronize_branch_protection_rules",
        "use_credential_helper",
        "combine_stashes_and_shelves",
    ] {
        h.click(cx, &elem(id));
    }
    // 大文件复选取消后 spinner 禁用；保留值，重新启用后可输入。
    h.click(cx, &elem("warn_about_large_files"));
    h.click(cx, &elem("warn_about_large_files_limit_mb-up"));
    assert_eq!(h.input_text(cx, "warn_about_large_files_limit_mb"), "50");
    h.click(cx, &elem("warn_about_large_files"));
    h.click(cx, &elem("warn_about_large_files_limit_mb-up"));
    assert_eq!(h.input_text(cx, "warn_about_large_files_limit_mb"), "51");
    h.set_page_input(cx, "warn_about_large_files_limit_mb", "75");

    // Show Push 取消 → protected-only 禁用但仍可切换前先恢复；测试值保留。
    h.click(cx, &elem("preview_push_on_commit_and_push"));
    h.click(cx, &elem("preview_push_protected_only"));
    assert_eq!(
        h.label(cx, &elem("preview_push_protected_only")).as_deref(),
        Some("已勾选")
    );
    h.click(cx, &elem("preview_push_on_commit_and_push"));
    assert_eq!(
        h.label(cx, &elem("preview_push_protected_only")).as_deref(),
        Some("已勾选")
    );

    h.set_page_input(cx, "protected_branches", "main;;release;");
    h.click(cx, &elem("update-method-rebase"));
    h.click(cx, &elem("save-policy-stash"));
    h.click(cx, &elem("auto-fetch"));
    assert_eq!(h.label(cx, &elem("auto-fetch")).as_deref(), Some("已勾选"));
    assert_eq!(
        h.label(cx, &elem("check-remote")).as_deref(),
        Some("已勾选")
    );
    h.click(cx, &elem("check-remote"));
    assert_eq!(
        h.label(cx, &elem("check-remote")).as_deref(),
        Some("已勾选")
    );
    h.click(cx, &elem("auto-fetch"));
    assert_eq!(h.label(cx, &elem("auto-fetch")).as_deref(), Some("未勾选"));
    h.click(cx, &elem("check-remote"));
    assert_eq!(
        h.label(cx, &elem("check-remote")).as_deref(),
        Some("未勾选")
    );
    h.click(cx, &elem("check-remote"));
    assert_eq!(
        h.label(cx, &elem("check-remote")).as_deref(),
        Some("已勾选")
    );
    h.click(cx, &elem("sync-branches"));
    h.click(cx, &elem("fetch_tags_mode"));
    assert!(h.exists(cx, &elem("fetch_tags_mode-menu")));
    h.click(cx, &elem("fetch_tags_mode-option-all_tags"));
    assert_eq!(
        h.label(cx, &elem("fetch_tags_mode")).as_deref(),
        Some("始终")
    );
    h.click(cx, &elem("stash-compare-head"));
    assert!(h.dirty(cx));

    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    for (field, expected) in [
        ("exclude_ignored_directories", json!(true)),
        ("warn_about_crlf", json!(false)),
        ("warn_about_detached_head", json!(false)),
        ("warn_about_bad_file_names", json!(false)),
        ("add_suffix_to_cherry_picks", json!(false)),
        ("push_auto_update", json!(true)),
        ("preview_push_protected_only", json!(true)),
        ("synchronize_branch_protection_rules", json!(false)),
        ("warn_about_large_files_limit_mb", json!(75)),
        ("force_push_prohibited_patterns", json!(["main", "release"])),
        ("update_method", json!("rebase")),
        ("save_changes_policy", json!("stash")),
        ("root_sync", json!("sync")),
        ("fetch_tags_mode", json!("all_tags")),
    ] {
        assert_eq!(
            h.raw_project(cx, &page_key(field)),
            Some(expected),
            "Project 键 {field}"
        );
    }
    assert_eq!(
        h.raw_project(cx, &page_key("preview_push_on_commit_and_push")),
        None,
        "show push 取消再勾选净变化为默认值，不写键"
    );
    assert_eq!(
        h.label(cx, &elem("preview_push_on_commit_and_push"))
            .as_deref(),
        Some("已勾选")
    );
    for (field, expected) in [
        ("enable_staging_area", json!(true)),
        ("use_credential_helper", json!(true)),
        ("combine_stashes_and_shelves", json!(true)),
        ("stash_compare_with_local", json!(false)),
    ] {
        assert_eq!(
            h.raw_application(cx, &page_key(field)),
            Some(expected),
            "Application 键 {field}"
        );
    }

    // schema 校验。
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for (field, scope, bad) in [
            ("warn_about_crlf", SettingScope::Project, json!("yes")),
            (
                "warn_about_large_files_limit_mb",
                SettingScope::Project,
                json!(0),
            ),
            (
                "warn_about_large_files_limit_mb",
                SettingScope::Project,
                json!(100_001),
            ),
            (
                "update_method",
                SettingScope::Project,
                json!("branch_default"),
            ),
            (
                "force_push_prohibited_patterns",
                SettingScope::Project,
                json!("master"),
            ),
            (
                "force_push_prohibited_patterns",
                SettingScope::Project,
                json!([1]),
            ),
            ("project_path_to_git", SettingScope::Project, json!(1)),
            ("global_path_to_git", SettingScope::Application, json!(true)),
        ] {
            assert!(
                service
                    .set_raw(&page_key(field), scope, bad.clone())
                    .is_err(),
                "非法值应拒绝 {field}={bad}"
            );
        }
    });

    // 非法 regex 阻止 Apply 并显示内联错误与页脚错误。
    h.set_page_input(cx, "protected_branches", "[");
    let message = h.apply(cx).unwrap_or_default();
    assert!(
        message.contains("跳过无效的受保护分支模式 '[':"),
        "页脚错误应包含正则错误，实际 {message:?}"
    );
    assert!(
        h.label(cx, &elem("protected-error"))
            .unwrap_or_default()
            .contains("跳过无效的受保护分支模式 '[':")
    );
    assert!(h.dirty(cx));

    // discard 恢复上次 Apply 的规范值并回填 extra 输入框。
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(h.input_text(cx, "protected_branches"), "main;release");
    assert_eq!(
        h.label(cx, &elem("update-method-rebase")).as_deref(),
        Some("已选择")
    );
    assert_eq!(
        h.label(cx, &elem("fetch_tags_mode")).as_deref(),
        Some("始终")
    );
    assert!(!h.exists(cx, &elem("protected-error")));

    // 重开窗口读回。
    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(
        reopened.input_text(cx, "protected_branches"),
        "main;release"
    );
    assert_eq!(
        reopened.input_text(cx, "warn_about_large_files_limit_mb"),
        "75"
    );
    assert_eq!(
        reopened.label(cx, &elem("update-method-rebase")).as_deref(),
        Some("已选择")
    );
    assert_eq!(
        reopened.label(cx, &elem("save-policy-stash")).as_deref(),
        Some("已选择")
    );
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_git_path_override_and_real_test_button(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);
    h.set_page_input(cx, "git_path", r"C:\Git\cmd\git.exe");
    assert!(h.dirty(cx));
    h.click(cx, &elem("test"));
    let failure = h.label(cx, &elem("test-result")).unwrap_or_default();
    assert!(
        failure.contains(r"无法识别 Git 可执行文件 C:\Git\cmd\git.exe 的版本"),
        "失败内联 {failure}"
    );
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_application(cx, &page_key("global_path_to_git")),
        Some(json!(r"C:\Git\cmd\git.exe"))
    );
    assert_eq!(h.raw_project(cx, &page_key("project_path_to_git")), None);

    // 项目覆盖路径优先，仅写 project key，保留 global。
    h.click(cx, &elem("project-override"));
    h.set_page_input(cx, "git_path", "C:/project/git.exe");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(cx, &page_key("project_path_to_git")),
        Some(json!("C:/project/git.exe"))
    );
    assert_eq!(
        h.raw_application(cx, &page_key("global_path_to_git")),
        Some(json!(r"C:\Git\cmd\git.exe"))
    );

    // 取消覆盖写 project=null 并更新 global。
    h.click(cx, &elem("project-override"));
    h.set_page_input(cx, "git_path", "C:/global/git.exe");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(cx, &page_key("project_path_to_git")),
        Some(json!(null))
    );
    assert_eq!(
        h.raw_application(cx, &page_key("global_path_to_git")),
        Some(json!("C:/global/git.exe"))
    );
    h.discard(cx);
    assert_eq!(h.input_text(cx, "git_path"), "C:/global/git.exe");
    assert_eq!(
        h.label(cx, &elem("project-override")).as_deref(),
        Some("未勾选")
    );

    // 可用 git 存在时验证真实 --version 成功路径。
    let git_ok = std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if git_ok {
        h.set_page_input(cx, "git_path", "git");
        h.click(cx, &elem("test"));
        let success = h.label(cx, &elem("test-result")).unwrap_or_default();
        assert!(success.starts_with("Git 版本为 "), "成功内联 {success}");
    }
    h.finish();
}

#[gpui_kit::test]
fn vcs_git_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!((width, height), (611., 980.));
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-git-path-label", (0., 4., 140., 16.)),
                ("settings-vcs-git-path", (143., 0., 379., 28.)),
                ("settings-vcs-git-test", (538., 0., 72., 28.)),
                ("settings-vcs-git-project-override", (144., 32., 16., 16.)),
                (
                    "settings-vcs-git-exclude_ignored_directories",
                    (0., 63., 16., 16.),
                ),
                ("settings-vcs-git-commit-title", (0., 112., 100., 16.)),
                ("settings-vcs-git-commit-line", (34., 121., 577., 1.)),
                (
                    "settings-vcs-git-enable_staging_area",
                    (24., 141., 16., 16.),
                ),
                ("settings-vcs-git-staging-comment", (48., 165., 540., 15.)),
                ("settings-vcs-git-warn_about_crlf", (24., 193., 16., 16.)),
                (
                    "settings-vcs-git-warn_about_detached_head",
                    (24., 222., 16., 16.),
                ),
                (
                    "settings-vcs-git-warn_about_large_files",
                    (24., 256., 16., 16.),
                ),
                (
                    "settings-vcs-git-warn_about_large_files_limit_mb",
                    (283., 251., 104., 28.),
                ),
                (
                    "settings-vcs-git-warn_about_large_files_limit_mb-unit",
                    (393., 260., 60., 16.),
                ),
                (
                    "settings-vcs-git-warn_about_bad_file_names",
                    (24., 291., 16., 16.),
                ),
                (
                    "settings-vcs-git-add_suffix_to_cherry_picks",
                    (24., 320., 16., 16.),
                ),
                ("settings-vcs-git-gpg", (24., 349., 149., 28.)),
                ("settings-vcs-git-gpg-status", (190., 355., 320., 16.)),
                ("settings-vcs-git-push-title", (0., 409., 100., 16.)),
                ("settings-vcs-git-push-line", (34., 418., 577., 1.)),
                ("settings-vcs-git-push_auto_update", (24., 438., 16., 16.)),
                (
                    "settings-vcs-git-preview_push_on_commit_and_push",
                    (24., 467., 16., 16.),
                ),
                (
                    "settings-vcs-git-preview_push_protected_only",
                    (48., 496., 16., 16.),
                ),
                ("settings-vcs-git-protected-label", (24., 529., 116., 16.)),
                ("settings-vcs-git-protected", (146., 525., 465., 28.)),
                (
                    "settings-vcs-git-synchronize_branch_protection_rules",
                    (48., 562., 16., 16.),
                ),
                (
                    "settings-vcs-git-sync-protection-comment",
                    (72., 587., 540., 15.),
                ),
                ("settings-vcs-git-update-title", (0., 612., 100., 16.)),
                ("settings-vcs-git-update-line", (34., 621., 577., 1.)),
                ("settings-vcs-git-update-method-label", (0., 645., 96., 16.)),
                (
                    "settings-vcs-git-update-method-merge",
                    (105., 645., 16., 16.),
                ),
                (
                    "settings-vcs-git-update-method-rebase",
                    (190., 645., 16., 16.),
                ),
                ("settings-vcs-git-save-policy-label", (0., 674., 175., 16.)),
                ("settings-vcs-git-save-policy-stash", (185., 674., 16., 16.)),
                (
                    "settings-vcs-git-save-policy-shelve",
                    (260., 674., 16., 16.),
                ),
                ("settings-vcs-git-auto-fetch", (0., 703., 16., 16.)),
                ("settings-vcs-git-check-remote", (0., 732., 16., 16.)),
                ("settings-vcs-git-sync-branches", (0., 761., 16., 16.)),
                ("settings-vcs-git-fetch-tags-label", (0., 788., 100., 16.)),
                ("settings-vcs-git-fetch_tags_mode", (110., 783., 240., 28.)),
                (
                    "settings-vcs-git-use_credential_helper",
                    (0., 822., 16., 16.),
                ),
                ("settings-vcs-git-stash-title", (0., 852., 100., 16.)),
                ("settings-vcs-git-stash-line", (34., 861., 577., 1.)),
                (
                    "settings-vcs-git-combine_stashes_and_shelves",
                    (24., 880., 16., 16.),
                ),
                ("settings-vcs-git-stash-diff-label", (24., 909., 360., 16.)),
                (
                    "settings-vcs-git-stash-compare-local",
                    (24., 938., 16., 16.),
                ),
                (
                    "settings-vcs-git-stash-compare-head",
                    (200., 938., 16., 16.),
                ),
            ],
        );
    });
    h.finish();
}
