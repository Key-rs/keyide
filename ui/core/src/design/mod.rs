//! 通用设计系统（UIF-2）：主题/Laf/颜色/缩放/图标/编辑器配色元数据。
//!
//! 不含产品名称、主题 JSON 值或图标资产；产品通过 `UITheme`/`IconDescriptor`/EP 提供数据。

pub mod appearance;
pub mod color;
pub mod content;
pub mod editor_colors;
pub mod gradient;
pub mod icons;
pub mod metrics;
pub mod system;
pub mod theme;
pub mod tokens;

pub use color::{
    ColorUtil, DarculaUIUtil, NamedColor, UiColor, UiFocusRing, UiGradient, UiShadow, UiUtil,
};
pub use content::{
    StatusBarContent, StatusBarProductItem, TitleBarContent, TitleBarIcons,
    current_status_bar_content, current_title_bar_content, install_status_bar_content,
    install_title_bar_content,
};
pub use editor_colors::{
    EditorColorsManager, EditorColorsScheme, TextAttributes, TextAttributesKey,
};
pub(crate) use gradient::home_gradient_params;
pub use gradient::{
    SolidTitleBarGradientProvider, TitleBarGradientParams, TitleBarGradientProvider,
    current_title_bar_gradient, install_title_bar_gradient_provider, open_gradient_params,
};
pub use icons::{
    AllIcons, CurrentColorPatcher, FileIconColorProvider, FileIconProvider, IconLoader,
    IconPathPatcher, IconRegistry, IconThemeMetadata, SvgColorPatcher, current_file_icon,
    current_file_icon_color, current_icon, install_current_icons, install_file_icon_color_provider,
    install_file_icon_provider,
};
pub use metrics::{CurrentTheme, UiBorders, UiInsets, UiMetrics, UiScale, UiValue};
pub use system::{
    ColorSchemePreference, SystemAccent, SystemAppearanceProvider, SystemAppearanceSnapshot,
    current_system_appearance, effective_theme_kind, install_system_appearance_provider,
};
pub use theme::{
    LafManager, ThemeError, ThemeMetadataRegistry, ThemeMetadataReport, ThemeSubscription, UITheme,
    UIThemeBean, UIThemeLookAndFeelInfo, UIThemeProviderListManager, UiThemeProvider,
};
pub use tokens::*;
