use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::ParentElement as _;
use gpui_kit::Styled as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::ThemeMode;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px, size,
};
use keyide_ui::api::design::appearance::{
    available_icon_themes, available_themes, current_language, language_restart_required,
    selected_language, set_language, set_theme,
};

struct Harness {
    view: gpui_kit::Entity<SettingsView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn open_appearance_window(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (
    AnyWindowHandle,
    gpui_kit::Entity<SettingsView>,
    gpui_kit::Entity<keyide_ui::api::settings::pages::SettingsPagesHost>,
) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let base = std::env::temp_dir().join(format!(
        "keyide-settings-appearance-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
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
        view.update(cx, |view, cx| view.select_page("look-feel", true, cx));
        window.render_frame(cx);
    })
    .unwrap();
    let controller = view.read_with(cx, |view, _| view.pages_controller());
    let pages_entity = {
        let controller = controller.borrow();
        let idea = controller
            .as_any()
            .downcast_ref::<keyide_ui::api::settings::pages::SettingsPagesHostController>()
            .expect("IDEA 设置页控制器");
        idea.pages_entity()
    };
    (handle, view, pages_entity)
}

#[gpui_kit::test]
fn appearance_page_switches_theme_icon_syntax_language_and_reflows_text(cx: &mut TestAppContext) {
    let (handle, view, pages_entity) = open_appearance_window(cx, 1040., 700.);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-appearance-page").is_some());
        // 可见首屏控件齐全（参考 `look-feel.png`）：主题/配色下拉、同步、背景、自定义字体、
        // UI 选项双列、主菜单、背景图像按钮、下方分组。
        for id in [
            "settings-appearance-theme-combo",
            "settings-appearance-sync-os",
            "settings-appearance-syntax-combo",
            "settings-appearance-different-toolwindow-background",
            "settings-appearance-use-custom-font",
            "settings-appearance-font-face-combo",
            "settings-appearance-font-size-combo",
            "settings-appearance-compact-mode",
            "settings-appearance-full-path-in-window-header",
            "settings-appearance-project-colors",
            "settings-appearance-keep-popups-open",
            "settings-appearance-dnd-with-alt",
            "settings-appearance-smooth-scrolling",
            "settings-appearance-mnemonics-controls",
            "settings-appearance-mnemonics-menu",
            "settings-appearance-display-icons-in-menu-items",
            "settings-appearance-main-menu-combo",
            "settings-appearance-background-image",
            "settings-appearance-show-tree-indent-guides",
            "settings-appearance-show-tool-window-bars",
            "settings-appearance-presentation-scale-combo",
            "settings-appearance-ide-aa-combo",
            "settings-appearance-editor-aa-combo",
        ] {
            assert!(window.try_find(id).is_some(), "缺少外观页控件 {id}");
        }
        // 默认值对齐 UISettingsState：项目颜色/切换弹窗/平滑滚动/助记符/菜单图标勾选。
        assert!(pages_entity.read_with(cx, |pages, cx| {
            pages
                .appearance_value("project_colors_in_main_toolbar", cx)
                .as_deref()
                == Some("true")
                && pages
                    .appearance_value("keep_popups_open_for_toggles", cx)
                    .as_deref()
                    == Some("true")
                && pages.appearance_value("smooth_scrolling", cx).as_deref() == Some("true")
                && pages
                    .appearance_value("mnemonics_in_controls", cx)
                    .as_deref()
                    == Some("true")
                && pages.appearance_value("mnemonics_in_menu", cx).as_deref() == Some("true")
                && pages
                    .appearance_value("display_icons_in_menu_items", cx)
                    .as_deref()
                    == Some("true")
                && pages
                    .appearance_value("different_tool_window_background", cx)
                    .as_deref()
                    == Some("false")
                && pages.appearance_value("compact_mode", cx).as_deref() == Some("false")
                && pages.appearance_value("dnd_with_alt_only", cx).as_deref() == Some("false")
                && pages
                    .appearance_value("main_menu_display_mode", cx)
                    .as_deref()
                    == Some("UNDER_HAMBURGER_BUTTON")
        }));

        // 主题草稿：打开下拉选项 → 选择 Light（未应用前主题仍为 Dark）→ Apply 生效。
        window.click("settings-appearance-theme-combo", cx);
        window.render_frame(cx);
        window.click("settings-appearance-theme-idea-islands-light", cx);
        window.render_frame(cx);
        assert!(pages_entity.read_with(cx, |pages, cx| pages.appearance_is_dirty(cx)));
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(cx.theme().mode, ThemeMode::Light);
        assert_eq!(crate::theme::theme(cx).name, "IDEA Islands Light");
        assert_eq!(
            keyide_ui::api::design::appearance::active_icon_theme(cx),
            "light"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-appearance-syntax-combo", cx);
        window.render_frame(cx);
        window.click("settings-appearance-syntax-idea-islands-dark", cx);
        window.render_frame(cx);
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            crate::theme::active_syntax_theme(cx).as_deref(),
            Some("IDEA Islands Dark")
        );
    });

    // UI 选项：勾选自定义字体后启用字体/字号下拉并可选；切换同步系统后主题/配色禁用；
    // 背景图像对话框写入路径；Apply 后落盘 raw 设置，重开读回。
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-appearance-use-custom-font", cx);
        window.render_frame(cx);
        window.click("settings-appearance-font-face-combo", cx);
        window.render_frame(cx);
        window.click("settings-appearance-font-face-segoe-ui", cx);
        window.render_frame(cx);
        window.click("settings-appearance-font-size-combo", cx);
        window.render_frame(cx);
        window.click("settings-appearance-font-size-14", cx);
        window.render_frame(cx);
        window.click("settings-appearance-compact-mode", cx);
        window.render_frame(cx);
        window.click("settings-appearance-main-menu-combo", cx);
        window.render_frame(cx);
        window.click("settings-appearance-main-menu-merged", cx);
        window.render_frame(cx);
        window.click("settings-appearance-background-image", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-appearance-background-dialog")
                .is_some()
        );
        let input = pages_entity.read_with(cx, |pages, cx| pages.appearance_background_input(cx));
        let input = input.expect("背景图像路径输入框");
        input.update(cx, |input, cx| {
            input.set_value("/tmp/background.png", window, cx)
        });
        window.render_frame(cx);
        window.click("settings-appearance-background-apply", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("settings-appearance-background-dialog")
                .is_none()
        );
        window.click("settings-apply", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let pages = pages_entity.read(cx);
        assert_eq!(
            pages.appearance_value("font_face", cx).as_deref(),
            Some("Segoe UI")
        );
        assert_eq!(
            pages.appearance_value("font_size", cx).as_deref(),
            Some("14")
        );
        assert_eq!(
            pages.appearance_value("compact_mode", cx).as_deref(),
            Some("true")
        );
        assert_eq!(
            pages
                .appearance_value("main_menu_display_mode", cx)
                .as_deref(),
            Some("MERGED_WITH_MAIN_TOOLBAR")
        );
        assert_eq!(
            pages
                .appearance_value("background_image_path", cx)
                .as_deref(),
            Some("/tmp/background.png")
        );
    });
    let application = cx.update(|cx| keyide_ui::api::host::host_application(cx).unwrap().clone());
    let settings = application.settings_service();
    assert_eq!(
        settings
            .get_raw("idea.settings.look-feel.font_face")
            .unwrap(),
        keyide_platform::serde_json::json!("Segoe UI")
    );
    assert_eq!(
        settings
            .get_raw("idea.settings.look-feel.compact_mode")
            .unwrap(),
        keyide_platform::serde_json::json!(true)
    );
    // 放弃草稿（取消/离开确认路径）恢复已保存值。
    cx.update_window(handle, |_, window, cx| {
        window.click("settings-appearance-smooth-scrolling", cx);
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            view.pages_controller()
                .borrow_mut()
                .discard_page("look-feel", window, cx);
            cx.notify();
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.read(|cx| {
        assert_eq!(
            pages_entity
                .read(cx)
                .appearance_value("smooth_scrolling", cx)
                .as_deref(),
            Some("true")
        );
        assert!(!pages_entity.read(cx).appearance_is_dirty(cx));
    });

    // 图标主题 / 界面语言（既有外观运行时能力，直接 API 切换并校验持久化）。
    cx.update(|cx| {
        keyide_ui::api::design::appearance::set_icon_theme(&application, Some("dark"), cx).unwrap();
    });
    cx.read(|cx| {
        assert_eq!(
            keyide_ui::api::design::appearance::active_icon_theme(cx),
            "dark"
        );
    });
    let active_before = current_language(&application);
    cx.update(|cx| {
        keyide_ui::api::design::appearance::set_icon_theme(&application, None, cx).unwrap();
        let selection = set_language(&application, Some("en"), cx).unwrap();
        assert_eq!(selection.selected_locale.as_str(), "en");
    });
    assert_eq!(selected_language(&application), "en");
    assert_eq!(
        current_language(&application),
        active_before,
        "重启前语言不变"
    );
    assert!(language_restart_required(&application));
    let root = keyide_platform::i18n::bundled_i18n_root().expect("平台语言资源");
    let restarted = keyide_platform::i18n::I18nService::new();
    restarted.bootstrap(application.config_dir(), &root, &[], None, Some("en-US"));
    assert_eq!(
        restarted.text_or_key_in_bundle("messages.IdeBundle", "title.appearance"),
        "Appearance"
    );
    assert_eq!(restarted.locale(), "en");

    cx.update(|cx| {
        set_theme(&application, "IDEA Islands Dark", cx).unwrap();
        set_language(&application, Some(&active_before), cx).unwrap();
        keyide_ui::api::design::appearance::set_syntax_theme(&application, None, cx).unwrap();
    });
    cx.read(|cx| {
        assert_eq!(cx.theme().mode, ThemeMode::Dark);
        assert_eq!(current_language(&application), active_before);
        assert!(!language_restart_required(&application));
        assert_eq!(crate::theme::theme(cx).name, "IDEA Islands Dark");
        assert!(available_themes(cx).len() >= 2);
        assert!(
            available_icon_themes(cx)
                .iter()
                .any(|(id, _, _)| id == "dark")
        );
    });
}

#[gpui_kit::test]
fn appearance_page_matches_measured_layout_geometry(cx: &mut TestAppContext) {
    // 参考 `.scratch/idea-ref/settings/look-feel.png`（客户区 884×692）实测坐标。
    let (handle, _view, _pages) = open_appearance_window(cx, 884., 692.);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let origin = window
            .try_find("settings-appearance-page")
            .expect("外观页")
            .bounds()
            .origin;
        let rel = |id: &'static str| {
            let b = window
                .try_find(id)
                .unwrap_or_else(|| panic!("缺少 {id}"))
                .bounds();
            (
                f32::from(b.origin.x - origin.x),
                f32::from(b.origin.y - origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            )
        };
        // 相对内容区左上（页面 x=272, y=85）：参考盒坐标减去 (16, 0) 得到页内坐标。
        let theme = rel("settings-appearance-theme-combo");
        assert_eq!(theme, (48., 0., 180., 28.), "主题下拉盒");
        let syntax = rel("settings-appearance-syntax-combo");
        assert_eq!(syntax, (157., 37., 194., 28.), "编辑器配色方案下拉盒");
        let font = rel("settings-appearance-font-face-combo");
        assert_eq!(font, (128., 157., 266., 28.), "自定义字体下拉盒");
        let size = rel("settings-appearance-font-size-combo");
        assert_eq!(size, (442., 157., 86., 28.), "字号下拉盒");
        let compact = window
            .try_find("settings-appearance-compact-mode")
            .expect("紧凑模式");
        assert!((f32::from(compact.bounds().origin.y) - 332.).abs() <= 1.0);
        let dnd = window
            .try_find("settings-appearance-dnd-with-alt")
            .expect("Alt 拖放");
        assert_eq!(f32::from(dnd.bounds().origin.x), 611.0);
        assert!((f32::from(dnd.bounds().origin.y) - 332.).abs() <= 1.0);
        let main_menu = rel("settings-appearance-main-menu-combo");
        assert_eq!(main_menu, (98., 447., 221., 28.), "主菜单下拉盒");
        let background = rel("settings-appearance-background-image");
        assert_eq!(background, (24., 495., 150., 28.), "背景图像按钮盒");
        // 页内容宽 640 + 左右 16 内距 = 672 > 视口 628，触发横向滚动（参考滑块长 583px）。
        let page = window.try_find("settings-appearance-page").unwrap();
        assert_eq!(f32::from(page.bounds().size.width), 640.0);
        let _ = page.bounds();
    })
    .unwrap();
}
