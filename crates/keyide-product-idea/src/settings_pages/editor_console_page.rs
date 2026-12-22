//! 设置窗口「控制台」页（`editor.general.console`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自本机 IDEA Community 2026.3 的 `_ref/intellij-community`：
//! `ConsoleConfigurable.java` / `ConsoleConfigurableUI.kt` / `ConsoleFoldingSettings.java` /
//! `ConsoleEncodingComboBox.kt` / `UISettings.kt` / `EditorSettingsExternalizable.java` /
//! `EncodingManagerImpl.java` / `ConsoleBuffer.java`，以及本机 `localization-zh` 中文语言包：
//! - 顶部 4 行：`在控制台中使用自动换行` 复选框（默认未勾选）、`控制台命令历史记录大小:` 输入框
//!   （默认 300，源码 `isFieldModified` 解析失败/相同不脏，Apply 夹取 0..=1000）、
//!   `重写控制台循环缓冲区大小(1024 KB)` 复选框 + 数值框（默认 1024，未勾选禁用且按实测
//!   `#33353B` 边框/`#4C4F56` 文字绘制；勾选后数值框随勾选实时启用，Apply `max(0)` 无上限）、
//!   过大/不受限警告（勾选时仅值 `<=0` 或 `>20480` 显示，`#FF6464`）、`默认编码:` 下拉
//!   （`<系统默认: UTF-8>` + 收藏夹/更多分隔 + 真实支持的 `UTF-8`、`ISO-8859-1`）；
//! - 两块 582×239 折叠面板（正向 `折叠包含以下项的控制台行:` / 负向 `异常:`）：24px 工具栏
//!   `+`/`−`/`✎`（无选中行时 `−`/`✎` 禁用 `#5A5A5A`）、空态 `不折叠任何内容`/`无异常`
//!   （13px `#73767C`，位于列表体高 212 的上 1/3 槽）、高 24 列表行（行顶 inset 4、文本左
//!   内缩 1px、选中 `#2A4371`）；增删改通过应用内「折叠模式」弹层（空串禁止确认，纯空格
//!   合法且不 trim，新增追加不排序、编辑原地替换；取消/遮罩不改列表）；双击行进入编辑；
//! - 核心平台默认正/负列表均为空：本页不硬编码 Java plugin 通过 `com.intellij.stacktrace.fold`
//!   贡献的 53 条默认栈折叠规则（规格 §2.5/§5.4）；编码选项也只列 keyide 真实支持的字符集，
//!   不伪造运行时不支持的字符集。
//!
//! 持久化（7 个 Application 作用域 raw key，owner = `generic::STORAGE_PREFIX`，schema 校验）：
//! - `idea.settings.editor.general.console.use_soft_wraps`（Bool，默认 false）
//! - `...command_history_limit`（整数，默认 300；Apply 夹取 0..=1000）
//! - `...override_cycle_buffer_size`（Bool，默认 false）
//! - `...cycle_buffer_size_kb`（整数，默认 1024；Apply `max(0)`）
//! - `...default_console_encoding`（String，默认 ""=系统默认；未知字符集按 `EncodingReference`
//!   语义退化为系统默认，未修改前不覆盖 raw）
//! - `...positive_patterns` / `...negative_patterns`（字符串数组，默认 []；加载过滤空串并按
//!   大小写不敏感稳定排序展示；脏态按集合比较忽略顺序/重复；Apply 按当前草稿顺序无条件写回，
//!   保留重复/空白）
//!
//! 偏差（规格 §5.3/§5.4 登记）：Apply 成功后把数值输入框规范化回写为夹取后的已保存值并清脏
//! （IDEA 源码不重写字段文本）；`idea.cycle.buffer.size` 系统属性未实现（固定 useCycleBuffer=true、
//! legacy=1024KB）；`editFoldingsOnly`、`ConsoleOptionsProvider`、`stacktrace.fold` 动态扩展未实现。
//!
//! 运行时未接线登记（规格 §2.6/§5.4）：本页只交付真实控件、草稿与持久化，以下消费方当前仍为
//! 固定/未读取设置：`keyide_platform::execution::ConsoleBuffer`（`TerminalRuntime` 固定
//! `ConsoleBuffer::new(2000)` 行数，不读取历史/循环缓冲设置）；`ProcessEncoding`（仅
//! `Utf8`/`Latin1`，不读取默认控制台编码）；控制台面板无软换行/折叠规则消费者，无
//! `ConsoleOptionsProvider`/`stacktrace.fold` 扩展点。
//!
//! 布局对照 `.scratch/idea-ref/settings/editor.general.console.png`（884×692，页面原点 (272,85)，
//! 内容宽 582、整页高 679，Islands Dark）。

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity, FontWeight,
    Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, WeakEntity,
    Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use super::IdeaSettingsPages;

const PREFIX: &str = "idea.settings.editor.general.console";
const KEY_USE_SOFT_WRAPS: &str = "use_soft_wraps";
const KEY_COMMAND_HISTORY_LIMIT: &str = "command_history_limit";
const KEY_OVERRIDE_CYCLE_BUFFER_SIZE: &str = "override_cycle_buffer_size";
const KEY_CYCLE_BUFFER_SIZE_KB: &str = "cycle_buffer_size_kb";
const KEY_DEFAULT_CONSOLE_ENCODING: &str = "default_console_encoding";
const KEY_POSITIVE_PATTERNS: &str = "positive_patterns";
const KEY_NEGATIVE_PATTERNS: &str = "negative_patterns";

const DEFAULT_COMMAND_HISTORY_LIMIT: i64 = 300;
const MIN_COMMAND_HISTORY_LIMIT: i64 = 0;
const MAX_COMMAND_HISTORY_LIMIT: i64 = 1000;
const DEFAULT_CYCLE_BUFFER_SIZE_KB: i64 = 1024;
const LEGACY_CYCLE_BUFFER_KB: i64 = 1024;
const MAX_CYCLE_WARNING_KB: i64 = 20480;
/// keyide 当前控制台解码默认字符集（`ProcessEncoding::Utf8`），用于 `<系统默认: UTF-8>`。
const SYSTEM_DEFAULT_ENCODING_NAME: &str = "UTF-8";
/// 只列 keyide `ProcessEncoding` 真实支持的字符集（规格 §5.3/§5.4），不伪造 NOT_SUPPORTED。
const FAVORITE_ENCODINGS: [&str; 1] = ["UTF-8"];
const MORE_ENCODINGS: [&str; 1] = ["ISO-8859-1"];

const PAGE_WIDTH: f32 = 582.;
const PAGE_HEIGHT: f32 = 679.;

const TOOLBAR_HEIGHT: f32 = 25.;
const BOX_HEIGHT: f32 = 239.;
const LIST_HEIGHT: f32 = 212.;
const LIST_TOP_INSET: f32 = 4.;
const ROW_HEIGHT: f32 = 24.;
const EMPTY_TEXT_HEIGHT: f32 = 16.;
/// `StatusText` 垂直位于 `(ownerHeight - textHeight) / 3`（`StatusText.java:254-257`）。
const EMPTY_TEXT_TOP_INSET: f32 = (LIST_HEIGHT - EMPTY_TEXT_HEIGHT) / 3.;

const POSITIVE_TITLE_TOP: f32 = 151.;
const POSITIVE_BOX_TOP: f32 = 169.;
const NEGATIVE_TITLE_TOP: f32 = 422.;
const NEGATIVE_BOX_TOP: f32 = 440.;

const DIALOG_LEFT: f32 = 91.;
const DIALOG_TOP: f32 = 130.;
const DIALOG_WIDTH: f32 = 400.;
const DIALOG_HEIGHT: f32 = 176.;

/// 参考图实测：工具栏禁用图标 `#5A5A5A`、警告/校验红 `#FF6464`（`DarculaColors.RED`）、
/// 编码下拉箭头亮芯约 `#9FA3AA`。其余颜色全部走 `Settings` 主题 token。
const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;
const WARNING_RED: u32 = 0xFF_6464;
const COMBO_ARROW: u32 = 0x9F_A3_AA;

const TEXT_SOFT_WRAPS: &str = "在控制台中使用自动换行";
const TEXT_HISTORY_LABEL: &str = "控制台命令历史记录大小:";
const TEXT_OVERRIDE_PREFIX: &str = "重写控制台循环缓冲区大小";
const TEXT_KB: &str = "KB";
const TEXT_ENCODING_LABEL: &str = "默认编码:";
const TEXT_FOLD_TITLE: &str = "折叠包含以下项的控制台行:";
const TEXT_EXCEPTIONS_TITLE: &str = "异常:";
const TEXT_FOLD_NOTHING: &str = "不折叠任何内容";
const TEXT_NO_EXCEPTIONS: &str = "无异常";
const TEXT_DIALOG_TITLE: &str = "折叠模式";
const TEXT_DIALOG_PROMPT_POSITIVE: &str = "输入要折叠的控制台行的子字符串:";
const TEXT_DIALOG_PROMPT_NEGATIVE: &str = "输入不想折叠的控制台行的子字符串:";
const ERROR_EMPTY_RULE: &str = "控制台折叠规则字符串不能为空";
const TEXT_WARNING_UNLIMITED: &str = "警告: 不受限的缓冲区大小会导致性能下降";
const TEXT_WARNING_TOO_LARGE: &str = "警告: 过大的缓冲区大小会导致性能下降";
const TEXT_FAVORITES: &str = "收藏夹";
const TEXT_MORE: &str = "更多";

/// 编辑铅笔图标核心像素（复用 `path_variables_page.rs` 由参考截图测量的 28 点，相对 16×16 盒）。
const PENCIL_PIXELS: [(f32, f32); 28] = [
    (10., 2.),
    (12., 2.),
    (9., 3.),
    (13., 3.),
    (8., 4.),
    (13., 4.),
    (7., 5.),
    (9., 5.),
    (13., 5.),
    (6., 6.),
    (10., 6.),
    (12., 6.),
    (5., 7.),
    (11., 7.),
    (4., 8.),
    (10., 8.),
    (3., 9.),
    (9., 9.),
    (2., 10.),
    (8., 10.),
    (2., 11.),
    (7., 11.),
    (2., 12.),
    (6., 12.),
    (2., 13.),
    (3., 13.),
    (4., 13.),
    (5., 13.),
];

/// 8×6 编码下拉箭头（参考实测箭头墨迹 8×6、亮芯 `#9FA3AA`）。
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M0.75 1.25L4 4.5L7.25 1.25" stroke="#000000" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FoldPanel {
    Positive,
    Negative,
}

struct FoldDialogState {
    target: FoldPanel,
    editing: Option<usize>,
    input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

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

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_i64(settings: Option<&SettingsService>, key: &str, default: i64) -> i64 {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_i64())
        .unwrap_or(default)
}

fn supported_encoding(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return None;
    }
    FAVORITE_ENCODINGS
        .iter()
        .chain(MORE_ENCODINGS.iter())
        .copied()
        .find(|supported| supported.eq_ignore_ascii_case(name))
}

/// `EncodingReference(name)` 语义：未知/空字符集名称退化为系统默认（`None`）。
fn load_encoding(settings: Option<&SettingsService>) -> Option<String> {
    let raw = settings
        .and_then(|service| {
            service
                .get_raw(&storage_key(KEY_DEFAULT_CONSOLE_ENCODING))
                .ok()
        })
        .and_then(|value| value.as_str().map(str::to_string))?;
    supported_encoding(&raw).map(str::to_string)
}

/// 读取规则原始数组：过滤空串、保留重复与顺序（展示前再按大小写不敏感稳定排序）。
fn load_patterns_raw(settings: Option<&SettingsService>, key: &str) -> Vec<String> {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_array().cloned())
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .filter(|entry| !entry.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn sort_patterns(patterns: &mut [String]) {
    patterns.sort_by_key(|pattern| pattern.to_lowercase());
}

fn encoding_display(encoding: Option<&str>) -> String {
    match encoding {
        Some(name) => name.to_string(),
        None => format!("<系统默认: {SYSTEM_DEFAULT_ENCODING_NAME}>"),
    }
}

fn warning_text(cycle_text: &str) -> Option<&'static str> {
    match cycle_text.trim().parse::<i64>() {
        Ok(value) if value <= 0 => Some(TEXT_WARNING_UNLIMITED),
        Ok(value) if value > MAX_CYCLE_WARNING_KB => Some(TEXT_WARNING_TOO_LARGE),
        _ => None,
    }
}

/// IDEA `Configurable.isFieldModified(JTextField, int)`：离基线整数比较；解析失败返回 `None`
/// （不脏、Apply 不写、不阻塞）。`pending_clean` 是 Apply 后等待异步规范化回写的原文本。
fn field_modified(text: &str, baseline: i64, pending_clean: Option<&str>) -> Option<i64> {
    if pending_clean == Some(text) {
        return None;
    }
    text.trim()
        .parse::<i64>()
        .ok()
        .filter(|value| *value != baseline)
}

fn same_pattern_set(left: &[String], right: &[String]) -> bool {
    let left_set: HashSet<&str> = left.iter().map(String::as_str).collect();
    let right_set: HashSet<&str> = right.iter().map(String::as_str).collect();
    left_set == right_set
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    for key in [KEY_USE_SOFT_WRAPS, KEY_OVERRIDE_CYCLE_BUFFER_SIZE] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Application,
            Value::Bool(false),
            |value| {
                if value.is_boolean() {
                    Ok(())
                } else {
                    Err("需要布尔值".to_string())
                }
            },
        );
    }
    for key in [KEY_COMMAND_HISTORY_LIMIT, KEY_CYCLE_BUFFER_SIZE_KB] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Application,
            Value::from(if key == KEY_COMMAND_HISTORY_LIMIT {
                DEFAULT_COMMAND_HISTORY_LIMIT
            } else {
                DEFAULT_CYCLE_BUFFER_SIZE_KB
            }),
            |value| {
                if value.as_i64().is_some() {
                    Ok(())
                } else {
                    Err("需要整数".to_string())
                }
            },
        );
    }
    let _ = settings.register_raw(
        storage_key(KEY_DEFAULT_CONSOLE_ENCODING),
        owner,
        SettingScope::Application,
        Value::String(String::new()),
        |value| {
            if value.is_string() {
                Ok(())
            } else {
                Err("默认编码需要字符串".to_string())
            }
        },
    );
    for key in [KEY_POSITIVE_PATTERNS, KEY_NEGATIVE_PATTERNS] {
        let _ = settings.register_raw(
            storage_key(key),
            owner,
            SettingScope::Application,
            Value::Array(Vec::new()),
            |value| {
                let Some(entries) = value.as_array() else {
                    return Err("折叠规则需要字符串数组".to_string());
                };
                if entries.iter().any(|entry| !entry.is_string()) {
                    return Err("折叠规则条目必须为字符串".to_string());
                }
                Ok(())
            },
        );
    }
}

/// 控制台页草稿状态（输入框文本保存在 `Entity<InputState>`，其余字段保留 baseline 用于脏态/只写变化）。
pub(super) struct EditorConsoleUiState {
    window: AnyWindowHandle,
    use_soft_wraps: bool,
    baseline_use_soft_wraps: bool,
    history_input: Entity<InputState>,
    baseline_history_limit: i64,
    history_pending_clean: Rc<RefCell<Option<String>>>,
    override_cycle: bool,
    baseline_override_cycle: bool,
    cycle_input: Entity<InputState>,
    baseline_cycle_kb: i64,
    cycle_pending_clean: Rc<RefCell<Option<String>>>,
    encoding: Option<String>,
    baseline_encoding: Option<String>,
    positive_patterns: Vec<String>,
    baseline_positive_patterns: Vec<String>,
    negative_patterns: Vec<String>,
    baseline_negative_patterns: Vec<String>,
    selected_positive: Option<usize>,
    selected_negative: Option<usize>,
    positive_scroll: keyide_ui::api::kit::ScrollHandle,
    negative_scroll: keyide_ui::api::kit::ScrollHandle,
    dialog: Option<FoldDialogState>,
    encoding_open: bool,
}

impl EditorConsoleUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> Self {
        register_schema(settings);
        let window_handle = window.window_handle();
        let use_soft_wraps = load_bool(settings, KEY_USE_SOFT_WRAPS, false);
        let history_limit = load_i64(
            settings,
            KEY_COMMAND_HISTORY_LIMIT,
            DEFAULT_COMMAND_HISTORY_LIMIT,
        );
        let override_cycle = load_bool(settings, KEY_OVERRIDE_CYCLE_BUFFER_SIZE, false);
        let cycle_kb = load_i64(
            settings,
            KEY_CYCLE_BUFFER_SIZE_KB,
            DEFAULT_CYCLE_BUFFER_SIZE_KB,
        );
        let encoding = load_encoding(settings);
        let baseline_positive_patterns = load_patterns_raw(settings, KEY_POSITIVE_PATTERNS);
        let mut positive_patterns = baseline_positive_patterns.clone();
        sort_patterns(&mut positive_patterns);
        let baseline_negative_patterns = load_patterns_raw(settings, KEY_NEGATIVE_PATTERNS);
        let mut negative_patterns = baseline_negative_patterns.clone();
        sort_patterns(&mut negative_patterns);
        let history_text = history_limit.to_string();
        let cycle_text = cycle_kb.to_string();
        let history_input = cx
            .new(|cx| InputState::new(window, cx).default_value(SharedString::from(history_text)));
        let cycle_input =
            cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(cycle_text)));
        Self {
            window: window_handle,
            use_soft_wraps,
            baseline_use_soft_wraps: use_soft_wraps,
            history_input,
            baseline_history_limit: history_limit,
            history_pending_clean: Rc::new(RefCell::new(None)),
            override_cycle,
            baseline_override_cycle: override_cycle,
            cycle_input,
            baseline_cycle_kb: cycle_kb,
            cycle_pending_clean: Rc::new(RefCell::new(None)),
            encoding: encoding.clone(),
            baseline_encoding: encoding,
            positive_patterns,
            baseline_positive_patterns,
            negative_patterns,
            baseline_negative_patterns,
            selected_positive: None,
            selected_negative: None,
            positive_scroll: keyide_ui::api::kit::ScrollHandle::new(),
            negative_scroll: keyide_ui::api::kit::ScrollHandle::new(),
            dialog: None,
            encoding_open: false,
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        let mut inputs = vec![self.history_input.clone(), self.cycle_input.clone()];
        if let Some(dialog) = &self.dialog {
            inputs.push(dialog.input.clone());
        }
        inputs
    }

    fn history_text(&self, cx: &App) -> String {
        self.history_input.read(cx).value().to_string()
    }

    fn cycle_text(&self, cx: &App) -> String {
        self.cycle_input.read(cx).value().to_string()
    }

    fn history_modified(&self, text: &str) -> Option<i64> {
        let pending = self.history_pending_clean.borrow();
        field_modified(text, self.baseline_history_limit, pending.as_deref())
    }

    fn cycle_modified(&self, text: &str) -> Option<i64> {
        let pending = self.cycle_pending_clean.borrow();
        field_modified(text, self.baseline_cycle_kb, pending.as_deref())
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        let history_text = self.history_text(cx);
        let cycle_text = self.cycle_text(cx);
        self.use_soft_wraps != self.baseline_use_soft_wraps
            || self.override_cycle != self.baseline_override_cycle
            || self.encoding != self.baseline_encoding
            || self.history_modified(&history_text).is_some()
            || self.cycle_modified(&cycle_text).is_some()
            || !same_pattern_set(&self.positive_patterns, &self.baseline_positive_patterns)
            || !same_pattern_set(&self.negative_patterns, &self.baseline_negative_patterns)
    }

    /// 源码 `isFieldModified` 对非整数文本返回 false（不脏/不写）；越界整数在 Apply 夹取，
    /// 因此这里没有阻塞性校验错误（规格 §2.3/§5.3）。
    pub(super) fn validate(&self, _cx: &App) -> Result<(), String> {
        Ok(())
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if self.use_soft_wraps != self.baseline_use_soft_wraps {
            updates.push((
                storage_key(KEY_USE_SOFT_WRAPS),
                SettingScope::Application,
                Value::Bool(self.use_soft_wraps),
            ));
        }
        let history_text = self.history_text(cx);
        if let Some(value) = self.history_modified(&history_text) {
            let clamped = value.clamp(MIN_COMMAND_HISTORY_LIMIT, MAX_COMMAND_HISTORY_LIMIT);
            updates.push((
                storage_key(KEY_COMMAND_HISTORY_LIMIT),
                SettingScope::Application,
                Value::from(clamped),
            ));
        }
        if self.override_cycle != self.baseline_override_cycle {
            updates.push((
                storage_key(KEY_OVERRIDE_CYCLE_BUFFER_SIZE),
                SettingScope::Application,
                Value::Bool(self.override_cycle),
            ));
        }
        let cycle_text = self.cycle_text(cx);
        if let Some(value) = self.cycle_modified(&cycle_text) {
            updates.push((
                storage_key(KEY_CYCLE_BUFFER_SIZE_KB),
                SettingScope::Application,
                Value::from(value.max(0)),
            ));
        }
        if self.encoding != self.baseline_encoding {
            updates.push((
                storage_key(KEY_DEFAULT_CONSOLE_ENCODING),
                SettingScope::Application,
                Value::String(self.encoding.clone().unwrap_or_default()),
            ));
        }
        // 源码 `applyTo` 无条件复制当前列表（清空后按列表顺序写入，不去重/不 trim/不排序）。
        updates.push((
            storage_key(KEY_POSITIVE_PATTERNS),
            SettingScope::Application,
            Value::Array(
                self.positive_patterns
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        ));
        updates.push((
            storage_key(KEY_NEGATIVE_PATTERNS),
            SettingScope::Application,
            Value::Array(
                self.negative_patterns
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        ));
        updates
    }

    fn schedule_text_sync(
        &self,
        input: Entity<InputState>,
        pending: Rc<RefCell<Option<String>>>,
        canonical: String,
        expected: String,
        cx: &App,
    ) {
        let handle = self.window;
        cx.spawn(async move |cx| {
            let _ = cx.update_window(handle, |_, window, cx| {
                if input.read(cx).value().as_ref() == expected {
                    input.update(cx, |input, cx| {
                        input.set_value(canonical, window, cx);
                    });
                }
                *pending.borrow_mut() = None;
            });
        })
        .detach();
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        self.baseline_use_soft_wraps = self.use_soft_wraps;
        self.baseline_override_cycle = self.override_cycle;
        self.baseline_encoding = self.encoding.clone();

        let history_raw = self.history_text(cx);
        if let Ok(parsed) = history_raw.trim().parse::<i64>() {
            let clamped = parsed.clamp(MIN_COMMAND_HISTORY_LIMIT, MAX_COMMAND_HISTORY_LIMIT);
            self.baseline_history_limit = clamped;
            let canonical = clamped.to_string();
            if history_raw != canonical {
                *self.history_pending_clean.borrow_mut() = Some(history_raw.clone());
                let pending = Rc::clone(&self.history_pending_clean);
                self.schedule_text_sync(
                    self.history_input.clone(),
                    pending,
                    canonical,
                    history_raw,
                    cx,
                );
            } else {
                *self.history_pending_clean.borrow_mut() = None;
            }
        }

        let cycle_raw = self.cycle_text(cx);
        if let Ok(parsed) = cycle_raw.trim().parse::<i64>() {
            let clamped = parsed.max(0);
            self.baseline_cycle_kb = clamped;
            let canonical = clamped.to_string();
            if cycle_raw != canonical {
                *self.cycle_pending_clean.borrow_mut() = Some(cycle_raw.clone());
                let pending = Rc::clone(&self.cycle_pending_clean);
                self.schedule_text_sync(
                    self.cycle_input.clone(),
                    pending,
                    canonical,
                    cycle_raw,
                    cx,
                );
            } else {
                *self.cycle_pending_clean.borrow_mut() = None;
            }
        }

        self.baseline_positive_patterns = self.positive_patterns.clone();
        self.baseline_negative_patterns = self.negative_patterns.clone();
        self.dialog = None;
        self.encoding_open = false;
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        self.window = window.window_handle();
        self.use_soft_wraps = load_bool(settings, KEY_USE_SOFT_WRAPS, false);
        self.baseline_use_soft_wraps = self.use_soft_wraps;
        let history_limit = load_i64(
            settings,
            KEY_COMMAND_HISTORY_LIMIT,
            DEFAULT_COMMAND_HISTORY_LIMIT,
        );
        self.baseline_history_limit = history_limit;
        let history_text = history_limit.to_string();
        self.override_cycle = load_bool(settings, KEY_OVERRIDE_CYCLE_BUFFER_SIZE, false);
        self.baseline_override_cycle = self.override_cycle;
        let cycle_kb = load_i64(
            settings,
            KEY_CYCLE_BUFFER_SIZE_KB,
            DEFAULT_CYCLE_BUFFER_SIZE_KB,
        );
        self.baseline_cycle_kb = cycle_kb;
        let cycle_text = cycle_kb.to_string();
        let encoding = load_encoding(settings);
        self.encoding = encoding.clone();
        self.baseline_encoding = encoding;
        let baseline_positive_patterns = load_patterns_raw(settings, KEY_POSITIVE_PATTERNS);
        let mut positive_patterns = baseline_positive_patterns.clone();
        sort_patterns(&mut positive_patterns);
        self.positive_patterns = positive_patterns;
        self.baseline_positive_patterns = baseline_positive_patterns;
        let baseline_negative_patterns = load_patterns_raw(settings, KEY_NEGATIVE_PATTERNS);
        let mut negative_patterns = baseline_negative_patterns.clone();
        sort_patterns(&mut negative_patterns);
        self.negative_patterns = negative_patterns;
        self.baseline_negative_patterns = baseline_negative_patterns;
        self.selected_positive = None;
        self.selected_negative = None;
        self.dialog = None;
        self.encoding_open = false;
        *self.history_pending_clean.borrow_mut() = None;
        *self.cycle_pending_clean.borrow_mut() = None;
        self.history_input.update(cx, |input, cx| {
            input.set_value(history_text, window, cx);
        });
        self.cycle_input.update(cx, |input, cx| {
            input.set_value(cycle_text, window, cx);
        });
    }
}

pub(super) fn watch_inputs(
    state: &EditorConsoleUiState,
    cx: &mut Context<IdeaSettingsPages>,
) -> Vec<Subscription> {
    state
        .input_entities()
        .into_iter()
        .map(|input| {
            cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        })
        .collect()
}

impl IdeaSettingsPages {
    pub(super) fn editor_console_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> EditorConsoleUiState {
        EditorConsoleUiState::new(settings, window, cx)
    }

    fn editor_console_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn editor_console_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.editor_console_settings();
        self.editor_console_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn editor_console_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.editor_console_ui.build_updates(cx)
    }

    pub(super) fn editor_console_mark_saved(&mut self, cx: &App) {
        self.editor_console_ui.mark_saved(cx);
    }

    pub(super) fn editor_console_dirty(&self, cx: &App) -> bool {
        self.editor_console_ui.is_dirty(cx)
    }

    pub(super) fn editor_console_validate(&self, cx: &App) -> Result<(), String> {
        self.editor_console_ui.validate(cx)
    }

    pub fn editor_console_is_dirty(&self, cx: &App) -> bool {
        self.editor_console_ui.is_dirty(cx)
    }

    pub fn editor_console_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "history" | "history_limit" | "command_history_limit" | "history_text" => {
                Some(self.editor_console_ui.history_input.clone())
            }
            "cycle"
            | "cycle_size"
            | "cycle_buffer_size"
            | "cycle_buffer_size_kb"
            | "cycle_text" => Some(self.editor_console_ui.cycle_input.clone()),
            "dialog" | "dialog_input" | "fold_pattern" | "folding_pattern" | "pattern" => self
                .editor_console_ui
                .dialog
                .as_ref()
                .map(|dialog| dialog.input.clone()),
            _ => None,
        }
    }

    pub fn editor_console_value(&self, field: &str) -> Option<String> {
        let state = &self.editor_console_ui;
        match field {
            "use_soft_wraps" | "soft_wraps" => Some(state.use_soft_wraps.to_string()),
            "override_cycle" | "override_cycle_buffer_size" => {
                Some(state.override_cycle.to_string())
            }
            "default_console_encoding" | "encoding" => {
                Some(state.encoding.clone().unwrap_or_default())
            }
            "encoding_display" => Some(encoding_display(state.encoding.as_deref())),
            "positive_patterns" | "positive" => Some(
                Value::Array(
                    state
                        .positive_patterns
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                )
                .to_string(),
            ),
            "negative_patterns" | "negative" => Some(
                Value::Array(
                    state
                        .negative_patterns
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                )
                .to_string(),
            ),
            "positive_count" => Some(state.positive_patterns.len().to_string()),
            "negative_count" => Some(state.negative_patterns.len().to_string()),
            "selected_positive" => state.selected_positive.map(|index| index.to_string()),
            "selected_negative" => state.selected_negative.map(|index| index.to_string()),
            "dialog_open" => Some(state.dialog.is_some().to_string()),
            "dialog_target" => state.dialog.as_ref().map(|dialog| match dialog.target {
                FoldPanel::Positive => "positive".to_string(),
                FoldPanel::Negative => "negative".to_string(),
            }),
            "dialog_editing" => state.dialog.as_ref().map(|dialog| {
                dialog
                    .editing
                    .map(|index| index.to_string())
                    .unwrap_or_default()
            }),
            "encoding_open" => Some(state.encoding_open.to_string()),
            "baseline_encoding" => Some(state.baseline_encoding.clone().unwrap_or_default()),
            _ => None,
        }
    }

    fn editor_console_toggle_soft_wraps(&mut self, cx: &mut Context<Self>) {
        self.editor_console_ui.use_soft_wraps = !self.editor_console_ui.use_soft_wraps;
        cx.notify();
    }

    fn editor_console_toggle_override_cycle(&mut self, cx: &mut Context<Self>) {
        self.editor_console_ui.override_cycle = !self.editor_console_ui.override_cycle;
        cx.notify();
    }

    fn editor_console_toggle_encoding_menu(&mut self, cx: &mut Context<Self>) {
        self.editor_console_ui.encoding_open = !self.editor_console_ui.encoding_open;
        cx.notify();
    }

    fn editor_console_close_encoding_menu(&mut self, cx: &mut Context<Self>) {
        self.editor_console_ui.encoding_open = false;
        cx.notify();
    }

    fn editor_console_pick_encoding(&mut self, encoding: Option<String>, cx: &mut Context<Self>) {
        self.editor_console_ui.encoding = encoding
            .as_deref()
            .and_then(supported_encoding)
            .map(str::to_string);
        self.editor_console_ui.encoding_open = false;
        cx.notify();
    }

    fn editor_console_open_dialog(
        &mut self,
        panel: FoldPanel,
        editing: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial = match (panel, editing) {
            (FoldPanel::Positive, Some(index)) => {
                self.editor_console_ui.positive_patterns.get(index).cloned()
            }
            (FoldPanel::Negative, Some(index)) => {
                self.editor_console_ui.negative_patterns.get(index).cloned()
            }
            _ => Some(String::new()),
        };
        let Some(initial) = initial else {
            return;
        };
        let input =
            cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(initial)));
        let subscription = cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.editor_console_ui.dialog = Some(FoldDialogState {
            target: panel,
            editing,
            input,
            _subscriptions: vec![subscription],
        });
        self.editor_console_ui.encoding_open = false;
        cx.notify();
    }

    fn editor_console_open_edit_dialog(
        &mut self,
        panel: FoldPanel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = match panel {
            FoldPanel::Positive => self.editor_console_ui.selected_positive,
            FoldPanel::Negative => self.editor_console_ui.selected_negative,
        };
        let Some(index) = selected else {
            return;
        };
        self.editor_console_open_dialog(panel, Some(index), window, cx);
    }

    fn editor_console_row_click(
        &mut self,
        panel: FoldPanel,
        index: usize,
        click_count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let len = match panel {
            FoldPanel::Positive => self.editor_console_ui.positive_patterns.len(),
            FoldPanel::Negative => self.editor_console_ui.negative_patterns.len(),
        };
        if index >= len {
            return;
        }
        match panel {
            FoldPanel::Positive => self.editor_console_ui.selected_positive = Some(index),
            FoldPanel::Negative => self.editor_console_ui.selected_negative = Some(index),
        }
        if click_count >= 2 {
            self.editor_console_open_dialog(panel, Some(index), window, cx);
        } else {
            cx.notify();
        }
    }

    fn editor_console_remove_selected(&mut self, panel: FoldPanel, cx: &mut Context<Self>) {
        let selected = match panel {
            FoldPanel::Positive => self.editor_console_ui.selected_positive,
            FoldPanel::Negative => self.editor_console_ui.selected_negative,
        };
        let Some(index) = selected else {
            return;
        };
        let next = match panel {
            FoldPanel::Positive => {
                let items = &mut self.editor_console_ui.positive_patterns;
                if index >= items.len() {
                    return;
                }
                items.remove(index);
                if items.is_empty() {
                    None
                } else {
                    Some(index.min(items.len() - 1))
                }
            }
            FoldPanel::Negative => {
                let items = &mut self.editor_console_ui.negative_patterns;
                if index >= items.len() {
                    return;
                }
                items.remove(index);
                if items.is_empty() {
                    None
                } else {
                    Some(index.min(items.len() - 1))
                }
            }
        };
        match panel {
            FoldPanel::Positive => self.editor_console_ui.selected_positive = next,
            FoldPanel::Negative => self.editor_console_ui.selected_negative = next,
        }
        cx.notify();
    }

    fn editor_console_close_dialog(&mut self, cx: &mut Context<Self>) {
        self.editor_console_ui.dialog = None;
        cx.notify();
    }

    fn editor_console_confirm_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.editor_console_ui.dialog.as_ref() else {
            return;
        };
        let value = dialog.input.read(cx).value().to_string();
        if value.is_empty() {
            return;
        }
        let target = dialog.target;
        let editing = dialog.editing;
        self.editor_console_ui.dialog = None;
        let state = &mut self.editor_console_ui;
        match target {
            FoldPanel::Positive => {
                if let Some(index) = editing
                    && let Some(slot) = state.positive_patterns.get_mut(index)
                {
                    *slot = value.clone();
                    cx.notify();
                    return;
                }
                state.positive_patterns.push(value);
                state.selected_positive = Some(state.positive_patterns.len() - 1);
            }
            FoldPanel::Negative => {
                if let Some(index) = editing
                    && let Some(slot) = state.negative_patterns.get_mut(index)
                {
                    *slot = value.clone();
                    cx.notify();
                    return;
                }
                state.negative_patterns.push(value);
                state.selected_negative = Some(state.negative_patterns.len() - 1);
            }
        }
        cx.notify();
    }

    pub(super) fn editor_console_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.editor_console_ui;
        let weak = cx.weak_entity();
        let use_soft_wraps = state.use_soft_wraps;
        let override_cycle = state.override_cycle;
        let cycle_text = state.cycle_text(cx);
        let warning = if override_cycle {
            warning_text(&cycle_text)
        } else {
            None
        };
        let encoding = state.encoding.clone();
        let encoding_display_text = encoding_display(encoding.as_deref());

        // ---------- 行 1：在控制台中使用自动换行 ----------
        let soft_wrap_row = {
            let weak = weak.clone();
            div()
                .id("settings-console-row-soft-wraps")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(controls::checkbox_box(
                    "settings-console-soft-wraps",
                    use_soft_wraps,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.editor_console_toggle_soft_wraps(cx);
                        });
                    },
                ))
                .child(
                    div()
                        .id("settings-console-soft-wraps-label")
                        .aria_label(TEXT_SOFT_WRAPS)
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(TEXT_SOFT_WRAPS),
                )
        };

        // ---------- 行 2：控制台命令历史记录大小 ----------
        let history_input = Input::new(&state.history_input)
            .aria_label("控制台命令历史记录大小")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(8.))
            .bg(s.input_bg)
            .border_color(s.input_border)
            .text_color(s.text)
            .text_size(px(13.))
            .rounded(px(4.));
        let history_label = div()
            .id("settings-console-history-label")
            .aria_label(TEXT_HISTORY_LABEL)
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(29.))
            .h(px(28.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .whitespace_nowrap()
            .child(TEXT_HISTORY_LABEL);
        let history_limit = div()
            .id("settings-console-history-limit")
            .test_support()
            .absolute()
            .left(px(193.))
            .top(px(29.))
            .w(px(66.))
            .h(px(28.))
            .child(keyide_ui::api::kit::Styled::h(history_input, px(28.)));

        // ---------- 行 3：覆盖控制台循环缓冲区大小 ----------
        let override_label = format!("{TEXT_OVERRIDE_PREFIX}({LEGACY_CYCLE_BUFFER_KB} KB)");
        let override_checkbox = {
            let weak = weak.clone();
            controls::checkbox_box(
                "settings-console-override-cycle",
                override_cycle,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.editor_console_toggle_override_cycle(cx);
                    });
                },
            )
        };
        let override_checkbox = div()
            .absolute()
            .left(px(0.))
            .top(px(74.))
            .w(px(16.))
            .h(px(16.))
            .child(override_checkbox);
        let cycle_field = {
            let wrapper = div()
                .id("settings-console-cycle-size")
                .test_support()
                .absolute()
                .left(px(287.))
                .top(px(69.))
                .w(px(66.))
                .h(px(28.));
            if override_cycle {
                let input = Input::new(&state.cycle_input)
                    .aria_label("控制台循环缓冲区大小")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(8.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .rounded(px(4.));
                wrapper.child(keyide_ui::api::kit::Styled::h(input, px(28.)))
            } else {
                // 禁用态按实测 `#33353B` 边框/`#4C4F56` 文字绘制，不走 Input 默认透明度。
                wrapper.child(
                    div()
                        .w_full()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(s.menu_border)
                        .bg(s.input_bg)
                        .px(px(8.))
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text_disabled)
                        .whitespace_nowrap()
                        .child(cycle_text.clone()),
                )
            }
        };
        let override_text_label = div()
            .id("settings-console-override-cycle-label")
            .aria_label(override_label.clone())
            .test_support()
            .absolute()
            .left(px(24.))
            .top(px(69.))
            .h(px(28.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .whitespace_nowrap()
            .child(override_label);
        let kb_label = div()
            .id("settings-console-kb-label")
            .aria_label(TEXT_KB)
            .test_support()
            .absolute()
            .left(px(360.))
            .top(px(69.))
            .h(px(28.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .whitespace_nowrap()
            .child(TEXT_KB);
        let cycle_warning = warning.map(|warning| {
            div()
                .id("settings-console-cycle-warning")
                .aria_label(warning)
                .test_support()
                .absolute()
                .left(px(390.))
                .top(px(69.))
                .w(px(192.))
                .h(px(28.))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(hsla(WARNING_RED))
                .child(warning)
        });

        // ---------- 行 4：默认编码 ----------
        let encoding_label = div()
            .id("settings-console-encoding-label")
            .aria_label(TEXT_ENCODING_LABEL)
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(109.))
            .h(px(28.))
            .flex()
            .items_center()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(s.text)
            .whitespace_nowrap()
            .child(TEXT_ENCODING_LABEL);
        let encoding_combo = {
            let weak = weak.clone();
            div()
                .id("settings-console-encoding")
                .aria_label(encoding_display_text.clone())
                .test_support()
                .absolute()
                .left(px(108.))
                .top(px(109.))
                .w(px(191.))
                .h(px(28.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .border_1()
                .border_color(s.input_border)
                .bg(s.menu_bg)
                .cursor_pointer()
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.editor_console_toggle_encoding_menu(cx);
                    });
                })
                .child(
                    div()
                        .pl(px(10.))
                        .min_w(px(0.))
                        .flex_1()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(encoding_display_text),
                )
                .child(
                    div().pr(px(9.)).flex_none().child(
                        keyide_ui::api::kit::component::Icon::default()
                            .data(CHEVRON_DOWN_SVG)
                            .size(px(8.))
                            .text_color(hsla(COMBO_ARROW)),
                    ),
                )
        };

        // ---------- 两块折叠面板 ----------
        let (positive_title, positive_box) = editor_console_fold_panel(
            state,
            s,
            weak.clone(),
            FoldPanelProps {
                panel: FoldPanel::Positive,
                title_id: "settings-console-fold-title",
                title_top: POSITIVE_TITLE_TOP,
                title_text: TEXT_FOLD_TITLE,
                box_id: "settings-console-fold-box",
                box_top: POSITIVE_BOX_TOP,
                toolbar_id: "settings-console-fold-toolbar",
                add_id: "settings-console-fold-add",
                remove_id: "settings-console-fold-remove",
                edit_id: "settings-console-fold-edit",
                list_id: "settings-console-fold-list",
                scroll_id: "settings-console-fold-scroll",
                empty_id: "settings-console-fold-empty",
                empty_text: TEXT_FOLD_NOTHING,
                row_prefix: "settings-console-fold-row",
            },
        );
        let (negative_title, negative_box) = editor_console_fold_panel(
            state,
            s,
            weak.clone(),
            FoldPanelProps {
                panel: FoldPanel::Negative,
                title_id: "settings-console-exceptions-title",
                title_top: NEGATIVE_TITLE_TOP,
                title_text: TEXT_EXCEPTIONS_TITLE,
                box_id: "settings-console-exceptions-box",
                box_top: NEGATIVE_BOX_TOP,
                toolbar_id: "settings-console-exceptions-toolbar",
                add_id: "settings-console-exceptions-add",
                remove_id: "settings-console-exceptions-remove",
                edit_id: "settings-console-exceptions-edit",
                list_id: "settings-console-exceptions-list",
                scroll_id: "settings-console-exceptions-scroll",
                empty_id: "settings-console-exceptions-empty",
                empty_text: TEXT_NO_EXCEPTIONS,
                row_prefix: "settings-console-exceptions-row",
            },
        );

        // ---------- 编码下拉覆盖层（页面根部最后绘制，先遮罩后菜单） ----------
        let encoding_layer: Option<AnyElement> = if state.encoding_open {
            let mut menu = div()
                .id("settings-console-encoding-menu")
                .test_support()
                .absolute()
                .left(px(108.))
                .top(px(138.))
                .w(px(191.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(4.))
                .flex()
                .flex_col()
                .occlude();
            let weak_default = weak.clone();
            menu = menu.child(encoding_menu_item(
                "settings-console-encoding-default",
                encoding_display(None),
                encoding.is_none(),
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak_default.update(cx, |this, cx| {
                        this.editor_console_pick_encoding(None, cx);
                    });
                },
            ));
            menu = menu.child(encoding_separator(
                "settings-console-encoding-separator-favorites",
                TEXT_FAVORITES,
                s,
            ));
            for name in FAVORITE_ENCODINGS {
                let weak_option = weak.clone();
                let name_owned = name.to_string();
                let selected = encoding.as_deref() == Some(name);
                menu = menu.child(encoding_menu_item(
                    SharedString::from(format!("settings-console-encoding-option-{name}")),
                    name,
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let value = name_owned.clone();
                        let _ = weak_option.update(cx, |this, cx| {
                            this.editor_console_pick_encoding(Some(value), cx);
                        });
                    },
                ));
            }
            menu = menu.child(encoding_separator(
                "settings-console-encoding-separator-more",
                TEXT_MORE,
                s,
            ));
            for name in MORE_ENCODINGS {
                let weak_option = weak.clone();
                let name_owned = name.to_string();
                let selected = encoding.as_deref() == Some(name);
                menu = menu.child(encoding_menu_item(
                    SharedString::from(format!("settings-console-encoding-option-{name}")),
                    name,
                    selected,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let value = name_owned.clone();
                        let _ = weak_option.update(cx, |this, cx| {
                            this.editor_console_pick_encoding(Some(value), cx);
                        });
                    },
                ));
            }
            let weak_backdrop = weak.clone();
            let backdrop = div()
                .id("settings-console-encoding-backdrop")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .occlude()
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak_backdrop.update(cx, |this, cx| {
                        this.editor_console_close_encoding_menu(cx);
                    });
                });
            Some(
                div()
                    .id("settings-console-encoding-layer")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .child(backdrop)
                    .child(menu)
                    .into_any_element(),
            )
        } else {
            None
        };

        // ---------- 「折叠模式」添加/编辑弹层（应用内近似，无官方参考图） ----------
        let dialog_overlay: Option<AnyElement> = state.dialog.as_ref().map(|dialog| {
            let input_value = dialog.input.read(cx).value().to_string();
            let error = if input_value.is_empty() {
                Some(ERROR_EMPTY_RULE.to_string())
            } else {
                None
            };
            let ok_enabled = !input_value.is_empty();
            let prompt = match dialog.target {
                FoldPanel::Positive => TEXT_DIALOG_PROMPT_POSITIVE,
                FoldPanel::Negative => TEXT_DIALOG_PROMPT_NEGATIVE,
            };
            let input_element = Input::new(&dialog.input)
                .aria_label(TEXT_DIALOG_TITLE)
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(8.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.));
            let weak_cancel = weak.clone();
            let weak_ok = weak.clone();
            let weak_backdrop = weak.clone();
            let mut panel = div()
                .id("settings-console-dialog")
                .test_support()
                .absolute()
                .left(px(DIALOG_LEFT))
                .top(px(DIALOG_TOP))
                .w(px(DIALOG_WIDTH))
                .h(px(DIALOG_HEIGHT))
                .p(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .flex()
                .flex_col()
                .gap(px(8.))
                .occlude()
                .child(
                    div()
                        .id("settings-console-dialog-title")
                        .aria_label(TEXT_DIALOG_TITLE)
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(s.text)
                        .child(TEXT_DIALOG_TITLE),
                )
                .child(
                    div()
                        .id("settings-console-dialog-prompt")
                        .aria_label(prompt)
                        .test_support()
                        .w_full()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(prompt),
                )
                .child(
                    div()
                        .id("settings-console-dialog-input")
                        .test_support()
                        .w_full()
                        .h(px(28.))
                        .child(keyide_ui::api::kit::Styled::h(input_element, px(28.))),
                );
            if let Some(error) = error {
                panel = panel.child(
                    div()
                        .id("settings-console-dialog-error")
                        .aria_label(error.clone())
                        .test_support()
                        .w_full()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(hsla(WARNING_RED))
                        .child(error),
                );
            }
            panel = panel.child(div().flex_1()).child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(controls::outline_button(
                        "settings-console-dialog-cancel",
                        "取消",
                        72.,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_cancel.update(cx, |this, cx| {
                                this.editor_console_close_dialog(cx);
                            });
                        },
                    ))
                    .child(controls::outline_button(
                        "settings-console-dialog-ok",
                        "确定",
                        72.,
                        ok_enabled,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_ok.update(cx, |this, cx| {
                                this.editor_console_confirm_dialog(cx);
                            });
                        },
                    )),
            );
            let backdrop = div()
                .id("settings-console-dialog-backdrop")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .occlude()
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak_backdrop.update(cx, |this, cx| {
                        this.editor_console_close_dialog(cx);
                    });
                });
            div()
                .id("settings-console-dialog-layer")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .child(backdrop)
                .child(panel)
                .into_any_element()
        });

        let mut page = div()
            .id("settings-console-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(soft_wrap_row)
            .child(history_label)
            .child(history_limit)
            .child(override_checkbox)
            .child(override_text_label)
            .child(cycle_field)
            .child(kb_label)
            .child(encoding_label)
            .child(encoding_combo)
            .child(positive_title)
            .child(positive_box)
            .child(negative_title)
            .child(negative_box);
        if let Some(warning) = cycle_warning {
            page = page.child(warning);
        }
        if let Some(layer) = encoding_layer {
            page = page.child(layer);
        }
        if let Some(dialog) = dialog_overlay {
            page = page.child(dialog);
        }
        page.into_any_element()
    }
}

struct FoldPanelProps {
    panel: FoldPanel,
    title_id: &'static str,
    title_top: f32,
    title_text: &'static str,
    box_id: &'static str,
    box_top: f32,
    toolbar_id: &'static str,
    add_id: &'static str,
    remove_id: &'static str,
    edit_id: &'static str,
    list_id: &'static str,
    scroll_id: &'static str,
    empty_id: &'static str,
    empty_text: &'static str,
    row_prefix: &'static str,
}

fn editor_console_fold_panel(
    state: &EditorConsoleUiState,
    s: &Settings,
    weak: WeakEntity<IdeaSettingsPages>,
    props: FoldPanelProps,
) -> (AnyElement, AnyElement) {
    let (items, selected, scroll) = match props.panel {
        FoldPanel::Positive => (
            &state.positive_patterns,
            state.selected_positive,
            &state.positive_scroll,
        ),
        FoldPanel::Negative => (
            &state.negative_patterns,
            state.selected_negative,
            &state.negative_scroll,
        ),
    };
    let has_selection = selected.is_some_and(|index| index < items.len());
    let disabled_color = hsla(TOOLBAR_DISABLED);

    let add_button = {
        let weak = weak.clone();
        let panel = props.panel;
        icon_button(
            props.add_id,
            "添加",
            1.,
            true,
            s,
            move |_: &ClickEvent, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.editor_console_open_dialog(panel, None, window, cx);
                });
            },
            plus_icon(s.icon),
        )
    };
    let remove_button = {
        let weak = weak.clone();
        let panel = props.panel;
        icon_button(
            props.remove_id,
            "移除",
            27.,
            has_selection,
            s,
            move |_: &ClickEvent, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.editor_console_remove_selected(panel, cx);
                });
            },
            minus_icon(if has_selection {
                s.icon
            } else {
                disabled_color
            }),
        )
    };
    let edit_button = {
        let weak = weak.clone();
        let panel = props.panel;
        icon_button(
            props.edit_id,
            "编辑",
            53.,
            has_selection,
            s,
            move |_: &ClickEvent, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.editor_console_open_edit_dialog(panel, window, cx);
                });
            },
            pencil_icon(if has_selection {
                s.icon
            } else {
                disabled_color
            }),
        )
    };

    let toolbar = div()
        .id(props.toolbar_id)
        .test_support()
        .relative()
        .w_full()
        .h(px(TOOLBAR_HEIGHT))
        .flex_none()
        .border_b_1()
        .border_color(s.border)
        .child(add_button)
        .child(remove_button)
        .child(edit_button);

    let body: AnyElement = if items.is_empty() {
        div()
            .id(props.list_id)
            .test_support()
            .relative()
            .w_full()
            .h(px(LIST_HEIGHT))
            .flex_none()
            .child(
                div()
                    .id(props.empty_id)
                    .aria_label(props.empty_text)
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .right(px(0.))
                    .top(px(EMPTY_TEXT_TOP_INSET))
                    .h(px(EMPTY_TEXT_HEIGHT))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .whitespace_nowrap()
                            .child(props.empty_text),
                    ),
            )
            .into_any_element()
    } else {
        let mut rows = div().flex().flex_col().w_full().pt(px(LIST_TOP_INSET));
        for (index, item) in items.iter().enumerate() {
            let is_selected = selected == Some(index);
            let text = item.clone();
            let weak_row = weak.clone();
            let panel = props.panel;
            rows = rows.child(
                div()
                    .id(SharedString::from(format!("{}-{index}", props.row_prefix)))
                    .aria_label(text.clone())
                    .test_support()
                    .relative()
                    .w_full()
                    .h(px(ROW_HEIGHT))
                    .flex_none()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(s.text)
                    .cursor_pointer()
                    .when(is_selected, |this| this.bg(s.row_selected_bg))
                    .when(!is_selected, |this| {
                        this.hover(|style| style.bg(s.row_hover_bg))
                    })
                    .on_click(move |event: &ClickEvent, window, cx| {
                        let click_count = event.click_count();
                        let _ = weak_row.update(cx, |this, cx| {
                            this.editor_console_row_click(panel, index, click_count, window, cx);
                        });
                    })
                    .child(
                        div()
                            .absolute()
                            .left(px(1.))
                            .right(px(1.))
                            .top(px(0.))
                            .h(px(ROW_HEIGHT))
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(text),
                    ),
            );
        }
        div()
            .id(props.list_id)
            .test_support()
            .relative()
            .w_full()
            .h(px(LIST_HEIGHT))
            .flex_none()
            .overflow_hidden()
            .child(
                div()
                    .id(props.scroll_id)
                    .test_support()
                    .relative()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .child(rows),
            )
            .child(
                keyide_ui::api::kit::component::scroll::Scrollbar::vertical(scroll)
                    .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Always)
                    .styles(|styles| {
                        styles
                            .track(|track| track.bg(Hsla::transparent_black()).width(px(9.)))
                            .thumb(|thumb| {
                                thumb
                                    .bg(s.scrollbar_thumb)
                                    .width(px(7.))
                                    .inset(px(2.))
                                    .radius(px(3.5))
                            })
                            .thumb_hover(|thumb| {
                                thumb
                                    .bg(s.scrollbar_thumb)
                                    .width(px(7.))
                                    .inset(px(2.))
                                    .radius(px(3.5))
                            })
                            .thumb_active(|thumb| {
                                thumb
                                    .bg(s.scrollbar_thumb)
                                    .width(px(7.))
                                    .inset(px(2.))
                                    .radius(px(3.5))
                            })
                    }),
            )
            .into_any_element()
    };

    let title = div()
        .id(props.title_id)
        .aria_label(props.title_text)
        .test_support()
        .absolute()
        .left(px(0.))
        .top(px(props.title_top))
        .w(px(PAGE_WIDTH))
        .h(px(16.))
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(s.text)
        .whitespace_nowrap()
        .child(props.title_text)
        .into_any_element();
    let panel_box = div()
        .id(props.box_id)
        .test_support()
        .absolute()
        .left(px(0.))
        .top(px(props.box_top))
        .w(px(PAGE_WIDTH))
        .h(px(BOX_HEIGHT))
        .border_1()
        .border_color(s.border)
        .bg(s.content_bg)
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(toolbar)
        .child(body)
        .into_any_element();
    (title, panel_box)
}

fn icon_button(
    id: &'static str,
    aria: &'static str,
    left: f32,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    icon: AnyElement,
) -> AnyElement {
    div()
        .id(id)
        .aria_label(aria)
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(0.))
        .size(px(24.))
        .rounded(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(s.row_hover_bg))
                .on_click(on_click)
        })
        .child(icon)
        .into_any_element()
}

fn plus_icon(color: Hsla) -> AnyElement {
    div()
        .relative()
        .size(px(13.))
        .child(
            div()
                .absolute()
                .left(px(6.))
                .top(px(0.))
                .w(px(1.))
                .h(px(13.))
                .bg(color),
        )
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(6.))
                .w(px(13.))
                .h(px(1.))
                .bg(color),
        )
        .into_any_element()
}

fn minus_icon(color: Hsla) -> AnyElement {
    div()
        .relative()
        .size(px(13.))
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(6.))
                .w(px(13.))
                .h(px(1.))
                .bg(color),
        )
        .into_any_element()
}

fn pencil_icon(color: Hsla) -> AnyElement {
    let mut icon = div().relative().size(px(16.));
    for (x, y) in PENCIL_PIXELS {
        icon = icon.child(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .size(px(1.))
                .bg(color),
        );
    }
    icon.into_any_element()
}

fn encoding_menu_item(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let text: SharedString = label.into();
    div()
        .id(id)
        .aria_label(text.clone())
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
        .child(text)
        .into_any_element()
}

fn encoding_separator(id: &'static str, label: &'static str, s: &Settings) -> AnyElement {
    div()
        .id(id)
        .aria_label(label)
        .test_support()
        .h(px(20.))
        .w_full()
        .px(px(8.))
        .flex()
        .items_center()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(s.text_secondary)
        .child(label)
        .into_any_element()
}
