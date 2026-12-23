//! 设置窗口「更改列表 / Changelists」页（`vcs.changelist`，Version Control 子页）。
//!
//! 机制/行为/文案参考 IDEA Community（Apache-2.0）`ChangelistConflictConfigurable.kt`、
//! `VcsApplicationSettings.java`、`VcsConfiguration.java`、`ChangelistConflictTracker.java`
//! 与 `.scratch/specs/vcs-changelist.md`；几何对照 `.scratch/idea-ref/settings/vcs.changelist.png`
//! （884×692 真实参考，页面原区 596×540）。
//!
//! 持久化（raw key + schema 校验，前缀 `idea.settings.vcs.changelist`）：
//! - Application：`create_changelists_automatically`（bool 默认 false）、
//!   `enable_partial_changelists`（bool 默认 true）；
//! - Project：`remove_empty_inactive_changelists`（枚举 SHOW_CONFIRMATION /
//!   DO_NOTHING_SILENTLY / DO_ACTION_SILENTLY，默认 SHOW_CONFIRMATION）、
//!   `highlight_non_active_changelist`（bool 默认 false）、`show_dialog`（bool 默认 false）、
//!   `highlight_conflicts`（bool 默认 true）、`ignored_conflicts`（字符串数组默认 []）。
//!
//! 启用态由真实数据源计算：有活动 VCS（provider `can_handle(project.root())`）且已保存
//! `enable_partial_changelists=true` 时 `can_track=false`（Git 支持 partial changelists），
//! 复现 IDEA 截图中 Conflicts 组禁用；草稿改动不提前改变启用态，Apply 后按新基线重算。
//!
//! 运行时未接线（仅持久化/真实控件）：无冲突跟踪器/文件状态高亮/编辑器通知联动、
//! 无 `LineStatusTrackerManager` partial-changelist 运行时、无空停用列表自动清理；
//! `ignored_conflicts` 无自动写入方，Clear 仅清空持久化列表。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use keyide_platform::application::{Application, Project};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};
use keyide_ui::api::design::Settings;
use keyide_ui::api::kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};

use keyide_ui::api::settings::pages::SettingsPagesHost as IdeaSettingsPages;
use keyide_ui::api::settings::pages::raw_keys::RawKeySet;
use keyide_ui::api::settings::pages::widgets;
use keyide_ui::api::settings::ui::page_module::{PageInitContext, SettingsPageModule};

const PAGE_ID: &str = "vcs.changelist";
const PREFIX: &str = "idea.settings.vcs.changelist";
const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const KEY_CREATE: &str = "create_changelists_automatically";
const KEY_PARTIAL: &str = "enable_partial_changelists";
const KEY_REMOVE_EMPTY: &str = "remove_empty_inactive_changelists";
const KEY_HIGHLIGHT_INACTIVE: &str = "highlight_non_active_changelist";
const KEY_SHOW_DIALOG: &str = "show_dialog";
const KEY_HIGHLIGHT_CONFLICTS: &str = "highlight_conflicts";
const KEY_IGNORED: &str = "ignored_conflicts";

const REMOVE_EMPTY_VALUES: &[&str] = &[
    "SHOW_CONFIRMATION",
    "DO_NOTHING_SILENTLY",
    "DO_ACTION_SILENTLY",
];
const REMOVE_EMPTY_LABELS: &[(&str, &str)] = &[
    ("SHOW_CONFIRMATION", "显示选项"),
    ("DO_NOTHING_SILENTLY", "不执行任何操作"),
    ("DO_ACTION_SILENTLY", "无提示移除"),
];

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .bool(KEY_CREATE, SettingScope::Application, false)
        .bool(KEY_PARTIAL, SettingScope::Application, true)
        .choice(
            KEY_REMOVE_EMPTY,
            SettingScope::Project,
            "SHOW_CONFIRMATION",
            REMOVE_EMPTY_VALUES,
        )
        .bool(KEY_HIGHLIGHT_INACTIVE, SettingScope::Project, false)
        .bool(KEY_SHOW_DIALOG, SettingScope::Project, false)
        .bool(KEY_HIGHLIGHT_CONFLICTS, SettingScope::Project, true)
        .value(
            KEY_IGNORED,
            SettingScope::Project,
            json!([]),
            |value| match value.as_array() {
                Some(items) if items.iter().all(Value::is_string) => Ok(()),
                Some(_) => Err("已忽略冲突需要字符串数组".to_string()),
                None => Err("已忽略冲突需要数组".to_string()),
            },
        )
}

struct ChangelistState {
    values: BTreeMap<String, Value>,
    baseline: BTreeMap<String, Value>,
    should_clear: bool,
    combo_open: bool,
}

impl ChangelistState {
    fn new(loaded: BTreeMap<String, Value>) -> Self {
        Self {
            values: loaded.clone(),
            baseline: loaded,
            should_clear: false,
            combo_open: false,
        }
    }

    fn bool_value(&self, key: &str) -> bool {
        self.values
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn remove_empty(&self) -> &str {
        self.values
            .get(KEY_REMOVE_EMPTY)
            .and_then(Value::as_str)
            .unwrap_or("SHOW_CONFIRMATION")
    }

    fn ignored(&self) -> Vec<String> {
        if self.should_clear {
            return Vec::new();
        }
        self.values
            .get(KEY_IGNORED)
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

    fn effective_values(&self) -> BTreeMap<String, Value> {
        let mut values = self.values.clone();
        if self.should_clear {
            values.insert(KEY_IGNORED.to_string(), json!([]));
        }
        values
    }

    fn is_dirty(&self) -> bool {
        self.effective_values() != self.baseline
    }
}

fn project_has_active_vcs(application: Option<&Application>, project: Option<&Project>) -> bool {
    let (Some(application), Some(project)) = (application, project) else {
        return false;
    };
    let Some(root) = project.root() else {
        return false;
    };
    keyide_platform::vcs::providers(application)
        .iter()
        .any(|provider| provider.can_handle(root))
}

/// `can_track`：与 IDEA 默认 Git + partial changelist 能力一致，活动 VCS 使用已保存的
/// partial 开关时禁用冲突跟踪相关控件。
fn can_track_conflicts(persisted_partial: bool, active_vcs: bool) -> bool {
    !active_vcs || !persisted_partial
}

fn remove_empty_label(value: &str) -> &'static str {
    REMOVE_EMPTY_LABELS
        .iter()
        .find(|(id, _)| *id == value)
        .map(|(_, label)| *label)
        .unwrap_or("显示选项")
}

pub(super) struct VcsChangelistModule {
    state: Rc<RefCell<ChangelistState>>,
    application: Option<Application>,
    project: Option<Project>,
    settings: Option<SettingsService>,
    register_error: Option<String>,
}

impl SettingsPageModule<IdeaSettingsPages> for VcsChangelistModule {
    fn page_id(&self) -> &'static str {
        PAGE_ID
    }

    fn factory_key(&self) -> &'static str {
        PAGE_ID
    }

    fn key_prefix(&self) -> &'static str {
        PREFIX
    }

    fn is_dirty(&self, _host: &IdeaSettingsPages, _cx: &App) -> bool {
        self.state.borrow().is_dirty()
    }

    fn validate(&self, _host: &IdeaSettingsPages, _cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        keys().validate_all(&self.state.borrow().effective_values())
    }

    fn build_updates(
        &self,
        _host: &IdeaSettingsPages,
        _cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        let state = self.state.borrow();
        keys().build_updates(&state.effective_values(), &state.baseline)
    }

    fn mark_saved(&mut self, _host: &mut IdeaSettingsPages, _cx: &mut Context<IdeaSettingsPages>) {
        let mut state = self.state.borrow_mut();
        let effective = state.effective_values();
        state.values = effective.clone();
        state.baseline = effective;
        state.should_clear = false;
        state.combo_open = false;
    }

    fn discard(
        &mut self,
        _host: &mut IdeaSettingsPages,
        _window: &mut Window,
        cx: &mut Context<IdeaSettingsPages>,
    ) {
        let loaded = keys().load_all(self.settings.as_ref());
        *self.state.borrow_mut() = ChangelistState::new(loaded);
        cx.notify();
    }

    fn render(
        &self,
        _host: &IdeaSettingsPages,
        _node: &keyide_ui::api::settings::ui::tree::TreeNode,
        s: &Settings,
        cx: &mut Context<IdeaSettingsPages>,
    ) -> AnyElement {
        let state = Rc::clone(&self.state);
        let weak = cx.weak_entity();
        let active_vcs = project_has_active_vcs(self.application.as_ref(), self.project.as_ref());
        let conflict_section_present = self.project.is_some();
        let persisted_partial = state
            .borrow()
            .baseline
            .get(KEY_PARTIAL)
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let can_track = can_track_conflicts(persisted_partial, active_vcs);
        let change_lists_enabled = true;
        let snapshot = state.borrow();
        let ignored = snapshot.ignored();
        let combo_open = snapshot.combo_open && change_lists_enabled;

        let mut page = div()
            .id("settings-vcs-changelist-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT));

        // 顶部两项（Application 级设置）。
        {
            let st = Rc::clone(&state);
            let weak = weak.clone();
            page = page.child(widgets::checkbox_row(
                "settings-vcs-changelist-create",
                "自动创建更改列表(&A)",
                0.,
                0.,
                snapshot.bool_value(KEY_CREATE),
                change_lists_enabled,
                s,
                move |_: &ClickEvent, _, cx| {
                    let current = st.borrow().bool_value(KEY_CREATE);
                    st.borrow_mut()
                        .values
                        .insert(KEY_CREATE.to_string(), Value::Bool(!current));
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }
        {
            let st = Rc::clone(&state);
            let weak = weak.clone();
            page = page.child(widgets::checkbox_row(
                "settings-vcs-changelist-partial",
                "允许将一个文件中的更改放入不同的更改列表(&P)",
                0.,
                29.,
                snapshot.bool_value(KEY_PARTIAL),
                change_lists_enabled,
                s,
                move |_: &ClickEvent, _, cx| {
                    let current = st.borrow().bool_value(KEY_PARTIAL);
                    st.borrow_mut()
                        .values
                        .insert(KEY_PARTIAL.to_string(), Value::Bool(!current));
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }

        // 停用更改列表组。
        let inactive_title_color = if change_lists_enabled {
            s.text
        } else {
            s.text_disabled
        };
        page = page
            .child(widgets::label_box(
                "settings-vcs-changelist-inactive-title",
                "停用更改列表",
                1.,
                78.,
                220.,
                16.,
                s,
                inactive_title_color,
                13.,
            ))
            .child(widgets::separator_line(
                "settings-vcs-changelist-inactive-line",
                114.,
                87.,
                482.,
                s,
            ));
        {
            let st = Rc::clone(&state);
            let weak = weak.clone();
            page = page.child(widgets::checkbox_row(
                "settings-vcs-changelist-highlight-inactive",
                "高亮显示停用更改列表中的文件(&I)",
                24.,
                107.,
                snapshot.bool_value(KEY_HIGHLIGHT_INACTIVE),
                change_lists_enabled,
                s,
                move |_: &ClickEvent, _, cx| {
                    let current = st.borrow().bool_value(KEY_HIGHLIGHT_INACTIVE);
                    st.borrow_mut()
                        .values
                        .insert(KEY_HIGHLIGHT_INACTIVE.to_string(), Value::Bool(!current));
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }
        {
            let st = Rc::clone(&state);
            let weak = weak.clone();
            page = page.child(widgets::checkbox_row(
                "settings-vcs-changelist-show-dialog",
                "试图编辑停用更改列表中的文件时显示对话框(&D)",
                24.,
                136.,
                snapshot.bool_value(KEY_SHOW_DIALOG),
                change_lists_enabled && can_track,
                s,
                move |_: &ClickEvent, _, cx| {
                    let current = st.borrow().bool_value(KEY_SHOW_DIALOG);
                    st.borrow_mut()
                        .values
                        .insert(KEY_SHOW_DIALOG.to_string(), Value::Bool(!current));
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
            ));
        }
        let combo_label = remove_empty_label(snapshot.remove_empty());
        page = page
            .child(widgets::label_box(
                "settings-vcs-changelist-remove-empty-label",
                "当空更改列表变为停用状态时:",
                24.,
                165.,
                260.,
                28.,
                s,
                if change_lists_enabled {
                    s.text
                } else {
                    s.text_disabled
                },
                13.,
            ))
            .child(widgets::combo_at(
                "settings-vcs-changelist-remove-empty",
                combo_label,
                None,
                290.,
                165.,
                136.,
                change_lists_enabled,
                s,
                {
                    let st = Rc::clone(&state);
                    let weak = weak.clone();
                    move |_: &ClickEvent, _, cx| {
                        let mut state = st.borrow_mut();
                        state.combo_open = !state.combo_open;
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ));

        // 冲突组（仅真实工程存在时渲染；整组受 can_track 控制）。
        if conflict_section_present {
            let conflict_enabled = change_lists_enabled && can_track;
            let title_color = if conflict_enabled {
                s.text
            } else {
                s.text_disabled
            };
            page = page
                .child(widgets::label_box(
                    "settings-vcs-changelist-conflicts-title",
                    "冲突",
                    0.,
                    225.,
                    60.,
                    16.,
                    s,
                    title_color,
                    13.,
                ))
                .child(widgets::separator_line(
                    "settings-vcs-changelist-conflicts-line",
                    55.,
                    234.,
                    541.,
                    s,
                ));
            {
                let st = Rc::clone(&state);
                let weak = weak.clone();
                page = page.child(widgets::checkbox_row(
                    "settings-vcs-changelist-highlight-conflicts",
                    "高亮显示存在更改列表冲突的文件(&H)",
                    24.,
                    254.,
                    snapshot.bool_value(KEY_HIGHLIGHT_CONFLICTS),
                    conflict_enabled,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let current = st.borrow().bool_value(KEY_HIGHLIGHT_CONFLICTS);
                        st.borrow_mut()
                            .values
                            .insert(KEY_HIGHLIGHT_CONFLICTS.to_string(), Value::Bool(!current));
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    },
                ));
            }
            page = page.child(widgets::label_box(
                "settings-vcs-changelist-ignored-label",
                "包含忽略冲突的文件:",
                24.,
                291.,
                300.,
                16.,
                s,
                if conflict_enabled {
                    s.text
                } else {
                    s.text_disabled
                },
                13.,
            ));
            let mut list = div()
                .id("settings-vcs-changelist-ignored-list")
                .test_support()
                .absolute()
                .left(px(24.))
                .top(px(314.))
                .w(px(572.))
                .h(px(186.))
                .border_1()
                .border_color(s.border)
                .bg(s.content_bg)
                .overflow_hidden();
            if ignored.is_empty() {
                list = list.child(widgets::empty_state_at(
                    "settings-vcs-changelist-empty",
                    "没有忽略的文件",
                    0.,
                    0.,
                    570.,
                    184.,
                    s,
                ));
            } else {
                let mut rows = div()
                    .id("settings-vcs-changelist-list-scroll")
                    .test_support()
                    .size_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col();
                for (index, path) in ignored.iter().enumerate() {
                    rows = rows.child(
                        div()
                            .id(shared_string_id(&format!(
                                "settings-vcs-changelist-ignored-row-{index}"
                            )))
                            .test_support()
                            .h(px(24.))
                            .w_full()
                            .flex_none()
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .aria_label(path.clone())
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(if conflict_enabled {
                                s.text
                            } else {
                                s.text_disabled
                            })
                            .child(path.clone()),
                    );
                }
                list = list.child(rows);
            }
            page = page.child(list);
            let clear_enabled = conflict_enabled && !ignored.is_empty();
            page = page.child(widgets::outline_button_at(
                "settings-vcs-changelist-clear",
                "清除",
                524.,
                512.,
                72.,
                clear_enabled,
                s,
                {
                    let st = Rc::clone(&state);
                    let weak = weak.clone();
                    move |_: &ClickEvent, _, cx| {
                        st.borrow_mut().should_clear = true;
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ));
        }

        // 下拉菜单覆盖层（页面根部最后绘制）。
        if combo_open {
            let st = Rc::clone(&state);
            let weak_backdrop = weak.clone();
            page = page.child(widgets::popup_backdrop(
                "settings-vcs-changelist-menu-backdrop",
                PAGE_WIDTH,
                PAGE_HEIGHT,
                move |_: &ClickEvent, _, cx| {
                    st.borrow_mut().combo_open = false;
                    let _ = weak_backdrop.update(cx, |_, cx| cx.notify());
                },
            ));
            let current = snapshot.remove_empty().to_string();
            let items: Vec<widgets::MenuItem> = REMOVE_EMPTY_LABELS
                .iter()
                .map(|(id, label)| widgets::MenuItem {
                    id: format!("settings-vcs-changelist-remove-empty-option-{id}"),
                    label: (*label).to_string(),
                    selected: *id == current,
                })
                .collect();
            let st = Rc::clone(&state);
            let weak = weak.clone();
            page = page.child(widgets::popup_menu(
                "settings-vcs-changelist-remove-empty-menu",
                items,
                290.,
                197.,
                136.,
                s,
                move |index, _window: &mut Window, cx| {
                    if let Some((id, _)) = REMOVE_EMPTY_LABELS.get(index) {
                        let mut state = st.borrow_mut();
                        state.values.insert(
                            KEY_REMOVE_EMPTY.to_string(),
                            Value::String((*id).to_string()),
                        );
                        state.combo_open = false;
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ));
        }
        page.into_any_element()
    }

    fn debug_value(&self, _host: &IdeaSettingsPages, field: &str) -> Option<String> {
        let state = self.state.borrow();
        Some(match field {
            "create_changelists_automatically" | "enable_partial_changelists" => {
                state.bool_value(field).to_string()
            }
            "remove_empty_inactive_changelists" => state.remove_empty().to_string(),
            "highlight_non_active_changelist" | "show_dialog" | "highlight_conflicts" => {
                state.bool_value(field).to_string()
            }
            "ignored_conflicts" => serde_json_string(&state.ignored()),
            "should_clear" => state.should_clear.to_string(),
            "combo_open" => state.combo_open.to_string(),
            "persisted_partial" => state
                .baseline
                .get(KEY_PARTIAL)
                .and_then(Value::as_bool)
                .unwrap_or(true)
                .to_string(),
            _ => return None,
        })
    }
}

pub(super) fn init_page(
    _window: &mut Window,
    _cx: &mut Context<IdeaSettingsPages>,
    init: PageInitContext,
) -> Box<dyn SettingsPageModule<IdeaSettingsPages>> {
    let register_error = keys().register(init.settings.as_ref()).err();
    let loaded = keys().load_all(init.settings.as_ref());
    Box::new(VcsChangelistModule {
        state: Rc::new(RefCell::new(ChangelistState::new(loaded))),
        application: init.application,
        project: init.project,
        settings: init.settings,
        register_error,
    })
}

fn shared_string_id(value: &str) -> keyide_ui::api::kit::SharedString {
    keyide_ui::api::kit::SharedString::from(value.to_string())
}

fn serde_json_string(values: &[String]) -> String {
    Value::Array(values.iter().cloned().map(Value::String).collect()).to_string()
}
