use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::serde_json::json;
use keyide_ui::api::settings::pages::SettingsPagesHostController;
use keyide_ui::api::settings::ui::SettingsView;

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_quick_lists_window(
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
        view.update(cx, |view, cx| view.select_page("quick-lists", true, cx));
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

fn open_quick_lists_window(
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
        "keyide-settings-quick-lists-{}-{tag}",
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
    add_quick_lists_window(cx, width, height)
}

fn view_message(window: &gpui_kit::Window) -> Option<String> {
    window
        .find("settings-message")
        .label()
        .map(|label| label.to_string())
}

fn quick_lists_persisted(cx: &mut gpui_kit::App) -> keyide_platform::serde_json::Value {
    let application = keyide_ui::api::host::host_application(cx).unwrap().clone();
    application
        .settings_service()
        .get_raw("idea.settings.quick-lists.lists")
        .unwrap_or(json!([]))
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

#[gpui_kit::test]
fn quick_lists_page_add_edit_actions_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_quick_lists_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-quick-lists-page").is_some());
        for id in [
            "settings-quick-lists-panel",
            "settings-quick-lists-toolbar",
            "settings-quick-lists-add",
            "settings-quick-lists-remove",
            "settings-quick-lists-empty",
            "settings-quick-lists-right",
            "settings-quick-lists-description-empty",
            "settings-quick-lists-description-text",
        ] {
            assert!(window.try_find(id).is_some(), "缺少快速列表页控件 {id}");
        }
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.quick_lists_len(cx), 0);
            assert_eq!(pages.quick_lists_selected(cx), None);
            assert!(!pages.quick_lists_is_dirty(cx));
            assert!(!pages.quick_lists_dialog_open(cx));
        }

        // 空态点击禁用的移除按钮不产生条目。
        window.click("settings-quick-lists-remove", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).quick_lists_len(cx), 0);

        // + 添加空条目并自动选中，右侧显示显示名称/描述与动作盒。
        window.click("settings-quick-lists-add", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(pages.quick_lists_len(cx), 1);
            assert_eq!(pages.quick_lists_selected(cx), Some(0));
            assert_eq!(
                pages.quick_lists_item(0, cx),
                Some((String::new(), String::new(), Vec::new()))
            );
            assert!(pages.quick_lists_is_dirty(cx));
        }
        for id in [
            "settings-quick-lists-item-0",
            "settings-quick-lists-name-label",
            "settings-quick-lists-description-label",
            "settings-quick-lists-name",
            "settings-quick-lists-description",
            "settings-quick-lists-actions-box",
            "settings-quick-lists-add-actions",
            "settings-quick-lists-add-separator",
            "settings-quick-lists-remove-action",
            "settings-quick-lists-move-action-up",
            "settings-quick-lists-move-action-down",
            "settings-quick-lists-empty-actions",
        ] {
            assert!(window.try_find(id).is_some(), "缺少条目编辑控件 {id}");
        }

        // 名称与描述实时同步到草稿。
        let name_input = pages_entity
            .read(cx)
            .quick_lists_input("name", cx)
            .expect("名称输入");
        name_input.update(cx, |input, cx| input.set_value("我的列表", window, cx));
        window.render_frame(cx);
        let description_input = pages_entity
            .read(cx)
            .quick_lists_input("description", cx)
            .expect("描述输入");
        description_input.update(cx, |input, cx| input.set_value("常用操作", window, cx));
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).quick_lists_item(0, cx),
            Some(("我的列表".to_string(), "常用操作".to_string(), Vec::new()))
        );

        // 添加分隔符。
        window.click("settings-quick-lists-add-separator", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.quick_lists_item(0, cx).unwrap().2,
                vec!["QuickList.$Separator$".to_string()]
            );
            assert_eq!(pages.quick_lists_selected_action(cx), Some(0));
        }
        assert!(window.try_find("settings-quick-lists-action-0").is_some());

        // 打开「将操作添加到快速列表」弹层，搜索并勾选真实动作「复制(C)」，确认追加。
        window.click("settings-quick-lists-add-actions", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).quick_lists_dialog_open(cx));
        for id in [
            "settings-quick-lists-dialog",
            "settings-quick-lists-dialog-search",
            "settings-quick-lists-dialog-list",
            "settings-quick-lists-dialog-cancel",
            "settings-quick-lists-dialog-ok",
        ] {
            assert!(window.try_find(id).is_some(), "缺少动作选择弹层 {id}");
        }
        let search_input = pages_entity
            .read(cx)
            .quick_lists_input("dialog_search", cx)
            .expect("弹层搜索框");
        search_input.update(cx, |input, cx| input.set_value("复制", window, cx));
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-quick-lists-dialog-action-copy")
                .is_some()
        );
        window.click("settings-quick-lists-dialog-action-copy", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).quick_lists_dialog_selected(cx), 1);
        window.click("settings-quick-lists-dialog-ok", cx);
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).quick_lists_dialog_open(cx));
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.quick_lists_item(0, cx).unwrap().2,
                vec!["QuickList.$Separator$".to_string(), "$Copy".to_string()]
            );
            assert_eq!(pages.quick_lists_selected_action(cx), Some(1));
        }
        assert!(window.try_find("settings-quick-lists-action-1").is_some());

        // 再次添加同一动作会去重（分隔符以外的动作不可重复）。
        window.click("settings-quick-lists-add-actions", cx);
        window.render_frame(cx);
        let search_input = pages_entity
            .read(cx)
            .quick_lists_input("dialog_search", cx)
            .expect("弹层搜索框");
        search_input.update(cx, |input, cx| input.set_value("复制", window, cx));
        window.render_frame(cx);
        window.click("settings-quick-lists-dialog-action-copy", cx);
        window.render_frame(cx);
        window.click("settings-quick-lists-dialog-ok", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).quick_lists_item(0, cx).unwrap().2,
            vec!["QuickList.$Separator$".to_string(), "$Copy".to_string()]
        );

        // 上移/下移所选动作，再选中并移除分隔符。
        window.click("settings-quick-lists-move-action-up", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert_eq!(
                pages.quick_lists_item(0, cx).unwrap().2,
                vec!["$Copy".to_string(), "QuickList.$Separator$".to_string()]
            );
            assert_eq!(pages.quick_lists_selected_action(cx), Some(0));
        }
        window.click("settings-quick-lists-move-action-down", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).quick_lists_item(0, cx).unwrap().2,
            vec!["QuickList.$Separator$".to_string(), "$Copy".to_string()]
        );
        assert_eq!(
            pages_entity.read(cx).quick_lists_selected_action(cx),
            Some(1)
        );
        window.click("settings-quick-lists-action-0", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).quick_lists_selected_action(cx),
            Some(0)
        );
        window.click("settings-quick-lists-remove-action", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).quick_lists_item(0, cx).unwrap().2,
            vec!["$Copy".to_string()]
        );

        // 第二个条目：仅填描述不填名称 → Apply 报 IDEA ensureNonEmptyNames 错误。
        window.click("settings-quick-lists-add", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).quick_lists_len(cx), 2);
        assert_eq!(pages_entity.read(cx).quick_lists_selected(cx), Some(1));
        let name_input = pages_entity
            .read(cx)
            .quick_lists_input("name", cx)
            .expect("名称输入");
        let description_input = pages_entity
            .read(cx)
            .quick_lists_input("description", cx)
            .expect("描述输入");
        description_input.update(cx, |input, cx| input.set_value("没有名称", window, cx));
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(
            view_message(window),
            Some("快速列表应具有非空名称".to_string())
        );
        assert!(pages_entity.read(cx).quick_lists_is_dirty(cx));
        assert_eq!(pages_entity.read(cx).quick_lists_len(cx), 2);
        assert_eq!(quick_lists_persisted(cx), json!([]));

        // 补上名称后 Apply 成功，持久化两条（字段去除首尾空白）。
        name_input.update(cx, |input, cx| input.set_value("  第二个  ", window, cx));
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert!(!pages_entity.read(cx).quick_lists_is_dirty(cx));
        assert_eq!(
            quick_lists_persisted(cx),
            json!([
                {
                    "name": "我的列表",
                    "description": "常用操作",
                    "actions": ["$Copy"]
                },
                {
                    "name": "第二个",
                    "description": "没有名称",
                    "actions": []
                }
            ])
        );

        // 放弃草稿恢复已保存值（第一条自动选中）。
        name_input.update(cx, |input, cx| input.set_value("改坏了", window, cx));
        window.render_frame(cx);
        assert!(pages_entity.read(cx).quick_lists_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("quick-lists", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.quick_lists_is_dirty(cx));
            assert_eq!(pages.quick_lists_len(cx), 2);
            assert_eq!(pages.quick_lists_selected(cx), Some(0));
            assert_eq!(
                pages
                    .quick_lists_input("name", cx)
                    .unwrap()
                    .read(cx)
                    .value(),
                "我的列表"
            );
            assert_eq!(
                pages
                    .quick_lists_input("description", cx)
                    .unwrap()
                    .read(cx)
                    .value(),
                "常用操作"
            );
        }
    })
    .unwrap();

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_quick_lists_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        let pages = pages2.read(cx);
        assert_eq!(pages.quick_lists_len(cx), 2);
        assert_eq!(pages.quick_lists_selected(cx), Some(0));
        assert!(!pages.quick_lists_is_dirty(cx));
        assert_eq!(
            pages.quick_lists_item(0, cx),
            Some((
                "我的列表".to_string(),
                "常用操作".to_string(),
                vec!["$Copy".to_string()]
            ))
        );
        assert_eq!(
            pages.quick_lists_item(1, cx),
            Some(("第二个".to_string(), "没有名称".to_string(), Vec::new()))
        );
        assert_eq!(
            pages
                .quick_lists_input("name", cx)
                .unwrap()
                .read(cx)
                .value(),
            "我的列表"
        );
        assert!(window.try_find("settings-quick-lists-action-0").is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn quick_lists_empty_item_removed_validation_and_remove_persist(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_quick_lists_window(cx, 1040., 800., "empty-item");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // 连续点击 +：末尾已是空条目时只选中它，不重复添加（ListModelEditor 语义）。
        window.click("settings-quick-lists-add", cx);
        window.render_frame(cx);
        window.click("settings-quick-lists-add", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).quick_lists_len(cx), 1);
        assert_eq!(pages_entity.read(cx).quick_lists_selected(cx), Some(0));

        // 空名称 + 分隔符动作 → 校验失败。
        window.click("settings-quick-lists-add-separator", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(
            view_message(window),
            Some("快速列表应具有非空名称".to_string())
        );
        assert!(pages_entity.read(cx).quick_lists_is_dirty(cx));

        // 移除动作后条目完全空白，Apply 静默丢弃空条目并成功。
        window.click("settings-quick-lists-remove-action", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        let pages = pages_entity.read(cx);
        assert_eq!(pages.quick_lists_len(cx), 0);
        assert_eq!(pages.quick_lists_selected(cx), None);
        assert!(!pages.quick_lists_is_dirty(cx));
        assert!(window.try_find("settings-quick-lists-empty").is_some());
        assert!(
            window
                .try_find("settings-quick-lists-description-empty")
                .is_some()
        );
        assert_eq!(quick_lists_persisted(cx), json!([]));

        // 首尾空白名称/描述在 Apply 时裁剪并持久化，discard 后输入框恢复裁剪值。
        window.click("settings-quick-lists-add", cx);
        window.render_frame(cx);
        let name_input = pages_entity
            .read(cx)
            .quick_lists_input("name", cx)
            .expect("名称输入");
        let description_input = pages_entity
            .read(cx)
            .quick_lists_input("description", cx)
            .expect("描述输入");
        name_input.update(cx, |input, cx| input.set_value("  名称  ", window, cx));
        description_input.update(cx, |input, cx| input.set_value("  描述  ", window, cx));
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(
            quick_lists_persisted(cx),
            json!([{
                "name": "名称",
                "description": "描述",
                "actions": []
            }])
        );
        assert!(!pages_entity.read(cx).quick_lists_is_dirty(cx));

        // 放弃/重载后输入框恢复为已持久化的裁剪值。
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("quick-lists", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).quick_lists_item(0, cx),
            Some(("名称".to_string(), "描述".to_string(), Vec::new()))
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .quick_lists_input("name", cx)
                .unwrap()
                .read(cx)
                .value(),
            "名称"
        );

        // 移除唯一条目并 Apply 持久化空列表。
        window.click("settings-quick-lists-remove", cx);
        window.render_frame(cx);
        assert_eq!(pages_entity.read(cx).quick_lists_len(cx), 0);
        assert_eq!(pages_entity.read(cx).quick_lists_selected(cx), None);
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view_message(window), Some("设置已应用".to_string()));
        assert_eq!(quick_lists_persisted(cx), json!([]));
    })
    .unwrap();
}

#[gpui_kit::test]
fn quick_lists_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/quick-lists.png`（884×692，页面原点 272,85）与实时
    // IDEA 添加条目后的表单布局（30% 左栏、7px 分隔、右侧 87px 标签列、412×454 动作盒）。
    let (handle, view, _pages) = open_quick_lists_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("quick-lists")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-quick-lists-page")
            .expect("快速列表页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        let rel = |id: &'static str| rel_bounds(window, ox, oy, id);
        // 空态：左侧 177×540 边框盒（工具栏 25 + 列表区）、右侧空态描述区。
        assert_eq!(rel("settings-quick-lists-panel"), (0., 0., 177., 540.));
        assert_eq!(rel("settings-quick-lists-toolbar"), (1., 1., 175., 25.));
        assert_eq!(rel("settings-quick-lists-add"), (2., 1., 24., 24.));
        assert_eq!(rel("settings-quick-lists-remove"), (28., 1., 24., 24.));
        let empty = rel("settings-quick-lists-empty");
        assert_eq!((empty.1, empty.3), (193., 16.));
        assert!((empty.0 + empty.2 / 2. - 88.5).abs() <= 1.0);
        assert_eq!(rel("settings-quick-lists-right"), (184., 0., 412., 540.));
        assert_eq!(
            rel("settings-quick-lists-description-empty"),
            (184., 0., 412., 540.)
        );
        let desc = rel("settings-quick-lists-description-text");
        assert_eq!((desc.0, desc.2), (210., 362.));
        assert!((desc.1 + desc.3 / 2. - 270.).abs() <= 0.5);

        // 条目编辑态：列表行、标签/输入框、动作盒与 5 个工具栏按钮。
        window.click("settings-quick-lists-add", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-item-0"),
            (9., 30., 159., 24.)
        );
        let name_label = rel_bounds(window, ox, oy, "settings-quick-lists-name-label");
        assert_eq!((name_label.0, name_label.1, name_label.3), (185., 6., 28.));
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-description-label").1,
            46.
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-name"),
            (271., 6., 325., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-description"),
            (271., 46., 325., 28.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-actions-box"),
            (184., 86., 412., 454.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-add-actions"),
            (186., 87., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-add-separator"),
            (212., 87., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-remove-action"),
            (238., 87., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-move-action-up"),
            (264., 87., 24., 24.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-move-action-down"),
            (290., 87., 24., 24.)
        );
        let empty_actions = rel_bounds(window, ox, oy, "settings-quick-lists-empty-actions");
        assert_eq!(
            (
                empty_actions.0,
                empty_actions.1,
                empty_actions.2,
                empty_actions.3
            ),
            (185., 249., 410., 16.)
        );

        // 添加分隔符后首行动作行从动作盒内边距开始。
        window.click("settings-quick-lists-add-separator", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-action-0"),
            (193., 116., 394., 24.)
        );

        // 打开添加操作弹层：420×448 覆盖层居中偏上。
        window.click("settings-quick-lists-add-actions", cx);
        window.render_frame(cx);
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-quick-lists-dialog"),
            (88., 36., 420., 448.)
        );
    })
    .unwrap();
}
