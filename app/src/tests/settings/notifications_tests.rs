use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_platform::serde_json::json;
use keyide_platform::ui::notifications::NotificationDisplayType;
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

fn add_notifications_window(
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
        view.update(cx, |view, cx| view.select_page("notifications", true, cx));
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

fn open_notifications_window(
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
        "keyide-settings-notifications-{}-{tag}",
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
    add_notifications_window(cx, width, height)
}

fn group_index(
    pages: &keyide_ui::api::settings::pages::SettingsPagesHost,
    id: &str,
    cx: &gpui_kit::App,
) -> usize {
    pages
        .notifications_group_ids(cx)
        .iter()
        .position(|candidate| candidate == id)
        .unwrap_or_else(|| panic!("缺少通知分组 {id}"))
}

#[gpui_kit::test]
fn notifications_page_controls_groups_menus_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_notifications_window(cx, 1040., 800., "behavior");
    let target_group = "build";
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-notifications-page").is_some());
        for id in [
            "settings-notifications-show-balloons",
            "settings-notifications-system",
            "settings-notifications-location",
            "settings-notifications-location-icon",
            "settings-notifications-list-box",
            "settings-notifications-list",
            "settings-notifications-popup-type",
            "settings-notifications-show-in-tool-window",
            "settings-notifications-play-sound",
            "settings-notifications-sound-preview",
            "settings-notifications-do-not-ask-box",
            "settings-notifications-do-not-ask-remove",
        ] {
            assert!(window.try_find(id).is_some(), "缺少通知页控件 {id}");
        }
        assert!(window.try_find("settings-notifications-group-0").is_some());

        // 默认值对齐 IDEA NotificationsConfigurationImpl / NotificationLocation / NotificationSettings。
        let (group_ids, defaults) = {
            let pages = pages_entity.read(cx);
            (
                pages.notifications_group_ids(cx),
                (
                    pages.notifications_group_setting("run", cx),
                    pages.notifications_group_setting("general", cx),
                ),
            )
        };
        assert!(group_ids.iter().any(|id| id == "run"));
        assert_eq!(
            defaults.0,
            Some((NotificationDisplayType::Balloon, true, false))
        );
        assert_eq!(
            defaults.1,
            Some((NotificationDisplayType::Balloon, true, false))
        );
        {
            let pages = pages_entity.read(cx);
            assert!(pages.notifications_show_balloons(cx));
            assert!(pages.notifications_system_notifications(cx));
            assert_eq!(pages.notifications_location(cx), "bottom_right");
            assert!(!pages.notifications_is_dirty(cx));
            assert!(pages.notifications_do_not_ask(cx).is_empty());
        }

        // 选择通知组并修改弹出窗口类型/工具窗/播放声音。
        let target_index = group_index(pages_entity.read(cx), target_group, cx);
        assert!(target_index < 9, "测试分组应在首屏可见");
        window.click(format!("settings-notifications-group-{target_index}"), cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).notifications_selected_group(cx),
            Some(target_group)
        );
        window.click("settings-notifications-popup-type", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-notifications-popup-type-menu")
                .is_some()
        );
        for id in [
            "settings-notifications-popup-type-menu-none",
            "settings-notifications-popup-type-menu-balloon",
            "settings-notifications-popup-type-menu-sticky-balloon",
        ] {
            assert!(window.try_find(id).is_some(), "缺少弹出窗口类型选项 {id}");
        }
        window.click("settings-notifications-popup-type-menu-sticky-balloon", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-notifications-popup-type-menu")
                .is_none()
        );
        assert_eq!(
            pages_entity
                .read(cx)
                .notifications_group_setting(target_group, cx),
            Some((NotificationDisplayType::StickyBalloon, true, false))
        );
        assert!(pages_entity.read(cx).notifications_is_dirty(cx));
        window.click("settings-notifications-show-in-tool-window", cx);
        window.click("settings-notifications-play-sound", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .notifications_group_setting(target_group, cx),
            Some((NotificationDisplayType::StickyBalloon, false, true))
        );

        // 播放声音预览按钮给出真实预览反馈。
        window.click("settings-notifications-sound-preview", cx);
        window.render_frame(cx);
        let preview_message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            preview_message.contains("已预览声音"),
            "声音预览应反馈真实分组: {preview_message}"
        );

        // 全局开关与通知位置下拉。
        window.click("settings-notifications-system", cx);
        window.render_frame(cx);
        window.click("settings-notifications-location", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-notifications-location-menu")
                .is_some()
        );
        for id in [
            "settings-notifications-location-menu-top-right",
            "settings-notifications-location-menu-bottom-right",
            "settings-notifications-location-menu-top-left",
            "settings-notifications-location-menu-bottom-left",
        ] {
            assert!(window.try_find(id).is_some(), "缺少通知位置选项 {id}");
        }
        window.click("settings-notifications-location-menu-top-left", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-notifications-location-menu")
                .is_none()
        );
        assert_eq!(pages_entity.read(cx).notifications_location(cx), "top_left");
        assert!(!pages_entity.read(cx).notifications_system_notifications(cx));

        // 关闭“显示气球通知”后弹出窗口类型联动禁用（不可打开菜单，草稿值保持）。
        window.click("settings-notifications-show-balloons", cx);
        window.render_frame(cx);
        window.click("settings-notifications-popup-type", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-notifications-popup-type-menu")
                .is_none()
        );
        {
            let pages = pages_entity.read(cx);
            assert!(!pages.notifications_show_balloons(cx));
            assert_eq!(
                pages
                    .notifications_group_setting(target_group, cx)
                    .map(|setting| setting.0),
                Some(NotificationDisplayType::StickyBalloon)
            );
        }

        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).notifications_is_dirty(cx));
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.notifications.show_balloons")
            .unwrap(),
        json!(false)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.notifications.system_notifications")
            .unwrap(),
        json!(false)
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.notifications.notification_location")
            .unwrap(),
        json!("top_left")
    );
    let groups = settings
        .get_raw("idea.settings.notifications.groups")
        .unwrap();
    assert_eq!(
        groups[target_group],
        json!({
            "display_type": "sticky_balloon",
            "should_log": false,
            "play_sound": true
        })
    );
    // Apply 把分组显示类型同步回通知服务描述符（Toast 等真实消费者读取）。
    assert_eq!(
        application
            .notifications()
            .group_descriptor(&keyide_platform::notifications::NotificationGroupId::new(
                target_group
            ))
            .map(|descriptor| descriptor.display_type),
        Some(NotificationDisplayType::StickyBalloon)
    );

    // 放弃草稿恢复已保存值。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-notifications-show-balloons", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).notifications_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("notifications", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let pages = pages_entity.read(cx);
        assert!(!pages.notifications_is_dirty(cx));
        assert!(!pages.notifications_show_balloons(cx));
        assert_eq!(pages.notifications_location(cx), "top_left");
        assert_eq!(
            pages.notifications_group_setting(target_group, cx),
            Some((NotificationDisplayType::StickyBalloon, false, true))
        );
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_notifications_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let pages = pages2.read(cx);
        assert!(!pages.notifications_show_balloons(cx));
        assert!(!pages.notifications_system_notifications(cx));
        assert_eq!(pages.notifications_location(cx), "top_left");
        assert_eq!(
            pages.notifications_group_setting(target_group, cx),
            Some((NotificationDisplayType::StickyBalloon, false, true))
        );
    });
}

#[gpui_kit::test]
fn notifications_page_do_not_ask_list_removal_apply_persist_and_reset(cx: &mut TestAppContext) {
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-notifications-donotask-{}",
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
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    settings
        .register_raw(
            "idea.settings.notifications.do_not_ask",
            "settings",
            keyide_platform::settings::SettingScope::Application,
            json!([]),
            |value| {
                if value
                    .as_array()
                    .is_some_and(|entries| entries.iter().all(|entry| entry.is_string()))
                {
                    Ok(())
                } else {
                    Err("需要字符串数组".to_string())
                }
            },
        )
        .unwrap();
    settings
        .set_raw(
            "idea.settings.notifications.do_not_ask",
            keyide_platform::settings::SettingScope::Application,
            json!(["更新提示", "术语提示"]),
        )
        .unwrap();
    let (handle, view, pages_entity) = add_notifications_window(cx, 1040., 800.);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-notifications-do-not-ask-0")
                .is_some()
        );
        assert!(
            window
                .try_find("settings-notifications-do-not-ask-1")
                .is_some()
        );
        assert_eq!(
            pages_entity.read(cx).notifications_do_not_ask(cx),
            &["更新提示".to_string(), "术语提示".to_string()]
        );
        assert!(!pages_entity.read(cx).notifications_is_dirty(cx));
        window.click("settings-notifications-do-not-ask-0", cx);
        window.render_frame(cx);
        window.click("settings-notifications-do-not-ask-remove", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).notifications_do_not_ask(cx),
            &["术语提示".to_string()]
        );
        assert!(pages_entity.read(cx).notifications_is_dirty(cx));
        assert!(
            window
                .try_find("settings-notifications-do-not-ask-1")
                .is_none()
        );
        window.click("settings-apply", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).message(), Some("设置已应用"));
    })
    .unwrap();
    assert_eq!(
        settings
            .get_raw("idea.settings.notifications.do_not_ask")
            .unwrap(),
        json!(["术语提示"])
    );

    // 放弃撤销未应用的移除：重开后读回一条。
    let (handle2, _view2, pages2) = add_notifications_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages2.read(cx).notifications_do_not_ask(cx),
            &["术语提示".to_string()]
        );
    });
}

#[gpui_kit::test]
fn notifications_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/notifications.png`（客户区 884×692）实测坐标。
    let (handle, _view, _pages) = open_notifications_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-notifications-page")
            .expect("通知页")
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
        assert_eq!(
            rel("settings-notifications-show-balloons"),
            (0., 0., 16., 16.)
        );
        assert_eq!(rel("settings-notifications-system"), (0., 29., 16., 16.));
        assert_eq!(
            rel("settings-notifications-location-label"),
            (0., 58., 126., 28.)
        );
        assert_eq!(
            rel("settings-notifications-location"),
            (126., 58., 191., 28.)
        );
        assert_eq!(
            rel("settings-notifications-list-box"),
            (0., 98., 364., 214.)
        );
        assert_eq!(rel("settings-notifications-group-0"), (9., 99., 332., 24.));
        assert_eq!(
            rel("settings-notifications-popup-label"),
            (380., 98., 76., 28.)
        );
        assert_eq!(
            rel("settings-notifications-popup-type"),
            (456., 98., 127., 28.)
        );
        assert_eq!(
            rel("settings-notifications-show-in-tool-window"),
            (380., 138., 16., 16.)
        );
        assert_eq!(
            rel("settings-notifications-play-sound"),
            (380., 167., 16., 16.)
        );
        assert_eq!(
            rel("settings-notifications-sound-preview"),
            (486., 167., 16., 16.)
        );
        let title = window
            .try_find("settings-notifications-do-not-ask-label")
            .expect("不再询问标签")
            .bounds();
        assert_eq!(
            (
                f32::from(title.origin.x - page.origin.x),
                f32::from(title.origin.y - page.origin.y),
                f32::from(title.size.height)
            ),
            (0., 332., 16.)
        );
        assert_eq!(
            rel("settings-notifications-do-not-ask-box"),
            (0., 355., 596., 185.)
        );
        assert_eq!(
            rel("settings-notifications-do-not-ask-remove"),
            (1., 356., 24., 24.)
        );
    })
    .unwrap();
}
