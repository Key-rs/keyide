//! `vcs.file-status-colors`（文件状态颜色 / File Status Colors）页行为/持久化/校验/弹层与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;

const PAGE_ID: &str = "vcs.file-status-colors";
const PREFIX: &str = "idea.settings.vcs.file-status-colors";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-file-status-colors-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn is_hex6(text: &str) -> bool {
    text.len() == 6 && text.chars().all(|ch| ch.is_ascii_hexdigit())
}

#[gpui_kit::test]
fn vcs_file_status_colors_page_select_edit_apply_schema_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);
    assert!(h.exists(cx, &elem("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.file-status-colors"));
    assert!(h.exists(cx, &elem("table")));
    for (id, name) in [
        ("modified", "已修改"),
        ("deleted", "已删除"),
        ("conflicted", "已合并，但存在冲突"),
        ("added", "已添加"),
        ("renamed", "已重命名"),
        ("untracked", "未知"),
    ] {
        assert_eq!(
            h.label(cx, &elem(&format!("row-{id}"))).as_deref(),
            Some(name)
        );
        assert_eq!(
            h.label(cx, &elem(&format!("row-{id}-marker"))).as_deref(),
            Some("")
        );
    }
    assert_eq!(
        h.label(cx, &elem("customized")).as_deref(),
        Some("* 自定义")
    );
    assert!(!h.exists(cx, &elem("use")));
    assert!(!h.exists(cx, &elem("color")));
    assert!(!h.exists(cx, &elem("restore")));
    assert!(!h.dirty(cx));

    // 选中 modified：右侧面板出现；默认色为 6 位大写 hex；还原禁用。
    h.click(cx, &elem("row-modified"));
    assert!(h.exists(cx, &elem("use")));
    assert_eq!(h.label(cx, &elem("use")).as_deref(), Some("已勾选"));
    let default_hex = h.label(cx, &elem("color")).unwrap_or_default();
    assert!(
        is_hex6(&default_hex),
        "默认色应为 6 位 hex，实际 {default_hex}"
    );
    assert_eq!(default_hex, default_hex.to_ascii_uppercase());
    assert_eq!(
        h.label(cx, &elem("restore")).as_deref(),
        Some("还原为默认值")
    );
    h.click(cx, &elem("restore"));
    assert!(!h.dirty(cx));

    // 取消颜色 → null；标记 *；还原可用；还原后回默认并 clean。
    h.click(cx, &elem("use"));
    assert_eq!(h.label(cx, &elem("use")).as_deref(), Some("未勾选"));
    assert_eq!(h.label(cx, &elem("color")).as_deref(), Some(""));
    assert_eq!(
        h.label(cx, &elem("row-modified-marker")).as_deref(),
        Some("*")
    );
    assert!(h.dirty(cx));
    h.click(cx, &elem("restore"));
    assert_eq!(h.label(cx, &elem("use")).as_deref(), Some("已勾选"));
    assert_eq!(
        h.label(cx, &elem("row-modified-marker")).as_deref(),
        Some("")
    );
    assert!(!h.dirty(cx));

    // 取消再勾选恢复默认色（IDEA 勾选回defaultColor 语义）。
    h.click(cx, &elem("use"));
    h.click(cx, &elem("use"));
    assert_eq!(
        h.label(cx, &elem("color")).as_deref(),
        Some(default_hex.as_str())
    );
    assert!(!h.dirty(cx));

    // 颜色弹层：非法输入保持打开并报错；合法输入归一化大写写入草稿。
    h.click(cx, &elem("color"));
    assert!(h.exists(cx, &elem("dialog-panel")));
    assert_eq!(
        h.label(cx, &elem("dialog-panel-title")).as_deref(),
        Some("选择颜色")
    );
    assert_eq!(h.input_text(cx, "color_hex"), format!("#{default_hex}"));
    h.set_page_input(cx, "color_hex", "xyz");
    h.click(cx, &elem("hex-ok"));
    assert!(h.exists(cx, &elem("dialog-panel")));
    assert_eq!(
        h.label(cx, &elem("hex-ok-error")).as_deref(),
        Some("请输入有效的十六进制颜色（例如 #3574F0）。")
    );
    h.set_page_input(cx, "color_hex", "#112233");
    h.click(cx, &elem("hex-ok"));
    assert!(!h.exists(cx, &elem("dialog-panel")));
    assert_eq!(h.label(cx, &elem("color")).as_deref(), Some("112233"));
    assert_eq!(
        h.label(cx, &elem("row-modified-marker")).as_deref(),
        Some("*")
    );
    assert!(h.dirty(cx));

    // 无 # 输入归一化；取消/遮罩不改草稿。
    h.click(cx, &elem("color"));
    h.set_page_input(cx, "color_hex", "aabbcc");
    h.click(cx, &elem("hex-ok"));
    assert_eq!(h.label(cx, &elem("color")).as_deref(), Some("AABBCC"));
    h.click(cx, &elem("color"));
    h.set_page_input(cx, "color_hex", "#445566");
    h.click(cx, &elem("hex-cancel"));
    assert!(!h.exists(cx, &elem("dialog-panel")));
    assert_eq!(h.label(cx, &elem("color")).as_deref(), Some("AABBCC"));
    h.click(cx, &elem("color"));
    h.update_window(cx, |window, cx, _| {
        window.click_at(
            "settings-vcs-file-status-colors-dialog-layer-backdrop",
            gpui_kit::point(gpui_kit::px(4.), gpui_kit::px(4.)),
            cx,
        );
        window.render_frame(cx);
    });
    assert!(!h.exists(cx, &elem("dialog-panel")));
    assert_eq!(h.label(cx, &elem("color")).as_deref(), Some("AABBCC"));

    // 取消 added 颜色为 null；Apply 写 Application 对象（不写默认键）。
    h.click(cx, &elem("row-added"));
    assert_eq!(h.label(cx, &elem("use")).as_deref(), Some("已勾选"));
    h.click(cx, &elem("use"));
    assert_eq!(h.label(cx, &elem("use")).as_deref(), Some("未勾选"));
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_application(cx, &page_key("colors")),
        Some(json!({"added": null, "modified": "#AABBCC"}))
    );
    assert_eq!(h.raw_project(cx, &page_key("colors")), None);

    // schema：非对象 / 非法 hex / 非字符串拒绝；合法大写或小写 hex/null 接受。
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for bad in [
            json!([]),
            json!("x"),
            json!({"modified": "#12345"}),
            json!({"modified": "AABBCC"}),
            json!({"modified": "#GGGGGG"}),
            json!({"modified": 1}),
        ] {
            assert!(
                service
                    .set_raw(&page_key("colors"), SettingScope::Application, bad.clone())
                    .is_err(),
                "非法颜色应拒绝 {bad}"
            );
        }
        service
            .set_raw(
                &page_key("colors"),
                SettingScope::Application,
                json!({"modified": "#aabbcc", "added": null}),
            )
            .expect("合法颜色对象");
    });

    // 重开窗口读回持久化；未知状态 id 被忽略、其他状态回退主题默认。
    h.write_raw_application(
        cx,
        &page_key("colors"),
        json!({"unknown_status": "#FFFFFF", "modified": "#123456", "added": null}),
    );
    let reopened = h.open_again(cx);
    reopened.render(cx);
    reopened.click(cx, &elem("row-modified"));
    assert_eq!(
        reopened.label(cx, &elem("color")).as_deref(),
        Some("123456")
    );
    assert_eq!(
        reopened.label(cx, &elem("row-modified-marker")).as_deref(),
        Some("*")
    );
    reopened.click(cx, &elem("row-added"));
    assert_eq!(reopened.label(cx, &elem("use")).as_deref(), Some("未勾选"));
    assert_eq!(
        reopened.label(cx, &elem("row-added-marker")).as_deref(),
        Some("*")
    );
    reopened.click(cx, &elem("row-deleted"));
    assert_eq!(reopened.label(cx, &elem("use")).as_deref(), Some("已勾选"));
    assert_eq!(
        reopened.label(cx, &elem("row-deleted-marker")).as_deref(),
        Some("")
    );

    // discard 恢复上次持久化草稿并清选中。
    reopened.click(cx, &elem("use"));
    assert!(reopened.dirty(cx));
    reopened.discard(cx);
    assert!(!reopened.dirty(cx));
    assert!(!reopened.exists(cx, &elem("use")));
    reopened.click(cx, &elem("row-modified"));
    assert_eq!(
        reopened.label(cx, &elem("color")).as_deref(),
        Some("123456")
    );
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_file_status_colors_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!((width, height), (596., 540.));
        h.assert_geometry(
            window,
            &[
                (
                    "settings-vcs-file-status-colors-table",
                    (0., 0., 252., 513.),
                ),
                (
                    "settings-vcs-file-status-colors-row-modified",
                    (1., 1., 250., 22.),
                ),
                (
                    "settings-vcs-file-status-colors-row-deleted",
                    (1., 23., 250., 22.),
                ),
                (
                    "settings-vcs-file-status-colors-row-conflicted",
                    (1., 45., 250., 22.),
                ),
                (
                    "settings-vcs-file-status-colors-row-added",
                    (1., 67., 250., 22.),
                ),
                (
                    "settings-vcs-file-status-colors-row-renamed",
                    (1., 89., 250., 22.),
                ),
                (
                    "settings-vcs-file-status-colors-row-untracked",
                    (1., 111., 250., 22.),
                ),
                (
                    "settings-vcs-file-status-colors-row-modified-marker",
                    (7., 4., 10., 16.),
                ),
                (
                    "settings-vcs-file-status-colors-row-modified-name",
                    (18., 4., 226., 16.),
                ),
                (
                    "settings-vcs-file-status-colors-customized",
                    (0., 525., 140., 15.),
                ),
            ],
        );
        window.click("settings-vcs-file-status-colors-row-modified", cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-file-status-colors-use", (268., 6., 16., 16.)),
                (
                    "settings-vcs-file-status-colors-color",
                    (390., 2., 90., 28.),
                ),
                (
                    "settings-vcs-file-status-colors-restore",
                    (268., 42., 132., 28.),
                ),
            ],
        );
        window.click("settings-vcs-file-status-colors-color", cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                (
                    "settings-vcs-file-status-colors-dialog-panel",
                    (88., 175., 420., 190.),
                ),
                (
                    "settings-vcs-file-status-colors-hex-label",
                    (105., 230., 140., 16.),
                ),
                (
                    "settings-vcs-file-status-colors-hex-input",
                    (257., 224., 236., 28.),
                ),
                (
                    "settings-vcs-file-status-colors-hex-ok",
                    (284., 322., 125., 28.),
                ),
                (
                    "settings-vcs-file-status-colors-hex-cancel",
                    (417., 322., 76., 28.),
                ),
            ],
        );
    });
    h.finish();
}
