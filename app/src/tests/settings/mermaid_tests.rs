//! B4 阶段 1：`language.mermaid` 真实 Mermaid 主题设置页行为、持久化与几何测试。

use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt as _;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsError};
use keyide_ui::api::host::host_application;

const PAGE: &str = "language.mermaid";
const KEY: &str = "idea.settings.language.mermaid.theme";

const OPTIONS: [(&str, &str); 6] = [
    ("follow-ide", "Follow IDE"),
    ("default", "Default"),
    ("neutral", "Neutral"),
    ("dark", "Dark"),
    ("forest", "Forest"),
    ("base", "Base"),
];

fn persisted(cx: &mut gpui_kit::App) -> Option<Value> {
    let application = host_application(cx).expect("应用");
    application
        .settings_service()
        .get_raw_in(KEY, SettingScope::Application)
        .unwrap_or(None)
}

#[gpui_kit::test]
fn mermaid_page_theme_menu_apply_persist_and_reset(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert!(h.exists(cx, "settings-language-mermaid-page"));
    assert!(!h.exists(cx, "settings-generic-page-language.mermaid"));
    assert!(!h.exists(cx, "settings-generic-reset-language.mermaid"));
    assert_eq!(
        h.label(cx, "settings-mermaid-theme-label").as_deref(),
        Some("主题:")
    );
    assert_eq!(
        h.label(cx, "settings-mermaid-theme").as_deref(),
        Some("Follow IDE")
    );
    assert!(!h.dirty(cx));

    h.click(cx, "settings-mermaid-theme");
    assert!(h.exists(cx, "settings-mermaid-theme-menu"));
    h.update_window(cx, |window, _, h| {
        let mut previous_y = f32::NEG_INFINITY;
        for (slug, label) in OPTIONS {
            let id = format!("settings-mermaid-theme-option-{slug}");
            let node = window
                .try_find(id.clone())
                .unwrap_or_else(|| panic!("缺少 Mermaid 主题选项 {id}"));
            assert_eq!(node.label(), Some(label));
            let (_, y, _, _) = h.rel_bounds(window, &id);
            assert!(
                y > previous_y,
                "主题选项顺序错误：{slug} 应在上一项下方（y={previous_y} -> {y}）"
            );
            previous_y = y;
        }
    });

    h.click(cx, "settings-mermaid-theme-option-dark");
    assert!(!h.exists(cx, "settings-mermaid-theme-menu"));
    assert_eq!(
        h.label(cx, "settings-mermaid-theme").as_deref(),
        Some("Dark")
    );
    assert!(h.dirty(cx));
    assert_eq!(h.raw_application(cx, KEY), None, "仅选择主题不得直接写盘");

    // 选回已保存值：IsModified 语义恢复 clean。
    h.click(cx, "settings-mermaid-theme");
    h.click(cx, "settings-mermaid-theme-option-follow-ide");
    assert!(!h.dirty(cx));

    // Apply 写入真实 Application key，且不触碰旧通用页字段。
    h.click(cx, "settings-mermaid-theme");
    h.click(cx, "settings-mermaid-theme-option-dark");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert!(!h.dirty(cx));
    assert_eq!(h.raw_application(cx, KEY), Some(json!("dark")));
    h.update_window(cx, |_, cx, _| {
        let application = host_application(cx).expect("应用");
        let service = application.settings_service();
        assert!(!service.is_registered("idea.settings.language.mermaid.enabled"));
        assert!(!service.is_registered("idea.settings.language.mermaid.max_width"));
    });

    // 修改草稿后 discard 恢复上次 Apply 值。
    h.click(cx, "settings-mermaid-theme");
    h.click(cx, "settings-mermaid-theme-option-forest");
    assert!(h.dirty(cx));
    h.discard(cx);
    assert!(!h.dirty(cx));
    assert_eq!(
        h.label(cx, "settings-mermaid-theme").as_deref(),
        Some("Dark")
    );
    assert_eq!(h.raw_application(cx, KEY), Some(json!("dark")));

    // 遮罩点击与 Esc 关闭菜单，不产生草稿。
    h.click(cx, "settings-mermaid-theme");
    assert!(h.exists(cx, "settings-mermaid-theme-menu"));
    h.click(cx, "settings-mermaid-theme-backdrop");
    assert!(!h.exists(cx, "settings-mermaid-theme-menu"));
    h.click(cx, "settings-mermaid-theme");
    assert!(h.exists(cx, "settings-mermaid-theme-menu"));
    cx.simulate_keystrokes(h.handle, "escape");
    h.render(cx);
    assert!(!h.exists(cx, "settings-mermaid-theme-menu"));
    assert!(!h.dirty(cx));

    // 重开窗口读回持久化主题。
    let reopened = h.open_again(cx);
    assert_eq!(
        reopened.label(cx, "settings-mermaid-theme").as_deref(),
        Some("Dark")
    );
    assert!(!reopened.dirty(cx));
    h.cleanup();
}

#[gpui_kit::test]
fn mermaid_page_schema_validation_and_invalid_saved_value_fallback(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);

    h.update_window(cx, |_, cx, _| {
        let application = host_application(cx).expect("应用");
        let service = application.settings_service();
        for invalid in [
            json!("跟随 IDE"),
            json!("亮色"),
            json!("purple"),
            json!(1),
            json!(true),
            json!([]),
            json!(null),
        ] {
            let result = service.set_raw(KEY, SettingScope::Application, invalid.clone());
            assert!(
                matches!(result, Err(SettingsError::Validation { .. })),
                "Mermaid 主题 schema 应拒绝 {invalid}: {result:?}"
            );
        }
    });

    // 模拟旧版本/损坏配置中的非法中文值：读取校验失败时回退默认 Follow IDE。
    h.update_window(cx, |_, cx, _| {
        let application = host_application(cx).expect("应用");
        let path = application
            .config_dir()
            .join("settings")
            .join(format!("{KEY}.json"));
        std::fs::create_dir_all(path.parent().expect("设置目录")).unwrap();
        std::fs::write(
            &path,
            json!({
                "$version": 1,
                "value": "亮色",
            })
            .to_string(),
        )
        .unwrap();
    });
    h.discard(cx);
    assert_eq!(
        h.label(cx, "settings-mermaid-theme").as_deref(),
        Some("Follow IDE")
    );
    assert!(!h.dirty(cx));

    // 非法值之后仍可真实选择并写入合法主题。
    h.click(cx, "settings-mermaid-theme");
    h.click(cx, "settings-mermaid-theme-option-forest");
    assert_eq!(h.apply(cx).as_deref(), Some("设置已应用"));
    assert_eq!(h.raw_application(cx, KEY), Some(json!("forest")));
    assert_eq!(
        h.update_window(cx, |_, cx, _| persisted(cx)),
        Some(json!("forest"))
    );

    // 合法外部写入：clean 草稿随设置事件刷新，不覆盖用户未保存草稿。
    h.write_raw_application(cx, KEY, json!("neutral"));
    h.render(cx);
    assert_eq!(
        h.label(cx, "settings-mermaid-theme").as_deref(),
        Some("Neutral")
    );
    assert!(!h.dirty(cx));

    h.cleanup();
}

#[gpui_kit::test]
fn mermaid_page_matches_source_derived_layout_geometry(cx: &mut TestAppContext) {
    let h = SettingsHarness::open(cx, PAGE, 884., 692.);
    h.update_window(cx, |window, _, h| {
        h.assert_geometry(
            window,
            &[("settings-language-mermaid-page", (0., 0., 596., 540.))],
        );
        let label = h.rel_bounds(window, "settings-mermaid-theme-label");
        let combo = h.rel_bounds(window, "settings-mermaid-theme");
        assert_eq!(label.1, 12.);
        assert_eq!(label.3, 16.);
        assert_eq!((combo.1, combo.2, combo.3), (6., 116., 28.));
        assert_eq!(
            combo.0,
            label.0 + label.2 + 6.,
            "标签列与下拉框应保持 UI DSL 的 6px 水平间距"
        );
    });

    h.click(cx, "settings-mermaid-theme");
    h.update_window(cx, |window, _, h| {
        let combo = h.rel_bounds(window, "settings-mermaid-theme");
        let menu = h.rel_bounds(window, "settings-mermaid-theme-menu");
        assert_eq!(menu.0, combo.0);
        assert_eq!(menu.1, combo.1 + 29.);
        assert_eq!(menu.2, combo.2);
        let first = h.rel_bounds(window, "settings-mermaid-theme-option-follow-ide");
        let last = h.rel_bounds(window, "settings-mermaid-theme-option-base");
        assert_eq!(first.3, 24.);
        assert_eq!(last.3, 24.);
        assert_eq!(
            last.1 - first.1,
            5. * 24.,
            "6 项菜单应保持 24px 行高与固定顺序"
        );
    });
    h.cleanup();
}
