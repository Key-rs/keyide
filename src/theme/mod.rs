//! 设计令牌层：界面上每个尺寸与颜色的唯一来源（CONVENTIONS §11、§12）。
//!
//! 结构对齐 IntelliJ Platform 的 `theme.json`：调色板 L0 → 语义别名 L1 → 部件键 L2 → 控件只读 L2。
//! 一个主题一份 JSON，`colors` 段归 gpui-kit 读，`ide` 段归这里读，所以**加主题、改配色、调尺寸
//! 都不必动 `src/` 里的任何一行**。装载入口是 `install`，取值入口是 `theme`。

mod loader;
mod resolve;
mod schema;

use std::path::Path;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Global, Pixels, px};

pub use resolve::{Chrome, Header, IdeTheme, Stripe};

/// 图标本体的边长 → 喂给 `Sizable::with_size` 的折算值。
///
/// gpui-kit 的 `Button` 不开放单独的图标尺寸，它按 `size × 0.75` 反推图标
/// （`button/button.rs` 的 `icon_size` 回退分支），而令牌里存的是实测的本体 20 像素，所以除回去。
/// 这个 0.75 是组件库的行为，不是设计数值，因此不进主题表。
pub fn button_icon_token(glyph: Pixels) -> Pixels {
    px(f32::from(glyph) / 0.75)
}

/// 下划线圆角：主题里的 `*.arc` 键值 → 绘制用的半径。
///
/// Java2D 的 `RoundRectangle2D` 把 arcWidth/arcHeight 当**直径**，IntelliJ 的 `*.arc` 键直接落进
/// 这个槽位（链路 `JBDefaultTabPainter.kt:79` → `GraphicsEx.kt:17` → `RectanglePainter2D.java:210`），
/// 所以表里存的是原键值，除二只能发生在画之前——同 `stripeButtonArc = 12 → 半径 6` 那条换算。
pub fn underline_radius(arc: Pixels) -> Pixels {
    px(f32::from(arc) / 2.)
}

/// 装着的主题、当前选中的那一份，以及装载失败清单。
struct CurrentTheme {
    all: Vec<Arc<IdeTheme>>,
    active: Arc<IdeTheme>,
    failures: Vec<String>,
}

impl Global for CurrentTheme {}

impl Default for CurrentTheme {
    fn default() -> Self {
        let all = loader::builtin().to_vec();
        let active = loader::builtin_default();
        CurrentTheme {
            all,
            active,
            failures: Vec::new(),
        }
    }
}

/// 装载主题目录，返回失败清单：坏文件不拦启动，但必须看得见（§4 降级要可见）。
pub fn install(themes_dir: &Path, cx: &mut App) -> Vec<String> {
    let mut current = CurrentTheme::default();
    for loaded in loader::discover(themes_dir) {
        match loaded {
            Ok(theme) => current.add(Arc::new(theme)),
            Err(err) => current.failures.push(err.to_string()),
        }
    }
    // 当前主题要跟 gpui-kit 的明暗态对上，否则深色壳会配出一半浅一半深的画面。
    let mode = cx.theme().mode;
    if let Some(matching) = current.all.iter().find(|t| t.mode == mode) {
        current.active = matching.clone();
    }
    let failures = current.failures.clone();
    cx.set_global(current);
    failures
}

impl CurrentTheme {
    /// 同名覆盖：目录里的一份 JSON 顶掉内置的，这一步就是"改主题不动代码"。
    fn add(&mut self, theme: Arc<IdeTheme>) {
        match self.all.iter_mut().find(|t| t.name == theme.name) {
            Some(slot) => *slot = theme.clone(),
            None => self.all.push(theme.clone()),
        }
    }
}

/// 当前主题。渲染路径只读它，不自己解析、不自己混色。
///
/// 全局由 `install` 在开窗口之前装好（`app::init`），所以这里不加默认值兜底——
/// 真漏了初始化就该立刻炸，而不是悄悄画成内置主题。
pub fn theme(cx: &App) -> &IdeTheme {
    &cx.global::<CurrentTheme>().active
}

/// 竖条令牌。`window_active` = 窗口有没有焦点，决定用常态还是 `alt` 那份。
pub fn stripe(cx: &App, window_active: bool) -> &Stripe {
    theme(cx).stripe(window_active)
}

/// 壳层令牌：标题栏与状态栏的高度。`window_active` 的语义同 [`stripe`]。
pub fn chrome(cx: &App, window_active: bool) -> &Chrome {
    theme(cx).chrome(window_active)
}

/// 面板头令牌：41 高的标题带 + 标签条。`window_active` 的语义同 [`stripe`]。
pub fn header(cx: &App, window_active: bool) -> &Header {
    theme(cx).header(window_active)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Rgba;
    use resolve::close_to;

    #[test]
    fn the_shipped_theme_lands_on_the_measured_stripe_geometry() {
        // 对拍 PLAN §2.5 第 4 档实测表：动这四个数必须同时动实测记录，不许凭手感。
        let shipped = loader::builtin_default();
        let stripe = shipped.stripe(true);
        assert_eq!(f32::from(stripe.width), 41.);
        assert_eq!(f32::from(stripe.cell_height), 40.);
        assert_eq!(f32::from(stripe.icon_size), 20.);
        assert_eq!(f32::from(stripe.separator_width), 24.);
        assert_eq!(f32::from(stripe.separator_height), 1.);
        // 分隔线是占一格高度的插入式组件，盒高 11 出自 `StripeButtonSeparator.getPreferredSize`
        // 的硬编码 `JBDimension(32, 11)`，不是量出来的。
        assert_eq!(f32::from(stripe.separator_box_height), 11.);
    }

    #[test]
    fn the_shipped_theme_lands_on_the_measured_chrome_heights() {
        // 同上，对拍 PLAN §2.5 第 4 档：标题栏 43 与状态栏 32 都是从 CLion 画面量出来的。
        let shipped = loader::builtin_default();
        let chrome = shipped.chrome(true);
        assert_eq!(f32::from(chrome.title_bar_height), 43.);
        assert_eq!(f32::from(chrome.status_bar_height), 32.);
    }

    #[test]
    fn the_icon_token_round_trips_through_the_button_ratio() {
        // Button 把图标按 0.75 折算，写错不报错，只会静默画成 15 像素。
        let glyph = f32::from(button_icon_token(px(20.))) * 0.75;
        assert!((glyph - 20.).abs() < 0.01, "{glyph}");
    }

    #[test]
    fn a_theme_dir_with_nothing_valid_keeps_the_shipped_theme() {
        // 目录不存在 / 全是坏文件时，画面不许变成没有令牌。
        let dir = std::env::temp_dir().join("keyide-themes-absent");
        assert!(loader::discover(&dir).is_empty());
    }

    #[test]
    fn the_shipped_theme_lands_on_the_measured_highlight_block() {
        // 对拍 PLAN §2.5 第 5 档：块 30×30、盒内左上偏移 5、圆角半径 6（`stripeButtonArc = 12` 是直径），
        // 面板可见态底 `#FFFFFF29`、hover `#FFFFFF17`。颜色取的是 `ActionButton.*`，不是
        // `ToolWindow.Button.selectedBackground`——后者是键盘焦点态，见 §12 的状态机那条。
        let theme = loader::builtin_default();
        let stripe = theme.stripe(true);
        assert_eq!(f32::from(stripe.highlight_size), 30.);
        assert_eq!(f32::from(stripe.highlight_inset), 5.);
        assert_eq!(f32::from(stripe.highlight_radius), 6.);
        assert!(
            close_to(stripe.highlight, 0xff_ff_ff_29),
            "{:?}",
            Rgba::from(stripe.highlight)
        );
        assert!(
            close_to(stripe.highlight_hover, 0xff_ff_ff_17),
            "{:?}",
            Rgba::from(stripe.highlight_hover)
        );
    }

    #[test]
    fn the_shipped_theme_leaves_the_status_bar_top_edge_flat() {
        // 对拍 PLAN §2.5 第 4 档与 CLion 的 `ui.StatusBar.topBorderWidth = 0`：状态栏顶上那条
        // 1 像素描边是 gpui-kit 自己加的（`StatusBar::render` 里写死 `.border_t_1()`），
        // CLion 没有。明暗两态都得是 0——非激活态不改这条。
        let shipped = loader::builtin_default();
        assert_eq!(
            f32::from(shipped.chrome(true).status_bar_top_border_width),
            0.
        );
        assert_eq!(
            f32::from(shipped.chrome(false).status_bar_top_border_width),
            0.
        );
    }

    #[test]
    fn the_shipped_alt_section_recolors_the_rail_background() {
        // 先前内置主题的 `alt` 段是空的，注释还说"ManyIslandsDark 没有 alt 形式"——那句话是错的：
        // `alt.ToolWindow.Stripe.background = main-window-bg-alt → gray-40 = #33353B`。
        // 这条测试锁的就是"非激活态真的换了底色"，而不是只有接线没有数据。
        let theme = loader::builtin_default();
        assert!(close_to(theme.stripe(true).background, 0x26_28_2c_ff));
        assert!(
            close_to(theme.stripe(false).background, 0x33_35_3b_ff),
            "alt 段的竖条底色没生效"
        );
    }

    #[test]
    fn the_shipped_theme_lands_on_the_sourced_header_geometry() {
        // 对拍 PLAN §2.5 第 10 档：41 高在 CLion 画面上量到 y43..83 整 41 行；标题左内缩 12 命中
        // 实测文字起点 x53 = 竖条 41 + 12；下划线 3 高 × arcWidth 4（直径口径，渲染处除二）
        // 与标签内缩 12 是平台叶子键/代码默认。
        let theme = loader::builtin_default();
        let header = theme.header(true);
        assert_eq!(f32::from(header.height), 41.);
        assert_eq!(f32::from(header.label_insets.left), 12.);
        assert_eq!(f32::from(header.label_insets.right), 16.);
        assert_eq!(f32::from(header.tab_insets.left), 12.);
        assert_eq!(f32::from(header.tab_insets.right), 12.);
        assert_eq!(f32::from(header.underline_height), 3.);
        assert_eq!(f32::from(header.underline_arc), 4.);
        // 基准 13 是实测标定（三条拉丁文本的墨迹尺寸对上 segoeui@13），offset 键主题为 0。
        assert_eq!(f32::from(header.font_size), 13.);
    }

    #[test]
    fn the_shipped_theme_underlines_tabs_with_the_platform_defaults() {
        // `ToolWindow.HeaderTab.underlineColor` / `.inactiveUnderlineColor` 两份成品主题都没写，
        // 于是落 `JBUI` 里 `JBColor(0x4083C9, 0x4A88C7)` 与 `JBColor(0x9ca7b8, 0x747a80)` 的暗档。
        let theme = loader::builtin_default();
        let header = theme.header(true);
        assert!(
            close_to(header.underline, 0x4a_88_c7_ff),
            "{:?}",
            Rgba::from(header.underline)
        );
        assert!(
            close_to(header.underline_inactive, 0x74_7a_80_ff),
            "{:?}",
            Rgba::from(header.underline_inactive)
        );
        assert!(
            close_to(header.tab_hover, 0xff_ff_ff_17),
            "{:?}",
            Rgba::from(header.tab_hover)
        );
    }

    #[test]
    fn the_shipped_theme_paints_header_text_with_the_label_default() {
        // 头部标题与标签文字的颜色：主题没写 `DefaultTabs.underlinedTabForeground`，于是落
        // `UIUtil.getLabelForeground()`，而它在这份 theme.json 里由通配段 `ui.*.foreground`
        // = text-default -> gray-130 = #D1D3D9 供值。实测印证：面板头标题笔画最亮像素
        // (217,216,224)，JPEG 对细笔画有提亮，误差内等同。
        let theme = loader::builtin_default();
        assert!(
            close_to(theme.header(true).foreground, 0xd1_d3_d9_ff),
            "{:?}",
            Rgba::from(theme.header(true).foreground)
        );
        // ui.alt 段没有对应的文字色键，所以失焦时沿用常态，不许自己调暗一档。
        assert_eq!(
            Rgba::from(theme.header(false).foreground),
            Rgba::from(theme.header(true).foreground)
        );
    }

    #[test]
    fn the_shipped_alt_section_recolors_the_header_and_panel() {
        // ManyIslandsDark 的 ui.alt 段那三条 ToolWindow 键：底色 #191A1C → #212326，
        // 面板头描边 #26282C → #33353B。整窗失焦时 CLion 的头部确实跟着亮一档。
        let theme = loader::builtin_default();
        assert!(close_to(theme.header(true).background, 0x19_1a_1c_ff));
        assert!(close_to(theme.header(true).border, 0x26_28_2c_ff));
        assert!(
            close_to(theme.header(false).background, 0x21_23_26_ff),
            "alt 段的面板头底色没生效"
        );
        assert!(close_to(
            theme.header(false).panel_background,
            0x21_23_26_ff
        ));
        assert!(close_to(theme.header(false).border, 0x33_35_3b_ff));
    }

    #[test]
    fn dropping_in_a_json_replaces_the_shipped_stripe_width() {
        // PLAN §5 的验收点：改尺寸只动 JSON，不重编译。同名才对得上内置那份，
        // 名字写错只会多出一个没人选中的主题，所以这里连名字一起验。
        // 目录名要带上本测试独有的后缀：同一个进程里的测试是并发跑的，只带 pid 会跟
        // `loader::tests` 的临时目录撞车，互相读到对方塞进去的文件。
        let dir = std::env::temp_dir().join(format!("keyide-themes-width-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = loader::BUILTIN_JSON.replace(
            r#""keyide.stripe.width": "41""#,
            r#""keyide.stripe.width": "64""#,
        );
        std::fs::write(dir.join("wider.json"), &json).unwrap();

        let wider = loader::discover(&dir)
            .into_iter()
            .map(|loaded| loaded.expect("写进去的应当是一份合法主题"))
            .find(|t| t.name == "CLion Islands Dark")
            .expect("主题名必须和内置那份一致");
        assert_eq!(f32::from(wider.stripe(true).width), 64.);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_underline_arc_is_a_diameter_and_divides_into_the_paint_radius() {
        // 键值口径写错不报错，只会把 2 像素半径的圆角画成 4 像素半径的胶囊。
        assert_eq!(f32::from(underline_radius(px(4.))), 2.);
        assert_eq!(f32::from(underline_radius(px(3.))), 1.5);
    }
}
