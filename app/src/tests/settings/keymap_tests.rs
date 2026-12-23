use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::keymap::DEFAULT_KEYMAP_SCHEME_ID;
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::schema::{
    KeymapSettings, UserKeymapScheme, keymap_settings_key, load_keymap_settings,
};
use keyide_ui::api::settings::ui::SettingsView;
use std::collections::BTreeMap;

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_keymap_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(size(px(width), px(height)), |window, cx| {
            let view = cx.new(|cx| SettingsView::new(window, cx));
            slot = Some(view.clone());
            Harness { view }
        })
        .into();
    let view = slot.expect("settings view");
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| view.select_page("keymap", true, cx));
        window.render_frame(cx);
    })
    .unwrap();
    let controller = view.read_with(cx, |view, _| view.pages_controller());
    let pages_entity = {
        let controller = controller.borrow();
        let idea = controller
            .as_any()
            .downcast_ref::<IdeaSettingsPagesController>()
            .expect("IDEA 设置页控制器");
        idea.pages_entity()
    };
    (handle, view, pages_entity)
}

fn open_keymap_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-keymap-{}-{tag}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配工程");
    });
    cx.run_until_parked();
    add_keymap_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn rel_bounds(
    window: &Window,
    origin_x: f32,
    origin_y: f32,
    id: &'static str,
) -> (f32, f32, f32, f32) {
    let b = window
        .try_find(id)
        .unwrap_or_else(|| panic!("缺少 {id}"))
        .bounds();
    (
        f32::from(b.origin.x) - origin_x,
        f32::from(b.origin.y) - origin_y,
        f32::from(b.size.width),
        f32::from(b.size.height),
    )
}

fn set_input(
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    cx: &mut gpui_kit::App,
    window: &mut Window,
    input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    value: &str,
) {
    input.update(cx, |input, cx| input.set_value(value, window, cx));
    let _ = pages;
}

fn select_action_by_search(
    window: &mut Window,
    cx: &mut gpui_kit::App,
    pages_entity: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    action_id: &str,
) {
    let search_input = pages_entity.read(cx).keymap_search_input(cx);
    search_input.update(cx, |input, cx| input.set_value(action_id, window, cx));
    window.render_frame(cx);
    let row_id = format!("settings-keymap-action-{action_id}");
    window.click(row_id, cx);
    window.render_frame(cx);
}

#[gpui_kit::test]
fn keymap_page_auto_copy_add_apply_persist_and_rename(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) = open_keymap_window(cx, 1040., 800., "lifecycle");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-page").is_some());
        for id in [
            "settings-keymap-scheme",
            "settings-keymap-help",
            "settings-keymap-gear",
            "settings-keymap-link",
            "settings-keymap-separator",
            "settings-keymap-expand",
            "settings-keymap-collapse",
            "settings-keymap-edit",
            "settings-keymap-search",
            "settings-keymap-find-shortcut",
            "settings-keymap-tree",
            "settings-keymap-group-editor-actions",
            "settings-keymap-group-main-menu",
            "settings-keymap-group-tool-windows",
            "settings-keymap-group-version-control-systems",
            "settings-keymap-group-external-tools",
            "settings-keymap-group-external-build-systems",
            "settings-keymap-group-debugger-actions",
            "settings-keymap-group-macros",
            "settings-keymap-group-intentions",
            "settings-keymap-group-quick-lists",
            "settings-keymap-group-plugins",
            "settings-keymap-group-other",
        ] {
            assert!(window.try_find(id).is_some(), "缺少按键映射页控件 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.keymap_active_scheme(cx), "$default");
            assert_eq!(pages.keymap_active_scheme_display(cx), "Windows");
            assert_eq!(
                pages.keymap_selected_key(cx).as_deref(),
                Some("group:editor-actions")
            );
            assert!(!pages.keymap_dirty(cx));
            assert_eq!(pages.keymap_dialog_kind(cx), None);
            assert_eq!(pages.keymap_menu_open(cx), None);
        }
        let application = keyide_ui::api::host::host_application(cx)
            .expect("应用")
            .clone();
        assert_eq!(
            application
                .keymap()
                .binding_for("GoToDefinition")
                .unwrap()
                .keystrokes,
            "f12"
        );

        // 通过搜索定位并选中真实 Live 动作 GoToDefinition。
        select_action_by_search(window, cx, &pages_entity, "GoToDefinition");
        assert_eq!(
            pages_entity.read(cx).keymap_selected_action(cx).as_deref(),
            Some("GoToDefinition")
        );

        // 编辑快捷键 → 添加 Ctrl+Alt+K：内置方案首次编辑自动复制为「Windows 副本」。
        window.click("settings-keymap-edit", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).keymap_dialog_kind(cx),
            Some("edit-shortcuts")
        );
        assert!(window.try_find("settings-keymap-edit-remove").is_some());
        window.click("settings-keymap-edit-add", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).keymap_dialog_kind(cx),
            Some("add-shortcut")
        );
        let shortcut_input = pages_entity.read(cx).keymap_shortcut_input(cx);
        set_input(&pages_entity, cx, window, shortcut_input, "ctrl-alt-k");
        window.render_frame(cx);
        window.click("settings-keymap-shortcut-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.keymap_dialog_kind(cx), None);
            assert_eq!(pages.keymap_active_scheme(cx), "Windows 副本");
            assert_eq!(
                pages.keymap_user_scheme_names(cx),
                vec!["Windows 副本".to_string()]
            );
            assert_eq!(
                pages.keymap_user_scheme_parent(cx, "Windows 副本"),
                Some(Some("$default".to_string()))
            );
            let overrides = pages
                .keymap_user_scheme_overrides(cx, "Windows 副本")
                .expect("用户方案覆盖");
            assert_eq!(
                overrides.get("GoToDefinition"),
                Some(&Some("ctrl-alt-k".to_string()))
            );
            assert!(pages.keymap_dirty(cx));
        }
        // 未 Apply 前运行期 KeymapService 不变（草稿语义）。
        assert_eq!(
            application
                .keymap()
                .binding_for("GoToDefinition")
                .unwrap()
                .keystrokes,
            "f12"
        );
        assert_eq!(
            application.keymap().active_scheme_id(),
            DEFAULT_KEYMAP_SCHEME_ID
        );

        // 冲突「保留」：RenameSymbolAction 改绑到 ShowParameterInfoAction 的 Ctrl+P。
        select_action_by_search(window, cx, &pages_entity, "RenameSymbolAction");
        window.click("settings-keymap-edit", cx);
        window.render_frame(cx);
        window.click("settings-keymap-edit-add", cx);
        window.render_frame(cx);
        let shortcut_input = pages_entity.read(cx).keymap_shortcut_input(cx);
        set_input(&pages_entity, cx, window, shortcut_input, "ctrl-p");
        window.render_frame(cx);
        window.click("settings-keymap-shortcut-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).keymap_dialog_kind(cx),
            Some("conflict")
        );
        for id in [
            "settings-keymap-conflict-remove",
            "settings-keymap-conflict-keep",
            "settings-keymap-conflict-cancel",
        ] {
            assert!(window.try_find(id).is_some(), "缺少冲突对话框 {id}");
        }
        window.click("settings-keymap-conflict-keep", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.keymap_dialog_kind(cx), None);
            let overrides = pages
                .keymap_user_scheme_overrides(cx, "Windows 副本")
                .expect("用户方案覆盖");
            assert_eq!(
                overrides.get("RenameSymbolAction"),
                Some(&Some("ctrl-p".to_string()))
            );
        }

        // 冲突「移除」：ShowParameterInfoAction 原绑定 Ctrl+P，与 RenameSymbolAction 冲突。
        select_action_by_search(window, cx, &pages_entity, "ShowParameterInfoAction");
        window.click("settings-keymap-edit", cx);
        window.render_frame(cx);
        window.click("settings-keymap-edit-add", cx);
        window.render_frame(cx);
        let shortcut_input = pages_entity.read(cx).keymap_shortcut_input(cx);
        set_input(&pages_entity, cx, window, shortcut_input, "Ctrl+P");
        window.render_frame(cx);
        window.click("settings-keymap-shortcut-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).keymap_dialog_kind(cx),
            Some("conflict")
        );
        window.click("settings-keymap-conflict-remove", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            let overrides = pages
                .keymap_user_scheme_overrides(cx, "Windows 副本")
                .expect("用户方案覆盖");
            assert_eq!(overrides.get("RenameSymbolAction"), Some(&None));
            assert_eq!(
                overrides.get("ShowParameterInfoAction"),
                Some(&Some("ctrl-p".to_string()))
            );
        }

        // Apply：事务写入 KeymapSettings，同步 KeymapService 并重绑 GPUI。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.keymap_dirty(cx));
            assert_eq!(pages.keymap_active_scheme(cx), "Windows 副本");
        }
        let saved = load_keymap_settings(&application).expect("读取键位设置");
        assert_eq!(saved.scheme.as_deref(), Some("Windows 副本"));
        assert!(saved.overrides.is_empty());
        assert_eq!(saved.user_schemes.len(), 1);
        assert_eq!(saved.user_schemes[0].name, "Windows 副本");
        assert_eq!(
            saved.user_schemes[0].parent.as_deref(),
            Some(DEFAULT_KEYMAP_SCHEME_ID)
        );
        assert_eq!(
            saved.user_schemes[0].overrides.get("GoToDefinition"),
            Some(&Some("ctrl-alt-k".to_string()))
        );
        assert_eq!(
            saved.user_schemes[0].overrides.get("RenameSymbolAction"),
            Some(&None)
        );
        assert_eq!(
            saved.user_schemes[0]
                .overrides
                .get("ShowParameterInfoAction"),
            Some(&Some("ctrl-p".to_string()))
        );
        assert_eq!(application.keymap().active_scheme_id(), "Windows 副本");
        assert_eq!(
            application
                .keymap()
                .binding_for("GoToDefinition")
                .unwrap()
                .keystrokes,
            "ctrl-alt-k"
        );
        assert!(
            application
                .keymap()
                .binding_for("RenameSymbolAction")
                .is_none()
        );
        assert_eq!(
            application
                .keymap()
                .binding_for("ShowParameterInfoAction")
                .unwrap()
                .keystrokes,
            "ctrl-p"
        );
    })
    .unwrap();

    // 重开窗口读回用户方案与覆盖。
    let (handle2, _view2, pages2) = add_keymap_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert_eq!(pages.keymap_active_scheme(cx), "Windows 副本");
            assert_eq!(
                pages.keymap_user_scheme_names(cx),
                vec!["Windows 副本".to_string()]
            );
            assert!(!pages.keymap_dirty(cx));
            let overrides = pages
                .keymap_user_scheme_overrides(cx, "Windows 副本")
                .expect("覆盖");
            assert_eq!(
                overrides.get("GoToDefinition"),
                Some(&Some("ctrl-alt-k".to_string()))
            );
        }

        // 重命名：空名/重名即时校验，唯一名保存。
        window.click("settings-keymap-gear", cx);
        window.render_frame(cx);
        assert_eq!(pages2.read(cx).keymap_menu_open(cx), Some("gear"));
        window.click("settings-keymap-gear-rename", cx);
        window.render_frame(cx);
        assert_eq!(
            pages2.read(cx).keymap_dialog_kind(cx),
            Some("scheme-rename")
        );
        let name_input = pages2.read(cx).keymap_scheme_name_input(cx);
        set_input(&pages2, cx, window, name_input.clone(), "");
        window.render_frame(cx);
        window.click("settings-keymap-scheme-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages2.read(cx).keymap_dialog_error(cx).as_deref(),
            Some("名称不得为空")
        );
        set_input(&pages2, cx, window, name_input.clone(), "Windows");
        window.render_frame(cx);
        window.click("settings-keymap-scheme-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages2.read(cx).keymap_dialog_error(cx).as_deref(),
            Some("名称已被使用。请更改为唯一名称。")
        );
        set_input(&pages2, cx, window, name_input, "My Keys");
        window.render_frame(cx);
        window.click("settings-keymap-scheme-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert_eq!(pages.keymap_dialog_kind(cx), None);
            assert_eq!(pages.keymap_active_scheme(cx), "My Keys");
            assert_eq!(
                pages.keymap_user_scheme_names(cx),
                vec!["My Keys".to_string()]
            );
            assert_eq!(
                pages.keymap_user_scheme_parent(cx, "My Keys"),
                Some(Some("$default".to_string()))
            );
            assert!(pages.keymap_dirty(cx));
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        let application = keyide_ui::api::host::host_application(cx)
            .expect("应用")
            .clone();
        let saved = load_keymap_settings(&application).expect("读取键位设置");
        assert_eq!(saved.scheme.as_deref(), Some("My Keys"));
        assert_eq!(saved.user_schemes.len(), 1);
        assert_eq!(saved.user_schemes[0].name, "My Keys");
        assert_eq!(application.keymap().active_scheme_id(), "My Keys");
        assert_eq!(
            application
                .keymap()
                .binding_for("GoToDefinition")
                .unwrap()
                .keystrokes,
            "ctrl-alt-k"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn keymap_page_conflict_cancel_reset_delete_search_filter_and_schema(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) = open_keymap_window(cx, 1040., 800., "conflicts");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);

        // 冲突后点取消：不产生副本方案、不脏、运行期绑定不变。
        select_action_by_search(window, cx, &pages_entity, "RenameSymbolAction");
        window.click("settings-keymap-edit", cx);
        window.render_frame(cx);
        window.click("settings-keymap-edit-add", cx);
        window.render_frame(cx);
        let shortcut_input = pages_entity.read(cx).keymap_shortcut_input(cx);
        set_input(&pages_entity, cx, window, shortcut_input, "ctrl-p");
        window.render_frame(cx);
        window.click("settings-keymap-shortcut-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).keymap_dialog_kind(cx),
            Some("conflict")
        );
        window.click("settings-keymap-conflict-cancel", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.keymap_dialog_kind(cx), None);
            assert_eq!(pages.keymap_active_scheme(cx), "$default");
            assert!(pages.keymap_user_scheme_names(cx).is_empty());
            assert!(!pages.keymap_dirty(cx));
        }

        // 冲突后点保留 → 自动复制并写入用户覆盖。
        window.click("settings-keymap-edit", cx);
        window.render_frame(cx);
        window.click("settings-keymap-edit-add", cx);
        window.render_frame(cx);
        let shortcut_input = pages_entity.read(cx).keymap_shortcut_input(cx);
        set_input(&pages_entity, cx, window, shortcut_input, "ctrl-p");
        window.render_frame(cx);
        window.click("settings-keymap-shortcut-ok", cx);
        window.render_frame(cx);
        window.click("settings-keymap-conflict-keep", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.keymap_active_scheme(cx), "Windows 副本");
            let overrides = pages
                .keymap_user_scheme_overrides(cx, "Windows 副本")
                .expect("覆盖");
            assert_eq!(
                overrides.get("RenameSymbolAction"),
                Some(&Some("ctrl-p".to_string()))
            );
        }

        // 非法快捷键：弹层保持打开并显示错误。
        window.click("settings-keymap-edit", cx);
        window.render_frame(cx);
        window.click("settings-keymap-edit-add", cx);
        window.render_frame(cx);
        let shortcut_input = pages_entity.read(cx).keymap_shortcut_input(cx);
        set_input(&pages_entity, cx, window, shortcut_input, "ctrl+shift");
        window.render_frame(cx);
        window.click("settings-keymap-shortcut-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.keymap_dialog_kind(cx), Some("add-shortcut"));
            assert_eq!(
                pages.keymap_dialog_error(cx).as_deref(),
                Some("无效的快捷键")
            );
        }
        window.click("settings-keymap-shortcut-cancel", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).keymap_dialog_kind(cx), None);

        // 恢复默认设置：清空当前用户方案覆盖。
        window.click("settings-keymap-gear", cx);
        window.render_frame(cx);
        window.click("settings-keymap-gear-reset", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.keymap_menu_open(cx), None);
            assert_eq!(pages.keymap_active_scheme(cx), "Windows 副本");
            assert!(
                pages
                    .keymap_user_scheme_overrides(cx, "Windows 副本")
                    .expect("覆盖")
                    .is_empty()
            );
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        let application = keyide_ui::api::host::host_application(cx)
            .expect("应用")
            .clone();
        assert_eq!(
            application
                .keymap()
                .binding_for("RenameSymbolAction")
                .unwrap()
                .keystrokes,
            "shift-f6"
        );

        // 删除用户方案：回退父方案 $default，Apply 后持久化为空用户方案。
        window.click("settings-keymap-gear", cx);
        window.render_frame(cx);
        window.click("settings-keymap-gear-delete", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).keymap_dialog_kind(cx),
            Some("scheme-delete")
        );
        window.click("settings-keymap-delete-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.keymap_active_scheme(cx), "$default");
            assert!(pages.keymap_user_scheme_names(cx).is_empty());
            assert!(pages.keymap_dirty(cx));
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        let saved = load_keymap_settings(&application).expect("读取键位设置");
        assert_eq!(saved.scheme.as_deref(), Some("$default"));
        assert!(saved.user_schemes.is_empty());
        assert_eq!(application.keymap().active_scheme_id(), "$default");

        // 搜索过滤：输入 Save 自动展开并命中 SaveAll；清空后恢复折叠。
        let search_input = pages_entity.read(cx).keymap_search_input(cx);
        set_input(&pages_entity, cx, window, search_input.clone(), "Save");
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-action-SaveAll").is_some());
        set_input(&pages_entity, cx, window, search_input, "");
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-action-SaveAll").is_none());

        // 按快捷键查找：Ctrl+S 过滤命中已绑定动作，清除筛选后恢复。
        window.click("settings-keymap-find-shortcut", cx);
        window.render_frame(cx);
        let filter_input = pages_entity.read(cx).keymap_filter_input(cx);
        set_input(&pages_entity, cx, window, filter_input, "ctrl-s");
        window.render_frame(cx);
        window.click("settings-keymap-filter-ok", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-clear-filter").is_some());
        assert!(window.try_find("settings-keymap-action-SaveAll").is_some());
        window.click("settings-keymap-clear-filter", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-clear-filter").is_none());
        assert!(window.try_find("settings-keymap-action-SaveAll").is_none());

        // 方案名称 schema 校验：空名 / 重名 / 非法快捷键被拒绝。
        let service = application.settings_service();
        let invalid_empty = KeymapSettings {
            scheme: Some("$default".to_string()),
            overrides: BTreeMap::new(),
            user_schemes: vec![UserKeymapScheme {
                name: "  ".to_string(),
                parent: Some("$default".to_string()),
                overrides: BTreeMap::new(),
            }],
        };
        assert!(service.set(&keymap_settings_key(), invalid_empty).is_err());
        let invalid_duplicate = KeymapSettings {
            scheme: Some("$default".to_string()),
            overrides: BTreeMap::new(),
            user_schemes: vec![
                UserKeymapScheme {
                    name: "A".to_string(),
                    parent: Some("$default".to_string()),
                    overrides: BTreeMap::new(),
                },
                UserKeymapScheme {
                    name: "A".to_string(),
                    parent: Some("$default".to_string()),
                    overrides: BTreeMap::new(),
                },
            ],
        };
        assert!(
            service
                .set(&keymap_settings_key(), invalid_duplicate)
                .is_err()
        );
        let mut bad_overrides = BTreeMap::new();
        bad_overrides.insert("SaveAll".to_string(), Some("ctrl+shift".to_string()));
        let invalid_shortcut = KeymapSettings {
            scheme: Some("$default".to_string()),
            overrides: BTreeMap::new(),
            user_schemes: vec![UserKeymapScheme {
                name: "Bad".to_string(),
                parent: Some("$default".to_string()),
                overrides: bad_overrides,
            }],
        };
        assert!(
            service
                .set(&keymap_settings_key(), invalid_shortcut)
                .is_err()
        );
        // 默认状态仍然有效且未损坏。
        let still = load_keymap_settings(&application).expect("读取键位设置");
        assert_eq!(still.scheme.as_deref(), Some("$default"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn keymap_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考：活动态实测 `.scratch/specs/live/keymap-back-focused.png`（884×692，侧栏 255，页面原点 272,85）。
    let (handle, view, _pages) = open_keymap_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("keymap")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-keymap-page")
            .expect("按键映射页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-scheme"),
            (3., 3., 194., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-help"),
            (207., 10., 14., 14.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-gear"),
            (231., 9., 16., 16.)
        );
        let link = rel_bounds(window, ox, oy, "settings-keymap-link");
        assert_eq!((link.0, link.1, link.3), (3., 40., 16.));
        assert!(link.2 > 0.);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-separator"),
            (0., 69., 596., 1.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-expand"),
            (8., 76., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-collapse"),
            (34., 76., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-edit"),
            (60., 76., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-search"),
            (301., 74., 226., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-find-shortcut"),
            (537., 76., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-tree"),
            (0., 105., 596., 425.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-group-editor-actions"),
            (13., 110., 570., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-group-main-menu"),
            (13., 134., 570., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-keymap-group-other"),
            (13., 374., 570., 24.)
        );

        // 展开第一组后动作行宽 570、高 24，x=13，y 落在 134 + 24k 网格。
        window.click("settings-keymap-group-editor-actions", cx);
        window.render_frame(cx);
        let action = rel_bounds(window, ox, oy, "settings-keymap-action-GoToDefinition");
        assert_eq!((action.0, action.2, action.3), (13., 570., 24.));
        assert!((action.1 - 134.).rem_euclid(24.) == 0.);

        // 方案下拉菜单与齿轮菜单定位在页面内且可点击。
        window.click("settings-keymap-scheme", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-keymap-scheme-menu").is_some());
        assert!(window.try_find("settings-keymap-scheme-option-0").is_some());
    })
    .unwrap();
}
