//! 设置窗口「提交 / Commit」页（`vcs.commit`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`CommitDialogConfigurable.kt`、
//! `CommitMessageInspectionsPanel.kt`、`CommitMessageInspectionDetails.kt`、
//! `SubjectBodySeparationInspection.java`、`BodyLimitInspection.kt`、
//! `SubjectLimitInspection.kt`、`VcsConfiguration.java`、`CommitMessageInspectionProfile.java`、
//! `RunConfigurationBeforeCommitHandlerFactory.kt`、`TodoCheckinHandler.kt` 与
//! `.scratch/specs/vcs-commit.md`；几何/布局依据 2026-12-22 实拍帧归一化标准帧
//! （884×692，页面原点 (272,85)，内容宽 582、自然高 579，壳纵向滚动）。
//!
//! 页面主体走声明式 `FormPageSpec`：两个 JSON raw key（Project `configuration`
//! 对应 IDEA $WORKSPACE_FILE$、Project `inspection-profile` 对应 vcs.xml）由框架注册
//! schema/校验（平台当前未挂载 Workspace 作用域 store，configuration 用 Project 承载）；整页复杂内容（提交消息检查
//! 三行树 + 右侧详情 + 12 项提交检查复选/链接/弹层 + 内部滚动）作为单个声明式 `Custom`
//! 区块，通过 `FormPageHooks` 接入统一 dirty/validate/updates/mark_saved/reset 生命周期。
//!
//! 真实数据源：检查启停/严重级别/右边距/显示与换行、清空初始提交消息与提交检查复选均
//! 持久化到真实 raw key；运行配置下拉来自 `Project::run_manager()` 的真实配置列表；
//! keyide 无 InspectionProfileManager / TODO filter 引擎，对应弹层显示真实空态（有已存值
//! 时提供恢复默认/清除项）；其余检查执行器未接线，仅在测量文档如实登记。

use std::cell::RefCell;
use std::rc::Rc;

use keyide_platform::application::Project;
use keyide_platform::serde_json::{Map, Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::kit::component::Icon;
use keyide_ui::api::kit::component::input::{InputEvent, InputState};
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div, px,
};
use keyide_ui::api::settings::ui::controls;

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::form::{FormPageHooks, FormPageModule, FormPageSpec, FormRow};
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::pages::widgets::{self, MenuItem};
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.commit";
const PREFIX: &str = "idea.settings.vcs-commit";
const PAGE_WIDTH: f32 = 582.;
const PAGE_HEIGHT: f32 = 579.;

const KEY_CONFIG: &str = "configuration";
const KEY_PROFILE: &str = "inspection-profile";

const INSPECTION_IDS: [&str; 3] = ["subject_body_separation", "body_limit", "subject_limit"];
const INSPECTION_NAMES: [&str; 3] = ["主题与正文之间的空白行", "限制正文行", "限制主题行"];
const SEVERITIES: [&str; 3] = ["error", "warning", "weak_warning"];

const CONFIG_BOOL_FIELDS: &[&str] = &[
    "clear_initial_commit_message",
    "reformat_before_commit",
    "rearrange_before_commit",
    "optimize_imports_before_commit",
    "cleanup_before_commit",
    "cleanup_profile_local",
    "analyze_code_before_commit",
    "code_smells_profile_local",
    "check_todo",
    "run_configuration_enabled",
    "use_commit_message_margin",
    "wrap_when_typing_reaches_right_margin",
    "postpone_slow_checks",
    "update_copyright",
];
const CONFIG_STRING_OR_NULL_FIELDS: &[&str] = &[
    "cleanup_profile",
    "code_smells_profile",
    "todo_filter_name",
    "run_configuration_id",
    "run_configuration_name",
];

const SELECTED_UNFOCUSED: u32 = 0x33_35_3B;
const WARN_SVG: &[u8] = br##"<svg width="12" height="12" viewBox="0 0 12 12" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M6 1.3L11 10.5H1L6 1.3Z" stroke="#000000" stroke-width="1.1" stroke-linejoin="round"/><path d="M6 4.4V7.2" stroke="#000000" stroke-width="1.1" stroke-linecap="round"/><circle cx="6" cy="9" r="0.6" fill="#000000"/></svg>"##;

fn key_of(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn elem(suffix: &str) -> String {
    format!("settings-vcs-commit-{suffix}")
}

fn default_configuration() -> Value {
    json!({
        "clear_initial_commit_message": false,
        "reformat_before_commit": false,
        "rearrange_before_commit": false,
        "optimize_imports_before_commit": false,
        "cleanup_before_commit": false,
        "cleanup_profile": null,
        "cleanup_profile_local": false,
        "analyze_code_before_commit": true,
        "code_smells_profile": null,
        "code_smells_profile_local": false,
        "check_todo": true,
        "todo_filter_name": null,
        "run_configuration_enabled": false,
        "run_configuration_id": null,
        "run_configuration_name": null,
        "use_commit_message_margin": true,
        "wrap_when_typing_reaches_right_margin": false,
        "postpone_slow_checks": true,
        "update_copyright": false
    })
}

fn default_profile() -> Value {
    json!({
        "version": 1,
        "inspections": {
            "subject_body_separation": {"enabled": false, "severity": "warning"},
            "body_limit": {"enabled": false, "severity": "warning", "right_margin": 72},
            "subject_limit": {"enabled": false, "severity": "warning", "right_margin": 72}
        }
    })
}

fn validate_configuration(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("提交配置必须为对象".to_string());
    };
    for field in CONFIG_BOOL_FIELDS {
        if let Some(item) = object.get(*field)
            && !item.is_boolean()
        {
            return Err(format!("提交配置 {field} 必须为布尔值"));
        }
    }
    for field in CONFIG_STRING_OR_NULL_FIELDS {
        if let Some(item) = object.get(*field)
            && !(item.is_null() || item.is_string())
        {
            return Err(format!("提交配置 {field} 必须为字符串或 null"));
        }
    }
    let id = object.get("run_configuration_id").and_then(Value::as_str);
    let name = object.get("run_configuration_name").and_then(Value::as_str);
    if id.is_some() != name.is_some() {
        return Err("运行配置 id 与名称必须同时存在或同时为空".to_string());
    }
    Ok(())
}

fn normalize_configuration(value: &Value) -> Value {
    let mut merged = default_configuration();
    if let (Some(target), Some(source)) = (merged.as_object_mut(), value.as_object()) {
        for key in CONFIG_BOOL_FIELDS
            .iter()
            .chain(CONFIG_STRING_OR_NULL_FIELDS.iter())
        {
            if let Some(item) = source.get(*key) {
                target.insert((*key).to_string(), item.clone());
            }
        }
    }
    merged
}

fn validate_profile(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("提交消息检查配置必须为对象".to_string());
    };
    if let Some(version) = object.get("version")
        && version.as_i64() != Some(1)
    {
        return Err("提交消息检查配置 version 必须为 1".to_string());
    }
    if let Some(inspections) = object.get("inspections") {
        let Some(inspections) = inspections.as_object() else {
            return Err("inspections 必须为对象".to_string());
        };
        for id in INSPECTION_IDS {
            let Some(item) = inspections.get(id) else {
                continue;
            };
            let Some(entry) = item.as_object() else {
                return Err(format!("检查 {id} 必须为对象"));
            };
            if let Some(enabled) = entry.get("enabled")
                && !enabled.is_boolean()
            {
                return Err(format!("检查 {id} 的 enabled 必须为布尔值"));
            }
            if let Some(severity) = entry.get("severity")
                && !severity
                    .as_str()
                    .is_some_and(|text| SEVERITIES.contains(&text))
            {
                return Err(format!("检查 {id} 的严重性无效"));
            }
            if let Some(margin) = entry.get("right_margin")
                && !margin
                    .as_i64()
                    .is_some_and(|number| (0..=10000).contains(&number))
            {
                return Err(format!("检查 {id} 的右边距必须为 0 到 10000 的整数"));
            }
        }
    }
    Ok(())
}

fn normalize_profile(value: &Value) -> Value {
    let mut merged = default_profile();
    let Some(source_inspections) = value
        .as_object()
        .and_then(|object| object.get("inspections"))
        .and_then(Value::as_object)
    else {
        return merged;
    };
    let Some(target_inspections) = merged
        .as_object_mut()
        .and_then(|object| object.get_mut("inspections"))
        .and_then(Value::as_object_mut)
    else {
        return merged;
    };
    for id in INSPECTION_IDS {
        let Some(source) = source_inspections.get(id).and_then(Value::as_object) else {
            continue;
        };
        let Some(target) = target_inspections
            .get_mut(id)
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        for field in ["enabled", "severity", "right_margin"] {
            if let Some(item) = source.get(field) {
                target.insert(field.to_string(), item.clone());
            }
        }
    }
    merged
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .value(
            KEY_CONFIG,
            SettingScope::Project,
            default_configuration(),
            validate_configuration,
        )
        .value(
            KEY_PROFILE,
            SettingScope::Project,
            default_profile(),
            validate_profile,
        )
}

fn bool_field(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn set_bool_field(value: &mut Value, key: &str, next: bool) {
    if let Some(object) = value.as_object_mut() {
        object.insert(key.to_string(), Value::Bool(next));
    }
}

fn str_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn set_str_field(value: &mut Value, key: &str, next: Option<&str>) {
    if let Some(object) = value.as_object_mut() {
        object.insert(
            key.to_string(),
            next.map_or(Value::Null, |text| Value::String(text.to_string())),
        );
    }
}

fn inspection_entry(value: &Value, index: usize) -> Option<&Map<String, Value>> {
    value
        .get("inspections")?
        .as_object()?
        .get(INSPECTION_IDS[index])?
        .as_object()
}

fn inspection_enabled(profile: &Value, index: usize) -> bool {
    inspection_entry(profile, index)
        .and_then(|entry| entry.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn inspection_severity(profile: &Value, index: usize) -> &str {
    inspection_entry(profile, index)
        .and_then(|entry| entry.get("severity"))
        .and_then(Value::as_str)
        .unwrap_or("warning")
}

fn inspection_margin(profile: &Value, index: usize) -> i64 {
    inspection_entry(profile, index)
        .and_then(|entry| entry.get("right_margin"))
        .and_then(Value::as_i64)
        .unwrap_or(72)
}

fn set_inspection_enabled(profile: &mut Value, index: usize, next: bool) {
    if let Some(object) = profile
        .get_mut("inspections")
        .and_then(Value::as_object_mut)
        .and_then(|inspections| inspections.get_mut(INSPECTION_IDS[index]))
        .and_then(Value::as_object_mut)
    {
        object.insert("enabled".to_string(), Value::Bool(next));
    }
}

fn set_inspection_severity(profile: &mut Value, index: usize, severity: &str) {
    if let Some(object) = profile
        .get_mut("inspections")
        .and_then(Value::as_object_mut)
        .and_then(|inspections| inspections.get_mut(INSPECTION_IDS[index]))
        .and_then(Value::as_object_mut)
    {
        object.insert("severity".to_string(), Value::String(severity.to_string()));
    }
}

fn set_inspection_margin(profile: &mut Value, index: usize, margin: i64) {
    if let Some(object) = profile
        .get_mut("inspections")
        .and_then(Value::as_object_mut)
        .and_then(|inspections| inspections.get_mut(INSPECTION_IDS[index]))
        .and_then(Value::as_object_mut)
    {
        object.insert("right_margin".to_string(), Value::from(margin));
    }
}

fn severity_label(severity: &str) -> &'static str {
    match severity {
        "error" => "错误",
        "weak_warning" => "弱警告",
        _ => "警告",
    }
}

fn text_width(text: &str) -> f32 {
    text.chars()
        .map(|ch| if ch.is_ascii() { 8.0 } else { 14.0 })
        .sum()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    Severity,
    CleanupProfile,
    AnalyzeProfile,
    Todo,
    RunConfiguration,
}

struct CommitUiState {
    config: Value,
    config_saved: Value,
    profile: Value,
    profile_saved: Value,
    selected: usize,
    focused: bool,
    menu: Option<MenuKind>,
    details_scroll: keyide_ui::api::kit::ScrollHandle,
}

impl CommitUiState {
    fn selected_margin_texts(&self) -> (String, String) {
        (
            inspection_margin(&self.profile, 1).to_string(),
            inspection_margin(&self.profile, 2).to_string(),
        )
    }
}

fn load_persisted(settings: Option<&SettingsService>) -> (Value, Value) {
    let loaded = keys().load_all(settings);
    let config = loaded
        .get(KEY_CONFIG)
        .cloned()
        .filter(|value| validate_configuration(value).is_ok())
        .unwrap_or_else(default_configuration);
    let profile = loaded
        .get(KEY_PROFILE)
        .cloned()
        .filter(|value| validate_profile(value).is_ok())
        .unwrap_or_else(default_profile);
    (
        normalize_configuration(&config),
        normalize_profile(&profile),
    )
}

fn build_spec(
    state: Rc<RefCell<CommitUiState>>,
    body_input: Entity<InputState>,
    subject_input: Entity<InputState>,
    settings: Option<SettingsService>,
    project: Option<Project>,
    weak: keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    subscriptions: Vec<Subscription>,
) -> FormPageSpec {
    let hook_dirty = Rc::clone(&state);
    let hook_validate = Rc::clone(&state);
    let hook_updates = Rc::clone(&state);
    let hook_saved = Rc::clone(&state);
    let hook_reset = Rc::clone(&state);
    let settings_for_reset = settings.clone();
    let hooks = FormPageHooks {
        dirty: Some(Rc::new(move || {
            let state = hook_dirty.borrow();
            state.config != state.config_saved || state.profile != state.profile_saved
        })),
        validate: Some(Rc::new(move || {
            let state = hook_validate.borrow();
            validate_configuration(&state.config)?;
            validate_profile(&state.profile)
        })),
        updates: Some(Rc::new(move || {
            let state = hook_updates.borrow();
            let mut updates = Vec::new();
            if state.config != state.config_saved {
                updates.push((
                    key_of(KEY_CONFIG),
                    SettingScope::Project,
                    normalize_configuration(&state.config),
                ));
            }
            if state.profile != state.profile_saved {
                updates.push((
                    key_of(KEY_PROFILE),
                    SettingScope::Project,
                    normalize_profile(&state.profile),
                ));
            }
            updates
        })),
        mark_saved: Some(Rc::new(move || {
            let mut state = hook_saved.borrow_mut();
            state.config = normalize_configuration(&state.config);
            state.config_saved = state.config.clone();
            state.profile = normalize_profile(&state.profile);
            state.profile_saved = state.profile.clone();
            state.menu = None;
        })),
        reset: Some(Rc::new(move || {
            let (config, profile) = load_persisted(settings_for_reset.as_ref());
            let mut state = hook_reset.borrow_mut();
            state.config = config.clone();
            state.config_saved = config;
            state.profile = profile.clone();
            state.profile_saved = profile;
            state.selected = 0;
            state.focused = false;
            state.menu = None;
        })),
        extra_text: None,
    };

    let render_state = Rc::clone(&state);
    let render_body = body_input.clone();
    let render_subject = subject_input.clone();
    let mut spec = FormPageSpec::new(PAGE_ID, PREFIX, PAGE_WIDTH, PAGE_HEIGHT)
        .with_keys(keys())
        .extra_input("body_right_margin", body_input)
        .extra_input("subject_right_margin", subject_input)
        .with_hooks(hooks)
        .row(FormRow::custom(
            "content",
            0.,
            0.,
            PAGE_WIDTH,
            PAGE_HEIGHT,
            move |_view, s, cx| {
                render_page(
                    &render_state,
                    &render_body,
                    &render_subject,
                    project.as_ref(),
                    &weak,
                    s,
                    cx,
                )
            },
        ));
    for subscription in subscriptions {
        spec = spec.extra_subscription(subscription);
    }
    spec
}

fn margin_step(
    state: &Rc<RefCell<CommitUiState>>,
    input: &Entity<InputState>,
    weak: &keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    index: usize,
    delta: i64,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let state = Rc::clone(state);
    let input = input.clone();
    let weak = weak.clone();
    move |window: &mut Window, cx: &mut App| {
        let next = {
            let mut st = state.borrow_mut();
            let next = (inspection_margin(&st.profile, index) + delta).clamp(0, 10000);
            set_inspection_margin(&mut st.profile, index, next);
            next
        };
        input.update(cx, |input, cx| {
            input.set_value(next.to_string(), window, cx);
        });
        let _ = weak.update(cx, |_, cx| cx.notify());
    }
}

fn empty_popup(
    id: &str,
    text: &str,
    x: f32,
    y: f32,
    width: f32,
    s: &keyide_ui::api::design::Settings,
) -> AnyElement {
    div()
        .id(SharedString::from(id.to_string()))
        .test_support()
        .aria_label(text.to_string())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .rounded(px(4.))
        .border_1()
        .border_color(s.menu_border)
        .bg(s.menu_bg)
        .p(px(8.))
        .text_size(px(widgets::TEXT_SIZE))
        .line_height(px(widgets::TEXT_LINE_HEIGHT))
        .text_color(s.text_secondary)
        .occlude()
        .child(text.to_string())
        .into_any_element()
}

fn link_at(
    id: String,
    label: String,
    x: f32,
    y: f32,
    s: &keyide_ui::api::design::Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(SharedString::from(id.clone()))
        .test_support()
        .aria_label(label.clone())
        .absolute()
        .left(px(x))
        .top(px(y))
        .h(px(widgets::TEXT_LINE_HEIGHT))
        .flex()
        .items_center()
        .text_size(px(widgets::TEXT_SIZE))
        .line_height(px(widgets::TEXT_LINE_HEIGHT))
        .text_color(s.link)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(|style| style.text_color(s.link_hover))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_page(
    state: &Rc<RefCell<CommitUiState>>,
    body_input: &Entity<InputState>,
    subject_input: &Entity<InputState>,
    project: Option<&Project>,
    weak: &keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    s: &keyide_ui::api::design::Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let (config, profile, selected, focused, menu) = {
        let st = state.borrow();
        (
            st.config.clone(),
            st.profile.clone(),
            st.selected,
            st.focused,
            st.menu,
        )
    };
    let body_text = body_input.read(cx).value().to_string();
    let subject_text = subject_input.read(cx).value().to_string();
    {
        let mut st = state.borrow_mut();
        if let Ok(number) = body_text.parse::<i64>()
            && (0..=10000).contains(&number)
            && inspection_margin(&st.profile, 1) != number
        {
            set_inspection_margin(&mut st.profile, 1, number);
        }
        if let Ok(number) = subject_text.parse::<i64>()
            && (0..=10000).contains(&number)
            && inspection_margin(&st.profile, 2) != number
        {
            set_inspection_margin(&mut st.profile, 2, number);
        }
    }

    let mut children: Vec<AnyElement> = Vec::new();
    let clear_id = elem("clear-initial-message");
    {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::checkbox_row(
            clear_id,
            "清除初始提交消息(&I)",
            0.,
            0.,
            bool_field(&config, "clear_initial_commit_message"),
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                let next = {
                    let mut st = click_state.borrow_mut();
                    let next = !bool_field(&st.config, "clear_initial_commit_message");
                    set_bool_field(&mut st.config, "clear_initial_commit_message", next);
                    next
                };
                let _ = next;
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    children.push(widgets::label_box(
        elem("inspections-label"),
        "提交消息检查:",
        0.,
        49.,
        240.,
        16.,
        s,
        s.text,
        widgets::TEXT_SIZE,
    ));

    // ------------------------------------------------------------------ 检查面板
    children.push(widgets::table_box(
        elem("inspection-tree"),
        0.,
        72.,
        288.,
        120.,
        s,
        Vec::new(),
    ));
    for (index, inspection_name) in INSPECTION_NAMES.iter().enumerate() {
        let y = 73. + 24. * index as f32;
        let enabled = inspection_enabled(&profile, index);
        let is_selected = selected == index;
        let bg = if is_selected {
            if focused {
                s.row_selected_bg
            } else {
                widgets::hsla(SELECTED_UNFOCUSED)
            }
        } else {
            keyide_ui::api::kit::Hsla::transparent_black()
        };
        let row_state = Rc::clone(state);
        let row_weak = weak.clone();
        let row_body = body_input.clone();
        let row_subject = subject_input.clone();
        let name = (*inspection_name).to_string();
        let row = div()
            .id(SharedString::from(elem(&format!("inspection-row-{index}"))))
            .test_support()
            .aria_label(name.clone())
            .absolute()
            .left(px(1.))
            .top(px(y))
            .w(px(286.))
            .h(px(24.))
            .bg(bg)
            .hover(|style| style.bg(s.row_hover_bg))
            .occlude()
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let (body, subject) = {
                    let mut st = row_state.borrow_mut();
                    st.selected = index;
                    st.focused = true;
                    st.menu = None;
                    st.selected_margin_texts()
                };
                row_body.update(cx, |input, cx| {
                    input.set_value(SharedString::from(body), window, cx);
                });
                row_subject.update(cx, |input, cx| {
                    input.set_value(SharedString::from(subject), window, cx);
                });
                let _ = row_weak.update(cx, |_, cx| cx.notify());
            })
            .child(widgets::label_box(
                elem(&format!("inspection-name-{index}")),
                name,
                23.,
                4.,
                220.,
                16.,
                s,
                s.text,
                widgets::TEXT_SIZE,
            ));
        let check_state = Rc::clone(state);
        let check_weak = weak.clone();
        let check_id = elem(&format!("inspection-enabled-{index}"));
        let checkbox = div()
            .absolute()
            .left(px(267.))
            .top(px(4.))
            .w(px(16.))
            .h(px(16.))
            .occlude()
            .child(controls::checkbox_box(
                check_id,
                enabled,
                true,
                s,
                move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                    {
                        let mut st = check_state.borrow_mut();
                        let next = !inspection_enabled(&st.profile, index);
                        set_inspection_enabled(&mut st.profile, index, next);
                    }
                    let _ = check_weak.update(cx, |_, cx| cx.notify());
                },
            ));
        children.push(row.child(checkbox).into_any_element());
    }

    let enabled = inspection_enabled(&profile, selected);
    let severity = inspection_severity(&profile, selected).to_string();
    let details_state = Rc::clone(state);
    let details_weak = weak.clone();
    let severity_enabled = enabled;
    let severity_combo_x = 84.;
    let severity_text = severity_label(&severity).to_string();
    let severity_menu_open = menu == Some(MenuKind::Severity);
    let severity_click_state = Rc::clone(state);
    let severity_click_weak = weak.clone();

    let detail_content = {
        let mut detail_children: Vec<AnyElement> = Vec::new();
        detail_children.push(widgets::label_box(
            elem("severity-label"),
            "严重性(&V):",
            1.,
            12.,
            76.,
            16.,
            s,
            if enabled { s.text } else { s.text_disabled },
            widgets::TEXT_SIZE,
        ));
        let combo_text_color = if enabled { s.text } else { s.text_disabled };
        let combo_border = if enabled {
            s.input_border
        } else {
            s.menu_border
        };
        let mut combo = div()
            .id(SharedString::from(elem("severity-combo")))
            .test_support()
            .aria_label(severity_text.clone())
            .absolute()
            .left(px(severity_combo_x))
            .top(px(6.))
            .w(px(100.))
            .h(px(22.))
            .rounded(px(4.))
            .border_1()
            .border_color(combo_border)
            .bg(if enabled {
                s.menu_bg
            } else {
                keyide_ui::api::kit::Hsla::transparent_black()
            })
            .flex()
            .items_center()
            .justify_center()
            .gap(px(3.));
        if enabled {
            combo = combo
                .cursor_pointer()
                .on_click(move |_: &ClickEvent, _, cx| {
                    let mut st = severity_click_state.borrow_mut();
                    st.menu = if st.menu == Some(MenuKind::Severity) {
                        None
                    } else {
                        Some(MenuKind::Severity)
                    };
                    drop(st);
                    let _ = severity_click_weak.update(cx, |_, cx| cx.notify());
                });
        }
        combo = combo
            .child(
                Icon::default()
                    .data(WARN_SVG)
                    .size(px(12.))
                    .text_color(combo_text_color),
            )
            .child(
                div()
                    .text_size(px(widgets::TEXT_SIZE))
                    .line_height(px(widgets::TEXT_LINE_HEIGHT))
                    .text_color(combo_text_color)
                    .child(severity_text.clone()),
            )
            .child(
                Icon::default()
                    .data(widgets::CHEVRON_8_SVG)
                    .size(px(8.))
                    .text_color(combo_text_color),
            );
        detail_children.push(combo.into_any_element());

        if selected != 0 {
            let margin = inspection_margin(&profile, selected);
            let input = if selected == 1 {
                body_input.clone()
            } else {
                subject_input.clone()
            };
            detail_children.push(widgets::label_box(
                elem("right-margin-label"),
                "右边距:",
                1.,
                49.,
                76.,
                16.,
                s,
                if enabled { s.text } else { s.text_disabled },
                widgets::TEXT_SIZE,
            ));
            let index = selected;
            detail_children.push(widgets::spinner_at(
                elem(if selected == 1 {
                    "body-right-margin"
                } else {
                    "subject-right-margin"
                }),
                &input,
                84.,
                40.,
                93.,
                enabled,
                s,
                margin_step(state, &input, weak, index, 1),
                margin_step(state, &input, weak, index, -1),
            ));
            let _ = margin;
        }
        if selected == 1 {
            let show_checked = bool_field(&config, "use_commit_message_margin");
            let show_state = Rc::clone(state);
            let show_weak = weak.clone();
            detail_children.push(widgets::checkbox_row(
                elem("show-right-margin"),
                "显示右边距",
                5.,
                80.,
                show_checked,
                enabled,
                s,
                move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                    {
                        let mut st = show_state.borrow_mut();
                        let next = !bool_field(&st.config, "use_commit_message_margin");
                        set_bool_field(&mut st.config, "use_commit_message_margin", next);
                    }
                    let _ = show_weak.update(cx, |_, cx| cx.notify());
                },
            ));
            let wrap_checked = bool_field(&config, "wrap_when_typing_reaches_right_margin");
            let wrap_state = Rc::clone(state);
            let wrap_weak = weak.clone();
            detail_children.push(widgets::checkbox_row(
                elem("wrap-when-typing"),
                "当输入到达右边距时换行",
                5.,
                109.,
                wrap_checked,
                enabled,
                s,
                move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                    {
                        let mut st = wrap_state.borrow_mut();
                        let next = !bool_field(&st.config, "wrap_when_typing_reaches_right_margin");
                        set_bool_field(
                            &mut st.config,
                            "wrap_when_typing_reaches_right_margin",
                            next,
                        );
                    }
                    let _ = wrap_weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }
        let inner = div()
            .relative()
            .w(px(288.))
            .h(px(132.))
            .children(detail_children);
        let scrollable = {
            let st = details_state.borrow();
            div()
                .id(SharedString::from(elem("inspection-details")))
                .test_support()
                .absolute()
                .left(px(294.))
                .top(px(72.))
                .w(px(288.))
                .h(px(120.))
                .overflow_y_scroll()
                .track_scroll(&st.details_scroll)
                .child(inner)
        };
        let mut details = scrollable;
        if selected == 1 {
            let st = details_state.borrow();
            details = details.child(
                div()
                    .absolute()
                    .left(px(573.))
                    .top(px(74.))
                    .w(px(7.))
                    .h(px(120.))
                    .child(
                        keyide_ui::api::kit::component::scroll::Scrollbar::vertical(
                            &st.details_scroll,
                        )
                        .mode(keyide_ui::api::kit::component::scroll::ScrollbarMode::Always)
                        .styles(|styles| {
                            styles
                                .track(|track| {
                                    track
                                        .bg(keyide_ui::api::kit::Hsla::transparent_black())
                                        .width(px(7.))
                                })
                                .thumb(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .radius(px(3.5))
                                        .min_length(px(24.))
                                })
                                .thumb_hover(|thumb| {
                                    thumb
                                        .bg(s.scrollbar_thumb)
                                        .width(px(7.))
                                        .radius(px(3.5))
                                        .min_length(px(24.))
                                })
                        }),
                    ),
            );
        }
        let _ = (details_weak, severity_enabled, severity_menu_open);
        details.into_any_element()
    };
    children.push(detail_content);

    // ------------------------------------------------------------------ 提交前检查分组
    let group1_title = "Commit检查";
    children.push(widgets::label_box(
        elem("commit-checks-title"),
        group1_title,
        0.,
        217.,
        220.,
        16.,
        s,
        s.text,
        widgets::TEXT_SIZE,
    ));
    let line1_x = text_width(group1_title) + 8.;
    children.push(
        div()
            .id(elem("commit-checks-line"))
            .test_support()
            .absolute()
            .left(px(line1_x))
            .top(px(227.))
            .w(px((PAGE_WIDTH - line1_x).max(0.)))
            .h(px(1.))
            .bg(s.menu_border)
            .into_any_element(),
    );

    let group2_title = "高级 Commit 检查";
    children.push(widgets::label_box(
        elem("advanced-checks-title"),
        group2_title,
        0.,
        411.,
        240.,
        16.,
        s,
        s.text,
        widgets::TEXT_SIZE,
    ));
    let line2_x = text_width(group2_title) + 8.;
    children.push(
        div()
            .id(elem("advanced-checks-line"))
            .test_support()
            .absolute()
            .left(px(line2_x))
            .top(px(421.))
            .w(px((PAGE_WIDTH - line2_x).max(0.)))
            .h(px(1.))
            .bg(s.menu_border)
            .into_any_element(),
    );

    let push_checkbox = |children: &mut Vec<AnyElement>,
                         id: String,
                         label: String,
                         y: f32,
                         field: &'static str,
                         checked: bool| {
        let click_state = Rc::clone(state);
        let click_weak = weak.clone();
        children.push(widgets::checkbox_row(
            id,
            label,
            24.,
            y,
            checked,
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                {
                    let mut st = click_state.borrow_mut();
                    let next = !bool_field(&st.config, field);
                    set_bool_field(&mut st.config, field, next);
                }
                let _ = click_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    };

    push_checkbox(
        &mut children,
        elem("reformat"),
        "重新设置代码格式(&R)".to_string(),
        247.,
        "reformat_before_commit",
        bool_field(&config, "reformat_before_commit"),
    );
    push_checkbox(
        &mut children,
        elem("rearrange"),
        "重新整理代码(&N)".to_string(),
        276.,
        "rearrange_before_commit",
        bool_field(&config, "rearrange_before_commit"),
    );
    push_checkbox(
        &mut children,
        elem("optimize-imports"),
        "优化 import(&O)".to_string(),
        305.,
        "optimize_imports_before_commit",
        bool_field(&config, "optimize_imports_before_commit"),
    );

    // Cleanup + profile 链接
    let cleanup_profile = str_field(&config, "cleanup_profile").map(str::to_string);
    let cleanup_label = match cleanup_profile.as_deref() {
        Some(name) => format!("使用 '{name}' 配置文件清理(&L)"),
        None => "清理(&L)".to_string(),
    };
    push_checkbox(
        &mut children,
        elem("cleanup"),
        cleanup_label.clone(),
        334.,
        "cleanup_before_commit",
        bool_field(&config, "cleanup_before_commit"),
    );
    let link_x = 48. + text_width(&cleanup_label) + 6.;
    {
        let link_state = Rc::clone(state);
        let link_weak = weak.clone();
        children.push(link_at(
            elem("cleanup-profile-link"),
            "选择配置文件".to_string(),
            link_x,
            334.,
            s,
            move |_: &ClickEvent, _, cx| {
                {
                    let mut st = link_state.borrow_mut();
                    st.menu = if st.menu == Some(MenuKind::CleanupProfile) {
                        None
                    } else {
                        Some(MenuKind::CleanupProfile)
                    };
                }
                let _ = link_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    push_checkbox(
        &mut children,
        elem("update-copyright"),
        "更新版权".to_string(),
        363.,
        "update_copyright",
        bool_field(&config, "update_copyright"),
    );

    // Analyze code + profile 链接
    let analyze_profile = str_field(&config, "code_smells_profile").map(str::to_string);
    let analyze_label = match analyze_profile.as_deref() {
        Some(name) => format!("使用 '{name}' 配置文件分析代码(&A)"),
        None => "分析代码(&A)".to_string(),
    };
    push_checkbox(
        &mut children,
        elem("analyze-code"),
        analyze_label.clone(),
        441.,
        "analyze_code_before_commit",
        bool_field(&config, "analyze_code_before_commit"),
    );
    let analyze_link_x = 48. + text_width(&analyze_label) + 6.;
    {
        let link_state = Rc::clone(state);
        let link_weak = weak.clone();
        children.push(link_at(
            elem("analyze-profile-link"),
            "选择配置文件".to_string(),
            analyze_link_x,
            441.,
            s,
            move |_: &ClickEvent, _, cx| {
                {
                    let mut st = link_state.borrow_mut();
                    st.menu = if st.menu == Some(MenuKind::AnalyzeProfile) {
                        None
                    } else {
                        Some(MenuKind::AnalyzeProfile)
                    };
                }
                let _ = link_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    // Check TODO + Configure 链接
    let todo_filter = str_field(&config, "todo_filter_name").map(str::to_string);
    let todo_label = match todo_filter.as_deref() {
        Some(name) => format!("检查 TODO (筛选器: {name})"),
        None => "检查 TODO".to_string(),
    };
    push_checkbox(
        &mut children,
        elem("check-todo"),
        todo_label.clone(),
        470.,
        "check_todo",
        bool_field(&config, "check_todo"),
    );
    let todo_link_x = 48. + text_width(&todo_label) + 6.;
    {
        let link_state = Rc::clone(state);
        let link_weak = weak.clone();
        children.push(link_at(
            elem("todo-configure-link"),
            "配置".to_string(),
            todo_link_x,
            470.,
            s,
            move |_: &ClickEvent, _, cx| {
                {
                    let mut st = link_state.borrow_mut();
                    st.menu = if st.menu == Some(MenuKind::Todo) {
                        None
                    } else {
                        Some(MenuKind::Todo)
                    };
                }
                let _ = link_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    // Run Configuration + Choose configuration 链接
    let run_name = str_field(&config, "run_configuration_name").map(str::to_string);
    let run_label = match run_name.as_deref() {
        Some(name) => format!("运行 '{name}'"),
        None => "运行配置".to_string(),
    };
    push_checkbox(
        &mut children,
        elem("run-configuration"),
        run_label.clone(),
        499.,
        "run_configuration_enabled",
        bool_field(&config, "run_configuration_enabled"),
    );
    let run_link_x = 48. + text_width(&run_label) + 6.;
    {
        let link_state = Rc::clone(state);
        let link_weak = weak.clone();
        children.push(link_at(
            elem("run-configuration-link"),
            "选择配置".to_string(),
            run_link_x,
            499.,
            s,
            move |_: &ClickEvent, _, cx| {
                {
                    let mut st = link_state.borrow_mut();
                    st.menu = if st.menu == Some(MenuKind::RunConfiguration) {
                        None
                    } else {
                        Some(MenuKind::RunConfiguration)
                    };
                }
                let _ = link_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    children.push(
        div()
            .id(elem("checks-separator"))
            .test_support()
            .absolute()
            .left(px(24.))
            .top(px(528.))
            .w(px(PAGE_WIDTH - 24.))
            .h(px(1.))
            .bg(s.menu_border)
            .into_any_element(),
    );
    push_checkbox(
        &mut children,
        elem("postpone-slow-checks"),
        "提交完成后运行高级检查".to_string(),
        541.,
        "postpone_slow_checks",
        bool_field(&config, "postpone_slow_checks"),
    );
    children.push(widgets::label_box(
        elem("postpone-comment"),
        "失败的检查不会阻止提交",
        48.,
        564.,
        320.,
        15.,
        s,
        s.text_secondary,
        widgets::SMALL_TEXT_SIZE,
    ));

    // ------------------------------------------------------------------ 弹层
    if let Some(kind) = menu {
        let close_state = Rc::clone(state);
        let close_weak = weak.clone();
        children.push(widgets::popup_backdrop(
            elem("menu-backdrop"),
            PAGE_WIDTH,
            PAGE_HEIGHT,
            move |_: &ClickEvent, _, cx| {
                close_state.borrow_mut().menu = None;
                let _ = close_weak.update(cx, |_, cx| cx.notify());
            },
        ));
        match kind {
            MenuKind::Severity => {
                let current = severity.clone();
                let items = SEVERITIES
                    .iter()
                    .map(|value| MenuItem {
                        id: elem(&format!("severity-option-{value}")),
                        label: severity_label(value).to_string(),
                        selected: current == *value,
                    })
                    .collect();
                let pick_state = Rc::clone(state);
                let pick_weak = weak.clone();
                children.push(widgets::popup_menu(
                    elem("severity-menu"),
                    items,
                    294. + severity_combo_x,
                    104.,
                    110.,
                    s,
                    move |index: usize, _: &mut Window, cx: &mut App| {
                        if let Some(value) = SEVERITIES.get(index) {
                            {
                                let mut st = pick_state.borrow_mut();
                                let selected = st.selected;
                                set_inspection_severity(&mut st.profile, selected, value);
                                st.menu = None;
                            }
                            let _ = pick_weak.update(cx, |_, cx| cx.notify());
                        }
                    },
                ));
            }
            MenuKind::CleanupProfile | MenuKind::AnalyzeProfile => {
                let is_cleanup = kind == MenuKind::CleanupProfile;
                let current = if is_cleanup {
                    cleanup_profile.clone()
                } else {
                    analyze_profile.clone()
                };
                let link_x = if is_cleanup { link_x } else { analyze_link_x };
                let row_y = if is_cleanup { 334. } else { 441. };
                if current.is_some() {
                    let pick_state = Rc::clone(state);
                    let pick_weak = weak.clone();
                    children.push(widgets::popup_menu(
                        elem("profile-menu"),
                        vec![MenuItem {
                            id: elem("profile-option-default"),
                            label: "使用默认配置文件".to_string(),
                            selected: false,
                        }],
                        link_x,
                        row_y + 20.,
                        180.,
                        s,
                        move |_index, _: &mut Window, cx: &mut App| {
                            {
                                let mut st = pick_state.borrow_mut();
                                if is_cleanup {
                                    set_str_field(&mut st.config, "cleanup_profile", None);
                                    set_bool_field(&mut st.config, "cleanup_profile_local", false);
                                } else {
                                    set_str_field(&mut st.config, "code_smells_profile", None);
                                    set_bool_field(
                                        &mut st.config,
                                        "code_smells_profile_local",
                                        false,
                                    );
                                }
                                st.menu = None;
                            }
                            let _ = pick_weak.update(cx, |_, cx| cx.notify());
                        },
                    ));
                } else {
                    children.push(empty_popup(
                        &elem("profile-menu"),
                        "没有可用的配置文件",
                        link_x,
                        row_y + 20.,
                        180.,
                        s,
                    ));
                }
            }
            MenuKind::Todo => {
                if todo_filter.is_some() {
                    let pick_state = Rc::clone(state);
                    let pick_weak = weak.clone();
                    children.push(widgets::popup_menu(
                        elem("todo-menu"),
                        vec![MenuItem {
                            id: elem("todo-option-clear"),
                            label: "清除筛选器".to_string(),
                            selected: false,
                        }],
                        todo_link_x,
                        490.,
                        160.,
                        s,
                        move |_index, _: &mut Window, cx: &mut App| {
                            {
                                let mut st = pick_state.borrow_mut();
                                set_str_field(&mut st.config, "todo_filter_name", None);
                                st.menu = None;
                            }
                            let _ = pick_weak.update(cx, |_, cx| cx.notify());
                        },
                    ));
                } else {
                    children.push(empty_popup(
                        &elem("todo-menu"),
                        "没有可用的筛选器",
                        todo_link_x,
                        490.,
                        160.,
                        s,
                    ));
                }
            }
            MenuKind::RunConfiguration => {
                let configs: Vec<(String, String)> = project
                    .map(|project| {
                        project
                            .run_manager()
                            .configurations()
                            .configurations
                            .into_iter()
                            .map(|entry| (entry.id, entry.name))
                            .collect()
                    })
                    .unwrap_or_default();
                if configs.is_empty() {
                    children.push(empty_popup(
                        &elem("run-configuration-menu"),
                        "没有可用的运行配置",
                        run_link_x,
                        519.,
                        200.,
                        s,
                    ));
                } else {
                    let current_id = str_field(&config, "run_configuration_id").unwrap_or("");
                    let items: Vec<MenuItem> = configs
                        .iter()
                        .map(|(id, name)| MenuItem {
                            id: elem(&format!("run-configuration-option-{id}")),
                            label: name.clone(),
                            selected: id == current_id,
                        })
                        .collect();
                    let pick_state = Rc::clone(state);
                    let pick_weak = weak.clone();
                    children.push(widgets::popup_menu(
                        elem("run-configuration-menu"),
                        items,
                        run_link_x,
                        519.,
                        200.,
                        s,
                        move |index: usize, _: &mut Window, cx: &mut App| {
                            let Some((id, name)) = configs.get(index).cloned() else {
                                return;
                            };
                            {
                                let mut st = pick_state.borrow_mut();
                                set_bool_field(&mut st.config, "run_configuration_enabled", true);
                                set_str_field(&mut st.config, "run_configuration_id", Some(&id));
                                set_str_field(
                                    &mut st.config,
                                    "run_configuration_name",
                                    Some(&name),
                                );
                                st.menu = None;
                            }
                            let _ = pick_weak.update(cx, |_, cx| cx.notify());
                        },
                    ));
                }
            }
        }
    }

    let _ = details_weak;
    let _ = severity_menu_open;
    div()
        .relative()
        .w(px(PAGE_WIDTH))
        .h(px(PAGE_HEIGHT))
        .children(children)
        .into_any_element()
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let _ = keys().register(init.settings.as_ref());
    let (config, profile) = load_persisted(init.settings.as_ref());
    let body_margin = inspection_margin(&profile, 1).to_string();
    let subject_margin = inspection_margin(&profile, 2).to_string();
    let state = Rc::new(RefCell::new(CommitUiState {
        config_saved: config.clone(),
        config,
        profile_saved: profile.clone(),
        profile,
        selected: 0,
        focused: false,
        menu: None,
        details_scroll: keyide_ui::api::kit::ScrollHandle::new(),
    }));
    let body_input =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(body_margin)));
    let subject_input =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(subject_margin)));
    let sub_state = Rc::clone(&state);
    let sub_body = body_input.clone();
    let sub_weak = cx.weak_entity();
    let body_sub = cx.subscribe(&body_input, move |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = sub_body.read(cx).value().to_string();
            if let Ok(number) = text.parse::<i64>()
                && (0..=10000).contains(&number)
            {
                let mut st = sub_state.borrow_mut();
                if inspection_margin(&st.profile, 1) != number {
                    set_inspection_margin(&mut st.profile, 1, number);
                    drop(st);
                    let _ = sub_weak.update(cx, |_, cx| cx.notify());
                }
            }
        }
    });
    let sub_state2 = Rc::clone(&state);
    let sub_subject2 = subject_input.clone();
    let sub_weak2 = cx.weak_entity();
    let subject_sub = cx.subscribe(&subject_input, move |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = sub_subject2.read(cx).value().to_string();
            if let Ok(number) = text.parse::<i64>()
                && (0..=10000).contains(&number)
            {
                let mut st = sub_state2.borrow_mut();
                if inspection_margin(&st.profile, 2) != number {
                    set_inspection_margin(&mut st.profile, 2, number);
                    drop(st);
                    let _ = sub_weak2.update(cx, |_, cx| cx.notify());
                }
            }
        }
    });
    let weak = cx.weak_entity();
    let spec = build_spec(
        Rc::clone(&state),
        body_input,
        subject_input,
        init.settings.clone(),
        init.project.clone(),
        weak,
        vec![body_sub, subject_sub],
    );
    Box::new(FormPageModule::new(window, cx, init, spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_configuration_and_profile_schema_validate_and_normalize() {
        let config = default_configuration();
        assert!(validate_configuration(&config).is_ok());
        let normalized = normalize_configuration(&json!({"reformat_before_commit": true}));
        assert_eq!(normalized["reformat_before_commit"], json!(true));
        assert_eq!(normalized["analyze_code_before_commit"], json!(true));
        assert!(validate_configuration(&json!({"reformat_before_commit": 1})).is_err());
        assert!(validate_configuration(&json!({"run_configuration_id": "a"})).is_err());
        assert!(
            validate_configuration(
                &json!({"run_configuration_id": "a", "run_configuration_name": "A"})
            )
            .is_ok()
        );
        let profile = default_profile();
        assert!(validate_profile(&profile).is_ok());
        assert_eq!(inspection_margin(&profile, 1), 72);
        assert_eq!(inspection_severity(&profile, 0), "warning");
        assert!(!inspection_enabled(&profile, 0));
        let mut bad = profile.clone();
        bad["inspections"]["body_limit"]["severity"] = json!("fatal");
        assert!(validate_profile(&bad).is_err());
        bad = profile.clone();
        bad["inspections"]["subject_limit"]["right_margin"] = json!(10001);
        assert!(validate_profile(&bad).is_err());
        bad = profile.clone();
        bad["inspections"]["subject_body_separation"]["enabled"] = json!("true");
        assert!(validate_profile(&bad).is_err());
        let normalized = normalize_profile(&json!({
            "inspections": {"body_limit": {"enabled": true, "right_margin": 80}}
        }));
        assert!(inspection_enabled(&normalized, 1));
        assert_eq!(inspection_margin(&normalized, 1), 80);
        assert_eq!(inspection_margin(&normalized, 2), 72);
        assert_eq!(severity_label("weak_warning"), "弱警告");
    }
}
