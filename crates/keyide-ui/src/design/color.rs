//! 颜色工具（UIF-2）：`UiColor` / `NamedColor` / `ColorUtil` / `UiUtil`。

use gpui_kit::{Hsla, Rgba};

use super::theme::UITheme;

/// 通用 UI 颜色（包装 gpui-kit `Hsla`，组件只读 token/命名色）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiColor(pub Hsla);

impl UiColor {
    pub const fn new(hsla: Hsla) -> Self {
        Self(hsla)
    }

    pub fn from_hsla(hsla: Hsla) -> Self {
        Self(hsla)
    }

    pub fn from_rgba(rgba: Rgba) -> Self {
        Self(Hsla::from(rgba))
    }

    pub fn transparent() -> Self {
        Self(Hsla::transparent_black())
    }

    pub fn hsla(self) -> Hsla {
        self.0
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        let mut rgba = Rgba::from(self.0);
        rgba.a = alpha.clamp(0.0, 1.0);
        Self(Hsla::from(rgba))
    }

    pub fn rgba(self) -> Rgba {
        Rgba::from(self.0)
    }
}

impl From<Hsla> for UiColor {
    fn from(value: Hsla) -> Self {
        Self(value)
    }
}

impl From<UiColor> for Hsla {
    fn from(value: UiColor) -> Self {
        value.0
    }
}

/// 命名色：随当前主题解析（`ColorUtil.named` 等价）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NamedColor {
    Text,
    TextMuted,
    Accent,
    Background,
    Panel,
    Border,
    Error,
    Warning,
    Info,
    Custom(String),
}

impl NamedColor {
    pub fn key(&self) -> &str {
        match self {
            Self::Text => "named.text",
            Self::TextMuted => "named.textMuted",
            Self::Accent => "named.accent",
            Self::Background => "named.background",
            Self::Panel => "named.panel",
            Self::Border => "named.border",
            Self::Error => "named.error",
            Self::Warning => "named.warning",
            Self::Info => "named.info",
            Self::Custom(key) => key.as_str(),
        }
    }

    pub fn custom(key: impl Into<String>) -> Self {
        Self::Custom(key.into())
    }
}

/// 颜色工具（对应 IntelliJ `ColorUtil`）。
pub struct ColorUtil;

impl ColorUtil {
    /// 与 IntelliJ `ColorUtil.blendColorsInRgb(bg, fg, value)` 同式的 RGB 混合。
    pub fn blend(background: UiColor, foreground: UiColor, value: f32) -> UiColor {
        let bg = background.rgba();
        let fg = foreground.rgba();
        let t = value.clamp(0.0, 1.0);
        let blend = |b: f32, f: f32| -> f32 {
            ((b * b * (1.0 - t) + f * f * t).max(0.0).sqrt()).clamp(0.0, 1.0)
        };
        UiColor::from_rgba(Rgba {
            r: blend(bg.r, fg.r),
            g: blend(bg.g, fg.g),
            b: blend(bg.b, fg.b),
            a: 1.0,
        })
    }

    pub fn mix(a: UiColor, b: UiColor, value: f32) -> UiColor {
        Self::blend(a, b, value)
    }

    pub fn with_alpha(color: UiColor, alpha: f32) -> UiColor {
        color.with_alpha(alpha)
    }
}

/// UI 颜色解析入口（对应 IntelliJ `UIUtil`/`NamedColorUtil` 的最小实现）。
pub struct UiUtil;

impl UiUtil {
    pub fn color(theme: &UITheme, key: &str) -> Option<UiColor> {
        theme.color(key)
    }

    pub fn named(theme: &UITheme, name: &NamedColor) -> Option<UiColor> {
        theme.color(name.key())
    }

    pub fn named_or(theme: &UITheme, name: &NamedColor, fallback: UiColor) -> UiColor {
        Self::named(theme, name).unwrap_or(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Rgba;

    fn rgb(r: f32, g: f32, b: f32) -> UiColor {
        UiColor::from_rgba(Rgba { r, g, b, a: 1.0 })
    }

    #[test]
    fn blend_matches_rgb_sqrt_formula_and_alpha_clamps() {
        let blended = ColorUtil::blend(rgb(0.2, 0.4, 0.6), rgb(0.8, 0.6, 0.2), 0.5);
        let rgba = blended.rgba();
        let expected = ((0.2_f32 * 0.2 * 0.5 + 0.8 * 0.8 * 0.5).sqrt()).clamp(0.0, 1.0);
        assert!((rgba.r - expected).abs() < 0.001);
        assert!((rgba.a - 1.0).abs() < 0.001);
        let alpha = rgb(1.0, 0.0, 0.0).with_alpha(2.0).rgba();
        assert!((alpha.a - 1.0).abs() < 0.001);
        assert!(UiColor::transparent().rgba().a.abs() < 0.001);
    }

    #[test]
    fn named_colors_resolve_from_theme_keys() {
        let mut theme = UITheme::new("t", "T", keyide_platform::appearance::ThemeKind::Dark);
        theme = theme.with_color("named.text", rgb(1.0, 1.0, 1.0));
        let resolved = UiUtil::named(&theme, &NamedColor::Text).expect("命名色");
        assert!((resolved.rgba().r - 1.0).abs() < 0.001);
        assert!(UiUtil::named(&theme, &NamedColor::Accent).is_none());
        assert!(
            (UiUtil::named_or(&theme, &NamedColor::Accent, rgb(0.0, 0.0, 1.0))
                .rgba()
                .b
                - 1.0)
                .abs()
                < 0.001
        );
    }
}
