use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::ui::SettingsView;

const KEY_DEFAULT_SHORTCUT: &str = "idea.settings.editor.live-templates.default_shortcut";
const KEY_USER_TEMPLATES: &str = "idea.settings.editor.live-templates.user_templates";
const KEY_DELETED_DEFAULTS: &str = "idea.settings.editor.live-templates.deleted_defaults";

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_live_templates_window(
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
        view.update(cx, |view, cx| {
            view.select_page("editor.live-templates", true, cx)
        });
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

fn open_live_templates_window(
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
        "keyide-settings-live-templates-{}-{tag}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配");
    });
    cx.run_until_parked();
    add_live_templates_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn persisted_raw(cx: &mut gpui_kit::App) -> (Option<Value>, Option<Value>, Option<Value>) {
    let application = keyide_ui::api::host::host_application(cx).unwrap().clone();
    let service = application.settings_service();
    let shortcut = service
        .get_raw_in(KEY_DEFAULT_SHORTCUT, SettingScope::Application)
        .unwrap_or(None);
    let templates = service
        .get_raw_in(KEY_USER_TEMPLATES, SettingScope::Application)
        .unwrap_or(None);
    let deleted = service
        .get_raw_in(KEY_DELETED_DEFAULTS, SettingScope::Application)
        .unwrap_or(None);
    (shortcut, templates, deleted)
}

fn rel_bounds(window: &Window, origin_x: f32, origin_y: f32, id: &str) -> (f32, f32, f32, f32) {
    let b = window
        .try_find(id.to_string())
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
    window: &mut Window,
    cx: &mut gpui_kit::App,
    pages: &gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
    field: &str,
    value: &str,
) {
    if field == "text" {
        let input = pages.read(cx).live_templates_text_input(cx);
        input.update(cx, |input, cx| input.set_value(value, window, cx));
        return;
    }
    let input = pages
        .read(cx)
        .live_templates_input(field, cx)
        .unwrap_or_else(|| panic!("缺少输入框 {field}"));
    input.update(cx, |input, cx| input.set_value(value, window, cx));
}

#[gpui_kit::test]
fn live_templates_defaults_expand_select_and_default_shortcut(cx: &mut TestAppContext) {
    let (handle, _view, pages_entity) = open_live_templates_window(cx, 884., 692., "defaults");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-live-templates-page").is_some());
        for id in [
            "settings-live-templates-default-expand-label",
            "settings-live-templates-default-expand",
            "settings-live-templates-box",
            "settings-live-templates-toolbar",
            "settings-live-templates-add",
            "settings-live-templates-remove",
            "settings-live-templates-duplicate",
            "settings-live-templates-restore",
            "settings-live-templates-tree",
            "settings-live-templates-splitter",
            "settings-live-templates-details",
            "settings-live-templates-empty",
        ] {
            assert!(window.try_find(id).is_some(), "缺少实时模板页控件 {id}");
        }

        {
            let pages = pages_entity.read(cx);
            assert!(!pages.live_templates_is_dirty(cx));
            assert_eq!(
                pages
                    .live_templates_value("default_shortcut", cx)
                    .as_deref(),
                Some("TAB")
            );
            assert_eq!(
                pages
                    .live_templates_value("default_shortcut_label", cx)
                    .as_deref(),
                Some("Tab")
            );
            assert_eq!(
                pages.live_templates_groups(cx),
                strings(&["HTML/XML", "Java", "Shell Script", "Zen HTML", "Zen XSL"])
            );
            assert_eq!(pages.live_templates_row_count(cx), 5);
            for (index, name) in ["HTML/XML", "Java", "Shell Script", "Zen HTML", "Zen XSL"]
                .iter()
                .enumerate()
            {
                assert_eq!(
                    pages.live_templates_row_text(index, cx).as_deref(),
                    Some(*name)
                );
                assert_eq!(pages.live_templates_row_check_state(index, cx), Some("on"));
                assert_eq!(pages.live_templates_row_expanded(index, cx), Some(false));
            }
            assert_eq!(
                pages.live_templates_value("selection_kind", cx).as_deref(),
                Some("none")
            );
            assert_eq!(pages.live_templates_value("selected_group", cx), None);
            assert_eq!(pages.live_templates_group_direct_count("Java", cx), 43);
            assert_eq!(
                pages.live_templates_group_direct_count("Shell Script", cx),
                26
            );
            assert_eq!(pages.live_templates_group_direct_count("Zen HTML", cx), 220);
            assert_eq!(pages.live_templates_group_direct_count("Zen XSL", cx), 40);
            assert_eq!(
                pages.live_templates_group_direct_count(
                    "Java//Instance 'main' methods for implicitly declared classes",
                    cx
                ),
                4
            );
            assert_eq!(
                pages.live_templates_group_direct_count(
                    "Java//Instance 'main' methods for normal classes",
                    cx
                ),
                4
            );
        }
        assert!(window.try_find("settings-live-templates-empty").is_some());
        assert!(window.try_find("settings-live-templates-editor").is_none());

        // 展开 HTML/XML：真实默认模板 CD、T（按 key 忽略大小写排序）。
        window.click("settings-live-templates-toggle-0", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.live_templates_row_count(cx), 7);
            assert_eq!(pages.live_templates_row_expanded(0, cx), Some(true));
            assert_eq!(
                pages.live_templates_row_text(1, cx).as_deref(),
                Some("CD (使用 CDATA 部分包围)")
            );
            assert_eq!(
                pages.live_templates_row_text(2, cx).as_deref(),
                Some("T (使用 <tag></tag> 包围)")
            );
        }

        // 收起 HTML/XML 并展开 Java：43 个直接模板 + 2 个 `//` 子组（各 4 个）。
        window.click("settings-live-templates-toggle-0", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-toggle-1", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.live_templates_row_count(cx), 50);
            assert_eq!(
                pages.live_templates_row_text(2, cx).as_deref(),
                Some("Instance 'main' methods for implicitly declared classes")
            );
            assert_eq!(
                pages.live_templates_row_text(3, cx).as_deref(),
                Some("Instance 'main' methods for normal classes")
            );
            assert_eq!(
                pages.live_templates_value("selection_kind", cx).as_deref(),
                Some("none")
            );
        }
        window.click("settings-live-templates-toggle-1", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-toggle-0", cx);
        window.render_frame(cx);

        // 选中 CD 模板 → 显示模板编辑区，空态消失。
        window.click("settings-live-templates-row-1", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-live-templates-editor").is_some());
        assert!(window.try_find("settings-live-templates-empty").is_none());
        for id in [
            "settings-live-templates-editor-abbreviation-label",
            "settings-live-templates-editor-abbreviation",
            "settings-live-templates-editor-description-label",
            "settings-live-templates-editor-description",
            "settings-live-templates-editor-text-label",
            "settings-live-templates-editor-text",
            "settings-live-templates-editor-edit-variables",
            "settings-live-templates-editor-expand-with",
            "settings-live-templates-editor-reformat",
            "settings-live-templates-editor-context-label",
            "settings-live-templates-editor-context-link",
        ] {
            assert!(window.try_find(id).is_some(), "缺少模板编辑区控件 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.live_templates_is_dirty(cx));
            assert_eq!(
                pages.live_templates_value("selection_kind", cx).as_deref(),
                Some("template")
            );
            assert_eq!(
                pages.live_templates_value("selected_group", cx).as_deref(),
                Some("HTML/XML")
            );
            assert_eq!(
                pages.live_templates_value("selected_key", cx).as_deref(),
                Some("CD")
            );
            assert_eq!(
                pages.live_templates_value("expand_with", cx).as_deref(),
                Some("DEFAULT")
            );
            assert_eq!(
                pages
                    .live_templates_value("expand_with_label", cx)
                    .as_deref(),
                Some("默认(Tab)")
            );
            assert_eq!(
                pages.live_templates_value("context_label", cx).as_deref(),
                Some("无适用上下文")
            );
            assert_eq!(
                pages
                    .live_templates_input("abbreviation", cx)
                    .unwrap()
                    .read(cx)
                    .value()
                    .to_string(),
                "CD"
            );
            assert_eq!(
                pages
                    .live_templates_input("description", cx)
                    .unwrap()
                    .read(cx)
                    .value()
                    .to_string(),
                "使用 CDATA 部分包围"
            );
            assert_eq!(
                pages
                    .live_templates_text_input(cx)
                    .read(cx)
                    .value()
                    .to_string(),
                "<![CDATA[\n$SELECTION$\n]]>"
            );
        }

        // 点击组行 → 详情回到空态。
        window.click("settings-live-templates-row-0", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-live-templates-empty").is_some());
        assert_eq!(
            pages_entity
                .read(cx)
                .live_templates_value("selection_kind", cx)
                .as_deref(),
            Some("group")
        );

        // 顶部默认展开方式下拉：默认 Tab，选项顺序 Space/Tab/Enter/Custom，切换变脏后改回干净。
        window.click("settings-live-templates-default-expand", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-live-templates-default-expand-menu")
                .is_some()
        );
        for id in [
            "settings-live-templates-default-expand-option-space",
            "settings-live-templates-default-expand-option-tab",
            "settings-live-templates-default-expand-option-enter",
            "settings-live-templates-default-expand-option-custom",
        ] {
            assert!(window.try_find(id).is_some(), "缺少默认展开选项 {id}");
        }
        window.click("settings-live-templates-default-expand-option-space", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-live-templates-default-expand-menu")
                .is_none()
        );
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages
                    .live_templates_value("default_shortcut", cx)
                    .as_deref(),
                Some("SPACE")
            );
            assert_eq!(
                pages
                    .live_templates_value("default_shortcut_label", cx)
                    .as_deref(),
                Some("空格")
            );
            assert!(pages.live_templates_is_dirty(cx));
        }
        window.click("settings-live-templates-default-expand", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-default-expand-option-tab", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages
                    .live_templates_value("default_shortcut", cx)
                    .as_deref(),
                Some("TAB")
            );
            assert!(!pages.live_templates_is_dirty(cx));
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn live_templates_check_add_edit_remove_apply_discard_reopen_and_schema(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_live_templates_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).live_templates_groups(cx).len(), 5);

        // 展开 HTML/XML，组复选框级联全部子模板（On → 全部停用 → 再点恢复）。
        window.click("settings-live-templates-toggle-0", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-check-0", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.live_templates_row_check_state(0, cx), Some("off"));
            assert_eq!(pages.live_templates_row_check_state(1, cx), Some("off"));
            assert_eq!(pages.live_templates_row_check_state(2, cx), Some("off"));
            assert_eq!(
                pages
                    .live_templates_template_state("HTML/XML", "CD", cx)
                    .map(|(deactivated, _, _)| deactivated),
                Some(true)
            );
            assert!(pages.live_templates_is_dirty(cx));
        }
        window.click("settings-live-templates-check-0", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.live_templates_row_check_state(0, cx), Some("on"));
            assert_eq!(pages.live_templates_row_check_state(1, cx), Some("on"));
            assert!(!pages.live_templates_is_dirty(cx));
        }
        // 单个模板复选框只影响自身，取消后变脏，再勾回恢复干净。
        window.click("settings-live-templates-check-1", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.live_templates_row_check_state(0, cx), Some("partial"));
            assert_eq!(
                pages
                    .live_templates_template_state("HTML/XML", "CD", cx)
                    .map(|(deactivated, _, _)| deactivated),
                Some(true)
            );
            assert_eq!(
                pages
                    .live_templates_template_state("HTML/XML", "T", cx)
                    .map(|(deactivated, _, _)| deactivated),
                Some(false)
            );
            assert!(pages.live_templates_is_dirty(cx));
        }
        window.click("settings-live-templates-check-1", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).live_templates_is_dirty(cx));

        // 选中组后 + 菜单：显示「实时模板」「模板组…」，新增默认模板并选中聚焦缩写。
        window.click("settings-live-templates-row-0", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-add", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-live-templates-add-menu").is_some());
        assert!(
            window
                .try_find("settings-live-templates-add-template")
                .is_some()
        );
        assert!(window.try_find("settings-live-templates-add-group").is_some());
        window.click("settings-live-templates-add-template", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.live_templates_is_dirty(cx));
            assert_eq!(
                pages.live_templates_value("selected_group", cx).as_deref(),
                Some("HTML/XML")
            );
            assert_eq!(
                pages.live_templates_value("selected_key", cx).as_deref(),
                Some("<abbreviation>")
            );
            assert_eq!(
                pages
                    .live_templates_input("abbreviation", cx)
                    .unwrap()
                    .read(cx)
                    .value()
                    .to_string(),
                "<abbreviation>"
            );
        }

        // 空模板直接 Apply → LangBundle 空文本错误，页保持脏且不落盘。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(
            view_message(window),
            Some(
                "在 'HTML/XML' 组中找到了带有空文本的活动模板 '<abbreviation>'，此类活动模板没有意义"
                    .to_string()
            )
        );
        assert!(pages_entity.read(cx).live_templates_is_dirty(cx));
        assert_eq!(
            persisted_raw(cx),
            (None::<Value>, None::<Value>, None::<Value>)
        );

        // 空白缩写 → 空缩写错误（校验按组/模板顺序首个错误）。
        set_input(window, cx, &pages_entity, "abbreviation", "   ");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(
            view_message(window),
            Some(
                "在 'HTML/XML' 组中找到了带有空缩写的活动模板，不允许使用此类活动模板"
                    .to_string()
            )
        );
        assert!(pages_entity.read(cx).live_templates_is_dirty(cx));

        // 填入缩写/描述/模板文本（含 $NAME$），打开 Edit Variables 写回变量后 Apply 成功。
        set_input(window, cx, &pages_entity, "abbreviation", "greet");
        set_input(window, cx, &pages_entity, "description", " 问候 ");
        set_input(window, cx, &pages_entity, "text", "Hello $NAME$");
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.live_templates_selected(cx),
                Some((
                    "HTML/XML".to_string(),
                    "greet".to_string(),
                    "问候".to_string(),
                    "Hello $NAME$".to_string()
                ))
            );
            let rows = pages.live_templates_visible_rows(cx);
            assert!(rows.iter().any(|(_, label)| label == "greet (问候)"));
        }
        window.click("settings-live-templates-editor-edit-variables", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-live-templates-variables-dialog")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-live-templates-variable-row-0")
                .is_some()
        );
        set_input(
            window,
            cx,
            &pages_entity,
            "variable_expression_0",
            "user",
        );
        set_input(window, cx, &pages_entity, "variable_default_0", "world");
        window.render_frame(cx);
        window.click("settings-live-templates-variables-dialog-ok", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-live-templates-variables-dialog")
                .is_none()
        );
        assert_eq!(
            pages_entity.read(cx).live_templates_selected_variables(cx),
            vec![(
                "NAME".to_string(),
                "user".to_string(),
                "world".to_string(),
                true
            )]
        );

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).live_templates_is_dirty(cx));
        let greet_json = json!([{
            "group": "HTML/XML",
            "key": "greet",
            "text": "Hello $NAME$",
            "description": "问候",
            "shortcut": "DEFAULT",
            "to_reformat": false,
            "to_shorten_fq_names": true,
            "deactivated": false,
            "variables": [{
                "name": "NAME",
                "expression": "user",
                "default_value": "world",
                "always_stop_at": true
            }],
            "context": {}
        }]);
        assert_eq!(
            persisted_raw(cx),
            (None::<Value>, Some(greet_json.clone()), None::<Value>)
        );

        // 放弃草稿：修改描述后变脏，discard 恢复持久值（HTML/XML 仍 3 个模板：CD、T、greet）。
        set_input(window, cx, &pages_entity, "description", "改坏了");
        window.render_frame(cx);
        assert!(pages_entity.read(cx).live_templates_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("editor.live-templates", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.live_templates_is_dirty(cx));
            assert_eq!(pages.live_templates_group_direct_count("HTML/XML", cx), 3);
            assert!(window.try_find("settings-live-templates-empty").is_some());
        }

        // 顶部默认展开方式改 Space 并 Apply：只写 default_shortcut，持久化值可读回。
        window.click("settings-live-templates-default-expand", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-default-expand-option-space", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted_raw(cx),
            (
                Some(json!("SPACE")),
                Some(greet_json.clone()),
                None::<Value>
            )
        );

        // 删除默认模板 CD：restore 启用；Apply 写 deleted_defaults；选中移到下一个兄弟 greet。
        window.click("settings-live-templates-toggle-0", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-row-1", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .live_templates_value("selected_key", cx)
                .as_deref(),
            Some("CD")
        );
        window.click("settings-live-templates-remove", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.live_templates_is_dirty(cx));
            assert!(pages.live_templates_restore_enabled(cx));
            assert_eq!(
                pages.live_templates_value("selected_key", cx).as_deref(),
                Some("greet")
            );
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted_raw(cx),
            (
                Some(json!("SPACE")),
                Some(greet_json.clone()),
                Some(json!([{"group": "HTML/XML", "key": "CD"}]))
            )
        );

        // 还原已删除的默认模板：CD 恢复、deleted_defaults 清空，Apply 写回。
        window.click("settings-live-templates-restore", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.live_templates_is_dirty(cx));
            assert!(!pages.live_templates_restore_enabled(cx));
            assert_eq!(pages.live_templates_group_direct_count("HTML/XML", cx), 3);
        }
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            persisted_raw(cx),
            (
                Some(json!("SPACE")),
                Some(greet_json.clone()),
                Some(json!([]))
            )
        );

        // + 菜单「模板组…」：空名/重名校验 → 创建 Custom//Sub，并在该子组新增模板 cg。
        window.click("settings-live-templates-add", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-add-group", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-live-templates-group-dialog")
                .is_some()
        );
        window.click("settings-live-templates-group-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .live_templates_value("group_dialog_error", cx)
                .as_deref(),
            Some("组名称不能为空")
        );
        set_input(window, cx, &pages_entity, "group_name", "HTML/XML");
        window.render_frame(cx);
        window.click("settings-live-templates-group-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .live_templates_value("group_dialog_error", cx)
                .as_deref(),
            Some("已存在同名模板组")
        );
        set_input(window, cx, &pages_entity, "group_name", "Custom//Sub");
        window.render_frame(cx);
        window.click("settings-live-templates-group-dialog-ok", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(window.try_find("settings-live-templates-group-dialog").is_none());
            assert_eq!(
                pages.live_templates_groups(cx),
                strings(&[
                    "Custom",
                    "HTML/XML",
                    "Java",
                    "Shell Script",
                    "Zen HTML",
                    "Zen XSL"
                ])
            );
            assert_eq!(
                pages.live_templates_value("selected_group", cx).as_deref(),
                Some("Custom//Sub")
            );
        }
        window.click("settings-live-templates-add", cx);
        window.render_frame(cx);
        window.click("settings-live-templates-add-template", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .live_templates_value("selected_group", cx)
                .as_deref(),
            Some("Custom//Sub")
        );
        set_input(window, cx, &pages_entity, "abbreviation", "cg");
        set_input(window, cx, &pages_entity, "text", "echo ok");
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        let expected_user_templates = json!([
            {
                "group": "Custom//Sub",
                "key": "cg",
                "text": "echo ok",
                "description": "",
                "shortcut": "DEFAULT",
                "to_reformat": false,
                "to_shorten_fq_names": true,
                "deactivated": false,
                "variables": [],
                "context": {}
            },
            {
                "group": "HTML/XML",
                "key": "greet",
                "text": "Hello $NAME$",
                "description": "问候",
                "shortcut": "DEFAULT",
                "to_reformat": false,
                "to_shorten_fq_names": true,
                "deactivated": false,
                "variables": [{
                    "name": "NAME",
                    "expression": "user",
                    "default_value": "world",
                    "always_stop_at": true
                }],
                "context": {}
            }
        ]);
        assert_eq!(
            persisted_raw(cx),
            (
                Some(json!("SPACE")),
                Some(expected_user_templates.clone()),
                Some(json!([]))
            )
        );

        // schema 校验：枚举/类型/结构非法值一律拒绝。
        {
            let application = keyide_ui::api::host::host_application(cx).unwrap().clone();
            let service = application.settings_service();
            assert!(
                service
                    .set_raw(
                        KEY_DEFAULT_SHORTCUT,
                        SettingScope::Application,
                        json!("BAD")
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_DEFAULT_SHORTCUT,
                        SettingScope::Application,
                        json!("tab")
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_DEFAULT_SHORTCUT,
                        SettingScope::Application,
                        json!(5)
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_USER_TEMPLATES,
                        SettingScope::Application,
                        json!("not-array")
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_USER_TEMPLATES,
                        SettingScope::Application,
                        json!([{"group": 1, "key": "k", "text": "t"}])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_USER_TEMPLATES,
                        SettingScope::Application,
                        json!([{"group": "G", "key": "k", "text": "t", "shortcut": "BAD"}])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_USER_TEMPLATES,
                        SettingScope::Application,
                        json!([{
                            "group": "G",
                            "key": "k",
                            "text": "t",
                            "variables": [{"name": 1}]
                        }])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_USER_TEMPLATES,
                        SettingScope::Application,
                        json!([{
                            "group": "G",
                            "key": "k",
                            "text": "t",
                            "context": {"OTHER": "yes"}
                        }])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_USER_TEMPLATES,
                        SettingScope::Application,
                        json!([{
                            "group": "G",
                            "key": "k",
                            "text": "t",
                            "use_static_import": "yes"
                        }])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_DELETED_DEFAULTS,
                        SettingScope::Application,
                        json!([{"group": "G"}])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_DELETED_DEFAULTS,
                        SettingScope::Application,
                        json!([{"group": "G", "key": 2}])
                    )
                    .is_err()
            );
            assert!(
                service
                    .set_raw(
                        KEY_DELETED_DEFAULTS,
                        SettingScope::Application,
                        json!([5])
                    )
                    .is_err()
            );
        }
        assert_eq!(
            persisted_raw(cx),
            (
                Some(json!("SPACE")),
                Some(expected_user_templates),
                Some(json!([]))
            )
        );
    })
    .unwrap();

    // 重开窗口读回持久化：默认展开 Space、Custom//Sub/cg、HTML/XML 含恢复后的 CD 与 greet。
    let (handle2, _view2, pages2) = add_live_templates_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            assert!(!pages.live_templates_is_dirty(cx));
            assert_eq!(
                pages
                    .live_templates_value("default_shortcut", cx)
                    .as_deref(),
                Some("SPACE")
            );
            assert_eq!(
                pages.live_templates_groups(cx),
                strings(&[
                    "Custom",
                    "HTML/XML",
                    "Java",
                    "Shell Script",
                    "Zen HTML",
                    "Zen XSL"
                ])
            );
            assert_eq!(pages.live_templates_row_count(cx), 6);
            assert_eq!(
                pages
                    .live_templates_template_state("Custom//Sub", "cg", cx)
                    .map(|(deactivated, text, _)| (deactivated, text)),
                Some((false, "echo ok".to_string()))
            );
            assert_eq!(
                pages
                    .live_templates_template_state("HTML/XML", "CD", cx)
                    .map(|(deactivated, _, _)| deactivated),
                Some(false)
            );
            assert_eq!(pages.live_templates_group_direct_count("HTML/XML", cx), 3);
        }
        // 展开 Custom → Sub → cg。
        window.click("settings-live-templates-toggle-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages2.read(cx).live_templates_row_text(1, cx).as_deref(),
            Some("Sub")
        );
        window.click("settings-live-templates-toggle-1", cx);
        window.render_frame(cx);
        assert_eq!(
            pages2.read(cx).live_templates_row_text(2, cx).as_deref(),
            Some("cg")
        );
        window.click("settings-live-templates-row-2", cx);
        window.render_frame(cx);
        assert_eq!(
            pages2
                .read(cx)
                .live_templates_value("selected_key", cx)
                .as_deref(),
            Some("cg")
        );
        // 展开 HTML/XML：CD、greet、T 三行（CD 已还原、greet 描述保留）。
        window.click("settings-live-templates-toggle-3", cx);
        window.render_frame(cx);
        {
            let pages = pages2.read(cx);
            let rows = pages.live_templates_visible_rows(cx);
            let labels: Vec<String> = rows.into_iter().map(|(_, label)| label).collect();
            assert!(labels.contains(&"CD (使用 CDATA 部分包围)".to_string()));
            assert!(labels.contains(&"greet (问候)".to_string()));
            assert!(labels.contains(&"T (使用 <tag></tag> 包围)".to_string()));
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn live_templates_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/editor.live-templates.png`（884×692，页面原点 272,85）。
    let (handle, view, _pages) = open_live_templates_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("editor.live-templates")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-live-templates-page")
            .expect("实时模板页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |id: &str| rel_bounds(window, ox, oy, id);

        // 顶部默认展开方式 label + combo、树盒、工具栏及 4 个 24×24 槽位。
        assert_eq!(
            rel("settings-live-templates-default-expand-label"),
            (0., 14., 131., 16.)
        );
        assert_eq!(
            rel("settings-live-templates-default-expand"),
            (138., 6., 100., 28.)
        );
        assert_eq!(rel("settings-live-templates-box"), (0., 40., 596., 254.));
        assert_eq!(rel("settings-live-templates-toolbar"), (1., 41., 594., 25.));
        assert_eq!(rel("settings-live-templates-add"), (2., 41., 24., 24.));
        assert_eq!(rel("settings-live-templates-remove"), (28., 41., 24., 24.));
        assert_eq!(
            rel("settings-live-templates-duplicate"),
            (54., 41., 24., 24.)
        );
        assert_eq!(rel("settings-live-templates-restore"), (80., 41., 24., 24.));
        assert_eq!(rel("settings-live-templates-tree"), (1., 66., 594., 227.));

        // 5 行默认组：行高 24、步进 24；复选框 (36,74+24i,16,16)、箭头 (18,78+24i,6,8)、组名 x=58。
        for index in 0..5 {
            let row_y = 70. + 24. * index as f32;
            assert_eq!(
                rel_bounds(
                    window,
                    ox,
                    oy,
                    &format!("settings-live-templates-row-{index}")
                ),
                (1., row_y, 594., 24.)
            );
            assert_eq!(
                rel_bounds(
                    window,
                    ox,
                    oy,
                    &format!("settings-live-templates-check-{index}")
                ),
                (36., row_y + 4., 16., 16.)
            );
            assert_eq!(
                rel_bounds(
                    window,
                    ox,
                    oy,
                    &format!("settings-live-templates-toggle-{index}")
                ),
                (18., row_y + 8., 6., 8.)
            );
            let label = rel_bounds(
                window,
                ox,
                oy,
                &format!("settings-live-templates-label-{index}"),
            );
            assert_eq!((label.0, label.1, label.3), (58., row_y, 24.));
        }

        // 7px splitter、详情组件 (0,301,596,239) 与顶部 10px 空边的居中空态文本。
        assert_eq!(
            rel("settings-live-templates-splitter"),
            (0., 294., 596., 7.)
        );
        assert_eq!(
            rel("settings-live-templates-details"),
            (0., 301., 596., 239.)
        );
        assert_eq!(
            rel("settings-live-templates-details-content"),
            (0., 311., 596., 229.)
        );
        let empty = rel("settings-live-templates-empty");
        assert_eq!(empty.3, 16.);
        assert!((empty.0 + empty.2 / 2. - 298.).abs() <= 1.0);
        assert!((empty.1 + empty.3 / 2. - 425.5).abs() <= 1.0);
    })
    .unwrap();
}
