//! 图标主题（INF-P1.5b）：内置深/浅两套 CLion expui 图标 + 插件 `ICON_THEME_PACKAGE_EP` 包。
//!
//! 渲染点通过 [`icon`] 按逻辑名取 SVG 字节（`Icon::data` 会复制进共享存储）；`None` 表示
//! 跟随界面主题的明暗，显式设置 `"light"` / `"dark"` / 插件主题 id 时独立生效。

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::ThemeMode;
use gpui_kit::{App, Global};
use keyide_platform::Application;
use keyide_platform::appearance::{ICON_THEME_PACKAGE_EP, IconThemePackage, ThemeKind};

use super::icon_table::ICON_TABLE;

/// 内置深色图标主题 id。
pub const DARK_ICON_THEME_ID: &str = "dark";
/// 内置浅色图标主题 id。
pub const LIGHT_ICON_THEME_ID: &str = "light";

#[derive(Clone)]
pub(crate) struct IconTheme {
    pub id: String,
    pub name: String,
    pub kind: ThemeKind,
    pub icons: BTreeMap<String, Arc<[u8]>>,
}

#[derive(Default)]
struct IconState {
    themes: Vec<IconTheme>,
    /// 用户显式选择的图标主题 id；`None` 表示跟随界面主题（由 `sync_to_theme_mode` 维护）。
    selection: Option<String>,
    active: String,
}

impl Global for IconState {}

/// 装载内置图标表 + 插件图标主题包，并按当前 `ThemeMode` 选定默认图标主题。
pub fn install(application: &Application, cx: &mut App) -> Vec<String> {
    let mut dark = IconTheme {
        id: DARK_ICON_THEME_ID.to_string(),
        name: "深色图标".to_string(),
        kind: ThemeKind::Dark,
        icons: BTreeMap::new(),
    };
    let mut light = IconTheme {
        id: LIGHT_ICON_THEME_ID.to_string(),
        name: "浅色图标".to_string(),
        kind: ThemeKind::Light,
        icons: BTreeMap::new(),
    };
    for asset in ICON_TABLE {
        dark.icons
            .insert(asset.key.to_string(), Arc::from(asset.dark));
        let light_bytes = asset.light.unwrap_or(asset.dark);
        light
            .icons
            .insert(asset.key.to_string(), Arc::from(light_bytes));
    }
    let mut themes = vec![dark, light];
    let mut failures = Vec::new();
    for entry in application.extensions().items(&ICON_THEME_PACKAGE_EP) {
        let package: &IconThemePackage = &entry.value;
        if package.id.trim().is_empty() {
            failures.push(format!(
                "插件 {} 的图标主题包缺少 id，已忽略",
                entry.plugin.0
            ));
            continue;
        }
        let mut icons = BTreeMap::new();
        for (key, bytes) in &package.icons {
            if key.trim().is_empty() {
                failures.push(format!(
                    "插件 {} 的图标主题 {} 含空图标名，已忽略该图标",
                    entry.plugin.0, package.id
                ));
                continue;
            }
            icons.insert(key.clone(), Arc::<[u8]>::from(bytes.as_slice()));
        }
        let theme = IconTheme {
            id: package.id.clone(),
            name: package.name.clone(),
            kind: package.kind,
            icons,
        };
        if let Some(slot) = themes.iter_mut().find(|existing| existing.id == theme.id) {
            *slot = theme;
        } else {
            themes.push(theme);
        }
    }
    let mode = cx.theme().mode;
    let active = default_icon_theme_id(&themes, mode);
    cx.set_global(IconState {
        themes,
        selection: None,
        active,
    });
    failures
}

fn default_icon_theme_id(themes: &[IconTheme], mode: ThemeMode) -> String {
    let wanted = if mode == ThemeMode::Dark {
        DARK_ICON_THEME_ID
    } else {
        LIGHT_ICON_THEME_ID
    };
    themes
        .iter()
        .find(|theme| theme.id == wanted)
        .or_else(|| themes.first())
        .map(|theme| theme.id.clone())
        .unwrap_or_default()
}

/// 切换用户图标主题选择；`None` 跟随当前界面主题。返回错误说明（未知 id 不生效）。
pub fn set_selection(selection: Option<&str>, cx: &mut App) -> Result<(), String> {
    let mode = cx.theme().mode;
    let state = cx.global_mut::<IconState>();
    if let Some(id) = selection {
        if !state.themes.iter().any(|theme| theme.id == id) {
            return Err(format!("找不到图标主题: {id}"));
        }
        state.selection = Some(id.to_string());
        state.active = id.to_string();
    } else {
        state.selection = None;
        state.active = default_icon_theme_id(&state.themes, mode);
    }
    Ok(())
}

/// 界面明暗主题切换后同步跟随态；显式选择保持不变。
pub fn sync_to_theme_mode(cx: &mut App) {
    let mode = cx.theme().mode;
    let state = cx.global_mut::<IconState>();
    if state.selection.is_none() {
        let wanted = if mode == ThemeMode::Dark {
            DARK_ICON_THEME_ID
        } else {
            LIGHT_ICON_THEME_ID
        };
        if state.themes.iter().any(|theme| theme.id == wanted) {
            state.active = wanted.to_string();
        }
    }
}

/// 当前生效图标主题 id（`dark` / `light` / 插件 id）。
pub fn active_id(cx: &App) -> String {
    cx.global::<IconState>().active.clone()
}

/// 可选图标主题（id、显示名、明暗倾向）。
pub fn available(cx: &App) -> Vec<(String, String, ThemeKind)> {
    cx.global::<IconState>()
        .themes
        .iter()
        .map(|theme| (theme.id.clone(), theme.name.clone(), theme.kind))
        .collect()
}

/// 当前参数下某逻辑图标的 SVG/图片字节。
pub fn icon(cx: &App, key: &str) -> Arc<[u8]> {
    let state = cx.global::<IconState>();
    if let Some(theme) = state.themes.iter().find(|theme| theme.id == state.active)
        && let Some(bytes) = theme.icons.get(key)
    {
        return bytes.clone();
    }
    // 未知 id / 缺键回退：当前激活主题 → 内置深色表。
    state
        .themes
        .iter()
        .find(|theme| theme.id == DARK_ICON_THEME_ID)
        .and_then(|theme| theme.icons.get(key))
        .cloned()
        .or_else(|| {
            ICON_TABLE
                .iter()
                .find(|asset| asset.key == key)
                .map(|asset| Arc::from(asset.dark))
        })
        .unwrap_or_else(|| Arc::from(&b""[..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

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
