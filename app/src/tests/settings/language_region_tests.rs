use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, MouseButton, Render, TestAppContext, Window,
    div, px, size,
};
use keyide_ui::api::design::appearance::{available_languages, current_language};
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

fn add_language_region_window(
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
            view.select_page("system-settings.language-region", true, cx)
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

fn open_language_region_window(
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
        "keyide-settings-language-region-{}-{tag}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base).ok();
    }
    let root = base.join("project");
    let config = base.join("config");
    std::fs::create_dir_all(config.join("options")).unwrap();
    std::fs::write(
        config.join("options/ide.general.xml"),
        "<application><component name=\"LocalizationStateService\"><option name=\"selectedLocale\" value=\"zh-CN\" /></component></application>",
    )
    .unwrap();
    std::fs::create_dir_all(&root).unwrap();
    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配");
    });
    cx.run_until_parked();
    add_language_region_window(cx, width, height)
}

#[gpui_kit::test]
fn language_region_page_controls_dropdowns_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_language_region_window(cx, 1040., 760., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-language-region-page").is_some());
        for id in [
            "settings-language-region-language",
            "settings-language-region-region",
            "settings-language-region-restart",
            "settings-language-region-hint",
            "settings-language-region-doc-link",
        ] {
            assert!(window.try_find(id).is_some(), "缺少语言和区域页控件 {id}");
        }
        // 默认：当前界面语言（zh-CN）+ 中国大陆区域，未修改。
        assert!(pages_entity.read_with(cx, |pages, cx| {
            pages.language_region_value("language", cx).as_deref() == Some("zh-CN")
                && pages.language_region_value("region", cx).as_deref() == Some("china")
                && !pages.language_region_is_dirty(cx)
        }));

        // 打开语言下拉，包含全部可用 locale + 获取更多语言。
        window.click("settings-language-region-language", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).language_region_open_menu(cx),
            Some("language")
        );
        assert!(
            window
                .try_find("settings-language-region-language-more")
                .is_some()
        );
    })
    .unwrap();
    // 更多语言打开插件页（语言包入口），再回到语言和区域页。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-language-region-language-more", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("settings-plugins-page").is_some(),
            "更多语言应打开插件页"
        );
        view.update(cx, |view, cx| {
            view.select_page("system-settings.language-region", true, cx);
            cx.notify();
        });
        window.render_frame(cx);
        window.click("settings-language-region-language", cx);
        window.render_frame(cx);
        window.click("settings-language-region-language-en", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .language_region_value("language", cx)
                .as_deref(),
            Some("en")
        );
        assert!(pages_entity.read(cx).language_region_is_dirty(cx));

        // 区域下拉选择欧洲。
        window.click("settings-language-region-region", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity.read(cx).language_region_open_menu(cx),
            Some("region")
        );
        // The options cover the help link in the default window layout. A click
        // in the intersection must pick the visible option, not activate help.
        use gpui_kit::test::TestEventExt as _;
        let link = window.find("settings-language-region-doc-link").bounds();
        let americas = window
            .find("settings-language-region-region-americas")
            .bounds();
        let overlap = link.intersect(&americas);
        assert!(overlap.size.width > px(0.) && overlap.size.height > px(0.));
        let at = overlap.center();
        window.pointer_move(at, None, cx);
        window.pointer_down(at, MouseButton::Left, cx);
        window.pointer_up(at, MouseButton::Left, cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .language_region_value("region", cx)
                .as_deref(),
            Some("americas"),
        );
        assert!(window.try_find("settings-message").is_none());
        window.click("settings-language-region-region", cx);

        window.click("settings-language-region-region-europe", cx);
        window.render_frame(cx);
        assert_eq!(
            pages_entity
                .read(cx)
                .language_region_value("region", cx)
                .as_deref(),
            Some("europe")
        );

        // 文档链接显示真实 URL。
        window.click("settings-language-region-doc-link", cx);
        window.render_frame(cx);
        let doc_message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            doc_message.contains("jetbrains.com/help/idea/region-settings.html"),
            "文档链接应显示真实帮助地址：{doc_message}"
        );

        // Apply：语言经 appearance API 立即生效，区域持久化。
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(handle, "escape");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).language_region_is_dirty(cx));
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    assert_eq!(
        keyide_ui::api::design::appearance::selected_language(&application),
        "en"
    );
    assert_eq!(current_language(&application), "zh-CN", "重启前仍为中文");
    assert!(keyide_ui::api::design::appearance::language_restart_required(&application));
    assert!(
        available_languages(&application)
            .iter()
            .any(|locale| locale == "zh-CN")
    );
    let xml =
        std::fs::read_to_string(application.config_dir().join("options/ide.general.xml")).unwrap();
    assert!(xml.contains("name=\"selectedLocale\" value=\"en\""));
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.system-settings.language-region.region")
            .unwrap(),
        keyide_platform::serde_json::json!("europe")
    );

    // 放弃草稿恢复已保存区域/语言（同时将语言选回 zh-CN 并 Apply 归还测试环境）。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-language-region-region", cx);
        window.render_frame(cx);
        window.click("settings-language-region-region-not_set", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).language_region_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller().borrow_mut().discard_page(
                "system-settings.language-region",
                window,
                cx,
            );
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).language_region_is_dirty(cx));
        assert_eq!(
            pages_entity
                .read(cx)
                .language_region_value("region", cx)
                .as_deref(),
            Some("europe")
        );
    });

    // 恢复默认中文界面，并验证重开窗口读回持久化区域。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-language-region-language", cx);
        window.render_frame(cx);
        window.click("settings-language-region-language-zh-CN", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    assert_eq!(current_language(&application), "zh-CN");
    assert!(!keyide_ui::api::design::appearance::language_restart_required(&application));
    let (handle2, _view2, pages2) = add_language_region_window(cx, 1040., 760.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages2
                .read(cx)
                .language_region_value("region", cx)
                .as_deref(),
            Some("europe")
        );
        assert_eq!(
            pages2
                .read(cx)
                .language_region_value("language", cx)
                .as_deref(),
            Some("zh-CN")
        );
    });
}

#[gpui_kit::test]
fn language_region_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/system-settings.language-region.png`（客户区 884×692）。
    let (handle, _view, _pages) = open_language_region_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-language-region-page")
            .expect("语言和区域页")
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
            rel("settings-language-region-language"),
            (66., 0., 213., 28.)
        );
        assert_eq!(
            rel("settings-language-region-region"),
            (66., 40., 213., 28.)
        );
        assert_eq!(rel("settings-language-region-hint"), (66., 75., 530., 45.));
    })
    .unwrap();
}
