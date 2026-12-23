//! 外观运行时（UIF-7 阶段 3y 起实现迁入 `keyide_ui::api::design::appearance`；根包保留薄出口、
//! 产品提供者注入与集成测试）。

#[allow(unused_imports)]
pub use keyide_ui::api::design::appearance::*;

use std::path::Path;
use std::rc::Rc;

use gpui_kit::App;
use keyide_platform::Application;
use keyide_ui::api::design::appearance::AppearanceHost;

fn install_host(cx: &mut App) {
    keyide_ui::api::design::appearance::install_appearance_host(
        cx,
        AppearanceHost {
            install_i18n: Rc::new(crate::i18n::install),
            install_theme: Rc::new(|dir, application, cx| {
                crate::theme::install_with_application(dir, application, cx)
            }),
            install_icons: Rc::new(crate::theme::icons::install),
            available_themes: Rc::new(crate::theme::available),
            current_theme_name: Rc::new(|cx| crate::theme::theme(cx).name.clone()),
            activate_theme: Rc::new(crate::theme::activate_theme),
            set_syntax_theme: Rc::new(crate::theme::set_syntax_theme),
            available_icon_themes: Rc::new(crate::theme::icons::available),
            active_icon_theme: Rc::new(crate::theme::icons::active_id),
            set_icon_theme: Rc::new(crate::theme::icons::set_selection),
            apply_editor_surface: Rc::new(crate::theme::apply_editor_surface),
            sync_overlay_offsets: Rc::new(crate::app::sync_overlay_offsets),
            sync_icons_to_theme_mode: Rc::new(crate::theme::icons::sync_to_theme_mode),
            read_locale_compatibility: Rc::new(|_| None),
            write_locale_compatibility: Rc::new(|_, _| Ok(())),
        },
    );
}

/// 启动装配外观（安装产品提供者后委托通用外观运行时）。
pub fn install(application: &Application, themes_dir: &Path, cx: &mut App) -> Vec<String> {
    install_host(cx);
    keyide_ui::api::design::appearance::install(application, themes_dir, cx)
}

#[cfg(test)]
use crate::settings_schema::load_appearance_settings;
#[cfg(test)]
use gpui_kit::component::ActiveTheme as _;
#[cfg(test)]
use keyide_platform::i18n::DEFAULT_LOCALE;

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::ThemeMode;
    use gpui_kit::{Rgba, TestAppContext};
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

    fn temp_project(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir().join(format!(
            "keyide-appearance-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if base.exists() {
            std::fs::remove_dir_all(&base).ok();
        }
        let root = base.join("project");
        let config = base.join("config");
        std::fs::create_dir_all(&root).unwrap();
        (root, config)
    }

    #[gpui_kit::test]
    fn theme_syntax_icon_and_language_switching_persists_and_updates_live_tokens(
        cx: &mut TestAppContext,
    ) {
        let (root, config) = temp_project("switch");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[]).expect("装配");
        });
        let app = cx.update(|cx| keyide_ui::api::host::current_application(cx).expect("应用"));
        cx.read(|cx| {
            assert_eq!(crate::theme::theme(cx).name, "IDEA Islands Dark");
            assert_eq!(cx.theme().mode, ThemeMode::Dark);
            assert_eq!(active_icon_theme(cx), "dark");
            assert_eq!(current_language(&app), DEFAULT_LOCALE);
            assert_eq!(
                crate::theme::syntax(cx).keyword,
                crate::theme::theme(cx).syntax.keyword
            );
            // 暗色关键字 #CF8E6D -> RGB 207,142,109
            let keyword = Rgba::from(crate::theme::syntax(cx).keyword);
            assert!((keyword.r * 255.0 - 207.0).abs() <= 1.0);
            assert!((keyword.g * 255.0 - 142.0).abs() <= 1.0);
            assert!((keyword.b * 255.0 - 109.0).abs() <= 1.0);
        });
        let dark_icon = cx.read(|cx| crate::theme::icons::icon(cx, "settings"));

        cx.update(|cx| {
            set_theme(&app, "IDEA Islands Light", cx).expect("切换浅色主题");
        });
        cx.read(|cx| {
            assert_eq!(crate::theme::theme(cx).name, "IDEA Islands Light");
            assert_eq!(cx.theme().mode, ThemeMode::Light);
            assert_eq!(
                active_icon_theme(cx),
                "light",
                "图标主题未显式选择时跟随界面主题"
            );
            let settings = crate::theme::settings(cx);
            assert!((Rgba::from(settings.content_bg).r * 255.0 - 255.0).abs() <= 1.0);
            assert!(
                settings.sidebar_bg
                    != crate::theme::builtin_default_theme()
                        .active
                        .settings
                        .sidebar_bg
            );
            // 浅色语法关键字 #0033B3 -> RGB 0,51,179
            let keyword = Rgba::from(crate::theme::syntax(cx).keyword);
            assert!(keyword.r * 255.0 <= 1.0);
            assert!((keyword.g * 255.0 - 51.0).abs() <= 1.0);
            assert!((keyword.b * 255.0 - 179.0).abs() <= 1.0);
            let light_icon = crate::theme::icons::icon(cx, "settings");
            assert_ne!(dark_icon.as_ref(), light_icon.as_ref());
        });
        let saved = load_appearance_settings(&app).unwrap();
        assert_eq!(saved.theme.as_deref(), Some("IDEA Islands Light"));

        // 语法配色可独立于界面主题：浅色界面 + 深色语法。
        cx.update(|cx| {
            set_syntax_theme(&app, Some("IDEA Islands Dark"), cx).expect("独立语法配色");
        });
        cx.read(|cx| {
            assert_eq!(crate::theme::theme(cx).name, "IDEA Islands Light");
            let keyword = Rgba::from(crate::theme::syntax(cx).keyword);
            assert!((keyword.r * 255.0 - 207.0).abs() <= 1.0);
            // 高亮主题也已按独立语法方案重写。
            use gpui_kit::base::input::HighlightStyleResolver as _;
            let applied = cx
                .theme()
                .highlight_theme
                .style("keyword")
                .and_then(|style| style.color)
                .expect("HighlightTheme 应注入 keyword 颜色");
            assert!((Rgba::from(applied).r * 255.0 - 207.0).abs() <= 1.0);
        });
        cx.update(|cx| {
            set_syntax_theme(&app, None, cx).expect("跟随主题");
            set_icon_theme(&app, Some("dark"), cx).expect("显式深色图标");
        });
        cx.read(|cx| {
            assert_eq!(active_icon_theme(cx), "dark");
            let keyword = Rgba::from(crate::theme::syntax(cx).keyword);
            assert!(keyword.r * 255.0 <= 1.0, "跟随浅色主题回到 #0033B3");
        });
        cx.update(|cx| {
            set_theme(&app, "IDEA Islands Dark", cx).expect("切回深色");
            set_icon_theme(&app, None, cx).expect("图标跟随主题");
        });
        cx.read(|cx| {
            assert_eq!(cx.theme().mode, ThemeMode::Dark);
            assert_eq!(active_icon_theme(cx), "dark");
        });
        cx.update(|cx| {
            set_theme(&app, "IDEA Islands Light", cx).unwrap();
            set_icon_theme(&app, None, cx).unwrap();
        });
        cx.read(|cx| {
            assert_eq!(
                active_icon_theme(cx),
                "light",
                "恢复跟随后 icon theme 跟随浅色"
            );
        });

        // i18n：默认中文；切到 en-US 后新页面文案变化，并可切回中文。
        cx.update(|cx| {
            assert_eq!(
                crate::i18n::tr(cx, "settings.appearance.title").as_ref(),
                "外观"
            );
            set_language(&app, Some("en-US"), cx).expect("切英文");
        });
        cx.read(|cx| {
            assert_eq!(
                crate::i18n::tr(cx, "settings.appearance.title").as_ref(),
                "Appearance"
            );
            assert_eq!(current_language(&app), "en-US");
        });
        let saved = load_appearance_settings(&app).unwrap();
        assert_eq!(saved.language.as_deref(), Some("en-US"));
        assert_eq!(saved.icon_theme, None);
        assert_eq!(saved.syntax_theme, None);
        cx.update(|cx| {
            set_language(&app, None, cx).expect("回中文");
        });
        cx.read(|cx| {
            assert_eq!(
                crate::i18n::tr(cx, "settings.appearance.title").as_ref(),
                "外观"
            );
            assert_eq!(current_language(&app), DEFAULT_LOCALE);
        });
        let _ = root;
    }

    struct AppearancePlugin;

    impl Plugin for AppearancePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("appearance-plugin", "Appearance Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            keyide_platform::appearance::contribute_theme(
                host,
                keyide_platform::appearance::ThemePackage::new(
                    "plugin-theme",
                    "Plugin Theme",
                    keyide_platform::ThemeKind::Light,
                    r##"{"themes":[{"name":"Plugin Test Theme","mode":"light","ide":{"scale":1.0,"palette":{"plugin-bg":"#101820"},"components":{"keyide.settings.content-bg":"plugin-bg"}}}]}"##,
                ),
            );
            keyide_platform::appearance::contribute_icon_theme(
                host,
                keyide_platform::appearance::IconThemePackage::new(
                    "plugin-icons",
                    "插件图标",
                    keyide_platform::ThemeKind::Dark,
                )
                .with_icon("settings", b"<svg id=\"plugin-icon\"/>".to_vec()),
            );
            keyide_platform::i18n::contribute(
                host,
                keyide_platform::i18n::MessageBundle::new("zh-CN")
                    .with_message("settings.appearance.title", "插件外观"),
            );
        }
    }

    #[gpui_kit::test]
    fn plugin_theme_icon_and_i18n_contributions_are_live(cx: &mut TestAppContext) {
        let (root, config) = temp_project("plugin");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config.clone(), &[&AppearancePlugin])
                .expect("装配");
        });
        let app = cx.update(|cx| keyide_ui::api::host::current_application(cx).expect("应用"));
        cx.read(|cx| {
            assert_eq!(
                crate::i18n::tr(cx, "settings.appearance.title").as_ref(),
                "插件外观",
                "插件消息包覆盖内置同 key"
            );
            let themes = available_themes(cx);
            assert!(themes.iter().any(|(name, _)| name == "Plugin Test Theme"));
            let icons = available_icon_themes(cx);
            assert!(icons.iter().any(|(id, _, _)| id == "plugin-icons"));
        });
        cx.update(|cx| {
            set_theme(&app, "Plugin Test Theme", cx).expect("切插件主题");
            set_icon_theme(&app, Some("plugin-icons"), cx).expect("切插件图标");
        });
        cx.read(|cx| {
            assert_eq!(crate::theme::theme(cx).name, "Plugin Test Theme");
            let bg = Rgba::from(crate::theme::settings(cx).content_bg);
            assert!((bg.r * 255.0 - 0x10 as f32).abs() <= 1.0);
            assert!((bg.g * 255.0 - 0x18 as f32).abs() <= 1.0);
            assert!((bg.b * 255.0 - 0x20 as f32).abs() <= 1.0);
            assert_eq!(
                crate::theme::icons::icon(cx, "settings").as_ref(),
                b"<svg id=\"plugin-icon\"/>"
            );
        });
        let _ = root;
    }
}
