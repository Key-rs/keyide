//! 设置窗口「控制台字体」页（`editor.console-font`，Editor > Color Scheme > Console Font）。
//!
//! 规格：`.scratch/specs/editor-console-font.md`（本机 IDEA Community OSS IC-271.SNAPSHOT +
//! `_ref/intellij-community`：`ColorAndFontOptions.ConsoleFontConfigurableFactory` /
//! `ConsoleFontOptions` / `FontOptions` / `AbstractFontOptionsPanel` / `SchemesPanel` /
//! `EditableSchemesCombo` / `FontEditorPreview` / `FontPreviewService` / `EditorFontsConstants` /
//! `consoleColorScheme.kt`，参考截图 `.scratch/idea-ref/settings/editor.console-font.png`）。
//! 页面身份是 **Editor > Color Scheme > Console Font**（`editor.colors` 的子页，source
//! `reference.settingsdialog.IDE.editor.colors.ConsoleFont` / key `title.console.font` /
//! bundle `messages.ApplicationBundle`），不是默认隐藏的 `app.console.font`
//! （`AppConsoleFontConfigurable`，需 `-Dapp.console.font.enabled=true`，不实现也不注册）。
//! 本文件只负责页面/草稿/持久化；目录改挂 `editor.colors` 与 `editor.font` 叶子化由集成方
//! 在 `settings_builtin/descriptors.rs`、`settings_catalog/mod.rs`、`set5_tests.rs` 完成。
//!
//! 布局：882×692 窗口客户区，页面原点 (272,85)，596×540，无页面滚动条；控件相对坐标按
//! 参考截图实测（§4）：Scheme 下拉 194×28 @ (61,3)、分隔线 y35、齿轮 16×16 @ (268,10)、
//! 主题链接 x298、帮助 `?` 14×14 @ (425,10)；复选框 16×16 @ (14,56)、`default` 链接
//! (226,58,40,10)、灰字基础信息 (271,58,116,12)；字体下拉 266×28 @ (128,96)、回滚字体
//! 下拉 @ (502,96)（266 宽，被页根裁剪到 x596）、两行说明居中于回滚列；仅显示等宽字体
//! 复选 @ (134,136)；字号框 44×28 @ (128,169)、行高框 44×28 @ (264,169)、字距框 66×28
//! @ (128,218)、字距帮助 @ (203,225)；启用连写复选 @ (39,275)、帮助 @ (162,276)；阅读器
//! 模式注释 @ (35,318)；预览框 596×192 @ (0,348)，首行高亮 22px、右边距线 x492、提示带
//! 35px（文案 x16）、真实滚动条滑块 x584 顶部 y368。
//!
//! 文案来源：英文 `ApplicationBundle.properties` / `IdeBundle.properties`，中文取自本机
//! `localization-zh`（§3）。`editbox.letter.spacing` / `.help` / `.error` 三键在 zh jar
//! 缺失，按资源回退显示英文 `Letter spacing:` 与错误 `Enter a number from -0.50 to 1.00`；
//! 连字帮助/阅读器注释的 `<html>`/`<br>` 转成纯文本/换行以适配 GPUI 文本渲染。
//!
//! 持久化（8 个 Application 作用域 raw key，owner=`generic::STORAGE_PREFIX`，raw schema 校验）：
//! - `idea.settings.console-font.use_console_font`（bool，默认 false；false=委托编辑器字体）
//! - `...font_family`（非空 string，默认主题 mono = JetBrains Mono）
//! - `...fallback_family`（string，允许空；空=`<无>`，非空为第二字体族）
//! - `...font_size`（number 4–40，默认 13.0；非法文本回退 12.0 并夹取）
//! - `...line_height`（number 0.6–3.0，默认 1.2；非法文本回退 1.0 并夹取）
//! - `...letter_spacing`（number -0.5–1.0，默认 0.0；非法/越界不写模型、阻止 Apply）
//! - `...ligatures`（bool，默认 false）
//! - `...show_only_monospaced_fonts`（bool，默认 true；全局键，未来与 Editor Font 页共享）
//!
//! 与 IDEA 的 `.icls` 方案文件不互通（keyide 当前无颜色方案管理器）。`is_dirty` 语义：
//! `scheme` 变化 || `use_console_font` 变化 || 启用自定义时任一字体字段变化；勾选后未改
//! 字段取消勾选回到 clean；Apply 后 `mark_saved` 更新 baseline 并关闭菜单；放弃/重开重新
//! 读取持久值；未勾选 Apply 只写 `use_console_font=false`（自定义字段被忽略，重新勾选时
//! 按源码用基础编辑器字体覆盖旧值）。
//!
//! 基础编辑器字体来源：keyide 尚无 `editor.font` 设置模型，基础字体族取主题共享
//! `keyide_ui::api::design::current_mono_font(cx)`（当前 `JetBrains Mono`），基础指标取编辑器
//! 默认 13.0 / 1.2 / 0.00 / ligatures=false（`theme/mod.rs` 的 13px 基准与既有编辑器默认）。
//! 未来实现 `editor.font` 时应抽出共享 `idea.settings.editor-font.*` 并替换本页读取；
//! 不把 `data-editors` 的网格字体设置当作编辑器字体。
//!
//! 运行时未接线/边界登记（均不显示假完成控件）：
//! - 无 IDEA 颜色方案管理器：Scheme 下拉只列真实可用界面主题
//!   `keyide_ui::api::design::appearance::available_themes`（IDEA Islands Dark/Light，显示名去掉
//!   `IDEA ` 前缀+「主题默认」）；选择方案写入本页草稿，Apply 时由宿主调用
//!   `console_font_apply_scheme`（真实 `appearance::set_theme` 写回 `look-feel` 主题）；
//!   未接线时仅草稿变化不落盘。齿轮菜单只提供真实动作「打开主题设置…」「重置控制台字体为
//!   默认」；Duplicate/Rename/Delete/Export/Import 因无方案管理器未实现也不显示。
//! - 无系统字体枚举 API：字体族只用既有真实可用 4 族（JetBrains Mono / Consolas /
//!   Segoe UI / Microsoft YaHei UI，与 data-editors 一致）；等宽过滤对 4 族静态判定
//!   （JetBrains Mono、Consolas 为等宽）；未知已存字体原样保留并显示，不静默替换。
//! - 预览：默认示例文本按 `FontPreviewService`（产品名 `IntelliJ IDEA` + `<bold>` 段落 +
//!   字符表）只读展示，不支持编辑/右键 Restore Preview Text/Toggle Bold/`FontPreviewText`
//!   持久化；GPUI `TextStyle` 无 letter-spacing，字距用等宽逐字符步进（0.62em + 字距×字号）
//!   模拟；连写开关仅切换 OpenType `calt` 字体特性；预览行距按参考 13/1.2→22px 标定为
//!   `round(font_size × line_height × 1.4)`；空格点为单像素近似 `#5A5D63`；预览滚动为真实
//!   `ScrollHandle` + `Scrollbar`（Always），滑块长度随内容/字号变化。
//! - 字号/行高/字距上下键步进（IDEA `addArrowKeySteps`）未接线（当前 Input 未暴露按键拦截）；
//!   字号/行高 Apply 时解析夹取、字距非法阻止 Apply。
//! - keyide 无控制台/终端消费者：Apply 只持久化（未来消费者读取这 8 键）。
//! - 图标（齿轮/`?`/chevron/勾）独立绘制，未复制 JAR 图标资产。
//!
//! 集成要求（`settings_pages/mod.rs`，本文件不修改共享文件）：新增
//! `mod console_font_page;`、字段 `console_font_ui: console_font_page::ConsoleFontUiState`；
//! `new` 中 `IdeaSettingsPages::console_font_init(settings.as_ref(), window, cx)` 并 extend
//! `console_font_page::watch_inputs(&console_font_ui, cx)`；`inputs` extend
//! `input_entities()`；`is_dirty`/`page_dirty("editor.console-font")`；`validate_pages` 调
//! `console_font_validate`（错误页 id `editor.console-font`）；`apply_pages` 取
//! `console_font_updates(cx)`、写事务（Validation 错误键前缀 `idea.settings.console-font.`
//! 归到 `editor.console-font`）、在 `mark_saved` 前调用 `console_font_apply_scheme`；
//! `discard_page`、`render_factory_page`（`factory_key == "editor.console-font"`）。

use std::cell::RefCell;

use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, FontFeatures, FontWeight,
    Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.console-font";
const KEY_USE_CONSOLE_FONT: &str = "use_console_font";
const KEY_FONT_FAMILY: &str = "font_family";
const KEY_FALLBACK_FAMILY: &str = "fallback_family";
const KEY_FONT_SIZE: &str = "font_size";
const KEY_LINE_HEIGHT: &str = "line_height";
const KEY_LETTER_SPACING: &str = "letter_spacing";
const KEY_LIGATURES: &str = "ligatures";
const KEY_SHOW_ONLY_MONOSPACED_FONTS: &str = "show_only_monospaced_fonts";

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const DEFAULT_FONT_SIZE_F64: f64 = 13.0;
const DEFAULT_LINE_HEIGHT_F64: f64 = 1.2;
const DEFAULT_FONT_SIZE_TEXT: &str = "13.0";
const DEFAULT_LINE_HEIGHT_TEXT: &str = "1.2";
const DEFAULT_LETTER_SPACING_TEXT: &str = "0.00";
const MIN_FONT_SIZE: f64 = 4.0;
const MAX_FONT_SIZE: f64 = 40.0;
const DEFAULT_FALLBACK_FONT_SIZE: f64 = 12.0;
const MIN_LINE_HEIGHT: f64 = 0.6;
const MAX_LINE_HEIGHT: f64 = 3.0;
const DEFAULT_FALLBACK_LINE_HEIGHT: f64 = 1.0;
const MIN_LETTER_SPACING: f64 = -0.5;
const MAX_LETTER_SPACING: f64 = 1.0;

const LETTER_SPACING_ERROR: &str = "Enter a number from -0.50 to 1.00";
const LETTER_SPACING_HELP: &str = "The extra space between the characters, as a fraction of the font size. For example, 0.05 adds 5% of the font size. A negative value moves the characters closer together.";
const SCHEME_HELP: &str = "IDE 主题定义窗口、对话框、按钮以及用户界面所有视觉元素的外观";
const LIGATURES_HELP: &str =
    "使用多个字符作为单个连字。\n连字能够增强代码可读性。\n使用下面的部分预览更改";

/// 真实可用字体族（与 data-editors 一致的 4 族；无系统字体枚举 API，见文件头登记）。
const FONT_FAMILIES: [(&str, bool); 4] = [
    ("JetBrains Mono", true),
    ("Consolas", true),
    ("Segoe UI", false),
    ("Microsoft YaHei UI", false),
];

const MENU_SCHEME: &str = "scheme";
const MENU_FONT: &str = "font";
const MENU_FALLBACK: &str = "fallback";
const MENU_GEAR: &str = "gear";

/// 预览配色（实测 §4.5；不在设计令牌中的近似项在注释标出来源）。
const PREVIEW_TEXT: u32 = 0xBC_BEC4; // IslandSchemeDark CONSOLE_NORMAL_OUTPUT
const PREVIEW_CURRENT_LINE: u32 = 0x1F_20_24; // keyide.editor.caret-row-bg 实测
const PREVIEW_MARGIN_LINE: u32 = 0x32_34_38; // 实测右边距参考线
const PREVIEW_SCROLLBAR_THUMB: u32 = 0x41_42_43; // 实测滑块核心色
const SPACE_DOT: u32 = 0x5A_5D_63; // 普通行空格点近似（实测 #565A5F–#5A5D63）
const SPACE_DOT_HIGHLIGHT: u32 = 0x58_5B_61; // 首行高亮上的空格点实测
const HELP_ICON: u32 = 0x6C_70_78; // `?` 图标核心近似（实测 AA 后 ~#6B6F76）
const GRAY_INFO: u32 = 0x80_80_80; // JBColor.GRAY 基础字体信息
const ARROW_ENABLED: u32 = 0x9F_A3_AA; // 启用 chevron 墨迹
const ARROW_DISABLED: u32 = 0x51_51_51; // 禁用 chevron 墨迹

/// 8×6 下拉箭头（参考实测墨迹 8×4）。
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M0.75 1.25L4 4.5L7.25 1.25" stroke="#000000" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;

/// 14×14 圆环问号帮助图标（独立绘制，参考实测）。
const HELP_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="7" cy="7" r="6" stroke="#000000" stroke-width="1"/><path d="M5.2 5.2C5.2 4.2 6 3.5 7 3.5C8 3.5 8.8 4.2 8.8 5.1C8.8 6.1 7.9 6.5 7.4 6.95C7.1 7.2 7 7.45 7 7.85" stroke="#000000" stroke-width="1.1" stroke-linecap="round"/><circle cx="7" cy="10.1" r="0.7" fill="#000000"/></svg>"##;

/// `FontPreviewService.getFontPreviewText()` 默认示例文本（`IntelliJ IDEA` 产品名 + `<bold>`
/// 段落 + 字符表；`<bold>` 转为逐行 span 粗体标记，空白行保留）。只读预览；来源注释见文件头。
const PREVIEW_LINES: [&[(&str, bool)]; 23] = [
    &[("IntelliJ IDEA is an ", false), ("Integrated", true)],
    &[
        ("Development Environment (IDE)", true),
        (" designed", false),
    ],
    &[("to maximize productivity. It provides", false)],
    &[("clever code completion, static code", true)],
    &[("analysis, and refactorings,", true), (" and lets", false)],
    &[("you focus on the bright side of", false)],
    &[("software development making", false)],
    &[("it an enjoyable experience.", false)],
    &[],
    &[("Default:", false)],
    &[("abcdefghijklmnopqrstuvwxyz", false)],
    &[("ABCDEFGHIJKLMNOPQRSTUVWXYZ", false)],
    &[("0123456789 (){}[]", false)],
    &[("+ - * / = .,;:!? #&$%@|^", false)],
    &[],
    &[("Bold:", true)],
    &[("abcdefghijklmnopqrstuvwxyz", true)],
    &[("ABCDEFGHIJKLMNOPQRSTUVWXYZ", true)],
    &[("0123456789 (){}[]", true)],
    &[("+ - * / = .,;:!? #&$%@|^", true)],
    &[],
    &[("<!-- -- != := === >= >- >=> |-> -> <$>", false)],
    &[("</> #[ |||> |= ~@", false)],
];

fn hsla(hex: u32) -> Hsla {
    Hsla::from(Rgba {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    })
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(ch.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    out
}

/// 界面主题内部名 → 方案显示名（`IDEA Islands Dark` → `Islands Dark`）。
fn scheme_display(name: &str) -> &str {
    name.strip_prefix("IDEA ").unwrap_or(name)
}

fn parse_font_size(text: &str) -> f64 {
    match text.trim().parse::<f64>() {
        Ok(value) if value.is_finite() => value.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
        _ => DEFAULT_FALLBACK_FONT_SIZE,
    }
}

fn parse_line_height(text: &str) -> f64 {
    match text.trim().parse::<f64>() {
        Ok(value) if value.is_finite() => value.clamp(MIN_LINE_HEIGHT, MAX_LINE_HEIGHT),
        _ => DEFAULT_FALLBACK_LINE_HEIGHT,
    }
}

/// 字距解析：trim 后必须为有限数且落在 [-0.5, 1.0]；非法/越界返回 None（不写模型）。
fn parse_letter_spacing(text: &str) -> Option<f64> {
    let value = text.trim().parse::<f64>().ok()?;
    if value.is_finite() && (MIN_LETTER_SPACING..=MAX_LETTER_SPACING).contains(&value) {
        Some(if value == 0.0 { 0.0 } else { value })
    } else {
        None
    }
}

fn normalize_letter_spacing(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let clamped = value.clamp(MIN_LETTER_SPACING, MAX_LETTER_SPACING);
    if clamped == 0.0 { 0.0 } else { clamped }
}

/// 字号/行高显示：至少一位小数（`13.0`、`1.2`、`1.25`）。
fn format_plain_decimal(value: f64) -> String {
    if !value.is_finite() {
        return "0.0".to_string();
    }
    if value.fract().abs() < 1e-9 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

/// 字距显示遵循 `DecimalFormat("0.00#", Locale.ENGLISH)`：`0.00`、`0.05`、`0.025`、`-0.05`。
fn format_letter_spacing(value: f64) -> String {
    let value = normalize_letter_spacing(value);
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        return "0.00".to_string();
    }
    let third = ((rounded * 1000.0).round() as i64).rem_euclid(10);
    if third == 0 {
        format!("{rounded:.2}")
    } else {
        format!("{rounded:.3}")
    }
}

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_string(
    settings: Option<&SettingsService>,
    key: &str,
    default: &str,
    non_empty: bool,
) -> String {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_str().map(str::to_string))
        .filter(|value| !non_empty || !value.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn load_f64(settings: Option<&SettingsService>, key: &str, default: f64) -> f64 {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_f64())
        .filter(|value| value.is_finite())
        .unwrap_or(default)
}

fn register_schema(settings: Option<&SettingsService>, base_family: &str) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    for (key, default) in [
        (KEY_USE_CONSOLE_FONT, false),
        (KEY_LIGATURES, false),
        (KEY_SHOW_ONLY_MONOSPACED_FONTS, true),
    ] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Application,
            Value::Bool(default),
            |value| {
                if value.is_boolean() {
                    Ok(())
                } else {
                    Err("需要布尔值".to_string())
                }
            },
        );
    }
    let _ = settings.register_raw(
        storage_key(KEY_FONT_FAMILY),
        owner,
        SettingScope::Application,
        Value::String(base_family.to_string()),
        |value| match value.as_str() {
            Some(text) if !text.trim().is_empty() => Ok(()),
            _ => Err("字体族需要非空字符串".to_string()),
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_FALLBACK_FAMILY),
        owner,
        SettingScope::Application,
        Value::String(String::new()),
        |value| {
            if value.is_string() {
                Ok(())
            } else {
                Err("回滚字体需要字符串".to_string())
            }
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_FONT_SIZE),
        owner,
        SettingScope::Application,
        Value::from(DEFAULT_FONT_SIZE_F64),
        |value| {
            let Some(number) = value.as_f64() else {
                return Err("字号需要数字".to_string());
            };
            if number.is_finite() && (MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&number) {
                Ok(())
            } else {
                Err(format!("字号需要在 {MIN_FONT_SIZE}–{MAX_FONT_SIZE} 之间"))
            }
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_LINE_HEIGHT),
        owner,
        SettingScope::Application,
        Value::from(DEFAULT_LINE_HEIGHT_F64),
        |value| {
            let Some(number) = value.as_f64() else {
                return Err("行高需要数字".to_string());
            };
            if number.is_finite() && (MIN_LINE_HEIGHT..=MAX_LINE_HEIGHT).contains(&number) {
                Ok(())
            } else {
                Err(format!(
                    "行高需要在 {MIN_LINE_HEIGHT}–{MAX_LINE_HEIGHT} 之间"
                ))
            }
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_LETTER_SPACING),
        owner,
        SettingScope::Application,
        Value::from(0.0f64),
        |value| {
            let Some(number) = value.as_f64() else {
                return Err("字距需要数字".to_string());
            };
            if number.is_finite() && (MIN_LETTER_SPACING..=MAX_LETTER_SPACING).contains(&number) {
                Ok(())
            } else {
                Err(format!(
                    "字距需要在 {MIN_LETTER_SPACING}–{MAX_LETTER_SPACING} 之间"
                ))
            }
        },
    );
}

struct LoadedConsoleFont {
    use_console_font: bool,
    font_family: String,
    fallback_family: String,
    font_size_text: String,
    line_height_text: String,
    letter_spacing_text: String,
    letter_spacing: f64,
    ligatures: bool,
    show_only_monospaced_fonts: bool,
}

fn load_console_font(
    settings: Option<&SettingsService>,
    base_family: &str,
    base_size_text: &str,
    base_line_text: &str,
    base_letter_text: &str,
    base_letter_spacing: f64,
) -> LoadedConsoleFont {
    let use_console_font = load_bool(settings, KEY_USE_CONSOLE_FONT, false);
    let show_only_monospaced_fonts = load_bool(settings, KEY_SHOW_ONLY_MONOSPACED_FONTS, true);
    if use_console_font {
        let font_family = load_string(settings, KEY_FONT_FAMILY, base_family, true);
        let fallback_family = load_string(settings, KEY_FALLBACK_FAMILY, "", false);
        let font_size = load_f64(settings, KEY_FONT_SIZE, DEFAULT_FONT_SIZE_F64)
            .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        let line_height = load_f64(settings, KEY_LINE_HEIGHT, DEFAULT_LINE_HEIGHT_F64)
            .clamp(MIN_LINE_HEIGHT, MAX_LINE_HEIGHT);
        let letter_spacing = normalize_letter_spacing(load_f64(settings, KEY_LETTER_SPACING, 0.0));
        LoadedConsoleFont {
            use_console_font,
            font_family,
            fallback_family,
            font_size_text: format_plain_decimal(font_size),
            line_height_text: format_plain_decimal(line_height),
            letter_spacing_text: format_letter_spacing(letter_spacing),
            letter_spacing,
            ligatures: load_bool(settings, KEY_LIGATURES, false),
            show_only_monospaced_fonts,
        }
    } else {
        LoadedConsoleFont {
            use_console_font,
            font_family: base_family.to_string(),
            fallback_family: String::new(),
            font_size_text: base_size_text.to_string(),
            line_height_text: base_line_text.to_string(),
            letter_spacing_text: base_letter_text.to_string(),
            letter_spacing: base_letter_spacing,
            ligatures: false,
            show_only_monospaced_fonts,
        }
    }
}

fn font_options(mono_only: bool, current: &str) -> Vec<String> {
    let mut options: Vec<String> = FONT_FAMILIES
        .iter()
        .filter(|(_, mono)| !mono_only || *mono)
        .map(|(family, _)| (*family).to_string())
        .collect();
    if !current.is_empty() && !options.iter().any(|family| family.as_str() == current) {
        options.push(current.to_string());
    }
    options
}

fn fallback_options(mono_only: bool, current: &str) -> Vec<(String, String)> {
    let mut options = vec![("<无>".to_string(), String::new())];
    for family in font_options(mono_only, current) {
        options.push((family.clone(), family));
    }
    options
}

#[derive(Clone, Copy)]
enum InputField {
    Size,
    LineHeight,
    LetterSpacing,
}

/// 控制台字体页草稿状态。
pub(super) struct ConsoleFontUiState {
    base_family: String,
    base_size_text: String,
    base_line_height_text: String,
    base_letter_spacing_text: String,
    base_letter_spacing: f64,
    base_font_info: String,
    use_console_font: bool,
    baseline_use_console_font: bool,
    scheme: String,
    baseline_scheme: String,
    font_family: String,
    baseline_font_family: String,
    fallback_family: String,
    baseline_fallback_family: String,
    font_size_input: Entity<InputState>,
    line_height_input: Entity<InputState>,
    letter_spacing_input: Entity<InputState>,
    /// 最近一次已知的输入文本（测试观察 `console_font_value`；行为仍直接读 InputState）。
    size_mirror: RefCell<String>,
    line_mirror: RefCell<String>,
    letter_mirror: RefCell<String>,
    baseline_font_size_text: String,
    baseline_line_height_text: String,
    letter_spacing: f64,
    baseline_letter_spacing: f64,
    letter_error: bool,
    show_only_monospaced_fonts: bool,
    baseline_show_only_monospaced_fonts: bool,
    ligatures: bool,
    baseline_ligatures: bool,
    open_menu: Option<&'static str>,
    preview_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl ConsoleFontUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        let base_family = keyide_ui::api::design::current_mono_font(cx);
        register_schema(settings, &base_family);
        let base_size_text = DEFAULT_FONT_SIZE_TEXT.to_string();
        let base_line_height_text = DEFAULT_LINE_HEIGHT_TEXT.to_string();
        let base_letter_spacing_text = DEFAULT_LETTER_SPACING_TEXT.to_string();
        let base_font_info = format!("({base_family},{})", DEFAULT_FONT_SIZE_F64.round() as i64);
        let loaded = load_console_font(
            settings,
            &base_family,
            &base_size_text,
            &base_line_height_text,
            &base_letter_spacing_text,
            0.0,
        );
        let scheme = crate::theme::theme(cx).name.clone();
        let scheme = if scheme.is_empty() {
            "IDEA Islands Dark".to_string()
        } else {
            scheme
        };
        let font_size_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(SharedString::from(loaded.font_size_text.clone()))
        });
        let line_height_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(SharedString::from(loaded.line_height_text.clone()))
        });
        let letter_spacing_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(SharedString::from(loaded.letter_spacing_text.clone()))
        });
        Self {
            base_family,
            base_size_text,
            base_line_height_text,
            base_letter_spacing_text,
            base_letter_spacing: 0.0,
            base_font_info,
            use_console_font: loaded.use_console_font,
            baseline_use_console_font: loaded.use_console_font,
            baseline_scheme: scheme.clone(),
            scheme,
            baseline_font_family: loaded.font_family.clone(),
            font_family: loaded.font_family,
            baseline_fallback_family: loaded.fallback_family.clone(),
            fallback_family: loaded.fallback_family,
            font_size_input,
            line_height_input,
            letter_spacing_input,
            size_mirror: RefCell::new(loaded.font_size_text.clone()),
            line_mirror: RefCell::new(loaded.line_height_text.clone()),
            letter_mirror: RefCell::new(loaded.letter_spacing_text.clone()),
            baseline_font_size_text: loaded.font_size_text,
            baseline_line_height_text: loaded.line_height_text,
            baseline_letter_spacing: loaded.letter_spacing,
            letter_spacing: loaded.letter_spacing,
            letter_error: false,
            show_only_monospaced_fonts: loaded.show_only_monospaced_fonts,
            baseline_show_only_monospaced_fonts: loaded.show_only_monospaced_fonts,
            ligatures: loaded.ligatures,
            baseline_ligatures: loaded.ligatures,
            open_menu: None,
            preview_scroll: keyide_ui::api::kit::ScrollHandle::new(),
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![
            self.font_size_input.clone(),
            self.line_height_input.clone(),
            self.letter_spacing_input.clone(),
        ]
    }

    fn font_size_text(&self, cx: &App) -> String {
        self.font_size_input.read(cx).value().to_string()
    }

    fn line_height_text(&self, cx: &App) -> String {
        self.line_height_input.read(cx).value().to_string()
    }

    fn letter_spacing_text(&self, cx: &App) -> String {
        self.letter_spacing_input.read(cx).value().to_string()
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        if self.scheme != self.baseline_scheme {
            return true;
        }
        if self.use_console_font != self.baseline_use_console_font {
            return true;
        }
        if !self.use_console_font {
            return false;
        }
        if self.show_only_monospaced_fonts != self.baseline_show_only_monospaced_fonts
            || self.font_family != self.baseline_font_family
            || self.fallback_family != self.baseline_fallback_family
            || self.ligatures != self.baseline_ligatures
            || self.font_size_text(cx) != self.baseline_font_size_text
            || self.line_height_text(cx) != self.baseline_line_height_text
        {
            return true;
        }
        match parse_letter_spacing(&self.letter_spacing_text(cx)) {
            Some(value) => value != self.baseline_letter_spacing,
            None => true,
        }
    }

    pub(super) fn validate(&self, cx: &App) -> Result<(), String> {
        if self.use_console_font && parse_letter_spacing(&self.letter_spacing_text(cx)).is_none() {
            return Err(LETTER_SPACING_ERROR.to_string());
        }
        Ok(())
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        let toggled = self.use_console_font != self.baseline_use_console_font;
        if toggled {
            updates.push((
                storage_key(KEY_USE_CONSOLE_FONT),
                SettingScope::Application,
                Value::Bool(self.use_console_font),
            ));
        }
        if !self.use_console_font {
            return updates;
        }
        if toggled || self.font_family != self.baseline_font_family {
            updates.push((
                storage_key(KEY_FONT_FAMILY),
                SettingScope::Application,
                Value::String(self.font_family.clone()),
            ));
        }
        if toggled || self.fallback_family != self.baseline_fallback_family {
            updates.push((
                storage_key(KEY_FALLBACK_FAMILY),
                SettingScope::Application,
                Value::String(self.fallback_family.clone()),
            ));
        }
        let size_text = self.font_size_text(cx);
        if toggled || size_text != self.baseline_font_size_text {
            updates.push((
                storage_key(KEY_FONT_SIZE),
                SettingScope::Application,
                Value::from(parse_font_size(&size_text)),
            ));
        }
        let line_text = self.line_height_text(cx);
        if toggled || line_text != self.baseline_line_height_text {
            updates.push((
                storage_key(KEY_LINE_HEIGHT),
                SettingScope::Application,
                Value::from(parse_line_height(&line_text)),
            ));
        }
        let letter_text = self.letter_spacing_text(cx);
        if let Some(letter_spacing) = parse_letter_spacing(&letter_text)
            && (toggled || letter_spacing != self.baseline_letter_spacing)
        {
            updates.push((
                storage_key(KEY_LETTER_SPACING),
                SettingScope::Application,
                Value::from(letter_spacing),
            ));
        }
        if toggled || self.ligatures != self.baseline_ligatures {
            updates.push((
                storage_key(KEY_LIGATURES),
                SettingScope::Application,
                Value::Bool(self.ligatures),
            ));
        }
        if toggled || self.show_only_monospaced_fonts != self.baseline_show_only_monospaced_fonts {
            updates.push((
                storage_key(KEY_SHOW_ONLY_MONOSPACED_FONTS),
                SettingScope::Application,
                Value::Bool(self.show_only_monospaced_fonts),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        let size_text = self.font_size_text(cx);
        let line_text = self.line_height_text(cx);
        let letter_text = self.letter_spacing_text(cx);
        self.baseline_use_console_font = self.use_console_font;
        self.baseline_scheme = self.scheme.clone();
        self.baseline_font_family = self.font_family.clone();
        self.baseline_fallback_family = self.fallback_family.clone();
        self.baseline_font_size_text = size_text.clone();
        self.baseline_line_height_text = line_text.clone();
        *self.size_mirror.borrow_mut() = size_text;
        *self.line_mirror.borrow_mut() = line_text.clone();
        *self.letter_mirror.borrow_mut() = letter_text.clone();
        if let Some(value) = parse_letter_spacing(&letter_text) {
            self.letter_spacing = value;
            self.baseline_letter_spacing = value;
            self.letter_error = false;
        } else {
            self.letter_error = true;
        }
        self.baseline_show_only_monospaced_fonts = self.show_only_monospaced_fonts;
        self.baseline_ligatures = self.ligatures;
        self.open_menu = None;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        let base_family = keyide_ui::api::design::current_mono_font(cx);
        self.base_family = base_family.clone();
        self.base_font_info = format!("({base_family},{})", DEFAULT_FONT_SIZE_F64.round() as i64);
        let loaded = load_console_font(
            settings,
            &base_family,
            &self.base_size_text,
            &self.base_line_height_text,
            &self.base_letter_spacing_text,
            self.base_letter_spacing,
        );
        let scheme = crate::theme::theme(cx).name.clone();
        let scheme = if scheme.is_empty() {
            "IDEA Islands Dark".to_string()
        } else {
            scheme
        };
        self.use_console_font = loaded.use_console_font;
        self.baseline_use_console_font = loaded.use_console_font;
        self.scheme = scheme.clone();
        self.baseline_scheme = scheme;
        self.font_family = loaded.font_family.clone();
        self.baseline_font_family = loaded.font_family;
        self.fallback_family = loaded.fallback_family.clone();
        self.baseline_fallback_family = loaded.fallback_family;
        *self.size_mirror.borrow_mut() = loaded.font_size_text.clone();
        *self.line_mirror.borrow_mut() = loaded.line_height_text.clone();
        *self.letter_mirror.borrow_mut() = loaded.letter_spacing_text.clone();
        self.baseline_font_size_text = loaded.font_size_text.clone();
        self.baseline_line_height_text = loaded.line_height_text.clone();
        self.letter_spacing = loaded.letter_spacing;
        self.baseline_letter_spacing = loaded.letter_spacing;
        self.letter_error = false;
        self.show_only_monospaced_fonts = loaded.show_only_monospaced_fonts;
        self.baseline_show_only_monospaced_fonts = loaded.show_only_monospaced_fonts;
        self.ligatures = loaded.ligatures;
        self.baseline_ligatures = loaded.ligatures;
        self.open_menu = None;
        self.font_size_input.update(cx, |input, cx| {
            input.set_value(loaded.font_size_text, window, cx);
        });
        self.line_height_input.update(cx, |input, cx| {
            input.set_value(loaded.line_height_text, window, cx);
        });
        self.letter_spacing_input.update(cx, |input, cx| {
            input.set_value(loaded.letter_spacing_text, window, cx);
        });
    }
}

pub(super) fn watch_inputs(
    state: &ConsoleFontUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    let mut subscriptions = Vec::new();
    for (input, field) in [
        (state.font_size_input.clone(), InputField::Size),
        (state.line_height_input.clone(), InputField::LineHeight),
        (
            state.letter_spacing_input.clone(),
            InputField::LetterSpacing,
        ),
    ] {
        subscriptions.push(
            cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    let state = &mut this.console_font_ui;
                    match field {
                        InputField::Size => *state.size_mirror.borrow_mut() = text,
                        InputField::LineHeight => *state.line_mirror.borrow_mut() = text,
                        InputField::LetterSpacing => {
                            *state.letter_mirror.borrow_mut() = text.clone();
                            match parse_letter_spacing(&text) {
                                Some(value) => {
                                    state.letter_spacing = value;
                                    state.letter_error = false;
                                }
                                None => state.letter_error = true,
                            }
                        }
                    }
                    cx.notify();
                }
            }),
        );
    }
    subscriptions
}

#[allow(clippy::too_many_arguments)]
fn label_box(
    id: &'static str,
    text: impl Into<SharedString>,
    left: f32,
    top: f32,
    height: f32,
    width: Option<f32>,
    color: Hsla,
    size: f32,
) -> AnyElement {
    let line_height = if (size - 12.0).abs() < 0.1 { 15. } else { 16. };
    let mut element = div()
        .id(id)
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .h(px(height))
        .flex()
        .items_center()
        .text_size(px(size))
        .line_height(px(line_height))
        .text_color(color)
        .whitespace_nowrap();
    if let Some(width) = width {
        element = element.w(px(width));
    }
    element.child(text.into()).into_any_element()
}

fn combo_box(
    id: &'static str,
    label: impl Into<SharedString>,
    suffix: Option<String>,
    width: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = label.into();
    let arrow = if enabled {
        hsla(ARROW_ENABLED)
    } else {
        hsla(ARROW_DISABLED)
    };
    div()
        .id(id)
        .aria_label(label.clone())
        .test_support()
        .h(px(28.))
        .w(px(width))
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(if enabled {
            s.input_border
        } else {
            s.menu_border
        })
        .when(enabled, |this| {
            this.bg(s.menu_bg).cursor_pointer().on_click(on_click)
        })
        .when(!enabled, |this| this.bg(Hsla::transparent_black()))
        .child(
            div()
                .pl(px(10.))
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(if enabled { s.text } else { s.text_disabled })
                .child(label),
        )
        .when_some(suffix, |this, suffix| {
            this.child(
                div()
                    .flex_none()
                    .pl(px(6.))
                    .whitespace_nowrap()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(if enabled {
                        s.text_secondary
                    } else {
                        s.text_disabled
                    })
                    .child(suffix),
            )
        })
        .child(div().flex_1())
        .child(
            div().pr(px(9.)).flex_none().child(
                keyide_ui::api::kit::component::Icon::default()
                    .data(CHEVRON_DOWN_SVG)
                    .size(px(8.))
                    .text_color(arrow),
            ),
        )
        .into_any_element()
}

fn menu_item(
    id: String,
    label: impl Into<SharedString>,
    selected: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = label.into();
    div()
        .id(SharedString::from(id))
        .aria_label(label.clone())
        .test_support()
        .h(px(24.))
        .w_full()
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(2.))
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(s.text)
        .cursor_pointer()
        .when(selected, |this| this.bg(s.row_selected_bg))
        .when(!selected, |this| {
            this.hover(|style| style.bg(s.row_hover_bg))
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn help_icon(id: &'static str, tip: &'static str, left: f32, top: f32) -> AnyElement {
    div()
        .id(id)
        .aria_label(tip)
        .tooltip(move |window, cx| {
            keyide_ui::api::kit::component::tooltip::Tooltip::new(tip).build(window, cx)
        })
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .size(px(14.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            keyide_ui::api::kit::component::Icon::default()
                .data(HELP_SVG)
                .size(px(14.))
                .text_color(hsla(HELP_ICON)),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn link_button(
    id: &'static str,
    text: impl Into<SharedString>,
    left: f32,
    top: f32,
    width: Option<f32>,
    height: f32,
    color: Hsla,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let text = text.into();
    let mut element = div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .h(px(height))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(color)
        .whitespace_nowrap()
        .hover(|style| style.text_color(s.link_hover))
        .on_click(on_click);
    if let Some(width) = width {
        element = element.w(px(width));
    }
    element.child(text).into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn input_field(
    id: &'static str,
    input: &Entity<InputState>,
    text: String,
    enabled: bool,
    error: bool,
    left: f32,
    top: f32,
    width: f32,
    s: &Settings,
) -> AnyElement {
    let inner: AnyElement = if enabled {
        let aria_label = if error { LETTER_SPACING_ERROR } else { id };
        let element = Input::new(input)
            .aria_label(aria_label)
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .pb(px(2.))
            .bg(s.input_bg)
            .border_color(if error { s.error } else { s.input_border })
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let element = keyide_ui::api::kit::Styled::h(element, px(28.));
        element.into_any_element()
    } else {
        div()
            .w_full()
            .h(px(28.))
            .rounded(px(4.))
            .border_1()
            .border_color(s.menu_border)
            .bg(s.input_bg)
            .px(px(8.))
            .pb(px(2.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text_disabled)
            .whitespace_nowrap()
            .child(text)
            .into_any_element()
    };
    div()
        .id(id)
        .when(error && enabled, |this| {
            this.tooltip(|window, cx| {
                keyide_ui::api::kit::component::tooltip::Tooltip::new(LETTER_SPACING_ERROR)
                    .build(window, cx)
            })
        })
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .h(px(28.))
        .child(inner)
        .into_any_element()
}

fn preview_glyph_style(
    element: Div,
    bold: bool,
    advance: f32,
    font_size: f32,
    pitch: f32,
    font_family: &str,
    features: &FontFeatures,
) -> Div {
    element
        .w(px(advance))
        .h_full()
        .flex_none()
        .flex()
        .items_center()
        .text_size(px(font_size))
        .line_height(px(pitch))
        .font_family(font_family.to_string())
        .font_features(features.clone())
        .text_color(hsla(PREVIEW_TEXT))
        .when(bold, |this| this.font_weight(FontWeight::SEMIBOLD))
}

#[allow(clippy::too_many_arguments)]
fn preview_glyph(
    ch: char,
    bold: bool,
    first: bool,
    advance: f32,
    font_size: f32,
    pitch: f32,
    font_family: &str,
    features: &FontFeatures,
) -> AnyElement {
    if first {
        preview_glyph_style(
            div(),
            bold,
            advance,
            font_size,
            pitch,
            font_family,
            features,
        )
        .id("settings-console-font-preview-glyph-0")
        .test_support()
        .child(ch.to_string())
        .into_any_element()
    } else {
        preview_glyph_style(
            div(),
            bold,
            advance,
            font_size,
            pitch,
            font_family,
            features,
        )
        .child(ch.to_string())
        .into_any_element()
    }
}

impl IdeaSettingsPages {
    pub(super) fn console_font_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> ConsoleFontUiState {
        ConsoleFontUiState::new(settings, window, cx)
    }

    fn console_font_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn console_font_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.console_font_settings();
        self.console_font_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn console_font_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.console_font_ui.build_updates(cx)
    }

    pub(super) fn console_font_mark_saved(&mut self, cx: &App) {
        self.console_font_ui.mark_saved(cx);
    }

    pub(super) fn console_font_dirty(&self, cx: &App) -> bool {
        self.console_font_ui.is_dirty(cx)
    }

    pub(super) fn console_font_validate(&self, cx: &App) -> Result<(), String> {
        self.console_font_ui.validate(cx)
    }

    /// 将本页草稿中选择的真实主题（Scheme 下拉）写回 `look-feel` 外观设置并立即激活。
    /// 主会话在 `apply_pages` 的 `mark_saved` 之前调用；未接线时选择只保留为草稿（见文件头）。
    pub(super) fn console_font_apply_scheme(
        &mut self,
        application: &Application,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let scheme = self.console_font_ui.scheme.clone();
        if scheme != self.console_font_ui.baseline_scheme {
            keyide_ui::api::design::appearance::set_theme(application, &scheme, cx)?;
            self.console_font_ui.baseline_scheme = scheme;
        }
        Ok(())
    }

    pub fn console_font_is_dirty(&self, cx: &App) -> bool {
        self.console_font_ui.is_dirty(cx)
    }

    pub fn console_font_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "font_size" => Some(self.console_font_ui.font_size_input.clone()),
            "line_height" => Some(self.console_font_ui.line_height_input.clone()),
            "letter_spacing" => Some(self.console_font_ui.letter_spacing_input.clone()),
            _ => None,
        }
    }

    pub fn console_font_value(&self, field: &str) -> Option<String> {
        let state = &self.console_font_ui;
        match field {
            "use_console_font" => Some(state.use_console_font.to_string()),
            "font_family" => Some(state.font_family.clone()),
            "fallback_family" => Some(state.fallback_family.clone()),
            "font_size" => Some(state.size_mirror.borrow().clone()),
            "line_height" => Some(state.line_mirror.borrow().clone()),
            "letter_spacing" => Some(state.letter_mirror.borrow().clone()),
            "letter_error" => Some(
                (state.use_console_font
                    && parse_letter_spacing(&state.letter_mirror.borrow()).is_none())
                .to_string(),
            ),
            "ligatures" => Some(state.ligatures.to_string()),
            "show_only_monospaced_fonts" => Some(state.show_only_monospaced_fonts.to_string()),
            "scheme" => Some(scheme_display(&state.scheme).to_string()),
            "open_menu" => state.open_menu.map(str::to_string),
            "base_font_info" => Some(state.base_font_info.clone()),
            _ => None,
        }
    }

    fn console_font_reset_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.console_font_ui;
        let base_size = state.base_size_text.clone();
        let base_line = state.base_line_height_text.clone();
        let base_letter = state.base_letter_spacing_text.clone();
        state.font_family = state.base_family.clone();
        state.fallback_family.clear();
        state.ligatures = false;
        state.letter_spacing = state.base_letter_spacing;
        state.letter_error = false;
        *state.size_mirror.borrow_mut() = base_size.clone();
        *state.line_mirror.borrow_mut() = base_line.clone();
        *state.letter_mirror.borrow_mut() = base_letter.clone();
        let font_size_input = state.font_size_input.clone();
        font_size_input.update(cx, |input, cx| {
            input.set_value(base_size, window, cx);
        });
        let line_height_input = state.line_height_input.clone();
        line_height_input.update(cx, |input, cx| {
            input.set_value(base_line, window, cx);
        });
        let letter_spacing_input = state.letter_spacing_input.clone();
        letter_spacing_input.update(cx, |input, cx| {
            input.set_value(base_letter, window, cx);
        });
    }

    fn console_font_toggle_use(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = !self.console_font_ui.use_console_font;
        self.console_font_ui.use_console_font = next;
        self.console_font_ui.open_menu = None;
        if !next {
            self.console_font_ui.show_only_monospaced_fonts =
                self.console_font_ui.baseline_show_only_monospaced_fonts;
            self.console_font_ui.letter_error = false;
        }
        self.console_font_reset_fields(window, cx);
        cx.notify();
    }

    fn console_font_toggle_ligatures(&mut self, cx: &mut Context<Self>) {
        if !self.console_font_ui.use_console_font {
            return;
        }
        self.console_font_ui.ligatures = !self.console_font_ui.ligatures;
        cx.notify();
    }

    fn console_font_toggle_mono(&mut self, cx: &mut Context<Self>) {
        if !self.console_font_ui.use_console_font {
            return;
        }
        self.console_font_ui.show_only_monospaced_fonts =
            !self.console_font_ui.show_only_monospaced_fonts;
        if matches!(
            self.console_font_ui.open_menu,
            Some(MENU_FONT) | Some(MENU_FALLBACK)
        ) {
            self.console_font_ui.open_menu = None;
        }
        cx.notify();
    }

    fn console_font_toggle_menu(&mut self, menu: &'static str, cx: &mut Context<Self>) {
        if matches!(menu, MENU_FONT | MENU_FALLBACK) && !self.console_font_ui.use_console_font {
            self.console_font_ui.open_menu = None;
            cx.notify();
            return;
        }
        self.console_font_ui.open_menu = if self.console_font_ui.open_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    fn console_font_close_menu(&mut self, cx: &mut Context<Self>) {
        if self.console_font_ui.open_menu.is_some() {
            self.console_font_ui.open_menu = None;
            cx.notify();
        }
    }

    fn console_font_pick_scheme(&mut self, name: String, cx: &mut Context<Self>) {
        if !name.trim().is_empty() {
            self.console_font_ui.scheme = name;
        }
        self.console_font_ui.open_menu = None;
        cx.notify();
    }

    fn console_font_pick_font(&mut self, family: String, cx: &mut Context<Self>) {
        if self.console_font_ui.use_console_font && !family.trim().is_empty() {
            self.console_font_ui.font_family = family;
        }
        self.console_font_ui.open_menu = None;
        cx.notify();
    }

    fn console_font_pick_fallback(&mut self, family: String, cx: &mut Context<Self>) {
        if self.console_font_ui.use_console_font {
            self.console_font_ui.fallback_family = family;
        }
        self.console_font_ui.open_menu = None;
        cx.notify();
    }

    fn console_font_reset_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.console_font_ui.use_console_font = false;
        self.console_font_ui.show_only_monospaced_fonts = true;
        self.console_font_ui.open_menu = None;
        let scheme = crate::theme::theme(cx).name.clone();
        if !scheme.is_empty() {
            self.console_font_ui.scheme = scheme;
        }
        self.console_font_reset_fields(window, cx);
        cx.notify();
    }

    fn console_font_open_page(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.console_font_ui.open_menu = None;
        let view = self.view.clone();
        cx.defer(move |cx| {
            let _ = view.update(cx, |view, cx| {
                view.select_page(page, true, cx);
            });
        });
    }

    pub(super) fn console_font_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.console_font_ui;
        let use_custom = state.use_console_font;
        let scheme = state.scheme.clone();
        let scheme_name = scheme_display(&scheme).to_string();
        let font_family = state.font_family.clone();
        let fallback_family = state.fallback_family.clone();
        let size_text = state.font_size_text(cx);
        let line_text = state.line_height_text(cx);
        let letter_text = state.letter_spacing_text(cx);
        *state.size_mirror.borrow_mut() = size_text.clone();
        *state.line_mirror.borrow_mut() = line_text.clone();
        *state.letter_mirror.borrow_mut() = letter_text.clone();
        let letter_valid = parse_letter_spacing(&letter_text).is_some();
        let letter_invalid = use_custom && !letter_valid;
        let ligatures = state.ligatures;
        let mono_only = state.show_only_monospaced_fonts;
        let open_menu = state.open_menu;
        let font_size = parse_font_size(&size_text) as f32;
        let line_height = parse_line_height(&line_text) as f32;
        let letter_spacing =
            parse_letter_spacing(&letter_text).unwrap_or(state.letter_spacing) as f32;
        let pitch = (font_size * line_height * 1.4).round().max(10.0);
        let color_enabled = if use_custom { s.text } else { s.text_disabled };

        let visible_fonts = font_options(mono_only, &font_family);
        let visible_fallbacks = fallback_options(mono_only, &fallback_family);

        let mut scheme_options: Vec<(String, String)> =
            keyide_ui::api::design::appearance::available_themes(cx)
                .into_iter()
                .map(|(name, _)| (scheme_display(&name).to_string(), name))
                .collect();
        if !scheme_options
            .iter()
            .any(|(_, name)| name.as_str() == scheme.as_str())
        {
            scheme_options.push((scheme_name.clone(), scheme.clone()));
        }

        // ---------- 顶部 Scheme 行 ----------
        let scheme_label = label_box(
            "settings-console-font-scheme-label",
            "方案:",
            0.,
            3.,
            28.,
            None,
            s.text,
            13.,
        );
        let weak_scheme = cx.weak_entity();
        let scheme_combo = combo_box(
            "settings-console-font-scheme",
            scheme_name.clone(),
            Some("主题默认".to_string()),
            194.,
            true,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ = weak_scheme.update(cx, |this, cx| {
                    this.console_font_toggle_menu(MENU_SCHEME, cx)
                });
            },
        );
        let scheme_field = div()
            .absolute()
            .left(px(61.))
            .top(px(3.))
            .child(scheme_combo);

        let weak_gear = cx.weak_entity();
        let gear_button = div()
            .id("settings-console-font-scheme-gear")
            .aria_label("显示方案操作")
            .tooltip(|window, cx| {
                keyide_ui::api::kit::component::tooltip::Tooltip::new("显示方案操作")
                    .build(window, cx)
            })
            .test_support()
            .absolute()
            .left(px(268.))
            .top(px(10.))
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .rounded(px(3.))
            .hover(|style| style.bg(s.row_hover_bg))
            .on_click(move |_: &ClickEvent, _, cx| {
                let _ =
                    weak_gear.update(cx, |this, cx| this.console_font_toggle_menu(MENU_GEAR, cx));
            })
            .child(controls::actions_gear_icon(s.icon))
            .into_any_element();

        let weak_theme = cx.weak_entity();
        let theme_link = link_button(
            "settings-console-font-scheme-link",
            "更改 IDE 主题…",
            298.,
            9.,
            Some(131.),
            16.,
            s.link,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ =
                    weak_theme.update(cx, |this, cx| this.console_font_open_page("look-feel", cx));
            },
        );
        let scheme_help = help_icon("settings-console-font-scheme-help", SCHEME_HELP, 425., 10.);
        let divider = div()
            .id("settings-console-font-divider")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(35.))
            .w(px(PAGE_WIDTH))
            .h(px(1.))
            .bg(s.menu_border);

        // ---------- 复选框行（控制台字体覆盖开关） ----------
        let weak_use = cx.weak_entity();
        let use_checkbox = div()
            .absolute()
            .left(px(14.))
            .top(px(56.))
            .size(px(16.))
            .child(controls::checkbox_box(
                "settings-console-font-use",
                use_custom,
                true,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ =
                        weak_use.update(cx, |this, cx| this.console_font_toggle_use(window, cx));
                },
            ));
        let use_text = label_box(
            "settings-console-font-use-text",
            "使用控制台字体，而不是",
            38.,
            56.,
            16.,
            None,
            s.text,
            13.,
        );
        let weak_default = cx.weak_entity();
        let default_link = link_button(
            "settings-console-font-default-link",
            "默认",
            226.,
            58.,
            Some(40.),
            10.,
            s.link,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ = weak_default.update(cx, |this, cx| {
                    this.console_font_open_page("editor.font", cx)
                });
            },
        );
        let base_info = label_box(
            "settings-console-font-base-info",
            state.base_font_info.clone(),
            271.,
            58.,
            12.,
            Some(116.),
            hsla(GRAY_INFO),
            13.,
        );

        // ---------- 字体设置区 ----------
        let font_label = label_box(
            "settings-console-font-font-label",
            "字体:",
            35.,
            96.,
            28.,
            None,
            color_enabled,
            13.,
        );
        let weak_font = cx.weak_entity();
        let font_combo = combo_box(
            "settings-console-font-font",
            font_family.clone(),
            None,
            266.,
            use_custom,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ =
                    weak_font.update(cx, |this, cx| this.console_font_toggle_menu(MENU_FONT, cx));
            },
        );
        let font_field = div()
            .absolute()
            .left(px(128.))
            .top(px(96.))
            .child(font_combo);

        let fallback_label = label_box(
            "settings-console-font-fallback-label",
            "回滚字体:",
            418.,
            93.,
            28.,
            None,
            color_enabled,
            13.,
        );
        let fallback_display = if fallback_family.is_empty() {
            "<无>".to_string()
        } else {
            fallback_family.clone()
        };
        let weak_fallback = cx.weak_entity();
        let fallback_combo = combo_box(
            "settings-console-font-fallback",
            fallback_display,
            None,
            266.,
            use_custom,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ = weak_fallback.update(cx, |this, cx| {
                    this.console_font_toggle_menu(MENU_FALLBACK, cx)
                });
            },
        );
        let fallback_field = div()
            .absolute()
            .left(px(502.))
            .top(px(96.))
            .child(fallback_combo);
        let fallback_desc = div()
            .id("settings-console-font-fallback-desc")
            .test_support()
            .absolute()
            .left(px(502.))
            .top(px(132.))
            .w(px(266.))
            .h(px(30.))
            .flex()
            .flex_col()
            .items_center()
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(s.text_secondary)
            .whitespace_nowrap()
            .child(div().h(px(15.)).child("用于主字体"))
            .child(div().h(px(15.)).child("不支持的符号"));

        let weak_mono = cx.weak_entity();
        let mono_checkbox = div()
            .absolute()
            .left(px(134.))
            .top(px(136.))
            .size(px(16.))
            .child(controls::checkbox_box_state(
                "settings-console-font-mono",
                if mono_only {
                    controls::CheckState::On
                } else {
                    controls::CheckState::Off
                },
                use_custom,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_mono.update(cx, |this, cx| this.console_font_toggle_mono(cx));
                },
            ));
        let mono_text = label_box(
            "settings-console-font-mono-text",
            "仅显示等宽字体",
            158.,
            137.,
            16.,
            None,
            color_enabled,
            12.,
        );

        let size_label = label_box(
            "settings-console-font-size-label",
            "大小:",
            35.,
            168.,
            28.,
            None,
            color_enabled,
            13.,
        );
        let line_label = label_box(
            "settings-console-font-line-height-label",
            "行高:",
            196.,
            168.,
            28.,
            None,
            color_enabled,
            13.,
        );
        let letter_label = label_box(
            "settings-console-font-letter-spacing-label",
            "Letter spacing:",
            35.,
            217.,
            28.,
            None,
            color_enabled,
            13.,
        );

        let size_field = input_field(
            "settings-console-font-size",
            &state.font_size_input,
            size_text.clone(),
            use_custom,
            false,
            128.,
            169.,
            44.,
            s,
        );
        let line_field = input_field(
            "settings-console-font-line-height",
            &state.line_height_input,
            line_text.clone(),
            use_custom,
            false,
            264.,
            169.,
            44.,
            s,
        );
        let letter_field = input_field(
            "settings-console-font-letter-spacing",
            &state.letter_spacing_input,
            letter_text.clone(),
            use_custom,
            letter_invalid,
            128.,
            218.,
            66.,
            s,
        );
        let letter_help = help_icon(
            "settings-console-font-letter-help",
            LETTER_SPACING_HELP,
            203.,
            225.,
        );

        let weak_ligatures = cx.weak_entity();
        let ligatures_checkbox = div()
            .absolute()
            .left(px(39.))
            .top(px(275.))
            .size(px(16.))
            .child(controls::checkbox_box(
                "settings-console-font-ligatures",
                ligatures,
                use_custom,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_ligatures
                        .update(cx, |this, cx| this.console_font_toggle_ligatures(cx));
                },
            ));
        let ligatures_text = label_box(
            "settings-console-font-ligatures-text",
            "启用连写",
            63.,
            275.,
            16.,
            None,
            color_enabled,
            13.,
        );
        let ligatures_help =
            help_icon("settings-console-font-lig-help", LIGATURES_HELP, 162., 276.);

        let weak_reader = cx.weak_entity();
        let reader_comment = div()
            .id("settings-console-font-reader-comment")
            .test_support()
            .absolute()
            .left(px(35.))
            .top(px(318.))
            .h(px(16.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .whitespace_nowrap()
            .child(div().text_color(s.text_secondary).child("请参阅"))
            .child(
                div()
                    .id("settings-console-font-reader-link")
                    .aria_label("阅读器模式")
                    .test_support()
                    .cursor_pointer()
                    .text_color(s.link)
                    .hover(|style| style.text_color(s.link_hover))
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let _ = weak_reader.update(cx, |this, cx| {
                            this.console_font_open_page("editor.reader-mode", cx)
                        });
                    })
                    .child("阅读器模式"),
            )
            .child(div().text_color(s.text_secondary).child("中的行高和连字"));

        // ---------- 控制台字体/配色预览 ----------
        let features = if ligatures {
            FontFeatures::default()
        } else {
            FontFeatures::disable_ligatures()
        };
        let base_advance = font_size * 0.62;
        let advance = (base_advance + letter_spacing * font_size).max(1.0);
        let space_dot_offset = (base_advance / 2.0 - 0.5).max(0.0);
        let mut preview_lines: Vec<AnyElement> = Vec::new();
        for (line_index, spans) in PREVIEW_LINES.iter().enumerate() {
            let mut line = div()
                .id(SharedString::from(format!(
                    "settings-console-font-preview-line-{line_index}"
                )))
                .test_support()
                .w_full()
                .h(px(pitch))
                .flex_none()
                .flex()
                .items_center()
                .pl(px(11.))
                .when(line_index == 0, |this| this.bg(hsla(PREVIEW_CURRENT_LINE)));
            let mut char_index: usize = 0;
            for span in *spans {
                for ch in span.0.chars() {
                    if ch == ' ' {
                        let dot_color = if line_index == 0 {
                            hsla(SPACE_DOT_HIGHLIGHT)
                        } else {
                            hsla(SPACE_DOT)
                        };
                        line = line.child(
                            div()
                                .w(px(advance))
                                .h_full()
                                .flex_none()
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .ml(px(space_dot_offset))
                                        .w(px(1.))
                                        .h(px(1.))
                                        .bg(dot_color),
                                ),
                        );
                    } else {
                        line = line.child(preview_glyph(
                            ch,
                            span.1,
                            line_index == 0 && char_index == 0,
                            advance,
                            font_size,
                            pitch,
                            &font_family,
                            &features,
                        ));
                    }
                    char_index += 1;
                }
            }
            preview_lines.push(line.into_any_element());
        }
        let preview_scroll = div()
            .id("settings-console-font-preview-scroll")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&state.preview_scroll)
            .child(div().w_full().flex().flex_col().children(preview_lines));
        let preview_margin = div()
            .id("settings-console-font-preview-margin")
            .test_support()
            .absolute()
            .left(px(491.))
            .top(px(0.))
            .w(px(1.))
            .h(px(155.))
            .bg(hsla(PREVIEW_MARGIN_LINE));
        let preview_scrollbar = div()
            .id("settings-console-font-preview-scrollbar")
            .test_support()
            .absolute()
            .left(px(583.))
            .top(px(17.))
            .w(px(9.))
            .h(px(138.))
            .child(
                keyide_ui::api::kit::component::scroll::Scrollbar::vertical(&state.preview_scroll)
                    .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Always)
                    .styles(|styles| {
                        styles
                            .track(|track| track.bg(Hsla::transparent_black()).width(px(9.)))
                            .thumb(|thumb| {
                                thumb
                                    .bg(hsla(PREVIEW_SCROLLBAR_THUMB))
                                    .width(px(7.))
                                    .inset(px(2.))
                                    .radius(px(3.5))
                                    .min_length(px(24.))
                            })
                            .thumb_hover(|thumb| {
                                thumb
                                    .bg(hsla(PREVIEW_SCROLLBAR_THUMB))
                                    .width(px(7.))
                                    .inset(px(2.))
                                    .radius(px(3.5))
                                    .min_length(px(24.))
                            })
                            .thumb_active(|thumb| {
                                thumb
                                    .bg(hsla(PREVIEW_SCROLLBAR_THUMB))
                                    .width(px(7.))
                                    .inset(px(2.))
                                    .radius(px(3.5))
                                    .min_length(px(24.))
                            })
                    }),
            );
        let preview_viewport = div()
            .id("settings-console-font-preview-viewport")
            .test_support()
            .relative()
            .w_full()
            .h(px(155.))
            .flex_none()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(preview_scroll)
            .child(preview_margin)
            .child(preview_scrollbar);
        let preview_hint = div()
            .id("settings-console-font-preview-hint")
            .test_support()
            .absolute()
            .left(px(15.))
            .top(px(10.))
            .h(px(15.))
            .flex()
            .items_center()
            .text_size(px(12.))
            .line_height(px(15.))
            .text_color(s.text_secondary)
            .whitespace_nowrap()
            .child("输入要预览的任何文本");
        let preview = div()
            .id("settings-console-font-preview")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(348.))
            .w(px(PAGE_WIDTH))
            .h(px(192.))
            .flex()
            .flex_col()
            .border_1()
            .border_color(s.border)
            .bg(s.content_bg)
            .overflow_hidden()
            .child(preview_viewport)
            .child(div().relative().w_full().flex_1().child(preview_hint));

        // ---------- 下拉菜单覆盖层（页面根部最后绘制；先遮罩后菜单） ----------
        let mut overlays: Vec<AnyElement> = Vec::new();
        if open_menu.is_some() {
            let weak = cx.weak_entity();
            overlays.push(
                div()
                    .id("settings-console-font-menu-backdrop")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .occlude()
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.console_font_close_menu(cx));
                    })
                    .into_any_element(),
            );
        }
        if open_menu == Some(MENU_SCHEME) {
            let mut menu = div()
                .id("settings-console-font-scheme-menu")
                .test_support()
                .absolute()
                .left(px(61.))
                .top(px(31.))
                .w(px(194.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for (display, name) in &scheme_options {
                let selected = name.as_str() == scheme.as_str();
                let weak = cx.weak_entity();
                let value = name.clone();
                let item_id = format!("settings-console-font-scheme-option-{}", slug(name));
                menu = menu.child(menu_item(
                    item_id,
                    display.clone(),
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let value = value.clone();
                        let _ =
                            weak.update(cx, |this, cx| this.console_font_pick_scheme(value, cx));
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        } else if open_menu == Some(MENU_FONT) && use_custom {
            let mut menu = div()
                .id("settings-console-font-font-menu")
                .test_support()
                .absolute()
                .left(px(128.))
                .top(px(124.))
                .w(px(266.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for family in &visible_fonts {
                let selected = family.as_str() == font_family.as_str();
                let weak = cx.weak_entity();
                let value = family.clone();
                let item_id = format!("settings-console-font-font-option-{}", slug(family));
                menu = menu.child(menu_item(
                    item_id,
                    family.clone(),
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let value = value.clone();
                        let _ = weak.update(cx, |this, cx| this.console_font_pick_font(value, cx));
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        } else if open_menu == Some(MENU_FALLBACK) && use_custom {
            let mut menu = div()
                .id("settings-console-font-fallback-menu")
                .test_support()
                .absolute()
                .left(px(502.))
                .top(px(124.))
                .w(px(266.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            for (display, value) in &visible_fallbacks {
                let selected = if value.is_empty() {
                    fallback_family.is_empty()
                } else {
                    fallback_family.as_str() == value.as_str()
                };
                let weak = cx.weak_entity();
                let value_owned = value.clone();
                let item_id = if value.is_empty() {
                    "settings-console-font-fallback-option-none".to_string()
                } else {
                    format!("settings-console-font-fallback-option-{}", slug(value))
                };
                menu = menu.child(menu_item(
                    item_id,
                    display.clone(),
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let value = value_owned.clone();
                        let _ =
                            weak.update(cx, |this, cx| this.console_font_pick_fallback(value, cx));
                    },
                ));
            }
            overlays.push(menu.into_any_element());
        } else if open_menu == Some(MENU_GEAR) {
            let mut menu = div()
                .id("settings-console-font-scheme-gear-menu")
                .test_support()
                .absolute()
                .left(px(262.))
                .top(px(28.))
                .w(px(200.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            let weak_open = cx.weak_entity();
            menu = menu.child(menu_item(
                "settings-console-font-gear-open-theme".to_string(),
                "打开主题设置…",
                false,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_open
                        .update(cx, |this, cx| this.console_font_open_page("look-feel", cx));
                },
            ));
            let weak_reset = cx.weak_entity();
            menu = menu.child(menu_item(
                "settings-console-font-gear-reset-default".to_string(),
                "重置控制台字体为默认",
                false,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak_reset
                        .update(cx, |this, cx| this.console_font_reset_defaults(window, cx));
                },
            ));
            overlays.push(menu.into_any_element());
        }

        let mut page = div()
            .id("settings-console-font-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .overflow_hidden()
            .child(scheme_label)
            .child(scheme_field)
            .child(gear_button)
            .child(theme_link)
            .child(scheme_help)
            .child(divider)
            .child(use_checkbox)
            .child(use_text)
            .child(default_link)
            .child(base_info)
            .child(font_label)
            .child(font_field)
            .child(fallback_label)
            .child(fallback_field)
            .child(fallback_desc)
            .child(mono_checkbox)
            .child(mono_text)
            .child(size_label)
            .child(line_label)
            .child(letter_label)
            .child(size_field)
            .child(line_field)
            .child(letter_field)
            .child(letter_help)
            .child(ligatures_checkbox)
            .child(ligatures_text)
            .child(ligatures_help)
            .child(reader_comment)
            .child(preview);
        for overlay in overlays {
            page = page.child(overlay);
        }
        page.into_any_element()
    }
}
