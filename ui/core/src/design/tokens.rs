//! 通用设计令牌结构（UIF-7 阶段 3h 起由 keyide-ui 提供，供产品主题解析与插件面板共用）。
//!
//! 具体数值由产品主题 JSON 解析后填充；本模块只定义结构。

use std::sync::Arc;

use gpui_kit::component::ThemeMode;
use gpui_kit::{App, Global, Hsla, Pixels, Rgba, px};

struct CurrentIdeTheme(Arc<IdeTheme>);

impl Global for CurrentIdeTheme {}

/// 当前字体快照（产品主题提供；缺省 monospace / 系统 UI 字体）。
#[derive(Clone, Debug)]
pub struct UiFonts {
    pub mono: String,
    pub ui: String,
}

impl Default for UiFonts {
    fn default() -> Self {
        Self {
            mono: "monospace".to_string(),
            ui: "Microsoft YaHei UI".to_string(),
        }
    }
}

struct CurrentUiFonts(UiFonts);

impl Global for CurrentUiFonts {}

pub fn install_current_fonts(cx: &mut App, fonts: UiFonts) {
    cx.set_global(CurrentUiFonts(fonts));
}

pub fn current_mono_font(cx: &App) -> String {
    cx.try_global::<CurrentUiFonts>()
        .map(|state| state.0.mono.clone())
        .unwrap_or_else(|| UiFonts::default().mono)
}

pub fn current_ui_font(cx: &App) -> String {
    cx.try_global::<CurrentUiFonts>()
        .map(|state| state.0.ui.clone())
        .unwrap_or_else(|| UiFonts::default().ui)
}

/// 安装当前产品主题令牌快照，供插件/通用面板读取（由产品主题层调用）。
pub fn install_current_ide_theme(cx: &mut App, theme: Arc<IdeTheme>) {
    cx.set_global(CurrentIdeTheme(theme));
}

/// 当前主题令牌快照（未安装时为 `None`）。
/// 当前界面主题名（无当前主题时为空串）。
pub fn current_theme_name(cx: &App) -> String {
    current_ide_theme(cx)
        .map(|theme| theme.name.clone())
        .unwrap_or_default()
}

/// 从当前设置窗口令牌构造通用组件样式。
pub fn current_component_style(cx: &App) -> crate::components::UiComponentStyle {
    current_ide_theme(cx)
        .map(|theme| {
            crate::components::UiComponentStyle::from_settings(
                &theme.active.settings,
                &crate::design::UiMetrics::default(),
            )
        })
        .unwrap_or_default()
}

pub fn current_ide_theme(cx: &App) -> Option<Arc<IdeTheme>> {
    cx.try_global::<CurrentIdeTheme>()
        .map(|state| state.0.clone())
}

/// 当前标题栏令牌快照（供通用壳层/插件读取；未安装时为 `None`）。
pub fn current_title_bar(cx: &App) -> Option<TitleBar> {
    current_ide_theme(cx).map(|theme| theme.active.title_bar.clone())
}

/// 当前窗口壳层令牌快照（标题栏/状态栏尺寸与底色）。
pub fn current_chrome(cx: &App) -> Option<Chrome> {
    current_ide_theme(cx).map(|theme| theme.active.chrome.clone())
}

/// 当前竖条令牌快照。
pub fn current_stripe(cx: &App) -> Option<Stripe> {
    current_ide_theme(cx).map(|theme| theme.active.stripe.clone())
}

/// 当前设置对话框令牌快照。
pub fn current_settings(cx: &App) -> Option<Settings> {
    current_ide_theme(cx).map(|theme| theme.active.settings.clone())
}

/// 当前语法配色快照。
pub fn current_syntax(cx: &App) -> Option<Syntax> {
    current_ide_theme(cx).map(|theme| theme.syntax.clone())
}

/// 当前面板头令牌快照。
pub fn current_header(cx: &App) -> Option<Header> {
    current_ide_theme(cx).map(|theme| theme.active.header.clone())
}

/// 当前编辑区表面令牌快照。
pub fn current_editor(cx: &App) -> Option<Editor> {
    current_ide_theme(cx).map(|theme| theme.active.editor.clone())
}

/// 当前文件树行令牌快照。
pub fn current_tree(cx: &App) -> Option<Tree> {
    current_ide_theme(cx).map(|theme| theme.active.tree.clone())
}

/// 当前拖拽预览令牌快照。
pub fn current_drag(cx: &App) -> Option<DragPreview> {
    current_ide_theme(cx).map(|theme| theme.active.drag.clone())
}

/// 当前 VCS/差异令牌快照。
pub fn current_vcs(cx: &App) -> Option<Vcs> {
    current_ide_theme(cx).map(|theme| theme.active.vcs.clone())
}

/// 图标本体边长 → gpui-kit `Button::with_size` 折算值（组件按 `size × 0.75` 反推图标）。
pub fn button_icon_token(glyph: Pixels) -> Pixels {
    px(f32::from(glyph) / 0.75)
}

/// RGB 空间按平方插值混合两色（`ColorUtil.blendColorsInRgb` 同式）。
pub fn blend_colors_in_rgb(background: Hsla, foreground: Hsla, value: f32) -> Hsla {
    let bg = Rgba::from(background);
    let fg = Rgba::from(foreground);
    let blend = |b: f32, f: f32| -> f32 {
        ((b * b * (1.0 - value) + f * f * value).max(0.0).sqrt()).clamp(0.0, 1.0)
    };
    Hsla::from(Rgba {
        r: blend(bg.r, fg.r),
        g: blend(bg.g, fg.g),
        b: blend(bg.b, fg.b),
        a: bg.a + (fg.a - bg.a) * value,
    })
}

/// 工具窗口竖条（主题里叫 stripe）。每个键的出处写在内置主题的 `_note.` 里。
#[derive(Debug, Clone, PartialEq)]
pub struct Stripe {
    pub width: Pixels,
    pub cell_height: Pixels,
    /// 图标本体的边长。gpui-kit 的 `Button` 只吃折算值，转换见 `super::button_icon_token`。
    pub icon_size: Pixels,
    pub separator_width: Pixels,
    pub separator_height: Pixels,
    /// 分隔线那一格自己的高度。它是**插入式**的一格，不是叠在按钮上画一线：
    /// `StripeButtonSeparator` 的首选尺寸就是 32×11，所以它后面的格子整体下移 11。
    pub separator_box_height: Pixels,
    /// 选中块的正方形边长。gpui-kit 的 `ghost + selected` 是铺满整格，这块要靠它改形状。
    pub highlight_size: Pixels,
    /// 选中块在格内的左上偏移。横向 IDEA 留 5/6，纵向 5/5，取的是同一份 `leftStripeIcon.padding`。
    pub highlight_inset: Pixels,
    /// 选中块的圆角**半径**。IntelliJ 的 `stripeButtonArc = 12` 是当直径用的，进表前先除二。
    pub highlight_radius: Pixels,
    pub background: Hsla,
    pub separator: Hsla,
    pub icon: Hsla,
    pub icon_selected: Hsla,
    /// "面板已经开着"的底——`SquareStripeButtonLook.getState` 把这态映射到 PUSHED，不是 SELECTED。
    pub highlight: Hsla,
    /// 鼠标悬停的底，比 `highlight` 淡一档。
    pub highlight_hover: Hsla,
    /// 当前聚焦工具窗的选中蓝块（`toolbar-selected-bg-active` = blue-80 #3871E1）。
    pub focused_bg: Hsla,
}

impl Stripe {
    /// 本层实际读取的部件键，只给守卫测试反查"抄进表却没人读"的值——生产路径直接按字段取，
    /// 走这张表没有任何意义，所以别把它当配置清单改。加了字段就得在这里加一条键名。
    pub const KEYS: &'static [&'static str] = &[
        "keyide.stripe.width",
        "keyide.stripe.cell-height",
        "keyide.stripe.icon-size",
        "keyide.stripe.separator-width",
        "keyide.stripe.separator-height",
        "keyide.stripe.separator-box-height",
        "keyide.stripe.highlight-size",
        "keyide.stripe.highlight-inset",
        "keyide.stripe.highlight-radius",
        "ToolWindow.Stripe.background",
        "ToolWindow.Stripe.separatorColor",
        "ToolWindow.Button.foreground",
        "ToolWindow.Button.selectedForeground",
        "ActionButton.pressedBackground",
        "ActionButton.hoverBackground",
        "keyide.stripe.focused-bg",
    ];
}

/// 窗口壳层的尺寸与底色（标题栏 / 状态栏）。
///
/// 两个高度在 IntelliJ 的 `theme.json` 里没有对应叶子键——平台是按 `JBUI.scale` 硬算的——所以
/// 键名带 `keyide.` 前缀，值来自 PLAN §2.5 第 4 档实测。状态栏描边宽度与底色不同，分别照抄平台
/// 叶子键 `StatusBar.topBorderWidth` 与 `StatusBar.background`，整段换主题时跟着主题走。
/// 尺寸与描边都能在调用点顶掉 gpui-kit，因为 `TitleBar` 与 `StatusBar` 都在 `render` 末尾调
/// `refine_style`，后给的一定覆盖。
#[derive(Debug, Clone, PartialEq)]
pub struct Chrome {
    pub title_bar_height: Pixels,
    pub status_bar_height: Pixels,
    pub status_bar_top_border_width: Pixels,
    pub status_bar_background: Hsla,
    pub island_gap: Pixels,
    pub island_radius: Pixels,
}

impl Chrome {
    /// 见 [`Stripe::KEYS`]：只给守卫测试反查用，别当配置清单改。
    pub const KEYS: &'static [&'static str] = &[
        "keyide.chrome.title-bar-height",
        "keyide.chrome.status-bar-height",
        "StatusBar.topBorderWidth",
        "StatusBar.background",
        "keyide.islands.gap",
        "keyide.islands.radius",
    ];
}

/// 主工具栏 / 标题栏：三态共用的几何、配色与左侧 Islands 渐变参数（PLAN §2.1、§2.5 第 16 档）。
///
/// 能对上平台叶子键的一律照抄键名（`MainToolbar.*`、`TitlePane.*`、`RecentProject.*`），
/// 平台按代码默认或实测反推的量按 §12 加 `keyide.title-bar.` 前缀。
#[derive(Debug, Clone, PartialEq)]
pub struct TitleBar {
    pub font_size: Pixels,
    /// 顶部菜单条/展开菜单标题的字号。平台 `ActionMenu.updateUI` 用 `UIManager.getFont("Menu.font")`
    /// 而不是工具栏基准字号；真值图实测比 `keyide.ui.font-size` 小一档（见主题 `_note`）。
    pub menu_font_size: Pixels,
    pub foreground: Hsla,
    pub icon: Hsla,
    /// 窗口三键图标前景：参考图实测纯白 #FFFFFF，区别于工具栏图标的 #C3C5CB。
    pub window_foreground: Hsla,
    pub run_green: Hsla,
    pub running_background: Hsla,
    pub stop_background: Hsla,
    pub running_foreground: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub separator: Hsla,
    pub background: Hsla,
    /// 渐变横向从中心往右淡回主色的长度；图片总宽实为 `left + gradient_width`。
    pub gradient_width: Pixels,
    /// 纵向淡回主色的分母（平台按 300 高生成，顶栏只取前 `bar_height` 行）。
    pub gradient_height: Pixels,
    pub open_gradient: Hsla,
    pub home_gradient: Hsla,
    pub open_gradient_left: Pixels,
    pub home_gradient_left: Pixels,
    pub logo_size: Pixels,
    pub logo_inset: Pixels,
    pub header_gap: Pixels,
    pub button_size: Pixels,
    pub icon_small: Pixels,
    pub icon_large: Pixels,
    pub button_radius: Pixels,
    pub button_gap: Pixels,
    pub toolbar_inset_left: Pixels,
    pub toolbar_top_pad: Pixels,
    pub combo_padding: Pixels,
    pub menu_item_padding_x: Pixels,
    pub menu_panel_extra: Pixels,
    pub combo_gap: Pixels,
    pub combo_icon_gap: Pixels,
    pub combo_chevron_gap: Pixels,
    pub avatar_size: Pixels,
    pub avatar_radius: Pixels,
    pub avatar_font_size: Pixels,
    pub avatar_foreground: Hsla,
    pub avatar_start: Hsla,
    pub avatar_end: Hsla,
    pub home_icon_gap: Pixels,
    pub window_button_width: Pixels,
    pub controls_gap: Pixels,
    pub profile_gap: Pixels,
    pub run_newchat_gap: Pixels,
    pub newchat_divider_gap: Pixels,
    pub newchat_search_gap: Pixels,
    pub toolbar_gap: Pixels,
    pub split_height: Pixels,
    pub separator_width: Pixels,
}

impl TitleBar {
    /// 见 [`Stripe::KEYS`]：只给守卫测试反查用，别当配置清单改。
    pub const KEYS: &'static [&'static str] = &[
        "keyide.ui.font-size",
        "MainToolbar.fontSizeOffset",
        "keyide.title-bar.menu-font-size",
        "keyide.title-bar.foreground",
        "keyide.title-bar.icon",
        "keyide.title-bar.window-foreground",
        "keyide.title-bar.run-green",
        "keyide.title-bar.running-background",
        "keyide.title-bar.stop-background",
        "keyide.title-bar.running-foreground",
        "TitlePane.Button.hoverBackground",
        "MainToolbar.Icon.pressedBackground",
        "MainToolbar.separatorColor",
        "MainToolbar.background",
        "RecentProject.MainToolbarGradient.width",
        "RecentProject.MainToolbarGradient.height",
        "RecentProject.Color1.MainToolbarGradientStart",
        "RecentProject.Color9.MainToolbarGradientStart",
        "RecentProject.Color1.Avatar.Start",
        "RecentProject.Color1.Avatar.End",
        "keyide.title-bar.open-gradient-left",
        "keyide.title-bar.home-gradient-left",
        "keyide.title-bar.logo-size",
        "keyide.title-bar.logo-inset",
        "keyide.title-bar.header-gap",
        "keyide.title-bar.button-size",
        "keyide.title-bar.icon-size-small",
        "keyide.title-bar.icon-size-large",
        "keyide.title-bar.button-radius",
        "keyide.title-bar.button-gap",
        "keyide.title-bar.toolbar-inset-left",
        "keyide.title-bar.toolbar-top-pad",
        "keyide.title-bar.combo-padding",
        "keyide.title-bar.menu-item-padding-x",
        "keyide.title-bar.menu-panel-extra",
        "keyide.title-bar.combo-gap",
        "keyide.title-bar.combo-icon-gap",
        "keyide.title-bar.combo-chevron-gap",
        "keyide.title-bar.avatar-size",
        "keyide.title-bar.avatar-radius",
        "keyide.title-bar.avatar-font-size",
        "keyide.title-bar.avatar-foreground",
        "keyide.title-bar.home-icon-gap",
        "keyide.title-bar.window-button-width",
        "keyide.title-bar.controls-gap",
        "keyide.title-bar.profile-gap",
        "keyide.title-bar.run-newchat-gap",
        "keyide.title-bar.newchat-divider-gap",
        "keyide.title-bar.newchat-search-gap",
        "keyide.title-bar.toolbar-gap",
        "keyide.title-bar.split-height",
        "keyide.title-bar.separator-width",
    ];
}

/// 主题里的内缩串。IntelliJ 的 `*.insets` / `*Insets` / `*.padding` 键一律是**四个数**，
/// 顺序按 `JBInsets(top, left, bottom, right)`（`uiThemeParser.kt:153` 的 `parseInsets`），
/// 跟 CSS 的"上右下左"不一样——先前 `leftStripeIcon.padding = 5,5,5,2` 就踩过这个顺序。
#[derive(Debug, Clone, PartialEq)]
pub struct Insets {
    pub top: Pixels,
    pub left: Pixels,
    pub bottom: Pixels,
    pub right: Pixels,
}

/// 工具窗口的面板头：标题行 + 标签条是同一条 41 高的带子，不是两行。
///
/// 键名一律照抄平台的叶子键，值见 PLAN §2.5 第 10 档。只有 `keyide.ui.font-size` 是例外——
/// 基准字号在主题层取不到（九份成品主题零 `defaultFont`、无 `fonts` 段），只能实测标定。
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub height: Pixels,
    /// 头部标题与标签的文字字号 = 基准字号 + `ToolWindow.Header.font.size.offset`。
    pub font_size: Pixels,
    /// 标题文字的两侧内缩，`ToolWindow.Header.labelLeftRightInsets`。
    pub label_insets: Insets,
    /// 标签格子的左右内缩，`ToolWindow.HeaderTab.leftRightInsets`（新 UI 代码默认 0,12）。
    pub tab_insets: Insets,
    /// 面板头底色。常态取 `Header.inactiveBackground`——新 UI 下 `ToolWindowHeader` 的
    /// `active` 恒为 false，`Header.background` 那条键根本不参与绘制。
    pub background: Hsla,
    /// 面板头与内容之间那条 1 像素 hairline 的色。
    pub border: Hsla,
    /// 面板本体底色，`ToolWindow.background`。
    pub panel_background: Hsla,
    pub tab_hover: Hsla,
    /// 头部标题与标签文字的颜色。查询点是 `JBColor.namedColor("DefaultTabs.underlinedTabForeground",
    /// UIUtil.getLabelForeground())`（JBUI.java:640），主题没写前者，于是落到
    /// `Label.foreground`，而 theme.json 用通配段 `ui.*.foreground` 供它的值。
    pub foreground: Hsla,
    pub tab_height: Pixels,
    pub tab_radius: Pixels,
    pub tab_gap: Pixels,
    pub tab_padding: Pixels,
    pub tab_left: Pixels,
    pub tab_selected_bg: Hsla,
    pub tab_selected_border: Hsla,
    pub tab_selected_bg_focused: Hsla,
    pub tab_selected_border_focused: Hsla,
}

impl Header {
    /// 见 [`Stripe::KEYS`]：只给守卫测试反查用，别当配置清单改。
    pub const KEYS: &'static [&'static str] = &[
        "ToolWindow.Header.height",
        "keyide.ui.font-size",
        "ToolWindow.Header.font.size.offset",
        "ToolWindow.Header.labelLeftRightInsets",
        "ToolWindow.HeaderTab.leftRightInsets",
        "ToolWindow.Header.inactiveBackground",
        "ToolWindow.Header.borderColor",
        "ToolWindow.background",
        "ToolWindow.HeaderTab.hoverInactiveBackground",
        "DefaultTabs.underlinedTabForeground",
        "keyide.header.tab-height",
        "keyide.header.tab-radius",
        "keyide.header.tab-gap",
        "keyide.header.tab-padding",
        "keyide.header.tab-left",
        "keyide.header.tab-selected-bg",
        "keyide.header.tab-selected-border",
        "keyide.header.tab-selected-bg-focused",
        "keyide.header.tab-selected-border-focused",
    ];
}

/// 文件树的行：Project 面板树区的几何与颜色（PLAN §2.5 第 15 档两张表）。
///
/// 键名照抄平台叶子键（`Tree.*`）；三处落点偏移与两枚箭头色在主题里没有对应叶子键，
/// 是实测标定，按 §12 带 `keyide.` 前缀。
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    /// 行距，平台叶子键 `Tree.rowHeight`（ManyIslandsDark 给 24，基线 LAF 给 20）。
    pub row_height: Pixels,
    /// 树区内缩 `Tree.border` = `4,12,4,12`。内容左缘 C = 面板左 + 左内缩 12。
    pub insets: Insets,
    /// 每级缩进的步进：生效左内缩 8（`max(Tree.leftChildIndent 7, 箭头盒 16/2)`）
    /// + `Tree.rightChildIndent` 11。推导与互证见第 15 档。
    pub indent_step: Pixels,
    /// 箭头盒左缘 → 图标盒左缘。实测 21；`ClassicPainter` 的 GAP 一类残差没查透，只记落点。
    pub icon_offset: Pixels,
    /// 内容左缘 → 文字墨迹左缘。实测 40。
    pub text_offset: Pixels,
    /// 箭头盒边长。chevron SVG 的 viewBox 16；`DefaultControl.getWidth` = 四枚箭头图标最大宽。
    pub chevron_size: Pixels,
    /// 节点图标本体边长（folder_dark / rustFile_dark 的 viewBox 16）。
    pub icon_size: Pixels,
    /// 选中块圆角**半径**：`Tree.Selection.arc` 默认 8（JBUI.java:2531）÷2
    /// （IntUiBridgeLazyTree.kt:49 的 Jewel 桥），与实测角部缺行 4,2,1,1,0 定性相符。
    pub selection_radius: Pixels,
    /// 未选中行的文字色。查询点 `Tree.foreground`（JBUI.java:2530，回落 `Label.foreground`），
    /// 暗档由通配 `ui.*.foreground` → text-default 供值。
    pub foreground: Hsla,
    /// 选中行的文字色，`Tree.selectionForeground` → text-default。实测与 `foreground` 同值。
    pub selected_foreground: Hsla,
    /// 选中块底色。当前画的是**失焦档**（`Tree.selectionInactiveBackground` → gray-40）——
    /// 参照图那一刻树没有焦点，块实测 (51,53,59)。聚焦档 blue-50 只记在第 15 档，未进表。
    pub selected_background: Hsla,
    /// 选中行灰路径的文字色。实测恰等于 text-secondary → gray-80；查询点未证（第 15 档）。
    pub path_foreground: Hsla,
    /// 箭头常态色。主题与基线 LAF 里零命中，SVG 自带描边也对不上——进表的是实测令牌。
    pub chevron: Hsla,
    /// 选中行上的箭头色。同上，实测令牌。
    pub chevron_selected: Hsla,
}

impl Tree {
    /// 见 [`Stripe::KEYS`]：只给守卫测试反查用，别当配置清单改。
    pub const KEYS: &'static [&'static str] = &[
        "Tree.rowHeight",
        "Tree.border",
        "keyide.tree.indent-step",
        "keyide.tree.icon-offset",
        "keyide.tree.text-offset",
        "keyide.tree.chevron-size",
        "keyide.tree.icon-size",
        "keyide.tree.selection-radius",
        "Tree.foreground",
        "Tree.selectionForeground",
        "Tree.selectionInactiveBackground",
        "keyide.tree.path-foreground",
        "keyide.tree.chevron",
        "keyide.tree.chevron-selected",
    ];
}

/// 编辑区表面：标签条 chip、行号 gutter、光标行与代码色的几何令牌（切片 8c）。
///
/// `EditorTabs.*` 六条键照抄真值表（`.scratch/theme-table/islands-dark-ui.csv`），
/// `keyide.editor.*` 是无损图实测（spec §2.1/§4 两张表逐键对应）。`chip_bg_active` /
/// `chip_border_active` / `chip_hover` 三条**已进表未接线**：参考图是失焦抓图，
/// 焦点两态留给后续切片（spec §2.3 / §5 D4），欠债登记在 PLAN §5。
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    /// 标签条整带高：底色 40 行 + 下沿 hairline 1 行（实测 y43..83）。
    pub tab_strip_height: Pixels,
    /// 选中 chip 的描边外框尺寸与落点：28 高、94 宽、距区左 5、上下留白 6。
    pub chip_height: Pixels,
    pub chip_margin: Pixels,
    pub chip_left: Pixels,
    pub chip_width: Pixels,
    /// chip 圆角半径（实测角部缺行 2,1 ⇒ 半径 2–3 取 3）。
    pub chip_radius: Pixels,
    /// chip 内两枚内容落点：rust 图标左缘与文件名墨迹左缘，都相对 chip 元素左缘。
    pub chip_icon_offset: Pixels,
    pub chip_text_offset: Pixels,
    pub chip_icon_size: Pixels,
    /// 代码行距：光标行带高与行号墨迹起点间距两个独立证据同值（实测 22）。
    pub line_pitch: Pixels,
    /// 行号区宽度；分隔竖线画在 x = gutter_width 列。2026-12-22 用同文件 main.rs
    /// （184 行，3 位行号）实时补采 IDEA Community 2026.3（`idea-findbar.png`）：
    /// 内容区左缘 x385、分隔线 x455 → 相对 70；代码墨迹 x458（相对 73）。
    pub gutter_width: Pixels,
    /// 行号墨迹右缘到代码左缘的间隙。gpui-kit 固定按三位数字预留，因此把
    /// gutter-gap 从 34 调到 28 后正文墨迹相对内容区左缘由 79 落到 73，与实时
    /// 参考对齐；分隔线同步落到 70，线后只留 3px（参考同为 3px）。
    pub gutter_gap: Pixels,
    /// 标签条下沿整宽线，`EditorTabs.underTabsBorderColor` → editor-border → gray-30。
    pub under_tabs_border: Hsla,
    pub chip_bg_active: Hsla,
    pub chip_border_active: Hsla,
    pub chip_bg_inactive: Hsla,
    pub chip_border_inactive: Hsla,
    pub chip_hover: Hsla,
    /// chip 文件名文字色：与面板头标题同源 text-default（alt 语义下标签文字的主题查询点未证，
    /// 取实测墨迹一致的档）。
    pub chip_foreground: Hsla,
    /// 光标行整行底色（palette / ui / 成品主题三处零命中，测量-only）。
    pub caret_row_bg: Hsla,
    pub gutter_separator: Hsla,
    pub line_number_fg: Hsla,
    /// 光标行行号色：整 bbox 计数下最亮像素，样本极少（spec §6 D8 低置信）。
    pub line_number_fg_current: Hsla,
    /// 代码主文本单色基线（真值表 palette 叶 `editor-text`）；参考图的语法多色是偏差 D1。
    pub code_text: Hsla,
    /// 多标签相邻 chip 间距（IslandsTabPainter `hOffset=4` 两侧内缩 → 8）。
    pub tab_gap: Pixels,
    /// 标签右侧动作位（关闭/脏点）盒边长（closeSmall SVG 16×16）。
    pub tab_action_size: Pixels,
    /// 标签文字到动作位的间隙。
    pub tab_action_gap: Pixels,
    /// 动作位右侧留白。
    pub tab_action_trailing: Pixels,
    /// 脏文件蓝点颜色（IconBadge.infoBackground 暗档默认 #548AF7）。
    pub dirty_marker: Hsla,
    /// 脏文件蓝点直径（CloseTab.kt:215-216 DotIcon diameter = 6）。
    pub dirty_dot_size: Pixels,
    /// 未选中标签文字与背景的混合权重（EditorTabs.unselectedBlend = 0.7）。
    pub tab_unselected_blend: f32,
    /// 未选中标签图标透明度（EditorTabs.unselectedAlpha = 0.75）。
    pub tab_unselected_alpha: f32,
    /// 空编辑区快捷键提示：平台 `EditorEmptyTextPainter` 用 `JBUI.Fonts.label(16f)`。
    pub empty_hint_font_size: Pixels,
    /// `TextPainter.withLineSpacing(1.8f)` 在 16 号标签字体上的行距（参考图实测 39）。
    pub empty_hint_line_pitch: Pixels,
    /// 动作与快捷键之间两空格的留白（参考图 8px）。
    pub empty_hint_gap: Pixels,
    /// GPUI 行盒基线约在行顶下 24px，用来把首行基线折回 0.375×内容高度的锚点。
    pub empty_hint_baseline_lift: Pixels,
    /// 动作文案色：`Label.infoForeground` → `text-secondary`（gray-80 #73767C）。
    pub empty_hint_label_foreground: Hsla,
    /// 快捷键色：`Shortcut.foreground` → `text-muted`（gray-100 #9FA2A8）。
    pub empty_hint_shortcut_foreground: Hsla,
    /// 编辑器查找/替换浮条底色：ManyIslandsDark `Editor.SearchField.background`
    /// → `editor-bg-inline` → gray-20 #212326（2026-12-22 实拍 `idea-findbar.png`）。
    pub find_bar_bg: Hsla,
    /// 查找浮条 1px 描边：`Editor.SearchField.borderColor` → `editor-border-inline`
    /// → gray-30 #26282C。
    pub find_bar_border: Hsla,
    /// 查找命中在滚动条 overview ruler 上的标记色：实拍 `idea-findbar-mod.png`
    /// 右侧刻度 RGB(114,214,214) #72D6D6。
    pub find_match_mark: Hsla,
}

impl Editor {
    /// 见 [`Stripe::KEYS`]：只给守卫测试反查用，别当配置清单改。
    pub const KEYS: &'static [&'static str] = &[
        "keyide.editor.tab-strip-height",
        "keyide.editor.chip-height",
        "keyide.editor.chip-margin",
        "keyide.editor.chip-left",
        "keyide.editor.chip-width",
        "keyide.editor.chip-radius",
        "keyide.editor.chip-icon-offset",
        "keyide.editor.chip-text-offset",
        "keyide.editor.chip-icon-size",
        "keyide.editor.line-pitch",
        "keyide.editor.gutter-width",
        "keyide.editor.gutter-gap",
        "keyide.editor.chip-foreground",
        "keyide.editor.caret-row-bg",
        "keyide.editor.gutter-separator",
        "keyide.editor.line-number-fg",
        "keyide.editor.line-number-fg-current",
        "keyide.editor.code-foreground",
        "keyide.editor.tab-gap",
        "keyide.editor.tab-action-size",
        "keyide.editor.tab-action-gap",
        "keyide.editor.tab-action-trailing",
        "keyide.editor.dirty-dot-size",
        "keyide.editor.empty-hint-font-size",
        "keyide.editor.empty-hint-line-pitch",
        "keyide.editor.empty-hint-gap",
        "keyide.editor.empty-hint-baseline-lift",
        "keyide.editor.empty-hint-label-foreground",
        "keyide.editor.empty-hint-shortcut-foreground",
        "keyide.editor.find-bar-bg",
        "keyide.editor.find-bar-border",
        "keyide.editor.find-match-mark",
        "IconBadge.infoBackground",
        "EditorTabs.underTabsBorderColor",
        "EditorTabs.underlinedTabBackground",
        "EditorTabs.underlinedBorderColor",
        "EditorTabs.inactiveUnderlinedTabBackground",
        "EditorTabs.inactiveUnderlinedTabBorderColor",
        "EditorTabs.hoverBackground",
        "EditorTabs.unselectedBlend",
        "EditorTabs.unselectedAlpha",
    ];
}

/// 一个主题在当前画面上落成的全部令牌。加一块新区域就是往这里加一个字段。
/// Settings dialog tokens (P6.2): sampled from ManyIslandsDark leaves.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub width: Pixels,
    pub height: Pixels,
    pub sidebar_width: Pixels,
    pub radius: Pixels,
    pub sidebar_bg: Hsla,
    pub content_bg: Hsla,
    pub footer_bg: Hsla,
    /// 自绘窗口标题栏底色：ManyIslandsDark `MainToolbar.background = gray-30`。
    pub titlebar_bg: Hsla,
    /// 设置入口弹出菜单底色：ManyIslandsDark `Popup.background = popup-bg = gray-30`。
    pub menu_bg: Hsla,
    /// 设置入口弹出菜单描边/分隔线：`Popup.borderColor = popup-border = gray-40`。
    pub menu_border: Hsla,
    /// 弹出菜单快捷键/状态等弱化文字：`*.acceleratorForeground = text-secondary = gray-80`。
    pub menu_secondary: Hsla,
    pub border: Hsla,
    pub input_bg: Hsla,
    pub input_border: Hsla,
    pub row_selected_bg: Hsla,
    pub row_selected_border: Hsla,
    pub row_hover_bg: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_foreground: Hsla,
    /// 总览页子页链接与修改标记：ManyIslandsDark `text-link = blue-100`。
    pub link: Hsla,
    /// 链接 hover：`blue-90`。
    pub link_hover: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    /// 禁用按钮文字：IDEA 设置页 Apply 禁用态实测 `#4C4F56`（ManyIslandsDark gray-60）。
    pub text_disabled: Hsla,
    pub icon: Hsla,
    /// 分类树行右工程范围徽标（IDEA `expui/general/projectConfigurable_dark.svg` 实测 `#6F737A`）。
    pub scope_icon: Hsla,
    /// 设置侧栏滚动条滑块（ManyIslandsDark `ScrollBar.thumbColor` = `#80808059`，
    /// 叠 `#191A1C` 实测 `#3D3E3F`）。
    pub scrollbar_thumb: Hsla,
    /// 设置页说明/次要文本（ManyIslandsDark gray-80 `#73767C`）。
    pub text_secondary: Hsla,
    /// 复选框未选中底色（Islands Dark 实拍 `#2B2D30`）。
    pub control_bg: Hsla,
    /// 复选框未选中描边（Islands Dark 实拍 `#5A5D63`）。
    pub control_border: Hsla,
    /// 复选框选中底色（Islands Dark 实拍 `#3574F0`）。
    pub checkbox_checked: Hsla,
    /// 禁用态已勾选复选框底色（实拍 `#393B40`）。
    pub control_disabled_bg: Hsla,
    pub error: Hsla,
}

impl Settings {
    pub const KEYS: &'static [&'static str] = &[
        "keyide.settings.width",
        "keyide.settings.height",
        "keyide.settings.sidebar-width",
        "keyide.settings.radius",
        "keyide.settings.sidebar-bg",
        "keyide.settings.content-bg",
        "keyide.settings.footer-bg",
        "keyide.settings.titlebar-bg",
        "keyide.settings.menu-bg",
        "keyide.settings.menu-border",
        "keyide.settings.menu-secondary",
        "keyide.settings.border",
        "keyide.settings.input-bg",
        "keyide.settings.input-border",
        "keyide.settings.row-selected-bg",
        "keyide.settings.row-selected-border",
        "keyide.settings.row-hover-bg",
        "keyide.settings.accent",
        "keyide.settings.accent-hover",
        "keyide.settings.accent-foreground",
        "keyide.settings.link",
        "keyide.settings.link-hover",
        "keyide.settings.text",
        "keyide.settings.text-muted",
        "keyide.settings.text-disabled",
        "keyide.settings.icon",
        "keyide.settings.scope-icon",
        "keyide.settings.scrollbar-thumb",
        "keyide.settings.text-secondary",
        "keyide.settings.control-bg",
        "keyide.settings.control-border",
        "keyide.settings.checkbox-checked",
        "keyide.settings.control-disabled-bg",
        "keyide.settings.error",
    ];
}

/// 工具窗拖拽预览令牌（IDEA `ToolWindow.DragAndDrop` / `ToolWindow.Button.DragAndDrop` / `ToolTip`）。
#[derive(Debug, Clone, PartialEq)]
pub struct DragPreview {
    /// 目标区域高亮：`ToolWindow.DragAndDrop.areaBackground` #366ACF4D。
    pub area_background: Hsla,
    /// 竖条分隔线拖拽态：`ToolWindow.Stripe.DragAndDrop.separatorColor` blue-80。
    pub rail_separator: Hsla,
    /// 拖拽占位块填充：`ToolWindow.Button.DragAndDrop.buttonDropBackground` #3671E580。
    pub slot_background: Hsla,
    /// 拖拽占位块虚线描边：`buttonDropBorderColor` blue-80。
    pub slot_border: Hsla,
    pub slot_border_width: Pixels,
    /// 虚线节拍：`BasicStroke(1f, CAP_SQUARE, ..., floatArrayOf(4f, 4f))`。
    pub slot_dash_length: Pixels,
    pub slot_dash_gap: Pixels,
    /// 拖拽缩略图背景：`buttonFloatingBackground` gray-50 #40434A。
    pub thumbnail_background: Hsla,
    /// 缩略图内图标前景：参考图实测叠 0.85 后 (171,173,179)，反推 gray-120 #C3C5CB。
    pub thumbnail_foreground: Hsla,
    pub thumbnail_opacity: f32,
    /// 提示框：`ToolTip.background = feedback-bg = gray-40`。
    pub tooltip_background: Hsla,
    /// `ToolTip.foreground = text-default`。
    pub tooltip_foreground: Hsla,
    pub tooltip_font_size: Pixels,
    pub tooltip_height: Pixels,
    pub tooltip_width: Pixels,
    pub tooltip_radius: Pixels,
}

impl DragPreview {
    pub const KEYS: &'static [&'static str] = &[
        "keyide.drag.area-background",
        "keyide.drag.rail-separator",
        "keyide.drag.slot-background",
        "keyide.drag.slot-border",
        "keyide.drag.slot-border-width",
        "keyide.drag.slot-dash-length",
        "keyide.drag.slot-dash-gap",
        "keyide.drag.thumbnail-background",
        "keyide.drag.thumbnail-foreground",
        "keyide.drag.thumbnail-opacity",
        "keyide.drag.tooltip-background",
        "keyide.drag.tooltip-foreground",
        "keyide.drag.tooltip-font-size",
        "keyide.drag.tooltip-height",
        "keyide.drag.tooltip-width",
        "keyide.drag.tooltip-radius",
    ];
}

/// VCS 工作区与提交面板令牌（INF-P1.4a）：文件状态色取自 `IslandSchemeDark.xml`
/// `FILESTATUS_*`，差异行色取自 `MODIFIED/ADDED/DELETED_LINES_COLOR`，提交消息编辑区底色
/// 取自方案 `BACKGROUND`（#2B2D30）。产品界面只读这一份令牌，不在视图里写死色值。
#[derive(Debug, Clone, PartialEq)]
pub struct Vcs {
    pub modified: Hsla,
    pub added: Hsla,
    pub deleted: Hsla,
    pub untracked: Hsla,
    pub renamed: Hsla,
    pub conflicted: Hsla,
    pub added_lines: Hsla,
    pub deleted_lines: Hsla,
    pub modified_lines: Hsla,
    pub diff_separator_bg: Hsla,
    pub commit_editor_bg: Hsla,
    /// Diff 并排/统一视图插入行底色：取自 Darcula `DIFF_INSERTED` 背景。
    pub diff_inserted_bg: Hsla,
    pub diff_deleted_bg: Hsla,
    pub diff_modified_bg: Hsla,
    pub diff_conflict_bg: Hsla,
    /// Diff 查看器正文底色（Islands 编辑区默认底色）。
    pub diff_content_bg: Hsla,
    /// Diff 顶部工具栏岛底色/描边（ManyIslandsDark `Editor.SearchField.background/borderColor`）。
    pub diff_header_bg: Hsla,
    pub diff_header_border: Hsla,
}

impl Vcs {
    pub const KEYS: &'static [&'static str] = &[
        "keyide.vcs.modified",
        "keyide.vcs.added",
        "keyide.vcs.deleted",
        "keyide.vcs.untracked",
        "keyide.vcs.renamed",
        "keyide.vcs.conflicted",
        "keyide.vcs.added-lines",
        "keyide.vcs.deleted-lines",
        "keyide.vcs.modified-lines",
        "keyide.vcs.diff-separator-bg",
        "keyide.vcs.commit-editor-bg",
        "keyide.vcs.diff-inserted-bg",
        "keyide.vcs.diff-deleted-bg",
        "keyide.vcs.diff-modified-bg",
        "keyide.vcs.diff-conflict-bg",
        "keyide.vcs.diff-content-bg",
        "keyide.vcs.diff-header-bg",
        "keyide.vcs.diff-header-border",
    ];
}

/// 编辑器语法配色（INF-P1.5b）：来自主题 JSON `ide.syntax` 的 L2 令牌。
#[derive(Debug, Clone, PartialEq)]
pub struct Syntax {
    pub keyword: Hsla,
    pub string: Hsla,
    pub string_escape: Hsla,
    pub comment: Hsla,
    pub doc_comment: Hsla,
    pub number: Hsla,
    pub boolean: Hsla,
    pub function: Hsla,
    pub type_name: Hsla,
    pub constant: Hsla,
    pub variable: Hsla,
    pub field: Hsla,
    pub operator: Hsla,
    pub punctuation: Hsla,
}

impl Syntax {
    pub const KEYS: &'static [&'static str] = &[
        "keyword",
        "string",
        "string_escape",
        "comment",
        "doc_comment",
        "number",
        "boolean",
        "function",
        "type",
        "constant",
        "variable",
        "field",
        "operator",
        "punctuation",
    ];
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parts {
    pub stripe: Stripe,
    pub chrome: Chrome,
    pub title_bar: TitleBar,
    pub header: Header,
    pub tree: Tree,
    pub editor: Editor,
    pub settings: Settings,
    pub drag: DragPreview,
    pub vcs: Vcs,
}

/// 常态与设置覆盖档两份，对应 IntelliJ 的 `ui.*` 与 `ui.alt.*`。
///
/// `alt` 的唯一生产消费点是 `LafManagerImpl.applyAltColors`，由
/// `UISettings.differentToolwindowBackground` 决定；与窗口是否聚焦无关。
/// keyide 当前没有这个设置，所以渲染路径固定读取 [`IdeTheme::active`]，
/// [`IdeTheme::alt`] 只保留解析结果供设置接入后使用。
#[derive(Debug, Clone, PartialEq)]
pub struct IdeTheme {
    pub name: String,
    pub mode: ThemeMode,
    pub active: Parts,
    pub alt: Parts,
    pub syntax: Syntax,
}
