//! 颜色工具（UIF-2）：`UiColor` / `NamedColor` / `ColorUtil` / `UiUtil`。

use gpui_kit::{Hsla, Rgba};

use super::metrics::UiMetrics;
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

    /// 从 0..=255 的 sRGB/alpha 构造颜色。
    pub fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::from_rgba(Rgba {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        })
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

    /// 输出 0..=255 的 RGBA。
    pub fn to_rgba8(self) -> [u8; 4] {
        let rgba = self.rgba();
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        [
            channel(rgba.r),
            channel(rgba.g),
            channel(rgba.b),
            channel(rgba.a),
        ]
    }

    /// 输出 `#RRGGBB`（alpha=255 时）或 `#RRGGBBAA`。
    pub fn to_hex(self) -> String {
        let [r, g, b, a] = self.to_rgba8();
        if a == 255 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
    }

    /// 调整 HSL 亮度（delta 可为负），保留色相/饱和度/alpha。
    pub fn with_lightness_delta(self, delta: f32) -> Self {
        let mut hsla = self.0;
        hsla.l = (hsla.l + delta).clamp(0.0, 1.0);
        Self(hsla)
    }

    pub fn lighten(self, amount: f32) -> Self {
        self.with_lightness_delta(amount.max(0.0))
    }

    pub fn darken(self, amount: f32) -> Self {
        self.with_lightness_delta(-amount.max(0.0))
    }

    /// WCAG 2.x 相对亮度（sRGB 线性化；alpha 不参与）。
    pub fn relative_luminance(self) -> f32 {
        let rgba = self.rgba();
        let linear = |channel: f32| {
            let value = channel.clamp(0.0, 1.0);
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgba.r) + 0.7152 * linear(rgba.g) + 0.0722 * linear(rgba.b)
    }

    /// 两色对比度（1.0..=21.0）。
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let a = self.relative_luminance();
        let b = other.relative_luminance();
        let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };
        (lighter + 0.05) / (darker + 0.05)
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

    /// 把半透明前景按 source-over 合到不透明背景上。
    pub fn alpha_composite(foreground: UiColor, background: UiColor) -> UiColor {
        let fg = foreground.rgba();
        let bg = background.rgba();
        let out_a = fg.a + bg.a * (1.0 - fg.a);
        if out_a <= f32::EPSILON {
            return UiColor::transparent();
        }
        let channel = |f: f32, b: f32| -> f32 { (f * fg.a + b * bg.a * (1.0 - fg.a)) / out_a };
        UiColor::from_rgba(Rgba {
            r: channel(fg.r, bg.r),
            g: channel(fg.g, bg.g),
            b: channel(fg.b, bg.b),
            a: out_a,
        })
    }

    pub fn contrast_ratio(a: UiColor, b: UiColor) -> f32 {
        a.contrast_ratio(b)
    }

    /// 在高对比度的浅色/深色候选前景中选与背景对比度更高者（平局取浅色）。
    pub fn readable_foreground(background: UiColor, light: UiColor, dark: UiColor) -> UiColor {
        if background.contrast_ratio(light) >= background.contrast_ratio(dark) {
            light
        } else {
            dark
        }
    }

    pub fn lighten(color: UiColor, amount: f32) -> UiColor {
        color.lighten(amount)
    }

    pub fn darken(color: UiColor, amount: f32) -> UiColor {
        color.darken(amount)
    }

    pub fn to_hex(color: UiColor) -> String {
        color.to_hex()
    }
}

/// 焦点环描述（宽度/偏移/圆角由 DPI 度量缩放，颜色来自主题）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiFocusRing {
    pub color: UiColor,
    pub width: f32,
    pub offset: f32,
    pub radius: f32,
}

/// 阴影描述（颜色 alpha 由层级派生）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiShadow {
    pub color: UiColor,
    pub offset_y: f32,
    pub blur: f32,
    pub spread: f32,
}

/// 线性渐变色标（采样走 `ColorUtil::blend`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiGradient {
    pub start: UiColor,
    pub end: UiColor,
    pub angle_degrees: f32,
}

impl UiGradient {
    pub fn new(start: UiColor, end: UiColor, angle_degrees: f32) -> Self {
        Self {
            start,
            end,
            angle_degrees,
        }
    }

    pub fn sample(&self, t: f32) -> UiColor {
        ColorUtil::blend(self.start, self.end, t.clamp(0.0, 1.0))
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

    /// 按候选命名色链依次回退（命名色继承/主题缺 key 兜底）。
    pub fn named_chain(theme: &UITheme, names: &[NamedColor]) -> Option<UiColor> {
        names.iter().find_map(|name| Self::named(theme, name))
    }

    /// 主题表面色（background → panel → 透明兜底）。
    pub fn surface(theme: &UITheme) -> UiColor {
        Self::named_chain(theme, &[NamedColor::Background, NamedColor::Panel])
            .unwrap_or_else(UiColor::transparent)
    }

    /// 主题面板色（panel → background 兜底）。
    pub fn panel(theme: &UITheme) -> UiColor {
        Self::named_chain(theme, &[NamedColor::Panel, NamedColor::Background])
            .unwrap_or_else(UiColor::transparent)
    }

    /// 主题强调/焦点色（accent → focus → info 兜底）。
    pub fn accent(theme: &UITheme) -> UiColor {
        Self::named_chain(
            theme,
            &[
                NamedColor::Accent,
                NamedColor::Custom("named.focus".to_string()),
                NamedColor::Info,
            ],
        )
        .unwrap_or_else(UiColor::transparent)
    }

    /// 主题默认文本色（text → 透明兜底）。
    pub fn text(theme: &UITheme) -> UiColor {
        Self::named(theme, &NamedColor::Text).unwrap_or_else(UiColor::transparent)
    }

    /// 主题弱化文本色（textMuted → text 兜底）。
    pub fn muted_text(theme: &UITheme) -> UiColor {
        Self::named_chain(theme, &[NamedColor::TextMuted, NamedColor::Text])
            .unwrap_or_else(UiColor::transparent)
    }

    /// 主题描边色（border → textMuted 兜底）。
    pub fn border(theme: &UITheme) -> UiColor {
        Self::named_chain(theme, &[NamedColor::Border, NamedColor::TextMuted])
            .unwrap_or_else(UiColor::transparent)
    }

    /// 选中行底色（named.selected → panel 与 accent 35% 混合）。
    pub fn selection(theme: &UITheme) -> UiColor {
        theme
            .color("named.selected")
            .unwrap_or_else(|| ColorUtil::blend(Self::panel(theme), Self::accent(theme), 0.35))
    }

    /// 悬停底色（named.hover → panel 与 text 8% 混合）。
    pub fn hover(theme: &UITheme) -> UiColor {
        theme
            .color("named.hover")
            .unwrap_or_else(|| ColorUtil::blend(Self::panel(theme), Self::text(theme), 0.08))
    }

    /// 按下底色（named.pressed → panel 与 text 16% 混合）。
    pub fn pressed(theme: &UITheme) -> UiColor {
        theme
            .color("named.pressed")
            .unwrap_or_else(|| ColorUtil::blend(Self::panel(theme), Self::text(theme), 0.16))
    }

    /// 禁用前景色（named.disabled → textMuted 与 panel 45% 混合）。
    pub fn disabled_foreground(theme: &UITheme) -> UiColor {
        theme
            .color("named.disabled")
            .unwrap_or_else(|| ColorUtil::blend(Self::muted_text(theme), Self::panel(theme), 0.45))
    }

    /// 焦点色（accent → info → text 兜底）。
    pub fn focus(theme: &UITheme) -> UiColor {
        Self::accent(theme)
    }
}

/// 通用 Swing/IntelliJ 风格绘制辅助（对应 `DarculaUIUtil`/`GrayFilter` 等的 Rust 等价）。
pub struct DarculaUIUtil;

impl DarculaUIUtil {
    /// 焦点环：颜色取主题强调色，宽度/偏移/圆角按 DPI 度量。
    pub fn focus_ring(theme: &UITheme, metrics: &UiMetrics) -> UiFocusRing {
        UiFocusRing {
            color: UiUtil::focus(theme),
            width: metrics.scaled(1.5),
            offset: metrics.scaled(1.0),
            radius: metrics.scaled(4.0),
        }
    }

    /// 输入框描边：错误 > 聚焦 > 常规。
    pub fn outline_color(theme: &UITheme, focused: bool, error: bool) -> UiColor {
        if error {
            Self::error(theme)
        } else if focused {
            UiUtil::focus(theme)
        } else {
            UiUtil::border(theme)
        }
    }

    pub fn error(theme: &UITheme) -> UiColor {
        Self::status(theme, NamedColor::Error)
    }

    pub fn warning(theme: &UITheme) -> UiColor {
        Self::status(theme, NamedColor::Warning)
    }

    fn status(theme: &UITheme, name: NamedColor) -> UiColor {
        UiUtil::named_chain(theme, &[name, NamedColor::Accent, NamedColor::Text])
            .unwrap_or_else(UiColor::transparent)
    }

    /// 禁用态颜色：按主题禁用前景色与给定底色的混合派生。
    pub fn disabled(theme: &UITheme, base: UiColor) -> UiColor {
        ColorUtil::blend(base, UiUtil::disabled_foreground(theme), 0.55)
    }

    /// 选中态背景（`selection` 与底色的混合，焦点/非焦点两种强度）。
    pub fn selected_background(theme: &UITheme, base: UiColor, focused: bool) -> UiColor {
        let weight = if focused { 0.65 } else { 0.45 };
        ColorUtil::blend(base, UiUtil::selection(theme), weight)
    }

    /// 分层阴影：alpha 随层级递增，偏移/模糊按 DPI 缩放。
    pub fn shadow(theme: &UITheme, metrics: &UiMetrics, level: u8) -> UiShadow {
        let level = level.min(4) as f32;
        let base = theme
            .color("named.shadow")
            .unwrap_or_else(UiColor::transparent);
        let alpha = (0.18 + level * 0.1).min(0.6);
        UiShadow {
            color: base.with_alpha(alpha),
            offset_y: metrics.scaled(1.0 + level),
            blur: metrics.scaled(2.0 + level * 2.0),
            spread: 0.0,
        }
    }

    /// 渐变描述（供标题栏/强调条等绘制）。
    pub fn gradient(start: UiColor, end: UiColor, angle_degrees: f32) -> UiGradient {
        UiGradient::new(start, end, angle_degrees)
    }

    /// 在背景上选择可读前景（浅色/深色候选取对比度高者）。
    pub fn readable_on(background: UiColor, light: UiColor, dark: UiColor) -> UiColor {
        ColorUtil::readable_foreground(background, light, dark)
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

    fn island_theme(dark: bool) -> UITheme {
        use crate::design::metrics::{UiMetrics, UiScale};
        let _ = (
            std::any::type_name::<UiMetrics>(),
            std::any::type_name::<UiScale>(),
        );
        let theme_kind = if dark {
            keyide_platform::appearance::ThemeKind::Dark
        } else {
            keyide_platform::appearance::ThemeKind::Light
        };
        let color = |hex: &str| {
            let bytes = parse_hex(hex);
            UiColor::from_rgba8(bytes[0], bytes[1], bytes[2], 255)
        };
        let mut theme = UITheme::new(if dark { "dark" } else { "light" }, "Islands", theme_kind);
        // 令牌值取自主题 JSON palette（dark: gray-10/20/30/40/130/80, blue-80/50/red-100；
        // light: gray-160/150/140/130/60/80, blue-80/50/red）。
        let (bg, panel, border, text, muted, accent, selected, error) = if dark {
            (
                "#1E1F22", "#2B2D30", "#393B40", "#DFE1E5", "#868A91", "#3871E1", "#2A4371",
                "#F57E84",
            )
        } else {
            (
                "#F7F8F9", "#FFFFFF", "#DDDFE4", "#1E1F22", "#5A5D63", "#3871E1", "#D0DFFE",
                "#C54E58",
            )
        };
        for (key, value) in [
            ("named.background", bg),
            ("named.panel", panel),
            ("named.border", border),
            ("named.text", text),
            ("named.textMuted", muted),
            ("named.accent", accent),
            ("named.selected", selected),
            ("named.error", error),
        ] {
            theme = theme.with_color(key, color(value));
        }
        theme
    }

    fn parse_hex(hex: &str) -> [u8; 3] {
        let raw = hex.trim_start_matches('#');
        [
            u8::from_str_radix(&raw[0..2], 16).unwrap(),
            u8::from_str_radix(&raw[2..4], 16).unwrap(),
            u8::from_str_radix(&raw[4..6], 16).unwrap(),
        ]
    }

    #[test]
    fn color_composition_contrast_and_hex_roundtrip_use_measured_formulas() {
        let red = UiColor::from_rgba8(200, 40, 40, 128);
        let slate = UiColor::from_rgba8(30, 31, 34, 255);
        let composed = ColorUtil::alpha_composite(red, slate).to_rgba8();
        // source-over: r = (200*128 + 30*127)/255 ≈ 115
        assert_eq!(composed[3], 255);
        assert!((composed[0] as i32 - 115).abs() <= 1, "{composed:?}");
        assert!((composed[1] as i32 - 35).abs() <= 1, "{composed:?}");
        let opaque = ColorUtil::alpha_composite(UiColor::from_rgba8(10, 20, 30, 255), slate);
        assert_eq!(opaque.to_rgba8(), [10, 20, 30, 255]);
        assert_eq!(
            UiColor::from_rgba8(0x38, 0x71, 0xE1, 255).to_hex(),
            "#3871E1"
        );
        assert_eq!(UiColor::from_rgba8(1, 2, 3, 0x80).to_hex(), "#01020380");
        assert_eq!(UiColor::transparent().to_rgba8()[3], 0);

        // WCAG 对比度：纯黑/纯白 = 21:1
        let black = UiColor::from_rgba8(0, 0, 0, 255);
        let white = UiColor::from_rgba8(255, 255, 255, 255);
        assert!((black.contrast_ratio(white) - 21.0).abs() < 0.01);
        assert_eq!(
            ColorUtil::readable_foreground(black, white, black).to_rgba8(),
            [255, 255, 255, 255]
        );
        assert_eq!(
            ColorUtil::readable_foreground(white, white, black).to_rgba8(),
            [0, 0, 0, 255]
        );
        let lightened = black.lighten(0.2).to_rgba8();
        assert!(lightened[0] > 0);
        assert!(white.darken(0.25).relative_luminance() < 1.0);
    }

    #[test]
    fn ui_util_named_chain_and_darcula_helpers_follow_dark_and_light_tokens() {
        use crate::design::UiScale;
        for dark in [true, false] {
            let theme = island_theme(dark);
            assert_eq!(
                UiUtil::named_chain(
                    &theme,
                    &[NamedColor::Custom("missing".into()), NamedColor::Text]
                )
                .map(UiColor::to_hex)
                .as_deref(),
                Some(if dark { "#DFE1E5" } else { "#1E1F22" })
            );
            assert_eq!(UiUtil::accent(&theme).to_hex(), "#3871E1");
            assert_eq!(UiUtil::focus(&theme).to_hex(), "#3871E1");
            // 明暗主题表面/面板/文本确实不同
            let other = island_theme(!dark);
            assert_ne!(
                UiUtil::surface(&theme).to_hex(),
                UiUtil::surface(&other).to_hex()
            );
            if !dark {
                assert_eq!(UiUtil::surface(&theme).to_hex(), "#F7F8F9");
                assert_eq!(UiUtil::panel(&theme).to_hex(), "#FFFFFF");
            } else {
                assert_eq!(UiUtil::surface(&theme).to_hex(), "#1E1F22");
                assert_eq!(UiUtil::text(&theme).to_hex(), "#DFE1E5");
                assert_eq!(UiUtil::muted_text(&theme).to_hex(), "#868A91");
            }

            let metrics_1x = UiMetrics::new(UiScale::new(1.0));
            let metrics_2x = UiMetrics::from_dpi(192.0);
            let ring = DarculaUIUtil::focus_ring(&theme, &metrics_1x);
            assert_eq!(ring.color.to_hex(), "#3871E1");
            assert_eq!(ring.width, 1.5);
            assert_eq!(ring.offset, 1.0);
            assert_eq!(ring.radius, 4.0);
            let ring_2x = DarculaUIUtil::focus_ring(&theme, &metrics_2x);
            assert_eq!(ring_2x.width, 3.0);
            assert_eq!(ring_2x.radius, 8.0);
            assert_eq!(metrics_1x.line_height(12.0, 1.5), 18.0);

            assert_eq!(
                DarculaUIUtil::outline_color(&theme, false, false).to_hex(),
                UiUtil::border(&theme).to_hex()
            );
            assert_eq!(
                DarculaUIUtil::outline_color(&theme, true, false).to_hex(),
                "#3871E1"
            );
            assert_eq!(
                DarculaUIUtil::outline_color(&theme, false, true),
                UiUtil::named(&theme, &NamedColor::Error).unwrap()
            );
            let base = UiUtil::surface(&theme);
            let disabled = DarculaUIUtil::disabled(&theme, base);
            assert_ne!(disabled.to_hex(), base.to_hex());
            let selected_focus = DarculaUIUtil::selected_background(&theme, base, true);
            let selected_blur = DarculaUIUtil::selected_background(&theme, base, false);
            assert_ne!(selected_focus.to_hex(), selected_blur.to_hex());
            let shadow_low = DarculaUIUtil::shadow(&theme, &metrics_1x, 0);
            let shadow_high = DarculaUIUtil::shadow(&theme, &metrics_1x, 3);
            assert!(shadow_high.blur > shadow_low.blur);
            assert!(shadow_high.color.rgba().a > shadow_low.color.rgba().a);
            let gradient =
                DarculaUIUtil::gradient(UiUtil::surface(&theme), UiUtil::accent(&theme), 90.0);
            assert_eq!(
                gradient.sample(0.0).to_hex(),
                UiUtil::surface(&theme).to_hex()
            );
            assert_eq!(
                gradient.sample(1.0).to_hex(),
                UiUtil::accent(&theme).to_hex()
            );
            assert_eq!(gradient.angle_degrees, 90.0);
            assert_eq!(
                DarculaUIUtil::readable_on(
                    UiUtil::surface(&theme),
                    UiColor::from_rgba8(255, 255, 255, 255),
                    UiColor::from_rgba8(0, 0, 0, 255)
                )
                .to_hex()
                .len(),
                7
            );
            let _ = DarculaUIUtil::warning(&theme);
        }
    }

    #[test]
    fn component_state_matrix_stays_bound_to_dark_and_light_theme_tokens() {
        use crate::components::{UiComponentStyle, UiState};
        use crate::design::UiScale;
        for dark in [true, false] {
            let theme = island_theme(dark);
            let metrics = UiMetrics::new(UiScale::new(1.0));
            let style = UiComponentStyle::from_theme(&theme, &metrics);
            assert_eq!(style.accent.to_hex(), UiUtil::accent(&theme).to_hex());
            assert_eq!(style.text.to_hex(), UiUtil::text(&theme).to_hex());
            assert_eq!(style.border.to_hex(), UiUtil::border(&theme).to_hex());
            assert_eq!(
                style.selected_background.to_hex(),
                UiUtil::selection(&theme).to_hex()
            );
            let default = style.resolve_state(UiState::Default);
            let focus = style.resolve_state(UiState::Focus);
            let error = style.resolve_state(UiState::Error);
            let disabled = style.resolve_state(UiState::Disabled);
            assert_eq!(default.background, style.input_background);
            assert_eq!(focus.border, style.accent);
            assert_eq!(error.border, style.error);
            assert!(!disabled.interactive && disabled.opacity < 1.0);
            assert!(style.resolve_state(UiState::Loading).shows_progress);
            for state in UiState::ALL {
                let resolved = style.resolve_state(state);
                assert!(resolved.opacity > 0.0 && resolved.opacity <= 1.0);
            }
            assert_ne!(
                UiComponentStyle::from_theme(&island_theme(true), &metrics).background,
                UiComponentStyle::from_theme(&island_theme(false), &metrics).background
            );
        }
    }
}
