//! 设计令牌层：界面上每个尺寸与颜色的唯一来源（CONVENTIONS §11、§12）。
//!
//! 结构对齐 IntelliJ Platform 的 `theme.json`：调色板 L0 → 语义别名 L1 → 部件键 L2 → 控件只读 L2。
//! 一个主题一份 JSON，`colors` 段归 gpui-kit 读，`ide` 段归这里读，所以**加主题、改配色、调尺寸
//! 都不必动 `src/` 里的任何一行**。装载入口是 `install`，取值入口是 `theme`。

pub mod loader;
pub mod resolve;
pub mod schema;

use std::path::Path;
use std::sync::Arc;

use keyide_platform::Application;
use keyide_ui::api::kit::component::ActiveTheme as _;
use keyide_ui::api::kit::component::highlighter::ThemeStyle;
use keyide_ui::api::kit::{App, Global, Hsla, Pixels, Rgba, px};

pub use resolve::{
    Chrome, DragPreview, Editor, Header, IdeTheme, Insets, Settings, Stripe, Syntax, TitleBar,
    Tree, Vcs,
};

/// 图标本体的边长 → 喂给 `Sizable::with_size` 的折算值。
///
/// gpui-kit 的 `Button` 不开放单独的图标尺寸，它按 `size × 0.75` 反推图标
/// （`button/button.rs` 的 `icon_size` 回退分支），而令牌里存的是实测的本体 20 像素，所以除回去。
/// 这个 0.75 是组件库的行为，不是设计数值，因此不进主题表。
pub fn button_icon_token(glyph: Pixels) -> Pixels {
    px(f32::from(glyph) / 0.75)
}

/// 装着的主题、当前选中的那一份，以及装载失败清单。
struct CurrentTheme {
    all: Vec<Arc<IdeTheme>>,
    active: Arc<IdeTheme>,
    /// 独立的语法配色方案名；`None` 表示跟随当前界面主题。
    syntax_theme: Option<String>,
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
            syntax_theme: None,
            failures: Vec::new(),
        }
    }
}

/// 装载主题目录，返回失败清单：坏文件不拦启动，但必须看得见（§4 降级要可见）。
pub fn install(themes_dir: &Path, cx: &mut App) -> Vec<String> {
    install_internal(themes_dir, None, cx)
}

/// 装载主题目录 + 插件 `THEME_PACKAGE_EP` 主题包；调用点在插件装载之后。
pub fn install_with_application(
    themes_dir: &Path,
    application: &Application,
    cx: &mut App,
) -> Vec<String> {
    install_internal(themes_dir, Some(application), cx)
}

fn install_internal(
    themes_dir: &Path,
    application: Option<&Application>,
    cx: &mut App,
) -> Vec<String> {
    let mut current = CurrentTheme::default();
    for loaded in loader::discover(themes_dir) {
        match loaded {
            Ok(theme) => current.add(Arc::new(theme)),
            Err(err) => current.failures.push(err.to_string()),
        }
    }
    if let Some(application) = application {
        for entry in application
            .extensions()
            .items(&keyide_platform::appearance::THEME_PACKAGE_EP)
        {
            let package = &*entry.value;
            match loader::parse_source(&package.source, &package.id) {
                Ok(themes) => {
                    if themes.is_empty() {
                        current.failures.push(format!(
                            "插件 {} 的主题包 {} 没有可用主题",
                            entry.plugin.0, package.id
                        ));
                    }
                    for theme in themes {
                        current.add(Arc::new(theme));
                    }
                }
                Err(err) => current.failures.push(format!(
                    "插件 {} 的主题包 {} 解析失败: {err}",
                    entry.plugin.0, package.id
                )),
            }
        }
    }
    // 当前主题要跟 gpui-kit 的明暗态对上，否则深色壳会配出一半浅一半深的画面。
    let mode = cx.theme().mode;
    if let Some(matching) = current.all.iter().find(|t| t.mode == mode) {
        current.active = matching.clone();
    }
    let failures = current.failures.clone();
    let active = current.active.clone();
    cx.set_global(current);
    keyide_ui::api::design::install_current_ide_theme(cx, active);
    keyide_ui::api::design::install_current_fonts(
        cx,
        keyide_ui::api::design::UiFonts {
            mono: "JetBrains Mono".to_string(),
            ui: "Microsoft YaHei UI".to_string(),
        },
    );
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

/// 只读快照：内置默认主题（供外观测试比较默认/切换后的令牌差异）。
pub fn builtin_default_theme() -> Arc<IdeTheme> {
    loader::builtin_default()
}

/// 当前可用主题（名称 + 明暗模式）。
pub fn available(cx: &App) -> Vec<(String, keyide_ui::api::kit::component::ThemeMode)> {
    cx.global::<CurrentTheme>()
        .all
        .iter()
        .map(|theme| (theme.name.clone(), theme.mode))
        .collect()
}

/// 切换激活主题；校验存在后替换 `CurrentTheme::active`，GPUI 基础主题由外观运行时同步。
pub fn activate_theme(
    name: &str,
    cx: &mut App,
) -> Result<keyide_ui::api::kit::component::ThemeMode, String> {
    let (mode, active) = {
        let current = cx.global_mut::<CurrentTheme>();
        let Some(found) = current.all.iter().find(|theme| theme.name == name).cloned() else {
            return Err(format!("找不到主题: {name}"));
        };
        let mode = found.mode;
        current.active = found.clone();
        (mode, found)
    };
    keyide_ui::api::design::install_current_ide_theme(cx, active);
    Ok(mode)
}

/// 选独立语法配色方案；`None` 跟随当前界面主题。
pub fn set_syntax_theme(name: Option<&str>, cx: &mut App) -> Result<(), String> {
    let current = cx.global_mut::<CurrentTheme>();
    if let Some(name) = name {
        if !current.all.iter().any(|theme| theme.name == name) {
            return Err(format!("找不到语法配色方案: {name}"));
        }
        current.syntax_theme = Some(name.to_string());
    } else {
        current.syntax_theme = None;
    }
    Ok(())
}

/// 当前选定的独立语法配色方案名；`None` 表示跟随界面主题。
pub fn active_syntax_theme(cx: &App) -> Option<String> {
    cx.global::<CurrentTheme>().syntax_theme.clone()
}

/// 当前语法配色：独立方案优先，否则跟随当前界面主题。
pub fn syntax(cx: &App) -> &Syntax {
    let current = cx.global::<CurrentTheme>();
    let theme = current
        .syntax_theme
        .as_deref()
        .and_then(|name| current.all.iter().find(|theme| theme.name == name))
        .unwrap_or(&current.active);
    &theme.syntax
}

/// 竖条令牌。渲染路径只读常态档；IntelliJ 的 `ui.alt.*` 由设置项
/// `differentToolwindowBackground` 控制，不是窗口焦点态。
pub fn stripe(cx: &App) -> &Stripe {
    &theme(cx).active.stripe
}

/// 壳层令牌：标题栏与状态栏的高度。选择规则同 [`stripe`]。
pub fn chrome(cx: &App) -> &Chrome {
    &theme(cx).active.chrome
}

/// 标题栏令牌：三态布局的几何、配色与渐变参数。选择规则同 [`stripe`]。
pub fn title_bar(cx: &App) -> &TitleBar {
    &theme(cx).active.title_bar
}

/// 面板头令牌：41 高的标题带 + 标签条。选择规则同 [`stripe`]。
pub fn header(cx: &App) -> &Header {
    &theme(cx).active.header
}

/// 文件树行令牌：行高、缩进与三处落点偏移。选择规则同 [`stripe`]。
pub fn tree(cx: &App) -> &Tree {
    &theme(cx).active.tree
}

/// 设置对话框令牌（P6.2）：表面/侧栏/内容/页脚/控件/强调色与几何。
pub fn settings(cx: &App) -> &Settings {
    &theme(cx).active.settings
}

/// 编辑区表面令牌：chip 几何、行号与光标行颜色。选择规则同 [`stripe`]。
pub fn editor(cx: &App) -> &Editor {
    &theme(cx).active.editor
}

/// 工具窗拖拽预览令牌：目标区域高亮、竖条占位、缩略图与提示框。
pub fn drag(cx: &App) -> &DragPreview {
    &theme(cx).active.drag
}

/// VCS 工作区与提交面板令牌（INF-P1.4a）：文件状态色、差异行色与提交编辑区底色。
pub fn vcs(cx: &App) -> &Vcs {
    &theme(cx).active.vcs
}

/// 与 IntelliJ `ColorUtil.blendColorsInRgb(bg, fg, value)` 同式的 RGB 混合：
/// 每个通道取 `sqrt(bg² * (1 - value) + fg² * value)`（ColorUtil.java:443-462）。
/// 输出不透明色，与 Java `new Color(r, g, b)` 一致；用来还原未选中标签的变淡文字。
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
        a: 1.0,
    })
}

/// 把编辑区实测色注入 gpui-kit 的高亮主题：编辑区底、行号区底、光标行带、代码前景。
///
/// `HighlightTheme` 是 `#[non_exhaustive]`（registry.rs:498），跨 crate 不能构造，
/// 只能 `Arc::make_mut` 就地改字段。必须在 `Theme::change` 与 [`install`] 之后调用
/// （app::init 里 `sync_overlay_offsets` 旁边）——换主题会重写 `highlight_theme`，
/// 早改等于白改。走 `Theme::update` 而不是 `global_mut`：前者同步 base 层并刷新
/// 已开窗口的主题快照（component/theme/mod.rs:308）。
pub fn apply_editor_surface(cx: &mut App) {
    let caret_row_bg = editor(cx).caret_row_bg;
    let code_text = editor(cx).code_text;
    let surface = settings(cx).clone();
    let syntax = syntax(cx).clone();
    let style_with_font = |color: Hsla, font_style: Option<&str>| -> ThemeStyle {
        keyide_platform::serde_json::from_value(
            keyide_platform::serde_json::json!({ "color": color, "font_style": font_style }),
        )
        .expect("内置配色可被 HighlightTheme 的 ThemeStyle 反序列化")
    };
    let style = |color| style_with_font(color, None);
    // 编辑区底色由 dock 圆角组容器承担，编辑器自身透明才能露出圆角与根渐变。
    let panel_bg = Hsla::transparent_black();
    keyide_ui::api::kit::component::Theme::update(cx, |theme| {
        let style_ref = &mut std::sync::Arc::make_mut(&mut theme.highlight_theme).style;
        style_ref.editor_background = Some(panel_bg);
        style_ref.editor_gutter_background = Some(panel_bg);
        style_ref.editor_active_line = Some(caret_row_bg);
        style_ref.editor_foreground = Some(code_text);
        let colors = &mut style_ref.syntax;
        colors.keyword = Some(style(syntax.keyword));
        colors.string = Some(style(syntax.string));
        colors.string_escape = Some(style(syntax.string_escape));
        colors.comment = Some(style(syntax.comment));
        colors.comment_doc = Some(style_with_font(syntax.doc_comment, Some("italic")));
        colors.number = Some(style(syntax.number));
        colors.boolean = Some(style(syntax.boolean));
        colors.function = Some(style(syntax.function));
        colors.type_ = Some(style(syntax.type_name));
        colors.constant = Some(style(syntax.constant));
        colors.variable = Some(style(syntax.variable));
        colors.property = Some(style(syntax.field));
        colors.operator = Some(style(syntax.operator));
        colors.punctuation = Some(style(syntax.punctuation));
        colors.punctuation_bracket = Some(style(syntax.punctuation));
        colors.punctuation_delimiter = Some(style(syntax.punctuation));
        // 把编辑区补全/悬停/代码动作弹层对齐 IDEA Islands 弹出面：
        // Popup.background = gray-30、Popup.borderColor = gray-40、选中条 blue-50、链接 blue-100。
        theme.colors.popover = surface.menu_bg;
        theme.colors.popover_foreground = surface.text;
        theme.colors.border = surface.menu_border;
        theme.colors.foreground = surface.text;
        theme.colors.muted_foreground = surface.text_muted;
        theme.colors.list = surface.menu_bg;
        theme.colors.list_active = surface.row_selected_bg;
        theme.colors.list_hover = surface.row_hover_bg;
        theme.colors.accent = surface.row_selected_bg;
        theme.colors.accent_foreground = surface.text;
        theme.colors.blue = surface.link;
        theme.colors.link = surface.link;
        theme.colors.link_hover = surface.link_hover;
        theme.colors.selection = surface.row_selected_bg;
        theme.colors.caret = surface.link;
    });
}

/// UIF-2 通用主题适配：把当前产品主题的解析结果投影为 `keyide_ui::api::design::UITheme`。
/// 产品主题 JSON/渲染路径保持不变，通用层用同一份令牌做元数据/校验/组件样式。
pub fn ui_theme(cx: &App) -> keyide_ui::api::design::UITheme {
    use keyide_platform::appearance::ThemeKind;
    use keyide_platform::ui::theme::ThemeTokenMetadata;
    let theme = theme(cx);
    let kind = match theme.mode {
        keyide_ui::api::kit::component::ThemeMode::Dark => ThemeKind::Dark,
        _ => ThemeKind::Light,
    };
    let settings = &theme.active.settings;
    let title_bar = &theme.active.title_bar;
    let chrome = &theme.active.chrome;
    let color = |hsla: Hsla| keyide_ui::api::design::UiColor::new(hsla);
    let metadata: Vec<ThemeTokenMetadata> = ui_theme_metadata();
    keyide_ui::api::design::UITheme::new(theme.name.clone(), theme.name.clone(), kind)
        .with_metadata(metadata)
        .with_color("named.text", color(settings.text))
        .with_color("named.textMuted", color(settings.text_muted))
        .with_color("named.accent", color(settings.accent))
        .with_color("named.background", color(settings.content_bg))
        .with_color("named.panel", color(settings.sidebar_bg))
        .with_color("named.border", color(settings.border))
        .with_color("named.error", color(settings.error))
        .with_color("named.info", color(settings.link))
        .with_color("named.warning", color(settings.accent_hover))
        .with_color("Popup.background", color(settings.menu_bg))
        .with_color("Popup.borderColor", color(settings.menu_border))
        .with_color("Settings.sidebarBackground", color(settings.sidebar_bg))
        .with_color("Settings.contentBackground", color(settings.content_bg))
        .with_color("Settings.inputBackground", color(settings.input_bg))
        .with_color("Settings.inputBorder", color(settings.input_border))
        .with_color("Settings.border", color(settings.border))
        .with_color("Settings.accent", color(settings.accent))
        .with_color("Settings.text", color(settings.text))
        .with_color("Settings.textMuted", color(settings.text_muted))
        .with_color("MainToolbar.background", color(title_bar.background))
        .with_color("StatusBar.background", color(chrome.status_bar_background))
        .with_color("Window.foreground", color(title_bar.foreground))
        .with_color("Editor.background", color(settings.content_bg))
        .with_color("Selection.background", color(settings.row_selected_bg))
        .with_color("Hover.background", color(settings.row_hover_bg))
        .with_color("Pressed.background", color(title_bar.pressed))
        .with_value("keyide.ui.font-size", "13")
        .with_value("keyide.ui.small-font-size", "12")
        .with_value("keyide.ui.radius", "4")
}

/// 产品主题令牌元数据（覆盖 `ui_theme` 暴露的全部 key；注册到 `keyide.themeTokenMetadata` EP）。
pub fn ui_theme_metadata() -> Vec<keyide_platform::ui::theme::ThemeTokenMetadata> {
    use keyide_platform::ui::theme::{ThemeTokenMetadata, TokenKind};
    let color = |key: &str, desc: &str| {
        ThemeTokenMetadata::new(key, TokenKind::Color, desc)
            .with_source("product-theme")
            .with_since("2026.3")
    };
    vec![
        color("named.text", "命名色：默认文字"),
        color("named.textMuted", "命名色：弱化文字"),
        color("named.accent", "命名色：强调色"),
        color("named.background", "命名色：内容背景"),
        color("named.panel", "命名色：面板背景"),
        color("named.border", "命名色：边框"),
        color("named.error", "命名色：错误"),
        color("named.info", "命名色：信息/链接"),
        color("named.warning", "命名色：警告"),
        color("Popup.background", "弹出菜单背景"),
        color("Popup.borderColor", "弹出菜单描边"),
        color("Settings.sidebarBackground", "设置侧栏背景"),
        color("Settings.contentBackground", "设置内容背景"),
        color("Settings.inputBackground", "输入框背景"),
        color("Settings.inputBorder", "输入框边框"),
        color("Settings.border", "设置边框"),
        color("Settings.accent", "设置强调色"),
        color("Settings.text", "设置正文色"),
        color("Settings.textMuted", "设置弱化文字"),
        color("MainToolbar.background", "主工具栏/标题栏背景"),
        color("StatusBar.background", "状态栏背景"),
        color("Window.foreground", "窗口前景"),
        color("Editor.background", "编辑器背景"),
        color("Selection.background", "选中行背景"),
        color("Hover.background", "悬停行背景"),
        color("Pressed.background", "按下态背景"),
        ThemeTokenMetadata::new("keyide.ui.font-size", TokenKind::String, "UI 基准字号")
            .with_source("product-theme"),
        ThemeTokenMetadata::new("keyide.ui.small-font-size", TokenKind::String, "UI 小字号")
            .with_source("product-theme"),
        ThemeTokenMetadata::new("keyide.ui.radius", TokenKind::String, "控件圆角")
            .with_source("product-theme"),
    ]
}

/// 通用组件样式适配：从当前产品主题 `Settings` 令牌映射到 `UiComponentStyle`。
pub fn ui_component_style(cx: &App) -> keyide_ui::api::components::UiComponentStyle {
    let settings = settings(cx);
    let color = |hsla: Hsla| keyide_ui::api::design::UiColor::new(hsla);
    keyide_ui::api::components::UiComponentStyle {
        text: color(settings.text),
        text_muted: color(settings.text_muted),
        background: color(settings.content_bg),
        panel_background: color(settings.sidebar_bg),
        content_background: color(settings.content_bg),
        input_background: color(settings.input_bg),
        input_border: color(settings.input_border),
        border: color(settings.border),
        accent: color(settings.link),
        selected_background: color(settings.content_bg),
        hover: color(settings.row_hover_bg),
        pressed: color(settings.row_selected_bg),
        error: color(settings.error),
        warning: color(settings.accent_hover),
        info: color(settings.link),
        radius: 4.0,
        font_size: 13.0,
        small_font_size: 12.0,
        control_height: 24.0,
        control_padding_x: 8.0,
    }
}

/// 产品图标表适配为通用 `IconRegistry`（逻辑图标名 → 深/浅字节；不直接读取文件）。
pub fn ui_icon_registry() -> keyide_ui::api::design::IconRegistry {
    use keyide_platform::ui::theme::{IconDescriptor, IconSource};
    let mut registry = keyide_ui::api::design::IconRegistry::new();
    for asset in crate::icon_table::ICON_TABLE {
        let light = asset.light.unwrap_or(asset.dark);
        let descriptor = IconDescriptor::new(asset.key, IconSource::bytes(light.to_vec()))
            .with_dark_variant(IconSource::bytes(asset.dark.to_vec()))
            .with_size(16);
        let _ = registry.register(descriptor);
    }
    registry
}

/// 通用主题/图标适配健康检查（只读适配，不改变产品外观；失败写统一日志）。
pub fn health_check(cx: &App) {
    let generic_theme = ui_theme(cx);
    let metadata =
        keyide_ui::api::design::ThemeMetadataRegistry::with_metadata(ui_theme_metadata());
    let report = metadata.validate_theme(&generic_theme);
    if !report.is_ok() {
        keyide_platform::debug_log::error(format!(
            "通用主题元数据校验失败: missing={:?} unknown={:?} deprecated={:?}",
            report.missing, report.unknown, report.deprecated
        ));
    }
    let icons = ui_icon_registry();
    if icons.is_empty() {
        keyide_platform::debug_log::error("通用图标注册表为空");
    }
}

/// 当前主题的五组渲染令牌。`IdeTheme` 不保留转发方法，避免与这里的双入口重复。
#[cfg(test)]
struct RenderTokens<'a>(&'a IdeTheme);

#[cfg(test)]
impl RenderTokens<'_> {
    fn theme(&self) -> &IdeTheme {
        self.0
    }

    fn stripe(&self) -> &Stripe {
        &self.0.active.stripe
    }

    fn chrome(&self) -> &Chrome {
        &self.0.active.chrome
    }

    fn title_bar(&self) -> &TitleBar {
        &self.0.active.title_bar
    }

    fn header(&self) -> &Header {
        &self.0.active.header
    }

    fn tree(&self) -> &Tree {
        &self.0.active.tree
    }

    fn editor(&self) -> &Editor {
        &self.0.active.editor
    }

    fn drag(&self) -> &DragPreview {
        &self.0.active.drag
    }

    fn settings(&self) -> &Settings {
        &self.0.active.settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_ui::api::kit::Rgba;
    use resolve::close_to;

    #[test]
    fn the_shipped_theme_lands_on_the_measured_stripe_geometry() {
        // 对拍 PLAN §2.5 第 4 档实测表：动这四个数必须同时动实测记录，不许凭手感。
        let shipped = RenderTokens(&loader::builtin_default());
        let stripe = shipped.stripe();
        assert_eq!(f32::from(stripe.width), 41.);
        assert_eq!(f32::from(stripe.cell_height), 40.);
        assert_eq!(f32::from(stripe.icon_size), 20.);
        assert_eq!(f32::from(stripe.separator_width), 24.);
        assert_eq!(f32::from(stripe.separator_height), 1.);
        // 分隔线是占一格高度的插入式组件，盒高 11 出自 `StripeButtonSeparator.getPreferredSize`
        // 的硬编码 `JBDimension(32, 11)`，不是量出来的。
        assert_eq!(f32::from(stripe.separator_box_height), 11.);
        assert!(close_to(stripe.focused_bg, 0x38_71_e1_ff));
    }

    #[test]
    fn the_shipped_theme_lands_on_the_measured_chrome_heights() {
        // 标题栏 40 = 平台常量 CustomHeader.HEADER_HEIGHT_NORMAL，三张 2026-12-16 真值图实测
        // 同为 40（§2.5 第 16 档；旧值 43 来自 2026-12-14 截图，已作废）；状态栏 32 不变。
        let shipped = RenderTokens(&loader::builtin_default());
        let chrome = shipped.chrome();
        assert_eq!(f32::from(chrome.title_bar_height), 40.);
        assert_eq!(f32::from(chrome.status_bar_height), 32.);
        assert!(
            close_to(chrome.status_bar_background, 0x26_28_2c_ff),
            "状态栏底色必须来自 StatusBar.background = main-window-bg"
        );
    }

    #[test]
    fn the_shipped_theme_lands_on_the_measured_settings_window() {
        // R3-01：对拍 `.scratch/idea-ref/settings/idea-settings-overview.png`（IDEA 2026.3
        // Settings 客户区 884×692；全窗底 #191A1C、侧栏 256 含 1px 分隔线、选中条 #2A4371、
        // 主按钮 #3871E1、禁用文字 #4C4F56、正文 #D1D3D9）。改数必须同步测量表。
        let shipped = RenderTokens(&loader::builtin_default());
        let settings = shipped.settings();
        assert_eq!(f32::from(settings.width), 884.);
        assert_eq!(f32::from(settings.height), 692.);
        assert_eq!(f32::from(settings.sidebar_width), 256.);
        assert!(close_to(settings.sidebar_bg, 0x19_1a_1c_ff));
        assert!(close_to(settings.content_bg, 0x19_1a_1c_ff));
        assert!(close_to(settings.footer_bg, 0x19_1a_1c_ff));
        assert!(close_to(settings.titlebar_bg, 0x19_1a_1c_ff));
        assert!(close_to(settings.border, 0x26_28_2c_ff));
        assert!(close_to(settings.row_selected_bg, 0x2a_43_71_ff));
        assert!(close_to(settings.accent, 0x38_71_e1_ff));
        assert!(close_to(settings.text, 0xd1_d3_d9_ff));
        assert!(close_to(settings.text_disabled, 0x4c_4f_56_ff));
        // R3-02 余项：行右工程范围图标 #6F737A（实拍 9×8 像素）与侧栏滚动条
        // ManyIslandsDark ScrollBar.thumbColor #80808059（叠 #191A1C 实测 #3D3E3F）。
        assert!(close_to(settings.scope_icon, 0x6f_73_7a_ff));
        assert!(close_to(settings.scrollbar_thumb, 0x80_80_80_59));
        // R3-03 逐页像素：外观页说明次要文本 #73767C、复选框未选中 #2B2D30/#5A5D63、
        // 选中底 #3574F0（`.scratch/idea-ref/settings/look-feel.png` 实测）。
        assert!(close_to(settings.text_secondary, 0x73_76_7c_ff));
        assert!(close_to(settings.control_bg, 0x2b_2d_30_ff));
        assert!(close_to(settings.control_border, 0x5a_5d_63_ff));
        assert!(close_to(settings.checkbox_checked, 0x35_74_f0_ff));
        // 可访问性页禁用态已勾选复选框实拍 #393B40。
        assert!(close_to(settings.control_disabled_bg, 0x39_3b_40_ff));
    }

    #[test]
    fn the_shipped_theme_lands_on_the_measured_title_bar_tokens() {
        // 对拍 PLAN §2.5 第 16 档：渐变 600×300、中心 97/96，颜色与几何逐条锁住。
        let shipped = RenderTokens(&loader::builtin_default());
        let bar = shipped.title_bar();
        assert_eq!(f32::from(bar.font_size), 13.);
        assert_eq!(f32::from(bar.menu_font_size), 12.);
        assert!(close_to(bar.foreground, 0xd1_d3_d9_ff));
        assert!(close_to(bar.icon, 0xc3_c5_cb_ff));
        assert!(close_to(bar.window_foreground, 0xff_ff_ff_ff));
        assert!(close_to(bar.run_green, 0x4e_9d_6c_ff));
        assert!(close_to(bar.running_background, 0x33_85_55_ff));
        assert!(close_to(bar.stop_background, 0xc5_4e_58_ff));
        assert!(close_to(bar.running_foreground, 0xff_ff_ff_ff));
        assert!(close_to(bar.hover, 0xff_ff_ff_17));
        assert!(close_to(bar.pressed, 0xff_ff_ff_29));
        assert!(close_to(bar.separator, 0xff_ff_ff_21));
        assert!(close_to(bar.background, 0x26_28_2c_ff));
        assert_eq!(f32::from(bar.gradient_width), 600.);
        assert_eq!(f32::from(bar.gradient_height), 300.);
        assert!(close_to(bar.open_gradient, 0x66_48_32_ff));
        assert!(close_to(bar.home_gradient, 0x48_31_4a_ff));
        assert!(close_to(bar.avatar_start, 0xe0_88_55_ff));
        assert!(close_to(bar.avatar_end, 0xe9_80_6f_ff));
        assert_eq!(f32::from(bar.open_gradient_left), 97.);
        assert_eq!(f32::from(bar.home_gradient_left), 96.);
        assert_eq!(f32::from(bar.logo_size), 16.);
        assert_eq!(f32::from(bar.logo_inset), 12.);
        assert_eq!(f32::from(bar.header_gap), 16.);
        assert_eq!(f32::from(bar.button_size), 30.);
        assert_eq!(f32::from(bar.icon_small), 16.);
        assert_eq!(f32::from(bar.icon_large), 20.);
        assert_eq!(f32::from(bar.button_radius), 8.);
        assert_eq!(f32::from(bar.button_gap), 4.);
        assert_eq!(f32::from(bar.toolbar_inset_left), 14.);
        assert_eq!(f32::from(bar.toolbar_top_pad), 2.);
        assert_eq!(f32::from(bar.combo_padding), 5.);
        assert_eq!(f32::from(bar.menu_item_padding_x), 6.);
        assert_eq!(f32::from(bar.menu_panel_extra), 0.);
        assert_eq!(f32::from(bar.combo_gap), 14.);
        assert_eq!(f32::from(bar.combo_icon_gap), 5.);
        assert_eq!(f32::from(bar.combo_chevron_gap), 2.);
        assert_eq!(f32::from(bar.avatar_size), 20.);
        assert_eq!(f32::from(bar.avatar_radius), 4.);
        assert_eq!(f32::from(bar.avatar_font_size), 13.);
        assert!(close_to(bar.avatar_foreground, 0xff_ff_ff_ff));
        assert_eq!(f32::from(bar.home_icon_gap), 9.);
        assert_eq!(f32::from(bar.window_button_width), 47.);
        assert_eq!(f32::from(bar.controls_gap), 8.);
        assert_eq!(f32::from(bar.profile_gap), 20.);
        assert_eq!(f32::from(bar.run_newchat_gap), 55.);
        assert_eq!(f32::from(bar.newchat_divider_gap), 6.);
        assert_eq!(f32::from(bar.newchat_search_gap), 3.);
        assert_eq!(f32::from(bar.toolbar_gap), 10.);
        assert_eq!(f32::from(bar.split_height), 20.);
        let header = shipped.header();
        assert!(close_to(header.tab_selected_bg_focused, 0x23_35_58_ff));
        assert!(close_to(header.tab_selected_border_focused, 0x2e_4d_89_ff));
        assert_eq!(f32::from(bar.separator_width), 1.);
    }

    #[test]
    fn the_shipped_theme_lands_on_the_p2_editor_tab_tokens() {
        // 对拍 PLAN §2.5 第 17 档：多标签间距来自 IslandsTabPainter hOffset=4（两侧 8），
        // 动作位 16/间隙 4/右留白 4，脏点色 IconBadge.INFORMATION 暗档默认 #548AF7（JBUI.java:948）。
        let shipped = RenderTokens(&loader::builtin_default());
        let editor = shipped.editor();
        assert_eq!(f32::from(editor.tab_gap), 8.);
        assert_eq!(f32::from(editor.tab_action_size), 16.);
        assert_eq!(f32::from(editor.tab_action_gap), 4.);
        assert_eq!(f32::from(editor.tab_action_trailing), 4.);
        assert_eq!(f32::from(editor.dirty_dot_size), 6.);
        assert!((editor.tab_unselected_blend - 0.7).abs() < f32::EPSILON);
        assert!((editor.tab_unselected_alpha - 0.75).abs() < f32::EPSILON);
        assert!(
            close_to(editor.dirty_marker, 0x54_8a_f7_ff),
            "脏点必须取 IconBadge.infoBackground 暗档默认色，实际 {:?}",
            Rgba::from(editor.dirty_marker)
        );
        // 未选中标签文字：bg=#191A1C、fg=#D1D3D9、blend=0.7 → 逐通道 sqrt 混合。
        let blended = blend_colors_in_rgb(
            shipped.header().panel_background,
            editor.chip_foreground,
            editor.tab_unselected_blend,
        );
        let rgba = Rgba::from(blended);
        let byte = |v: f32| (v * 255.0).round() as i32;
        let expect =
            |bg: f32, fg: f32| -> i32 { (bg * bg * 0.3 + fg * fg * 0.7).sqrt().round() as i32 };
        assert!((byte(rgba.r) - expect(0x19 as f32, 0xD1 as f32)).abs() <= 1);
        assert!((byte(rgba.g) - expect(0x1A as f32, 0xD3 as f32)).abs() <= 1);
        assert!((byte(rgba.b) - expect(0x1C as f32, 0xD9 as f32)).abs() <= 1);
        assert_eq!(byte(rgba.a), 255);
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
        let theme = RenderTokens(&loader::builtin_default());
        let stripe = theme.stripe();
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
        // 对拍 PLAN §2.5 第 4 档与 IDEA 的 `ui.StatusBar.topBorderWidth = 0`：状态栏顶上那条
        // 1 像素描边是 gpui-kit 自己加的（`StatusBar::render` 里写死 `.border_t_1()`），
        // IDEA 没有。设置开关也不得把这条线带回来，所以 alt 档同样必须是 0。
        let shipped = RenderTokens(&loader::builtin_default());
        assert_eq!(f32::from(shipped.chrome().status_bar_top_border_width), 0.);
        assert_eq!(
            f32::from(shipped.theme().alt.chrome.status_bar_top_border_width),
            0.
        );
    }

    #[test]
    fn the_setting_alt_section_inherits_the_status_bar_background() {
        // ManyIslandsDark 的 ui.alt 段没有 StatusBar.background；alt_overlay 不补值，
        // 所以设置覆盖档逐键继承常态的 main-window-bg。这里显式断言，防止将来有人把
        // 源主题不存在的键补进 alt，或者把继承链改坏。
        let shipped = RenderTokens(&loader::builtin_default());
        assert!(close_to(
            shipped.chrome().status_bar_background,
            0x26_28_2c_ff
        ));
        assert!(close_to(
            shipped.theme().alt.chrome.status_bar_background,
            0x26_28_2c_ff
        ));
    }

    #[test]
    fn the_setting_alt_section_recolors_the_rail_background() {
        // IntelliJ 的 `ui.alt.*` 由 Appearance 的 "Different tool window background" 控制，
        // 与窗口焦点无关。当前 keyide 还没有这个设置，因此渲染固定走 active；这里只锁
        // alt 数据本身：ManyIslandsDark 的 `ToolWindow.Stripe.background` = main-window-bg-alt
        // -> gray-40 = #33353B。
        let theme = RenderTokens(&loader::builtin_default());
        assert!(close_to(theme.stripe().background, 0x26_28_2c_ff));
        assert!(
            close_to(theme.theme().alt.stripe.background, 0x33_35_3b_ff),
            "设置覆盖档的竖条底色没有解析出来"
        );
    }

    #[test]
    fn the_shipped_theme_lands_on_the_sourced_header_geometry() {
        // 对拍 PLAN §2.5 第 10 档：41 高在 IDEA 画面上量到 y43..83 整 41 行；标题左内缩 12 命中
        // 实测文字起点 x53 = 竖条 41 + 12；标签内缩 12 是平台叶子键/代码默认。
        // 下划线几何不在这张表里：新 UI 的 `IslandsTabPainter.paintUnderline` 是空函数，
        // 那两个键一个像素都不画，出处记在 PLAN 缺口 15。
        let theme = RenderTokens(&loader::builtin_default());
        let header = theme.header();
        assert_eq!(f32::from(header.height), 41.);
        assert_eq!(f32::from(header.label_insets.left), 12.);
        assert_eq!(f32::from(header.label_insets.right), 16.);
        assert_eq!(f32::from(header.tab_insets.left), 12.);
        assert_eq!(f32::from(header.tab_insets.right), 12.);
        // 基准 13 是实测标定（三条拉丁文本的墨迹尺寸对上 segoeui@13），offset 键主题为 0。
        assert_eq!(f32::from(header.font_size), 13.);
    }

    #[test]
    fn the_shipped_theme_lands_on_the_measured_tree_rows() {
        // 对拍 PLAN §2.5 第 15 档两张表。选中底色是失焦档 gray-40：无损图那一刻树没有焦点，
        // 选中块实测 (51,53,59)；聚焦蓝 blue-50 只在档上备着，不进表（死键纪律）。
        let theme = RenderTokens(&loader::builtin_default());
        let tree = theme.tree();
        assert_eq!(f32::from(tree.row_height), 24.);
        assert_eq!(f32::from(tree.indent_step), 19.);
        assert_eq!(f32::from(tree.icon_offset), 21.);
        assert_eq!(f32::from(tree.text_offset), 40.);
        assert_eq!(f32::from(tree.chevron_size), 16.);
        assert_eq!(f32::from(tree.icon_size), 16.);
        assert_eq!(f32::from(tree.selection_radius), 4.);
        assert!(close_to(tree.foreground, 0xd1_d3_d9_ff));
        assert!(close_to(tree.selected_foreground, 0xd1_d3_d9_ff));
        assert!(close_to(tree.selected_background, 0x33_35_3b_ff));
        assert!(close_to(tree.path_foreground, 0x73_76_7c_ff));
        assert!(close_to(tree.chevron, 0x84_86_8c_ff));
        assert!(close_to(tree.chevron_selected, 0xa1_a5_ac_ff));
    }

    #[test]
    fn the_shipped_theme_lands_on_the_measured_editor_tokens() {
        // 对拍 spec §2.1/§4 两张表（无损图 `idea-lossless-2026-12-15.png` 实测 +
        // `.scratch/theme-table/islands-dark-ui.csv` 的 EditorTabs 行）。动数值必须同时动取证记录。
        let theme = RenderTokens(&loader::builtin_default());
        let editor = theme.editor();
        assert_eq!(f32::from(editor.tab_strip_height), 41.);
        assert_eq!(f32::from(editor.chip_height), 28.);
        assert_eq!(f32::from(editor.chip_margin), 6.);
        assert_eq!(f32::from(editor.chip_left), 5.);
        assert_eq!(f32::from(editor.chip_width), 94.);
        assert_eq!(f32::from(editor.chip_radius), 3.);
        assert_eq!(f32::from(editor.chip_icon_offset), 9.);
        assert_eq!(f32::from(editor.chip_text_offset), 29.);
        assert_eq!(f32::from(editor.chip_icon_size), 16.);
        assert_eq!(f32::from(editor.line_pitch), 22.);
        assert_eq!(f32::from(editor.gutter_width), 70.);
        assert_eq!(f32::from(editor.gutter_gap), 28.);
        assert!(close_to(editor.chip_bg_inactive, 0x26_28_2c_ff));
        assert!(close_to(editor.chip_border_inactive, 0x40_43_4a_ff));
        assert!(close_to(editor.chip_bg_active, 0x23_35_58_ff));
        assert!(close_to(editor.chip_border_active, 0x2e_4d_89_ff));
        assert!(close_to(editor.under_tabs_border, 0x26_28_2c_ff));
        assert!(close_to(editor.chip_hover, 0xff_ff_ff_17));
        assert!(close_to(editor.chip_foreground, 0xd1_d3_d9_ff));
        assert!(close_to(editor.caret_row_bg, 0x1f_20_24_ff));
        assert!(close_to(editor.gutter_separator, 0x32_34_38_ff));
        assert!(close_to(editor.line_number_fg, 0x4b_50_59_ff));
        assert!(close_to(editor.line_number_fg_current, 0x9a_9f_a7_ff));
        assert!(close_to(editor.code_text, 0xbc_be_c4_ff));
        assert_eq!(f32::from(editor.empty_hint_font_size), 16.);
        assert_eq!(f32::from(editor.empty_hint_line_pitch), 39.);
        assert_eq!(f32::from(editor.empty_hint_gap), 8.);
        assert_eq!(f32::from(editor.empty_hint_baseline_lift), 24.);
        assert!(close_to(editor.empty_hint_label_foreground, 0x73_76_7c_ff));
        assert!(close_to(
            editor.empty_hint_shortcut_foreground,
            0x9f_a2_a8_ff
        ));
        assert!(close_to(editor.find_bar_bg, 0x21_23_26_ff));
        assert!(close_to(editor.find_bar_border, 0x26_28_2c_ff));
        assert!(close_to(editor.find_match_mark, 0x72_d6_d6_ff));
    }

    #[test]
    fn the_shipped_theme_lands_on_the_idea_drag_preview_tokens() {
        let shipped = RenderTokens(&loader::builtin_default());
        let drag = shipped.drag();
        assert!(close_to(drag.area_background, 0x36_6a_cf_4d));
        assert!(close_to(drag.rail_separator, 0x38_71_e1_ff));
        assert!(close_to(drag.slot_background, 0x36_71_e5_80));
        assert!(close_to(drag.slot_border, 0x38_71_e1_ff));
        assert_eq!(f32::from(drag.slot_border_width), 1.);
        assert_eq!(f32::from(drag.slot_dash_length), 4.);
        assert_eq!(f32::from(drag.slot_dash_gap), 4.);
        assert!(close_to(drag.thumbnail_background, 0x40_43_4a_ff));
        assert!(close_to(drag.thumbnail_foreground, 0xc3_c5_cb_ff));
        assert_eq!(drag.thumbnail_opacity, 0.85);
        assert!(close_to(drag.tooltip_background, 0x33_35_3b_ff));
        assert!(close_to(drag.tooltip_foreground, 0xd1_d3_d9_ff));
        assert_eq!(f32::from(drag.tooltip_font_size), 12.);
        assert_eq!(f32::from(drag.tooltip_height), 34.);
        assert_eq!(f32::from(drag.tooltip_width), 104.);
        assert_eq!(f32::from(drag.tooltip_radius), 4.);
    }

    #[test]
    fn the_setting_alt_section_inherits_the_editor_tokens() {
        // ManyIslandsDark 的 ui.alt 段没有任何 EditorTabs/keyide.editor 键（spec §2.2 负证），
        // alt 档必须逐键继承常态——防止有人无取证地往 alt 里补编辑区值。
        let theme = RenderTokens(&loader::builtin_default());
        let alt = &theme.theme().alt.editor;
        let act = theme.editor();
        assert_eq!(
            Rgba::from(alt.chip_bg_inactive),
            Rgba::from(act.chip_bg_inactive)
        );
        assert_eq!(
            Rgba::from(alt.under_tabs_border),
            Rgba::from(act.under_tabs_border)
        );
        assert_eq!(Rgba::from(alt.caret_row_bg), Rgba::from(act.caret_row_bg));
        assert_eq!(f32::from(alt.line_pitch), f32::from(act.line_pitch));
    }

    #[test]
    fn the_shipped_theme_keeps_the_tab_hover_translucent() {
        // `ToolWindow.HeaderTab.hoverInactiveBackground` 落 `tab-bg-hovered` 的半透明原值，
        // 不跟面板底色预混（§12）。
        let theme = RenderTokens(&loader::builtin_default());
        let header = theme.header();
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
        let theme = RenderTokens(&loader::builtin_default());
        assert!(
            close_to(theme.header().foreground, 0xd1_d3_d9_ff),
            "{:?}",
            Rgba::from(theme.header().foreground)
        );
        // ui.alt 段没有对应的文字色键，所以设置覆盖档沿用常态，不许自己调暗一档。
        assert_eq!(
            Rgba::from(theme.theme().alt.header.foreground),
            Rgba::from(theme.header().foreground)
        );
    }

    #[test]
    fn the_setting_alt_section_recolors_the_header_and_panel() {
        // ManyIslandsDark 的 ui.alt 段那三条 ToolWindow 键：底色 #191A1C → #212326，
        // 面板头描边 #26282C → #33353B。它们是 "Different tool window background" 的覆盖值，
        // 不是窗口失焦效果；当前渲染仍固定读取 active。
        let theme = RenderTokens(&loader::builtin_default());
        assert!(close_to(theme.header().background, 0x19_1a_1c_ff));
        assert!(close_to(theme.header().border, 0x26_28_2c_ff));
        assert!(
            close_to(theme.theme().alt.header.background, 0x21_23_26_ff),
            "设置覆盖档的面板头底色没有解析出来"
        );
        assert!(close_to(
            theme.theme().alt.header.panel_background,
            0x21_23_26_ff
        ));
        assert!(close_to(theme.theme().alt.header.border, 0x33_35_3b_ff));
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

        let wider = RenderTokens(
            &loader::discover(&dir)
                .into_iter()
                .map(|loaded| loaded.expect("写进去的应当是一份合法主题"))
                .find(|t| t.name == "IDEA Islands Dark")
                .expect("主题名必须和内置那份一致"),
        );
        assert_eq!(f32::from(wider.stripe().width), 64.);

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
