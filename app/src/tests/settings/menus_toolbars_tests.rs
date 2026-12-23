use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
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

fn add_window(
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
        view.update(cx, |view, cx| view.select_page("menus-toolbars", true, cx));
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

fn open_window(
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
        "keyide-settings-menus-{}-{tag}",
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
    add_window(cx, width, height)
}

#[gpui_kit::test]
fn menus_toolbars_page_tree_customize_apply_persist_and_restore(cx: &mut TestAppContext) {
    let (handle, _view, pages) = open_window(cx, 1040., 900., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-menus-toolbars-page").is_some());
        for id in [
            "settings-menus-toolbars-add",
            "settings-menus-toolbars-edit",
            "settings-menus-toolbars-up",
            "settings-menus-toolbars-down",
            "settings-menus-toolbars-delete",
            "settings-menus-toolbars-restore",
            "settings-menus-toolbars-search",
            "settings-menus-toolbars-row-g:主菜单",
            "settings-menus-toolbars-row-g:主工具栏",
            "settings-menus-toolbars-row-g:VCS 操作弹出菜单",
        ] {
            assert!(window.try_find(id).is_some(), "缺少菜单/工具栏页控件 {id}");
        }
        // 默认选中 Main Menu（主菜单），无自定义项/隐藏组。
        assert_eq!(
            pages.read_with(cx, |pages, cx| pages
                .menus_toolbars_value("selected", cx)
                .unwrap_or_default()),
            vec!["g:主菜单".to_string()]
        );
        assert!(!pages.read(cx).menus_toolbars_is_dirty(cx));
        assert!(
            pages
                .read(cx)
                .menus_toolbars_value("custom", cx)
                .unwrap_or_default()
                .is_empty()
        );

        // 展开主菜单 -> 出现 12 个顶级菜单子项。
        window.click("settings-menus-toolbars-toggle-0", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-menus-toolbars-row-c:主菜单:文件")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-menus-toolbars-row-c:主菜单:帮助")
                .is_some()
        );
        // 收起主菜单，保持后续行在默认视口内可见。
        window.click("settings-menus-toolbars-toggle-0", cx);
        window.render_frame(cx);

        // 选择主工具栏 → Add... 对话框添加“全部保存”和“设置”。
        window.click("settings-menus-toolbars-row-g:主工具栏", cx);
        window.render_frame(cx);
        window.click("settings-menus-toolbars-add", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-menus-toolbars-add-dialog")
                .is_some()
        );
        window.click("settings-menus-toolbars-add-option-1", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-menus-toolbars-add-dialog")
                .is_none()
        );
        window.click("settings-menus-toolbars-add", cx);
        window.render_frame(cx);
        window.click("settings-menus-toolbars-add-option-2", cx);
        window.render_frame(cx);
        let custom = pages.read_with(cx, |pages, cx| {
            pages.menus_toolbars_value("custom", cx).unwrap_or_default()
        });
        assert_eq!(custom.len(), 2);
        assert_eq!(custom[0], "主工具栏\u{1f}全部保存");
        assert_eq!(custom[1], "主工具栏\u{1f}设置");
        // 选中第二个自定义项：编辑 -> 改名。
        assert!(window.try_find("settings-menus-toolbars-row-u:1").is_some());
        window.click("settings-menus-toolbars-edit", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-menus-toolbars-edit-dialog")
                .is_some()
        );
        let input: gpui_kit::Entity<InputState> =
            pages.read_with(cx, |pages, cx| pages.menus_edit_input(cx));
        input.update(cx, |input, cx| {
            input.set_value("运行全部", window, cx);
        });
        window.render_frame(cx);
        window.click("settings-menus-toolbars-edit-save", cx);
        window.render_frame(cx);
        assert_eq!(
            pages.read_with(cx, |pages, cx| pages
                .menus_toolbars_value("custom", cx)
                .unwrap_or_default())[1],
            "主工具栏\u{1f}运行全部"
        );
        // 上移自定义项 -> 索引变为 0。
        window.click("settings-menus-toolbars-up", cx);
        window.render_frame(cx);
        assert_eq!(
            pages.read_with(cx, |pages, cx| pages
                .menus_toolbars_value("custom", cx)
                .unwrap_or_default())[0],
            "主工具栏\u{1f}运行全部"
        );
        // 删除选中自定义项。
        window.click("settings-menus-toolbars-delete", cx);
        window.render_frame(cx);
        assert_eq!(
            pages
                .read_with(cx, |pages, cx| pages
                    .menus_toolbars_value("custom", cx)
                    .unwrap_or_default())
                .len(),
            1
        );
        // 删除内置组“编辑器标签页弹出菜单”→ 隐藏；恢复所有默认设置还原。
        window.click("settings-menus-toolbars-row-g:编辑器标签页弹出菜单", cx);
        window.render_frame(cx);
        window.click("settings-menus-toolbars-delete", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-menus-toolbars-row-g:编辑器标签页弹出菜单")
                .is_none()
        );
        window.click("settings-menus-toolbars-restore", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-menus-toolbars-restore-menu")
                .is_some()
        );
        window.click("settings-menus-toolbars-restore-all", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-menus-toolbars-row-g:编辑器标签页弹出菜单")
                .is_some()
        );
        assert!(
            pages
                .read_with(cx, |pages, cx| pages
                    .menus_toolbars_value("custom", cx)
                    .unwrap_or_default())
                .is_empty()
        );

        // 再次添加自定义项 + 隐藏一个组，Apply 持久化。
        window.click("settings-menus-toolbars-row-g:主工具栏", cx);
        window.render_frame(cx);
        window.click("settings-menus-toolbars-add", cx);
        window.render_frame(cx);
        window.click("settings-menus-toolbars-add-option-7", cx);
        window.render_frame(cx);
        window.click("settings-menus-toolbars-row-g:主菜单", cx);
        window.render_frame(cx);
        window.click("settings-menus-toolbars-delete", cx);
        window.render_frame(cx);
        // 搜索过滤：输入 “VCS” 只剩包含 VCS 的行。
        let search = pages.read_with(cx, |pages, cx| pages.menus_search_input(cx));
        search.update(cx, |input, cx| {
            input.set_value("VCS", window, cx);
        });
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-menus-toolbars-row-g:主工具栏")
                .is_none()
        );
        assert!(
            window
                .try_find("settings-menus-toolbars-row-g:VCS 本地更改工具栏")
                .is_some()
        );
        search.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| assert!(!pages.read(cx).menus_toolbars_is_dirty(cx)));
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    let hidden = settings
        .get_raw("idea.settings.menus-toolbars.hidden_groups")
        .unwrap();
    assert!(hidden.to_string().contains("主菜单"));
    let custom = settings
        .get_raw("idea.settings.menus-toolbars.custom_entries")
        .unwrap();
    assert!(custom.to_string().contains("终端"));

    // 放弃草稿恢复已保存值；重开窗口读回持久化。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-menus-toolbars-restore", cx);
        window.render_frame(cx);
        window.click("settings-menus-toolbars-restore-all", cx);
        window.render_frame(cx);
        assert!(pages.read(cx).menus_toolbars_is_dirty(cx));
        _view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("menus-toolbars", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages.read(cx).menus_toolbars_is_dirty(cx));
        assert_eq!(
            pages
                .read(cx)
                .menus_toolbars_value("hidden", cx)
                .unwrap_or_default(),
            vec!["主菜单".to_string()]
        );
    });
    let (handle2, _view2, pages2) = add_window(cx, 1040., 700.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        pages2.read_with(cx, |pages, cx| pages
            .menus_toolbars_value("custom", cx)
            .unwrap_or_default()),
        vec!["主工具栏\u{1f}终端".to_string()]
    );
}

#[gpui_kit::test]
fn menus_toolbars_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/menus-toolbars.png`（客户区 884×692）实测坐标。
    let (handle, _view, _pages) = open_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-menus-toolbars-page")
            .expect("菜单与工具栏页")
            .bounds();
        let rel = |id: &'static str| {
            let b = window
                .try_find(id)
                .unwrap_or_else(|| panic!("缺少 {id}"))
                .bounds();
            (
                f32::from(b.origin.x - page.origin.x),
                f32::from(b.origin.y - page.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        };
        assert_eq!(f32::from(page.size.width), 596.0);
        // 页面原点 (272,85)：Add (275,88) 72×28、搜索框 (571,88) 294×28。
        assert_eq!(rel("settings-menus-toolbars-add"), (3., 3., 72., 28.));
        assert_eq!(
            rel("settings-menus-toolbars-search-box"),
            (299., 3., 294., 28.)
        );
        // 列表框 (272,124) 596×501；主菜单选中行 (285,129) 570×24。
        assert_eq!(
            rel("settings-menus-toolbars-list-box"),
            (0., 39., 596., 501.)
        );
        assert_eq!(
            rel("settings-menus-toolbars-row-g:主菜单"),
            (13., 44., 570., 24.)
        );
    })
    .unwrap();
}
