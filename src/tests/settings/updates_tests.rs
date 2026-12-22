use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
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

fn add_updates_window(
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
        view.update(cx, |view, cx| {
            view.select_page("system-settings.updates", true, cx)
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

fn open_updates_window(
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
        "keyide-settings-updates-{}-{tag}",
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
    add_updates_window(cx, width, height)
}

#[gpui_kit::test]
fn updates_page_controls_defaults_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_updates_window(cx, 1040., 760., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-updates-page").is_some());
        for id in [
            "settings-updates-version",
            "settings-updates-build",
            "settings-updates-check-ide",
            "settings-updates-channel-locked",
            "settings-updates-check-plugins",
            "settings-updates-plugins-auto-update",
            "settings-updates-plugins-auto-update-desc",
            "settings-updates-check-now",
            "settings-updates-last-checked",
            "settings-updates-show-whats-new",
            "settings-updates-check-jdk",
            "settings-updates-remove-outdated-jdks",
            "settings-updates-promo",
            "settings-updates-promo-link",
        ] {
            assert!(window.try_find(id).is_some(), "缺少更新页控件 {id}");
        }
        // 默认值对齐 IDEA：检查 IDE/插件更新、自动更新插件、显示新功能、检查 JDK 更新均勾选；
        // 更新后自动删除旧 JDK 未勾选（截图移除复选框为空）。
        assert!(pages_entity.read_with(cx, |pages, _| {
            let expected = [
                ("check_ide_updates", true),
                ("check_plugin_updates", true),
                ("plugins_auto_update", true),
                ("show_whats_new", true),
                ("check_jdk_updates", true),
                ("remove_outdated_jdks", false),
            ];
            expected
                .iter()
                .all(|(key, value)| pages.updates_value(key) == Some(*value))
        }));
        assert!(!pages_entity.read_with(cx, |pages, _| pages.updates_is_dirty()));

        // 切换复选项后进入脏状态。
        window.click("settings-updates-check-ide", cx);
        window.render_frame(cx);
        window.click("settings-updates-plugins-auto-update", cx);
        window.render_frame(cx);
        window.click("settings-updates-remove-outdated-jdks", cx);
        window.render_frame(cx);
        window.click("settings-updates-check-jdk", cx);
        window.render_frame(cx);
        window.click("settings-updates-show-whats-new", cx);
        window.render_frame(cx);
        assert!(pages_entity.read_with(cx, |pages, _| {
            pages.updates_value("check_ide_updates") == Some(false)
                && pages.updates_value("plugins_auto_update") == Some(false)
                && pages.updates_value("remove_outdated_jdks") == Some(true)
                && pages.updates_value("check_jdk_updates") == Some(false)
                && pages.updates_value("show_whats_new") == Some(false)
                && pages.updates_is_dirty()
        }));

        // 「检查更新」调用真实更新服务并更新上次检查时间/提示。
        window.click("settings-updates-check-now", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("更新检查完成"),
            "检查更新应给出真实结果提示：{message}"
        );
        let last_checked = window
            .find("settings-updates-last-checked")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            last_checked.contains("刚刚"),
            "检查后应刷新上次检查时间：{last_checked}"
        );

        // 推荐链接给出真实 Toolbox App 地址。
        window.click("settings-updates-promo-link", cx);
        window.render_frame(cx);
        let message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("Toolbox App") && message.contains("https://"),
            "推荐链接应显示真实地址：{message}"
        );

        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).updates_is_dirty());
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    for (key, expected) in [
        ("check_ide_updates", false),
        ("check_plugin_updates", true),
        ("plugins_auto_update", false),
        ("show_whats_new", false),
        ("check_jdk_updates", false),
        ("remove_outdated_jdks", true),
    ] {
        assert_eq!(
            settings
                .get_raw(&format!("idea.settings.system-settings.updates.{key}"))
                .unwrap(),
            keyide_platform::serde_json::json!(expected),
            "Apply 持久化 {key}"
        );
    }

    // 放弃草稿恢复已保存值。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-updates-check-plugins", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).updates_is_dirty());
        view.update(cx, |view, cx| {
            view.pages_controller().borrow_mut().discard_page(
                "system-settings.updates",
                window,
                cx,
            );
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).updates_is_dirty());
        assert_eq!(
            pages_entity.read(cx).updates_value("check_plugin_updates"),
            Some(true)
        );
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_updates_window(cx, 1040., 760.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages2.read(cx).updates_value("check_ide_updates"),
            Some(false)
        );
        assert_eq!(
            pages2.read(cx).updates_value("plugins_auto_update"),
            Some(false)
        );
        assert_eq!(
            pages2.read(cx).updates_value("remove_outdated_jdks"),
            Some(true)
        );
        assert_eq!(
            pages2.read(cx).updates_value("check_jdk_updates"),
            Some(false)
        );
        assert_eq!(pages2.read(cx).updates_value("show_whats_new"), Some(false));
    });
}

#[gpui_kit::test]
fn updates_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/system-settings.updates.png`（客户区 884×692）实测坐标。
    let (handle, _view, _pages) = open_updates_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-updates-page")
            .expect("更新页")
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
        assert_eq!(rel("settings-updates-check-ide"), (0., 37., 16., 16.));
        assert_eq!(rel("settings-updates-check-plugins"), (0., 66., 16., 16.));
        assert_eq!(
            rel("settings-updates-plugins-auto-update"),
            (24., 95., 16., 16.)
        );
        assert_eq!(rel("settings-updates-check-now"), (0., 170., 147., 28.));
        assert_eq!(rel("settings-updates-show-whats-new"), (0., 218., 16., 16.));
        assert_eq!(rel("settings-updates-check-jdk"), (0., 247., 16., 16.));
        assert_eq!(
            rel("settings-updates-remove-outdated-jdks"),
            (24., 276., 16., 16.)
        );
        assert_eq!(rel("settings-updates-divider"), (0., 319., 596., 1.));
        assert_eq!(rel("settings-updates-promo-icon"), (0., 332., 40., 40.));
    })
    .unwrap();
}
