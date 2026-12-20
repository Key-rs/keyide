//! 尺寸/DPI 缩放（UIF-2）：`UiScale` / `UiMetrics` / `UiValue` / `UiInsets` / `UiBorders` / `CurrentTheme`。

use std::collections::BTreeMap;

use gpui_kit::{Hsla, Pixels, px};

use super::color::{NamedColor, UiColor, UiUtil};
use super::theme::UITheme;

/// DPI 缩放因子（对应 `JBUIScale`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiScale(pub f32);

impl Default for UiScale {
    fn default() -> Self {
        Self(1.0)
    }
}

impl UiScale {
    pub fn new(scale: f32) -> Self {
        Self(if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        })
    }

    /// 由 DPI 推导（96 DPI = 1.0）。
    pub fn from_dpi(dpi: f32) -> Self {
        Self::new(dpi / 96.0)
    }

    pub fn factor(self) -> f32 {
        self.0
    }

    pub fn scale(self, value: f32) -> f32 {
        value * self.0
    }

    pub fn scale_font(self, value: f32) -> f32 {
        value * self.0
    }
}

/// 尺寸度量工具（对应 `JBUI`）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiMetrics {
    pub scale: UiScale,
}

impl UiMetrics {
    pub fn new(scale: UiScale) -> Self {
        Self { scale }
    }

    /// 由系统 DPI 推导缩放（96 DPI = 1.0；非法值退化为 1.0）。
    pub fn from_dpi(dpi: f32) -> Self {
        Self::new(UiScale::new(dpi / 96.0))
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale.factor()
    }

    pub fn scaled(&self, value: f32) -> f32 {
        self.scale.scale(value)
    }

    pub fn px(&self, value: f32) -> Pixels {
        px(self.scaled(value))
    }

    pub fn font_size(&self, value: f32) -> f32 {
        self.scale.scale_font(value)
    }

    /// 行高：按字号缩放换算（相对行高倍数）。
    pub fn line_height(&self, font_size: f32, ratio: f32) -> f32 {
        self.font_size(font_size) * ratio.max(0.0)
    }

    pub fn insets(&self, top: f32, right: f32, bottom: f32, left: f32) -> UiInsets {
        UiInsets {
            top: self.scaled(top),
            right: self.scaled(right),
            bottom: self.scaled(bottom),
            left: self.scaled(left),
        }
    }

    pub fn border(&self, width: f32, color: UiColor) -> UiBorders {
        UiBorders {
            top: self.scaled(width),
            right: self.scaled(width),
            bottom: self.scaled(width),
            left: self.scaled(width),
            color,
        }
    }
}

/// 可缩放值（对应 `JBValue`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiValue {
    pub base: f32,
    pub scale: bool,
}

impl UiValue {
    pub const fn fixed(base: f32) -> Self {
        Self { base, scale: false }
    }

    pub const fn scaled(base: f32) -> Self {
        Self { base, scale: true }
    }

    pub fn get(&self, metrics: &UiMetrics) -> f32 {
        if self.scale {
            metrics.scaled(self.base)
        } else {
            self.base
        }
    }
}

/// 四边内边距（对应 `JBInsets`）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl UiInsets {
    pub fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

/// 边框（对应 `JBUI.Borders` 的轻量描述）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiBorders {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
    pub color: UiColor,
}

impl UiBorders {
    pub fn all(width: f32, color: UiColor) -> Self {
        Self {
            top: width,
            right: width,
            bottom: width,
            left: width,
            color,
        }
    }

    pub fn color(&self) -> Hsla {
        self.color.hsla()
    }
}

/// 当前主题 + 度量 + 命名色表（对应 `CurrentTheme` 的轻量上下文）。
#[derive(Clone, Debug)]
pub struct CurrentTheme {
    theme: UITheme,
    metrics: UiMetrics,
    named: BTreeMap<String, UiColor>,
}

impl CurrentTheme {
    pub fn new(theme: UITheme, metrics: UiMetrics) -> Self {
        Self {
            theme,
            metrics,
            named: BTreeMap::new(),
        }
    }

    pub fn theme(&self) -> &UITheme {
        &self.theme
    }

    pub fn metrics(&self) -> &UiMetrics {
        &self.metrics
    }

    pub fn with_named(mut self, name: NamedColor, color: UiColor) -> Self {
        self.named.insert(name.key().to_string(), color);
        self
    }

    pub fn color(&self, key: &str) -> Option<UiColor> {
        self.theme.color(key)
    }

    pub fn named(&self, name: &NamedColor) -> Option<UiColor> {
        self.named
            .get(name.key())
            .copied()
            .or_else(|| UiUtil::named(&self.theme, name))
    }

    pub fn named_or(&self, name: &NamedColor, fallback: UiColor) -> UiColor {
        self.named(name).unwrap_or(fallback)
    }

    pub fn insets(&self, top: f32, right: f32, bottom: f32, left: f32) -> UiInsets {
        self.metrics.insets(top, right, bottom, left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::appearance::ThemeKind;

    #[test]
    fn metrics_scale_values_insets_and_borders() {
        let metrics = UiMetrics::new(UiScale::new(2.0));
        assert_eq!(metrics.scaled(4.0), 8.0);
        assert_eq!(metrics.font_size(12.0), 24.0);
        assert_eq!(UiValue::scaled(10.0).get(&metrics), 20.0);
        assert_eq!(UiValue::fixed(10.0).get(&metrics), 10.0);
        let insets = metrics.insets(1.0, 2.0, 3.0, 4.0);
        assert_eq!(insets.horizontal(), 12.0);
        assert_eq!(insets.vertical(), 8.0);
        let border = metrics.border(1.0, UiColor::transparent());
        assert_eq!(border.top, 2.0);
        assert_eq!(UiScale::new(0.0).factor(), 1.0);
    }

    #[test]
    fn current_theme_resolves_theme_colors_and_named_overrides() {
        let theme =
            UITheme::new("t", "T", ThemeKind::Dark).with_color("panel", UiColor::transparent());
        let mut current = CurrentTheme::new(theme, UiMetrics::default());
        current = current.with_named(NamedColor::Accent, UiColor::transparent());
        assert!(current.color("panel").is_some());
        assert!(current.named(&NamedColor::Accent).is_some());
        assert!(current.named(&NamedColor::Text).is_none());
    }
}
