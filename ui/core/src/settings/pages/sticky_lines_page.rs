//! 设置窗口「粘性行」页（`editor.general.sticky-lines`，逐页像素对齐 + 源码真值实现）。
//!
//! 规格来自 `_ref/intellij-community` 的
//! `platform/platform-impl/src/com/intellij/openapi/editor/impl/stickyLines/configurable/`
//! （`StickyLinesConfigurable.kt` / `StickyLinesConfigurableUI.kt` /
//! `StickyLinesProviderConfigurable.kt`）与
//! `platform/ide-core-impl/src/com/intellij/openapi/editor/ex/EditorSettingsExternalizable.java`：
//! - 顶部复选框「滚动时显示粘性行」（`checkbox.show.sticky.lines`，默认勾选）；
//! - 缩进 24px 区（受顶部复选框联动启用/禁用，不隐藏、不清空草稿）：
//!   标签「最大行数:」+ 1..20 整数输入框（`UINumericRange(5, 1, 20)`，默认 5，43×28，无
//!   spinner）；「语言:」+ 3 列语言复选框网格（列优先 `rowCount = (n + 2) / 3`，列间 60px、
//!   行距 29px、checkbox 16×16、标签左缘 +24px）；语言列表为空时按源码隐藏整个语言段；
//! - 底部链接「管理颜色」（`configure.sticky.lines.colors`，不在缩进区、始终启用）：导航到
//!   真实设置页 `editor.colors`（IDEA `Sticky Lines//Background` 颜色项深链未接线）；
//! - 禁用态：`show=false` 时缩进区输入框/语言复选框禁用；但按源码 `DialogPanel.apply`/
//!   `isModified` 未使用 `applyIfEnabled`，禁用块中的草稿仍计入 dirty 并参与 Apply。
//!
//! 语言列表来源（禁假数据）：IDEA 读取 `BreadcrumbsProvider.EP_NAME` 动态 provider 语言；
//! keyide 无该扩展点，改从真实 `LanguageRegistry` 读取并过滤到 `syntax_language.is_some()`
//! 的结构化语言（默认产品为 C / C++ / Markdown / Rust 4 项），按 `naturalCompare` 排序
//! （忽略大小写 + 数字自然序，再按大小写敏感比较）。与参考截图 7 项（HTML/Java/JSON/
//! Markdown/XHTML/XML/YAML）的差异是产品真实语言集合不同，不硬编码参考语言。
//!
//! 持久化（全部 Application scope，owner = `generic::STORAGE_PREFIX`，raw key + schema 校验）：
//! - `idea.settings.editor.sticky-lines.show_sticky_lines`（bool，默认 true）
//! - `idea.settings.editor.sticky-lines.max_lines`（i64，1..=20，默认 5）
//! - `idea.settings.editor.sticky-lines.language_sticky_lines`（JSON object `{lang_id: bool}`，
//!   默认 `{}`；缺失 id 视为 true；显式 true/false 保留，未知语言 id 保留）
//!
//! 校验/Apply 差异（登记而非隐瞒）：IDEA 只在输入期显示校验错误、Apply 时 `bindIntText`
//! 捕获异常忽略非法值；keyide 按 CONVENTIONS §4.4 在页面校验阶段阻断 Apply（保留草稿与
//! 输入文本），成功 Apply 后 `mark_saved` 将非规范数字文本（如 `05`）异步归一化为保存整数。
//! 动态语言刷新未接入 `sync_catalog`（页面 init/discard 时读取注册表快照）。
//!
//! 布局对照 `.scratch/idea-ref/settings/editor.general.sticky-lines.png`（884×692，页面原点
//! (272,85)，页面 596×540，Islands Dark）：复选框 (0,0,16,16)、标签 x=24、最大行数标签
//! (24,29,h28)、输入框 (185,29,43,28)、语言标签 (24,70,h16)、网格 (24,98) 行距 29 列距 60、
//! 3 行参考网格下链接 y=193（2 行实际网格按 `grid_bottom + 21` 为 164；无语言段约 78）。

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use crate::api::settings::ui::controls;
use keyide_platform::language::LanguageRegistry;
use keyide_platform::serde_json::{Map, Value};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.sticky-lines");
const KEY_SHOW_STICKY_LINES: &str = "show_sticky_lines";
const KEY_MAX_LINES: &str = "max_lines";
const KEY_LANGUAGE_STICKY_LINES: &str = "language_sticky_lines";

const DEFAULT_SHOW_STICKY_LINES: bool = true;
const DEFAULT_MAX_LINES: i64 = 5;
const MIN_MAX_LINES: i64 = 1;
const MAX_MAX_LINES: i64 = 20;

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const SHOW_LABEL: &str = "滚动时显示粘性行";
const MAX_LINES_LABEL: &str = "最大行数:";
const LANGUAGES_LABEL: &str = "语言:";
const MANAGE_COLORS_LABEL: &str = "管理颜色";
const MANAGE_COLORS_TARGET_PAGE: &str = "editor.colors";

const MAX_LABEL_LEFT: f32 = 24.;
const MAX_LABEL_TOP: f32 = 29.;
const MAX_LABEL_HEIGHT: f32 = 28.;
const MAX_INPUT_LEFT: f32 = 185.;
const MAX_INPUT_TOP: f32 = 29.;
const MAX_INPUT_WIDTH: f32 = 43.;
const MAX_INPUT_HEIGHT: f32 = 28.;

const LANGUAGES_LABEL_TOP: f32 = 70.;
const LANGUAGES_LABEL_HEIGHT: f32 = 16.;
const LANGUAGES_GRID_LEFT: f32 = 24.;
const LANGUAGES_GRID_TOP: f32 = 98.;
const LANGUAGE_ROW_HEIGHT: f32 = 16.;
const LANGUAGE_ROW_GAP: f32 = 13.;
const LANGUAGE_COLUMN_GAP: f32 = 60.;
const LANGUAGE_CHECKBOX_LABEL_GAP: f32 = 8.;

const MANAGE_COLORS_TOP_EMPTY: f32 = 78.;
const MANAGE_COLORS_GAP_AFTER_GRID: f32 = 21.;

const ERROR_NOT_NUMBER: &str = "请输入数字";
const ERROR_MAX_RANGE: &str = "请输入 1 到 20 的数字";

#[derive(Clone, Debug, PartialEq, Eq)]
struct StickyLanguage {
    id: String,
    name: String,
}

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

fn parse_max_lines(text: &str) -> Option<i64> {
    validate_max_text(text).ok()
}

fn validate_max_text(text: &str) -> Result<i64, &'static str> {
    // 对齐源码 `stringToInt`：对原始文本 `toIntOrNull()`，不做 trim（`" 5"` 视为非整数）。
    match text.parse::<i64>() {
        Ok(lines) if (MIN_MAX_LINES..=MAX_MAX_LINES).contains(&lines) => Ok(lines),
        Ok(_) => Err(ERROR_MAX_RANGE),
        Err(_) => Err(ERROR_NOT_NUMBER),
    }
}

/// IDEA `StringUtil.naturalCompare` 等价规则：忽略大小写 + 数字自然序，忽略大小写相等时
/// 再做大小写敏感比较。
fn natural_compare(left: &str, right: &str) -> Ordering {
    let left_lower: Vec<char> = left.to_lowercase().chars().collect();
    let right_lower: Vec<char> = right.to_lowercase().chars().collect();
    let ordering = natural_compare_chars(&left_lower, &right_lower);
    if ordering == Ordering::Equal {
        left.cmp(right)
    } else {
        ordering
    }
}

fn natural_compare_chars(left: &[char], right: &[char]) -> Ordering {
    let mut left_index = 0;
    let mut right_index = 0;
    while left_index < left.len() && right_index < right.len() {
        if left[left_index].is_ascii_digit() && right[right_index].is_ascii_digit() {
            let left_start = left_index;
            while left_index < left.len() && left[left_index].is_ascii_digit() {
                left_index += 1;
            }
            let right_start = right_index;
            while right_index < right.len() && right[right_index].is_ascii_digit() {
                right_index += 1;
            }
            let left_digits = trim_leading_zeros(&left[left_start..left_index]);
            let right_digits = trim_leading_zeros(&right[right_start..right_index]);
            let ordering = left_digits
                .len()
                .cmp(&right_digits.len())
                .then_with(|| left_digits.cmp(right_digits));
            if ordering != Ordering::Equal {
                return ordering;
            }
        } else {
            let ordering = left[left_index].cmp(&right[right_index]);
            if ordering != Ordering::Equal {
                return ordering;
            }
            left_index += 1;
            right_index += 1;
        }
    }
    (left.len() - left_index).cmp(&(right.len() - right_index))
}

fn trim_leading_zeros(digits: &[char]) -> &[char] {
    let first_non_zero = digits
        .iter()
        .position(|digit| *digit != '0')
        .unwrap_or(digits.len());
    &digits[first_non_zero..]
}

/// 源码 `StickyLinesConfigurableUI.languageCheckboxList` 的列优先网格映射：
/// `rowCount = (n + 2) / 3`，第 j 列取 `sorted[i + rowCount * j]`。
fn layout_columns(count: usize) -> [Vec<usize>; 3] {
    let mut columns = [Vec::new(), Vec::new(), Vec::new()];
    if count == 0 {
        return columns;
    }
    let row_count = count.div_ceil(3);
    for (column_index, column) in columns.iter_mut().enumerate() {
        for row in 0..row_count {
            let index = row + row_count * column_index;
            if index < count {
                column.push(index);
            }
        }
    }
    columns
}

fn manage_colors_top(language_count: usize) -> f32 {
    if language_count == 0 {
        return MANAGE_COLORS_TOP_EMPTY;
    }
    let rows = language_count.div_ceil(3);
    let grid_bottom = LANGUAGES_GRID_TOP
        + rows as f32 * LANGUAGE_ROW_HEIGHT
        + (rows - 1) as f32 * LANGUAGE_ROW_GAP;
    grid_bottom + MANAGE_COLORS_GAP_AFTER_GRID
}

fn load_languages(cx: &App) -> Vec<StickyLanguage> {
    let Some(application) = crate::api::host::host_application(cx) else {
        return Vec::new();
    };
    let Some(registry) = application.services().get::<LanguageRegistry>() else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut languages: Vec<StickyLanguage> = registry
        .descriptors()
        .into_iter()
        .filter(|descriptor| descriptor.syntax_language.is_some())
        .filter(|descriptor| seen.insert(descriptor.id.clone()))
        .map(|descriptor| StickyLanguage {
            id: descriptor.id,
            name: descriptor.name,
        })
        .collect();
    languages.sort_by(|left, right| {
        natural_compare(&left.name, &right.name).then_with(|| left.id.cmp(&right.id))
    });
    languages
}

fn load_bool(settings: Option<&SettingsService>, key: &str, default: bool) -> bool {
    settings
        .and_then(|service| service.get_raw(&storage_key(key)).ok())
        .and_then(|value| value.as_bool())
        .unwrap_or(default)
}

fn load_max_lines(settings: Option<&SettingsService>) -> i64 {
    settings
        .and_then(|service| service.get_raw(&storage_key(KEY_MAX_LINES)).ok())
        .and_then(|value| value.as_i64())
        .filter(|lines| (MIN_MAX_LINES..=MAX_MAX_LINES).contains(lines))
        .unwrap_or(DEFAULT_MAX_LINES)
}

fn load_language_map(settings: Option<&SettingsService>) -> BTreeMap<String, bool> {
    settings
        .and_then(|service| {
            service
                .get_raw(&storage_key(KEY_LANGUAGE_STICKY_LINES))
                .ok()
        })
        .and_then(|value| value.as_object().cloned())
        .and_then(|object| {
            let mut map = BTreeMap::new();
            for (language_id, enabled) in object {
                map.insert(language_id, enabled.as_bool()?);
            }
            Some(map)
        })
        .unwrap_or_default()
}

fn initial_language_drafts(
    languages: &[StickyLanguage],
    baseline_languages: &BTreeMap<String, bool>,
) -> BTreeMap<String, bool> {
    languages
        .iter()
        .map(|language| {
            let enabled = baseline_languages
                .get(&language.id)
                .copied()
                .unwrap_or(true);
            (language.id.clone(), enabled)
        })
        .collect()
}

fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    let owner = super::generic::STORAGE_PREFIX;
    let _ = settings.register_raw(
        storage_key(KEY_SHOW_STICKY_LINES),
        owner,
        SettingScope::Application,
        Value::Bool(DEFAULT_SHOW_STICKY_LINES),
        |value| {
            if value.is_boolean() {
                Ok(())
            } else {
                Err("需要布尔值".to_string())
            }
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_MAX_LINES),
        owner,
        SettingScope::Application,
        Value::from(DEFAULT_MAX_LINES),
        |value| match value.as_i64() {
            Some(lines) if (MIN_MAX_LINES..=MAX_MAX_LINES).contains(&lines) => Ok(()),
            Some(lines) => Err(format!("最大行数必须在 1 到 20 之间: {lines}")),
            None => Err("最大行数需要整数".to_string()),
        },
    );
    let _ = settings.register_raw(
        storage_key(KEY_LANGUAGE_STICKY_LINES),
        owner,
        SettingScope::Application,
        Value::Object(Map::new()),
        |value| {
            let Some(entries) = value.as_object() else {
                return Err("语言粘性行设置需要对象".to_string());
            };
            for (language_id, enabled) in entries {
                if !enabled.is_boolean() {
                    return Err(format!("语言 {language_id} 的粘性行设置需要布尔值"));
                }
            }
            Ok(())
        },
    );
}

fn label_box(
    id: &'static str,
    text: impl Into<SharedString>,
    left: f32,
    top: f32,
    height: f32,
    color: Hsla,
) -> AnyElement {
    let text = text.into();
    div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .absolute()
        .left(px(left))
        .top(px(top))
        .h(px(height))
        .flex()
        .items_center()
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(color)
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

/// 粘性行页草稿状态。
pub(super) struct StickyLinesUiState {
    window: AnyWindowHandle,
    languages: Vec<StickyLanguage>,
    show_sticky_lines: bool,
    baseline_show: bool,
    max_input: Entity<InputState>,
    baseline_max: i64,
    max_text: Rc<RefCell<String>>,
    max_clean_raw: Rc<RefCell<Option<String>>>,
    language_drafts: BTreeMap<String, bool>,
    baseline_languages: BTreeMap<String, bool>,
}

impl StickyLinesUiState {
    pub(super) fn new(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Self {
        register_schema(settings);
        let languages = load_languages(cx);
        let show_sticky_lines =
            load_bool(settings, KEY_SHOW_STICKY_LINES, DEFAULT_SHOW_STICKY_LINES);
        let baseline_max = load_max_lines(settings);
        let max_text = Rc::new(RefCell::new(baseline_max.to_string()));
        let baseline_languages = load_language_map(settings);
        let language_drafts = initial_language_drafts(&languages, &baseline_languages);
        let initial_text = max_text.borrow().clone();
        let max_input = cx
            .new(|cx| InputState::new(window, cx).default_value(SharedString::from(initial_text)));
        Self {
            window: window.window_handle(),
            languages,
            show_sticky_lines,
            baseline_show: show_sticky_lines,
            max_input,
            baseline_max,
            max_text,
            max_clean_raw: Rc::new(RefCell::new(None)),
            language_drafts,
            baseline_languages,
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.max_input.clone()]
    }

    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        if self.show_sticky_lines != self.baseline_show {
            return true;
        }
        let max_text = self.max_input.read(cx).value().to_string();
        *self.max_text.borrow_mut() = max_text.clone();
        let max_dirty = {
            let clean_raw = self.max_clean_raw.borrow();
            max_text != self.baseline_max.to_string()
                && clean_raw.as_deref() != Some(max_text.as_str())
        };
        if max_dirty {
            return true;
        }
        self.languages.iter().any(|language| {
            let current = self
                .language_drafts
                .get(&language.id)
                .copied()
                .unwrap_or(true);
            let baseline = self
                .baseline_languages
                .get(&language.id)
                .copied()
                .unwrap_or(true);
            current != baseline
        })
    }

    pub(super) fn validate(&self, cx: &App) -> Result<(), String> {
        let max_text = self.max_input.read(cx).value().to_string();
        *self.max_text.borrow_mut() = max_text.clone();
        validate_max_text(&max_text)
            .map(|_| ())
            .map_err(|message| message.to_string())
    }

    fn updated_language_map(&self) -> Option<BTreeMap<String, bool>> {
        let mut changed = false;
        let mut map = self.baseline_languages.clone();
        for language in &self.languages {
            let baseline = self
                .baseline_languages
                .get(&language.id)
                .copied()
                .unwrap_or(true);
            let current = self
                .language_drafts
                .get(&language.id)
                .copied()
                .unwrap_or(true);
            if current != baseline {
                map.insert(language.id.clone(), current);
                changed = true;
            }
        }
        changed.then_some(map)
    }

    fn effective_language_map(&self) -> BTreeMap<String, bool> {
        let mut map = self.baseline_languages.clone();
        for language in &self.languages {
            let enabled = self
                .language_drafts
                .get(&language.id)
                .copied()
                .unwrap_or(true);
            map.insert(language.id.clone(), enabled);
        }
        map
    }

    pub(super) fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if self.show_sticky_lines != self.baseline_show {
            updates.push((
                storage_key(KEY_SHOW_STICKY_LINES),
                SettingScope::Application,
                Value::Bool(self.show_sticky_lines),
            ));
        }
        let max_text = self.max_input.read(cx).value().to_string();
        *self.max_text.borrow_mut() = max_text.clone();
        if let Some(lines) = parse_max_lines(&max_text)
            && lines != self.baseline_max
        {
            updates.push((
                storage_key(KEY_MAX_LINES),
                SettingScope::Application,
                Value::from(lines),
            ));
        }
        if let Some(updated) = self.updated_language_map() {
            let mut object = Map::new();
            for (language_id, enabled) in updated {
                object.insert(language_id, Value::Bool(enabled));
            }
            updates.push((
                storage_key(KEY_LANGUAGE_STICKY_LINES),
                SettingScope::Application,
                Value::Object(object),
            ));
        }
        updates
    }

    /// 将非规范数字文本（首尾空白/前导零）在归一化为保存整数前延后同步一次。
    /// Apply 在窗口事件回调中执行，无法直接取得 `&mut Window`，故通过前台任务在下一轮
    /// 事件循环调用 `set_value`；若输入值已变化（用户又编辑）则不覆盖。
    fn schedule_max_sync(&self, canonical: String, expected: String, cx: &App) {
        let input = self.max_input.clone();
        let handle = self.window;
        let pending = Rc::clone(&self.max_clean_raw);
        cx.spawn(async move |cx| {
            let _ = cx.update_window(handle, |_, window, cx| {
                if input.read(cx).value().as_ref() == expected {
                    input.update(cx, |input, cx| input.set_value(canonical, window, cx));
                }
                *pending.borrow_mut() = None;
            });
        })
        .detach();
    }

    pub(super) fn mark_saved(&mut self, cx: &App) {
        self.baseline_show = self.show_sticky_lines;
        let raw_text = self.max_input.read(cx).value().to_string();
        *self.max_text.borrow_mut() = raw_text.clone();
        if let Some(saved) = parse_max_lines(&raw_text) {
            self.baseline_max = saved;
            let canonical = saved.to_string();
            if raw_text != canonical {
                *self.max_clean_raw.borrow_mut() = Some(raw_text.clone());
                self.schedule_max_sync(canonical, raw_text, cx);
            } else {
                *self.max_clean_raw.borrow_mut() = None;
            }
        }
        if let Some(updated) = self.updated_language_map() {
            self.baseline_languages = updated;
        }
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.window = window.window_handle();
        self.languages = load_languages(cx);
        let show_sticky_lines =
            load_bool(settings, KEY_SHOW_STICKY_LINES, DEFAULT_SHOW_STICKY_LINES);
        self.show_sticky_lines = show_sticky_lines;
        self.baseline_show = show_sticky_lines;
        let max_lines = load_max_lines(settings);
        self.baseline_max = max_lines;
        let max_text = max_lines.to_string();
        *self.max_text.borrow_mut() = max_text.clone();
        *self.max_clean_raw.borrow_mut() = None;
        self.baseline_languages = load_language_map(settings);
        self.language_drafts = initial_language_drafts(&self.languages, &self.baseline_languages);
        self.max_input
            .update(cx, |input, cx| input.set_value(max_text, window, cx));
    }
}

pub(super) fn watch_inputs(
    state: &StickyLinesUiState,
    cx: &mut Context<SettingsPagesHost>,
) -> Vec<Subscription> {
    state
        .input_entities()
        .into_iter()
        .map(|input| {
            cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = this.sticky_lines_ui.max_input.read(cx).value().to_string();
                    *this.sticky_lines_ui.max_text.borrow_mut() = text;
                    cx.notify();
                }
            })
        })
        .collect()
}

impl SettingsPagesHost {
    pub(super) fn sticky_lines_init(
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) -> StickyLinesUiState {
        StickyLinesUiState::new(settings, window, cx)
    }

    fn sticky_lines_settings(&self) -> Option<SettingsService> {
        self.project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            })
    }

    pub(super) fn sticky_lines_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.sticky_lines_settings();
        self.sticky_lines_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub(super) fn sticky_lines_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.sticky_lines_ui.build_updates(cx)
    }

    pub(super) fn sticky_lines_mark_saved(&mut self, cx: &App) {
        self.sticky_lines_ui.mark_saved(cx);
    }

    pub(super) fn sticky_lines_dirty(&self, cx: &App) -> bool {
        self.sticky_lines_ui.is_dirty(cx)
    }

    pub(super) fn sticky_lines_validate(&self, cx: &App) -> Result<(), String> {
        self.sticky_lines_ui.validate(cx)
    }

    pub fn sticky_lines_is_dirty(&self, cx: &App) -> bool {
        self.sticky_lines_ui.is_dirty(cx)
    }

    pub fn sticky_lines_input(&self, field: &str) -> Option<Entity<InputState>> {
        match field {
            "max_lines" | "max" => Some(self.sticky_lines_ui.max_input.clone()),
            _ => None,
        }
    }

    pub fn sticky_lines_value(&self, field: &str) -> Option<String> {
        let state = &self.sticky_lines_ui;
        match field {
            "show_sticky_lines" | "show" => Some(state.show_sticky_lines.to_string()),
            "max_lines" | "max" => Some(state.max_text.borrow().clone()),
            "languages" => Some(
                state
                    .languages
                    .iter()
                    .map(|language| language.name.clone())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            "language_ids" => Some(
                state
                    .languages
                    .iter()
                    .map(|language| language.id.clone())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            "language_sticky_lines" => {
                let mut object = Map::new();
                for (language_id, enabled) in state.effective_language_map() {
                    object.insert(language_id, Value::Bool(enabled));
                }
                keyide_platform::serde_json::to_string(&Value::Object(object)).ok()
            }
            other => {
                let key = other.strip_prefix("language:")?;
                let language = state.languages.iter().find(|language| {
                    language.id.eq_ignore_ascii_case(key) || language.name.eq_ignore_ascii_case(key)
                })?;
                let enabled = state
                    .language_drafts
                    .get(&language.id)
                    .copied()
                    .unwrap_or(true);
                Some(enabled.to_string())
            }
        }
    }

    pub fn sticky_lines_languages(&self) -> Vec<String> {
        self.sticky_lines_ui
            .languages
            .iter()
            .map(|language| language.name.clone())
            .collect()
    }

    fn sticky_lines_manage_colors(&mut self, cx: &mut Context<Self>) {
        let view = self.view.clone();
        cx.defer(move |cx| {
            let _ = view.update(cx, |view, cx| {
                view.select_page(MANAGE_COLORS_TARGET_PAGE, true, cx);
            });
        });
    }

    pub(super) fn sticky_lines_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.sticky_lines_ui;
        let show = state.show_sticky_lines;
        let languages = &state.languages;

        // 顶部复选框：始终启用；取消勾选只禁用缩进区，不清空草稿。
        let show_row = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(controls::checkbox_box(
                    "settings-sticky-lines-show",
                    show,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.sticky_lines_ui.show_sticky_lines =
                                !this.sticky_lines_ui.show_sticky_lines;
                            cx.notify();
                        });
                    },
                ))
                .child(
                    div()
                        .id("settings-sticky-lines-show-label")
                        .aria_label(SHOW_LABEL)
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .whitespace_nowrap()
                        .child(SHOW_LABEL),
                )
        };

        // 最大行数标签 + 输入框（缩进 24px；禁用态保留盒子/草稿文本）。
        let max_label = label_box(
            "settings-sticky-lines-max-label",
            MAX_LINES_LABEL,
            MAX_LABEL_LEFT,
            MAX_LABEL_TOP,
            MAX_LABEL_HEIGHT,
            if show { s.text } else { s.text_disabled },
        );
        let max_input = Input::new(&state.max_input)
            .aria_label("最大行数")
            .cleanable(false)
            .focus_bordered(false)
            .disabled(!show)
            .w_full()
            .px(px(8.))
            .bg(if show { s.input_bg } else { s.content_bg })
            .border_color(if show { s.input_border } else { s.menu_border })
            .text_color(if show { s.text } else { s.text_disabled })
            .text_size(px(13.))
            .rounded(px(4.));
        let max_input = crate::api::kit::Styled::h(max_input, px(MAX_INPUT_HEIGHT));
        let max_field = div()
            .id("settings-sticky-lines-max-input")
            .test_support()
            .absolute()
            .left(px(MAX_INPUT_LEFT))
            .top(px(MAX_INPUT_TOP))
            .w(px(MAX_INPUT_WIDTH))
            .h(px(MAX_INPUT_HEIGHT))
            .child(max_input);

        // 语言段：源码 `if (languages.isNotEmpty())`，无语言时整段隐藏。
        let languages_label = if languages.is_empty() {
            None
        } else {
            Some(label_box(
                "settings-sticky-lines-languages-label",
                LANGUAGES_LABEL,
                LANGUAGES_GRID_LEFT,
                LANGUAGES_LABEL_TOP,
                LANGUAGES_LABEL_HEIGHT,
                if show { s.text } else { s.text_disabled },
            ))
        };
        let languages_grid = if languages.is_empty() {
            None
        } else {
            let mut grid = div()
                .id("settings-sticky-lines-languages")
                .test_support()
                .absolute()
                .left(px(LANGUAGES_GRID_LEFT))
                .top(px(LANGUAGES_GRID_TOP))
                .flex()
                .flex_row()
                .gap(px(LANGUAGE_COLUMN_GAP));
            for (column_index, indices) in layout_columns(languages.len()).iter().enumerate() {
                if indices.is_empty() {
                    continue;
                }
                let mut column = div()
                    .id(SharedString::from(format!(
                        "settings-sticky-lines-lang-column-{column_index}"
                    )))
                    .test_support()
                    .flex()
                    .flex_col()
                    .gap(px(LANGUAGE_ROW_GAP));
                for &index in indices {
                    let language = &languages[index];
                    let checked = state
                        .language_drafts
                        .get(&language.id)
                        .copied()
                        .unwrap_or(true);
                    let weak = cx.weak_entity();
                    let language_id = language.id.clone();
                    let checkbox_id =
                        SharedString::from(format!("settings-sticky-lines-lang-{}", language.id));
                    let label_id = SharedString::from(format!(
                        "settings-sticky-lines-lang-{}-label",
                        language.id
                    ));
                    column = column.child(
                        div()
                            .h(px(LANGUAGE_ROW_HEIGHT))
                            .flex()
                            .items_center()
                            .gap(px(LANGUAGE_CHECKBOX_LABEL_GAP))
                            .child(controls::checkbox_box(
                                checkbox_id,
                                checked,
                                show,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    let language_id = language_id.clone();
                                    let _ = weak.update(cx, |this, cx| {
                                        let state = &mut this.sticky_lines_ui;
                                        let current = state
                                            .language_drafts
                                            .get(&language_id)
                                            .copied()
                                            .unwrap_or(true);
                                        state.language_drafts.insert(language_id, !current);
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(
                                div()
                                    .id(label_id)
                                    .aria_label(language.name.clone())
                                    .test_support()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .text_color(if show { s.text } else { s.text_disabled })
                                    .whitespace_nowrap()
                                    .child(language.name.clone()),
                            ),
                    );
                }
                grid = grid.child(column);
            }
            Some(grid)
        };

        // 「管理颜色」链接：不在缩进区，始终启用；导航到真实 `editor.colors` 页。
        let manage_colors = {
            let weak = cx.weak_entity();
            div()
                .id("settings-sticky-lines-manage-colors")
                .aria_label(MANAGE_COLORS_LABEL)
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(manage_colors_top(languages.len())))
                .h(px(16.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.link)
                .hover(|style| style.text_color(s.link_hover))
                .whitespace_nowrap()
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.sticky_lines_manage_colors(cx);
                    });
                })
                .child(MANAGE_COLORS_LABEL)
        };

        let mut page = div()
            .id("settings-sticky-lines-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(show_row)
            .child(max_label)
            .child(max_field);
        if let Some(label) = languages_label {
            page = page.child(label);
        }
        if let Some(grid) = languages_grid {
            page = page.child(grid);
        }
        page = page.child(manage_colors);
        page.into_any_element()
    }
}
