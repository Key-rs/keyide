//! 系统外观同步接口（G-4）：系统明暗偏好、高对比度、系统强调色由宿主/产品注入
//! `SystemAppearanceProvider`；未安装时显式降级为 `NoPreference`/无强调色，不猜测系统值。

use std::rc::Rc;

use gpui_kit::{App, Global};
use keyide_platform::appearance::ThemeKind;

use super::color::UiColor;

/// 系统配色偏好。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorSchemePreference {
    Light,
    Dark,
    #[default]
    NoPreference,
}

impl ColorSchemePreference {
    /// 系统偏好缺失时回退到给定主题类型。
    pub fn resolve(self, fallback: ThemeKind) -> ThemeKind {
        match self {
            Self::Light => ThemeKind::Light,
            Self::Dark => ThemeKind::Dark,
            Self::NoPreference => fallback,
        }
    }
}

/// 系统强调色（sRGB）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SystemAccent {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl SystemAccent {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// 解析 `#RRGGBB`（忽略首尾空白与 `#`）。
    pub fn from_hex(text: &str) -> Option<Self> {
        let raw = text.trim().trim_start_matches('#');
        if raw.len() != 6 || !raw.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
        let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
        let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    pub fn to_color(self) -> UiColor {
        UiColor::from_rgba8(self.r, self.g, self.b, 255)
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

/// 一次系统外观快照（宿主提供者返回）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemAppearanceSnapshot {
    pub preference: ColorSchemePreference,
    pub high_contrast: bool,
    pub accent: Option<SystemAccent>,
}

impl SystemAppearanceSnapshot {
    pub fn new(preference: ColorSchemePreference) -> Self {
        Self {
            preference,
            high_contrast: false,
            accent: None,
        }
    }

    pub fn with_high_contrast(mut self, high_contrast: bool) -> Self {
        self.high_contrast = high_contrast;
        self
    }

    pub fn with_accent(mut self, accent: SystemAccent) -> Self {
        self.accent = Some(accent);
        self
    }

    pub fn accent_color(&self) -> Option<UiColor> {
        self.accent.map(SystemAccent::to_color)
    }
}

/// 系统外观提供者（环境/产品注入；宿主不硬编码系统主题/accent）。
pub trait SystemAppearanceProvider: 'static {
    fn snapshot(&self) -> SystemAppearanceSnapshot;
}

struct SystemAppearanceState(Option<Rc<dyn SystemAppearanceProvider>>);

impl Global for SystemAppearanceState {}

/// 安装系统外观提供者（覆盖已有实现）。
pub fn install_system_appearance_provider(
    cx: &mut App,
    provider: Rc<dyn SystemAppearanceProvider>,
) {
    cx.set_global(SystemAppearanceState(Some(provider)));
}

/// 当前系统外观快照；未安装提供者时显式降级为默认（不猜测系统值）。
pub fn current_system_appearance(cx: &App) -> SystemAppearanceSnapshot {
    cx.try_global::<SystemAppearanceState>()
        .and_then(|state| state.0.as_ref().map(|provider| provider.snapshot()))
        .unwrap_or_default()
}

/// 把系统偏好解析为最终主题类型（`NoPreference` 保留应用选择的 fallback）。
pub fn effective_theme_kind(preference: ColorSchemePreference, fallback: ThemeKind) -> ThemeKind {
    preference.resolve(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn accent_hex_roundtrips_and_rejects_bad_input() {
        let accent = SystemAccent::from_hex("#3871E1").expect("合法 hex");
        assert_eq!(accent, SystemAccent::new(0x38, 0x71, 0xE1));
        assert_eq!(accent.hex(), "#3871E1");
        assert_eq!(accent.to_color().to_rgba8(), [0x38, 0x71, 0xE1, 255]);
        assert!(SystemAccent::from_hex("#12345").is_none());
        assert!(SystemAccent::from_hex("zzzzzz").is_none());
        let snapshot = SystemAppearanceSnapshot::new(ColorSchemePreference::Dark)
            .with_high_contrast(true)
            .with_accent(accent);
        assert_eq!(
            snapshot.accent_color().map(UiColor::to_hex).as_deref(),
            Some("#3871E1")
        );
        assert!(SystemAppearanceSnapshot::default().accent_color().is_none());
    }

    #[test]
    fn preference_resolution_keeps_fallback_when_no_preference() {
        assert_eq!(
            effective_theme_kind(ColorSchemePreference::Dark, ThemeKind::Light),
            ThemeKind::Dark
        );
        assert_eq!(
            effective_theme_kind(ColorSchemePreference::Light, ThemeKind::Dark),
            ThemeKind::Light
        );
        assert_eq!(
            effective_theme_kind(ColorSchemePreference::NoPreference, ThemeKind::Dark),
            ThemeKind::Dark
        );
        assert_eq!(
            effective_theme_kind(ColorSchemePreference::NoPreference, ThemeKind::Light),
            ThemeKind::Light
        );
    }

    #[gpui_kit::test]
    fn provider_injection_drives_current_system_appearance(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            let fallback = current_system_appearance(cx);
            assert_eq!(fallback.preference, ColorSchemePreference::NoPreference);
            assert!(!fallback.high_contrast);
            assert!(fallback.accent.is_none());
        });
        struct ProbeProvider {
            calls: Rc<Cell<u32>>,
        }
        impl SystemAppearanceProvider for ProbeProvider {
            fn snapshot(&self) -> SystemAppearanceSnapshot {
                self.calls.set(self.calls.get() + 1);
                SystemAppearanceSnapshot::new(ColorSchemePreference::Dark)
                    .with_high_contrast(true)
                    .with_accent(SystemAccent::new(0x38, 0x71, 0xE1))
            }
        }
        let calls = Rc::new(Cell::new(0));
        cx.update(|cx| {
            install_system_appearance_provider(
                cx,
                Rc::new(ProbeProvider {
                    calls: calls.clone(),
                }),
            );
        });
        cx.update(|cx| {
            let first = current_system_appearance(cx);
            let second = current_system_appearance(cx);
            assert_eq!(first.preference, ColorSchemePreference::Dark);
            assert!(first.high_contrast);
            assert_eq!(
                first.accent.map(SystemAccent::hex).as_deref(),
                Some("#3871E1")
            );
            assert_eq!(second, first);
            assert_eq!(calls.get(), 2);
        });
    }
}
