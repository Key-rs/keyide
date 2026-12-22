//! 设置窗口「目录映射 / Directory Mappings」页（`vcs.mapping`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`VcsMappingConfigurable.kt`、
//! `VcsDirectoryConfigurationPanel.kt`、`VcsMappingConfigurationDialog.kt`、
//! `SuggestedVcsComparator.kt`、`VcsDirectoryMapping.java`、`NewMappings.java`、
//! `VcsSharedProjectSettings.kt` 与 `.scratch/specs/vcs-mapping.md`；
//! 几何对照真实 `.scratch/idea-ref/settings/vcs.mapping.png`（884×692，页面 596×540）。
//!
//! 页面主体走声明式 `FormPageSpec`（自动映射检测复选、说明与校验/稀疏 Apply 由框架承载），
//! 表格/工具栏/添加编辑对话框作为单个声明式 `Custom` 区块，经 `FormPageHooks` 接入统一
//! dirty/validate/updates/mark_saved/reset 生命周期；弹层复用 `widgets::dialog_shell`/
//! `dialog_footer`/`combo_at_compact`/`popup_menu`。
//!
//! 持久化（raw key + schema，前缀 `idea.settings.vcs.mapping`，Project 作用域）：
//! - `directory_mappings`: JSON 数组，元素 `{directory, vcs}`，默认 `[]`；存储时目录做
//!   `\`→`/` + 连续斜杠折叠归一化，同目录后写覆盖，按 directory 字符串排序；空 directory
//!   表示 `<项目>`，空 vcs 表示 `<无>`，vcs 存 provider id（Git = `git`）。
//! - `detect_automatically`: bool，默认 `true`。
//!
//! keyide 未建模 VCS root settings / 未注册根检测 / scope filter / 项目信任状态，
//! 因此不放置空壳控件或伪造状态；对话框仅编辑真实持久化的目录与 VCS。

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use keyide_platform::application::{Application, Project};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_platform::vcs;
use keyide_ui::api::kit::component::input::{InputEvent, InputState};
use keyide_ui::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, IntoElement, ParentElement as _,
    SharedString, Styled as _, Subscription, Window, div, px,
};

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::form::{
    FormPageHooks, FormPageModule, FormPageSpec, FormRow, FormView,
};
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::pages::widgets::{self, DialogButtonSpec, MenuItem};
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.mapping";
const PREFIX: &str = "idea.settings.vcs.mapping";
const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const KEY_MAPPINGS: &str = "directory_mappings";
const KEY_DETECT: &str = "detect_automatically";

const TABLE_W: f32 = 596.;
const TABLE_H: f32 = 472.;
const TOOLBAR_H: f32 = 25.;
const HEADER_H: f32 = 25.;
const ROW_H: f32 = 34.;

const DIALOG_PANEL_W: f32 = 525.;
const DIALOG_PANEL_H: f32 = 236.;
const DIALOG_PANEL_X: f32 = 35.;
const DIALOG_PANEL_Y: f32 = 151.;

const EMPTY_TEXT: &str = "没有要显示的内容";
const PROJECT_MAPPING_LABEL: &str = "<项目>";
const NONE_VCS_LABEL: &str = "<无>";
const PROJECT_COMMENT: &str =
    "<项目> - 所有模块的内容根、项目基目录的所有直接后代以及 .idea 目录内容";

fn key_of(field: &str) -> String {
    format!("{PREFIX}.{field}")
}

fn validate_mappings(value: &Value) -> Result<(), String> {
    let Some(items) = value.as_array() else {
        return Err("目录映射必须为数组".to_string());
    };
    for item in items {
        let Some(object) = item.as_object() else {
            return Err("目录映射项必须为对象".to_string());
        };
        if !matches!(object.get("directory"), Some(Value::String(_))) {
            return Err("目录映射项 directory 必须为字符串".to_string());
        }
        if !matches!(object.get("vcs"), Some(Value::String(_))) {
            return Err("目录映射项 vcs 必须为字符串".to_string());
        }
    }
    Ok(())
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .value(
            KEY_MAPPINGS,
            SettingScope::Project,
            Value::Array(Vec::new()),
            validate_mappings,
        )
        .bool(KEY_DETECT, SettingScope::Project, true)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MappingEntry {
    directory: String,
    vcs: String,
}

/// FileUtil.normalize：`\`→`/` 并折叠连续斜杠，保留 UNC `//` 前缀。
fn normalize_directory(path: &str) -> String {
    let slashes = path.replace('\\', "/");
    let (prefix, rest) = if let Some(rest) = slashes.strip_prefix("//") {
        ("//", rest)
    } else {
        ("", slashes.as_str())
    };
    let mut out = String::with_capacity(slashes.len());
    let mut previous_slash = false;
    for ch in rest.chars() {
        if ch == '/' {
            if previous_slash {
                continue;
            }
            previous_slash = true;
        } else {
            previous_slash = false;
        }
        out.push(ch);
    }
    format!("{prefix}{out}")
}

/// NewMappings 语义：归一化目录 → 同目录保留最后一个 → 按 directory 字符串排序。
fn normalize_entries(entries: Vec<MappingEntry>) -> Vec<MappingEntry> {
    let mut seen = HashSet::new();
    let mut kept_reversed = Vec::new();
    for mut entry in entries.into_iter().rev() {
        entry.directory = normalize_directory(&entry.directory);
        if seen.insert(entry.directory.clone()) {
            kept_reversed.push(entry);
        }
    }
    kept_reversed.reverse();
    kept_reversed.sort_by(|left, right| left.directory.cmp(&right.directory));
    kept_reversed
}

fn parse_entries(value: &Value) -> Vec<MappingEntry> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let object = item.as_object()?;
            let directory = object.get("directory")?.as_str()?.to_string();
            let vcs = object.get("vcs")?.as_str()?.to_string();
            Some(MappingEntry { directory, vcs })
        })
        .collect()
}

fn entries_value(entries: &[MappingEntry]) -> Value {
    Value::Array(
        entries
            .iter()
            .map(|entry| {
                json!({
                    "directory": entry.directory,
                    "vcs": entry.vcs,
                })
            })
            .collect(),
    )
}

fn load_mappings(settings: Option<&SettingsService>) -> Vec<MappingEntry> {
    let raw = settings
        .and_then(|service| service.get_raw(&key_of(KEY_MAPPINGS)).ok())
        .filter(|value| validate_mappings(value).is_ok())
        .unwrap_or_else(|| Value::Array(Vec::new()));
    normalize_entries(parse_entries(&raw))
}

fn trim_display_slashes(path: &str) -> &str {
    let mut trimmed = path;
    while trimmed.len() > 1
        && trimmed.ends_with('/')
        && !trimmed.ends_with(":/")
        && !trimmed.ends_with("//")
    {
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    trimmed
}

/// Windows 上 IDEA 显示系统分隔符（与参考图 `D:\...` 一致）。
fn system_display(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

fn display_directory(directory: &str, base_normalized: &str, base_display: &str) -> String {
    if directory.is_empty() {
        return PROJECT_MAPPING_LABEL.to_string();
    }
    let trimmed = trim_display_slashes(directory);
    if !base_normalized.is_empty() {
        let base = trim_display_slashes(base_normalized);
        if trimmed == base {
            return system_display(base_display);
        }
        if let Some(relative) = trimmed
            .strip_prefix(base)
            .and_then(|rest| rest.strip_prefix('/'))
            .filter(|rest| !rest.is_empty())
        {
            return format!(
                "{} ({})",
                system_display(relative),
                system_display(base_display)
            );
        }
    }
    system_display(trimmed)
}

fn provider_rank(id: &str, active: Option<&str>) -> u8 {
    if active == Some(id) {
        0
    } else if id == "git" {
        1
    } else {
        2
    }
}

/// IDEA `SuggestedVcsComparator`：active VCS 优先、其次 Git、其余按显示名、最后 `<无>`。
fn vcs_choices(
    application: Option<&Application>,
    project: Option<&Project>,
) -> Vec<(String, String)> {
    let root = project.and_then(Project::root);
    let active_id = match (application, root) {
        (Some(application), Some(root)) => {
            vcs::detect(application, root).map(|provider| provider.id().to_string())
        }
        _ => None,
    };
    let mut choices: Vec<(String, String)> = application
        .map(vcs::providers)
        .unwrap_or_default()
        .into_iter()
        .map(|provider| {
            (
                provider.id().to_string(),
                provider.display_name().to_string(),
            )
        })
        .collect();
    choices.sort_by(|left, right| {
        provider_rank(&left.0, active_id.as_deref())
            .cmp(&provider_rank(&right.0, active_id.as_deref()))
            .then_with(|| left.1.cmp(&right.1))
            .then_with(|| left.0.cmp(&right.0))
    });
    choices.push((String::new(), NONE_VCS_LABEL.to_string()));
    choices
}

fn default_new_vcs(choices: &[(String, String)]) -> String {
    choices
        .iter()
        .find(|(id, _)| !id.is_empty())
        .map(|(id, _)| id.clone())
        .unwrap_or_default()
}

fn display_vcs(vcs: &str, choices: &[(String, String)]) -> String {
    if vcs.is_empty() {
        return NONE_VCS_LABEL.to_string();
    }
    choices
        .iter()
        .find(|(id, _)| id == vcs)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| format!("<未知 VCS> ({vcs})"))
}

fn option_key(id: &str) -> String {
    if id.is_empty() {
        "none".to_string()
    } else {
        id.chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                    ch
                } else {
                    '-'
                }
            })
            .collect()
    }
}

#[derive(Clone)]
struct MappingDialogState {
    editing: Option<usize>,
    vcs: String,
    vcs_menu_open: bool,
    project_selected: bool,
    directory_text: String,
}

struct MappingUiState {
    entries: Vec<MappingEntry>,
    saved: Vec<MappingEntry>,
    selected: Option<usize>,
    dialog: Option<MappingDialogState>,
    base_normalized: String,
    base_display: String,
    choices: Vec<(String, String)>,
}

impl MappingUiState {
    fn normalized_draft(&self) -> Vec<MappingEntry> {
        normalize_entries(self.entries.clone())
    }
}

fn spec_element_id(suffix: &str) -> String {
    format!("settings-vcs-mapping-{suffix}")
}

fn build_spec(
    state: Rc<RefCell<MappingUiState>>,
    directory_input: Entity<InputState>,
    settings: Option<SettingsService>,
    weak: keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    subscription: Subscription,
) -> FormPageSpec {
    let hook_dirty = Rc::clone(&state);
    let hook_updates = Rc::clone(&state);
    let hook_saved = Rc::clone(&state);
    let hook_reset = Rc::clone(&state);
    let settings_for_reset = settings.clone();
    let hooks = FormPageHooks {
        dirty: Some(Rc::new(move || {
            let state = hook_dirty.borrow();
            state.normalized_draft() != state.saved
        })),
        validate: Some(Rc::new(|| Ok(()))),
        updates: Some(Rc::new(move || {
            let state = hook_updates.borrow();
            let normalized = state.normalized_draft();
            if normalized == state.saved {
                Vec::new()
            } else {
                vec![(
                    key_of(KEY_MAPPINGS),
                    SettingScope::Project,
                    entries_value(&normalized),
                )]
            }
        })),
        mark_saved: Some(Rc::new(move || {
            let mut state = hook_saved.borrow_mut();
            let normalized = state.normalized_draft();
            state.entries = normalized.clone();
            state.saved = normalized;
            state.selected = None;
            state.dialog = None;
        })),
        reset: Some(Rc::new(move || {
            let loaded = load_mappings(settings_for_reset.as_ref());
            let mut state = hook_reset.borrow_mut();
            state.entries = loaded.clone();
            state.saved = loaded;
            state.selected = None;
            state.dialog = None;
        })),
        extra_text: None,
    };

    let table_state = Rc::clone(&state);
    let table_weak = weak.clone();
    let dialog_state = Rc::clone(&state);
    let dialog_input = directory_input.clone();
    let dialog_weak = weak;
    let dialog_input_for_table = directory_input.clone();

    FormPageSpec::new(PAGE_ID, PREFIX, PAGE_WIDTH, PAGE_HEIGHT)
        .with_keys(keys())
        .extra_input("dialog_directory", directory_input)
        .extra_subscription(subscription)
        .with_hooks(hooks)
        .row(FormRow::custom(
            "table-region",
            0.,
            0.,
            PAGE_WIDTH,
            PAGE_HEIGHT,
            move |_view: &FormView, s, cx| {
                render_table(&table_state, &dialog_input_for_table, &table_weak, s, cx)
            },
        ))
        .row(FormRow::comment_block(
            "project-comment",
            PROJECT_COMMENT,
            0.,
            479.,
            PAGE_WIDTH,
            30.,
        ))
        .row(FormRow::checkbox(KEY_DETECT, "启用自动映射检测", 0., 523.))
        .row(
            FormRow::custom(
                "dialog-region",
                0.,
                0.,
                PAGE_WIDTH,
                PAGE_HEIGHT,
                move |_view: &FormView, s, cx| {
                    render_dialog(&dialog_state, &dialog_input, &dialog_weak, s, cx)
                },
            )
            .visible_when(move || state.borrow().dialog.is_some()),
        )
}

fn render_table(
    state: &Rc<RefCell<MappingUiState>>,
    directory_input: &Entity<InputState>,
    weak: &keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    s: &keyide_ui::api::design::Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let snapshot = {
        let st = state.borrow();
        (
            st.entries.clone(),
            st.selected,
            st.base_normalized.clone(),
            st.base_display.clone(),
            st.choices.clone(),
        )
    };
    let (entries, selected, base_normalized, base_display, choices) = snapshot;

    let add_state = Rc::clone(state);
    let add_weak = weak.clone();
    let add_choices = choices.clone();
    let add_base = base_display.clone();
    let add_base_norm = base_normalized.clone();
    let add_input = directory_input.clone();
    let on_add = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        let mut st = add_state.borrow_mut();
        let default_directory = if add_base_norm.is_empty() {
            String::new()
        } else {
            add_base.clone()
        };
        let dialog = MappingDialogState {
            editing: None,
            vcs: default_new_vcs(&add_choices),
            vcs_menu_open: false,
            project_selected: default_directory.is_empty(),
            directory_text: default_directory.clone(),
        };
        st.dialog = Some(dialog);
        st.selected = None;
        drop(st);
        add_input.update(cx, |input, cx| {
            input.set_value(SharedString::from(default_directory), window, cx);
        });
        let _ = add_weak.update(cx, |_, cx| cx.notify());
    };
    let remove_state = Rc::clone(state);
    let remove_weak = weak.clone();
    let on_remove = move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
        let mut st = remove_state.borrow_mut();
        if let Some(index) = st.selected
            && index < st.entries.len()
        {
            st.entries.remove(index);
            st.entries = normalize_entries(std::mem::take(&mut st.entries));
            st.selected = None;
            st.dialog = None;
            let _ = remove_weak.update(cx, |_, cx| cx.notify());
        }
    };
    let edit_state = Rc::clone(state);
    let edit_weak = weak.clone();
    let edit_choices = choices.clone();
    let edit_input = directory_input.clone();
    let on_edit = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        let mut st = edit_state.borrow_mut();
        let Some(index) = st.selected.filter(|index| *index < st.entries.len()) else {
            return;
        };
        let entry = st.entries[index].clone();
        let project_selected = entry.directory.is_empty();
        let directory_text = entry.directory.clone();
        st.dialog = Some(MappingDialogState {
            editing: Some(index),
            vcs: if edit_choices.iter().any(|(id, _)| *id == entry.vcs) {
                entry.vcs.clone()
            } else {
                String::new()
            },
            vcs_menu_open: false,
            project_selected,
            directory_text: directory_text.clone(),
        });
        drop(st);
        edit_input.update(cx, |input, cx| {
            input.set_value(SharedString::from(directory_text), window, cx);
        });
        let _ = edit_weak.update(cx, |_, cx| cx.notify());
    };

    let toolbar_children = vec![
        widgets::icon_button(
            spec_element_id("add"),
            "添加",
            widgets::PLUS_SVG,
            1.,
            0.,
            24.,
            24.,
            14.,
            true,
            s,
            on_add,
        ),
        widgets::icon_button(
            spec_element_id("remove"),
            "移除",
            widgets::MINUS_SVG,
            26.,
            0.,
            24.,
            24.,
            14.,
            selected.is_some(),
            s,
            on_remove,
        ),
        widgets::icon_button(
            spec_element_id("edit"),
            "编辑",
            widgets::PENCIL_SVG,
            51.,
            0.,
            24.,
            24.,
            16.,
            selected.is_some(),
            s,
            on_edit,
        ),
    ];

    let mut children = Vec::new();
    children.push(widgets::toolbar(
        spec_element_id("toolbar"),
        0.,
        0.,
        TABLE_W,
        TOOLBAR_H,
        s,
        toolbar_children,
    ));
    children.push(widgets::table_header(
        spec_element_id("header"),
        0.,
        TOOLBAR_H,
        TABLE_W,
        HEADER_H,
        s,
        vec![
            widgets::label_box(
                spec_element_id("header-directory"),
                "目录",
                9.,
                4.5,
                440.,
                16.,
                s,
                s.text,
                13.,
            ),
            widgets::label_box(
                spec_element_id("header-vcs"),
                "VCS",
                527.,
                4.5,
                60.,
                16.,
                s,
                s.text,
                13.,
            ),
        ],
    ));

    if entries.is_empty() {
        children.push(widgets::empty_state_at(
            spec_element_id("empty"),
            EMPTY_TEXT,
            0.,
            TOOLBAR_H + HEADER_H,
            TABLE_W,
            TABLE_H - TOOLBAR_H - HEADER_H,
            s,
        ));
    }

    for (index, entry) in entries.iter().enumerate() {
        let row_state = Rc::clone(state);
        let row_weak = weak.clone();
        let row_id = spec_element_id(&format!("row-{index}"));
        let directory_label = display_directory(&entry.directory, &base_normalized, &base_display);
        let vcs_label = display_vcs(&entry.vcs, &choices);
        children.push(widgets::list_row(
            row_id,
            0.,
            TOOLBAR_H + HEADER_H + ROW_H * index as f32,
            TABLE_W,
            ROW_H,
            selected == Some(index),
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                row_state.borrow_mut().selected = Some(index);
                let _ = row_weak.update(cx, |_, cx| cx.notify());
            },
            vec![
                widgets::label_box(
                    spec_element_id(&format!("row-{index}-directory")),
                    directory_label,
                    7.,
                    10.,
                    500.,
                    16.,
                    s,
                    s.text,
                    13.,
                ),
                widgets::label_box(
                    spec_element_id(&format!("row-{index}-vcs")),
                    vcs_label,
                    527.,
                    10.,
                    64.,
                    16.,
                    s,
                    s.text,
                    13.,
                ),
            ],
        ));
    }
    let _ = cx;
    let mut container = div()
        .relative()
        .w(px(TABLE_W))
        .h(px(TABLE_H))
        .child(widgets::table_box(
            spec_element_id("table"),
            0.,
            0.,
            TABLE_W,
            TABLE_H,
            s,
            Vec::new(),
        ));
    for child in children {
        container = container.child(child);
    }
    container.into_any_element()
}

fn render_dialog(
    state: &Rc<RefCell<MappingUiState>>,
    directory_input: &Entity<InputState>,
    weak: &keyide_ui::api::kit::WeakEntity<IdeaSettingsPages>,
    s: &keyide_ui::api::design::Settings,
    cx: &mut Context<IdeaSettingsPages>,
) -> AnyElement {
    let input_text = directory_input.read(cx).value().to_string();
    {
        let mut st = state.borrow_mut();
        if let Some(dialog) = st.dialog.as_mut()
            && dialog.directory_text != input_text
        {
            dialog.directory_text = input_text.clone();
        }
    }
    let Some((dialog, choices, base_normalized)) = ({
        let st = state.borrow();
        st.dialog
            .clone()
            .map(|dialog| (dialog, st.choices.clone(), st.base_normalized.clone()))
    }) else {
        return div().into_any_element();
    };

    let mut children: Vec<AnyElement> = Vec::new();
    children.push(widgets::label_box(
        spec_element_id("dialog-vcs-label"),
        "版本控制:",
        16.,
        52.,
        84.,
        16.,
        s,
        s.text,
        13.,
    ));
    {
        let toggle_state = Rc::clone(state);
        let toggle_weak = weak.clone();
        children.push(widgets::combo_at_compact(
            spec_element_id("dialog-vcs"),
            display_vcs(&dialog.vcs, &choices),
            104.,
            46.,
            240.,
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                if let Some(dialog) = toggle_state.borrow_mut().dialog.as_mut() {
                    dialog.vcs_menu_open = !dialog.vcs_menu_open;
                }
                let _ = toggle_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    {
        let radio_state = Rc::clone(state);
        let radio_weak = weak.clone();
        children.push(widgets::radio_row(
            spec_element_id("dialog-directory-radio"),
            "目录:",
            16.,
            88.,
            !dialog.project_selected,
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                if let Some(dialog) = radio_state.borrow_mut().dialog.as_mut() {
                    dialog.project_selected = false;
                    dialog.vcs_menu_open = false;
                }
                let _ = radio_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }
    children.push(widgets::input_box(
        spec_element_id("dialog-directory"),
        directory_input,
        "目录",
        104.,
        82.,
        405.,
        28.,
        !dialog.project_selected,
        s,
    ));
    {
        let radio_state = Rc::clone(state);
        let radio_weak = weak.clone();
        let project_description = if base_normalized.is_empty() {
            "项目: 所有模块的内容根，以及项目基目录的所有直接后代".to_string()
        } else {
            "项目: 所有内容根，包括模块和 .idea 目录".to_string()
        };
        children.push(widgets::radio_row(
            spec_element_id("dialog-project-radio"),
            project_description,
            16.,
            122.,
            dialog.project_selected,
            true,
            s,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                if let Some(dialog) = radio_state.borrow_mut().dialog.as_mut() {
                    dialog.project_selected = true;
                    dialog.vcs_menu_open = false;
                }
                let _ = radio_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    let cancel_state = Rc::clone(state);
    let cancel_weak = weak.clone();
    let on_cancel = move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
        cancel_state.borrow_mut().dialog = None;
        let _ = cancel_weak.update(cx, |_, cx| cx.notify());
    };
    let ok_state = Rc::clone(state);
    let ok_input = directory_input.clone();
    let ok_weak = weak.clone();
    let on_ok = move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
        let input_text = ok_input.read(cx).value().to_string();
        let mut st = ok_state.borrow_mut();
        let Some(dialog) = st.dialog.clone() else {
            return;
        };
        let directory = if dialog.project_selected {
            String::new()
        } else {
            normalize_directory(&input_text)
        };
        let entry = MappingEntry {
            directory: directory.clone(),
            vcs: dialog.vcs.clone(),
        };
        match dialog.editing {
            Some(index) if index < st.entries.len() => st.entries[index] = entry,
            _ => st.entries.push(entry),
        }
        st.entries = normalize_entries(std::mem::take(&mut st.entries));
        st.selected = st
            .entries
            .iter()
            .position(|item| item.directory == directory);
        st.dialog = None;
        let _ = ok_weak.update(cx, |_, cx| cx.notify());
    };

    let footer = widgets::dialog_footer(
        DIALOG_PANEL_W,
        DIALOG_PANEL_H,
        None,
        DialogButtonSpec::new(spec_element_id("dialog-ok"), "保存映射", true, true),
        DialogButtonSpec::new(spec_element_id("dialog-cancel"), "取消", true, false),
        s,
        on_ok,
        on_cancel,
    );
    children.extend(footer);

    if dialog.vcs_menu_open {
        let close_state = Rc::clone(state);
        let close_weak = weak.clone();
        children.push(widgets::popup_backdrop(
            spec_element_id("dialog-vcs-menu-backdrop"),
            DIALOG_PANEL_W,
            DIALOG_PANEL_H,
            move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                if let Some(dialog) = close_state.borrow_mut().dialog.as_mut() {
                    dialog.vcs_menu_open = false;
                }
                let _ = close_weak.update(cx, |_, cx| cx.notify());
            },
        ));
        let items: Vec<MenuItem> = choices
            .iter()
            .map(|(id, label)| MenuItem {
                id: spec_element_id(&format!("dialog-vcs-option-{}", option_key(id))),
                label: label.clone(),
                selected: *id == dialog.vcs,
            })
            .collect();
        let pick_state = Rc::clone(state);
        let pick_weak = weak.clone();
        let pick_choices = choices.clone();
        children.push(widgets::popup_menu(
            spec_element_id("dialog-vcs-menu"),
            items,
            104.,
            78.,
            240.,
            s,
            move |index: usize, _window: &mut Window, cx: &mut App| {
                let Some((id, _)) = pick_choices.get(index) else {
                    return;
                };
                if let Some(dialog) = pick_state.borrow_mut().dialog.as_mut() {
                    dialog.vcs = id.clone();
                    dialog.vcs_menu_open = false;
                }
                let _ = pick_weak.update(cx, |_, cx| cx.notify());
            },
        ));
    }

    let backdrop_state = Rc::clone(state);
    let backdrop_weak = weak.clone();
    widgets::dialog_shell(
        spec_element_id("dialog-layer"),
        spec_element_id("dialog-panel"),
        PAGE_WIDTH,
        PAGE_HEIGHT,
        DIALOG_PANEL_X,
        DIALOG_PANEL_Y,
        DIALOG_PANEL_W,
        DIALOG_PANEL_H,
        Some("目录映射"),
        s,
        move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
            let close_dialog = {
                let mut st = backdrop_state.borrow_mut();
                match st.dialog.as_mut() {
                    Some(dialog) if dialog.vcs_menu_open => {
                        dialog.vcs_menu_open = false;
                        false
                    }
                    Some(_) => {
                        st.dialog = None;
                        true
                    }
                    None => false,
                }
            };
            let _ = close_dialog;
            let _ = backdrop_weak.update(cx, |_, cx| cx.notify());
        },
        children,
    )
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let _ = keys().register(init.settings.as_ref());
    let entries = load_mappings(init.settings.as_ref());
    let base_normalized = init
        .project
        .as_ref()
        .and_then(Project::root)
        .map(|root| normalize_directory(&root.display().to_string()))
        .unwrap_or_default();
    let base_display = init
        .project
        .as_ref()
        .and_then(Project::root)
        .map(|root| root.display().to_string())
        .unwrap_or_default();
    let choices = vcs_choices(init.application.as_ref(), init.project.as_ref());
    let state = Rc::new(RefCell::new(MappingUiState {
        saved: entries.clone(),
        entries,
        selected: None,
        dialog: None,
        base_normalized,
        base_display,
        choices,
    }));
    let initial_input = state.borrow().base_display.clone();
    let directory_input =
        cx.new(|cx| InputState::new(window, cx).default_value(SharedString::from(initial_input)));
    let sub_state = Rc::clone(&state);
    let sub_input = directory_input.clone();
    let sub_weak = cx.weak_entity();
    let subscription = cx.subscribe(&directory_input, move |_this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = sub_input.read(cx).value().to_string();
            if let Some(dialog) = sub_state.borrow_mut().dialog.as_mut() {
                dialog.directory_text = text;
            }
            let _ = sub_weak.update(cx, |_, cx| cx.notify());
        }
    });
    let weak = cx.weak_entity();
    let spec = build_spec(
        Rc::clone(&state),
        directory_input,
        init.settings.clone(),
        weak,
        subscription,
    );
    Box::new(FormPageModule::new(window, cx, init, spec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_normalization_dedup_sort_and_display_follow_idea_rules() {
        assert_eq!(normalize_directory(r"a\\b/c\"), "a/b/c/");
        assert_eq!(
            normalize_directory("//server//share///x"),
            "//server/share/x"
        );
        assert_eq!(normalize_directory(r"D:\Work\Repo\"), "D:/Work/Repo/");
        let entries = normalize_entries(vec![
            MappingEntry {
                directory: r"z:\old".into(),
                vcs: "svn".into(),
            },
            MappingEntry {
                directory: r"D:\proj".into(),
                vcs: "git".into(),
            },
            MappingEntry {
                directory: "a".into(),
                vcs: "".into(),
            },
            MappingEntry {
                directory: "D:/proj".into(),
                vcs: "hg".into(),
            },
        ]);
        assert_eq!(
            entries,
            vec![
                MappingEntry {
                    directory: "D:/proj".into(),
                    vcs: "hg".into()
                },
                MappingEntry {
                    directory: "a".into(),
                    vcs: "".into()
                },
                MappingEntry {
                    directory: "z:/old".into(),
                    vcs: "svn".into()
                },
            ]
        );
        assert_eq!(
            display_directory("", "D:/proj", r"D:\proj"),
            PROJECT_MAPPING_LABEL
        );
        assert_eq!(
            display_directory("D:/proj", "D:/proj", r"D:\proj"),
            system_display(r"D:\proj")
        );
        assert_eq!(
            display_directory("D:/proj/sub", "D:/proj", r"D:\proj"),
            format!("sub ({})", system_display(r"D:\proj"))
        );
        assert_eq!(
            display_directory("E:/else", "D:/proj", r"D:\proj"),
            system_display("E:/else")
        );
        assert!(validate_mappings(&json!([{"directory": "", "vcs": "git"}])).is_ok());
        assert!(validate_mappings(&json!([{"directory": 1, "vcs": "git"}])).is_err());
        assert!(validate_mappings(&json!([{"directory": ""}])).is_err());
        assert!(validate_mappings(&json!({})).is_err());
    }

    #[test]
    fn vcs_display_uses_provider_name_or_unknown_fallback() {
        let choices = vec![
            ("git".to_string(), "Git".to_string()),
            (String::new(), NONE_VCS_LABEL.to_string()),
        ];
        assert_eq!(display_vcs("git", &choices), "Git");
        assert_eq!(display_vcs("", &choices), NONE_VCS_LABEL);
        assert_eq!(display_vcs("svn", &choices), "<未知 VCS> (svn)");
        assert_eq!(default_new_vcs(&choices), "git");
        assert_eq!(option_key(""), "none");
    }
}
