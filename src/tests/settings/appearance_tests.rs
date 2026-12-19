use super::*;
use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::ThemeMode;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_ui::design::appearance::{
    available_icon_themes, available_themes, current_language, set_language, set_theme,
};

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

#[gpui_kit::test]
fn appearance_page_switches_theme_icon_syntax_language_and_reflows_text(cx: &mut TestAppContext) {
    let base =
        std::env::temp_dir().join(format!("keyide-settings-appearance-{}", std::process::id()));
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
    let mut slot = None;
    let handle: AnyWindowHandle = cx
        .open_window(size(px(1040.), px(700.)), |window, cx| {
            let view = cx.new(|cx| SettingsView::new(window, cx));
            slot = Some(view.clone());
            Harness { view }
        })
        .into();
    let view = slot.expect("settings view");
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| view.select_page("look-feel", true, cx));
        window.render_frame(cx);
        assert!(window.try_find("settings-appearance-page").is_some());
        window.click("settings-appearance-theme-idea-islands-light", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(cx.theme().mode, ThemeMode::Light);
        assert_eq!(crate::theme::theme(cx).name, "IDEA Islands Light");
        assert_eq!(
            keyide_ui::design::appearance::active_icon_theme(cx),
            "light"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-appearance-syntax-idea-islands-dark", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            crate::theme::active_syntax_theme(cx).as_deref(),
            Some("IDEA Islands Dark")
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-appearance-icon-dark", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(keyide_ui::design::appearance::active_icon_theme(cx), "dark");
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-appearance-icon-follow", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            keyide_ui::design::appearance::active_icon_theme(cx),
            "light"
        );
    });

    // 切英文：页面标题/选项文案即时变化（树节点由重新构建的设置窗本地化）。
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-appearance-language-en-us", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let application = cx.update(|cx| keyide_ui::host::host_application(cx).unwrap().clone());
    assert_eq!(current_language(&application), "en-US");
    cx.read(|cx| {
        assert_eq!(super::tr(cx, "settings.appearance.theme").as_ref(), "Theme");
        assert_eq!(
            super::tr(cx, "settings.appearance.syntax").as_ref(),
            "Color Scheme"
        );
    });
    // 在新窗口重新构建分类树，look-feel 标题/说明走 en-US。
    let tree = super::catalog::build_tree(Some(&application));
    let look_feel = super::tree::find(&tree, "look-feel").expect("look-feel");
    assert_eq!(look_feel.title, "Appearance");
    assert!(look_feel.description.contains("UI theme"));

    // 直接 API 切回中文/深色/跟随语法，确认持久化与 GPUI 状态一致。
    cx.update(|cx| {
        set_theme(&application, "IDEA Islands Dark", cx).unwrap();
        set_language(&application, None, cx).unwrap();
        keyide_ui::design::appearance::set_syntax_theme(&application, None, cx).unwrap();
    });
    cx.read(|cx| {
        assert_eq!(cx.theme().mode, ThemeMode::Dark);
        assert_eq!(current_language(&application), "zh-CN");
        assert_eq!(crate::theme::theme(cx).name, "IDEA Islands Dark");
        assert!(available_themes(cx).len() >= 2);
        assert!(
            available_icon_themes(cx)
                .iter()
                .any(|(id, _, _)| id == "dark")
        );
        assert_eq!(super::tr(cx, "settings.appearance.theme").as_ref(), "主题");
    });
    let _ = base;
}
