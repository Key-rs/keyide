//! `vcs.github` / `vcs.gitlab`（GitHub / GitLab）页行为/持久化/校验与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;

const GITHUB_ID: &str = "vcs.github";
const GITLAB_ID: &str = "vcs.gitlab";
const GITHUB_PREFIX: &str = "idea.settings.vcs.github";
const GITLAB_PREFIX: &str = "idea.settings.vcs.gitlab";

fn elem(prefix: &str, suffix: &str) -> String {
    format!("settings-{}-{suffix}", prefix.replace('.', "-"))
}

fn key(prefix: &str, field: &str) -> String {
    format!("{prefix}.{field}")
}

#[gpui_kit::test]
fn vcs_github_page_defaults_apply_schema_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, GITHUB_ID, 884., 692.);
    h.render(cx);
    let e = |suffix: &str| elem("vcs.github", suffix);
    assert!(h.exists(cx, &e("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.github"));
    assert_eq!(h.label(cx, &e("table")).as_deref(), None);
    for (id, label) in [("add", "添加"), ("remove", "移除"), ("edit", "检查")] {
        assert_eq!(h.label(cx, &e(id)).as_deref(), Some(label));
    }
    assert_eq!(
        h.label(cx, &e("empty-title")).as_deref(),
        Some("未添加任何账户")
    );
    assert_eq!(
        h.label(cx, &e("empty-action")).as_deref(),
        Some("添加帐户… (Alt+Insert)")
    );
    for (id, state) in [
        ("clone_using_ssh", "未勾选"),
        ("mark_opened_files_as_viewed", "未勾选"),
        ("unread_markers_on_pull_requests", "已勾选"),
    ] {
        assert_eq!(h.label(cx, &e(id)).as_deref(), Some(state));
    }
    assert_eq!(
        h.label(cx, &e("clone_using_ssh-label")).as_deref(),
        Some("使用 SSH 克隆 Git 仓库")
    );
    assert_eq!(
        h.label(cx, &e("mark_opened_files_as_viewed-label"))
            .as_deref(),
        Some("自动将打开的文件标记为已查看")
    );
    assert_eq!(
        h.label(cx, &e("unread_markers_on_pull_requests-label"))
            .as_deref(),
        Some("在列表中为拉取请求启用未读标记")
    );
    assert_eq!(
        h.label(cx, &e("timeout-label")).as_deref(),
        Some("连接超时:")
    );
    assert_eq!(h.input_text(cx, "connection_timeout"), "5");
    assert_eq!(h.label(cx, &e("timeout-unit")).as_deref(), Some("秒"));
    assert!(!h.dirty(cx));

    h.click(cx, &e("clone_using_ssh"));
    h.click(cx, &e("mark_opened_files_as_viewed"));
    h.click(cx, &e("unread_markers_on_pull_requests"));
    h.set_page_input(cx, "connection_timeout", "12");
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    for (field, expected) in [
        ("clone_using_ssh", json!(true)),
        ("mark_opened_files_as_viewed", json!(true)),
        ("unread_markers_on_pull_requests", json!(false)),
        ("connection_timeout", json!(12)),
    ] {
        assert_eq!(
            h.raw_application(cx, &key(GITHUB_PREFIX, field)),
            Some(expected),
            "Application 键 {field}"
        );
        assert_eq!(h.raw_project(cx, &key(GITHUB_PREFIX, field)), None);
    }

    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for (field, bad) in [
            ("connection_timeout", json!(0)),
            ("connection_timeout", json!(3601)),
            ("connection_timeout", json!("5")),
            ("clone_using_ssh", json!("yes")),
        ] {
            assert!(
                service
                    .set_raw(
                        &key(GITHUB_PREFIX, field),
                        SettingScope::Application,
                        bad.clone()
                    )
                    .is_err(),
                "非法值应拒绝 {field}={bad}"
            );
        }
    });

    h.set_page_input(cx, "connection_timeout", "20");
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(h.input_text(cx, "connection_timeout"), "12");
    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(reopened.input_text(cx, "connection_timeout"), "12");
    assert_eq!(
        reopened.label(cx, &e("clone_using_ssh")).as_deref(),
        Some("已勾选")
    );
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_gitlab_page_defaults_apply_schema_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, GITLAB_ID, 884., 692.);
    h.render(cx);
    let e = |suffix: &str| elem("vcs.gitlab", suffix);
    assert!(h.exists(cx, &e("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.gitlab"));
    assert_eq!(
        h.label(cx, &e("empty-title")).as_deref(),
        Some("未添加任何账户")
    );
    assert_eq!(
        h.label(cx, &e("empty-action")).as_deref(),
        Some("添加帐户… (Alt+Insert)")
    );
    for (id, state) in [
        ("mark_opened_files_as_viewed", "未勾选"),
        ("clone_using_ssh", "未勾选"),
    ] {
        assert_eq!(h.label(cx, &e(id)).as_deref(), Some(state));
    }
    assert_eq!(
        h.label(cx, &e("mark_opened_files_as_viewed-label"))
            .as_deref(),
        Some("自动将打开的文件标记为已查看")
    );
    assert_eq!(
        h.label(cx, &e("clone_using_ssh-label")).as_deref(),
        Some("使用 SSH 克隆")
    );
    assert_eq!(
        h.label(cx, &e("custom-servers")).as_deref(),
        Some("› 自定义服务器")
    );
    assert!(!h.dirty(cx));

    h.click(cx, &e("mark_opened_files_as_viewed"));
    h.click(cx, &e("clone_using_ssh"));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_application(cx, &key(GITLAB_PREFIX, "mark_opened_files_as_viewed")),
        Some(json!(true))
    );
    assert_eq!(
        h.raw_application(cx, &key(GITLAB_PREFIX, "clone_using_ssh")),
        Some(json!(true))
    );
    assert_eq!(
        h.raw_application(cx, &key(GITLAB_PREFIX, "mark_opened_files_as_viewed")),
        Some(json!(true))
    );
    assert_eq!(
        h.raw_project(cx, &key(GITLAB_PREFIX, "clone_using_ssh")),
        None
    );
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for field in ["clone_using_ssh", "mark_opened_files_as_viewed"] {
            assert!(
                service
                    .set_raw(
                        &key(GITLAB_PREFIX, field),
                        SettingScope::Application,
                        json!("yes")
                    )
                    .is_err()
            );
        }
    });

    h.click(cx, &e("clone_using_ssh"));
    assert!(h.dirty(cx));
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.label(cx, &e("clone_using_ssh")).as_deref(),
        Some("已勾选")
    );
    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(
        reopened
            .label(cx, &e("mark_opened_files_as_viewed"))
            .as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        reopened.label(cx, &e("clone_using_ssh")).as_deref(),
        Some("已勾选")
    );
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_github_and_gitlab_pages_match_measured_layout_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, GITHUB_ID, 884., 692.);
    h.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!((width, height), (596., 540.));
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-github-table", (0., 0., 596., 413.)),
                ("settings-vcs-github-toolbar", (0., 0., 596., 25.)),
                ("settings-vcs-github-add", (1., 0., 24., 24.)),
                ("settings-vcs-github-remove", (26., 0., 24., 24.)),
                ("settings-vcs-github-edit", (51., 0., 24., 24.)),
                ("settings-vcs-github-empty-title", (0., 140., 596., 16.)),
                ("settings-vcs-github-empty-action", (0., 160., 596., 16.)),
                ("settings-vcs-github-clone_using_ssh", (0., 425., 16., 16.)),
                (
                    "settings-vcs-github-mark_opened_files_as_viewed",
                    (0., 454., 16., 16.),
                ),
                (
                    "settings-vcs-github-unread_markers_on_pull_requests",
                    (0., 483., 16., 16.),
                ),
                ("settings-vcs-github-timeout-label", (0., 518., 100., 16.)),
                (
                    "settings-vcs-github-connection_timeout",
                    (112., 512., 52., 28.),
                ),
                ("settings-vcs-github-timeout-unit", (172., 518., 80., 16.)),
            ],
        );
    });
    h.finish();

    let h = SettingsHarness::open_with_tag(cx, GITLAB_ID, 884., 692., "gitlab-geo");
    h.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!((width, height), (596., 540.));
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-gitlab-table", (0., 0., 596., 413.)),
                ("settings-vcs-gitlab-toolbar", (0., 0., 596., 25.)),
                ("settings-vcs-gitlab-add", (1., 0., 24., 24.)),
                ("settings-vcs-gitlab-remove", (26., 0., 24., 24.)),
                ("settings-vcs-gitlab-edit", (51., 0., 24., 24.)),
                ("settings-vcs-gitlab-empty-title", (0., 140., 596., 16.)),
                ("settings-vcs-gitlab-empty-action", (0., 160., 596., 16.)),
                (
                    "settings-vcs-gitlab-mark_opened_files_as_viewed",
                    (0., 425., 16., 16.),
                ),
                ("settings-vcs-gitlab-clone_using_ssh", (0., 454., 16., 16.)),
                ("settings-vcs-gitlab-custom-servers", (0., 503., 160., 16.)),
                (
                    "settings-vcs-gitlab-custom-servers-line",
                    (128., 509., 468., 1.),
                ),
            ],
        );
    });
    h.finish();
}
