//! 图标主题（UIF-7 阶段 3d 起生产实现迁入 `keyide-product-idea::icons`；根包保留测试适配）。

pub use keyide_product_idea::icons::*;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;
    use gpui_kit::component::ThemeMode;
    use keyide_platform::Application;
    use keyide_platform::appearance::{IconThemePackage, ThemeKind};

    #[gpui_kit::test]
    fn builtin_dark_and_light_icon_sets_are_distinct_and_follow_theme(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::component::Theme::change(ThemeMode::Dark, None, cx);
            let app = Application::new(std::path::PathBuf::from(
                "target/test-tmp/theme-icons-builtin",
            ));
            let failures = install(&app, cx);
            assert!(failures.is_empty(), "{failures:?}");
            assert_eq!(active_id(cx), "dark");
            let dark_settings = icon(cx, "settings");
            let available = available(cx);
            assert!(
                available
                    .iter()
                    .any(|(id, _, kind)| id == "light" && *kind == ThemeKind::Light)
            );
            set_selection(Some("light"), cx).unwrap();
            assert_eq!(active_id(cx), "light");
            let light_settings = icon(cx, "settings");
            assert_ne!(
                dark_settings.as_ref(),
                light_settings.as_ref(),
                "浅色 settings 图标应来自 expui/general/settings.svg，而非深色原件"
            );
            assert!(
                std::str::from_utf8(&light_settings)
                    .ok()
                    .is_some_and(|svg| svg.contains("<svg")),
                "图标应为 SVG 文本"
            );
            assert!(set_selection(Some("no-such-icons"), cx).is_err());
            assert_eq!(active_id(cx), "light", "无效选择不改变当前图标主题");
            set_selection(None, cx).unwrap();
            assert_eq!(active_id(cx), "dark");
        });
    }

    #[gpui_kit::test]
    fn plugin_icon_theme_overrides_a_key_and_falls_back_for_missing_keys(cx: &mut TestAppContext) {
        use keyide_platform::appearance::{contribute_icon_theme, declare_extensions};
        use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

        struct IconPlugin;
        impl Plugin for IconPlugin {
            fn descriptor(&self) -> PluginDescriptor {
                PluginDescriptor::new("icon-plugin", "Icon Plugin", "1.0")
            }
            fn contribute(&self, host: &mut PluginHost<'_>) {
                contribute_icon_theme(
                    host,
                    IconThemePackage::new("plugin-icons", "插件图标", ThemeKind::Dark)
                        .with_icon("settings", b"<svg id=\"plugin\"/>".to_vec()),
                );
            }
        }

        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::component::Theme::change(ThemeMode::Dark, None, cx);
            let app = Application::new(std::path::PathBuf::from(
                "target/test-tmp/theme-icons-plugin",
            ));
            declare_extensions(&app).unwrap();
            let report = app.load_plugins(&[&IconPlugin]);
            assert!(report.failures.is_empty(), "{:?}", report.failures);
            let failures = install(&app, cx);
            assert!(failures.is_empty(), "{failures:?}");
            set_selection(Some("plugin-icons"), cx).unwrap();
            assert_eq!(icon(cx, "settings").as_ref(), b"<svg id=\"plugin\"/>");
            let fallback = icon(cx, "closeSmall");
            assert!(
                !fallback.is_empty() && fallback.as_ref() != b"<svg id=\"plugin\"/>",
                "插件主题缺的键回退内置深色图标"
            );
        });
    }
}
