//! `vcs.issue-navigation`（问题导航 / Issue Navigation）页行为/持久化/校验与几何测试。
//!
//! 参考：`.scratch/idea-ref/settings/vcs.issue-navigation.png`（884×692 真实页，589 宽归一化到
//! keyide 596 宽页面原点 (272,85)）与 `.scratch/specs/vcs-issue-navigation.md`。

use super::support::{SettingsHarness, raw_explicit_in};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, Entity, TestAppContext, Window};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::ui::SettingsPagesController as _;

const PAGE_ID: &str = "vcs.issue-navigation";
const PREFIX: &str = "idea.settings.vcs.issue-navigation";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-issue-navigation-{suffix}")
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

fn dirty(harness: &SettingsHarness, cx: &App) -> bool {
    let controller = harness.view.read(cx).pages_controller();
    controller.borrow().page_dirty(PAGE_ID, cx)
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

fn links(pages: &Entity<IdeaSettingsPages>, cx: &App) -> Vec<Value> {
    field(pages, cx, "links")
        .parse::<Value>()
        .expect("links JSON")
        .as_array()
        .cloned()
        .unwrap_or_default()
}

#[gpui_kit::test]
fn vcs_issue_navigation_page_add_edit_remove_apply_persist_and_schema(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(
            label_of(window, &elem("description")).as_deref(),
            Some("IntelliJ IDEA 将在签入注释中搜索指定的模式，并将它们链接到问题跟踪器中的问题:")
        );
        assert_eq!(
            label_of(window, &elem("header-issue")).as_deref(),
            Some("问题")
        );
        assert_eq!(
            label_of(window, &elem("header-link")).as_deref(),
            Some("链接")
        );
        assert_eq!(
            label_of(window, &elem("empty")).as_deref(),
            Some("未配置模式")
        );
        assert!(window.try_find(elem("scroll")).is_none());
        assert!(!dirty(h, cx));
        assert_eq!(field(&h.pages, cx, "dialog"), "none");
        assert_eq!(field(&h.pages, cx, "selected"), "");

        // 空态 Edit/Remove 禁用：点击不打开弹层。
        window.click(elem("edit"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "dialog"), "none");
        window.click(elem("remove"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "confirm_delete"), "false");

        // Add 弹出菜单：三项顺序与文案。
        window.click(elem("add"), cx);
        window.render_frame(cx);
        assert!(window.try_find(elem("add-menu")).is_some());
        for (suffix, text) in [
            ("add-youtrack", "添加 YouTrack 模式"),
            ("add-jira", "添加 JIRA 模式"),
            ("add-link", "添加问题导航链接"),
        ] {
            assert_eq!(
                label_of(window, &elem(suffix)).as_deref(),
                Some(text),
                "Add 菜单项 {suffix}"
            );
        }

        // 添加链接弹层：默认值与示例计算。
        window.click(elem("add-link"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "dialog"), "link-add");
        assert_eq!(
            field(&h.pages, cx, "issue_regexp"),
            "Task_([A-Za-z]+)_(\\d+)"
        );
        assert_eq!(
            field(&h.pages, cx, "link_regexp"),
            "https://example.com/issue/$1/$2"
        );
        assert_eq!(
            field(&h.pages, cx, "example_link"),
            "https://example.com/issue/DA/113"
        );
        assert_eq!(
            label_of(window, &elem("dialog-panel-title")).as_deref(),
            Some("添加问题导航链接")
        );
        assert_eq!(
            label_of(window, &elem("dialog-example-link")).as_deref(),
            Some("https://example.com/issue/DA/113")
        );
        assert!(window.try_find(elem("dialog-error")).is_none());
        window.click(elem("dialog-ok"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "dialog"), "none");
        assert!(window.try_find(elem("row-0")).is_some());
        assert!(window.try_find(elem("empty")).is_none());
        assert!(dirty(h, cx));
        assert_eq!(links(&h.pages, cx).len(), 1);

        // 选中行后编辑：缺 scheme 自动补 https（不 trim）。
        window.click(elem("row-0"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "selected"), "0");
        window.click(elem("edit"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "dialog"), "link-edit-0");
        assert_eq!(
            label_of(window, &elem("dialog-panel-title")).as_deref(),
            Some("编辑问题导航链接")
        );
        set_field(window, cx, &h.pages, "link_regexp", "example.org/$1");
        window.render_frame(cx);
        window.click(elem("dialog-ok"), cx);
        window.render_frame(cx);
        assert_eq!(
            links(&h.pages, cx)[0]["link_regexp"],
            json!("https://example.org/$1")
        );

        // 非法正则 / 非法捕获组：显示错误、禁用确定并保留弹层与草稿。
        window.click(elem("add"), cx);
        window.render_frame(cx);
        window.click(elem("add-link"), cx);
        window.render_frame(cx);
        set_field(window, cx, &h.pages, "issue_regexp", "(");
        window.render_frame(cx);
        assert!(
            field(&h.pages, cx, "dialog_error").contains("无效的正则表达式"),
            "非法正则应报错"
        );
        assert_eq!(field(&h.pages, cx, "example_link"), "");
        assert!(window.try_find(elem("dialog-error")).is_some());
        window.click(elem("dialog-ok"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "dialog"),
            "link-add",
            "禁用确定不应关闭弹层"
        );
        assert_eq!(links(&h.pages, cx).len(), 1);

        set_field(
            window,
            cx,
            &h.pages,
            "issue_regexp",
            "Task_([A-Za-z]+)_(\\d+)",
        );
        set_field(
            window,
            cx,
            &h.pages,
            "link_regexp",
            "https://example.com/issue/$9",
        );
        window.render_frame(cx);
        assert!(field(&h.pages, cx, "dialog_error").contains("捕获组"));
        set_field(
            window,
            cx,
            &h.pages,
            "link_regexp",
            "https://example.com/issue/$1",
        );
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "dialog_error"), "");
        assert_eq!(
            field(&h.pages, cx, "example_link"),
            "https://example.com/issue/DA"
        );
        window.click(elem("dialog-ok"), cx);
        window.render_frame(cx);
        assert_eq!(links(&h.pages, cx).len(), 2);

        // YouTrack / JIRA 模式：URL 归一化、补全 issue/browse 路径。
        for (menu_suffix, url, expected_link, expected_kind) in [
            (
                "add-youtrack",
                "youtrack.example.com",
                "https://youtrack.example.com/issue/$0",
                "url-youtrack",
            ),
            (
                "add-jira",
                "https://jira.example.com/",
                "https://jira.example.com/browse/$0",
                "url-jira",
            ),
        ] {
            window.click(elem("add"), cx);
            window.render_frame(cx);
            window.click(elem(menu_suffix), cx);
            window.render_frame(cx);
            assert_eq!(field(&h.pages, cx, "dialog"), expected_kind);
            set_field(window, cx, &h.pages, "url", url);
            window.render_frame(cx);
            window.click(elem("url-ok"), cx);
            window.render_frame(cx);
            assert_eq!(field(&h.pages, cx, "dialog"), "none");
            let all = links(&h.pages, cx);
            let last = all.last().expect("追加行");
            assert_eq!(last["issue_regexp"], json!("[A-Z]+\\-\\d+"));
            assert_eq!(last["link_regexp"], json!(expected_link));
        }
        assert_eq!(links(&h.pages, cx).len(), 4);

        // 删除确认：取消不改；确认删除后按源码调整选中。
        window.click(elem("row-1"), cx);
        window.render_frame(cx);
        window.click(elem("remove"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "confirm_delete"), "true");
        assert_eq!(
            label_of(window, &elem("delete-panel-title")).as_deref(),
            Some("删除问题导航链接")
        );
        assert_eq!(
            label_of(window, &elem("delete-prompt")).as_deref(),
            Some("删除所选导航链接?")
        );
        window.click(elem("delete-cancel"), cx);
        window.render_frame(cx);
        assert_eq!(links(&h.pages, cx).len(), 4);
        window.click(elem("remove"), cx);
        window.render_frame(cx);
        window.click(elem("delete-ok"), cx);
        window.render_frame(cx);
        assert_eq!(links(&h.pages, cx).len(), 3);
        assert_eq!(field(&h.pages, cx, "selected"), "1");

        // Apply：稀疏写 Project 作用域 links，值/顺序精确。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert!(!dirty(h, cx));
        assert_eq!(field(&h.pages, cx, "selected"), "");
        let expected = links(&h.pages, cx);
        assert_eq!(expected.len(), 3);
        assert_eq!(
            raw_explicit_in(cx, &format!("{PREFIX}.links"), SettingScope::Project),
            Some(Value::Array(expected.clone()))
        );

        // schema 校验：非法类型拒绝写入。
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for bad in [
            json!("not-array"),
            json!([{"issue_regexp": 1, "link_regexp": "x"}]),
            json!([{"issue_regexp": "x", "link_regexp": null}]),
        ] {
            assert!(
                service
                    .set_raw(&format!("{PREFIX}.links"), SettingScope::Project, bad)
                    .is_err(),
                "非法 links 应被 schema 拒绝"
            );
        }
    });

    // 重开读回与 discard。
    let reopened = harness.open_again(cx);
    reopened.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(links(&h.pages, cx).len(), 3);
        assert!(!dirty(h, cx));
        window.click(elem("row-0"), cx);
        window.render_frame(cx);
        window.click(elem("remove"), cx);
        window.render_frame(cx);
        window.click(elem("delete-ok"), cx);
        window.render_frame(cx);
        assert!(dirty(h, cx));
        h.view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(links(&h.pages, cx).len(), 3);
        assert!(!dirty(h, cx));
        assert_eq!(field(&h.pages, cx, "selected"), "");
    });
    reopened.cleanup();
    harness.cleanup();
}

#[gpui_kit::test]
fn vcs_issue_navigation_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_bounds(window), (272., 85., 596., 540.));
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-issue-navigation-page", (0., 0., 596., 540.)),
                (
                    "settings-vcs-issue-navigation-description",
                    (1., 1., 596., 34.),
                ),
                ("settings-vcs-issue-navigation-box", (0., 46., 596., 494.)),
                (
                    "settings-vcs-issue-navigation-toolbar",
                    (1., 47., 594., 25.),
                ),
                ("settings-vcs-issue-navigation-add", (2., 47., 24., 24.)),
                ("settings-vcs-issue-navigation-edit", (28., 47., 24., 24.)),
                ("settings-vcs-issue-navigation-remove", (54., 47., 24., 24.)),
                ("settings-vcs-issue-navigation-header", (1., 72., 594., 25.)),
                (
                    "settings-vcs-issue-navigation-divider",
                    (298., 73., 1., 22.),
                ),
                ("settings-vcs-issue-navigation-body", (1., 97., 594., 442.)),
                ("settings-vcs-issue-navigation-empty", (1., 239., 594., 16.)),
            ],
        );
        // 表头文本位置：问题列 rel x9、链接列 rel x306、行高 24。
        for (id, x) in [
            ("settings-vcs-issue-navigation-header-issue", 9.),
            ("settings-vcs-issue-navigation-header-link", 306.),
        ] {
            let (bx, by, bw, bh) = h.rel_bounds(window, id);
            assert_eq!((bx, by, bh), (x, 72., 24.), "表头 {id}");
            assert!(bw > 0.);
        }
        let (ex, _, ew, _) = h.rel_bounds(window, &elem("empty"));
        assert!((ex + ew / 2. - 298.).abs() <= 1.);

        // 添加一行后的数据行几何与弹层几何。
        window.click(elem("add"), cx);
        window.render_frame(cx);
        window.click(elem("add-link"), cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                (
                    "settings-vcs-issue-navigation-dialog-panel",
                    (68., 110., 460., 320.),
                ),
                (
                    "settings-vcs-issue-navigation-dialog-issue-regexp",
                    (85., 175., 428., 28.),
                ),
                (
                    "settings-vcs-issue-navigation-dialog-ok",
                    (417., 391., 72., 28.),
                ),
            ],
        );
        window.click(elem("dialog-ok"), cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-issue-navigation-row-0", (1., 97., 594., 24.)),
                (
                    "settings-vcs-issue-navigation-scroll",
                    (1., 97., 594., 442.),
                ),
            ],
        );
    });
    harness.cleanup();
}
