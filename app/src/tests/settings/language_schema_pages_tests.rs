//! SET-8B 第一批恢复页（Schemas and DTDs 四页）行为、持久化与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::json;
use keyide_ui::api::settings::ui::SettingsPagesController as _;

#[gpui_kit::test]
fn default_xml_schemas_page_controls_apply_persist_and_reset(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "language.default-xml-schemas", 884., 692.)
        .with_root_id("settings-default-xml-schemas-page");
    h.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-default-xml-schemas-page")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-generic-page-language.default-xml-schemas")
                .is_none()
        );
        assert_eq!(
            window
                .find("settings-default-xml-schemas-title-html")
                .label(),
            Some("默认 HTML 语言级别:")
        );
        assert_eq!(
            window.find("settings-default-xml-schemas-html5").label(),
            Some("已选择")
        );
        assert_eq!(
            window.find("settings-default-xml-schemas-html4").label(),
            Some("未选择")
        );
        assert_eq!(
            window.find("settings-default-xml-schemas-xml10").label(),
            Some("已选择")
        );
        assert!(
            window
                .try_find("settings-default-xml-schemas-doctype-input")
                .is_none(),
            "Other 未选时不显示输入框"
        );
    });
    assert!(!h.dirty(cx));

    h.click(cx, "settings-default-xml-schemas-other");
    assert!(h.exists(cx, "settings-default-xml-schemas-doctype-input"));
    assert!(h.dirty(cx));
    h.set_page_input(cx, "doctype", "http://example.com/custom.dtd");
    assert_eq!(
        h.apply(cx).as_deref(),
        Some("设置已应用"),
        "Other doctype 应可 Apply"
    );
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_project(
            cx,
            "idea.settings.language.default-xml-schemas.html_doctype_mode"
        ),
        Some(json!("other"))
    );
    assert_eq!(
        h.raw_project(
            cx,
            "idea.settings.language.default-xml-schemas.other_doctype"
        ),
        Some(json!("http://example.com/custom.dtd"))
    );

    h.click(cx, "settings-default-xml-schemas-xml11");
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(
        h.raw_project(
            cx,
            "idea.settings.language.default-xml-schemas.xml_schema_version"
        ),
        Some(json!("1.1"))
    );
    assert_eq!(h.input_text(cx, "doctype"), "http://example.com/custom.dtd");

    // 修改草稿后 discard 回到已保存的 Other + 1.1
    h.click(cx, "settings-default-xml-schemas-html4");
    h.click(cx, "settings-default-xml-schemas-xml10");
    assert!(h.dirty(cx));
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.label(cx, "settings-default-xml-schemas-other").as_deref(),
        Some("已选择")
    );
    assert_eq!(
        h.label(cx, "settings-default-xml-schemas-xml11").as_deref(),
        Some("已选择")
    );
    assert_eq!(h.input_text(cx, "doctype"), "http://example.com/custom.dtd");

    h.update_window(cx, |window, _, h| {
        h.assert_geometry(
            window,
            &[
                ("settings-default-xml-schemas-page", (0., 0., 596., 540.)),
                ("settings-default-xml-schemas-html4", (31., 25., 16., 16.)),
                ("settings-default-xml-schemas-html5", (31., 54., 16., 16.)),
                ("settings-default-xml-schemas-other", (31., 86., 16., 16.)),
                ("settings-default-xml-schemas-xml10", (31., 143., 16., 16.)),
                ("settings-default-xml-schemas-xml11", (31., 172., 16., 16.)),
                (
                    "settings-default-xml-schemas-doctype-input",
                    (148., 80., 448., 28.),
                ),
            ],
        );
    });
    h.cleanup();
}

#[gpui_kit::test]
fn xml_catalog_page_browse_apply_persist_and_reset(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "language.xml.catalog", 884., 692.)
        .with_root_id("settings-xml-catalog-page");
    h.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(window.try_find("settings-xml-catalog-page").is_some());
        assert!(
            window
                .try_find("settings-generic-page-language.xml.catalog")
                .is_none()
        );
        assert_eq!(
            window.find("settings-xml-catalog-label").label(),
            Some("类别属性文件:")
        );
        assert!(window.try_find("settings-xml-catalog-browse").is_some());
    });
    assert!(!h.dirty(cx));
    h.set_page_input(cx, "path", "docs/catalog.properties");
    assert!(h.dirty(cx));
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    assert_eq!(
        h.raw_application(cx, "idea.settings.xml-catalog.catalog_properties_file"),
        Some(json!("docs/catalog.properties"))
    );

    // 浏览图标不是死控件：打开应用内路径弹层并写回主输入框。
    h.click(cx, "settings-xml-catalog-browse");
    assert!(h.exists(cx, "settings-xml-catalog-dialog"));
    h.set_page_input(cx, "dialog", "docs/new.properties");
    h.click(cx, "settings-xml-catalog-dialog-ok");
    assert!(!h.exists(cx, "settings-xml-catalog-dialog"));
    assert_eq!(h.input_text(cx, "path"), "docs/new.properties");
    assert!(h.dirty(cx));
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(h.input_text(cx, "path"), "docs/catalog.properties");

    h.update_window(cx, |window, _, h| {
        h.assert_geometry(
            window,
            &[
                ("settings-xml-catalog-page", (0., 0., 596., 540.)),
                ("settings-xml-catalog-label", (0., 0., 124., 28.)),
                ("settings-xml-catalog-field", (130., 0., 466., 28.)),
                ("settings-xml-catalog-browse", (572., 6., 16., 16.)),
            ],
        );
    });
    h.cleanup();
}

#[gpui_kit::test]
fn json_schema_remote_page_linkage_apply_persist_and_reset(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "language.json-schema.remote", 884., 692.);
    h.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-language-json-schema-remote-page")
                .is_some()
        );
        for id in [
            "settings-json-schema-remote-allow",
            "settings-json-schema-remote-catalog",
            "settings-json-schema-remote-implicit",
            "settings-json-schema-remote-prefer-remote",
            "settings-json-schema-remote-catalog-hint",
            "settings-json-schema-remote-implicit-hint",
            "settings-json-schema-remote-prefer-hint",
            "settings-json-schema-remote-catalog-link",
        ] {
            assert!(window.try_find(id).is_some(), "缺少控件 {id}");
        }
        assert_eq!(
            window.find("settings-json-schema-remote-allow").label(),
            Some("已勾选")
        );
        assert_eq!(
            window
                .find("settings-json-schema-remote-prefer-remote")
                .label(),
            Some("未勾选")
        );
        assert_eq!(
            window
                .find("settings-json-schema-remote-catalog-link")
                .label(),
            Some("SchemaStore API")
        );
        // 点击链接显示真实 URL 消息
        window.click("settings-json-schema-remote-catalog-link", cx);
        window.render_frame(cx);
        assert_eq!(
            h.view_message(window).as_deref(),
            Some("SchemaStore API: https://www.schemastore.org/json/")
        );
    });
    assert!(!h.dirty(cx));
    // 关闭顶层：内层立即全清并禁用；重新开启不恢复原值。
    h.click(cx, "settings-json-schema-remote-allow");
    assert_eq!(
        h.label(cx, "settings-json-schema-remote-catalog")
            .as_deref(),
        Some("未勾选")
    );
    assert_eq!(
        h.label(cx, "settings-json-schema-remote-implicit")
            .as_deref(),
        Some("未勾选")
    );
    // 禁用状态点击内层无效
    h.click(cx, "settings-json-schema-remote-catalog");
    assert_eq!(
        h.label(cx, "settings-json-schema-remote-catalog")
            .as_deref(),
        Some("未勾选")
    );
    assert!(h.dirty(cx));
    h.click(cx, "settings-json-schema-remote-allow");
    assert_eq!(
        h.label(cx, "settings-json-schema-remote-catalog")
            .as_deref(),
        Some("未勾选")
    );
    h.click(cx, "settings-json-schema-remote-catalog");
    h.click(cx, "settings-json-schema-remote-implicit");
    assert!(!h.dirty(cx), "恢复基线四项应回到干净");
    h.click(cx, "settings-json-schema-remote-allow");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    for key in [
        "remote_activity_enabled",
        "catalog_enabled",
        "implicit_schemas_enabled",
        "prefer_remote_schemas",
    ] {
        assert_eq!(
            h.raw_project(
                cx,
                &format!("idea.settings.language.json-schema.remote.{key}")
            ),
            Some(json!(false))
        );
    }
    h.update_window(cx, |window, _, h| {
        h.assert_geometry(
            window,
            &[
                (
                    "settings-language-json-schema-remote-page",
                    (0., 0., 596., 540.),
                ),
                ("settings-json-schema-remote-allow", (0., 0., 16., 16.)),
                ("settings-json-schema-remote-catalog", (24., 29., 16., 16.)),
                ("settings-json-schema-remote-implicit", (24., 83., 16., 16.)),
                (
                    "settings-json-schema-remote-prefer-remote",
                    (24., 135., 16., 16.),
                ),
            ],
        );
    });
    h.cleanup();
}

#[gpui_kit::test]
fn json_schema_page_empty_add_validate_apply_persist_and_reset(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "language.json-schema", 884., 692.)
        .with_root_id("settings-json-schema-page");
    h.update_window(cx, |window, cx, _h| {
        window.render_frame(cx);
        assert!(window.try_find("settings-json-schema-page").is_some());
        assert!(
            window
                .try_find("settings-generic-page-language.json-schema")
                .is_none()
        );
        assert_eq!(
            window.find("settings-json-schema-tree-empty").label(),
            Some("没有要显示的内容")
        );
        assert_eq!(
            window.find("settings-json-schema-detail-empty").label(),
            Some("请添加 JSON 架构文件并配置其用法")
        );
    });
    assert!(!h.dirty(cx));
    h.click(cx, "settings-json-schema-add");
    assert!(h.exists(cx, "settings-json-schema-row-0"));
    assert!(h.dirty(cx));
    assert_eq!(h.field(cx, "name"), "新建架构");
    // 空路径 Apply 应校验失败并保留草稿
    let message = h.apply(cx).expect("Apply 应返回校验消息");
    assert!(message.contains("架构路径为空"), "实际消息: {message}");
    assert!(h.dirty(cx));

    // 真实工程内创建 schema 文件并通过校验
    let schema_dir = h.base.join("project").join("schemas");
    std::fs::create_dir_all(&schema_dir).expect("建 schema 目录");
    std::fs::write(schema_dir.join("foo.json"), "{}").expect("写 schema 文件");
    h.set_page_input(cx, "path", "schemas/foo.json");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    let stored = h
        .raw_project(cx, "idea.settings.language.json-schema.mappings")
        .expect("应持久化映射数组");
    let items = stored.as_array().expect("映射应为数组");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["name"], json!("foo"));
    assert_eq!(h.field(cx, "name"), "foo");
    assert_eq!(items[0]["schema_path"], json!("schemas/foo.json"));
    assert_eq!(items[0]["schema_version"], json!("SCHEMA_4"));

    // 增加 pattern 行并移除映射后 discard 恢复
    h.click(cx, "settings-json-schema-pattern-add");
    assert!(h.exists(cx, "settings-json-schema-kind-menu"));
    h.click(cx, "settings-json-schema-kind-file");
    assert!(h.exists(cx, "settings-json-schema-pattern-row-0"));
    h.set_page_input(cx, "pattern", "data/foo.json");
    assert!(h.dirty(cx));
    h.click(cx, "settings-json-schema-pattern-remove");
    assert!(!h.exists(cx, "settings-json-schema-pattern-row-0"));
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert!(!h.exists(cx, "settings-json-schema-pattern-row-0"));

    // 再次添加后删除，保留空态
    h.click(cx, "settings-json-schema-add");
    assert_eq!(h.field(cx, "name"), "新建架构");
    h.click(cx, "settings-json-schema-remove");
    assert!(!h.exists(cx, "settings-json-schema-row-1"));
    h.discard(cx);
    assert!(!h.dirty(cx));

    h.update_window(cx, |window, _, h| {
        h.assert_geometry(
            window,
            &[
                ("settings-json-schema-page", (0., 0., 596., 540.)),
                ("settings-json-schema-master", (0., 0., 124., 540.)),
                ("settings-json-schema-divider", (124., 0., 1., 540.)),
                ("settings-json-schema-detail", (125., 0., 471., 540.)),
            ],
        );
    });
    h.cleanup();
}

#[gpui_kit::test]
fn json_schema_page_conflict_warning_details_and_clearing(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "language.json-schema", 884., 692.);
    h.click(cx, "settings-json-schema-add");
    h.click(cx, "settings-json-schema-pattern-add");
    h.click(cx, "settings-json-schema-kind-file");
    h.set_page_input(cx, "pattern", "data/foo.json");
    // 添加第二个映射并创建相同模式，触发非阻塞冲突告警。
    h.click(cx, "settings-json-schema-add");
    h.click(cx, "settings-json-schema-pattern-add");
    h.click(cx, "settings-json-schema-kind-file");
    h.set_page_input(cx, "pattern", "data/foo.json");
    assert_eq!(h.field(cx, "pattern"), "data/foo.json");
    assert_eq!(h.field(cx, "len"), "2");
    assert!(
        !h.field(cx, "conflicts").is_empty(),
        "预置冲突未计算: {:?}",
        h.field(cx, "conflicts")
    );
    h.render(cx);
    assert!(h.exists(cx, "settings-json-schema-conflict-warning"));
    assert_eq!(
        h.label(cx, "settings-json-schema-conflict-warning")
            .as_deref(),
        Some("警告: 冲突映射。显示详细信息")
    );
    assert!(!h.exists(cx, "settings-json-schema-conflict-details"));
    h.click(cx, "settings-json-schema-conflict-warning");
    assert!(h.exists(cx, "settings-json-schema-conflict-details"));
    let details = h
        .label(cx, "settings-json-schema-conflict-details")
        .unwrap_or_default();
    assert!(
        details.contains("对于架构 '新建架构' 为 '文件: data/foo.json'")
            && details.contains("对于架构 '新建架构 2' 为 '文件: data/foo.json'"),
        "实际详情: {details}"
    );
    h.click(cx, "settings-json-schema-conflict-warning");
    assert!(!h.exists(cx, "settings-json-schema-conflict-details"));

    // 第二个映射改为不同文件路径后冲突消失，重新改为相同路径又出现。
    h.set_page_input(cx, "pattern", "data/bar.json");
    h.render(cx);
    assert!(!h.exists(cx, "settings-json-schema-conflict-warning"));
    h.set_page_input(cx, "pattern", "data/foo.json");
    h.render(cx);
    assert!(h.exists(cx, "settings-json-schema-conflict-warning"));
    h.cleanup();
}

#[gpui_kit::test]
fn json_schema_page_path_and_pattern_browse_dialog(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "language.json-schema", 884., 692.);
    h.click(cx, "settings-json-schema-add");
    assert!(h.exists(cx, "settings-json-schema-path-browse"));
    h.click(cx, "settings-json-schema-path-browse");
    assert!(h.exists(cx, "settings-json-schema-browse-dialog"));
    h.set_page_input(cx, "browse", "schemas/foo.json");
    h.click(cx, "settings-json-schema-browse-ok");
    assert!(!h.exists(cx, "settings-json-schema-browse-dialog"));
    assert_eq!(h.field(cx, "path"), "schemas/foo.json");
    assert!(h.dirty(cx));

    // Cancel 不修改主输入框。
    h.click(cx, "settings-json-schema-path-browse");
    h.set_page_input(cx, "browse", "schemas/other.json");
    h.click(cx, "settings-json-schema-browse-cancel");
    assert!(!h.exists(cx, "settings-json-schema-browse-dialog"));
    assert_eq!(h.field(cx, "path"), "schemas/foo.json");

    // File 模式行显示浏览按钮；Pattern 行隐藏浏览按钮。
    h.click(cx, "settings-json-schema-pattern-add");
    h.click(cx, "settings-json-schema-kind-file");
    assert!(h.exists(cx, "settings-json-schema-pattern-browse"));
    h.click(cx, "settings-json-schema-pattern-browse");
    assert!(h.exists(cx, "settings-json-schema-browse-dialog"));
    h.set_page_input(cx, "browse", "data\\user.json");
    h.click(cx, "settings-json-schema-browse-ok");
    assert_eq!(h.field(cx, "pattern"), "data/user.json");

    h.click(cx, "settings-json-schema-pattern-add");
    h.click(cx, "settings-json-schema-kind-pattern");
    assert!(!h.exists(cx, "settings-json-schema-pattern-browse"));
    h.cleanup();
}

#[gpui_kit::test]
fn json_schema_page_apply_reloads_open_document_diagnostics(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, "language.json-schema", 884., 692.);
    let project_root = h.base.join("project");
    std::fs::create_dir_all(project_root.join("schemas")).expect("schema dir");
    std::fs::create_dir_all(project_root.join("data")).expect("data dir");
    std::fs::write(
        project_root.join("schemas").join("user.json"),
        r#"{"type":"object","required":["name"],"properties":{"name":{"type":"string"}}}"#,
    )
    .expect("schema");
    let document = project_root.join("data").join("user.json");
    std::fs::write(&document, "{\"name\": 1}\n").expect("document");
    let project = cx
        .update(|cx| crate::workspace_runtime::active_project(cx))
        .expect("工程");
    let editor = cx
        .update(|cx| crate::workspace_session::editor(cx))
        .expect("编辑器会话");
    h.update_window(cx, |window, cx, _| {
        editor.update(cx, |session, cx| {
            session
                .open_file(&document, &project.vfs(), window, cx)
                .expect("打开 JSON");
        });
    });
    cx.run_until_parked();
    assert!(
        cx.read(|cx| editor.read(cx).diagnostics_for_path(&document))
            .is_empty(),
        "未配置映射时不应有 Schema 诊断"
    );

    h.click(cx, "settings-json-schema-add");
    h.set_page_input(cx, "path", "schemas/user.json");
    h.click(cx, "settings-json-schema-pattern-add");
    h.click(cx, "settings-json-schema-kind-file");
    h.set_page_input(cx, "pattern", "data/user.json");
    h.render(cx);
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    cx.run_until_parked();
    cx.read(|cx| {
        let diagnostics = editor.read(cx).diagnostics_for_path(&document);
        assert_eq!(diagnostics.len(), 1, "实际诊断: {diagnostics:?}");
        assert_eq!(diagnostics[0].code.as_deref(), Some("type"));
        assert!(diagnostics[0].message.contains("string"));
        assert_eq!(diagnostics[0].source.as_deref(), Some("JSON Schema"));
    });
    h.cleanup();
}
