//! 设计令牌：界面上每个尺寸与颜色的唯一定义处（CONVENTIONS.md §11）。
//!
//! 值全部来自本机 CLion 的成品主题 `themes/islands/ManyIslandsDark.theme.json`
//! （CL-263.8311.200），每个常量标明来源键名。没有出处的数值不许进这里。

use gpui_kit::{Pixels, Rgba};

/// 主题里的 `#rrggbb` 与 `#rrggbbaa` 两种写法都收。
pub const fn hex(value: u32) -> Rgba {
    let (rgb, alpha) = if value > 0x00ff_ffff {
        ((value >> 8) & 0x00ff_ffff, value & 0xff)
    } else {
        (value, 0xff)
    };
    Rgba {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a: alpha as f32 / 255.0,
    }
}

/// 工具窗口竖条（CLion 的 stripe）。尺寸来自 2026-12-14 的 CLion 截图实测，配色来自主题键。
///
/// 只放**当前画面上真用到**的令牌；其余已抽到的值（`selectedBackground`、
/// `leftStripeIcon.padding` 之类）记在 PLAN §2.5 的真值表里，等目视验证确认它们确实参与绘制再搬进来
/// ——空放的常量会被 `dead_code` 拦下，正好当提醒。
pub mod rail {
    use super::{Pixels, Rgba, hex};
    use gpui_kit::px;

    /// 实测左竖条占 x0..40、右竖条占 40 像素。`StripeToolbar.Button.size` 的宽只有 37，
    /// 多出来的是竖条自身内缩，主题里没有对应键，故按实测取。
    pub const WIDTH: Pixels = px(41.);
    /// `StripeToolbar.Button.size` 的高；实测按钮间距正好 40，两者互为印证（缩放 100%）。
    pub const CELL_HEIGHT: Pixels = px(40.);
    /// 喂给 `Sizable::with_size` 的值，不是画面尺寸。
    ///
    /// 图标本体要 20 像素：ManyIslandsDark 没写 `StripeToolbar.Button.iconSize`，于是落到
    /// `JBUI.CurrentTheme.Toolbar.defaultStripeToolbarButtonIconSize()` = 20，实测笔画横向也占 20 像素。
    /// 但 gpui-kit 的 `Button` 不开放单独的图标尺寸，它按 `size × 0.75` 反推图标
    /// （`button/button.rs` 的 `icon_size` 回退分支），所以这里给的是 `20 / 0.75`。
    pub const ICON_TOKEN: Pixels = px(26.666_667);
    /// `ToolWindow.Stripe.background` → `main-window-bg`，即主题里的 `#26282C`。
    pub const BACKGROUND: Rgba = hex(0x26_28_2c);
    /// `ToolWindow.Stripe.separatorColor` → `toolbar-border`，带 alpha，即 `#FFFFFF21`。
    pub const SEPARATOR: Rgba = hex(0xff_ff_ff_21);
    /// `ToolWindow.Button.foreground` → `text-muted`，即 `#9FA2A8`。
    pub const ICON: Rgba = hex(0x9f_a2_a8);
    /// `ToolWindow.Button.selectedForeground` → `icon-over-accent`，即 `#FFFFFF`。
    pub const ICON_SELECTED: Rgba = hex(0xff_ff_ff_ff);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(c: Rgba) -> (u8, u8, u8, u8) {
        let byte = |v: f32| (v * 255.0).round() as u8;
        (byte(c.r), byte(c.g), byte(c.b), byte(c.a))
    }

    #[test]
    fn a_six_digit_color_gets_an_opaque_alpha() {
        assert_eq!(bytes(hex(0x26_28_2c)), (0x26, 0x28, 0x2C, 0xFF));
    }

    #[test]
    fn an_eight_digit_color_keeps_its_alpha() {
        // 主题里的 `#FFFFFF21` 是半透明白，不是 `#FFFFFF` 加 0x21 的什么别名。
        assert_eq!(bytes(hex(0xff_ff_ff_21)), (0xFF, 0xFF, 0xFF, 0x21));
    }

    #[test]
    fn the_rail_cell_is_the_measured_button_pitch() {
        assert_eq!(f32::from(rail::CELL_HEIGHT), 40.);
    }

    #[test]
    fn the_icon_token_lands_on_a_twenty_pixel_glyph() {
        // Button 把图标尺寸按 0.75 折算，token 写错不会报错，只会静默画成 15 像素。
        let glyph = f32::from(rail::ICON_TOKEN) * 0.75;
        assert!((glyph - 20.).abs() < 0.01, "{glyph}");
    }
}
