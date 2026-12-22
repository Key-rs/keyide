//! `vcs.changelist`（更改列表 / Changelists）页行为/持久化/校验与几何测试。
//!
//! 参考：`.scratch/idea-ref/settings/vcs.changelist.png`（884×692，2026-12-21 补采真实页）与
//! `.scratch/specs/vcs-changelist.md`；使用公共框架 `SettingsHarness`。

use super::support::{SettingsHarness, raw_explicit_in};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, TestAppContext, Window};
use keyide_platform::settings::SettingScope;
use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::ui::SettingsPagesController as _;

const PAGE_ID: &str = "vcs.changelist";
const PREFIX: &str = "idea.settings.vcs.changelist";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-changelist-{suffix}")
}

fn field(pages: &gpui_kit::Entity<IdeaSettingsPages>, cx: &App, name: &str) -> String {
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

fn apply(harness: &SettingsHarness, cx: &mut TestAppContext) {
    harness.update_window(cx, |window, cx, _| {
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(harness.view_message(window), Some("设置已应用".to_string()));
    });
}

#[gpui_kit::test]
fn vcs_changelist_defaults_modes_and_enabled_linkage(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    std::fs::create_dir_all(harness.base.join("project").join(".git")).unwrap();
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert!(window.try_find(elem("page")).is_some());
        assert!(
            window
                .try_find("settings-generic-page-vcs.changelist")
                .is_none()
        );

        // 默认值：Application + Project 混合作用域。
        for (name, expected) in [
            ("create_changelists_automatically", "false"),
            ("enable_partial_changelists", "true"),
            ("remove_empty_inactive_changelists", "SHOW_CONFIRMATION"),
            ("highlight_non_active_changelist", "false"),
            ("show_dialog", "false"),
            ("highlight_conflicts", "true"),
            ("ignored_conflicts", "[]"),
        ] {
            assert_eq!(field(&h.pages, cx, name), expected, "默认字段 {name}");
        }
        assert_eq!(label_of(window, &elem("create")).as_deref(), Some("未勾选"));
        assert_eq!(
            label_of(window, &elem("partial")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("highlight-inactive")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("show-dialog")).as_deref(),
            Some("未勾选")
        );
        assert_eq!(
            label_of(window, &elem("highlight-conflicts")).as_deref(),
            Some("已勾选")
        );
        assert_eq!(
            label_of(window, &elem("remove-empty")).as_deref(),
            Some("显示选项")
        );
        assert_eq!(
            label_of(window, &elem("empty")).as_deref(),
            Some("没有忽略的文件")
        );
        assert!(!page_dirty(h, cx));

        // 活动 Git 工程 + 已保存 partial=true → can_track=false：冲突组相关禁用且点击无效。
        window.click(elem("show-dialog"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "show_dialog"), "false");
        window.click(elem("highlight-conflicts"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "highlight_conflicts"), "true");
        assert!(!page_dirty(h, cx));

        // 顶部两项 + 停用组第一项启用；修改草稿不立即改变 can_track（需 Apply 后重算）。
        window.click(elem("create"), cx);
        window.render_frame(cx);
        window.click(elem("partial"), cx);
        window.render_frame(cx);
        window.click(elem("highlight-inactive"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "create_changelists_automatically"),
            "true"
        );
        assert_eq!(field(&h.pages, cx, "enable_partial_changelists"), "false");
        assert_eq!(
            field(&h.pages, cx, "highlight_non_active_changelist"),
            "true"
        );
        // 草稿 partial=false 尚未应用：冲突组仍禁用。
        window.click(elem("show-dialog"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "show_dialog"), "false");
        assert!(page_dirty(h, cx));

        // 下拉菜单：三项顺序正确，选择 DO_NOTHING_SILENTLY。
        window.click(elem("remove-empty"), cx);
        window.render_frame(cx);
        assert!(window.try_find(elem("remove-empty-menu")).is_some());
        for (suffix, text) in [
            ("SHOW_CONFIRMATION", "显示选项"),
            ("DO_NOTHING_SILENTLY", "不执行任何操作"),
            ("DO_ACTION_SILENTLY", "无提示移除"),
        ] {
            assert_eq!(
                label_of(window, &elem(&format!("remove-empty-option-{suffix}"))).as_deref(),
                Some(text)
            );
        }
        window.click(elem("remove-empty-option-DO_NOTHING_SILENTLY"), cx);
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "remove_empty_inactive_changelists"),
            "DO_NOTHING_SILENTLY"
        );
        assert!(window.try_find(elem("remove-empty-menu")).is_none());

        // Apply 后 baseline partial=false → can_track=true，冲突组控件启用。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert!(!page_dirty(h, cx));
        window.click(elem("show-dialog"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "show_dialog"), "true");
        window.click(elem("highlight-conflicts"), cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "highlight_conflicts"), "false");
        assert!(page_dirty(h, cx));
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert!(!page_dirty(h, cx));
    });

    // 持久化：作用域严格分离，且只写变化字段。
    assert_eq!(
        harness.raw_application(cx, &format!("{PREFIX}.create_changelists_automatically")),
        Some(keyide_platform::serde_json::json!(true))
    );
    assert_eq!(
        harness.raw_application(cx, &format!("{PREFIX}.enable_partial_changelists")),
        Some(keyide_platform::serde_json::json!(false))
    );
    assert_eq!(
        harness.raw_project(cx, &format!("{PREFIX}.remove_empty_inactive_changelists")),
        Some(keyide_platform::serde_json::json!("DO_NOTHING_SILENTLY"))
    );
    assert_eq!(
        harness.raw_project(cx, &format!("{PREFIX}.highlight_non_active_changelist")),
        Some(keyide_platform::serde_json::json!(true))
    );
    assert_eq!(
        harness.raw_project(cx, &format!("{PREFIX}.show_dialog")),
        Some(keyide_platform::serde_json::json!(true))
    );
    assert_eq!(
        harness.raw_project(cx, &format!("{PREFIX}.highlight_conflicts")),
        Some(keyide_platform::serde_json::json!(false))
    );
    assert_eq!(
        harness.raw_project(cx, &format!("{PREFIX}.ignored_conflicts")),
        None,
        "未变化 ignored_conflicts 不写盘"
    );

    // 重开读回 + discard 恢复。
    let reopened = harness.open_again(cx);
    reopened.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "create_changelists_automatically"),
            "true"
        );
        assert_eq!(
            field(&h.pages, cx, "remove_empty_inactive_changelists"),
            "DO_NOTHING_SILENTLY"
        );
        assert_eq!(field(&h.pages, cx, "show_dialog"), "true");
        assert_eq!(field(&h.pages, cx, "highlight_conflicts"), "false");
        assert!(!page_dirty(h, cx));
        assert_eq!(
            label_of(window, &elem("remove-empty")).as_deref(),
            Some("不执行任何操作")
        );
        window.click(elem("create"), cx);
        window.render_frame(cx);
        assert!(page_dirty(h, cx));
        h.view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(
            field(&h.pages, cx, "create_changelists_automatically"),
            "true"
        );
        assert!(!page_dirty(h, cx));
    });
    reopened.cleanup();
    harness.cleanup();
}

#[gpui_kit::test]
fn vcs_changelist_ignored_conflicts_clear_and_schema_validation(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    std::fs::create_dir_all(harness.base.join("project").join(".git")).unwrap();
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        // 关闭 partial 并 Apply，进入 can_track=true（冲突组可操作）。
        window.click(elem("partial"), cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(field(&h.pages, cx, "enable_partial_changelists"), "false");

        // 预置 Project 忽略冲突列表，discard 重载后显示真实行、Clear 启用。
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        project
            .settings_service()
            .set_raw(
                &format!("{PREFIX}.ignored_conflicts"),
                SettingScope::Project,
                keyide_platform::serde_json::json!(["C:/project/a.rs", "C:/project/b.rs"]),
            )
            .expect("预置 ignored_conflicts");
        h.view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find(elem("empty")).is_none());
        assert!(window.try_find(elem("ignored-row-0")).is_some());
        assert!(window.try_find(elem("ignored-row-1")).is_some());
        assert_eq!(
            label_of(window, &elem("ignored-row-0")).as_deref(),
            Some("C:/project/a.rs")
        );
        assert!(!page_dirty(h, cx));

        // Clear 只修改草稿：列表立即清空、禁用、dirty；discard 恢复；再 Clear + Apply 写 []。
        window.click(elem("clear"), cx);
        window.render_frame(cx);
        assert!(window.try_find(elem("empty")).is_some());
        assert!(page_dirty(h, cx));
        let cleared = raw_explicit_in(
            cx,
            &format!("{PREFIX}.ignored_conflicts"),
            SettingScope::Project,
        );
        assert_eq!(
            cleared,
            Some(keyide_platform::serde_json::json!([
                "C:/project/a.rs",
                "C:/project/b.rs"
            ])),
            "Clear 未 Apply 前不写盘"
        );
        h.view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page(PAGE_ID, window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert!(window.try_find(elem("ignored-row-0")).is_some());
        assert!(!page_dirty(h, cx));
        window.click(elem("clear"), cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(h.view_message(window), Some("设置已应用".to_string()));
        assert!(!page_dirty(h, cx));
        assert_eq!(
            raw_explicit_in(
                cx,
                &format!("{PREFIX}.ignored_conflicts"),
                SettingScope::Project
            ),
            Some(keyide_platform::serde_json::json!([]))
        );

        // schema 校验：非法类型/枚举/数组均被 SettingsService 拒绝。
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for (key, scope, bad) in [
            (
                "create_changelists_automatically",
                SettingScope::Application,
                keyide_platform::serde_json::json!("not-bool"),
            ),
            (
                "remove_empty_inactive_changelists",
                SettingScope::Project,
                keyide_platform::serde_json::json!("BOGUS"),
            ),
            (
                "highlight_conflicts",
                SettingScope::Project,
                keyide_platform::serde_json::json!(3),
            ),
            (
                "ignored_conflicts",
                SettingScope::Project,
                keyide_platform::serde_json::json!([1, 2]),
            ),
        ] {
            assert!(
                service
                    .set_raw(&format!("{PREFIX}.{key}"), scope, bad)
                    .is_err(),
                "非法值 {key} 应被 schema 拒绝"
            );
        }
    });
    harness.cleanup();
}

#[gpui_kit::test]
fn vcs_changelist_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    std::fs::create_dir_all(harness.base.join("project").join(".git")).unwrap();
    harness.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_bounds(window), (272., 85., 596., 540.));
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-changelist-page", (0., 0., 596., 540.)),
                ("settings-vcs-changelist-create", (0., 0., 16., 16.)),
                ("settings-vcs-changelist-partial", (0., 29., 16., 16.)),
                (
                    "settings-vcs-changelist-inactive-line",
                    (114., 87., 482., 1.),
                ),
                (
                    "settings-vcs-changelist-highlight-inactive",
                    (24., 107., 16., 16.),
                ),
                ("settings-vcs-changelist-show-dialog", (24., 136., 16., 16.)),
                (
                    "settings-vcs-changelist-remove-empty",
                    (290., 165., 136., 28.),
                ),
                (
                    "settings-vcs-changelist-conflicts-line",
                    (55., 234., 541., 1.),
                ),
                (
                    "settings-vcs-changelist-highlight-conflicts",
                    (24., 254., 16., 16.),
                ),
                (
                    "settings-vcs-changelist-ignored-list",
                    (24., 314., 572., 186.),
                ),
                ("settings-vcs-changelist-empty", (25., 371., 570., 16.)),
                ("settings-vcs-changelist-clear", (524., 512., 72., 28.)),
            ],
        );
        // 空态水平中心 = 列表盒中心 310（参考 309.5 ±1）。
        let (ex, _, ew, _) = h.rel_bounds(window, &elem("empty"));
        assert!((ex + ew / 2. - 310.).abs() <= 1.);

        // 下拉菜单开启/遮罩关闭，菜单项真实存在。
        window.click(elem("remove-empty"), cx);
        window.render_frame(cx);
        assert!(window.try_find(elem("remove-empty-menu")).is_some());
        assert!(window.try_find(elem("menu-backdrop")).is_some());
        window.click_at(
            elem("menu-backdrop"),
            gpui_kit::point(gpui_kit::px(4.), gpui_kit::px(4.)),
            cx,
        );
        window.render_frame(cx);
        assert!(window.try_find(elem("remove-empty-menu")).is_none());
        assert_eq!(field(&h.pages, cx, "combo_open"), "false");
    });
    harness.cleanup();
}
