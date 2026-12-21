//! 设置窗口「日志 / Log」页（`vcs.log`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`VcsLogConfigurable.kt`、
//! `VcsLogApplicationSettings.kt`、`VcsLogSharedSettings.java`、
//! `FileHistoryUiProperties.kt`、`VcsLogDefaultColumn.kt`、`VcsLogColumnUtil.kt`
//! 与 `.scratch/specs/vcs-log.md`；几何按 2026-12-22 补采真实
//! `.scratch/idea-ref/settings/vcs.log.png`（884×692，Git 工程，内容宽 582、页面可纵向滚动）。
//!
//! 持久化（raw key + schema 校验，前缀 `idea.settings.vcs.log`，共 18 键）：
//! - Application（对应 IDEA vcs.xml 的 `Vcs.Log.App.Settings`）：
//!   `app_compact_references_view`(true)、`app_show_tag_names`(false)、
//!   `app_prefer_commit_date`(false)、`app_labels_left_aligned`(false)、
//!   `app_show_changes_from_parents`(false)、`app_show_issue_preview_on_hover`(true)、
//!   `app_show_issue_preview_on_hover_delay`(500，0..=2500)、`app_show_diff_preview`(false)、
//!   `app_diff_preview_vertical_split`(true=底部/false=右侧)、`app_column_order`（字符串数组，
//!   默认 `["Default.Root","Default.Subject","Default.Author","Default.Date"]`）、
//!   `app_column_visibility`（object<string,bool>，默认 {}）；
//! - Project：`indexing_enabled`(true)、`file_history_show_details`(false)、
//!   `file_history_show_root_names`(false)、`file_history_show_diff_preview`(true)、
//!   `file_history_diff_preview_vertical_split`(false=右侧)、`file_history_column_order`
//!   （默认 `["Default.Root","Default.Author","Default.Date","Default.Subject"]`）、
//!   `file_history_column_visibility`（默认 {}）。
//!
//! 可见列（对应真实参考图四项）：作者 `Default.Author`、哈希 `Default.Hash`、日期
//! `Default.Date`、GPG 签名 `Git.GpgSignature`；勾选/取消按 IDEA `addColumn/removeColumn`
//! 语义维护 order 数组与 visibility 覆盖表（取消后重新勾选会追加到 order 末尾）。
//! 延迟输入采用可见校验并阻止 Apply 写入非法/越界值（中文消息 `请输入数字` /
//! `请输入 0 到 2500 的数字`），比 IDEA `validationOnInput` 仅提示更严格，已登记为有意差异。
//!
//! 分组可见性使用真实工程 VCS 能力近似：`project.root()` 存在且 `vcs::detect` 到的 provider
//! `capabilities().history == true`（Git 插件、含 `.git` 根）时显示 Indexing 与 File History；
//! keyide 无 VCS Log provider / 索引 / File History 服务，运行时效果未接线。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use keyide_platform::application::{Application, Project};
use keyide_platform::serde_json::{Map, Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_platform::vcs;
use keyide_ui::design::Settings;
use keyide_ui::kit::component::input::{InputEvent, InputState};
use keyide_ui::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, WeakEntity, Window, div, px,
};

use super::IdeaSettingsPages;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets;

const PAGE_ID: &str = "vcs.log";
const PREFIX: &str = "idea.settings.vcs.log";
const PAGE_WIDTH: f32 = 582.;
const PAGE_HEIGHT_MIN: f32 = 540.;
const PAGE_HEIGHT_FULL: f32 = 870.;

const APP_COMPACT: &str = "app_compact_references_view";
const APP_TAG: &str = "app_show_tag_names";
const APP_PREFER: &str = "app_prefer_commit_date";
const APP_LABELS_LEFT: &str = "app_labels_left_aligned";
const APP_PARENTS: &str = "app_show_changes_from_parents";
const APP_ISSUE: &str = "app_show_issue_preview_on_hover";
const APP_DELAY: &str = "app_show_issue_preview_on_hover_delay";
const APP_DIFF: &str = "app_show_diff_preview";
const APP_SPLIT: &str = "app_diff_preview_vertical_split";
const APP_ORDER: &str = "app_column_order";
const APP_VIS: &str = "app_column_visibility";

const INDEXING: &str = "indexing_enabled";
const FH_DETAILS: &str = "file_history_show_details";
const FH_NAMES: &str = "file_history_show_root_names";
const FH_DIFF: &str = "file_history_show_diff_preview";
const FH_SPLIT: &str = "file_history_diff_preview_vertical_split";
const FH_ORDER: &str = "file_history_column_order";
const FH_VIS: &str = "file_history_column_visibility";

const APP_DEFAULT_ORDER: &[&str] = &[
    "Default.Root",
    "Default.Subject",
    "Default.Author",
    "Default.Date",
];
const FH_DEFAULT_ORDER: &[&str] = &[
    "Default.Root",
    "Default.Author",
    "Default.Date",
    "Default.Subject",
];

const COLUMNS: &[(&str, &str)] = &[
    ("Default.Author", "作者"),
    ("Default.Hash", "哈希"),
    ("Default.Date", "日期"),
    ("Git.GpgSignature", "GPG 签名"),
];

fn validate_range(value: &Value, min: i64, max: i64) -> Result<(), String> {
    match value.as_i64() {
        Some(number) if (min..=max).contains(&number) => Ok(()),
        Some(number) => Err(format!("取值 {number} 超出范围 {min}..={max}")),
        None => Err("需要整数".to_string()),
    }
}

fn validate_string_array(value: &Value) -> Result<(), String> {
    let Some(items) = value.as_array() else {
        return Err("需要字符串数组".to_string());
    };
    if items.iter().all(Value::is_string) {
        Ok(())
    } else {
        Err("数组项必须为字符串".to_string())
    }
}

fn validate_visibility(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("需要对象".to_string());
    };
    for (key, item) in object {
        if key.trim().is_empty() {
            return Err("列 id 不能为空".to_string());
        }
        if !item.is_boolean() {
            return Err(format!("列 {key} 的可见性需要布尔值"));
        }
    }
    Ok(())
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .bool(APP_COMPACT, SettingScope::Application, true)
        .bool(APP_TAG, SettingScope::Application, false)
        .bool(APP_PREFER, SettingScope::Application, false)
        .bool(APP_LABELS_LEFT, SettingScope::Application, false)
        .bool(APP_PARENTS, SettingScope::Application, false)
        .bool(APP_ISSUE, SettingScope::Application, true)
        .value(
            APP_DELAY,
            SettingScope::Application,
            json!(500),
            move |value| validate_range(value, 0, 2500),
        )
        .bool(APP_DIFF, SettingScope::Application, false)
        .bool(APP_SPLIT, SettingScope::Application, true)
        .value(
            APP_ORDER,
            SettingScope::Application,
            json!(APP_DEFAULT_ORDER),
            validate_string_array,
        )
        .value(
            APP_VIS,
            SettingScope::Application,
            json!({}),
            validate_visibility,
        )
        .bool(INDEXING, SettingScope::Project, true)
        .bool(FH_DETAILS, SettingScope::Project, false)
        .bool(FH_NAMES, SettingScope::Project, false)
        .bool(FH_DIFF, SettingScope::Project, true)
        .bool(FH_SPLIT, SettingScope::Project, false)
        .value(
            FH_ORDER,
            SettingScope::Project,
            json!(FH_DEFAULT_ORDER),
            validate_string_array,
        )
        .value(
            FH_VIS,
            SettingScope::Project,
            json!({}),
            validate_visibility,
        )
}

fn parse_delay(text: &str) -> Result<i64, String> {
    let trimmed = text.trim();
    let Ok(value) = trimmed.parse::<i64>() else {
        return Err("请输入数字".to_string());
    };
    if !(0..=2500).contains(&value) {
        return Err("请输入 0 到 2500 的数字".to_string());
    }
    Ok(value)
}

#[derive(Clone)]
struct VcsLogState {
    values: BTreeMap<String, Value>,
    baseline: BTreeMap<String, Value>,
    delay_text: String,
}

impl VcsLogState {
    fn from_loaded(loaded: BTreeMap<String, Value>) -> Self {
        let mut state = Self {
            baseline: loaded.clone(),
            values: loaded,
            delay_text: String::new(),
        };
        state.delay_text = state.int_value(APP_DELAY).to_string();
        state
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

    fn set_bool(&mut self, key: &str, value: bool) {
        self.values.insert(key.to_string(), Value::Bool(value));
    }

    fn set_delay_text(&mut self, text: String) {
        let parsed = parse_delay(&text).ok();
        self.delay_text = text;
        if let Some(value) = parsed {
            self.values
                .insert(APP_DELAY.to_string(), Value::from(value));
        }
    }

    fn current_values(&self) -> BTreeMap<String, Value> {
        let mut values = self.values.clone();
        if let Ok(value) = parse_delay(&self.delay_text) {
            values.insert(APP_DELAY.to_string(), Value::from(value));
        }
        values
    }

    fn is_dirty(&self) -> bool {
        self.values != self.baseline || parse_delay(&self.delay_text).is_err()
    }

    fn order(&self, key: &str) -> Vec<String> {
        self.values
            .get(key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn visibility_map(&self, key: &str) -> Map<String, Value> {
        self.values
            .get(key)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }

    fn column_visible(&self, order_key: &str, vis_key: &str, id: &str) -> bool {
        if let Some(value) = self
            .visibility_map(vis_key)
            .get(id)
            .and_then(Value::as_bool)
        {
            return value;
        }
        self.order(order_key).iter().any(|entry| entry == id)
    }

    fn toggle_column(&mut self, order_key: &str, vis_key: &str, id: &str) {
        let visible = self.column_visible(order_key, vis_key, id);
        let mut order = self.order(order_key);
        let mut map = self.visibility_map(vis_key);
        if visible {
            order.retain(|entry| entry != id);
            map.insert(id.to_string(), Value::Bool(false));
        } else {
            if !order.iter().any(|entry| entry == id) {
                order.push(id.to_string());
            }
            map.insert(id.to_string(), Value::Bool(true));
        }
        self.values.insert(
            order_key.to_string(),
            Value::Array(order.into_iter().map(Value::String).collect()),
        );
        self.values.insert(vis_key.to_string(), Value::Object(map));
    }
}

fn log_groups_available(project: Option<&Project>, application: Option<&Application>) -> bool {
    let (Some(project), Some(application)) = (project, application) else {
        return false;
    };
    let Some(root) = project.root() else {
        return false;
    };
    vcs::detect(application, root).is_some_and(|provider| provider.capabilities().history)
}

struct VcsLogModule {
    state: Rc<RefCell<VcsLogState>>,
    delay_input: Entity<InputState>,
    settings: Option<SettingsService>,
    project: Option<Project>,
    application: Option<Application>,
    register_error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl VcsLogModule {
    fn sync_input(&self, cx: &App) {
        let text = self.delay_input.read(cx).value().to_string();
        let mut state = self.state.borrow_mut();
        if state.delay_text != text {
            state.set_delay_text(text);
        }
    }

    fn groups_visible(&self) -> bool {
        log_groups_available(self.project.as_ref(), self.application.as_ref())
    }
}

fn toggle_bool_handler(
    state: &Rc<RefCell<VcsLogState>>,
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

fn set_bool_handler(
    state: &Rc<RefCell<VcsLogState>>,
    weak: &WeakEntity<IdeaSettingsPages>,
    key: &'static str,
    value: bool,
    enabled: bool,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let state = Rc::clone(state);
    let weak = weak.clone();
    move |_: &ClickEvent, _, cx| {
        if !enabled {
            return;
        }
        state.borrow_mut().set_bool(key, value);
        let _ = weak.update(cx, |_, cx| cx.notify());
    }
}

fn toggle_column_handler(
    state: &Rc<RefCell<VcsLogState>>,
    weak: &WeakEntity<IdeaSettingsPages>,
    order_key: &'static str,
    vis_key: &'static str,
    column: &'static str,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let state = Rc::clone(state);
    let weak = weak.clone();
    move |_: &ClickEvent, _, cx| {
        state.borrow_mut().toggle_column(order_key, vis_key, column);
        let _ = weak.update(cx, |_, cx| cx.notify());
    }
}

fn comment_block(id: &str, text: &str, x: f32, y: f32, w: f32, s: &Settings) -> AnyElement {
    let text: SharedString = SharedString::from(text.to_string());
    div()
        .id(SharedString::from(id.to_string()))
        .test_support()
        .aria_label(text.clone())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(15.))
        .text_size(px(12.))
        .line_height(px(15.))
        .text_color(s.text_secondary)
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

impl SettingsPageModule for VcsLogModule {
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
        vec![self.delay_input.clone()]
    }

    fn is_dirty(&self, _cx: &App) -> bool {
        self.state.borrow().is_dirty()
    }

    fn validate(&self, _cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        let state = self.state.borrow();
        keys().validate_all(&state.current_values())?;
        parse_delay(&state.delay_text)?;
        Ok(())
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        let state = self.state.borrow();
        keys().build_updates(&state.current_values(), &state.baseline)
    }

    fn mark_saved(&mut self, _cx: &App) {
        let mut state = self.state.borrow_mut();
        let current = state.current_values();
        state.values = current.clone();
        state.baseline = current;
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<IdeaSettingsPages>) {
        let next = VcsLogState::from_loaded(keys().load_all(self.settings.as_ref()));
        let delay = next.delay_text.clone();
        *self.state.borrow_mut() = next;
        self.delay_input.update(cx, |input, cx| {
            input.set_value(delay, window, cx);
        });
        cx.notify();
    }

    #[allow(clippy::vec_init_then_push)]
    fn render(&self, s: &Settings, cx: &mut Context<IdeaSettingsPages>) -> AnyElement {
        self.sync_input(cx);
        let state = Rc::clone(&self.state);
        let weak = cx.weak_entity();
        let snapshot = state.borrow().clone();
        let groups_visible = self.groups_visible();
        let app_diff_enabled = snapshot.bool_value(APP_DIFF);
        let app_bottom = snapshot.bool_value(APP_SPLIT);
        let fh_diff_enabled = snapshot.bool_value(FH_DIFF);
        let fh_bottom = snapshot.bool_value(FH_SPLIT);

        let mut page = div()
            .id("settings-vcs-log-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(if groups_visible {
                PAGE_HEIGHT_FULL
            } else {
                PAGE_HEIGHT_MIN
            }));

        // ---------------------------------------------------------- View Options
        page = page
            .child(widgets::group_title(
                "settings-vcs-log-view-options-title",
                "视图选项",
                0.,
                0.,
                s,
            ))
            .child(widgets::separator_line(
                "settings-vcs-log-view-options-line",
                83.,
                9.,
                499.,
                s,
            ));

        for (suffix, label, key, y) in [
            (
                "compact-references",
                "仅在表中显示提交的第一个引用",
                APP_COMPACT,
                29.,
            ),
            ("show-tag-names", "在表中显示标签名称", APP_TAG, 58.),
            (
                "prefer-commit-date",
                "显示提交更改的时间，而不是创建时间",
                APP_PREFER,
                87.,
            ),
            (
                "labels-left-aligned",
                "在提交消息左侧显示引用",
                APP_LABELS_LEFT,
                116.,
            ),
            (
                "show-changes-from-parents",
                "分别显示对每个合并提交所做的更改",
                APP_PARENTS,
                145.,
            ),
        ] {
            page = page.child(widgets::checkbox_row(
                SharedString::from(format!("settings-vcs-log-{suffix}")),
                label,
                24.,
                y,
                snapshot.bool_value(key),
                true,
                s,
                toggle_bool_handler(&state, &weak, key, true),
            ));
        }

        // Row 6：issue preview 复选 + 延迟输入 + 毫秒。
        page = page.child(widgets::checkbox_row(
            "settings-vcs-log-show-issue-preview",
            "将鼠标悬停在问题 ID 上时显示问题预览",
            24.,
            179.,
            snapshot.bool_value(APP_ISSUE),
            true,
            s,
            toggle_bool_handler(&state, &weak, APP_ISSUE, true),
        ));
        page = page.child(widgets::input_box(
            "settings-vcs-log-issue-preview-delay",
            &self.delay_input,
            "问题预览延迟",
            365.,
            174.,
            66.,
            28.,
            true,
            s,
        ));
        page = page.child(widgets::label_box(
            "settings-vcs-log-delay-unit",
            "毫秒",
            445.,
            180.,
            50.,
            16.,
            s,
            s.text,
            13.,
        ));

        // Row 7：diff preview + Location 单选组（随 diff preview 启用）。
        page = page
            .child(widgets::checkbox_row(
                "settings-vcs-log-app-show-diff-preview",
                "显示差异预览面板",
                24.,
                214.,
                app_diff_enabled,
                true,
                s,
                toggle_bool_handler(&state, &weak, APP_DIFF, true),
            ))
            .child(widgets::label_box(
                "settings-vcs-log-app-diff-location-label",
                "位置:",
                48.,
                243.,
                60.,
                16.,
                s,
                if app_diff_enabled {
                    s.text
                } else {
                    s.text_disabled
                },
                13.,
            ))
            .child(widgets::radio_row(
                "settings-vcs-log-app-diff-location-bottom",
                "底部",
                116.,
                243.,
                app_bottom,
                app_diff_enabled,
                s,
                set_bool_handler(&state, &weak, APP_SPLIT, true, app_diff_enabled),
            ))
            .child(widgets::radio_row(
                "settings-vcs-log-app-diff-location-right",
                "右侧",
                199.,
                243.,
                !app_bottom,
                app_diff_enabled,
                s,
                set_bool_handler(&state, &weak, APP_SPLIT, false, app_diff_enabled),
            ));

        // 嵌套 Visible Columns。
        page = page
            .child(widgets::group_title(
                "settings-vcs-log-app-columns-title",
                "可见列",
                24.,
                292.,
                s,
            ))
            .child(widgets::separator_line(
                "settings-vcs-log-app-columns-line",
                122.,
                301.,
                460.,
                s,
            ));
        for (index, (column_id, label)) in COLUMNS.iter().enumerate() {
            let suffix = match *column_id {
                "Default.Author" => "author",
                "Default.Hash" => "hash",
                "Default.Date" => "date",
                _ => "gpg",
            };
            page = page.child(widgets::checkbox_row(
                SharedString::from(format!("settings-vcs-log-app-column-{suffix}")),
                *label,
                48.,
                321. + 29. * index as f32,
                snapshot.column_visible(APP_ORDER, APP_VIS, column_id),
                true,
                s,
                toggle_column_handler(&state, &weak, APP_ORDER, APP_VIS, column_id),
            ));
        }

        // ------------------------------------------------------------ Indexing
        if groups_visible {
            page = page
                .child(widgets::group_title(
                    "settings-vcs-log-indexing-title",
                    "正在编制索引",
                    0.,
                    457.,
                    s,
                ))
                .child(widgets::separator_line(
                    "settings-vcs-log-indexing-line",
                    56.,
                    466.,
                    526.,
                    s,
                ))
                .child(widgets::checkbox_row(
                    "settings-vcs-log-indexing",
                    "为项目启用索引编制",
                    24.,
                    486.,
                    snapshot.bool_value(INDEXING),
                    true,
                    s,
                    toggle_bool_handler(&state, &weak, INDEXING, true),
                ))
                .child(comment_block(
                    "settings-vcs-log-indexing-comment",
                    "改进 IDE 中对变更历史记录的处理",
                    48.,
                    509.,
                    420.,
                    s,
                ));

            // ------------------------------------------------------ File History
            page = page
                .child(widgets::group_title(
                    "settings-vcs-log-file-history-title",
                    "文件历史记录",
                    0.,
                    557.,
                    s,
                ))
                .child(widgets::separator_line(
                    "settings-vcs-log-file-history-line",
                    86.,
                    566.,
                    496.,
                    s,
                ));
            for (suffix, label, key, y) in [
                (
                    "file-history-show-details",
                    "显示详细信息面板",
                    FH_DETAILS,
                    586.,
                ),
                ("file-history-show-file-names", "显示文件名", FH_NAMES, 615.),
                (
                    "file-history-show-diff-preview",
                    "显示差异预览面板",
                    FH_DIFF,
                    644.,
                ),
            ] {
                page = page.child(widgets::checkbox_row(
                    SharedString::from(format!("settings-vcs-log-{suffix}")),
                    label,
                    24.,
                    y,
                    snapshot.bool_value(key),
                    true,
                    s,
                    toggle_bool_handler(&state, &weak, key, true),
                ));
            }
            page = page
                .child(widgets::label_box(
                    "settings-vcs-log-file-history-diff-location-label",
                    "位置:",
                    48.,
                    673.,
                    60.,
                    16.,
                    s,
                    if fh_diff_enabled {
                        s.text
                    } else {
                        s.text_disabled
                    },
                    13.,
                ))
                .child(widgets::radio_row(
                    "settings-vcs-log-file-history-diff-location-bottom",
                    "底部",
                    116.,
                    673.,
                    fh_bottom,
                    fh_diff_enabled,
                    s,
                    set_bool_handler(&state, &weak, FH_SPLIT, true, fh_diff_enabled),
                ))
                .child(widgets::radio_row(
                    "settings-vcs-log-file-history-diff-location-right",
                    "右侧",
                    199.,
                    673.,
                    !fh_bottom,
                    fh_diff_enabled,
                    s,
                    set_bool_handler(&state, &weak, FH_SPLIT, false, fh_diff_enabled),
                ))
                .child(widgets::group_title(
                    "settings-vcs-log-file-history-columns-title",
                    "可见列",
                    24.,
                    722.,
                    s,
                ))
                .child(widgets::separator_line(
                    "settings-vcs-log-file-history-columns-line",
                    122.,
                    731.,
                    460.,
                    s,
                ));
            for (index, (column_id, label)) in COLUMNS.iter().enumerate() {
                let suffix = match *column_id {
                    "Default.Author" => "author",
                    "Default.Hash" => "hash",
                    "Default.Date" => "date",
                    _ => "gpg",
                };
                page = page.child(widgets::checkbox_row(
                    SharedString::from(format!("settings-vcs-log-file-history-column-{suffix}")),
                    *label,
                    48.,
                    751. + 29. * index as f32,
                    snapshot.column_visible(FH_ORDER, FH_VIS, column_id),
                    true,
                    s,
                    toggle_column_handler(&state, &weak, FH_ORDER, FH_VIS, column_id),
                ));
            }
        }

        page.into_any_element()
    }

    fn debug_input(&self, field: &str) -> Option<Entity<InputState>> {
        (field == APP_DELAY).then(|| self.delay_input.clone())
    }

    fn debug_value(&self, field: &str) -> Option<String> {
        let state = self.state.borrow();
        Some(match field {
            "groups_visible" => self.groups_visible().to_string(),
            "delay_text" => state.delay_text.clone(),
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
    let state = Rc::new(RefCell::new(VcsLogState::from_loaded(loaded)));
    let delay_initial = state.borrow().delay_text.clone();
    let delay_input =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(delay_initial)));
    let subscription_state = Rc::clone(&state);
    let input_clone = delay_input.clone();
    let subscription = cx.subscribe(&delay_input, move |_this, _, event: &InputEvent, cx| {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let text = input_clone.read(cx).value().to_string();
        subscription_state.borrow_mut().set_delay_text(text);
        cx.notify();
    });
    Box::new(VcsLogModule {
        state,
        delay_input,
        settings: init.settings,
        project: init.project,
        application: init.application,
        register_error,
        _subscriptions: vec![subscription],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_validation_messages_follow_ui_bundle() {
        assert_eq!(parse_delay("abc"), Err("请输入数字".to_string()));
        assert_eq!(parse_delay(""), Err("请输入数字".to_string()));
        assert_eq!(
            parse_delay("2501"),
            Err("请输入 0 到 2500 的数字".to_string())
        );
        assert_eq!(parse_delay("0"), Ok(0));
        assert_eq!(parse_delay("2500"), Ok(2500));
        assert_eq!(parse_delay(" 500 "), Ok(500));
    }

    #[test]
    fn column_toggle_moves_rechecked_column_to_order_end() {
        let loaded = keys().load_all(None);
        let mut state = VcsLogState::from_loaded(loaded);
        assert!(state.column_visible(APP_ORDER, APP_VIS, "Default.Author"));
        assert!(!state.column_visible(APP_ORDER, APP_VIS, "Default.Hash"));
        state.toggle_column(APP_ORDER, APP_VIS, "Default.Author");
        assert!(!state.column_visible(APP_ORDER, APP_VIS, "Default.Author"));
        state.toggle_column(APP_ORDER, APP_VIS, "Default.Author");
        assert_eq!(
            state.order(APP_ORDER).last().map(String::as_str),
            Some("Default.Author")
        );
        state.toggle_column(APP_ORDER, APP_VIS, "Default.Hash");
        assert!(state.column_visible(APP_ORDER, APP_VIS, "Default.Hash"));
        assert_eq!(
            state.order(APP_ORDER).last().map(String::as_str),
            Some("Default.Hash")
        );
    }
}
