//! 主题/图标元数据（UIF-2）：`ThemeTokenMetadata` / `IconDescriptor` / `IconSource`。
//!
//! 平台只保留中性描述符与扩展点，不依赖 gpui-kit/gpui；具体主题值/图标字节/渲染由
//! `keyide-ui::design` 与产品包提供。对应 IntelliJ `UIThemeMetadata`/`UIKeyMetadata`/
//! `IconDescriptor`/`IconPathPatcher`/`AllIcons`。

use std::fmt;

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 主题令牌值类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Color,
    Float,
    Integer,
    String,
    Boolean,
    Insets,
    Icon,
    Other,
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Color => "color",
            Self::Float => "float",
            Self::Integer => "integer",
            Self::String => "string",
            Self::Boolean => "boolean",
            Self::Insets => "insets",
            Self::Icon => "icon",
            Self::Other => "other",
        })
    }
}

/// 令牌作用域：UI 主题 / 编辑器配色 / 两者。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TokenScope {
    #[default]
    Ui,
    Editor,
    Both,
}

/// 主题 key 元数据（对应 IntelliJ `UIKeyMetadata`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeTokenMetadata {
    pub key: String,
    pub kind: TokenKind,
    pub description: String,
    pub source: String,
    pub since: Option<String>,
    pub deprecated: bool,
    pub deprecation_message: Option<String>,
    pub scope: TokenScope,
}

impl ThemeTokenMetadata {
    pub fn new(key: impl Into<String>, kind: TokenKind, description: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            kind,
            description: description.into(),
            source: String::new(),
            since: None,
            deprecated: false,
            deprecation_message: None,
            scope: TokenScope::Ui,
        }
    }

    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = source.into();
        self
    }

    pub fn with_since(mut self, since: impl Into<String>) -> Self {
        self.since = Some(since.into());
        self
    }

    pub fn deprecated(mut self, message: impl Into<String>) -> Self {
        self.deprecated = true;
        self.deprecation_message = Some(message.into());
        self
    }

    pub fn with_scope(mut self, scope: TokenScope) -> Self {
        self.scope = scope;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.key.trim().is_empty() {
            return Err("主题令牌 key 不能为空".to_string());
        }
        if self.description.trim().is_empty() {
            return Err(format!("主题令牌 {} 缺少描述", self.key));
        }
        if self.deprecated
            && self
                .deprecation_message
                .as_deref()
                .is_none_or(|message| message.trim().is_empty())
        {
            return Err(format!("废弃主题令牌 {} 缺少迁移说明", self.key));
        }
        Ok(())
    }
}

/// 图标来源（中性描述符；不读取文件系统）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconSource {
    /// 逻辑资源路径（由产品/图标包解析）。
    Path(String),
    /// 已加载的图标字节（产品包/图标主题贡献）。
    Bytes(Vec<u8>),
    /// 主题符号/图标名（由图标包或主题 patch 解析）。
    Symbol(String),
}

impl IconSource {
    pub fn path(path: impl Into<String>) -> Self {
        Self::Path(path.into())
    }

    pub fn bytes(bytes: impl Into<Vec<u8>>) -> Self {
        Self::Bytes(bytes.into())
    }

    pub fn symbol(symbol: impl Into<String>) -> Self {
        Self::Symbol(symbol.into())
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Path(path) => path.is_empty(),
            Self::Bytes(bytes) => bytes.is_empty(),
            Self::Symbol(symbol) => symbol.is_empty(),
        }
    }
}

/// 逻辑图标描述符（对应 IntelliJ `IconDescriptor`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconDescriptor {
    pub id: String,
    pub source: IconSource,
    pub dark_variant: Option<IconSource>,
    pub size: Option<u16>,
}

impl IconDescriptor {
    pub fn new(id: impl Into<String>, source: IconSource) -> Self {
        Self {
            id: id.into(),
            source,
            dark_variant: None,
            size: None,
        }
    }

    pub fn with_dark_variant(mut self, source: IconSource) -> Self {
        self.dark_variant = Some(source);
        self
    }

    pub fn with_size(mut self, size: u16) -> Self {
        self.size = Some(size);
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("图标 id 不能为空".to_string());
        }
        if self.source.is_empty() {
            return Err(format!("图标 {} 的来源为空", self.id));
        }
        Ok(())
    }
}

/// 主题令牌元数据扩展点（应用级）。
pub const THEME_TOKEN_METADATA_EP: ExtensionPoint<ThemeTokenMetadata> =
    ExtensionPoint::new("keyide.themeTokenMetadata", ExtensionArea::Application);

/// 逻辑图标描述符扩展点（应用级）。
pub const ICON_DESCRIPTOR_EP: ExtensionPoint<IconDescriptor> =
    ExtensionPoint::new("keyide.iconDescriptor", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&THEME_TOKEN_METADATA_EP)?;
    application.extensions().declare(&ICON_DESCRIPTOR_EP)
}

pub fn contribute_token_metadata(host: &mut PluginHost<'_>, metadata: ThemeTokenMetadata) {
    host.register_extension(&THEME_TOKEN_METADATA_EP, 0, metadata);
}

pub fn contribute_icon_descriptor(host: &mut PluginHost<'_>, descriptor: IconDescriptor) {
    host.register_extension(&ICON_DESCRIPTOR_EP, 0, descriptor);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{Plugin, PluginDescriptor};

    struct ThemeMetaPlugin;

    impl Plugin for ThemeMetaPlugin {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("theme-meta-plugin", "Theme Meta Plugin", "1.0")
        }

        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_token_metadata(
                host,
                ThemeTokenMetadata::new("Popup.background", TokenKind::Color, "弹出菜单底色")
                    .with_source("plugin")
                    .with_since("2026.3"),
            );
            contribute_icon_descriptor(
                host,
                IconDescriptor::new("plugin.settings", IconSource::path("icons/settings.svg"))
                    .with_dark_variant(IconSource::bytes(b"<svg/>".to_vec()))
                    .with_size(16),
            );
        }
    }

    #[test]
    fn metadata_validation_and_icon_descriptor_checks() {
        let ok = ThemeTokenMetadata::new("A.b", TokenKind::Color, "说明");
        assert!(ok.validate().is_ok());
        assert!(
            ThemeTokenMetadata::new(" ", TokenKind::Color, "说明")
                .validate()
                .is_err()
        );
        assert!(
            ThemeTokenMetadata::new("A.b", TokenKind::Color, "说明")
                .deprecated("用 A.c 替代")
                .validate()
                .is_ok()
        );
        assert!(
            IconDescriptor::new("icon", IconSource::bytes(Vec::new()))
                .validate()
                .is_err()
        );
        assert!(
            IconDescriptor::new("icon", IconSource::symbol("settings"))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn theme_metadata_and_icon_descriptors_flow_through_extension_points() {
        let app = Application::new(
            std::env::temp_dir().join(format!("keyide-platform-ui-theme-{}", std::process::id())),
        );
        declare_extensions(&app).expect("声明主题元数据 EP");
        let report = app.load_plugins(&[&ThemeMetaPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let tokens = app.extensions().items(&THEME_TOKEN_METADATA_EP);
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].value.key, "Popup.background");
        assert_eq!(tokens[0].value.kind, TokenKind::Color);
        let icons = app.extensions().items(&ICON_DESCRIPTOR_EP);
        assert_eq!(icons.len(), 1);
        assert_eq!(icons[0].value.id, "plugin.settings");
        assert_eq!(icons[0].value.size, Some(16));
    }
}
