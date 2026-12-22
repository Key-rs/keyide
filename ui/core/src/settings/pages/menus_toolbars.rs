//! 设置窗口「菜单与工具栏」页（逐页像素对齐，IDEA Community 2026.3 `CustomizationConfigurable`）。
//!
//! 布局对照 `.scratch/idea-ref/settings/menus-toolbars.png`（884×692，Islands Dark）：
//! 顶部工具栏 y88..115：Add 按钮 (275,88) 72×28、编辑/上移/下移/删除/还原图标按钮、分隔线、
//! 搜索框 (571,88) 294×28；下方树列表框 (272,124) 596×501，边框 #26282C，行高 24px，
//! 首行 Main Menu 选中底 #33353B 圆角 4 (x285..854)，内部 7px 滚动条 x858..864。
//! 选项来自 `CustomizableActionsPanel`：菜单/工具栏根组 23 项、可展开子项、Add 对话框、
//! 自定义项编辑/上移/下移/删除、还原选中/还原全部默认；持久化到
//! `idea.settings.menus-toolbars.{hidden_groups,custom_entries}`。

use std::collections::HashSet;

use crate::api::design::Settings;
use crate::api::kit::component::input::InputState;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;

const PREFIX: &str = keyide_platform::product_settings_key_prefix!("menus-toolbars");
const HIDDEN_KEY: &str = "hidden_groups";
const CUSTOM_KEY: &str = "custom_entries";
/// 自定义项编码分隔符（组名 + 动作名）。
const SEP: char = '\u{1f}';

fn storage_key(key: &str) -> String {
    format!("{PREFIX}.{key}")
}

struct GroupDef {
    title: &'static str,
    has_children: bool,
    children: &'static [&'static str],
}

fn child_display(cx: &App, child: &str) -> String {
    match child.strip_prefix("@i18n:") {
        Some(key) => super::tr(cx, key).to_string(),
        None => child.to_string(),
    }
}

const GROUPS: &[GroupDef] = &[
    GroupDef {
        title: "主菜单",
        has_children: true,
        children: &[
            "文件",
            "编辑",
            "视图",
            "导航",
            "代码",
            "重构",
            "构建",
            "运行",
            "工具",
            "@i18n:settings.menus_toolbars.menu_git",
            "窗口",
            "帮助",
        ],
    },
    GroupDef {
        title: "主工具栏",
        has_children: true,
        children: &["新建会话", "运行", "调试", "搜索", "设置"],
    },
    GroupDef {
        title: "编辑器弹出菜单",
        has_children: true,
        children: &["剪切", "复制", "粘贴", "删除", "在文件中查找"],
    },
    GroupDef {
        title: "编辑器装订区域弹出菜单",
        has_children: true,
        children: &["运行至此", "切换断点", "复制引用"],
    },
    GroupDef {
        title: "编辑器标签页弹出菜单",
        has_children: true,
        children: &["关闭", "关闭其他", "全部关闭"],
    },
    GroupDef {
        title: "项目视图弹出菜单",
        has_children: true,
        children: &["新建", "删除", "重命名", "在路径中查找"],
    },
    GroupDef {
        title: "作用域视图弹出菜单",
        has_children: true,
        children: &["显示成员", "展开全部", "折叠全部"],
    },
    GroupDef {
        title: "导航栏弹出菜单",
        has_children: true,
        children: &["隐藏", "选择性显示"],
    },
    GroupDef {
        title: "导航栏工具栏",
        has_children: true,
        children: &["后退", "前进"],
    },
    GroupDef {
        title: "调试头部更多弹出菜单",
        has_children: true,
        children: &["打印", "导出"],
    },
    GroupDef {
        title: "调试头部工具栏",
        has_children: true,
        children: &["单步跳过", "单步进入", "恢复程序"],
    },
    GroupDef {
        title: "调试监视工具栏",
        has_children: true,
        children: &["添加监视", "删除监视"],
    },
    GroupDef {
        title: "文件历史记录工具栏",
        has_children: true,
        children: &["显示历史记录", "还原"],
    },
    GroupDef {
        title: "浮动代码工具栏",
        has_children: true,
        children: &["提取方法", "内联"],
    },
    GroupDef {
        title: "管理列弹出菜单",
        has_children: true,
        children: &["添加列", "重置列"],
    },
    GroupDef {
        title: "Markdown 编辑器浮动工具栏",
        has_children: true,
        children: &["粗体", "斜体", "链接"],
    },
    GroupDef {
        title: "快速操作弹出工具栏",
        has_children: false,
        children: &[],
    },
    GroupDef {
        title: "运行工具窗口头部更多弹出菜单",
        has_children: false,
        children: &[],
    },
    GroupDef {
        title: "运行工具窗口头部工具栏",
        has_children: true,
        children: &["重新运行", "停止", "显示执行"],
    },
    GroupDef {
        title: "VCS 本地更改工具栏",
        has_children: true,
        children: &["提交", "刷新", "回滚"],
    },
    GroupDef {
        title: "VCS 日志更改浏览器工具栏",
        has_children: true,
        children: &["刷新", "筛选"],
    },
    GroupDef {
        title: "VCS 日志工具栏",
        has_children: true,
        children: &["刷新", "检查分支"],
    },
    GroupDef {
        title: "VCS 操作弹出菜单",
        has_children: true,
        children: &["提交", "更新项目", "拉取", "推送"],
    },
];

const ADDABLE_ACTIONS: &[&str] = &[
    "新建会话",
    "全部保存",
    "设置",
    "搜索",
    "构建",
    "运行",
    "调试",
    "终端",
    "本地历史记录",
];

fn row_id(key: &str) -> String {
    format!("settings-menus-toolbars-row-{key}")
}

/// 菜单与工具栏页草稿状态：隐藏的内置组 + 自定义动作条目（"组\x1f动作"）。
pub(super) struct MenusToolbarsUiState {
    baseline_hidden: Vec<String>,
    hidden: Vec<String>,
    baseline_custom: Vec<String>,
    custom: Vec<String>,
    pub(super) search: Entity<InputState>,
    pub(super) edit_input: Entity<InputState>,
    selected: String,
    expanded: HashSet<String>,
    add_dialog_open: bool,
    restore_menu_open: bool,
    edit_dialog_open: bool,
}

fn decode_array(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn encode_array(items: &[String]) -> Value {
    Value::Array(items.iter().cloned().map(Value::String).collect())
}

pub(super) fn register_schema(settings: Option<&SettingsService>) {
    let Some(settings) = settings else {
        return;
    };
    for key in [HIDDEN_KEY, CUSTOM_KEY] {
        let _ = settings.register_raw(
            storage_key(key),
            super::generic::STORAGE_PREFIX,
            SettingScope::Application,
            Value::Array(Vec::new()),
            |value| {
                if value.is_array() {
                    Ok(())
                } else {
                    Err("需要字符串数组".to_string())
                }
            },
        );
    }
}

impl MenusToolbarsUiState {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
        _application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> Self {
        register_schema(settings);
        let mut hidden = Vec::new();
        let mut custom = Vec::new();
        if let Some(settings) = settings {
            if let Ok(value) = settings.get_raw(&storage_key(HIDDEN_KEY)) {
                hidden = decode_array(&value);
            }
            if let Ok(value) = settings.get_raw(&storage_key(CUSTOM_KEY)) {
                custom = decode_array(&value);
            }
        }
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(""));
        let edit_input = cx.new(|cx| InputState::new(window, cx).placeholder("动作名称"));
        Self {
            baseline_hidden: hidden.clone(),
            baseline_custom: custom.clone(),
            hidden,
            custom,
            search,
            edit_input,
            selected: format!("g:{}", GROUPS[0].title),
            expanded: HashSet::new(),
            add_dialog_open: false,
            restore_menu_open: false,
            edit_dialog_open: false,
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.hidden != self.baseline_hidden || self.custom != self.baseline_custom
    }

    pub(super) fn build_updates(&self) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        if self.hidden != self.baseline_hidden {
            updates.push((
                storage_key(HIDDEN_KEY),
                SettingScope::Application,
                encode_array(&self.hidden),
            ));
        }
        if self.custom != self.baseline_custom {
            updates.push((
                storage_key(CUSTOM_KEY),
                SettingScope::Application,
                encode_array(&self.custom),
            ));
        }
        updates
    }

    pub(super) fn mark_saved(&mut self) {
        self.baseline_hidden = self.hidden.clone();
        self.baseline_custom = self.custom.clone();
    }

    pub(super) fn reload(
        &mut self,
        settings: Option<&SettingsService>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut hidden = Vec::new();
        let mut custom = Vec::new();
        if let Some(settings) = settings {
            if let Ok(value) = settings.get_raw(&storage_key(HIDDEN_KEY)) {
                hidden = decode_array(&value);
            }
            if let Ok(value) = settings.get_raw(&storage_key(CUSTOM_KEY)) {
                custom = decode_array(&value);
            }
        }
        self.hidden = hidden.clone();
        self.custom = custom.clone();
        self.baseline_hidden = hidden;
        self.baseline_custom = custom;
        self.add_dialog_open = false;
        self.restore_menu_open = false;
        self.edit_dialog_open = false;
        let _ = window;
        let _ = cx;
    }

    fn group_of_key(&self, key: &str) -> Option<String> {
        if let Some(title) = key.strip_prefix("g:") {
            return Some(title.to_string());
        }
        if let Some(rest) = key.strip_prefix("c:") {
            return rest.split(':').next().map(str::to_string);
        }
        if let Some(rest) = key.strip_prefix("u:") {
            let index = rest.parse::<usize>().ok()?;
            return self
                .custom
                .get(index)
                .and_then(|entry| entry.split(SEP).next())
                .map(str::to_string);
        }
        None
    }

    fn custom_index(&self, key: &str) -> Option<usize> {
        key.strip_prefix("u:")?.parse::<usize>().ok()
    }

    fn can_edit_selected(&self) -> bool {
        self.custom_index(&self.selected).is_some()
    }

    fn can_move_selected(&self, delta: isize) -> bool {
        let Some(index) = self.custom_index(&self.selected) else {
            return false;
        };
        let Some(entry) = self.custom.get(index) else {
            return false;
        };
        let Some((group, _)) = entry.split_once(SEP) else {
            return false;
        };
        let neighbor = index as isize + delta;
        neighbor >= 0
            && self
                .custom
                .get(neighbor as usize)
                .and_then(|other| other.split_once(SEP))
                .is_some_and(|(other_group, _)| other_group == group)
    }

    fn can_delete_selected(&self) -> bool {
        let key = &self.selected;
        if key.starts_with("g:") || key.starts_with("u:") {
            true
        } else {
            key.strip_prefix("c:")
                .and_then(|rest| rest.split_once(':'))
                .is_some()
        }
    }
}

impl SettingsPagesHost {
    pub(super) fn menus_toolbars_init(
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
        application: Option<&Application>,
        settings: Option<&SettingsService>,
    ) -> MenusToolbarsUiState {
        MenusToolbarsUiState::new(window, cx, application, settings)
    }

    fn menus_select(&mut self, key: String, cx: &mut Context<Self>) {
        self.menus_ui.selected = key;
        self.menus_ui.restore_menu_open = false;
        cx.notify();
    }

    fn menus_toggle_expanded(&mut self, group: String, cx: &mut Context<Self>) {
        if !self.menus_ui.expanded.remove(&group) {
            self.menus_ui.expanded.insert(group);
        }
        cx.notify();
    }

    fn menus_open_add_dialog(&mut self, cx: &mut Context<Self>) {
        self.menus_ui.add_dialog_open = true;
        self.menus_ui.restore_menu_open = false;
        cx.notify();
    }

    fn menus_add_action(&mut self, action: &str, cx: &mut Context<Self>) {
        let Some(group) = self.menus_ui.group_of_key(&self.menus_ui.selected.clone()) else {
            return;
        };
        let entry = format!("{group}{SEP}{action}");
        self.menus_ui.custom.push(entry);
        let index = self.menus_ui.custom.len() - 1;
        self.menus_ui.expanded.insert(group);
        self.menus_ui.selected = format!("u:{index}");
        self.menus_ui.add_dialog_open = false;
        cx.notify();
    }

    fn menus_open_edit_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .menus_ui
            .custom_index(&self.menus_ui.selected)
            .is_none()
        {
            return;
        }
        let Some(index) = self.menus_ui.custom_index(&self.menus_ui.selected.clone()) else {
            return;
        };
        let label = self.menus_ui.custom[index]
            .split_once(SEP)
            .map(|(_, action)| action.to_string())
            .unwrap_or_default();
        self.menus_ui
            .edit_input
            .update(cx, |input, cx| input.set_value(label, window, cx));
        self.menus_ui.edit_dialog_open = true;
        cx.notify();
    }

    fn menus_commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.menus_ui.custom_index(&self.menus_ui.selected.clone()) else {
            return;
        };
        let Some(entry) = self.menus_ui.custom.get(index).cloned() else {
            return;
        };
        let Some((group, _)) = entry.split_once(SEP) else {
            return;
        };
        let new_label = self.menus_ui.edit_input.read(cx).value().trim().to_string();
        if !new_label.is_empty() {
            self.menus_ui.custom[index] = format!("{group}{SEP}{new_label}");
        }
        self.menus_ui.edit_dialog_open = false;
        cx.notify();
    }

    fn menus_move_selected(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(index) = self.menus_ui.custom_index(&self.menus_ui.selected.clone()) else {
            return;
        };
        if !self.menus_ui.can_move_selected(delta) {
            return;
        }
        let target = (index as isize + delta) as usize;
        self.menus_ui.custom.swap(index, target);
        self.menus_ui.selected = format!("u:{target}");
        cx.notify();
    }

    fn menus_delete_selected(&mut self, cx: &mut Context<Self>) {
        let key = self.menus_ui.selected.clone();
        if let Some(index) = self.menus_ui.custom_index(&key) {
            if index < self.menus_ui.custom.len() {
                let removed = self.menus_ui.custom.remove(index);
                let group = removed.split(SEP).next().unwrap_or("").to_string();
                self.menus_ui.selected = format!("g:{group}");
                // 修正其余自定义项选中索引无需变化（仅当前选中）。
            }
        } else if let Some(title) = key.strip_prefix("g:") {
            if !self.menus_ui.hidden.iter().any(|item| item == title) {
                self.menus_ui.hidden.push(title.to_string());
                self.menus_ui.selected = format!("g:{}", GROUPS[0].title);
            }
        } else if let Some(rest) = key.strip_prefix("c:")
            && let Some((group, _)) = rest.split_once(':')
        {
            let prefix = format!("{group}{SEP}");
            self.menus_ui
                .custom
                .retain(|entry| !entry.starts_with(&prefix));
            self.menus_ui.selected = format!("g:{group}");
        }
        self.menus_ui.edit_dialog_open = false;
        cx.notify();
    }

    fn menus_restore_selected(&mut self, cx: &mut Context<Self>) {
        let group = self.menus_ui.group_of_key(&self.menus_ui.selected.clone());
        if let Some(group) = group {
            self.menus_ui.hidden.retain(|item| item != &group);
            let prefix = format!("{group}{SEP}");
            self.menus_ui
                .custom
                .retain(|entry| !entry.starts_with(&prefix));
        }
        self.menus_ui.restore_menu_open = false;
        cx.notify();
    }

    fn menus_restore_all(&mut self, cx: &mut Context<Self>) {
        self.menus_ui.hidden.clear();
        self.menus_ui.custom.clear();
        self.menus_ui.selected = format!("g:{}", GROUPS[0].title);
        self.menus_ui.restore_menu_open = false;
        self.menus_ui.edit_dialog_open = false;
        cx.notify();
    }

    pub(super) fn menus_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self
            .project
            .as_ref()
            .map(|project| project.settings_service().clone())
            .or_else(|| {
                self.application
                    .as_ref()
                    .map(|application| application.settings_service().clone())
            });
        self.menus_ui.reload(settings.as_ref(), window, cx);
        cx.notify();
    }

    pub fn menus_toolbars_value(&self, key: &str) -> Option<Vec<String>> {
        match key {
            "hidden" => Some(self.menus_ui.hidden.clone()),
            "custom" => Some(self.menus_ui.custom.clone()),
            "selected" => Some(vec![self.menus_ui.selected.clone()]),
            "expanded" => Some(self.menus_ui.expanded.iter().cloned().collect()),
            _ => None,
        }
    }

    pub fn menus_toolbars_is_dirty(&self) -> bool {
        self.menus_ui.is_dirty()
    }

    pub fn menus_search_input(&self) -> Entity<InputState> {
        self.menus_ui.search.clone()
    }

    pub fn menus_edit_input(&self) -> Entity<InputState> {
        self.menus_ui.edit_input.clone()
    }

    pub(super) fn menus_toolbars_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.menus_ui;
        let query = state.search.read(cx).value().trim().to_lowercase();
        let key = state.selected.clone();
        let can_edit = state.can_edit_selected();
        let can_up = state.can_move_selected(-1);
        let can_down = state.can_move_selected(1);
        let can_delete = state.can_delete_selected();

        // ---------- 顶部工具栏 ----------
        let add_button = div()
            .id("settings-menus-toolbars-add")
            .aria_label("添加…")
            .test_support()
            .absolute()
            .left(px(3.))
            .top(px(0.))
            .w(px(72.))
            .h(px(28.))
            .rounded(px(4.))
            .border_1()
            .border_color(s.input_border)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .text_color(s.text)
            .cursor_pointer()
            .hover(|style| style.bg(s.row_hover_bg))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.menus_open_add_dialog(cx)))
            .child("添加…");

        let edit_btn = {
            div()
                .id("settings-menus-toolbars-edit")
                .aria_label("编辑")
                .test_support()
                .absolute()
                .left(px(86.))
                .top(px(2.))
                .size(px(24.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .when(can_edit, |d| {
                    d.cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.menus_open_edit_dialog(window, cx)
                        }))
                })
                .child(
                    crate::api::kit::component::Icon::default()
                        .data(ICON_EDIT)
                        .size(px(16.))
                        .text_color(if can_edit { s.icon } else { s.control_border }),
                )
        };
        let up_btn = div()
            .id("settings-menus-toolbars-up")
            .aria_label("上移")
            .test_support()
            .absolute()
            .left(px(114.))
            .top(px(2.))
            .size(px(24.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .when(can_up, |d| {
                d.cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.menus_move_selected(-1, cx)),
                    )
            })
            .child(
                crate::api::kit::component::Icon::default()
                    .data(ICON_UP)
                    .size(px(16.))
                    .text_color(if can_up { s.icon } else { s.control_border }),
            );
        let down_btn = div()
            .id("settings-menus-toolbars-down")
            .aria_label("下移")
            .test_support()
            .absolute()
            .left(px(142.))
            .top(px(2.))
            .size(px(24.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .when(can_down, |d| {
                d.cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.menus_move_selected(1, cx)),
                    )
            })
            .child(
                crate::api::kit::component::Icon::default()
                    .data(ICON_DOWN)
                    .size(px(16.))
                    .text_color(if can_down { s.icon } else { s.control_border }),
            );
        let separator = div()
            .absolute()
            .left(px(175.))
            .top(px(5.))
            .w(px(1.))
            .h(px(18.))
            .bg(s.control_border);
        let delete_btn = div()
            .id("settings-menus-toolbars-delete")
            .aria_label("删除")
            .test_support()
            .absolute()
            .left(px(198.))
            .top(px(2.))
            .size(px(24.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .when(can_delete, |d| {
                d.cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.menus_delete_selected(cx)),
                    )
            })
            .child(
                crate::api::kit::component::Icon::default()
                    .data(ICON_DELETE)
                    .size(px(16.))
                    .text_color(if can_delete { s.icon } else { s.control_border }),
            );
        let restore_btn = div()
            .id("settings-menus-toolbars-restore")
            .aria_label("还原操作…")
            .test_support()
            .absolute()
            .left(px(226.))
            .top(px(2.))
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|style| style.bg(s.row_hover_bg))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.menus_ui.restore_menu_open = !this.menus_ui.restore_menu_open;
                cx.notify();
            }))
            .child(
                crate::api::kit::component::Icon::default()
                    .data(ICON_RESTORE)
                    .size(px(16.))
                    .text_color(s.icon),
            );
        let search_box = div()
            .id("settings-menus-toolbars-search-box")
            .test_support()
            .absolute()
            .left(px(299.))
            .top(px(0.))
            .child(controls::search_input(
                "settings-menus-toolbars-search",
                &state.search,
                "筛选菜单和工具栏",
                s,
            ));
        let restore_popup = state.restore_menu_open.then(|| {
            div()
                .id("settings-menus-toolbars-restore-menu")
                .test_support()
                .absolute()
                .left(px(222.))
                .top(px(30.))
                .w(px(180.))
                .p(px(4.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .occlude()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("settings-menus-toolbars-restore-selection")
                        .aria_label("还原选定组")
                        .test_support()
                        .h(px(24.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(px(2.))
                        .text_size(px(12.))
                        .text_color(s.text)
                        .cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.menus_restore_selected(cx)
                        }))
                        .child("还原选定组"),
                )
                .child(
                    div()
                        .id("settings-menus-toolbars-restore-all")
                        .aria_label("恢复所有默认设置")
                        .test_support()
                        .h(px(24.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(px(2.))
                        .text_size(px(12.))
                        .text_color(s.text)
                        .cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.menus_restore_all(cx)),
                        )
                        .child("恢复所有默认设置"),
                )
        });
        let toolbar = div()
            .relative()
            .w_full()
            .h(px(28.))
            .child(add_button)
            .child(edit_btn)
            .child(up_btn)
            .child(down_btn)
            .child(separator)
            .child(delete_btn)
            .child(restore_btn)
            .child(search_box)
            .when_some(restore_popup, |this, popup| this.child(popup));

        // ---------- 树列表 ----------
        let mut rows: Vec<AnyElement> = Vec::new();
        for (group_index, group) in GROUPS.iter().enumerate() {
            if state.hidden.iter().any(|hidden| hidden == group.title) {
                continue;
            }
            let group_key = format!("g:{}", group.title);
            let custom_for_group: Vec<(usize, &str)> = state
                .custom
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| {
                    let (entry_group, action) = entry.split_once(SEP)?;
                    (entry_group == group.title).then_some((index, action))
                })
                .collect();
            let group_matches = query.is_empty() || group.title.to_lowercase().contains(&query);
            let child_labels: Vec<String> = group
                .children
                .iter()
                .map(|child| child_display(cx, child))
                .collect();
            let any_child_matches = query.is_empty()
                || child_labels
                    .iter()
                    .any(|child| child.to_lowercase().contains(&query))
                || custom_for_group
                    .iter()
                    .any(|(_, action)| action.to_lowercase().contains(&query));
            if !group_matches && !any_child_matches {
                continue;
            }
            let expanded = state.expanded.contains(group.title)
                || (!query.is_empty() && any_child_matches && !group_matches);
            let selected = key == group_key;
            let chevron: AnyElement = if group.has_children
                || (state
                    .custom
                    .iter()
                    .any(|entry| entry.split_once(SEP).is_some_and(|(g, _)| g == group.title)))
            {
                let title = group.title.to_string();
                div()
                    .id(SharedString::from(format!(
                        "settings-menus-toolbars-toggle-{group_index}"
                    )))
                    .aria_label(if expanded { "折叠" } else { "展开" })
                    .test_support()
                    .size(px(16.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.menus_toggle_expanded(title.clone(), cx);
                    }))
                    .child(
                        crate::api::kit::component::Icon::new(if expanded {
                            crate::api::kit::component::IconName::ChevronDown
                        } else {
                            crate::api::kit::component::IconName::ChevronRight
                        })
                        .size(px(12.))
                        .text_color(s.text_secondary),
                    )
                    .into_any_element()
            } else {
                div().size(px(16.)).flex_none().into_any_element()
            };
            let select_key = group_key.clone();
            let show_title = group_matches || !query.is_empty();
            if show_title {
                rows.push(
                    div()
                        .id(SharedString::from(row_id(&group_key)))
                        .aria_label(group.title.to_string())
                        .test_support()
                        .h(px(24.))
                        .w_full()
                        .rounded(px(4.))
                        .pl(px(3.))
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .when(selected, |this| this.bg(s.menu_border))
                        .when(!selected, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .cursor_pointer()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.menus_select(select_key.clone(), cx)
                        }))
                        .child(chevron)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .child(group.title),
                        )
                        .into_any_element(),
                );
            }
            if expanded {
                for (child_index, child) in child_labels.iter().enumerate() {
                    if !query.is_empty() && !child.to_lowercase().contains(&query) && !group_matches
                    {
                        continue;
                    }
                    let child_key = format!("c:{}:{child}", group.title);
                    let selected = key == child_key;
                    let select = child_key.clone();
                    rows.push(
                        div()
                            .id(SharedString::from(row_id(&child_key)))
                            .aria_label(child.clone())
                            .test_support()
                            .h(px(24.))
                            .w_full()
                            .rounded(px(4.))
                            .pl(px(29.))
                            .flex()
                            .items_center()
                            .when(selected, |this| this.bg(s.menu_border))
                            .when(!selected, |this| {
                                this.hover(|style| style.bg(s.row_hover_bg))
                            })
                            .cursor_pointer()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.menus_select(select.clone(), cx)
                            }))
                            .child(child.clone())
                            .into_any_element(),
                    );
                    let _ = child_index;
                }
                for (custom_index, action) in &custom_for_group {
                    if !query.is_empty()
                        && !action.to_lowercase().contains(&query)
                        && !group_matches
                    {
                        continue;
                    }
                    let custom_key = format!("u:{custom_index}");
                    let selected = key == custom_key;
                    let select = custom_key.clone();
                    rows.push(
                        div()
                            .id(SharedString::from(row_id(&custom_key)))
                            .aria_label((*action).to_string())
                            .test_support()
                            .h(px(24.))
                            .w_full()
                            .rounded(px(4.))
                            .pl(px(29.))
                            .flex()
                            .items_center()
                            .when(selected, |this| this.bg(s.menu_border))
                            .when(!selected, |this| {
                                this.hover(|style| style.bg(s.row_hover_bg))
                            })
                            .cursor_pointer()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.menus_select(select.clone(), cx)
                            }))
                            .child((*action).to_string())
                            .into_any_element(),
                    );
                }
                let _ = group_index;
            }
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .id("settings-menus-toolbars-empty")
                    .test_support()
                    .p_3()
                    .text_size(px(12.))
                    .text_color(s.text_secondary)
                    .child("没有匹配的菜单或工具栏")
                    .into_any_element(),
            );
        }
        let list = div()
            .id("settings-menus-toolbars-list-box")
            .test_support()
            .relative()
            .mt(px(8.))
            .w(px(596.))
            .h(px(501.))
            .rounded(px(4.))
            .border_1()
            .border_color(s.border)
            .bg(s.content_bg)
            .child(
                div()
                    .id("settings-menus-toolbars-list")
                    .test_support()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.menus_scroll)
                    .px(px(12.))
                    .pt(px(4.))
                    .pb(px(30.))
                    .child(div().flex().flex_col().gap(px(0.)).children(rows)),
            )
            .child(
                crate::api::kit::component::scroll::Scrollbar::vertical(&self.menus_scroll)
                    .mode(crate::api::kit::component::scroll::ScrollbarMode::Always)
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
            );

        // ---------- Add / Edit 对话框 ----------
        let add_dialog = state.add_dialog_open.then(|| {
            div()
                .id("settings-menus-toolbars-add-dialog")
                .test_support()
                .absolute()
                .left(px(3.))
                .top(px(32.))
                .w(px(260.))
                .rounded(px(6.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(6.))
                .occlude()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .px(px(8.))
                        .py(px(4.))
                        .text_size(px(12.))
                        .text_color(s.text_secondary)
                        .child("添加操作"),
                )
                .children(ADDABLE_ACTIONS.iter().enumerate().map(|(index, action)| {
                    let action_owned = action.to_string();
                    div()
                        .id(SharedString::from(format!(
                            "settings-menus-toolbars-add-option-{index}"
                        )))
                        .aria_label((*action).to_string())
                        .test_support()
                        .h(px(24.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(px(2.))
                        .text_size(px(13.))
                        .text_color(s.text)
                        .cursor_pointer()
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.menus_add_action(&action_owned, cx)
                        }))
                        .child(*action)
                }))
                .child(
                    div()
                        .mt(px(4.))
                        .flex()
                        .justify_end()
                        .child(controls::outline_button(
                            "settings-menus-toolbars-add-cancel",
                            "取消",
                            64.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.menus_ui.add_dialog_open = false;
                                cx.notify();
                            }),
                        )),
                )
        });
        let edit_dialog = state.edit_dialog_open.then(|| {
            div()
                .id("settings-menus-toolbars-edit-dialog")
                .test_support()
                .absolute()
                .left(px(3.))
                .top(px(32.))
                .w(px(320.))
                .rounded(px(6.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .p(px(10.))
                .occlude()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(controls::label("编辑操作名称", s))
                .child(
                    crate::api::kit::component::input::Input::new(&state.edit_input)
                        .aria_label("动作名称")
                        .w_full()
                        .h(px(28.))
                        .bg(s.input_bg)
                        .border_color(s.input_border)
                        .text_color(s.text)
                        .text_size(px(13.))
                        .rounded(px(4.)),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-menus-toolbars-edit-cancel",
                            "取消",
                            64.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.menus_ui.edit_dialog_open = false;
                                cx.notify();
                            }),
                        ))
                        .child(controls::outline_button(
                            "settings-menus-toolbars-edit-save",
                            "确定",
                            64.,
                            true,
                            s,
                            cx.listener(|this, _: &ClickEvent, _, cx| this.menus_commit_edit(cx)),
                        )),
                )
        });

        div()
            .id("settings-menus-toolbars-page")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .w(px(596.))
            .pt(px(3.))
            .child(toolbar)
            .child(list)
            .when_some(add_dialog, |this, dialog| this.child(dialog))
            .when_some(edit_dialog, |this, dialog| this.child(dialog))
            .into_any_element()
    }
}

const ICON_EDIT: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10.8 2.6l2.6 2.6-7.4 7.4-3 .4.4-3 7.4-7.4Z" stroke="#000000" stroke-width="1.2" stroke-linejoin="round"/></svg>"##;
const ICON_UP: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8 13V3M4.5 6.5L8 3l3.5 3.5M3 14h10" stroke="#000000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_DOWN: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8 3v10M4.5 9.5L8 13l3.5-3.5M3 2h10" stroke="#000000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_DELETE: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M3 4.5h10M6 4.5V3h4v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5M6.7 6.8v4M9.3 6.8v4" stroke="#000000" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_RESTORE: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M4 5.5A5 5 0 1 1 3.4 9.6M4 2.8v3h3" stroke="#000000" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
