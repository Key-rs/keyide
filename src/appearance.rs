//! 外观运行时（INF-P1.5b）：主题切换/语法配色/图标主题/i18n 的装配与持久化。
//!
//! 启动顺序：插件装载完成后安装 i18n 消息包 → 主题文件/插件主题包 → 图标主题 →
//! 读取 `appearance.settings` 并应用。所有切换立即刷新所有窗口，并把选择写入应用级设置。

use std::path::Path;

use gpui_kit::App;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Theme as KitTheme;
use keyide_platform::Application;
use keyide_platform::i18n::DEFAULT_LOCALE;

use crate::settings_schema::{
    AppearanceSettings, load_appearance_settings, save_appearance_settings,
};

/// 启动装配外观：返回所有可报告的降级失败（坏主题文件、无效持久化值等）。
pub fn install(application: &Application, themes_dir: &Path, cx: &mut App) -> Vec<String> {
    crate::i18n::install(application);
    let mut failures = crate::theme::install_with_application(themes_dir, application, cx);
    failures.extend(crate::theme::icons::install(application, cx));
    let settings = match load_appearance_settings(application) {
        Ok(settings) => settings,
        Err(error) => {
            failures.push(format!("读取外观设置失败: {error}"));
            AppearanceSettings::default()
        }
    };
    failures.extend(apply_settings(application, &settings, cx));
    failures
}

/// 应用一组已校验/可能含失效项的外观设置；失效项回退默认并记入失败清单。
fn apply_settings(
    application: &Application,
    settings: &AppearanceSettings,
    cx: &mut App,
) -> Vec<String> {
    let mut failures = Vec::new();
    let themes = crate::theme::available(cx);
    let theme_name = match settings.theme.as_deref() {
        Some(requested) => {
            if themes.iter().any(|(name, _)| name == requested) {
                Some(requested.to_string())
            } else {
                failures.push(format!("外观设置中的主题不存在: {requested}"));
                None
            }
        }
        None => Some(crate::theme::theme(cx).name.clone()),
    };
    let theme_name = theme_name
        .or_else(|| themes.first().map(|(name, _)| name.clone()))
        .unwrap_or_else(|| crate::theme::theme(cx).name.clone());
    let target_mode = match crate::theme::activate_theme(&theme_name, cx) {
        Ok(mode) => Some(mode),
        Err(error) => {
            failures.push(error);
            None
        }
    };
    if let Some(mode) = target_mode
        && cx.theme().mode != mode
    {
        KitTheme::change(mode, None, cx);
    }
    match settings.syntax_theme.as_deref() {
        Some(name) => {
            if let Err(error) = crate::theme::set_syntax_theme(Some(name), cx) {
                failures.push(error);
                let _ = crate::theme::set_syntax_theme(None, cx);
            }
        }
        None => {
            let _ = crate::theme::set_syntax_theme(None, cx);
        }
    }
    if let Err(error) = crate::theme::icons::set_selection(settings.icon_theme.as_deref(), cx) {
        failures.push(error);
        let _ = crate::theme::icons::set_selection(None, cx);
    }
    let locale = settings
        .language
        .clone()
        .unwrap_or_else(|| DEFAULT_LOCALE.to_string());
    if application
        .i18n()
        .locales()
        .iter()
        .any(|available| available == &locale)
    {
        application.i18n().set_locale(locale);
    } else {
        failures.push(format!("外观设置中的界面语言不存在: {locale}"));
        application.i18n().set_locale(DEFAULT_LOCALE);
    }
    crate::app::sync_overlay_offsets(cx);
    crate::theme::apply_editor_surface(cx);
    crate::theme::icons::sync_to_theme_mode(cx);
    cx.refresh_windows();
    failures
}

fn load_settings(application: &Application) -> AppearanceSettings {
    match load_appearance_settings(application) {
        Ok(settings) => settings,
        Err(error) => {
            crate::debug_log::error(format!("读取外观设置失败，使用默认值: {error}"));
            AppearanceSettings::default()
        }
    }
}

fn persist_and_apply(
    application: &Application,
    settings: AppearanceSettings,
    cx: &mut App,
) -> Result<(), String> {
    save_appearance_settings(application, &settings)
        .map_err(|error| format!("保存外观设置失败: {error}"))?;
    let failures = apply_settings(application, &settings, cx);
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("；"))
    }
}

/// 可选界面主题（名称、明暗模式）。
pub fn available_themes(cx: &App) -> Vec<(String, gpui_kit::component::ThemeMode)> {
    crate::theme::available(cx)
}

/// 可选图标主题（id、显示名、明暗倾向）。
pub fn available_icon_themes(cx: &App) -> Vec<(String, String, keyide_platform::ThemeKind)> {
    crate::theme::icons::available(cx)
}

/// 当前生效图标主题 id。
pub fn active_icon_theme(cx: &App) -> String {
    crate::theme::icons::active_id(cx)
}

/// 可选界面语言（当前已装载 locale 列表）。
pub fn available_languages(application: &Application) -> Vec<String> {
    application.i18n().locales()
}

/// 当前界面语言。
pub fn current_language(application: &Application) -> String {
    application.i18n().locale()
}

/// 当前持久化的主题/语法/图标/语言设置快照（供设置页高亮当前选择）。
pub fn current_settings(application: &Application) -> AppearanceSettings {
    load_settings(application)
}

/// 切换界面主题（CLion Islands Dark/Light 或插件主题），立即应用并持久化。
pub fn set_theme(application: &Application, name: &str, cx: &mut App) -> Result<(), String> {
    if !crate::theme::available(cx)
        .iter()
        .any(|(available, _)| available == name)
    {
        return Err(format!("找不到主题: {name}"));
    }
    let mut settings = load_settings(application);
    settings.theme = Some(name.to_string());
    persist_and_apply(application, settings, cx)
}

/// 切换独立语法配色方案；`None` 跟随界面主题。
pub fn set_syntax_theme(
    application: &Application,
    name: Option<&str>,
    cx: &mut App,
) -> Result<(), String> {
    if let Some(name) = name
        && !crate::theme::available(cx)
            .iter()
            .any(|(available, _)| available == name)
    {
        return Err(format!("找不到语法配色方案: {name}"));
    }
    let mut settings = load_settings(application);
    settings.syntax_theme = name.map(str::to_string);
    persist_and_apply(application, settings, cx)
}

/// 切换图标主题；`None` 跟随界面明暗，`"dark"`/`"light"`/插件图标主题 id 为显式选择。
pub fn set_icon_theme(
    application: &Application,
    selection: Option<&str>,
    cx: &mut App,
) -> Result<(), String> {
    if let Some(id) = selection
        && !crate::theme::icons::available(cx)
            .iter()
            .any(|(available, _, _)| available == id)
    {
        return Err(format!("找不到图标主题: {id}"));
    }
    let mut settings = load_settings(application);
    settings.icon_theme = selection.map(str::to_string);
    persist_and_apply(application, settings, cx)
}

/// 切换界面语言；`None` 回到默认 `zh-CN`（内置文案默认语言）。
pub fn set_language(
    application: &Application,
    locale: Option<&str>,
    cx: &mut App,
) -> Result<(), String> {
    let target = locale.unwrap_or(DEFAULT_LOCALE);
    if !application
        .i18n()
        .locales()
        .iter()
        .any(|available| available == target)
    {
        return Err(format!("找不到界面语言: {target}"));
    }
    let mut settings = load_settings(application);
    settings.language = locale.map(str::to_string);
    persist_and_apply(application, settings, cx)
}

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
        let app = cx.update(|cx| crate::kernel::application(cx).unwrap().clone());
        cx.read(|cx| {
            assert_eq!(crate::theme::theme(cx).name, "CLion Islands Dark");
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
            set_theme(&app, "CLion Islands Light", cx).expect("切换浅色主题");
        });
        cx.read(|cx| {
            assert_eq!(crate::theme::theme(cx).name, "CLion Islands Light");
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
        assert_eq!(saved.theme.as_deref(), Some("CLion Islands Light"));

        // 语法配色可独立于界面主题：浅色界面 + 深色语法。
        cx.update(|cx| {
            set_syntax_theme(&app, Some("CLion Islands Dark"), cx).expect("独立语法配色");
        });
        cx.read(|cx| {
            assert_eq!(crate::theme::theme(cx).name, "CLion Islands Light");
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
            set_theme(&app, "CLion Islands Dark", cx).expect("切回深色");
            set_icon_theme(&app, None, cx).expect("图标跟随主题");
        });
        cx.read(|cx| {
            assert_eq!(cx.theme().mode, ThemeMode::Dark);
            assert_eq!(active_icon_theme(cx), "dark");
        });
        cx.update(|cx| {
            set_theme(&app, "CLion Islands Light", cx).unwrap();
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
        let app = cx.update(|cx| crate::kernel::application(cx).unwrap().clone());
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
