//! `backup-sync` 设置页（默认未登录态）行为与几何测试。
//!
//! 对照规格 `.scratch/specs/backup-sync.md` 与参考图
//! `.scratch/idea-ref/settings/idea-settings-backup.png`（884×692，页面原点 (272,85)、
//! 页面 596×540，说明行相对 `(0,1,596,17)`，登录按钮相对 `(0,29,207,28)`）。

use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_product_idea::settings_pages::IdeaSettingsPagesController;
use keyide_ui::api::settings::ui::SettingsView;

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn add_backup_sync_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_product_idea::settings_pages::IdeaSettingsPages>,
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
        view.update(cx, |view, cx| view.select_page("backup-sync", true, cx));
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

fn open_backup_sync_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    tag: &str,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_product_idea::settings_pages::IdeaSettingsPages>,
) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-backup-sync-{}-{tag}",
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
    add_backup_sync_window(cx, width, height)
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

#[gpui_kit::test]
fn backup_sync_page_default_state_info_and_login_button_unwired(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_backup_sync_window(cx, 1040., 800., "behavior");
    let controller = view.read_with(cx, |view, _| view.pages_controller());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-backup-sync-page").is_some());
        assert_eq!(
            window.find("settings-title").label(),
            Some("Backup and Sync")
        );
        assert_eq!(
            window.find("settings-backup-sync-info").label(),
            Some("同步 UI、代码和系统设置、按键映射、插件和工具。")
        );
        assert_eq!(
            window.find("settings-backup-sync-login").label(),
            Some("使用 JetBrains Account 登录…")
        );

        // 旧通用页、假 Bool 选项与通用页「恢复已保存的值」按钮均不存在。
        for id in [
            "settings-generic-page-backup-sync",
            "settings-generic-reset-backup-sync",
            "settings-generic-backup-sync-bool-config_button_enable",
            "settings-generic-backup-sync-bool-enable_sync_choose_data_provider_login_button",
        ] {
            assert!(window.try_find(id).is_none(), "不应存在通用页元素 {id}");
        }
        assert!(window.try_find_by_label("恢复已保存的值").is_none());

        // 默认未登录态：无脏、无待应用更新、不注册持久化 key、无输入框组件。
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.backup_sync_login_clicked());
            assert!(!pages.backup_sync_dirty(cx));
            assert_eq!(pages.backup_sync_validate(cx), Ok(()));
            assert!(pages.backup_sync_updates(cx).is_empty());
        }
        assert!(!controller.borrow().is_dirty(cx));
        assert!(!controller.borrow().page_dirty("backup-sync", cx));
        assert!(window.try_find("settings-message").is_none());

        // 点击登录按钮：只记录未接线点击并显示可见提示，不写配置/不改变脏态/不出现假登录后控件。
        window.click("settings-backup-sync-login", cx);
        window.render_frame(cx);
        {
            let pages = pages_entity.read(cx);
            assert!(pages.backup_sync_login_clicked());
            assert!(!pages.backup_sync_dirty(cx));
            assert_eq!(pages.backup_sync_validate(cx), Ok(()));
            assert!(pages.backup_sync_updates(cx).is_empty());
        }
        assert!(!controller.borrow().is_dirty(cx));
        assert_eq!(
            view_message(window),
            Some("Backup and Sync 登录未接线".to_string())
        );
        assert!(window.try_find("settings-backup-sync-login").is_some());
        assert!(window.try_find_by_label("启用 Backup and Sync:").is_none());
        assert!(window.try_find_by_label("登录…").is_none());
        assert!(window.try_find_by_label("配置要同步的内容:").is_none());
        assert!(window.try_find_by_label("在以下范围内同步设置:").is_none());

        // 未脏时点击应用不写入任何 backup-sync 假 key。
        window.click("settings-apply", cx);
        window.render_frame(cx);
        {
            let application = keyide_ui::api::host::host_application(cx).expect("应用");
            let settings = application.settings_service();
            assert!(
                settings
                    .get_raw("idea.settings.backup-sync.config_button_enable")
                    .is_err()
            );
            assert!(
                settings
                    .get_raw(
                        "idea.settings.backup-sync.enable_sync_choose_data_provider_login_button"
                    )
                    .is_err()
            );
            assert!(
                settings
                    .registered_settings()
                    .iter()
                    .all(|meta| !meta.key.starts_with("idea.settings.backup-sync"))
            );
        }

        // 放弃重载清除登录点击标记，页面仍为默认未登录态。
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("backup-sync", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
        assert!(!pages_entity.read(cx).backup_sync_login_clicked());
        assert!(window.try_find("settings-backup-sync-login").is_some());
    })
    .unwrap();

    // 重新打开窗口仍为默认未登录态（无持久化状态泄漏）。
    let (handle2, _view2, pages2) = add_backup_sync_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-backup-sync-page").is_some());
        assert!(window.try_find("settings-backup-sync-login").is_some());
        assert!(!pages2.read(cx).backup_sync_login_clicked());
        assert!(!pages2.read(cx).backup_sync_dirty(cx));
        assert!(window.try_find("settings-message").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn backup_sync_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/idea-settings-backup.png`（884×692，页面原点 272,85）。
    let (handle, view, _pages) = open_backup_sync_window(cx, 884., 692., "geometry");
    assert_eq!(
        view.read_with(cx, |view, _| {
            view.pages_controller()
                .borrow()
                .page_content_width("backup-sync")
        }),
        None
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-backup-sync-page")
            .expect("Backup and Sync 页")
            .bounds();
        let (ox, oy) = (f32::from(page.origin.x), f32::from(page.origin.y));
        assert_eq!((ox, oy), (272., 85.));
        assert_eq!(
            (f32::from(page.size.width), f32::from(page.size.height)),
            (596., 540.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-backup-sync-info"),
            (0., 1., 596., 17.)
        );
        assert_eq!(
            rel_bounds(window, ox, oy, "settings-backup-sync-login"),
            (0., 29., 207., 28.)
        );
        assert!(window.try_find_by_label("恢复已保存的值").is_none());
    })
    .unwrap();
}
