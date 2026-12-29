//! 主题层（UIF-7 阶段 3f 起生产实现迁入 `keyide_product_idea::theme`；根包保留薄出口与 gpui 适配测试）。

pub(crate) mod gradient;
pub mod icons;
pub use keyide_product_idea::theme::*;

#[cfg(test)]
mod ui_adapter_tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn generic_theme_adapter_matches_product_tokens_and_metadata_coverage(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let generic = ui_theme(cx);
            assert!(!generic.colors.is_empty());
            assert!(generic.is_dark());
            let registry =
                keyide_ui::api::design::ThemeMetadataRegistry::with_metadata(ui_theme_metadata());
            let report = registry.validate_theme(&generic);
            assert!(
                report.is_ok(),
                "通用主题适配与元数据必须一一覆盖: {report:?}"
            );
            assert!(registry.validate_theme_kinds(&generic).is_empty());
            let style = ui_component_style(cx);
            assert_eq!(
                style.text,
                generic.color("Settings.text").expect("文字令牌")
            );
            assert_eq!(style.accent, generic.color("named.info").expect("强调色"));
        });
    }

    #[gpui_kit::test]
    fn generic_icon_registry_covers_core_icons(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let registry = ui_icon_registry();
            assert!(!registry.is_empty());
            for icon in [
                keyide_ui::api::design::AllIcons::SETTINGS,
                keyide_ui::api::design::AllIcons::RUN,
                keyide_ui::api::design::AllIcons::STOP,
                keyide_ui::api::design::AllIcons::CLOSE,
                keyide_ui::api::design::AllIcons::CHEVRON_RIGHT,
            ] {
                assert!(
                    registry.resolve(icon, true).is_some(),
                    "产品图标包应覆盖核心图标 {icon}"
                );
            }
            let product = crate::theme::icons::icon(cx, keyide_ui::api::design::AllIcons::SETTINGS);
            assert!(!product.is_empty());
        });
    }

    #[gpui_kit::test]
    fn component_state_matrix_tokens_change_with_dark_and_light_themes(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let dark = cx.read(ui_component_style);
        assert_state_matrix_contrast(&dark, "dark");
        let light = cx.update(|cx| {
            crate::theme::activate_theme("IDEA Islands Light", cx).expect("切换到亮色主题");
            ui_component_style(cx)
        });
        assert_state_matrix_contrast(&light, "light");
        assert_ne!(
            dark.background, light.background,
            "明暗主题应使用不同背景令牌"
        );
        assert_ne!(dark.text, light.text, "明暗主题应使用不同前景令牌");

        cx.update(|cx| {
            crate::theme::activate_theme("IDEA Islands Dark", cx).expect("切回暗色主题");
        });
    }

    fn assert_state_matrix_contrast(
        style: &keyide_ui::api::components::UiComponentStyle,
        theme: &str,
    ) {
        use keyide_ui::api::components::UiState;
        for state in UiState::ALL {
            let tokens = style.resolve_state(state);
            assert_ne!(
                tokens.foreground, tokens.background,
                "{theme}/{state:?} 前景与背景不得相同"
            );
            assert!(tokens.opacity > 0.0 && tokens.opacity <= 1.0);
        }
        assert!(style.resolve_state(UiState::Focus).interactive);
        assert!(!style.resolve_state(UiState::Disabled).interactive);
        assert!(style.resolve_state(UiState::Loading).shows_progress);
        assert_eq!(style.resolve_state(UiState::Error).border, style.error);
    }

    #[gpui_kit::test]
    fn dark_and_light_themes_cover_island_tokens_fonts_and_icon_theme(cx: &mut TestAppContext) {
        use gpui_kit::px;

        cx.update(crate::app::init);
        let dark = cx.read(|cx| {
            use gpui_kit::component::ActiveTheme as _;
            let syntax = &cx.theme().highlight_theme.style.syntax;
            assert_eq!(
                syntax.style("comment.doc").unwrap().font_style,
                Some(gpui_kit::FontStyle::Italic),
            );
            assert_eq!(syntax.style("comment").unwrap().font_style, None);
            assert_eq!(
                keyide_ui::api::design::current_ui_font(cx),
                "Microsoft YaHei UI"
            );
            assert_eq!(
                keyide_ui::api::design::current_mono_font(cx),
                "JetBrains Mono"
            );
            let theme = keyide_ui::api::design::current_ide_theme(cx).expect("暗色主题");
            // 字体/字号/行高与 Islands 几何令牌固定：UI 13、标题栏 40、面板头 41、标签 chip 28、行距 22。
            assert_eq!(theme.active.title_bar.font_size, px(13.));
            assert_eq!(theme.active.chrome.title_bar_height, px(40.));
            assert_eq!(theme.active.header.height, px(41.));
            assert_eq!(theme.active.editor.chip_height, px(28.));
            assert_eq!(theme.active.editor.line_pitch, px(22.));
            (
                theme.active.title_bar.background,
                theme.active.chrome.status_bar_background,
                theme.active.stripe.background,
                theme.active.settings.menu_bg,
                theme.active.header.background,
                theme.active.editor.chip_bg_active,
                theme.active.editor.chip_foreground,
            )
        });
        let dark_icon = cx.read(|cx| crate::theme::icons::icon(cx, "settings"));
        cx.update(|cx| {
            crate::theme::icons::set_selection(Some("light"), cx).expect("切换浅色图标主题");
        });
        let light_icon = cx.read(|cx| crate::theme::icons::icon(cx, "settings"));
        cx.update(|cx| {
            crate::theme::icons::set_selection(None, cx).expect("图标主题恢复跟随");
            crate::theme::activate_theme("IDEA Islands Light", cx).expect("切换到亮色主题");
        });
        let light = cx.read(|cx| {
            let theme = keyide_ui::api::design::current_ide_theme(cx).expect("亮色主题");
            assert_eq!(theme.active.title_bar.font_size, px(13.));
            assert_eq!(theme.active.chrome.title_bar_height, px(40.));
            assert_eq!(theme.active.header.height, px(41.));
            assert_eq!(theme.active.editor.chip_height, px(28.));
            assert_eq!(theme.active.editor.line_pitch, px(22.));
            (
                theme.active.title_bar.background,
                theme.active.chrome.status_bar_background,
                theme.active.stripe.background,
                theme.active.settings.menu_bg,
                theme.active.header.background,
                theme.active.editor.chip_bg_active,
                theme.active.editor.chip_foreground,
            )
        });
        assert_ne!(dark.0, light.0, "标题栏背景随明暗主题变化");
        assert_ne!(dark.1, light.1, "状态栏底色随明暗主题变化");
        assert_ne!(dark.2, light.2, "竖条底色随明暗主题变化");
        assert_ne!(dark.3, light.3, "设置菜单底色随明暗主题变化");
        assert_ne!(dark.4, light.4, "面板头底色随明暗主题变化");
        assert_ne!(dark.5, light.5, "编辑器标签底色随明暗主题变化");
        assert_ne!(dark.6, light.6, "编辑器标签前景随明暗主题变化");
        assert_ne!(
            dark_icon.as_ref(),
            light_icon.as_ref(),
            "暗/亮图标主题提供不同的产品图标资产"
        );

        cx.update(|cx| {
            crate::theme::activate_theme("IDEA Islands Dark", cx).expect("切回暗色主题");
        });
    }

    #[gpui_kit::test]
    fn product_theme_metadata_is_contributed_to_extension_point(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let application = keyide_ui::api::host::current_application(cx).expect("应用");
            let entries = application
                .extensions()
                .items(&keyide_platform::ui::theme::THEME_TOKEN_METADATA_EP);
            assert!(entries.len() >= ui_theme_metadata().len());
            assert!(
                entries
                    .iter()
                    .any(|entry| entry.value.key == "Settings.accent")
            );
        });
    }
}
