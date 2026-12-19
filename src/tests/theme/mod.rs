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
                keyide_ui::design::ThemeMetadataRegistry::with_metadata(ui_theme_metadata());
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
                keyide_ui::design::AllIcons::SETTINGS,
                keyide_ui::design::AllIcons::RUN,
                keyide_ui::design::AllIcons::STOP,
                keyide_ui::design::AllIcons::CLOSE,
                keyide_ui::design::AllIcons::CHEVRON_RIGHT,
            ] {
                assert!(
                    registry.resolve(icon, true).is_some(),
                    "产品图标包应覆盖核心图标 {icon}"
                );
            }
            let product = crate::theme::icons::icon(cx, keyide_ui::design::AllIcons::SETTINGS);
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

    fn assert_state_matrix_contrast(style: &keyide_ui::components::UiComponentStyle, theme: &str) {
        use keyide_ui::components::UiState;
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
    fn product_theme_metadata_is_contributed_to_extension_point(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let application = keyide_ui::host::current_application(cx).expect("应用");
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
