//! 外观扩展契约（INF-P1.5b）：主题包与图标主题包。
//!
//! 插件只需贡献中性的描述符/字节，不依赖 GPUI；产品 UI 层负责把主题 JSON 解析成令牌
//! 并把图标字节注册进图标主题表。未贡献时产品内置深/浅两套 CLion Islands 主题。

use std::collections::BTreeMap;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeKind {
    Dark,
    Light,
}

/// 一份可由插件贡献的主题文件（同产品主题 JSON 格式，至少包含 `ide` 段）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemePackage {
    pub id: String,
    pub name: String,
    pub kind: ThemeKind,
    /// 完整主题 JSON 文本（与 `themes/*.json` 同构）。
    pub source: String,
}

impl ThemePackage {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: ThemeKind,
        source: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            source: source.into(),
        }
    }
}

/// 一套图标主题：逻辑图标名（如 `settings`）到 SVG/图片字节。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconThemePackage {
    pub id: String,
    pub name: String,
    pub kind: ThemeKind,
    pub icons: BTreeMap<String, Vec<u8>>,
}

impl IconThemePackage {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: ThemeKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            icons: BTreeMap::new(),
        }
    }

    pub fn with_icon(mut self, key: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        self.icons.insert(key.into(), bytes.into());
        self
    }
}

/// 应用级主题包扩展点。
pub const THEME_PACKAGE_EP: ExtensionPoint<ThemePackage> =
    ExtensionPoint::new("keyide.theme.package", ExtensionArea::Application);

/// 应用级图标主题包扩展点。
pub const ICON_THEME_PACKAGE_EP: ExtensionPoint<IconThemePackage> =
    ExtensionPoint::new("keyide.iconTheme.package", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&THEME_PACKAGE_EP)?;
    application.extensions().declare(&ICON_THEME_PACKAGE_EP)
}

pub fn contribute_theme(host: &mut PluginHost<'_>, package: ThemePackage) {
    host.register_extension(&THEME_PACKAGE_EP, 0, package);
}

pub fn contribute_icon_theme(host: &mut PluginHost<'_>, package: IconThemePackage) {
    host.register_extension(&ICON_THEME_PACKAGE_EP, 0, package);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};
    use std::path::PathBuf;

    struct AppearancePlugin;

    impl Plugin for AppearancePlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("appearance-plugin", "Appearance Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_theme(
                host,
                ThemePackage::new("plugin-dusk", "Plugin Dusk", ThemeKind::Dark, "{}"),
            );
            contribute_icon_theme(
                host,
                IconThemePackage::new("plugin-icons", "Plugin Icons", ThemeKind::Light)
                    .with_icon("settings", b"<svg/>".to_vec()),
            );
        }
    }

    #[test]
    fn plugin_theme_and_icon_packages_round_trip_through_extension_points() {
        let app = Application::new(PathBuf::from("target/test-tmp/platform-appearance"));
        declare_extensions(&app).expect("声明外观扩展点");
        assert!(declare_extensions(&app).is_err(), "重复声明应被扩展点拒绝");
        let report = app.load_plugins(&[&AppearancePlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let themes = app.extensions().items(&THEME_PACKAGE_EP);
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].value.id, "plugin-dusk");
        assert_eq!(themes[0].value.kind, ThemeKind::Dark);
        assert_eq!(themes[0].value.source, "{}");
        let icons = app.extensions().items(&ICON_THEME_PACKAGE_EP);
        assert_eq!(icons.len(), 1);
        assert_eq!(icons[0].value.id, "plugin-icons");
        assert_eq!(icons[0].value.kind, ThemeKind::Light);
        assert_eq!(
            icons[0].value.icons.get("settings").map(Vec::as_slice),
            Some(&b"<svg/>"[..])
        );
    }
}
