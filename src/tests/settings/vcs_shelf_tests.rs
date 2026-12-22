//! `vcs.shelf`（搁置 / Shelf）页行为/持久化/校验/弹层与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;

const PAGE_ID: &str = "vcs.shelf";
const PREFIX: &str = "idea.settings.vcs.shelf";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-shelf-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn default_path_text(h: &SettingsHarness) -> String {
    h.base
        .join("project")
        .join(".idea")
        .join("shelf")
        .display()
        .to_string()
}

fn open_dialog(h: &SettingsHarness, cx: &mut TestAppContext) {
    h.click(cx, &elem("change-location"));
    assert!(h.exists(cx, "settings-vcs-shelf-dialog-panel"));
}

#[gpui_kit::test]
fn vcs_shelf_page_controls_apply_persist_and_reset(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);
    assert!(h.exists(cx, &elem("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.shelf"));
    for (name, expected) in [
        ("remove_files_from_shelf", "false"),
        ("include_text_into_shelf", "true"),
        ("use_custom_shelf_path", "false"),
        ("custom_shelf_path", "null"),
        ("move_shelves", "false"),
    ] {
        assert_eq!(h.field(cx, name), expected, "默认字段 {name}");
    }
    assert_eq!(
        h.label(cx, &elem("remove_files_from_shelf")).as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, &elem("include_text_into_shelf")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("shelf-size-comment")).as_deref(),
        Some("大于 500K 的文件的基内容不会被存储")
    );
    let expected_location = format!("当前位置为{}", default_path_text(&h));
    assert_eq!(
        h.label(cx, &elem("location")).as_deref(),
        Some(expected_location.as_str())
    );
    assert_eq!(
        h.label(cx, &elem("change-location")).as_deref(),
        Some("更改搁置位置…")
    );
    assert!(!h.exists(cx, "settings-vcs-shelf-dialog-panel"));
    assert!(!h.dirty(cx));

    h.click(cx, &elem("remove_files_from_shelf"));
    h.click(cx, &elem("include_text_into_shelf"));
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_project(cx, &page_key("remove_files_from_shelf")),
        Some(json!(true))
    );
    assert_eq!(
        h.raw_project(cx, &page_key("include_text_into_shelf")),
        Some(json!(false))
    );
    assert_eq!(h.raw_project(cx, &page_key("use_custom_shelf_path")), None);
    assert_eq!(
        h.raw_application(cx, &page_key("remove_files_from_shelf")),
        None
    );

    // schema：bool 与路径类型校验。
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for (field, value) in [
            ("remove_files_from_shelf", json!("true")),
            ("include_text_into_shelf", json!(1)),
            ("custom_shelf_path", json!(42)),
            ("use_custom_shelf_path", Value::Null),
        ] {
            assert!(
                service
                    .set_raw(&page_key(field), SettingScope::Project, value.clone())
                    .is_err(),
                "非法值 {field}={value}"
            );
        }
        for value in [Value::Null, json!(r"D:\shelves")] {
            service
                .set_raw(&page_key("custom_shelf_path"), SettingScope::Project, value)
                .expect("路径 null/string 合法");
        }
    });

    // discard 恢复刚 Apply 的两个复选。
    h.click(cx, &elem("remove_files_from_shelf"));
    h.click(cx, &elem("include_text_into_shelf"));
    assert!(h.dirty(cx));
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("remove_files_from_shelf")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("include_text_into_shelf")).as_deref(),
        Some("未勾选")
    );
    assert!(!h.dirty(cx));

    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(
        reopened
            .label(cx, &elem("remove_files_from_shelf"))
            .as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        reopened
            .label(cx, &elem("include_text_into_shelf"))
            .as_deref(),
        Some("未勾选")
    );
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_shelf_location_dialog_radio_validation_apply_and_cancel(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);
    open_dialog(&h, cx);
    assert!(h.exists(cx, "settings-vcs-shelf-dialog-layer-backdrop"));
    assert_eq!(
        h.label(cx, &elem("dialog-custom")).as_deref(),
        Some("未选择")
    );
    assert_eq!(
        h.label(cx, &elem("dialog-default")).as_deref(),
        Some("已选择")
    );
    assert_eq!(h.label(cx, &elem("dialog-move")).as_deref(), Some("未勾选"));
    assert_eq!(h.input_text(cx, "dialog_path"), default_path_text(&h));
    assert_eq!(
        h.label(cx, &elem("dialog-default-path")).as_deref(),
        Some(default_path_text(&h).as_str())
    );

    // 未修改时 OK 禁用：点击不关闭、不写配置；Cancel 关闭且不写。
    h.click(cx, &elem("dialog-ok"));
    assert!(h.exists(cx, "settings-vcs-shelf-dialog-panel"));
    h.click(cx, &elem("dialog-cancel"));
    assert!(!h.exists(cx, "settings-vcs-shelf-dialog-panel"));
    assert_eq!(h.raw_project(cx, &page_key("use_custom_shelf_path")), None);

    // 重新打开：Custom 未改也立即修改；切回 Default 恢复未修改；空路径显示错误并禁用 OK。
    open_dialog(&h, cx);
    h.click(cx, &elem("dialog-custom"));
    assert_eq!(
        h.label(cx, &elem("dialog-custom")).as_deref(),
        Some("已选择")
    );
    h.set_page_input(cx, "dialog_path", "");
    assert_eq!(
        h.label(cx, &elem("dialog-ok-error")).as_deref(),
        Some("请输入目录路径")
    );
    h.click(cx, &elem("dialog-ok"));
    assert!(h.exists(cx, "settings-vcs-shelf-dialog-panel"));
    h.set_page_input(cx, "dialog_path", &default_path_text(&h));
    assert!(!h.exists(cx, &elem("dialog-ok-error")));

    // 不存在的自定义目录允许 OK 并创建；立即持久化、刷新位置标签、不进入页面 dirty。
    let custom_dir = h.base.join("custom-shelf");
    let custom_text = custom_dir.display().to_string();
    h.set_page_input(cx, "dialog_path", &custom_text);
    h.click(cx, &elem("dialog-move"));
    assert_eq!(h.label(cx, &elem("dialog-move")).as_deref(), Some("已勾选"));
    h.click(cx, &elem("dialog-ok"));
    assert!(!h.exists(cx, "settings-vcs-shelf-dialog-panel"));
    assert!(custom_dir.is_dir());
    assert_eq!(
        h.raw_project(cx, &page_key("use_custom_shelf_path")),
        Some(json!(true))
    );
    assert_eq!(
        h.raw_project(cx, &page_key("custom_shelf_path")),
        Some(json!(custom_text))
    );
    assert_eq!(
        h.raw_project(cx, &page_key("move_shelves")),
        Some(json!(true))
    );
    assert_eq!(
        h.label(cx, &elem("location")),
        Some(format!("当前位置为{custom_text}"))
    );
    assert!(!h.dirty(cx));
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("location")),
        Some(format!("当前位置为{custom_text}")),
        "位置设置不随页面 discard 回滚"
    );

    // 重开弹层：Custom 与路径回填；切回 Default 后 OK 可用并持久化取消自定义。
    open_dialog(&h, cx);
    assert_eq!(
        h.label(cx, &elem("dialog-custom")).as_deref(),
        Some("已选择")
    );
    assert_eq!(h.input_text(cx, "dialog_path"), custom_text);
    assert_eq!(h.label(cx, &elem("dialog-move")).as_deref(), Some("已勾选"));
    h.click(cx, &elem("dialog-default"));
    h.click(cx, &elem("dialog-ok"));
    assert!(!h.exists(cx, "settings-vcs-shelf-dialog-panel"));
    assert_eq!(
        h.raw_project(cx, &page_key("use_custom_shelf_path")),
        Some(json!(false))
    );
    assert_eq!(
        h.label(cx, &elem("location")).as_deref(),
        Some(format!("当前位置为{}", default_path_text(&h)).as_str())
    );

    // 已有文件作为目录：可见错误且不关闭；遮罩关闭不写配置。
    let file_path = h.base.join("not-a-dir.txt");
    std::fs::write(&file_path, b"x").unwrap();
    open_dialog(&h, cx);
    h.click(cx, &elem("dialog-custom"));
    h.set_page_input(cx, "dialog_path", &file_path.display().to_string());
    assert_eq!(
        h.label(cx, &elem("dialog-ok-error")).as_deref(),
        Some("目标路径不是目录")
    );
    h.click(cx, &elem("dialog-ok"));
    assert!(h.exists(cx, "settings-vcs-shelf-dialog-panel"));
    h.update_window(cx, |window, cx, _| {
        window.click_at(
            "settings-vcs-shelf-dialog-layer-backdrop",
            gpui_kit::point(gpui_kit::px(4.), gpui_kit::px(4.)),
            cx,
        );
        window.render_frame(cx);
    });
    assert!(!h.exists(cx, "settings-vcs-shelf-dialog-panel"));
    assert_eq!(
        h.raw_project(cx, &page_key("use_custom_shelf_path")),
        Some(json!(false))
    );

    // 重开窗口读回自定义位置状态。
    let preset = h.base.join("preset-shelf");
    h.write_raw_project(cx, &page_key("use_custom_shelf_path"), json!(true));
    h.write_raw_project(
        cx,
        &page_key("custom_shelf_path"),
        json!(preset.display().to_string()),
    );
    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(
        reopened.label(cx, &elem("location")),
        Some(format!("当前位置为{}", preset.display()))
    );
    open_dialog(&reopened, cx);
    assert_eq!(
        reopened.label(cx, &elem("dialog-custom")).as_deref(),
        Some("已选择")
    );
    assert_eq!(
        reopened.input_text(cx, "dialog_path"),
        preset.display().to_string()
    );
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_shelf_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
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
                    "settings-vcs-shelf-remove_files_from_shelf",
                    (0., 0., 16., 16.),
                ),
                (
                    "settings-vcs-shelf-include_text_into_shelf",
                    (0., 29., 16., 16.),
                ),
                (
                    "settings-vcs-shelf-shelf-size-comment",
                    (24., 52., 420., 15.),
                ),
                ("settings-vcs-shelf-change-location", (0., 81., 182., 28.)),
                ("settings-vcs-shelf-location", (198., 89., 390., 16.)),
            ],
        );
        window.click("settings-vcs-shelf-change-location", cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-shelf-dialog-panel", (35., 151., 525., 236.)),
                ("settings-vcs-shelf-dialog-custom", (76., 234., 16., 16.)),
                ("settings-vcs-shelf-dialog-default", (76., 269., 16., 16.)),
                ("settings-vcs-shelf-dialog-path", (224., 228., 321., 28.)),
                ("settings-vcs-shelf-dialog-move", (52., 300., 16., 16.)),
                ("settings-vcs-shelf-dialog-ok", (336., 344., 125., 28.)),
                ("settings-vcs-shelf-dialog-cancel", (469., 344., 76., 28.)),
            ],
        );
    });
    h.finish();
}
