//! 设置窗口「确认 / Confirmation」页（`vcs.confirmation`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`VcsGeneralSettingsConfigurable.kt`、
//! `VcsGeneralEditorOptionsExtension.kt`、`OptionsAndConfirmations.java`、
//! `VcsConfiguration.java`、`VcsContentAnnotationSettings.java`、
//! `ReadonlyStatusHandlerImpl.java`、`VcsApplicationSettings.java` 与
//! `.scratch/specs/vcs-confirmation.md`；几何对照 `.scratch/idea-ref/settings/vcs.confirmation.png`
//! （884×692 真实参考，内容宽 582、首屏纵向滚动）。
//!
//! 持久化（raw key + schema 校验，前缀 `idea.settings.vcs.confirmation`）：
//! - Project（对应 IDEA workspace.xml）：`add_confirmation` / `remove_confirmation`（三态枚举，
//!   默认 ask）、`add_external_files_silently`（false）、`options_before`（仅持久化 false 项的
//!   JSON object，默认 {}，缺省 true）、`readonly_show_dialog`（true）、
//!   `check_locally_changed_conflicts_in_background`（false）、`changed_on_server_interval`
//!   （60，5..=28800 step 5）、`show_changed_in_last`（false）、`changed_in_last_days`
//!   （31，1..=31）、`show_dirty_recursively`（false）、`show_patch_in_explorer`
//!   （ask/no/yes）、`reload_context`（true）、`limit_history`（true）、
//!   `maximum_history_rows`（1000，10..=1_000_000 step 10）；
//! - Application（对应 IDEA vcs.xml / git.xml）：`show_drop_commit_dialog`（true）、
//!   `show_lst_gutter_markers` / `show_lst_error_stripe_markers` / `show_whitespaces_in_lst`
//!   （均 true）。
//!
//! 真实数据源：`Show options before` 只显示由已启用 `VcsProvider::settings_support()` 声明的
//! 标准选项（当前 Git 仅 `Update`，文案「更新」，tooltip「适用于 Git」）；Git drop commits
//! 行仅在 Git 插件启用且 provider 已注册时显示；无 provider 时不伪造选项。只读解锁行按参考
//! 环境（非真实工程）恒显示；keyide 尚未建模 `editFileProvider`，因此不显示适用 VCS 注释。
//!
//! 运行时未接线（仅真实控件/持久化）：无 VCS 确认弹窗、只读解锁流程、服务器冲突后台检查、
//! 最近更改内容标注、目录递归 dirty 高亮、补丁创建后资源管理器揭示、历史行数限制、Git drop
//! commits 确认与 Line Status Tracker gutter 刷新；全部值写入设置服务供后续消费端读取。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use keyide_platform::application::Application;
use keyide_platform::serde_json::{Map, Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_platform::vcs::{VCS_STANDARD_OPTIONS, providers};
use keyide_ui::design::Settings;
use keyide_ui::kit::component::Icon;
use keyide_ui::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::kit::prelude::FluentBuilder as _;
use keyide_ui::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, TextAlign, WeakEntity, Window, div, px,
};
use keyide_ui::settings::ui::controls;

use super::IdeaSettingsPages;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets;

const PAGE_ID: &str = "vcs.confirmation";
const PREFIX: &str = "idea.settings.vcs.confirmation";
const PAGE_WIDTH: f32 = 582.;
/// 参考首屏可见到 y640（含滚动条下方 Gutter 组），页面自然高度约 720。
const PAGE_HEIGHT: f32 = 720.;

const KEY_ADD: &str = "add_confirmation";
const KEY_REMOVE: &str = "remove_confirmation";
const KEY_ADD_EXTERNAL: &str = "add_external_files_silently";
const KEY_OPTIONS: &str = "options_before";
const KEY_READONLY: &str = "readonly_show_dialog";
const KEY_CONFLICTS: &str = "check_locally_changed_conflicts_in_background";
const KEY_INTERVAL: &str = "changed_on_server_interval";
const KEY_CHANGED_LAST: &str = "show_changed_in_last";
const KEY_DAYS: &str = "changed_in_last_days";
const KEY_DIRTY: &str = "show_dirty_recursively";
const KEY_PATCH: &str = "show_patch_in_explorer";
const KEY_RELOAD: &str = "reload_context";
const KEY_LIMIT_HISTORY: &str = "limit_history";
const KEY_MAX_ROWS: &str = "maximum_history_rows";
const KEY_DROP_COMMIT: &str = "show_drop_commit_dialog";
const KEY_LST_GUTTER: &str = "show_lst_gutter_markers";
const KEY_LST_ERROR: &str = "show_lst_error_stripe_markers";
const KEY_LST_WS: &str = "show_whitespaces_in_lst";

const CONFIRM_VALUES: &[&str] = &["ask", "do_nothing_silently", "do_action_silently"];
const PATCH_VALUES: &[&str] = &["ask", "no", "yes"];

const CHEVRON_8_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 1L4 4L7 1" stroke="#000000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
/// 启用 spinner 三角（Islands Dark 实测 `#9A9DA1`）。
const SPINNER_ARROW_ENABLED: u32 = 0x9A_9D_A1;
/// 禁用 spinner 三角（实测 `#585858`，区别于 text_disabled）。
const SPINNER_ARROW_DISABLED: u32 = 0x58_58_58;
/// 下拉 chevron（实测 `#9FA3AA`，比 text_secondary 亮）。
const COMBO_CHEVRON: u32 = 0x9F_A3_AA;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpinnerKey {
    Interval,
    Days,
    Rows,
}

impl SpinnerKey {
    fn field(self) -> &'static str {
        match self {
            Self::Interval => KEY_INTERVAL,
            Self::Days => KEY_DAYS,
            Self::Rows => KEY_MAX_ROWS,
        }
    }

    fn bounds(self) -> (i64, i64, i64) {
        match self {
            Self::Interval => (5, 28_800, 5),
            Self::Days => (1, 31, 1),
            Self::Rows => (10, 1_000_000, 10),
        }
    }

    fn error(self) -> &'static str {
        match self {
            Self::Interval => "检查与服务器冲突的时间间隔必须是 5 到 28800 之间的整数",
            Self::Days => "最近更改高亮天数必须是 1 到 31 之间的整数",
            Self::Rows => "历史记录最大行数必须是 10 到 1000000 之间的整数",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Interval => "分钟",
            Self::Days => "天",
            Self::Rows => "行",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComboKind {
    Add,
    Remove,
    Patch,
}

impl ComboKind {
    fn id(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Remove => "remove",
            Self::Patch => "patch",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Add => KEY_ADD,
            Self::Remove => KEY_REMOVE,
            Self::Patch => KEY_PATCH,
        }
    }

    fn values(self) -> &'static [&'static str] {
        match self {
            Self::Add | Self::Remove => CONFIRM_VALUES,
            Self::Patch => PATCH_VALUES,
        }
    }

    fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Add => &["询问", "不添加", "无提示添加"],
            Self::Remove => &["询问", "不移除", "无提示移除"],
            Self::Patch => &["询问", "不执行任何操作", "在 资源管理器 中显示"],
        }
    }

    fn geometry(self) -> (f32, f32, f32) {
        match self {
            Self::Add => (172., 29., 113.),
            Self::Remove => (172., 69., 136.),
            Self::Patch => (146., 435., 141.),
        }
    }

    fn label_for(self, value: &str) -> &'static str {
        self.values()
            .iter()
            .position(|candidate| *candidate == value)
            .and_then(|index| self.labels().get(index).copied())
            .unwrap_or("询问")
    }
}

fn validate_range(value: &Value, min: i64, max: i64) -> Result<(), String> {
    match value.as_i64() {
        Some(number) if (min..=max).contains(&number) => Ok(()),
        Some(number) => Err(format!("取值 {number} 超出范围 {min}..={max}")),
        None => Err("需要整数".to_string()),
    }
}

fn validate_options(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("需要对象".to_string());
    };
    for (key, item) in object {
        if key.trim().is_empty() {
            return Err("选项 id 不能为空".to_string());
        }
        if !item.is_boolean() {
            return Err(format!("选项 {key} 需要布尔值"));
        }
    }
    Ok(())
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .choice(KEY_ADD, SettingScope::Project, "ask", CONFIRM_VALUES)
        .choice(KEY_REMOVE, SettingScope::Project, "ask", CONFIRM_VALUES)
        .bool(KEY_ADD_EXTERNAL, SettingScope::Project, false)
        .value(
            KEY_OPTIONS,
            SettingScope::Project,
            json!({}),
            validate_options,
        )
        .bool(KEY_READONLY, SettingScope::Project, true)
        .bool(KEY_CONFLICTS, SettingScope::Project, false)
        .value(
            KEY_INTERVAL,
            SettingScope::Project,
            json!(60),
            move |value| validate_range(value, 5, 28_800),
        )
        .bool(KEY_CHANGED_LAST, SettingScope::Project, false)
        .value(KEY_DAYS, SettingScope::Project, json!(31), move |value| {
            validate_range(value, 1, 31)
        })
        .bool(KEY_DIRTY, SettingScope::Project, false)
        .choice(KEY_PATCH, SettingScope::Project, "ask", PATCH_VALUES)
        .bool(KEY_RELOAD, SettingScope::Project, true)
        .bool(KEY_LIMIT_HISTORY, SettingScope::Project, true)
        .value(
            KEY_MAX_ROWS,
            SettingScope::Project,
            json!(1000),
            move |value| validate_range(value, 10, 1_000_000),
        )
        .bool(KEY_DROP_COMMIT, SettingScope::Application, true)
        .bool(KEY_LST_GUTTER, SettingScope::Application, true)
        .bool(KEY_LST_ERROR, SettingScope::Application, true)
        .bool(KEY_LST_WS, SettingScope::Application, true)
}

fn canonical_options(value: Option<&Value>) -> BTreeMap<String, bool> {
    let mut options = BTreeMap::new();
    if let Some(object) = value.and_then(Value::as_object) {
        for (key, item) in object {
            if !key.trim().is_empty() && item.as_bool() == Some(false) {
                options.insert(key.clone(), false);
            }
        }
    }
    options
}

fn options_value(options: &BTreeMap<String, bool>) -> Value {
    let mut object = Map::new();
    for key in options.keys() {
        object.insert(key.clone(), Value::Bool(false));
    }
    Value::Object(object)
}

fn parse_spinner(key: SpinnerKey, text: &str) -> Result<i64, String> {
    let parsed: i64 = text.trim().parse().map_err(|_| key.error().to_string())?;
    let (min, max, _) = key.bounds();
    if parsed < min || parsed > max {
        return Err(key.error().to_string());
    }
    Ok(parsed)
}

#[derive(Clone)]
struct ConfirmationState {
    values: BTreeMap<String, Value>,
    baseline: BTreeMap<String, Value>,
    open_combo: Option<ComboKind>,
    interval_text: String,
    days_text: String,
    rows_text: String,
}

impl ConfirmationState {
    fn from_loaded(mut loaded: BTreeMap<String, Value>) -> Self {
        let options = canonical_options(loaded.get(KEY_OPTIONS));
        loaded.insert(KEY_OPTIONS.to_string(), options_value(&options));
        let mut state = Self {
            baseline: loaded.clone(),
            values: loaded,
            open_combo: None,
            interval_text: String::new(),
            days_text: String::new(),
            rows_text: String::new(),
        };
        state.reset_spinner_texts();
        state
    }

    fn reset_spinner_texts(&mut self) {
        self.interval_text = self.int_value(KEY_INTERVAL).to_string();
        self.days_text = self.int_value(KEY_DAYS).to_string();
        self.rows_text = self.int_value(KEY_MAX_ROWS).to_string();
    }

    fn bool_value(&self, key: &str) -> bool {
        self.values
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn int_value(&self, key: &str) -> i64 {
        self.values
            .get(key)
            .and_then(Value::as_i64)
            .unwrap_or_default()
    }

    fn str_value(&self, key: &str) -> &str {
        self.values
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("ask")
    }

    fn set_bool(&mut self, key: &str, value: bool) {
        self.values.insert(key.to_string(), Value::Bool(value));
    }

    fn false_options(&self) -> BTreeMap<String, bool> {
        canonical_options(self.values.get(KEY_OPTIONS))
    }

    fn option_checked(&self, id: &str) -> bool {
        !self.false_options().contains_key(id)
    }

    fn toggle_option(&mut self, id: &str) {
        let mut options = self.false_options();
        if options.remove(id).is_none() {
            options.insert(id.to_string(), false);
        }
        self.values
            .insert(KEY_OPTIONS.to_string(), options_value(&options));
    }

    fn select_combo(&mut self, kind: ComboKind, value: String) {
        self.values
            .insert(kind.key().to_string(), Value::String(value));
        self.open_combo = None;
    }

    fn spinner_text(&self, key: SpinnerKey) -> &str {
        match key {
            SpinnerKey::Interval => &self.interval_text,
            SpinnerKey::Days => &self.days_text,
            SpinnerKey::Rows => &self.rows_text,
        }
    }

    fn set_spinner_text(&mut self, key: SpinnerKey, text: String) {
        let parsed = parse_spinner(key, &text).ok();
        match key {
            SpinnerKey::Interval => self.interval_text = text,
            SpinnerKey::Days => self.days_text = text,
            SpinnerKey::Rows => self.rows_text = text,
        }
        if let Some(value) = parsed {
            self.values
                .insert(key.field().to_string(), Value::from(value));
        }
    }

    fn set_spinner_value(&mut self, key: SpinnerKey, value: i64) {
        self.set_spinner_text(key, value.to_string());
    }

    fn current_values(&self) -> BTreeMap<String, Value> {
        let mut values = self.values.clone();
        for key in [SpinnerKey::Interval, SpinnerKey::Days, SpinnerKey::Rows] {
            if let Ok(value) = parse_spinner(key, self.spinner_text(key)) {
                values.insert(key.field().to_string(), Value::from(value));
            }
        }
        values
    }

    fn has_invalid_spinner(&self) -> bool {
        [SpinnerKey::Interval, SpinnerKey::Days, SpinnerKey::Rows]
            .into_iter()
            .any(|key| parse_spinner(key, self.spinner_text(key)).is_err())
    }

    fn is_dirty(&self) -> bool {
        self.values != self.baseline || self.has_invalid_spinner()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StandardOptionView {
    id: &'static str,
    label: &'static str,
    tooltip: String,
}

fn standard_option_label(id: &'static str) -> &'static str {
    match id {
        "Add" => "添加",
        "Remove" => "移除",
        "Checkout" => "签出",
        "Update" => "更新",
        "Status" => "状态",
        "Edit" => "编辑",
        other => other,
    }
}

fn visible_standard_options(application: Option<&Application>) -> Vec<StandardOptionView> {
    let Some(application) = application else {
        return Vec::new();
    };
    let active_providers: Vec<_> = providers(application)
        .into_iter()
        .filter(|provider| application.is_plugin_enabled(provider.id()).unwrap_or(true))
        .collect();
    let mut views = Vec::new();
    for id in VCS_STANDARD_OPTIONS {
        let mut applicable: Vec<String> = Vec::new();
        for provider in &active_providers {
            let support = provider.settings_support();
            if support.standard_options.contains(id)
                && !support.display_name.is_empty()
                && !applicable.iter().any(|name| name == support.display_name)
            {
                applicable.push(support.display_name.to_string());
            }
        }
        if !applicable.is_empty() {
            views.push(StandardOptionView {
                id,
                label: standard_option_label(id),
                tooltip: format!("适用于 {}", applicable.join(" 和 ")),
            });
        }
    }
    views
}

fn git_extension_visible(application: Option<&Application>) -> bool {
    let Some(application) = application else {
        return false;
    };
    if !application.is_plugin_enabled("git").unwrap_or(true) {
        return false;
    }
    providers(application)
        .iter()
        .any(|provider| provider.id() == "git")
}

struct SpinnerInputs {
    interval: Entity<InputState>,
    days: Entity<InputState>,
    rows: Entity<InputState>,
}

impl SpinnerInputs {
    fn get(&self, key: SpinnerKey) -> &Entity<InputState> {
        match key {
            SpinnerKey::Interval => &self.interval,
            SpinnerKey::Days => &self.days,
            SpinnerKey::Rows => &self.rows,
        }
    }

    fn entities(&self) -> Vec<Entity<InputState>> {
        vec![self.interval.clone(), self.days.clone(), self.rows.clone()]
    }
}

struct VcsConfirmationModule {
    state: Rc<RefCell<ConfirmationState>>,
    inputs: SpinnerInputs,
    settings: Option<SettingsService>,
    application: Option<Application>,
    register_error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl VcsConfirmationModule {
    fn sync_inputs(&self, cx: &App) {
        let mut state = self.state.borrow_mut();
        for key in [SpinnerKey::Interval, SpinnerKey::Days, SpinnerKey::Rows] {
            let text = self.inputs.get(key).read(cx).value().to_string();
            let changed = state.spinner_text(key) != text;
            if changed {
                state.set_spinner_text(key, text);
            }
        }
    }
}

fn toggle_bool_handler(
    state: &Rc<RefCell<ConfirmationState>>,
    weak: &WeakEntity<IdeaSettingsPages>,
    key: &'static str,
    enabled: bool,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let state = Rc::clone(state);
    let weak = weak.clone();
    move |_: &ClickEvent, _, cx| {
        if !enabled {
            return;
        }
        let mut state = state.borrow_mut();
        let current = state.bool_value(key);
        state.set_bool(key, !current);
        let _ = weak.update(cx, |_, cx| cx.notify());
    }
}

fn toggle_option_handler(
    state: &Rc<RefCell<ConfirmationState>>,
    weak: &WeakEntity<IdeaSettingsPages>,
    id: &'static str,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let state = Rc::clone(state);
    let weak = weak.clone();
    move |_: &ClickEvent, _, cx| {
        state.borrow_mut().toggle_option(id);
        let _ = weak.update(cx, |_, cx| cx.notify());
    }
}

fn spinner_step_handler(
    state: Rc<RefCell<ConfirmationState>>,
    weak: WeakEntity<IdeaSettingsPages>,
    input: Entity<InputState>,
    key: SpinnerKey,
    delta: i64,
) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        let next = {
            let mut state = state.borrow_mut();
            let (min, max, step) = key.bounds();
            let current = parse_spinner(key, state.spinner_text(key))
                .unwrap_or_else(|_| state.int_value(key.field()));
            let next = (current + delta * step).clamp(min, max);
            state.set_spinner_value(key, next);
            next
        };
        input.update(cx, |input, cx| {
            input.set_value(next.to_string(), window, cx);
        });
        let _ = weak.update(cx, |_, cx| cx.notify());
    }
}

fn vcs_combo(
    id: &str,
    label: &str,
    x: f32,
    y: f32,
    width: f32,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label: SharedString = SharedString::from(label.to_string());
    div()
        .id(SharedString::from(id.to_string()))
        .test_support()
        .aria_label(label.clone())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(28.))
        .rounded(px(4.))
        .border_1()
        .border_color(s.input_border)
        .bg(s.menu_bg)
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .absolute()
                .left(px(9.))
                .top(px(0.))
                .h(px(28.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(s.text)
                .whitespace_nowrap()
                .child(label),
        )
        .child(
            div()
                .absolute()
                .left(px(width - 18.))
                .top(px(11.))
                .w(px(8.))
                .h(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::default()
                        .data(CHEVRON_8_SVG)
                        .size(px(8.))
                        .text_color(widgets::hsla(COMBO_CHEVRON)),
                ),
        )
        .into_any_element()
}

fn comment_block(id: &str, text: &str, x: f32, y: f32, w: f32, h: f32, s: &Settings) -> AnyElement {
    let text: SharedString = SharedString::from(text.to_string());
    div()
        .id(SharedString::from(id.to_string()))
        .test_support()
        .aria_label(text.clone())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .text_size(px(12.))
        .line_height(px(15.))
        .text_color(s.text_secondary)
        .whitespace_normal()
        .child(text)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn spinner_control(
    id_prefix: &str,
    key: SpinnerKey,
    input: &Entity<InputState>,
    x: f32,
    y: f32,
    width: f32,
    enabled: bool,
    s: &Settings,
    state: &Rc<RefCell<ConfirmationState>>,
    weak: &WeakEntity<IdeaSettingsPages>,
) -> AnyElement {
    let border = if enabled {
        s.input_border
    } else {
        s.menu_border
    };
    let arrow = if enabled {
        widgets::hsla(SPINNER_ARROW_ENABLED)
    } else {
        widgets::hsla(SPINNER_ARROW_DISABLED)
    };
    let on_up = spinner_step_handler(Rc::clone(state), weak.clone(), input.clone(), key, 1);
    let on_down = spinner_step_handler(Rc::clone(state), weak.clone(), input.clone(), key, -1);

    let input_el = Input::new(input)
        .aria_label(key.field())
        .cleanable(false)
        .focus_bordered(false)
        .disabled(!enabled)
        .border_0()
        .w(px(width - 28.))
        .bg(keyide_ui::kit::Hsla::transparent_black())
        .text_color(if enabled { s.text } else { s.text_disabled })
        .text_size(px(13.))
        .text_align(TextAlign::Right);
    let input_el = keyide_ui::kit::Styled::h(input_el, px(26.));

    let up_button = div()
        .id(SharedString::from(format!("{id_prefix}-up")))
        .aria_label("增加")
        .test_support()
        .h(px(13.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |this| {
            this.cursor_pointer()
                .on_click(move |_: &ClickEvent, window, cx| on_up(window, cx))
        })
        .child(
            div()
                .mt(px(6.))
                .child(controls::spinner_triangle(true, arrow)),
        );
    let down_button = div()
        .id(SharedString::from(format!("{id_prefix}-down")))
        .aria_label("减少")
        .test_support()
        .h(px(13.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |this| {
            this.cursor_pointer()
                .on_click(move |_: &ClickEvent, window, cx| on_down(window, cx))
        })
        .child(
            div()
                .mb(px(4.))
                .child(controls::spinner_triangle(false, arrow)),
        );

    div()
        .id(SharedString::from(id_prefix.to_string()))
        .test_support()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(28.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(border)
        .child(input_el)
        .child(div().w(px(1.)).h(px(26.)).flex_none().bg(border))
        .child(
            div()
                .w(px(27.))
                .h(px(26.))
                .flex_none()
                .flex()
                .flex_col()
                .child(up_button)
                .child(down_button),
        )
        .into_any_element()
}

impl SettingsPageModule for VcsConfirmationModule {
    fn page_id(&self) -> &'static str {
        PAGE_ID
    }

    fn factory_key(&self) -> &'static str {
        PAGE_ID
    }

    fn key_prefix(&self) -> &'static str {
        PREFIX
    }

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.inputs.entities()
    }

    fn is_dirty(&self, _cx: &App) -> bool {
        self.state.borrow().is_dirty()
    }

    fn validate(&self, _cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        let state = self.state.borrow();
        let values = state.current_values();
        keys().validate_all(&values)?;
        for key in [SpinnerKey::Interval, SpinnerKey::Days, SpinnerKey::Rows] {
            parse_spinner(key, state.spinner_text(key))?;
        }
        Ok(())
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        let state = self.state.borrow();
        let current = state.current_values();
        keys().build_updates(&current, &state.baseline)
    }

    fn mark_saved(&mut self, _cx: &App) {
        let mut state = self.state.borrow_mut();
        let current = state.current_values();
        state.values = current.clone();
        state.baseline = current;
        state.open_combo = None;
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<IdeaSettingsPages>) {
        let next = ConfirmationState::from_loaded(keys().load_all(self.settings.as_ref()));
        let (interval, days, rows) = (
            next.interval_text.clone(),
            next.days_text.clone(),
            next.rows_text.clone(),
        );
        *self.state.borrow_mut() = next;
        self.inputs.interval.update(cx, |input, cx| {
            input.set_value(interval, window, cx);
        });
        self.inputs
            .days
            .update(cx, |input, cx| input.set_value(days, window, cx));
        self.inputs.rows.update(cx, |input, cx| {
            input.set_value(rows, window, cx);
        });
        cx.notify();
    }

    #[allow(clippy::vec_init_then_push)]
    fn render(&self, s: &Settings, cx: &mut Context<IdeaSettingsPages>) -> AnyElement {
        self.sync_inputs(cx);
        let state = Rc::clone(&self.state);
        let weak = cx.weak_entity();
        let snapshot = state.borrow().clone();
        let visible_options = visible_standard_options(self.application.as_ref());
        let git_visible = git_extension_visible(self.application.as_ref());
        let add_external_enabled = snapshot.str_value(KEY_ADD) == "do_action_silently";
        let conflicts_enabled = snapshot.bool_value(KEY_CONFLICTS);
        let changed_enabled = snapshot.bool_value(KEY_CHANGED_LAST);
        let limit_enabled = snapshot.bool_value(KEY_LIMIT_HISTORY);
        let gutter_enabled = snapshot.bool_value(KEY_LST_GUTTER);

        let mut page = div()
            .id("settings-vcs-confirmation-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT));

        // Confirmation 组。
        page = page
            .child(widgets::group_title(
                "settings-vcs-confirmation-confirmation-title",
                "确认",
                7.,
                0.,
                s,
            ))
            .child(widgets::separator_line(
                "settings-vcs-confirmation-confirmation-line",
                88.,
                9.,
                494.,
                s,
            ))
            .child(widgets::label_box(
                "settings-vcs-confirmation-when-created-label",
                "当文件被创建时:",
                31.,
                35.,
                140.,
                16.,
                s,
                s.text,
                13.,
            ));

        {
            let click_state = Rc::clone(&state);
            let click_weak = weak.clone();
            page = page.child(vcs_combo(
                "settings-vcs-confirmation-add-combo",
                ComboKind::Add.label_for(snapshot.str_value(KEY_ADD)),
                172.,
                29.,
                113.,
                s,
                move |_: &ClickEvent, _, cx| {
                    let mut state = click_state.borrow_mut();
                    state.open_combo = if state.open_combo == Some(ComboKind::Add) {
                        None
                    } else {
                        Some(ComboKind::Add)
                    };
                    let _ = click_weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }
        page = page.child(widgets::checkbox_row(
            "settings-vcs-confirmation-add-external",
            "应用于在 IntelliJ IDEA 外部创建的文件",
            301.,
            35.,
            snapshot.bool_value(KEY_ADD_EXTERNAL),
            add_external_enabled,
            s,
            toggle_bool_handler(&state, &weak, KEY_ADD_EXTERNAL, add_external_enabled),
        ));

        // Row 2: 删除确认。
        page = page.child(widgets::label_box(
            "settings-vcs-confirmation-when-deleted-label",
            "当文件被删除时:",
            31.,
            75.,
            140.,
            16.,
            s,
            s.text,
            13.,
        ));
        {
            let click_state = Rc::clone(&state);
            let click_weak = weak.clone();
            page = page.child(vcs_combo(
                "settings-vcs-confirmation-remove-combo",
                ComboKind::Remove.label_for(snapshot.str_value(KEY_REMOVE)),
                172.,
                69.,
                136.,
                s,
                move |_: &ClickEvent, _, cx| {
                    let mut state = click_state.borrow_mut();
                    state.open_combo = if state.open_combo == Some(ComboKind::Remove) {
                        None
                    } else {
                        Some(ComboKind::Remove)
                    };
                    let _ = click_weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }

        // Row 3: Show options before（只渲染真实 provider 支持的标准选项）。
        page = page.child(widgets::label_box(
            "settings-vcs-confirmation-show-options-label",
            "进行以下操作之前显示选项:",
            31.,
            109.,
            172.,
            16.,
            s,
            s.text,
            13.,
        ));
        for option in &visible_options {
            // 中文标签 13 字宽约 169px，参考英文版 checkbox 在 rel x172 会遮挡标签；
            // 中文 UI 将首个选项起点右移到 rel x208（英文几何仍由标签/其余行保持）。
            page = page.child(widgets::checkbox_row(
                SharedString::from(format!("settings-vcs-confirmation-option-{}", option.id)),
                option.label,
                208.,
                109.,
                snapshot.option_checked(option.id),
                true,
                s,
                toggle_option_handler(&state, &weak, option.id),
            ));
        }

        // Row 4: 只读解锁确认。
        page = page.child(widgets::checkbox_row(
            "settings-vcs-confirmation-readonly",
            "如果尝试编辑只读文件，则要求将其解锁",
            31.,
            138.,
            snapshot.bool_value(KEY_READONLY),
            true,
            s,
            toggle_bool_handler(&state, &weak, KEY_READONLY, true),
        ));

        // Row 5: Git 扩展 drop commits 确认。
        if git_visible {
            page = page
                .child(widgets::checkbox_row(
                    "settings-vcs-confirmation-drop-commit",
                    "要求确认删除提交",
                    31.,
                    167.,
                    snapshot.bool_value(KEY_DROP_COMMIT),
                    true,
                    s,
                    toggle_bool_handler(&state, &weak, KEY_DROP_COMMIT, true),
                ))
                .child(comment_block(
                    "settings-vcs-confirmation-drop-comment",
                    "适用于 Git",
                    55.,
                    190.,
                    200.,
                    15.,
                    s,
                ));
        }

        // Changes 组。
        page = page
            .child(widgets::group_title(
                "settings-vcs-confirmation-changes-title",
                "更改",
                7.,
                239.,
                s,
            ))
            .child(widgets::separator_line(
                "settings-vcs-confirmation-changes-line",
                63.,
                248.,
                519.,
                s,
            ))
            .child(widgets::checkbox_row(
                "settings-vcs-confirmation-conflicts",
                "检查与服务器冲突的时间间隔",
                31.,
                273.,
                conflicts_enabled,
                true,
                s,
                toggle_bool_handler(&state, &weak, KEY_CONFLICTS, true),
            ))
            .child(spinner_control(
                "settings-vcs-confirmation-interval-spinner",
                SpinnerKey::Interval,
                &self.inputs.interval,
                292.,
                268.,
                93.,
                conflicts_enabled,
                s,
                &state,
                &weak,
            ))
            .child(widgets::label_box(
                "settings-vcs-confirmation-minutes-label",
                SpinnerKey::Interval.unit(),
                391.,
                274.,
                60.,
                16.,
                s,
                s.text,
                13.,
            ))
            .child(widgets::checkbox_row(
                "settings-vcs-confirmation-changed-last",
                "高亮显示以下时间内更改的文件:",
                31.,
                313.,
                changed_enabled,
                true,
                s,
                toggle_bool_handler(&state, &weak, KEY_CHANGED_LAST, true),
            ))
            .child(spinner_control(
                "settings-vcs-confirmation-days-spinner",
                SpinnerKey::Days,
                &self.inputs.days,
                254.,
                308.,
                82.,
                changed_enabled,
                s,
                &state,
                &weak,
            ))
            .child(widgets::label_box(
                "settings-vcs-confirmation-days-label",
                SpinnerKey::Days.unit(),
                342.,
                314.,
                40.,
                16.,
                s,
                s.text,
                13.,
            ))
            .child(comment_block(
                "settings-vcs-confirmation-changed-comment",
                "修改的文件将在外部堆栈跟踪和调试时高亮显示。",
                55.,
                342.,
                380.,
                30.,
                s,
            ))
            .child(widgets::checkbox_row(
                "settings-vcs-confirmation-dirty-recursively",
                "在项目树中高亮显示包含已修改文件的目录",
                31.,
                386.,
                snapshot.bool_value(KEY_DIRTY),
                true,
                s,
                toggle_bool_handler(&state, &weak, KEY_DIRTY, true),
            ));

        // 组外三行。
        page = page.child(widgets::label_box(
            "settings-vcs-confirmation-patch-label",
            "创建补丁时:",
            7.,
            441.,
            140.,
            16.,
            s,
            s.text,
            13.,
        ));
        {
            let click_state = Rc::clone(&state);
            let click_weak = weak.clone();
            page = page.child(vcs_combo(
                "settings-vcs-confirmation-patch-combo",
                ComboKind::Patch.label_for(snapshot.str_value(KEY_PATCH)),
                146.,
                435.,
                141.,
                s,
                move |_: &ClickEvent, _, cx| {
                    let mut state = click_state.borrow_mut();
                    state.open_combo = if state.open_combo == Some(ComboKind::Patch) {
                        None
                    } else {
                        Some(ComboKind::Patch)
                    };
                    let _ = click_weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }
        page = page
            .child(widgets::checkbox_row(
                "settings-vcs-confirmation-reload-context",
                "切换分支时还原工作区(&B)",
                7.,
                475.,
                snapshot.bool_value(KEY_RELOAD),
                true,
                s,
                toggle_bool_handler(&state, &weak, KEY_RELOAD, true),
            ))
            .child(comment_block(
                "settings-vcs-confirmation-reload-comment",
                "工作区是一组打开的文件、当前运行配置以及与分支关联的断点。",
                31.,
                498.,
                380.,
                30.,
                s,
            ))
            .child(widgets::checkbox_row(
                "settings-vcs-confirmation-limit-history",
                "将历史记录限制为",
                7.,
                547.,
                limit_enabled,
                true,
                s,
                toggle_bool_handler(&state, &weak, KEY_LIMIT_HISTORY, true),
            ))
            .child(spinner_control(
                "settings-vcs-confirmation-rows-spinner",
                SpinnerKey::Rows,
                &self.inputs.rows,
                123.,
                542.,
                115.,
                limit_enabled,
                s,
                &state,
                &weak,
            ))
            .child(widgets::label_box(
                "settings-vcs-confirmation-rows-label",
                SpinnerKey::Rows.unit(),
                244.,
                548.,
                40.,
                16.,
                s,
                s.text,
                13.,
            ));

        // Gutter 扩展组（Location.Other，折叠下方）。
        page = page
            .child(widgets::group_title(
                "settings-vcs-confirmation-gutter-title",
                "装订区域",
                7.,
                590.,
                s,
            ))
            .child(widgets::separator_line(
                "settings-vcs-confirmation-gutter-line",
                50.,
                599.,
                532.,
                s,
            ))
            .child(widgets::checkbox_row(
                "settings-vcs-confirmation-lst-gutter",
                "在装订区域中高亮显示修改的行",
                31.,
                625.,
                gutter_enabled,
                true,
                s,
                toggle_bool_handler(&state, &weak, KEY_LST_GUTTER, true),
            ))
            .child(widgets::checkbox_row(
                "settings-vcs-confirmation-lst-error",
                "在滚动条上的错误条纹中高亮显示修改的行",
                55.,
                654.,
                snapshot.bool_value(KEY_LST_ERROR),
                gutter_enabled,
                s,
                toggle_bool_handler(&state, &weak, KEY_LST_ERROR, gutter_enabled),
            ))
            .child(widgets::checkbox_row(
                "settings-vcs-confirmation-lst-whitespaces",
                "使用不同颜色高亮显示具有仅空格修改的行",
                55.,
                683.,
                snapshot.bool_value(KEY_LST_WS),
                gutter_enabled,
                s,
                toggle_bool_handler(&state, &weak, KEY_LST_WS, gutter_enabled),
            ));

        // 打开的下拉弹层：遮罩 + 菜单（追加到页面末尾以覆盖其他控件）。
        if let Some(kind) = snapshot.open_combo {
            let (combo_x, combo_y, combo_w) = kind.geometry();
            let close_state = Rc::clone(&state);
            let close_weak = weak.clone();
            page = page.child(widgets::popup_backdrop(
                "settings-vcs-confirmation-combo-backdrop",
                PAGE_WIDTH,
                PAGE_HEIGHT,
                move |_: &ClickEvent, _, cx| {
                    close_state.borrow_mut().open_combo = None;
                    let _ = close_weak.update(cx, |_, cx| cx.notify());
                },
            ));
            let current = snapshot.str_value(kind.key());
            let items: Vec<widgets::MenuItem> = kind
                .values()
                .iter()
                .zip(kind.labels().iter())
                .enumerate()
                .map(|(index, (value, label))| widgets::MenuItem {
                    id: format!("settings-vcs-confirmation-{}-option-{index}", kind.id()),
                    label: (*label).to_string(),
                    selected: *value == current,
                })
                .collect();
            let values: Vec<&'static str> = kind.values().to_vec();
            let pick_state = Rc::clone(&state);
            let pick_weak = weak.clone();
            page = page.child(widgets::popup_menu(
                "settings-vcs-confirmation-combo-menu",
                items,
                combo_x,
                combo_y + 29.,
                combo_w.max(160.),
                s,
                move |index, _, cx| {
                    if let Some(value) = values.get(index) {
                        pick_state
                            .borrow_mut()
                            .select_combo(kind, (*value).to_string());
                    }
                    let _ = pick_weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }

        page.into_any_element()
    }

    fn debug_input(&self, field: &str) -> Option<Entity<InputState>> {
        Some(match field {
            KEY_INTERVAL => self.inputs.interval.clone(),
            KEY_DAYS => self.inputs.days.clone(),
            KEY_MAX_ROWS => self.inputs.rows.clone(),
            _ => return None,
        })
    }

    fn debug_value(&self, field: &str) -> Option<String> {
        let state = self.state.borrow();
        Some(match field {
            "combo_open" => state
                .open_combo
                .map(ComboKind::id)
                .unwrap_or("none")
                .to_string(),
            "options_before" => state
                .values
                .get(KEY_OPTIONS)
                .cloned()
                .unwrap_or_else(|| json!({}))
                .to_string(),
            "options_visible" => {
                let views = visible_standard_options(self.application.as_ref());
                views
                    .iter()
                    .map(|view| format!("{}:{}:{}", view.id, view.label, view.tooltip))
                    .collect::<Vec<_>>()
                    .join(",")
            }
            "git_extension_visible" => git_extension_visible(self.application.as_ref()).to_string(),
            "interval_text" => state.interval_text.clone(),
            "days_text" => state.days_text.clone(),
            "rows_text" => state.rows_text.clone(),
            other if keys().spec(other).is_some() => {
                let value = state.values.get(other)?;
                match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                }
            }
            _ => return None,
        })
    }
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule> {
    let register_error = keys().register(init.settings.as_ref()).err();
    let loaded = keys().load_all(init.settings.as_ref());
    let state = Rc::new(RefCell::new(ConfirmationState::from_loaded(loaded)));
    let (interval_initial, days_initial, rows_initial) = {
        let state = state.borrow();
        (
            state.interval_text.clone(),
            state.days_text.clone(),
            state.rows_text.clone(),
        )
    };
    let interval = cx
        .new(|cx| InputState::new(window, cx).default_value(SharedString::from(interval_initial)));
    let days =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(days_initial)));
    let rows =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(rows_initial)));

    let mut subscriptions = Vec::new();
    for (key, input) in [
        (SpinnerKey::Interval, interval.clone()),
        (SpinnerKey::Days, days.clone()),
        (SpinnerKey::Rows, rows.clone()),
    ] {
        let state = Rc::clone(&state);
        let input_clone = input.clone();
        subscriptions.push(
            cx.subscribe(&input, move |_this, _, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let text = input_clone.read(cx).value().to_string();
                state.borrow_mut().set_spinner_text(key, text);
                cx.notify();
            }),
        );
    }

    Box::new(VcsConfirmationModule {
        state,
        inputs: SpinnerInputs {
            interval,
            days,
            rows,
        },
        settings: init.settings,
        application: init.application,
        register_error,
        _subscriptions: subscriptions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_vcs_provider_hides_show_options_before_entries() {
        assert!(visible_standard_options(None).is_empty());
        assert!(!git_extension_visible(None));
    }

    #[test]
    fn options_before_canonicalizes_to_false_entries_only() {
        let loaded = canonical_options(Some(&json!({
            "Update": true,
            "Add": false,
            "Custom": false
        })));
        assert_eq!(
            loaded,
            BTreeMap::from([("Add".to_string(), false), ("Custom".to_string(), false)])
        );
        assert_eq!(
            options_value(&loaded),
            json!({"Add": false, "Custom": false})
        );
    }
}
