//! 外观运行时（UIF-7 阶段 3y）：主题切换/语法配色/图标主题/i18n 的通用装配与持久化。
//!
//! 具体主题/图标/i18n 提供者由宿主通过 `AppearanceHost` 注入；通用层不出现产品主题数据。

use std::path::Path;
use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::{Theme as KitTheme, ThemeMode};
use gpui_kit::{App, Global};
use keyide_platform::i18n::DEFAULT_LOCALE;
use keyide_platform::{Application, ThemeKind};

use crate::settings::schema::{
    AppearanceSettings, load_appearance_settings, save_appearance_settings,
};

/// 安装 i18n 回调。
pub type InstallI18nFn = Rc<dyn Fn(&Application)>;
/// 安装主题回调。
pub type InstallThemeFn = Rc<dyn Fn(&Path, &Application, &mut App) -> Vec<String>>;
/// 安装图标主题回调。
pub type InstallIconsFn = Rc<dyn Fn(&Application, &mut App) -> Vec<String>>;
/// 可用主题查询回调。
pub type AvailableThemesFn = Rc<dyn Fn(&App) -> Vec<(String, ThemeMode)>>;
/// 当前主题名查询回调。
pub type CurrentThemeNameFn = Rc<dyn Fn(&App) -> String>;
/// 激活主题回调。
pub type ActivateThemeFn = Rc<dyn Fn(&str, &mut App) -> Result<ThemeMode, String>>;
/// 设置语法配色回调。
pub type SetSyntaxThemeFn = Rc<dyn Fn(Option<&str>, &mut App) -> Result<(), String>>;
/// 可用图标主题查询回调。
pub type AvailableIconThemesFn = Rc<dyn Fn(&App) -> Vec<(String, String, ThemeKind)>>;
/// 当前图标主题 id 查询回调。
pub type ActiveIconThemeFn = Rc<dyn Fn(&App) -> String>;
/// 设置图标主题回调。
pub type SetIconThemeFn = Rc<dyn Fn(Option<&str>, &mut App) -> Result<(), String>>;
/// 应用编辑器表面回调。
pub type ApplyEditorSurfaceFn = Rc<dyn Fn(&mut App)>;
/// 同步 overlay 偏移回调。
pub type SyncOverlayOffsetsFn = Rc<dyn Fn(&mut App)>;
/// 同步图标主题明暗回调。
pub type SyncIconsToThemeModeFn = Rc<dyn Fn(&mut App)>;
/// Reads the locale from a product-compatible settings store.
pub type ReadLocaleCompatibilityFn = Rc<dyn Fn(&Application) -> Option<String>>;
/// Persists the locale to a product-compatible settings store.
pub type WriteLocaleCompatibilityFn = Rc<dyn Fn(&Application, &str) -> Result<(), String>>;

/// 外观提供者宿主回调（产品注入）。
pub struct AppearanceHost {
    pub install_i18n: InstallI18nFn,
    pub install_theme: InstallThemeFn,
    pub install_icons: InstallIconsFn,
    pub available_themes: AvailableThemesFn,
    pub current_theme_name: CurrentThemeNameFn,
    pub activate_theme: ActivateThemeFn,
    pub set_syntax_theme: SetSyntaxThemeFn,
    pub available_icon_themes: AvailableIconThemesFn,
    pub active_icon_theme: ActiveIconThemeFn,
    pub set_icon_theme: SetIconThemeFn,
    pub apply_editor_surface: ApplyEditorSurfaceFn,
    pub sync_overlay_offsets: SyncOverlayOffsetsFn,
    pub sync_icons_to_theme_mode: SyncIconsToThemeModeFn,
    pub read_locale_compatibility: ReadLocaleCompatibilityFn,
    pub write_locale_compatibility: WriteLocaleCompatibilityFn,
}

struct AppearanceHostState(Option<Rc<AppearanceHost>>);

impl Global for AppearanceHostState {}

/// 安装外观提供者回调（宿主在启动外观装配前注入）。
pub fn install_appearance_host(cx: &mut App, host: AppearanceHost) {
    cx.set_global(AppearanceHostState(Some(Rc::new(host))));
}

fn appearance_host(cx: &App) -> Option<Rc<AppearanceHost>> {
    cx.try_global::<AppearanceHostState>()
        .and_then(|state| state.0.clone())
}

/// 启动装配外观：返回所有可报告的降级失败（坏主题文件、无效持久化值等）。
pub fn install(application: &Application, themes_dir: &Path, cx: &mut App) -> Vec<String> {
    let Some(host) = appearance_host(cx) else {
        return vec!["外观提供者未安装".to_string()];
    };
    (host.install_i18n)(application);
    let mut failures = (host.install_theme)(themes_dir, application, cx);
    failures.extend((host.install_icons)(application, cx));
    let mut settings = match load_appearance_settings(application) {
        Ok(settings) => settings,
        Err(error) => {
            failures.push(format!("读取外观设置失败: {error}"));
            AppearanceSettings::default()
        }
    };
    if settings.language.is_none() {
        settings.language = (host.read_locale_compatibility)(application);
    }
    failures.extend(apply_settings(application, &settings, cx));
    failures
}

/// 应用一组已校验/可能含失效项的外观设置；失效项回退默认并记入失败清单。
fn apply_settings(
    application: &Application,
    settings: &AppearanceSettings,
    cx: &mut App,
) -> Vec<String> {
    let Some(host) = appearance_host(cx) else {
        return vec!["外观提供者未安装".to_string()];
    };
    let mut failures = Vec::new();
    let themes = (host.available_themes)(cx);
    let current_theme_name = (host.current_theme_name)(cx);
    let theme_name = match settings.theme.as_deref() {
        Some(requested) => {
            if themes.iter().any(|(name, _)| name == requested) {
                Some(requested.to_string())
            } else {
                failures.push(format!("外观设置中的主题不存在: {requested}"));
                None
            }
        }
        None => Some(current_theme_name.clone()),
    };
    let theme_name = theme_name
        .or_else(|| themes.first().map(|(name, _)| name.clone()))
        .unwrap_or(current_theme_name);
    let target_mode = match (host.activate_theme)(&theme_name, cx) {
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
            if let Err(error) = (host.set_syntax_theme)(Some(name), cx) {
                failures.push(error);
                let _ = (host.set_syntax_theme)(None, cx);
            }
        }
        None => {
            let _ = (host.set_syntax_theme)(None, cx);
        }
    }
    if let Err(error) = (host.set_icon_theme)(settings.icon_theme.as_deref(), cx) {
        failures.push(error);
        let _ = (host.set_icon_theme)(None, cx);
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
    (host.sync_overlay_offsets)(cx);
    (host.apply_editor_surface)(cx);
    (host.sync_icons_to_theme_mode)(cx);
    cx.refresh_windows();
    failures
}

fn load_settings(application: &Application) -> AppearanceSettings {
    load_appearance_settings(application).unwrap_or_default()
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
pub fn available_themes(cx: &App) -> Vec<(String, ThemeMode)> {
    appearance_host(cx)
        .map(|host| (host.available_themes)(cx))
        .unwrap_or_default()
}

/// 可选图标主题（id、显示名、明暗倾向）。
pub fn available_icon_themes(cx: &App) -> Vec<(String, String, ThemeKind)> {
    appearance_host(cx)
        .map(|host| (host.available_icon_themes)(cx))
        .unwrap_or_default()
}

/// 当前生效图标主题 id。
pub fn active_icon_theme(cx: &App) -> String {
    appearance_host(cx)
        .map(|host| (host.active_icon_theme)(cx))
        .unwrap_or_default()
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

/// 切换界面主题（产品内置主题或插件主题），立即应用并持久化。
pub fn set_theme(application: &Application, name: &str, cx: &mut App) -> Result<(), String> {
    if !available_themes(cx)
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
    let host = appearance_host(cx).ok_or_else(|| "外观提供者未安装".to_string())?;
    if let Some(name) = name
        && !(host.available_themes)(cx)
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
        && !available_icon_themes(cx)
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
    let host = appearance_host(cx).ok_or_else(|| "外观提供者未安装".to_string())?;
    (host.write_locale_compatibility)(application, target)?;
    let mut settings = load_settings(application);
    settings.language = locale.map(str::to_string);
    persist_and_apply(application, settings, cx)
}
