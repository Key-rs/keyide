use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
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

fn add_privacy_window(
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
            view.select_page("system-settings.privacy", true, cx)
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

fn open_privacy_window(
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
        "keyide-settings-privacy-{}-{tag}",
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
    add_privacy_window(cx, width, height)
}

#[gpui_kit::test]
fn privacy_page_controls_defaults_links_apply_persist_and_reset(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_privacy_window(cx, 1040., 800., "behavior");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-privacy-page").is_some());
        for id in [
            "settings-privacy-intro",
            "settings-privacy-intro-link",
            "settings-privacy-consents-header",
            "settings-privacy-ai",
            "settings-privacy-ai-comment",
            "settings-privacy-ai-policy-link",
            "settings-privacy-eap-feedback",
            "settings-privacy-eap-feedback-comment",
            "settings-privacy-eap-privacy-link",
            "settings-privacy-eap-usage",
            "settings-privacy-eap-usage-comment",
            "settings-privacy-eap-usage-link",
        ] {
            assert!(window.try_find(id).is_some(), "缺少数据共享页控件 {id}");
        }
        // 默认值对齐 consents.json / IDEA EAP 实拍：AI 详细数据收集与 EAP 反馈未勾选，
        // EAP 匿名使用统计已勾选。
        assert!(pages_entity.read_with(cx, |pages, cx| {
            pages.privacy_value("ai_data_collection", cx) == Some(false)
                && pages.privacy_value("eap_feedback", cx) == Some(false)
                && pages.privacy_value("eap_usage_statistics", cx) == Some(true)
                && !pages.privacy_is_dirty(cx)
        }));

        // 链接显示真实 URL。
        window.click("settings-privacy-intro-link", cx);
        window.render_frame(cx);
        let intro_message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            intro_message
                .contains("https://www.jetbrains.com/legal/docs/terms/product_data_collection/"),
            "顶部「此处」链接应显示产品数据收集地址：{intro_message}"
        );
        window.click("settings-privacy-ai-policy-link", cx);
        window.render_frame(cx);
        let ai_message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            ai_message
                .contains("https://www.jetbrains.com/help/ai/data-collection-and-use-policy.html"),
            "AI 数据收集链接应显示真实策略地址：{ai_message}"
        );
        window.click("settings-privacy-eap-privacy-link", cx);
        window.render_frame(cx);
        let privacy_message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            privacy_message.contains("https://www.jetbrains.com/company/privacy.html"),
            "隐私政策链接应显示真实地址：{privacy_message}"
        );
        window.click("settings-privacy-eap-usage-link", cx);
        window.render_frame(cx);
        let usage_message = window
            .find("settings-message")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            usage_message
                .contains("https://www.jetbrains.com/legal/docs/terms/product_data_collection/"),
            "使用统计「此处」链接应显示真实地址：{usage_message}"
        );

        // 切换复选项后进入脏状态。
        window.click("settings-privacy-ai", cx);
        window.render_frame(cx);
        window.click("settings-privacy-eap-feedback", cx);
        window.render_frame(cx);
        window.click("settings-privacy-eap-usage", cx);
        window.render_frame(cx);
        assert!(pages_entity.read_with(cx, |pages, cx| {
            pages.privacy_value("ai_data_collection", cx) == Some(true)
                && pages.privacy_value("eap_feedback", cx) == Some(true)
                && pages.privacy_value("eap_usage_statistics", cx) == Some(false)
                && pages.privacy_is_dirty(cx)
        }));

        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).privacy_is_dirty(cx));
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    for (key, expected) in [
        ("ai_data_collection", true),
        ("eap_feedback", true),
        ("eap_usage_statistics", false),
    ] {
        assert_eq!(
            settings
                .get_raw(&format!("idea.settings.system-settings.privacy.{key}"))
                .unwrap(),
            keyide_platform::serde_json::json!(expected),
            "Apply 持久化 {key}"
        );
    }

    // 放弃草稿恢复已保存值。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-privacy-ai", cx);
        window.render_frame(cx);
        assert!(pages_entity.read(cx).privacy_is_dirty(cx));
        view.update(cx, |view, cx| {
            view.pages_controller().borrow_mut().discard_page(
                "system-settings.privacy",
                window,
                cx,
            );
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert!(!pages_entity.read(cx).privacy_is_dirty(cx));
        assert_eq!(
            pages_entity
                .read(cx)
                .privacy_value("ai_data_collection", cx),
            Some(true)
        );
    });

    // 重开窗口读回持久化值。
    let (handle2, _view2, pages2) = add_privacy_window(cx, 1040., 800.);
    cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages2.read(cx).privacy_value("ai_data_collection", cx),
            Some(true)
        );
        assert_eq!(
            pages2.read(cx).privacy_value("eap_feedback", cx),
            Some(true)
        );
        assert_eq!(
            pages2.read(cx).privacy_value("eap_usage_statistics", cx),
            Some(false)
        );
    });
}

#[gpui_kit::test]
fn privacy_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/system-settings.privacy.png`（客户区 884×692）实测坐标。
    let (handle, _view, _pages) = open_privacy_window(cx, 884., 692., "geometry");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let page = window
            .try_find("settings-privacy-page")
            .expect("数据共享页")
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
        assert_eq!(rel("settings-privacy-intro"), (0., 6., 596., 30.));
        assert_eq!(
            rel("settings-privacy-consents-header"),
            (0., 69., 596., 21.)
        );
        assert_eq!(rel("settings-privacy-ai"), (24., 99., 16., 16.));
        assert_eq!(rel("settings-privacy-eap-feedback"), (24., 314., 16., 16.));
        assert_eq!(rel("settings-privacy-eap-usage"), (24., 398., 16., 16.));
    })
    .unwrap();
}
