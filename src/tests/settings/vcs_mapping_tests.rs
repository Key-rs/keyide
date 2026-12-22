//! `vcs.mapping`（目录映射 / Directory Mappings）页行为/持久化/校验/弹层与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;

const PAGE_ID: &str = "vcs.mapping";
const PREFIX: &str = "idea.settings.vcs.mapping";

fn elem(suffix: &str) -> String {
    format!("settings-vcs-mapping-{suffix}")
}

fn page_key(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn project_root_text(h: &SettingsHarness) -> String {
    h.base.join("project").display().to_string()
}

fn normalized_base(h: &SettingsHarness) -> String {
    project_root_text(h).replace('\\', "/")
}

fn system_display(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

fn open_add_dialog(h: &SettingsHarness, cx: &mut TestAppContext) {
    h.click(cx, &elem("add"));
    assert!(h.exists(cx, "settings-vcs-mapping-dialog-panel"));
}

#[gpui_kit::test]
fn vcs_mapping_page_defaults_add_apply_schema_and_discard(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);
    assert!(h.exists(cx, &elem("page")));
    assert!(!h.exists(cx, "settings-generic-page-vcs.mapping"));
    assert_eq!(h.field(cx, "directory_mappings"), "[]");
    assert_eq!(h.field(cx, "detect_automatically"), "true");
    assert_eq!(
        h.label(cx, &elem("detect_automatically")).as_deref(),
        Some("已勾选")
    );
    assert_eq!(
        h.label(cx, &elem("project-comment")).as_deref(),
        Some("<项目> - 所有模块的内容根、项目基目录的所有直接后代以及 .idea 目录内容")
    );
    assert_eq!(
        h.label(cx, &elem("header-directory")).as_deref(),
        Some("目录")
    );
    assert_eq!(h.label(cx, &elem("header-vcs")).as_deref(), Some("VCS"));
    assert_eq!(
        h.label(cx, &elem("empty")).as_deref(),
        Some("没有要显示的内容")
    );
    assert_eq!(h.label(cx, &elem("add")).as_deref(), Some("添加"));
    assert_eq!(h.label(cx, &elem("remove")).as_deref(), Some("移除"));
    assert_eq!(h.label(cx, &elem("edit")).as_deref(), Some("编辑"));
    assert!(!h.exists(cx, &elem("row-0")));
    assert!(!h.dirty(cx));

    // 无选中时移除/编辑禁用：点击不产生任何变化。
    h.click(cx, &elem("remove"));
    h.click(cx, &elem("edit"));
    assert!(!h.exists(cx, "settings-vcs-mapping-dialog-panel"));
    assert!(!h.dirty(cx));

    // 添加默认映射：对话框默认建议项目目录 + 首个可用 VCS（Git）。
    open_add_dialog(&h, cx);
    assert_eq!(
        h.label(cx, &elem("dialog-directory-radio")).as_deref(),
        Some("已选择")
    );
    assert_eq!(
        h.label(cx, &elem("dialog-project-radio")).as_deref(),
        Some("未选择")
    );
    assert_eq!(h.input_text(cx, "dialog_directory"), project_root_text(&h));
    assert_eq!(h.label(cx, &elem("dialog-vcs")).as_deref(), Some("Git"));
    assert_eq!(h.label(cx, &elem("dialog-ok")).as_deref(), Some("保存映射"));
    assert_eq!(h.label(cx, &elem("dialog-cancel")).as_deref(), Some("取消"));

    // 切到项目单选框后保存：directory="" 表示默认 <项目>。
    h.click(cx, &elem("dialog-project-radio"));
    assert_eq!(
        h.label(cx, &elem("dialog-project-radio")).as_deref(),
        Some("已选择")
    );
    h.click(cx, &elem("dialog-ok"));
    assert!(!h.exists(cx, "settings-vcs-mapping-dialog-panel"));
    assert!(!h.exists(cx, &elem("empty")));
    assert_eq!(
        h.label(cx, &elem("row-0-directory")).as_deref(),
        Some("<项目>")
    );
    assert_eq!(h.label(cx, &elem("row-0-vcs")).as_deref(), Some("Git"));
    assert!(h.dirty(cx));

    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_project(cx, &page_key("directory_mappings")),
        Some(json!([{"directory": "", "vcs": "git"}]))
    );
    assert_eq!(h.raw_project(cx, &page_key("detect_automatically")), None);
    assert_eq!(h.raw_application(cx, &page_key("directory_mappings")), None);

    // 自动检测复选走声明式 key 的稀疏 Apply 与 net-zero 脏态。
    h.click(cx, &elem("detect_automatically"));
    assert!(h.dirty(cx));
    assert_eq!(
        h.label(cx, &elem("detect_automatically")).as_deref(),
        Some("未勾选")
    );
    h.click(cx, &elem("detect_automatically"));
    assert!(!h.dirty(cx));
    h.click(cx, &elem("detect_automatically"));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(cx, &page_key("detect_automatically")),
        Some(json!(false))
    );

    // schema：数组/对象/缺失字段/类型错误全部拒绝；空串合法。
    h.update_window(cx, |_, cx, _| {
        let project = keyide_ui::api::host::host_project(cx).expect("工程");
        let service = project.settings_service();
        for bad in [
            json!({}),
            json!("x"),
            json!([1]),
            json!([{"directory": ""}]),
            json!([{"directory": 1, "vcs": "git"}]),
            json!([{"directory": "", "vcs": null}]),
        ] {
            assert!(
                service
                    .set_raw(
                        &page_key("directory_mappings"),
                        SettingScope::Project,
                        bad.clone()
                    )
                    .is_err(),
                "非法映射 {bad}"
            );
        }
        for good in [
            json!([]),
            json!([{"directory": "", "vcs": ""}]),
            json!([{"directory": r"D:\Work", "vcs": "git"}]),
            json!([{"directory": "/x", "vcs": "unknown-provider"}]),
        ] {
            service
                .set_raw(
                    &page_key("directory_mappings"),
                    SettingScope::Project,
                    good.clone(),
                )
                .unwrap_or_else(|error| panic!("合法映射 {good} 被拒绝: {error}"));
        }
        assert!(
            service
                .set_raw(
                    &page_key("detect_automatically"),
                    SettingScope::Project,
                    json!("true")
                )
                .is_err()
        );
    });
    // 还原 schema 测试直接写入的值，保证后续 discard 基线明确。
    h.write_raw_project(
        cx,
        &page_key("directory_mappings"),
        json!([{"directory": "", "vcs": "git"}]),
    );
    h.write_raw_project(cx, &page_key("detect_automatically"), json!(false));

    // 选中行 + 编辑：切回目录输入、归一化反斜杠、VCS 改 <无>。
    h.click(cx, &elem("row-0"));
    h.click(cx, &elem("edit"));
    assert_eq!(
        h.label(cx, &elem("dialog-project-radio")).as_deref(),
        Some("已选择")
    );
    h.click(cx, &elem("dialog-directory-radio"));
    h.set_page_input(cx, "dialog_directory", r"D:\Temp\Path\\Sub\");
    h.click(cx, &elem("dialog-vcs"));
    assert!(h.exists(cx, &elem("dialog-vcs-menu")));
    assert_eq!(
        h.label(cx, &elem("dialog-vcs-option-git")).as_deref(),
        Some("Git")
    );
    assert_eq!(
        h.label(cx, &elem("dialog-vcs-option-none")).as_deref(),
        Some("<无>")
    );
    h.click(cx, &elem("dialog-vcs-option-none"));
    assert!(!h.exists(cx, &elem("dialog-vcs-menu")));
    assert_eq!(h.label(cx, &elem("dialog-vcs")).as_deref(), Some("<无>"));
    h.click(cx, &elem("dialog-ok"));
    assert_eq!(
        h.label(cx, &elem("row-0-directory")).as_deref(),
        Some(system_display(r"D:\Temp\Path\Sub").as_str())
    );
    assert_eq!(h.label(cx, &elem("row-0-vcs")).as_deref(), Some("<无>"));
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(cx, &page_key("directory_mappings")),
        Some(json!([{"directory": "D:/Temp/Path/Sub/", "vcs": ""}]))
    );

    // discard：直接改持久化基线为规范化后的多条数据，再在页面添加草稿后放弃。
    h.write_raw_project(
        cx,
        &page_key("directory_mappings"),
        json!([
            {"directory": r"D:\proj\b", "vcs": "svn"},
            {"directory": "a", "vcs": "git"},
            {"directory": "D:/proj/b", "vcs": "git"}
        ]),
    );
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.label(cx, &elem("row-0-directory")).as_deref(),
        Some(system_display("D:/proj/b").as_str())
    );
    assert_eq!(h.label(cx, &elem("row-0-vcs")).as_deref(), Some("Git"));
    assert_eq!(h.label(cx, &elem("row-1-directory")).as_deref(), Some("a"));
    assert_eq!(h.label(cx, &elem("row-1-vcs")).as_deref(), Some("Git"));

    open_add_dialog(&h, cx);
    h.click(cx, &elem("dialog-project-radio"));
    h.click(cx, &elem("dialog-ok"));
    assert_eq!(
        h.label(cx, &elem("row-0-directory")).as_deref(),
        Some("<项目>")
    );
    assert!(h.dirty(cx));
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.label(cx, &elem("row-0-directory")).as_deref(),
        Some(system_display("D:/proj/b").as_str())
    );
    assert!(!h.exists(cx, "settings-vcs-mapping-dialog-panel"));

    // 重开窗口读回归一化/去重/排序后的两条映射。
    let reopened = h.open_again(cx);
    reopened.render(cx);
    assert_eq!(
        reopened.label(cx, &elem("row-0-directory")).as_deref(),
        Some(system_display("D:/proj/b").as_str())
    );
    assert_eq!(
        reopened.label(cx, &elem("row-1-directory")).as_deref(),
        Some("a")
    );
    assert_eq!(
        reopened.label(cx, &elem("row-1-vcs")).as_deref(),
        Some("Git")
    );
    reopened.finish();
    h.cleanup();
}

#[gpui_kit::test]
fn vcs_mapping_dialog_combo_dedup_cancel_and_backdrop(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.render(cx);
    let root = normalized_base(&h);
    let base_display = system_display(&root);

    // 新增默认项目映射 + VCS 改 <无>。
    open_add_dialog(&h, cx);
    h.click(cx, &elem("dialog-vcs"));
    assert!(h.exists(cx, &elem("dialog-vcs-menu")));
    h.click(cx, &elem("dialog-vcs-option-none"));
    h.click(cx, &elem("dialog-project-radio"));
    h.click(cx, &elem("dialog-ok"));
    assert_eq!(
        h.label(cx, &elem("row-0-directory")).as_deref(),
        Some("<项目>")
    );
    assert_eq!(h.label(cx, &elem("row-0-vcs")).as_deref(), Some("<无>"));

    // 取消不影响草稿；重开输入框回填默认项目路径。
    open_add_dialog(&h, cx);
    assert_eq!(h.input_text(cx, "dialog_directory"), project_root_text(&h));
    h.set_page_input(cx, "dialog_directory", "C:/cancelled");
    h.click(cx, &elem("dialog-cancel"));
    assert!(!h.exists(cx, "settings-vcs-mapping-dialog-panel"));
    assert!(!h.exists(cx, &elem("row-1-directory")));

    // 添加项目根目录内路径：显示 "rel (base)"；再次打开对话框重置输入。
    open_add_dialog(&h, cx);
    h.set_page_input(cx, "dialog_directory", "C:/cancelled");
    h.click(cx, &elem("dialog-cancel"));
    open_add_dialog(&h, cx);
    assert_eq!(h.input_text(cx, "dialog_directory"), project_root_text(&h));
    let inside = format!("{root}/src/");
    h.set_page_input(cx, "dialog_directory", &inside);
    h.click(cx, &elem("dialog-ok"));
    assert_eq!(
        h.label(cx, &elem("row-1-directory")).as_deref(),
        Some(format!("src ({base_display})").as_str())
    );
    assert_eq!(h.label(cx, &elem("row-1-vcs")).as_deref(), Some("Git"));

    // 添加较小目录 z 再添加 a：按 directory 排序（"" 最前）。
    for (dir, vcs_option) in [("z", "git"), ("a", "none")] {
        open_add_dialog(&h, cx);
        h.set_page_input(cx, "dialog_directory", dir);
        h.click(cx, &elem("dialog-vcs"));
        h.click(cx, &elem(&format!("dialog-vcs-option-{vcs_option}")));
        h.click(cx, &elem("dialog-ok"));
    }
    let rows: Vec<(String, String)> = (0..4)
        .map(|index| {
            (
                h.label(cx, &elem(&format!("row-{index}-directory")))
                    .unwrap_or_default(),
                h.label(cx, &elem(&format!("row-{index}-vcs")))
                    .unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("<项目>".to_string(), "<无>".to_string()),
            (format!("src ({base_display})"), "Git".to_string()),
            ("a".to_string(), "<无>".to_string()),
            ("z".to_string(), "Git".to_string()),
        ]
    );
    assert!(!h.exists(cx, &elem("row-4-directory")));
    assert!(h.dirty(cx));

    // 再添加同目录 a（VCS 改 Git）：后写覆盖、总数不增。
    open_add_dialog(&h, cx);
    h.set_page_input(cx, "dialog_directory", "a");
    h.click(cx, &elem("dialog-ok"));
    assert_eq!(h.label(cx, &elem("row-2-directory")).as_deref(), Some("a"));
    assert_eq!(h.label(cx, &elem("row-2-vcs")).as_deref(), Some("Git"));
    assert!(!h.exists(cx, &elem("row-4-directory")));

    // Apply 持久化排序/去重结果；未知 VCS id 可保留并被显示为 <未知 VCS>。
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(cx, &page_key("directory_mappings")),
        Some(json!([
            {"directory": "", "vcs": ""},
            {"directory": format!("{root}/src/"), "vcs": "git"},
            {"directory": "a", "vcs": "git"},
            {"directory": "z", "vcs": "git"}
        ]))
    );

    // 未知 VCS：编辑不存在的 provider 时组合框回退 <无>，不改动其他行。
    h.write_raw_project(
        cx,
        &page_key("directory_mappings"),
        json!([
            {"directory": "", "vcs": ""},
            {"directory": "a", "vcs": "svn"},
            {"directory": "z", "vcs": "git"}
        ]),
    );
    h.discard(cx);
    assert_eq!(
        h.label(cx, &elem("row-1-vcs")).as_deref(),
        Some("<未知 VCS> (svn)")
    );
    h.click(cx, &elem("row-1"));
    h.click(cx, &elem("edit"));
    assert_eq!(h.label(cx, &elem("dialog-vcs")).as_deref(), Some("<无>"));
    // 菜单打开后点遮罩只关菜单；再点面板外遮罩关闭对话框。
    h.click(cx, &elem("dialog-vcs"));
    assert!(h.exists(cx, &elem("dialog-vcs-menu-backdrop")));
    h.update_window(cx, |window, cx, _| {
        window.click_at(
            "settings-vcs-mapping-dialog-vcs-menu-backdrop",
            gpui_kit::point(gpui_kit::px(4.), gpui_kit::px(4.)),
            cx,
        );
        window.render_frame(cx);
    });
    assert!(!h.exists(cx, &elem("dialog-vcs-menu")));
    assert!(h.exists(cx, "settings-vcs-mapping-dialog-panel"));
    h.update_window(cx, |window, cx, _| {
        window.click_at(
            "settings-vcs-mapping-dialog-layer-backdrop",
            gpui_kit::point(gpui_kit::px(4.), gpui_kit::px(4.)),
            cx,
        );
        window.render_frame(cx);
    });
    assert!(!h.exists(cx, "settings-vcs-mapping-dialog-panel"));
    assert!(!h.dirty(cx));
    h.finish();
}

#[gpui_kit::test]
fn vcs_mapping_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE_ID, 884., 692.);
    h.update_window(cx, |window, cx, h| {
        window.render_frame(cx);
        assert_eq!(h.page_origin(window), (272., 85.));
        let (_, _, width, height) = h.page_bounds(window);
        assert_eq!((width, height), (596., 540.));
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-mapping-table", (0., 0., 596., 472.)),
                ("settings-vcs-mapping-toolbar", (0., 0., 596., 25.)),
                ("settings-vcs-mapping-header", (0., 25., 596., 25.)),
                ("settings-vcs-mapping-add", (1., 0., 24., 24.)),
                ("settings-vcs-mapping-remove", (26., 0., 24., 24.)),
                ("settings-vcs-mapping-edit", (51., 0., 24., 24.)),
                (
                    "settings-vcs-mapping-project-comment",
                    (0., 479., 596., 30.),
                ),
                (
                    "settings-vcs-mapping-detect_automatically",
                    (0., 523., 16., 16.),
                ),
            ],
        );
        window.click("settings-vcs-mapping-add", cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-mapping-dialog-panel", (35., 151., 525., 236.)),
                ("settings-vcs-mapping-dialog-vcs", (140., 198., 240., 28.)),
                (
                    "settings-vcs-mapping-dialog-directory-radio",
                    (52., 240., 16., 16.),
                ),
                (
                    "settings-vcs-mapping-dialog-directory",
                    (140., 234., 405., 28.),
                ),
                (
                    "settings-vcs-mapping-dialog-project-radio",
                    (52., 274., 16., 16.),
                ),
                ("settings-vcs-mapping-dialog-ok", (336., 344., 125., 28.)),
                ("settings-vcs-mapping-dialog-cancel", (469., 344., 76., 28.)),
            ],
        );
        window.click("settings-vcs-mapping-dialog-ok", cx);
        window.render_frame(cx);
        h.assert_geometry(
            window,
            &[
                ("settings-vcs-mapping-row-0-directory", (7., 60., 500., 16.)),
                ("settings-vcs-mapping-row-0-vcs", (527., 60., 64., 16.)),
            ],
        );
    });
    h.finish();
}
