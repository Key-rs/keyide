//! JSON 值 → `IdeTheme` 的纯函数：别名展开、色阶校验、逐键回退都集中在这里（CONVENTIONS §12）。
//! 不碰文件系统，不认识任何 view 类型。

use std::collections::BTreeMap;
use std::fmt;

use keyide_ui::kit::component::{ThemeMode, try_parse_color};
use keyide_ui::kit::{Hsla, Pixels, px};

use super::schema::{IdeSection, Theme, ThemeSet, is_note};

/// 内嵌 shadcn 色阶真实存在的档位（`color.rs:473`）。
///
/// 缺这道校验的话，`gray-30` 会被 `ColorName::Gray` 接走，再在 `color.rs:506-510` 静默退回
/// **500 档**——取到一个错的灰而不报任何错，正是这套分层要防住的事故。
const EMBEDDED_SCALES: [i32; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];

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
    #[cfg(test)]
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
    #[cfg(test)]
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
    #[cfg(test)]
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
    #[cfg(test)]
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
    #[cfg(test)]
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
    /// 行号区宽度；分隔竖线画在 x = gutter_width 列。
    pub gutter_width: Pixels,
    /// 行号墨迹右缘到代码左缘的间隙。库 gutter 实宽 = 左内缩 + 三位数字 + 这道 gap，
    /// 34 是按 63 反推的标定值，不是直接量到的像素。切片 8c Task 4 运行时对拍结案：
    /// 库的这道 gap 只挪正文起点、不挪行号列（`Input` 固定 6px 左内缩，行号列右移
    /// 8px 即偏差 D9），正文起点实测 -1/-2px 在 ±3 容差内，故 34 维持、JSON 数值不改。
    /// 见 PLAN §5 切片 8c 的验收与欠债登记。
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
}

impl Editor {
    /// 见 [`Stripe::KEYS`]：只给守卫测试反查用，别当配置清单改。
    #[cfg(test)]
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
    pub icon: Hsla,
    pub error: Hsla,
}

impl Settings {
    #[cfg(test)]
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
        "keyide.settings.icon",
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
    #[cfg(test)]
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
    #[cfg(test)]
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
    #[cfg(test)]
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

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    NoIdeSection(String),
    TokenCycle(String),
    UnknownToken(String),
    BadColor { value: String, reason: String },
    BadNumber { key: String, value: String },
    BadInsets { key: String, value: String },
    MissingKey(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoIdeSection(name) => write!(f, "主题 {name} 没有 ide 段"),
            Error::TokenCycle(chain) => write!(f, "令牌别名链成环: {chain}"),
            Error::UnknownToken(name) => {
                write!(
                    f,
                    "未定义的令牌名 {name}：不在 palette/alias 里，也不是内嵌色阶的合法档位"
                )
            }
            Error::BadColor { value, reason } => write!(f, "颜色值 {value} 无效: {reason}"),
            Error::BadNumber { key, value } => write!(f, "尺寸键 {key} 的值不是数字: {value}"),
            Error::BadInsets { key, value } => write!(
                f,
                "内缩键 {key} 的值必须是四个数 top,left,bottom,right: {value}"
            ),
            Error::MissingKey(key) => write!(f, "主题与默认主题都没有部件键 {key}"),
        }
    }
}

impl std::error::Error for Error {}

/// 令牌的作用域：先本主题，再默认主题。palette 比 alias 更权威，所以分两轮走。
struct Env<'a> {
    sections: [&'a IdeSection; 2],
}

impl<'a> Env<'a> {
    fn token(&self, name: &str) -> Option<&'a String> {
        self.sections
            .iter()
            .find_map(|s| s.palette.get(name))
            .or_else(|| self.sections.iter().find_map(|s| s.alias.get(name)))
    }

    /// 部件键取值：按 maps 的顺序取第一个命中的非注释键。
    fn component<'m>(
        &self,
        maps: &[&'m BTreeMap<String, String>],
        key: &str,
    ) -> Option<&'m String> {
        (!is_note(key))
            .then(|| maps.iter().find_map(|m| m.get(key)))
            .flatten()
    }

    /// 名字 → 颜色，沿别名链往下走，直到落到颜色字面量或内嵌色阶名。
    fn color(&self, name: &str) -> Result<Hsla, Error> {
        let mut chain = vec![name.to_string()];
        let mut current = name.to_string();
        while let Some(next) = self.token(&current) {
            if chain.contains(next) {
                chain.push(next.clone());
                return Err(Error::TokenCycle(chain.join(" -> ")));
            }
            chain.push(next.clone());
            current = next.clone();
        }
        literal(&current)
    }

    fn required<'m>(
        &self,
        maps: &[&'m BTreeMap<String, String>],
        key: &str,
    ) -> Result<&'m String, Error> {
        self.component(maps, key)
            .ok_or_else(|| Error::MissingKey(key.to_string()))
    }

    /// 未缩放的数值。字号偏移这类"在原尺寸上加减"的量要先拿到原值，
    /// 直接走 [`Env::size`] 会把偏移也乘一遍密度。
    fn number(&self, maps: &[&BTreeMap<String, String>], key: &str) -> Result<f32, Error> {
        let raw = self.required(maps, key)?;
        raw.trim().parse().map_err(|_| Error::BadNumber {
            key: key.to_string(),
            value: raw.clone(),
        })
    }

    fn scale(&self) -> f32 {
        self.sections.iter().find_map(|s| s.scale).unwrap_or(1.0)
    }

    fn size(&self, maps: &[&BTreeMap<String, String>], key: &str) -> Result<Pixels, Error> {
        Ok(px(self.number(maps, key)? * self.scale()))
    }

    /// 四个一组的内缩串。少一个数、多一个数、混进非数字都算坏值——平台侧的
    /// `parseInsets` 是直接 `numbers.next().toInt()` 取四个，写错格式在 IDE 里会抛，
    /// 我们没理由静默补零。
    fn insets(&self, maps: &[&BTreeMap<String, String>], key: &str) -> Result<Insets, Error> {
        let raw = self.required(maps, key)?;
        let bad = || Error::BadInsets {
            key: key.to_string(),
            value: raw.clone(),
        };
        let parts: Vec<Option<f32>> = raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.parse().ok())
            .collect();
        let [top, left, bottom, right]: [Option<f32>; 4] = parts.try_into().map_err(|_| bad())?;
        let scale = self.scale();
        let side = |v: Option<f32>| -> Result<Pixels, Error> { Ok(px(v.ok_or_else(bad)? * scale)) };
        Ok(Insets {
            top: side(top)?,
            left: side(left)?,
            bottom: side(bottom)?,
            right: side(right)?,
        })
    }
}

/// `#rrggbb[aa]` 与裸色名交给 gpui-kit 的公开解析器；带档位的名字先确认档位存在。
fn literal(value: &str) -> Result<Hsla, Error> {
    if let Some(step) = embedded_scale_step(value)
        && !EMBEDDED_SCALES.contains(&step)
    {
        return Err(Error::UnknownToken(value.to_string()));
    }
    try_parse_color(value).map_err(|e| Error::BadColor {
        value: value.to_string(),
        reason: e.to_string(),
    })
}

/// 取出 `neutral-800` / `neutral-800/60` 里的档位；不是这种写法返回 `None`。
fn embedded_scale_step(value: &str) -> Option<i32> {
    if value.starts_with('#') {
        return None;
    }
    value
        .split('/')
        .next()?
        .rsplit_once('-')
        .and_then(|(_, step)| step.parse().ok())
}

/// 颜色部件键：键 → 令牌名 → 颜色，两步合成一步。
fn color_of(env: &Env<'_>, maps: &[&BTreeMap<String, String>], key: &str) -> Result<Hsla, Error> {
    env.color(env.required(maps, key)?)
}

/// 一份 `Parts`。`overlay` 是 `components` 本身，或 `components` 叠上 `alt` 之后的结果。
fn parts(
    section: &IdeSection,
    defaults: &IdeSection,
    overlay: &BTreeMap<String, String>,
) -> Result<Parts, Error> {
    let env = Env {
        sections: [section, defaults],
    };
    let maps = [overlay, &defaults.components];
    Ok(Parts {
        stripe: Stripe {
            width: env.size(&maps, "keyide.stripe.width")?,
            cell_height: env.size(&maps, "keyide.stripe.cell-height")?,
            icon_size: env.size(&maps, "keyide.stripe.icon-size")?,
            separator_width: env.size(&maps, "keyide.stripe.separator-width")?,
            separator_height: env.size(&maps, "keyide.stripe.separator-height")?,
            separator_box_height: env.size(&maps, "keyide.stripe.separator-box-height")?,
            highlight_size: env.size(&maps, "keyide.stripe.highlight-size")?,
            highlight_inset: env.size(&maps, "keyide.stripe.highlight-inset")?,
            highlight_radius: env.size(&maps, "keyide.stripe.highlight-radius")?,
            background: color_of(&env, &maps, "ToolWindow.Stripe.background")?,
            separator: color_of(&env, &maps, "ToolWindow.Stripe.separatorColor")?,
            icon: color_of(&env, &maps, "ToolWindow.Button.foreground")?,
            icon_selected: color_of(&env, &maps, "ToolWindow.Button.selectedForeground")?,
            highlight: color_of(&env, &maps, "ActionButton.pressedBackground")?,
            highlight_hover: color_of(&env, &maps, "ActionButton.hoverBackground")?,
            focused_bg: color_of(&env, &maps, "keyide.stripe.focused-bg")?,
        },
        chrome: Chrome {
            title_bar_height: env.size(&maps, "keyide.chrome.title-bar-height")?,
            status_bar_height: env.size(&maps, "keyide.chrome.status-bar-height")?,
            status_bar_top_border_width: env.size(&maps, "StatusBar.topBorderWidth")?,
            status_bar_background: color_of(&env, &maps, "StatusBar.background")?,
            island_gap: env.size(&maps, "keyide.islands.gap")?,
            island_radius: env.size(&maps, "keyide.islands.radius")?,
        },
        title_bar: TitleBar {
            font_size: px((env.number(&maps, "keyide.ui.font-size")?
                + env.number(&maps, "MainToolbar.fontSizeOffset")?)
                * env.scale()),
            menu_font_size: env.size(&maps, "keyide.title-bar.menu-font-size")?,
            foreground: color_of(&env, &maps, "keyide.title-bar.foreground")?,
            icon: color_of(&env, &maps, "keyide.title-bar.icon")?,
            window_foreground: color_of(&env, &maps, "keyide.title-bar.window-foreground")?,
            run_green: color_of(&env, &maps, "keyide.title-bar.run-green")?,
            running_background: color_of(&env, &maps, "keyide.title-bar.running-background")?,
            stop_background: color_of(&env, &maps, "keyide.title-bar.stop-background")?,
            running_foreground: color_of(&env, &maps, "keyide.title-bar.running-foreground")?,
            hover: color_of(&env, &maps, "TitlePane.Button.hoverBackground")?,
            pressed: color_of(&env, &maps, "MainToolbar.Icon.pressedBackground")?,
            separator: color_of(&env, &maps, "MainToolbar.separatorColor")?,
            background: color_of(&env, &maps, "MainToolbar.background")?,
            gradient_width: env.size(&maps, "RecentProject.MainToolbarGradient.width")?,
            gradient_height: env.size(&maps, "RecentProject.MainToolbarGradient.height")?,
            open_gradient: color_of(&env, &maps, "RecentProject.Color1.MainToolbarGradientStart")?,
            home_gradient: color_of(&env, &maps, "RecentProject.Color9.MainToolbarGradientStart")?,
            open_gradient_left: env.size(&maps, "keyide.title-bar.open-gradient-left")?,
            home_gradient_left: env.size(&maps, "keyide.title-bar.home-gradient-left")?,
            logo_size: env.size(&maps, "keyide.title-bar.logo-size")?,
            logo_inset: env.size(&maps, "keyide.title-bar.logo-inset")?,
            header_gap: env.size(&maps, "keyide.title-bar.header-gap")?,
            button_size: env.size(&maps, "keyide.title-bar.button-size")?,
            icon_small: env.size(&maps, "keyide.title-bar.icon-size-small")?,
            icon_large: env.size(&maps, "keyide.title-bar.icon-size-large")?,
            button_radius: env.size(&maps, "keyide.title-bar.button-radius")?,
            button_gap: env.size(&maps, "keyide.title-bar.button-gap")?,
            toolbar_inset_left: env.size(&maps, "keyide.title-bar.toolbar-inset-left")?,
            toolbar_top_pad: env.size(&maps, "keyide.title-bar.toolbar-top-pad")?,
            combo_padding: env.size(&maps, "keyide.title-bar.combo-padding")?,
            menu_item_padding_x: env.size(&maps, "keyide.title-bar.menu-item-padding-x")?,
            menu_panel_extra: env.size(&maps, "keyide.title-bar.menu-panel-extra")?,
            combo_gap: env.size(&maps, "keyide.title-bar.combo-gap")?,
            combo_icon_gap: env.size(&maps, "keyide.title-bar.combo-icon-gap")?,
            combo_chevron_gap: env.size(&maps, "keyide.title-bar.combo-chevron-gap")?,
            avatar_size: env.size(&maps, "keyide.title-bar.avatar-size")?,
            avatar_radius: env.size(&maps, "keyide.title-bar.avatar-radius")?,
            avatar_font_size: env.size(&maps, "keyide.title-bar.avatar-font-size")?,
            avatar_foreground: color_of(&env, &maps, "keyide.title-bar.avatar-foreground")?,
            avatar_start: color_of(&env, &maps, "RecentProject.Color1.Avatar.Start")?,
            avatar_end: color_of(&env, &maps, "RecentProject.Color1.Avatar.End")?,
            home_icon_gap: env.size(&maps, "keyide.title-bar.home-icon-gap")?,
            window_button_width: env.size(&maps, "keyide.title-bar.window-button-width")?,
            controls_gap: env.size(&maps, "keyide.title-bar.controls-gap")?,
            profile_gap: env.size(&maps, "keyide.title-bar.profile-gap")?,
            run_newchat_gap: env.size(&maps, "keyide.title-bar.run-newchat-gap")?,
            newchat_divider_gap: env.size(&maps, "keyide.title-bar.newchat-divider-gap")?,
            newchat_search_gap: env.size(&maps, "keyide.title-bar.newchat-search-gap")?,
            toolbar_gap: env.size(&maps, "keyide.title-bar.toolbar-gap")?,
            split_height: env.size(&maps, "keyide.title-bar.split-height")?,
            separator_width: env.size(&maps, "keyide.title-bar.separator-width")?,
        },
        header: Header {
            height: env.size(&maps, "ToolWindow.Header.height")?,
            font_size: px((env.number(&maps, "keyide.ui.font-size")?
                + env.number(&maps, "ToolWindow.Header.font.size.offset")?)
                * env.scale()),
            label_insets: env.insets(&maps, "ToolWindow.Header.labelLeftRightInsets")?,
            tab_insets: env.insets(&maps, "ToolWindow.HeaderTab.leftRightInsets")?,
            background: color_of(&env, &maps, "ToolWindow.Header.inactiveBackground")?,
            border: color_of(&env, &maps, "ToolWindow.Header.borderColor")?,
            panel_background: color_of(&env, &maps, "ToolWindow.background")?,
            tab_hover: color_of(&env, &maps, "ToolWindow.HeaderTab.hoverInactiveBackground")?,
            foreground: color_of(&env, &maps, "DefaultTabs.underlinedTabForeground")?,
            tab_height: env.size(&maps, "keyide.header.tab-height")?,
            tab_radius: env.size(&maps, "keyide.header.tab-radius")?,
            tab_gap: env.size(&maps, "keyide.header.tab-gap")?,
            tab_padding: env.size(&maps, "keyide.header.tab-padding")?,
            tab_left: env.size(&maps, "keyide.header.tab-left")?,
            tab_selected_bg: color_of(&env, &maps, "keyide.header.tab-selected-bg")?,
            tab_selected_border: color_of(&env, &maps, "keyide.header.tab-selected-border")?,
            tab_selected_bg_focused: color_of(
                &env,
                &maps,
                "keyide.header.tab-selected-bg-focused",
            )?,
            tab_selected_border_focused: color_of(
                &env,
                &maps,
                "keyide.header.tab-selected-border-focused",
            )?,
        },
        tree: Tree {
            row_height: env.size(&maps, "Tree.rowHeight")?,
            insets: env.insets(&maps, "Tree.border")?,
            indent_step: env.size(&maps, "keyide.tree.indent-step")?,
            icon_offset: env.size(&maps, "keyide.tree.icon-offset")?,
            text_offset: env.size(&maps, "keyide.tree.text-offset")?,
            chevron_size: env.size(&maps, "keyide.tree.chevron-size")?,
            icon_size: env.size(&maps, "keyide.tree.icon-size")?,
            selection_radius: env.size(&maps, "keyide.tree.selection-radius")?,
            foreground: color_of(&env, &maps, "Tree.foreground")?,
            selected_foreground: color_of(&env, &maps, "Tree.selectionForeground")?,
            selected_background: color_of(&env, &maps, "Tree.selectionInactiveBackground")?,
            path_foreground: color_of(&env, &maps, "keyide.tree.path-foreground")?,
            chevron: color_of(&env, &maps, "keyide.tree.chevron")?,
            chevron_selected: color_of(&env, &maps, "keyide.tree.chevron-selected")?,
        },
        editor: Editor {
            tab_strip_height: env.size(&maps, "keyide.editor.tab-strip-height")?,
            chip_height: env.size(&maps, "keyide.editor.chip-height")?,
            chip_margin: env.size(&maps, "keyide.editor.chip-margin")?,
            chip_left: env.size(&maps, "keyide.editor.chip-left")?,
            chip_width: env.size(&maps, "keyide.editor.chip-width")?,
            chip_radius: env.size(&maps, "keyide.editor.chip-radius")?,
            chip_icon_offset: env.size(&maps, "keyide.editor.chip-icon-offset")?,
            chip_text_offset: env.size(&maps, "keyide.editor.chip-text-offset")?,
            chip_icon_size: env.size(&maps, "keyide.editor.chip-icon-size")?,
            line_pitch: env.size(&maps, "keyide.editor.line-pitch")?,
            gutter_width: env.size(&maps, "keyide.editor.gutter-width")?,
            gutter_gap: env.size(&maps, "keyide.editor.gutter-gap")?,
            chip_foreground: color_of(&env, &maps, "keyide.editor.chip-foreground")?,
            caret_row_bg: color_of(&env, &maps, "keyide.editor.caret-row-bg")?,
            gutter_separator: color_of(&env, &maps, "keyide.editor.gutter-separator")?,
            line_number_fg: color_of(&env, &maps, "keyide.editor.line-number-fg")?,
            line_number_fg_current: color_of(&env, &maps, "keyide.editor.line-number-fg-current")?,
            code_text: color_of(&env, &maps, "keyide.editor.code-foreground")?,
            tab_gap: env.size(&maps, "keyide.editor.tab-gap")?,
            tab_action_size: env.size(&maps, "keyide.editor.tab-action-size")?,
            tab_action_gap: env.size(&maps, "keyide.editor.tab-action-gap")?,
            tab_action_trailing: env.size(&maps, "keyide.editor.tab-action-trailing")?,
            dirty_marker: color_of(&env, &maps, "IconBadge.infoBackground")?,
            dirty_dot_size: env.size(&maps, "keyide.editor.dirty-dot-size")?,
            tab_unselected_blend: env.number(&maps, "EditorTabs.unselectedBlend")?,
            tab_unselected_alpha: env.number(&maps, "EditorTabs.unselectedAlpha")?,
            under_tabs_border: color_of(&env, &maps, "EditorTabs.underTabsBorderColor")?,
            chip_bg_active: color_of(&env, &maps, "EditorTabs.underlinedTabBackground")?,
            chip_border_active: color_of(&env, &maps, "EditorTabs.underlinedBorderColor")?,
            chip_bg_inactive: color_of(&env, &maps, "EditorTabs.inactiveUnderlinedTabBackground")?,
            chip_border_inactive: color_of(
                &env,
                &maps,
                "EditorTabs.inactiveUnderlinedTabBorderColor",
            )?,
            chip_hover: color_of(&env, &maps, "EditorTabs.hoverBackground")?,
            empty_hint_font_size: env.size(&maps, "keyide.editor.empty-hint-font-size")?,
            empty_hint_line_pitch: env.size(&maps, "keyide.editor.empty-hint-line-pitch")?,
            empty_hint_gap: env.size(&maps, "keyide.editor.empty-hint-gap")?,
            empty_hint_baseline_lift: env.size(&maps, "keyide.editor.empty-hint-baseline-lift")?,
            empty_hint_label_foreground: color_of(
                &env,
                &maps,
                "keyide.editor.empty-hint-label-foreground",
            )?,
            empty_hint_shortcut_foreground: color_of(
                &env,
                &maps,
                "keyide.editor.empty-hint-shortcut-foreground",
            )?,
        },
        drag: DragPreview {
            area_background: color_of(&env, &maps, "keyide.drag.area-background")?,
            rail_separator: color_of(&env, &maps, "keyide.drag.rail-separator")?,
            slot_background: color_of(&env, &maps, "keyide.drag.slot-background")?,
            slot_border: color_of(&env, &maps, "keyide.drag.slot-border")?,
            slot_border_width: env.size(&maps, "keyide.drag.slot-border-width")?,
            slot_dash_length: env.size(&maps, "keyide.drag.slot-dash-length")?,
            slot_dash_gap: env.size(&maps, "keyide.drag.slot-dash-gap")?,
            thumbnail_background: color_of(&env, &maps, "keyide.drag.thumbnail-background")?,
            thumbnail_foreground: color_of(&env, &maps, "keyide.drag.thumbnail-foreground")?,
            thumbnail_opacity: env.number(&maps, "keyide.drag.thumbnail-opacity")?,
            tooltip_background: color_of(&env, &maps, "keyide.drag.tooltip-background")?,
            tooltip_foreground: color_of(&env, &maps, "keyide.drag.tooltip-foreground")?,
            tooltip_font_size: env.size(&maps, "keyide.drag.tooltip-font-size")?,
            tooltip_height: env.size(&maps, "keyide.drag.tooltip-height")?,
            tooltip_width: env.size(&maps, "keyide.drag.tooltip-width")?,
            tooltip_radius: env.size(&maps, "keyide.drag.tooltip-radius")?,
        },
        settings: Settings {
            width: env.size(&maps, "keyide.settings.width")?,
            height: env.size(&maps, "keyide.settings.height")?,
            sidebar_width: env.size(&maps, "keyide.settings.sidebar-width")?,
            radius: env.size(&maps, "keyide.settings.radius")?,
            sidebar_bg: color_of(&env, &maps, "keyide.settings.sidebar-bg")?,
            content_bg: color_of(&env, &maps, "keyide.settings.content-bg")?,
            footer_bg: color_of(&env, &maps, "keyide.settings.footer-bg")?,
            titlebar_bg: color_of(&env, &maps, "keyide.settings.titlebar-bg")?,
            menu_bg: color_of(&env, &maps, "keyide.settings.menu-bg")?,
            menu_border: color_of(&env, &maps, "keyide.settings.menu-border")?,
            menu_secondary: color_of(&env, &maps, "keyide.settings.menu-secondary")?,
            border: color_of(&env, &maps, "keyide.settings.border")?,
            input_bg: color_of(&env, &maps, "keyide.settings.input-bg")?,
            input_border: color_of(&env, &maps, "keyide.settings.input-border")?,
            row_selected_bg: color_of(&env, &maps, "keyide.settings.row-selected-bg")?,
            row_selected_border: color_of(&env, &maps, "keyide.settings.row-selected-border")?,
            row_hover_bg: color_of(&env, &maps, "keyide.settings.row-hover-bg")?,
            accent: color_of(&env, &maps, "keyide.settings.accent")?,
            accent_hover: color_of(&env, &maps, "keyide.settings.accent-hover")?,
            accent_foreground: color_of(&env, &maps, "keyide.settings.accent-foreground")?,
            link: color_of(&env, &maps, "keyide.settings.link")?,
            link_hover: color_of(&env, &maps, "keyide.settings.link-hover")?,
            text: color_of(&env, &maps, "keyide.settings.text")?,
            text_muted: color_of(&env, &maps, "keyide.settings.text-muted")?,
            icon: color_of(&env, &maps, "keyide.settings.icon")?,
            error: color_of(&env, &maps, "keyide.settings.error")?,
        },
        vcs: Vcs {
            modified: color_of(&env, &maps, "keyide.vcs.modified")?,
            added: color_of(&env, &maps, "keyide.vcs.added")?,
            deleted: color_of(&env, &maps, "keyide.vcs.deleted")?,
            untracked: color_of(&env, &maps, "keyide.vcs.untracked")?,
            renamed: color_of(&env, &maps, "keyide.vcs.renamed")?,
            conflicted: color_of(&env, &maps, "keyide.vcs.conflicted")?,
            added_lines: color_of(&env, &maps, "keyide.vcs.added-lines")?,
            deleted_lines: color_of(&env, &maps, "keyide.vcs.deleted-lines")?,
            modified_lines: color_of(&env, &maps, "keyide.vcs.modified-lines")?,
            diff_separator_bg: color_of(&env, &maps, "keyide.vcs.diff-separator-bg")?,
            commit_editor_bg: color_of(&env, &maps, "keyide.vcs.commit-editor-bg")?,
            diff_inserted_bg: color_of(&env, &maps, "keyide.vcs.diff-inserted-bg")?,
            diff_deleted_bg: color_of(&env, &maps, "keyide.vcs.diff-deleted-bg")?,
            diff_modified_bg: color_of(&env, &maps, "keyide.vcs.diff-modified-bg")?,
            diff_conflict_bg: color_of(&env, &maps, "keyide.vcs.diff-conflict-bg")?,
            diff_content_bg: color_of(&env, &maps, "keyide.vcs.diff-content-bg")?,
            diff_header_bg: color_of(&env, &maps, "keyide.vcs.diff-header-bg")?,
            diff_header_border: color_of(&env, &maps, "keyide.vcs.diff-header-border")?,
        },
    })
}

/// `alt` 段叠在 `components` 段之上，未声明的键保持常态值——与 IntelliJ 的 alt 覆盖同构。
fn alt_overlay(section: &IdeSection) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = section
        .components
        .iter()
        .filter(|(k, _)| !is_note(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    out.extend(
        section
            .alt
            .iter()
            .filter(|(k, _)| !is_note(k))
            .map(|(k, v)| (k.clone(), v.clone())),
    );
    out
}

/// 单份主题 → 常态 + 设置覆盖档两份令牌。`defaults` 是内置主题，负责逐键回退。
pub fn resolve(theme: &Theme, defaults: &IdeSection) -> Result<IdeTheme, Error> {
    let section = theme
        .ide
        .as_ref()
        .ok_or_else(|| Error::NoIdeSection(theme.name.clone()))?;
    let env = Env {
        sections: [section, defaults],
    };
    let syntax_color = |key: &str| -> Result<Hsla, Error> {
        let token = section
            .syntax
            .get(key)
            .or_else(|| defaults.syntax.get(key))
            .ok_or_else(|| Error::MissingKey(format!("syntax.{key}")))?;
        env.color(token)
    };
    let syntax = Syntax {
        keyword: syntax_color("keyword")?,
        string: syntax_color("string")?,
        string_escape: syntax_color("string_escape")?,
        comment: syntax_color("comment")?,
        doc_comment: syntax_color("doc_comment")?,
        number: syntax_color("number")?,
        boolean: syntax_color("boolean")?,
        function: syntax_color("function")?,
        type_name: syntax_color("type")?,
        constant: syntax_color("constant")?,
        variable: syntax_color("variable")?,
        field: syntax_color("field")?,
        operator: syntax_color("operator")?,
        punctuation: syntax_color("punctuation")?,
    };
    Ok(IdeTheme {
        name: theme.name.clone(),
        mode: theme.mode,
        active: parts(section, defaults, &section.components)?,
        alt: parts(section, defaults, &alt_overlay(section))?,
        syntax,
    })
}

/// 整个主题文件里 keyide 能用的主题。没有 `ide` 段的条目属于纯 gpui-kit 主题，跳过。
pub fn build(set: &ThemeSet, defaults: &IdeSection) -> Result<Vec<IdeTheme>, Error> {
    set.themes
        .iter()
        .filter(|t| t.ide.is_some())
        .map(|t| resolve(t, defaults))
        .collect()
}

/// 表里写了却没人读的部件键。非空说明抄了个不生效的值——只在守卫测试里用。
#[cfg(test)]
pub fn unread_keys(theme: &Theme) -> Vec<String> {
    theme
        .ide
        .as_ref()
        .map(|s| {
            s.components
                .keys()
                .filter(|k| {
                    !is_note(k)
                        && !Stripe::KEYS.contains(&k.as_str())
                        && !Chrome::KEYS.contains(&k.as_str())
                        && !TitleBar::KEYS.contains(&k.as_str())
                        && !Header::KEYS.contains(&k.as_str())
                        && !Tree::KEYS.contains(&k.as_str())
                        && !Editor::KEYS.contains(&k.as_str())
                        && !DragPreview::KEYS.contains(&k.as_str())
                        && !Settings::KEYS.contains(&k.as_str())
                        && !Vcs::KEYS.contains(&k.as_str())
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// 语法映射里写了却没人读的 token。只在守卫测试里用。
#[cfg(test)]
pub fn unread_syntax_keys(theme: &Theme) -> Vec<String> {
    theme
        .ide
        .as_ref()
        .map(|s| {
            s.syntax
                .keys()
                .filter(|k| !is_note(k) && !Syntax::KEYS.contains(&k.as_str()))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// 断言用：把颜色还原成整数比较。HSL↔RGB 往返有位误差，所以按通道 ±1 容差。
/// `hex` 写成 `0xrrggbbaa`，跟主题 JSON 里的颜色字面量同一个顺序，别写反。
pub fn close_to(actual: Hsla, hex: u32) -> bool {
    use keyide_ui::kit::Rgba;
    let actual = Rgba::from(actual);
    let byte = |v: f32| (v * 255.0).round() as i32;
    let want = [
        (hex >> 24) & 0xff,
        (hex >> 16) & 0xff,
        (hex >> 8) & 0xff,
        hex & 0xff,
    ];
    [
        byte(actual.r),
        byte(actual.g),
        byte(actual.b),
        byte(actual.a),
    ]
    .iter()
    .zip(want)
    .all(|(got, w)| (got - w as i32).abs() <= 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_ui::kit::Rgba;

    fn section(json: &str) -> IdeSection {
        keyide_platform::serde_json::from_str(json).expect("测试夹具必须是合法 ide 段")
    }

    fn theme(ide: &str) -> Theme {
        keyide_platform::serde_json::from_str(&format!(
            r#"{{"name":"T","mode":"dark","ide":{ide}}}"#
        ))
        .expect("测试夹具必须是合法 theme")
    }

    /// 够跑通全部尺寸键与颜色键的最小默认主题。别名链只留测得到的那条，颜色值与内置主题等价。
    fn defaults() -> IdeSection {
        section(
            r##"{
              "scale": 1.0,
              "palette": { "gray-30": "#26282C", "gray-10": "#191A1C", "white": "#FFFFFF", "gray-120": "#C3C5CB", "green-90": "#4E9D6C", "green-80": "#338555", "red-80": "#C54E58" },
              "alias": { "layer-1-bg": "gray-30", "main-window-bg": "layer-1-bg", "icon-default-stroke": "gray-120", "icon-green-stroke": "green-90", "icon-over-accent": "white", "text-default": "white", "toolbar-bg-hovered": "white/9", "toolbar-bg-pressed": "white/16", "toolbar-border": "white/13" },
              "syntax": { "keyword": "white", "string": "white", "string_escape": "white", "comment": "white", "doc_comment": "white", "number": "white", "boolean": "white", "function": "white", "type": "white", "constant": "white", "variable": "white", "field": "white", "operator": "white", "punctuation": "white" },
              "components": {
                "keyide.stripe.width": "41",
                "keyide.stripe.cell-height": "40",
                "keyide.stripe.icon-size": "20",
                "keyide.stripe.separator-width": "24",
                "keyide.stripe.separator-height": "1",
                "keyide.stripe.separator-box-height": "11",
                "keyide.stripe.highlight-size": "30",
                "keyide.stripe.highlight-inset": "5",
                "keyide.stripe.highlight-radius": "6",
                "keyide.stripe.focused-bg": "#3871E1",
                "keyide.chrome.title-bar-height": "40",
                "keyide.chrome.status-bar-height": "32",
                "StatusBar.topBorderWidth": "0",
                "StatusBar.background": "main-window-bg",
                "keyide.islands.gap": "4",
                "keyide.islands.radius": "10",
                "keyide.title-bar.foreground": "text-default",
                "keyide.title-bar.menu-font-size": "12",
                "keyide.title-bar.icon": "icon-default-stroke",
                "keyide.title-bar.window-foreground": "icon-over-accent",
                "keyide.title-bar.run-green": "icon-green-stroke",
                "keyide.title-bar.running-background": "green-80",
                "keyide.title-bar.stop-background": "red-80",
                "keyide.title-bar.running-foreground": "white",
                "TitlePane.Button.hoverBackground": "toolbar-bg-hovered",
                "MainToolbar.Icon.pressedBackground": "toolbar-bg-pressed",
                "MainToolbar.separatorColor": "toolbar-border",
                "MainToolbar.background": "main-window-bg",
                "MainToolbar.fontSizeOffset": "0",
                "RecentProject.MainToolbarGradient.width": "600",
                "RecentProject.MainToolbarGradient.height": "300",
                "RecentProject.Color1.MainToolbarGradientStart": "#664832",
                "RecentProject.Color9.MainToolbarGradientStart": "#365439",
                "RecentProject.Color1.Avatar.Start": "#E08855",
                "RecentProject.Color1.Avatar.End": "#E9806F",
                "keyide.title-bar.open-gradient-left": "97",
                "keyide.title-bar.home-gradient-left": "96",
                "keyide.title-bar.logo-size": "16",
                "keyide.title-bar.logo-inset": "12",
                "keyide.title-bar.header-gap": "16",
                "keyide.title-bar.button-size": "30",
                "keyide.title-bar.icon-size-small": "16",
                "keyide.title-bar.icon-size-large": "20",
                "keyide.title-bar.button-radius": "8",
                "keyide.title-bar.button-gap": "4",
                "keyide.title-bar.toolbar-inset-left": "14",
                "keyide.title-bar.toolbar-top-pad": "2",
                "keyide.title-bar.combo-padding": "5",
                "keyide.title-bar.menu-item-padding-x": "6",
                "keyide.title-bar.menu-panel-extra": "0",
                "keyide.title-bar.combo-gap": "14",
                "keyide.title-bar.combo-icon-gap": "5",
                "keyide.title-bar.combo-chevron-gap": "2",
                "keyide.title-bar.avatar-size": "20",
                "keyide.title-bar.avatar-radius": "4",
                "keyide.title-bar.avatar-font-size": "13",
                "keyide.title-bar.avatar-foreground": "white",
                "keyide.title-bar.home-icon-gap": "9",
                "keyide.title-bar.window-button-width": "47",
                "keyide.title-bar.controls-gap": "8",
                "keyide.title-bar.profile-gap": "20",
                "keyide.title-bar.run-newchat-gap": "55",
                "keyide.title-bar.newchat-divider-gap": "6",
                "keyide.title-bar.newchat-search-gap": "3",
                "keyide.title-bar.toolbar-gap": "10",
                "keyide.title-bar.split-height": "20",
                "keyide.title-bar.separator-width": "1",
                "ToolWindow.Header.height": "41",
                "keyide.ui.font-size": "13",
                "ToolWindow.Header.font.size.offset": "0",
                "ToolWindow.Header.labelLeftRightInsets": "0,12,0,16",
                "ToolWindow.HeaderTab.leftRightInsets": "0,12,0,12",
                "ToolWindow.Stripe.background": "main-window-bg",
                "ToolWindow.Stripe.separatorColor": "white/13",
                "ToolWindow.Button.foreground": "gray-30",
                "ToolWindow.Button.selectedForeground": "white",
                "ActionButton.pressedBackground": "white/16",
                "ActionButton.hoverBackground": "white/9",
                "ToolWindow.Header.inactiveBackground": "gray-10",
                "ToolWindow.Header.borderColor": "gray-30",
                "ToolWindow.background": "gray-10",
                "ToolWindow.HeaderTab.hoverInactiveBackground": "white/9",
                "DefaultTabs.underlinedTabForeground": "white",
                "keyide.header.tab-height": "28",
                "keyide.header.tab-radius": "6",
                "keyide.header.tab-gap": "4",
                "keyide.header.tab-padding": "6",
                "keyide.header.tab-left": "8",
                "keyide.header.tab-selected-bg": "#26282C",
                "keyide.header.tab-selected-border": "#40434A",
                "keyide.header.tab-selected-bg-focused": "#233558",
                "keyide.header.tab-selected-border-focused": "#2E4D89",
                "Tree.rowHeight": "24",
                "Tree.border": "4,12,4,12",
                "keyide.tree.indent-step": "19",
                "keyide.tree.icon-offset": "21",
                "keyide.tree.text-offset": "40",
                "keyide.tree.chevron-size": "16",
                "keyide.tree.icon-size": "16",
                "keyide.tree.selection-radius": "4",
                "Tree.foreground": "white",
                "Tree.selectionForeground": "white",
                "Tree.selectionInactiveBackground": "gray-30",
                "keyide.tree.path-foreground": "white",
                "keyide.tree.chevron": "white",
                "keyide.tree.chevron-selected": "white",
                "keyide.editor.tab-strip-height": "41",
                "keyide.editor.chip-height": "28",
                "keyide.editor.chip-margin": "6",
                "keyide.editor.chip-left": "5",
                "keyide.editor.chip-width": "94",
                "keyide.editor.chip-radius": "3",
                "keyide.editor.chip-icon-offset": "9",
                "keyide.editor.chip-text-offset": "29",
                "keyide.editor.chip-icon-size": "16",
                "keyide.editor.line-pitch": "22",
                "keyide.editor.gutter-width": "63",
                "keyide.editor.gutter-gap": "34",
                "keyide.editor.chip-foreground": "white",
                "keyide.editor.caret-row-bg": "#1F2024",
                "keyide.editor.gutter-separator": "#323438",
                "keyide.editor.line-number-fg": "#4B5059",
                "keyide.editor.line-number-fg-current": "#9A9FA7",
                "keyide.editor.code-foreground": "#BCBEC4",
                "keyide.editor.tab-gap": "8",
                "keyide.editor.tab-action-size": "16",
                "keyide.editor.tab-action-gap": "4",
                "keyide.editor.tab-action-trailing": "4",
                "keyide.editor.dirty-dot-size": "6",
                "keyide.editor.empty-hint-font-size": "16",
                "keyide.editor.empty-hint-line-pitch": "39",
                "keyide.editor.empty-hint-gap": "8",
                "keyide.editor.empty-hint-baseline-lift": "24",
                "keyide.editor.empty-hint-label-foreground": "#73767C",
                "keyide.editor.empty-hint-shortcut-foreground": "#9FA2A8",
                "keyide.drag.area-background": "#366ACF4D",
                "keyide.drag.rail-separator": "#3871E1",
                "keyide.drag.slot-background": "#3671E580",
                "keyide.drag.slot-border": "#3871E1",
                "keyide.drag.slot-border-width": "1",
                "keyide.drag.slot-dash-length": "4",
                "keyide.drag.slot-dash-gap": "4",
                "keyide.drag.thumbnail-background": "#40434A",
                "keyide.drag.thumbnail-foreground": "#C3C5CB",
                "keyide.drag.thumbnail-opacity": "0.85",
                "keyide.drag.tooltip-background": "#33353B",
                "keyide.drag.tooltip-foreground": "#D1D3D9",
                "keyide.drag.tooltip-font-size": "12",
                "keyide.drag.tooltip-height": "34",
                "keyide.drag.tooltip-width": "104",
                "keyide.drag.tooltip-radius": "4",
                "keyide.vcs.modified": "#70AEFF",
                "keyide.vcs.added": "#73BD79",
                "keyide.vcs.deleted": "#6F737A",
                "keyide.vcs.untracked": "#E88F89",
                "keyide.vcs.renamed": "#70AEFF",
                "keyide.vcs.conflicted": "#DE6A66",
                "keyide.vcs.added-lines": "#549159",
                "keyide.vcs.deleted-lines": "#868A91",
                "keyide.vcs.modified-lines": "#375FAD",
                "keyide.vcs.diff-separator-bg": "#2B2D30",
                "keyide.vcs.commit-editor-bg": "#2B2D30",
                "keyide.vcs.diff-inserted-bg": "#294436",
                "keyide.vcs.diff-deleted-bg": "#484A4A",
                "keyide.vcs.diff-modified-bg": "#385570",
                "keyide.vcs.diff-conflict-bg": "#45302B",
                "keyide.vcs.diff-content-bg": "#2B2D30",
                "keyide.vcs.diff-header-bg": "gray-20",
                "keyide.vcs.diff-header-border": "gray-30",
                "IconBadge.infoBackground": "#548AF7",
                "EditorTabs.underTabsBorderColor": "gray-30",
                "EditorTabs.underlinedTabBackground": "#233558",
                "EditorTabs.underlinedBorderColor": "#2E4D89",
                "EditorTabs.inactiveUnderlinedTabBackground": "gray-30",
                "EditorTabs.inactiveUnderlinedTabBorderColor": "#40434A",
                "EditorTabs.hoverBackground": "white/9",
                "EditorTabs.unselectedBlend": "0.7",
                "EditorTabs.unselectedAlpha": "0.75",
                "keyide.settings.width": "1040", "keyide.settings.height": "700", "keyide.settings.sidebar-width": "260", "keyide.settings.radius": "8", "keyide.settings.sidebar-bg": "#191A1C", "keyide.settings.content-bg": "#212326", "keyide.settings.footer-bg": "#191A1C", "keyide.settings.titlebar-bg": "#26282C", "keyide.settings.menu-bg": "#26282C", "keyide.settings.menu-border": "#33353B", "keyide.settings.menu-secondary": "#73767C", "keyide.settings.border": "#26282C", "keyide.settings.input-bg": "#191A1C", "keyide.settings.input-border": "#40434A", "keyide.settings.row-selected-bg": "#2A4371", "keyide.settings.row-selected-border": "#2E4D89", "keyide.settings.row-hover-bg": "#FFFFFF10", "keyide.settings.accent": "#3871E1", "keyide.settings.accent-hover": "#538AF9", "keyide.settings.accent-foreground": "#FFFFFF", "keyide.settings.link": "#71A1FE", "keyide.settings.link-hover": "#538AF9", "keyide.settings.text": "#D1D3D9", "keyide.settings.text-muted": "#9FA2A8", "keyide.settings.icon": "#C3C5CB", "keyide.settings.error": "#F57E84"
              }
            }"##,
        )
    }

    const FULL: &str = r##"{
      "scale": 1.0,
      "palette": { "gray-30": "#26282C", "gray-10": "#191A1C", "gray-20": "#212326", "gray-40": "#33353B", "gray-80": "#73767C", "gray-100": "#9FA2A8", "gray-120": "#C3C5CB", "gray-130": "#D1D3D9", "white": "#FFFFFF", "blue-40": "#233558", "blue-60": "#2E4D89", "gray-50": "#40434A", "editor-text": "#BCBEC4", "blue-80": "#3871E1", "green-90": "#4E9D6C", "green-80": "#338555", "red-80": "#C54E58", "transparent-white-20": "#FFFFFF17", "transparent-white-30": "#FFFFFF21", "transparent-white-40": "#FFFFFF29", "gradient-1": "#664832", "gradient-9": "#365439", "avatar-1-start": "#E08855", "avatar-1-end": "#E9806F" },
      "alias": { "layer-1-bg": "gray-30", "main-window-bg": "layer-1-bg", "main-window-bg-alt": "gray-40", "layer-0-bg": "gray-10", "tool-window-bg": "layer-0-bg", "tool-window-bg-alt": "gray-20", "layer-0-border": "gray-30", "tool-window-border": "layer-0-border", "editor-border-alt": "gray-40", "editor-border": "layer-0-border", "tab-selected-bg-active": "blue-40", "tab-selected-border-active": "blue-60", "tab-selected-bg-inactive": "gray-30", "tab-selected-border-inactive": "gray-50", "accent-brand-bg": "blue-80", "core-bg-transparent-hovered": "transparent-white-20", "tab-bg-hovered": "core-bg-transparent-hovered", "toolbar-bg-hovered": "transparent-white-20", "toolbar-bg-pressed": "transparent-white-40", "toolbar-border": "transparent-white-30", "icon-default-stroke": "gray-120", "icon-green-stroke": "green-90", "icon-over-accent": "white", "text-default": "gray-130", "selection-bg-inactive": "gray-40", "text-secondary": "gray-80", "text-muted": "gray-100" },
      "components": {
        "keyide.stripe.width": "41",
        "keyide.stripe.cell-height": "40",
        "keyide.stripe.icon-size": "20",
        "keyide.stripe.separator-width": "24",
        "keyide.stripe.separator-height": "1",
        "keyide.stripe.separator-box-height": "11",
        "keyide.stripe.highlight-size": "30",
        "keyide.stripe.highlight-inset": "5",
        "keyide.stripe.highlight-radius": "6",
        "keyide.stripe.focused-bg": "blue-80",
        "keyide.chrome.title-bar-height": "40",
        "keyide.chrome.status-bar-height": "32",
        "StatusBar.topBorderWidth": "0",
        "StatusBar.background": "main-window-bg",
        "keyide.islands.gap": "4",
        "keyide.islands.radius": "10",
        "keyide.title-bar.foreground": "text-default",
        "keyide.title-bar.menu-font-size": "12",
        "keyide.title-bar.icon": "icon-default-stroke",
        "keyide.title-bar.window-foreground": "icon-over-accent",
        "keyide.title-bar.run-green": "icon-green-stroke",
        "keyide.title-bar.running-background": "green-80",
        "keyide.title-bar.stop-background": "red-80",
        "keyide.title-bar.running-foreground": "white",
        "TitlePane.Button.hoverBackground": "toolbar-bg-hovered",
        "MainToolbar.Icon.pressedBackground": "toolbar-bg-pressed",
        "MainToolbar.separatorColor": "toolbar-border",
        "MainToolbar.background": "main-window-bg",
        "MainToolbar.fontSizeOffset": "0",
        "RecentProject.MainToolbarGradient.width": "600",
        "RecentProject.MainToolbarGradient.height": "300",
        "RecentProject.Color1.MainToolbarGradientStart": "gradient-1",
        "RecentProject.Color9.MainToolbarGradientStart": "gradient-9",
        "RecentProject.Color1.Avatar.Start": "avatar-1-start",
        "RecentProject.Color1.Avatar.End": "avatar-1-end",
        "keyide.title-bar.open-gradient-left": "97",
        "keyide.title-bar.home-gradient-left": "96",
        "keyide.title-bar.logo-size": "16",
        "keyide.title-bar.logo-inset": "12",
        "keyide.title-bar.header-gap": "16",
        "keyide.title-bar.button-size": "30",
        "keyide.title-bar.icon-size-small": "16",
        "keyide.title-bar.icon-size-large": "20",
        "keyide.title-bar.button-radius": "8",
        "keyide.title-bar.button-gap": "4",
        "keyide.title-bar.toolbar-inset-left": "14",
        "keyide.title-bar.toolbar-top-pad": "2",
        "keyide.title-bar.combo-padding": "5",
        "keyide.title-bar.menu-item-padding-x": "6",
        "keyide.title-bar.menu-panel-extra": "0",
        "keyide.title-bar.combo-gap": "14",
        "keyide.title-bar.combo-icon-gap": "5",
        "keyide.title-bar.combo-chevron-gap": "2",
        "keyide.title-bar.avatar-size": "20",
        "keyide.title-bar.avatar-radius": "4",
        "keyide.title-bar.avatar-font-size": "13",
        "keyide.title-bar.avatar-foreground": "icon-over-accent",
        "keyide.title-bar.home-icon-gap": "9",
        "keyide.title-bar.window-button-width": "47",
        "keyide.title-bar.controls-gap": "8",
        "keyide.title-bar.profile-gap": "20",
        "keyide.title-bar.run-newchat-gap": "55",
        "keyide.title-bar.newchat-divider-gap": "6",
        "keyide.title-bar.newchat-search-gap": "3",
        "keyide.title-bar.toolbar-gap": "10",
        "keyide.title-bar.split-height": "20",
        "keyide.title-bar.separator-width": "1",
        "ToolWindow.Stripe.background": "main-window-bg",
        "ToolWindow.Stripe.separatorColor": "white/13",
        "ToolWindow.Button.foreground": "gray-30",
        "ToolWindow.Button.selectedForeground": "white",
        "ActionButton.pressedBackground": "toolbar-bg-pressed",
        "ActionButton.hoverBackground": "toolbar-bg-hovered",
        "ToolWindow.Header.height": "41",
        "keyide.ui.font-size": "13",
        "ToolWindow.Header.font.size.offset": "0",
        "ToolWindow.Header.labelLeftRightInsets": "0,12,0,16",
        "ToolWindow.HeaderTab.leftRightInsets": "0,12,0,12",
        "ToolWindow.Header.inactiveBackground": "tool-window-bg",
        "ToolWindow.Header.borderColor": "tool-window-border",
        "ToolWindow.background": "tool-window-bg",
        "ToolWindow.HeaderTab.hoverInactiveBackground": "tab-bg-hovered",
        "DefaultTabs.underlinedTabForeground": "text-default",
        "keyide.header.tab-height": "28",
        "keyide.header.tab-radius": "6",
        "keyide.header.tab-gap": "4",
        "keyide.header.tab-padding": "6",
        "keyide.header.tab-left": "8",
        "keyide.header.tab-selected-bg": "tab-selected-bg-inactive",
        "keyide.header.tab-selected-border": "tab-selected-border-inactive",
        "keyide.header.tab-selected-bg-focused": "tab-selected-bg-active",
        "keyide.header.tab-selected-border-focused": "tab-selected-border-active",
        "Tree.rowHeight": "24",
        "Tree.border": "4,12,4,12",
        "keyide.tree.indent-step": "19",
        "keyide.tree.icon-offset": "21",
        "keyide.tree.text-offset": "40",
        "keyide.tree.chevron-size": "16",
        "keyide.tree.icon-size": "16",
        "keyide.tree.selection-radius": "4",
        "Tree.foreground": "text-default",
        "Tree.selectionForeground": "text-default",
        "Tree.selectionInactiveBackground": "selection-bg-inactive",
        "keyide.tree.path-foreground": "text-secondary",
        "keyide.tree.chevron": "#84868C",
        "keyide.tree.chevron-selected": "#A1A5AC",
        "keyide.editor.tab-strip-height": "41",
        "keyide.editor.chip-height": "28",
        "keyide.editor.chip-margin": "6",
        "keyide.editor.chip-left": "5",
        "keyide.editor.chip-width": "94",
        "keyide.editor.chip-radius": "3",
        "keyide.editor.chip-icon-offset": "9",
        "keyide.editor.chip-text-offset": "29",
        "keyide.editor.chip-icon-size": "16",
        "keyide.editor.line-pitch": "22",
        "keyide.editor.gutter-width": "63",
        "keyide.editor.gutter-gap": "34",
        "keyide.editor.gutter-separator": "#323438",
        "keyide.editor.line-number-fg": "#4B5059",
        "keyide.editor.line-number-fg-current": "#9A9FA7",
        "keyide.editor.caret-row-bg": "#1F2024",
        "keyide.editor.code-foreground": "editor-text",
        "keyide.editor.chip-foreground": "text-default",
        "keyide.editor.empty-hint-font-size": "16",
        "keyide.editor.empty-hint-line-pitch": "39",
        "keyide.editor.empty-hint-gap": "8",
        "keyide.editor.empty-hint-baseline-lift": "24",
        "keyide.editor.empty-hint-label-foreground": "text-secondary",
        "keyide.editor.empty-hint-shortcut-foreground": "text-muted",
        "keyide.drag.area-background": "#366ACF4D",
        "keyide.drag.rail-separator": "blue-80",
        "keyide.drag.slot-background": "#3671E580",
        "keyide.drag.slot-border": "blue-80",
        "keyide.drag.slot-border-width": "1",
        "keyide.drag.slot-dash-length": "4",
        "keyide.drag.slot-dash-gap": "4",
        "keyide.drag.thumbnail-background": "gray-50",
        "keyide.drag.thumbnail-foreground": "icon-default-stroke",
        "keyide.drag.thumbnail-opacity": "0.85",
        "keyide.drag.tooltip-background": "gray-40",
        "keyide.drag.tooltip-foreground": "text-default",
        "keyide.drag.tooltip-font-size": "12",
        "keyide.drag.tooltip-height": "34",
        "keyide.drag.tooltip-width": "104",
        "keyide.drag.tooltip-radius": "4",
        "EditorTabs.underTabsBorderColor": "editor-border",
        "EditorTabs.underlinedTabBackground": "tab-selected-bg-active",
        "EditorTabs.underlinedBorderColor": "tab-selected-border-active",
        "EditorTabs.inactiveUnderlinedTabBackground": "tab-selected-bg-inactive",
        "EditorTabs.inactiveUnderlinedTabBorderColor": "tab-selected-border-inactive",
        "EditorTabs.hoverBackground": "tab-bg-hovered",
        "keyide.vcs.modified": "#70AEFF",
        "keyide.vcs.added": "#73BD79",
        "keyide.vcs.deleted": "#6F737A",
        "keyide.vcs.untracked": "#E88F89",
        "keyide.vcs.renamed": "#70AEFF",
        "keyide.vcs.conflicted": "#DE6A66",
        "keyide.vcs.added-lines": "#549159",
        "keyide.vcs.deleted-lines": "#868A91",
        "keyide.vcs.modified-lines": "#375FAD",
        "keyide.vcs.diff-separator-bg": "#2B2D30",
        "keyide.vcs.commit-editor-bg": "#2B2D30",
        "keyide.vcs.diff-inserted-bg": "#294436",
        "keyide.vcs.diff-deleted-bg": "#484A4A",
        "keyide.vcs.diff-modified-bg": "#385570",
        "keyide.vcs.diff-conflict-bg": "#45302B",
        "keyide.vcs.diff-content-bg": "#2B2D30",
        "keyide.vcs.diff-header-bg": "gray-20",
        "keyide.vcs.diff-header-border": "gray-30",
        "keyide.settings.width": "1040", "keyide.settings.height": "700", "keyide.settings.sidebar-width": "260", "keyide.settings.radius": "8", "keyide.settings.sidebar-bg": "#191A1C", "keyide.settings.content-bg": "#212326", "keyide.settings.footer-bg": "#191A1C", "keyide.settings.titlebar-bg": "#26282C", "keyide.settings.menu-bg": "#26282C", "keyide.settings.menu-border": "#33353B", "keyide.settings.menu-secondary": "#73767C", "keyide.settings.border": "#26282C", "keyide.settings.input-bg": "#191A1C", "keyide.settings.input-border": "#40434A", "keyide.settings.row-selected-bg": "#2A4371", "keyide.settings.row-selected-border": "#2E4D89", "keyide.settings.row-hover-bg": "#FFFFFF10", "keyide.settings.accent": "#3871E1", "keyide.settings.accent-hover": "#538AF9", "keyide.settings.accent-foreground": "#FFFFFF", "keyide.settings.link": "#71A1FE", "keyide.settings.link-hover": "#538AF9", "keyide.settings.text": "#D1D3D9", "keyide.settings.text-muted": "#9FA2A8", "keyide.settings.icon": "#C3C5CB", "keyide.settings.error": "#F57E84"
      },
      "alt": {
        "ToolWindow.Stripe.background": "main-window-bg-alt"
      }
    }"##;

    #[test]
    fn a_component_key_walks_the_alias_chain_to_its_hex() {
        let t = theme(FULL);
        let resolved = resolve(&t, &defaults()).unwrap();
        assert!(
            close_to(resolved.active.stripe.background, 0x26_28_2c_ff),
            "{:?}",
            Rgba::from(resolved.active.stripe.background)
        );
    }

    #[test]
    fn an_alias_cycle_is_reported_instead_of_looping() {
        // 环要挂在本主题**实际读到**的那条部件键上：部件键先查本主题再查默认主题，
        // 只往默认主题里塞，本主题的同名键会把它顶掉，这条测试就什么都没测到。
        let mut d = defaults();
        d.alias.insert("a".into(), "b".into());
        d.alias.insert("b".into(), "a".into());
        let mut t = theme(FULL);
        t.ide
            .as_mut()
            .unwrap()
            .components
            .insert("ToolWindow.Stripe.background".into(), "a".into());
        let err = resolve(&t, &d).unwrap_err();
        assert!(
            matches!(err, Error::TokenCycle(_)),
            "成环应该报 TokenCycle，实际是 {err}"
        );
    }

    #[test]
    fn an_out_of_range_scale_is_rejected_instead_of_landing_on_the_500_step() {
        // 内置主题用 gray-10..160，gpui-kit 用 shadcn 的 50..950。少了这道校验，
        // `gray-30` 会被 ColorName::Gray 接住，再静默退回 500 档。
        // 两份 palette 都得清掉：令牌查找是本主题优先，只清默认主题挡不住链条提前落地。
        let mut d = defaults();
        d.palette.clear();
        let mut t = theme(FULL);
        let section = t.ide.as_mut().unwrap();
        section.palette.clear();
        section
            .alias
            .insert("main-window-bg".into(), "gray-30".into());
        let err = resolve(&t, &d).unwrap_err();
        assert!(matches!(err, Error::UnknownToken(_)), "实际是 {err}");
    }

    #[test]
    fn a_translucent_value_stays_translucent_instead_of_a_flattened_hex() {
        let t = theme(FULL);
        let stripe = &resolve(&t, &defaults()).unwrap().active.stripe;
        let a = Rgba::from(stripe.separator).a;
        assert!(
            (a - 0.13).abs() < 0.01,
            "white/13 应留约 13% 透明度，实际 {a}"
        );
        // 半透明值不许预先混成实色，否则底色一改叠加就跟不上了。
        assert!(
            Rgba::from(stripe.separator).r > 0.9,
            "{:?}",
            Rgba::from(stripe.separator)
        );
    }

    #[test]
    fn component_sizes_follow_the_themes_density_scale() {
        let json = FULL.replace("\"scale\": 1.0", "\"scale\": 2.0");
        let stripe = &resolve(&theme(&json), &defaults()).unwrap().active.stripe;
        assert_eq!(f32::from(stripe.width), 82.0);
        assert_eq!(f32::from(stripe.cell_height), 80.0);
    }

    #[test]
    fn a_key_the_theme_omits_falls_back_to_the_default_theme() {
        let json = FULL.replace("\"keyide.stripe.width\": \"41\",", "");
        let t = theme(&json);
        let stripe = &resolve(&t, &defaults()).unwrap().active.stripe;
        assert_eq!(f32::from(stripe.width), 41.0);
    }

    #[test]
    fn the_alt_section_overrides_only_the_keys_it_declares() {
        let mut t = theme(FULL);
        t.ide
            .as_mut()
            .unwrap()
            .alt
            .insert("ToolWindow.Stripe.background".into(), "gray-10".into());
        let resolved = resolve(&t, &defaults()).unwrap();
        assert!(close_to(resolved.active.stripe.background, 0x26_28_2c_ff));
        assert!(
            close_to(resolved.alt.stripe.background, 0x19_1a_1c_ff),
            "alt 段没生效"
        );
        assert_eq!(
            f32::from(resolved.alt.stripe.width),
            41.0,
            "alt 未声明的键要沿用常态"
        );
    }

    #[test]
    fn the_builtin_theme_lands_on_the_measured_stripe_geometry() {
        // 对拍 PLAN §2.5 第 4 档实测表：改数值必须同时改实测记录。
        let t = theme(FULL);
        let stripe = &resolve(&t, &defaults()).unwrap().active.stripe;
        assert_eq!(f32::from(stripe.width), 41.0);
        assert_eq!(f32::from(stripe.cell_height), 40.0);
        assert_eq!(f32::from(stripe.icon_size), 20.0);
        assert_eq!(f32::from(stripe.separator_width), 24.0);
        assert_eq!(f32::from(stripe.separator_height), 1.0);
        // 分隔线那一格是插入式的，盒高来自 `StripeButtonSeparator.kt:23` 的首选尺寸。
        assert_eq!(f32::from(stripe.separator_box_height), 11.0);
    }

    #[test]
    fn the_chrome_heights_come_from_the_theme_keys() {
        // 壳层尺寸的唯一来源。gpui-kit 的 `TitleBar`/`StatusBar` 在 render 末尾调
        // `refine_style`，所以调用方给的 `.h()` 盖得住库里的 34 常量与 `py_1()`——
        // 值一旦不从这儿来，就退回"在控件处写字面量"（§11）。
        let resolved = resolve(&theme(FULL), &defaults()).unwrap();
        let chrome = &resolved.active.chrome;
        assert_eq!(f32::from(chrome.title_bar_height), 40.0);
        assert_eq!(f32::from(chrome.status_bar_height), 32.0);
    }

    #[test]
    fn the_title_bar_tokens_resolve_through_platform_keys_and_the_shipped_measurements() {
        // 对拍 PLAN §2.5 第 16 档：几何是实测/平台代码默认，颜色走平台叶子键或
        // ManyIslandsDark 别名链（icon-default-stroke -> gray-120、icon-green-stroke -> green-90）。
        let resolved = resolve(&theme(FULL), &defaults()).unwrap();
        let bar = &resolved.active.title_bar;
        assert_eq!(f32::from(bar.font_size), 13.0);
        assert_eq!(f32::from(bar.menu_font_size), 12.0);
        assert!(close_to(bar.foreground, 0xd1_d3_d9_ff));
        assert!(close_to(bar.icon, 0xc3_c5_cb_ff));
        assert!(close_to(bar.run_green, 0x4e_9d_6c_ff));
        assert!(close_to(bar.hover, 0xff_ff_ff_17));
        assert!(close_to(bar.pressed, 0xff_ff_ff_29));
        assert!(close_to(bar.separator, 0xff_ff_ff_21));
        assert!(close_to(bar.background, 0x26_28_2c_ff));
        assert_eq!(f32::from(bar.gradient_width), 600.0);
        assert_eq!(f32::from(bar.gradient_height), 300.0);
        assert!(close_to(bar.open_gradient, 0x66_48_32_ff));
        assert!(close_to(bar.home_gradient, 0x36_54_39_ff));
        assert!(close_to(bar.avatar_start, 0xe0_88_55_ff));
        assert!(close_to(bar.avatar_end, 0xe9_80_6f_ff));
        assert_eq!(f32::from(bar.open_gradient_left), 97.0);
        assert_eq!(f32::from(bar.home_gradient_left), 96.0);
        assert_eq!(f32::from(bar.logo_size), 16.0);
        assert_eq!(f32::from(bar.logo_inset), 12.0);
        assert_eq!(f32::from(bar.header_gap), 16.0);
        assert_eq!(f32::from(bar.button_size), 30.0);
        assert_eq!(f32::from(bar.icon_small), 16.0);
        assert_eq!(f32::from(bar.icon_large), 20.0);
        assert_eq!(f32::from(bar.button_radius), 8.0);
        assert_eq!(f32::from(bar.button_gap), 4.0);
        assert_eq!(f32::from(bar.toolbar_inset_left), 14.0);
        assert_eq!(f32::from(bar.toolbar_top_pad), 2.0);
        assert_eq!(f32::from(bar.combo_padding), 5.0);
        assert_eq!(f32::from(bar.menu_item_padding_x), 6.0);
        assert_eq!(f32::from(bar.menu_panel_extra), 0.0);
        assert_eq!(f32::from(bar.combo_gap), 14.0);
        assert_eq!(f32::from(bar.combo_icon_gap), 5.0);
        assert_eq!(f32::from(bar.combo_chevron_gap), 2.0);
        assert_eq!(f32::from(bar.avatar_size), 20.0);
        assert_eq!(f32::from(bar.avatar_radius), 4.0);
        assert_eq!(f32::from(bar.avatar_font_size), 13.0);
        assert!(close_to(bar.avatar_foreground, 0xff_ff_ff_ff));
        assert_eq!(f32::from(bar.home_icon_gap), 9.0);
        assert_eq!(f32::from(bar.window_button_width), 47.0);
        assert_eq!(f32::from(bar.controls_gap), 8.0);
        assert_eq!(f32::from(bar.profile_gap), 20.0);
        assert_eq!(f32::from(bar.run_newchat_gap), 55.0);
        assert_eq!(f32::from(bar.newchat_divider_gap), 6.0);
        assert_eq!(f32::from(bar.newchat_search_gap), 3.0);
        assert_eq!(f32::from(bar.toolbar_gap), 10.0);
        assert_eq!(f32::from(bar.split_height), 20.0);
        assert_eq!(f32::from(bar.separator_width), 1.0);
        // alt 段不覆盖任何 title-bar 键，逐键继承常态。
        assert_eq!(resolved.alt.title_bar, *bar);
    }

    #[test]
    fn a_title_bar_key_omitted_by_the_theme_falls_back_to_the_default_theme() {
        let json = FULL.replace("\"keyide.title-bar.button-size\": \"30\",", "");
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let resolved = resolve(&theme(&json), &defaults()).unwrap();
        assert_eq!(f32::from(resolved.active.title_bar.button_size), 30.0);
    }

    #[test]
    fn the_status_bar_background_follows_the_platform_leaf_key() {
        let json = FULL.replace(
            r#""StatusBar.background": "main-window-bg","#,
            r#""StatusBar.background": "tool-window-bg","#,
        );
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let resolved = resolve(&theme(&json), &defaults()).unwrap();
        assert!(close_to(
            resolved.active.chrome.status_bar_background,
            0x19_1a_1c_ff
        ));
    }

    #[test]
    fn the_status_bar_top_border_follows_the_platform_leaf_key() {
        // 键名不套 `keyide.` 前缀：`StatusBar.topBorderWidth` 在成品主题里就有（ManyIslandsDark
        // 给 0），换个主题这个数就该跟着走。这里故意写 3，验的是"真的从表里读"而不是代码里写死。
        let json = FULL.replace(
            r#""StatusBar.topBorderWidth": "0","#,
            r#""StatusBar.topBorderWidth": "3","#,
        );
        assert!(json != FULL, "夹具里必须带这条键，否则替换是空操作");
        let resolved = resolve(&theme(&json), &defaults()).unwrap();
        assert_eq!(
            f32::from(resolved.active.chrome.status_bar_top_border_width),
            3.0
        );
    }

    #[test]
    fn a_key_omitted_by_the_chrome_section_falls_back_to_the_default_theme() {
        let json = FULL.replace("\"keyide.chrome.title-bar-height\": \"40\",", "");
        let resolved = resolve(&theme(&json), &defaults()).unwrap();
        assert_eq!(f32::from(resolved.active.chrome.title_bar_height), 40.0);
    }

    #[test]
    fn the_setting_alt_section_overrides_the_chrome_heights_too() {
        // `alt` 段是 "Different tool window background" 的覆盖表，不是窗口失焦态。
        // 当前渲染固定走 active；这里只锁 alt 数据仍完整解析，且未声明的键沿用常态。
        let mut t = theme(FULL);
        t.ide
            .as_mut()
            .unwrap()
            .alt
            .insert("keyide.chrome.title-bar-height".into(), "47".into());
        let resolved = resolve(&t, &defaults()).unwrap();
        assert_eq!(f32::from(resolved.active.chrome.title_bar_height), 40.0);
        assert_eq!(f32::from(resolved.alt.chrome.title_bar_height), 47.0);
        assert_eq!(f32::from(resolved.alt.chrome.status_bar_height), 32.0);
    }

    #[test]
    fn the_selected_block_is_an_inset_rounded_square_not_the_whole_cell() {
        // PLAN §2.5 第 5 档：`SquareStripeButtonLook.paintBackground` 先减 insets 再减
        // `leftStripeIcon.padding = 5,5,5,2`，37×40 的盒落成 30×30 的块；半径 6 是
        // `stripeButtonArc = 12` 当直径用换算来的（CONVENTIONS §12 要求换算写进 `_note`）。
        let stripe = &resolve(&theme(FULL), &defaults()).unwrap().active.stripe;
        assert_eq!(f32::from(stripe.highlight_size), 30.0);
        assert_eq!(f32::from(stripe.highlight_inset), 5.0);
        assert_eq!(f32::from(stripe.highlight_radius), 6.0);
    }

    #[test]
    fn the_visible_panel_maps_to_the_pressed_state_not_the_accent_one() {
        // 缺口 2 的结案：`getState` 把 `toolWindow.isVisible` 映射成 PUSHED，
        // `selectedBackground`（#3871E1 那个 accent 蓝）只在 `isFocused()` 时用。
        // 所以"面板开着"吃 pressed 值，鼠标悬停吃 hover 值，两个都得是半透明原值。
        let stripe = &resolve(&theme(FULL), &defaults()).unwrap().active.stripe;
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
    fn the_header_band_height_is_the_platform_leaf_key_not_a_measured_guess() {
        // `ToolWindow.Header.height` 是平台真键（`JBUI.CurrentTheme.ToolWindow.headerHeight()`
        // 读它，代码默认 41；成品主题只写过 `.compact` 变体）。故意改成 47 验"真的从表里读"。
        let json = FULL.replace(
            r#""ToolWindow.Header.height": "41","#,
            r#""ToolWindow.Header.height": "47","#,
        );
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let header = &resolve(&theme(&json), &defaults()).unwrap().active.header;
        assert_eq!(f32::from(header.height), 47.);
        // 缺键时逐键回退到默认主题的 41。
        let omitted = FULL.replace(r#""ToolWindow.Header.height": "41","#, "");
        let header = &resolve(&theme(&omitted), &defaults())
            .unwrap()
            .active
            .header;
        assert_eq!(f32::from(header.height), 41.);
    }

    #[test]
    fn an_insets_string_parses_in_awt_order_top_left_bottom_right() {
        // `uiThemeParser.kt:153` 的 `parseInsets` 就是按 `JBInsets(t, l, b, r)` 四个数顺序取的。
        // 顺序写反不报错，只会把"左 12 右 16"画成"左 16 右 12"，所以四个值全给不同的数。
        let json = FULL.replace(
            r#""ToolWindow.Header.labelLeftRightInsets": "0,12,0,16","#,
            r#""ToolWindow.Header.labelLeftRightInsets": "21,22,23,24","#,
        );
        let header = &resolve(&theme(&json), &defaults()).unwrap().active.header;
        assert_eq!(f32::from(header.label_insets.top), 21.);
        assert_eq!(f32::from(header.label_insets.left), 22.);
        assert_eq!(f32::from(header.label_insets.bottom), 23.);
        assert_eq!(f32::from(header.label_insets.right), 24.);
    }

    #[test]
    fn an_insets_string_that_is_not_four_numbers_is_an_error_not_a_silent_zero() {
        // 平台侧写主题键时给的就是四个数（两值形式只存在于 `JBUI.insets(v, h)` 那个**代码默认**里）。
        // 少一个数就该报错，免得抄错格式后静默画出一个没有内缩的头部。
        let json = FULL.replace(
            r#""ToolWindow.Header.labelLeftRightInsets": "0,12,0,16","#,
            r#""ToolWindow.Header.labelLeftRightInsets": "0,12","#,
        );
        let err = resolve(&theme(&json), &defaults()).unwrap_err();
        assert!(
            matches!(err, Error::BadInsets { .. }),
            "两值写法应当报 BadInsets，实际是 {err}"
        );
    }

    #[test]
    fn the_header_font_size_is_the_base_plus_the_themes_own_offset() {
        // 基准字号在主题层取不到（九份成品主题零 `defaultFont`、无 `fonts` 段），只能实测标定；
        // 但 `ToolWindow.Header.font.size.offset` 是成品主题真写过的键（ManyIslandsDark 给 0），
        // 所以两者分开存：换主题时偏移跟着走，不必改代码。
        let json = FULL.replace(
            r#""ToolWindow.Header.font.size.offset": "0","#,
            r#""ToolWindow.Header.font.size.offset": "-1","#,
        );
        let header = &resolve(&theme(&json), &defaults()).unwrap().active.header;
        assert_eq!(f32::from(header.font_size), 12.);
    }

    #[test]
    fn the_tab_hover_keeps_its_translucent_alpha() {
        let header = &resolve(&theme(FULL), &defaults()).unwrap().active.header;
        // hover 必须是半透明原值，不许预先跟面板底色混色（§12）。
        assert!(
            close_to(header.tab_hover, 0xff_ff_ff_17),
            "{:?}",
            Rgba::from(header.tab_hover)
        );
        let a = Rgba::from(header.tab_hover).a;
        assert!(
            (a - 0.09).abs() < 0.01,
            "tab-bg-hovered 应留约 9% 透明度，实际 {a}"
        );
    }

    #[test]
    fn the_setting_alt_section_recolors_the_header_and_the_panel_backgrounds() {
        // ManyIslandsDark 的 ui.alt 段有这三条：`ToolWindow.background`、
        // `ToolWindow.Header.inactiveBackground` 都落到 tool-window-bg-alt = gray-20 = #212326，
        // `ToolWindow.Header.borderColor` 换成 editor-border-alt = gray-40 = #33353B。
        // 这些值由 "Different tool window background" 设置触发，与窗口是否聚焦无关。
        let mut t = theme(FULL);
        let section = t.ide.as_mut().unwrap();
        section
            .alt
            .insert("ToolWindow.background".into(), "tool-window-bg-alt".into());
        section.alt.insert(
            "ToolWindow.Header.inactiveBackground".into(),
            "tool-window-bg-alt".into(),
        );
        section.alt.insert(
            "ToolWindow.Header.borderColor".into(),
            "editor-border-alt".into(),
        );
        let resolved = resolve(&t, &defaults()).unwrap();
        assert!(close_to(resolved.active.header.background, 0x19_1a_1c_ff));
        assert!(close_to(resolved.alt.header.background, 0x21_23_26_ff));
        assert!(close_to(
            resolved.alt.header.panel_background,
            0x21_23_26_ff
        ));
        assert!(close_to(resolved.alt.header.border, 0x33_35_3b_ff));
    }

    #[test]
    fn the_tree_row_geometry_lands_on_the_measured_table() {
        // 对拍 PLAN §2.5 第 15 档几何表：行高 24、内缩 4,12,4,12、步进 19，
        // 以及图标/文字/箭头的三处实测落点偏移。动这些数必须同时动实测记录。
        let tree = &resolve(&theme(FULL), &defaults()).unwrap().active.tree;
        assert_eq!(f32::from(tree.row_height), 24.);
        assert_eq!(
            (
                f32::from(tree.insets.top),
                f32::from(tree.insets.left),
                f32::from(tree.insets.bottom),
                f32::from(tree.insets.right)
            ),
            (4., 12., 4., 12.)
        );
        assert_eq!(f32::from(tree.indent_step), 19.);
        assert_eq!(f32::from(tree.icon_offset), 21.);
        assert_eq!(f32::from(tree.text_offset), 40.);
        assert_eq!(f32::from(tree.chevron_size), 16.);
        assert_eq!(f32::from(tree.icon_size), 16.);
        assert_eq!(f32::from(tree.selection_radius), 4.);
    }

    #[test]
    fn the_tree_colors_resolve_through_the_platform_leaf_keys() {
        // 第 15 档的色链：文字与选中文字走通配 text-default，选中底色走失焦档
        // （参照图那棵树的选中块实测 (51,53,59) = gray-40），灰路径走 text-secondary；
        // 箭头两枚色在主题里零命中，进表的是实测令牌。
        let tree = &resolve(&theme(FULL), &defaults()).unwrap().active.tree;
        assert!(close_to(tree.foreground, 0xd1_d3_d9_ff));
        assert!(close_to(tree.selected_foreground, 0xd1_d3_d9_ff));
        assert!(close_to(tree.selected_background, 0x33_35_3b_ff));
        assert!(close_to(tree.path_foreground, 0x73_76_7c_ff));
        assert!(close_to(tree.chevron, 0x84_86_8c_ff));
        assert!(close_to(tree.chevron_selected, 0xa1_a5_ac_ff));
    }

    #[test]
    fn a_tree_key_omitted_by_the_theme_falls_back_to_the_default_theme() {
        let json = FULL.replace(r#""Tree.rowHeight": "24","#, "");
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let tree = &resolve(&theme(&json), &defaults()).unwrap().active.tree;
        assert_eq!(f32::from(tree.row_height), 24.);
    }

    #[test]
    fn the_tree_row_height_is_read_from_the_table_not_hardcoded() {
        // `Tree.rowHeight` 是平台真叶子键（ManyIslandsDark 给 24、基线 LAF 给 20）。
        // 故意写 28 验"真的从表里读"而不是代码里写死。
        let json = FULL.replace(r#""Tree.rowHeight": "24","#, r#""Tree.rowHeight": "28","#);
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let tree = &resolve(&theme(&json), &defaults()).unwrap().active.tree;
        assert_eq!(f32::from(tree.row_height), 28.);
    }

    #[test]
    fn an_editor_key_omitted_by_the_theme_falls_back_to_the_default_theme() {
        let json = FULL.replace(r#""keyide.editor.line-pitch": "22","#, "");
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let editor = &resolve(&theme(&json), &defaults()).unwrap().active.editor;
        assert_eq!(f32::from(editor.line_pitch), 22.);
    }
}
