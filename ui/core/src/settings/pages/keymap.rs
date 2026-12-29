//! 设置窗口「按键映射」页（`keymap`，逐页像素对齐 + 源码真值重做）。
//!
//! 规格来自 `_ref/intellij-community` 的 `KeymapPanel.java` / `KeymapPanelUi.java` /
//! `KeymapSchemeManager.java` / `KeymapScheme.java` / `KeymapImpl.kt` / `KeymapManagerImpl.kt` /
//! `AbstractSchemesPanel.java` / `KeymapSelector.java` / `EditableSchemesCombo.java` /
//! `ActionsTree.java` / `KeyboardShortcutDialog.java` / `ActionTreeGroupUtil.kt`，以及
//! `.scratch/specs/keymap.md`、`.scratch/specs/keymap-data-mapping.md`、
//! `.scratch/specs/live-idea-observation.md`（活动态 884×692 实测：页面底 `#191A1C`、方案下拉
//! 194×28、树框 596×425 rel `(0,105)`、行高 24、选中胶囊 570×24 rel `(13,110)`）。
//!
//! 实现要点：
//! - 页面上方方案区：方案下拉（`$default` 显示为 `Windows`，内置方案不可变、用户方案可变）、
//!   `?` 方案说明、齿轮菜单（复制… / 重命名… / 恢复默认设置 / 删除…）、「在 设置 中获取更多
//!   按键映射 | 插件」链接（跳转插件设置页）与分隔线；
//! - 工具栏：展开全部 / 折叠全部 / 编辑快捷键（选中真实 Live 动作时启用）；搜索框（过滤动作，
//!   自动展开并高亮匹配片段）；按快捷键查找（打开对话框输入 gpui 键串过滤）与清除筛选；
//! - 动作树 596×425：12 个 IDEA 顶级组来自 `keymap_data::build_keymap_groups` 的真实
//!   `ActionRegistry`/`menu_data` 数据（6 个无真实数据的组保留空组标题、不编造条目）；行高 24、
//!   圆角选中胶囊、展开箭头、文件夹图标、动作标题（修改项蓝色）、右侧键帽（仅当前方案真实生效
//!   绑定，未绑定留空，不显示假键位）；
//! - 编辑快捷键弹层（添加键盘快捷键 / 移除现有快捷键 / 重置快捷键 / IDEA 默认参考提示），
//!   键盘快捷键输入对话框（gpui 键串输入近似 IDEA 按键捕获，未接线的按键捕获在文档登记）、
//!   冲突确认对话框（警告 / 移除 / 保留 / 取消，源码冲突三分支）；
//! - 方案生命周期：编辑内置方案自动复制为「`{名称}` 副本」（唯一化「副本 2」…），复制/重命名/
//!   删除/重置只改草稿；名称即时校验（名称不得为空 / 名称已被使用。请更改为唯一名称。）；
//! - 草稿/Apply/Reset/Cancel 对齐 IDEA：页面不立即写盘；`keymap_dirty` 比较活动方案与用户方案
//!   列表；Apply 通过 `KeymapSettings`（`keymap.settings` Application 作用域，含 `user_schemes`
//!   与各方案 own overrides）事务写入，随后 `apply_saved_keymap_settings` + `keymap::install`
//!   重新装载平台键位与 GPUI 绑定；`discard_page` 重读持久化值。
//!
//! 未接线/边界（登记到 PLAN/测量表）：IDEA 内置的 Eclipse/Emacs/NetBeans/Sublime Text/
//! Visual Studio 键位方案未随 keyide 分发（下拉只列真实存在的方案）；鼠标快捷键/多快捷键/缩写/
//! 继承自链接/系统快捷键冲突/快捷设置弹层/按键捕获对话框未实现；External Tools/External Build
//! Systems/Macros/Intentions/Quick Lists/Plugins 六组因无真实动作数据保持空组；搜索高亮为
//! 精确子串高亮；编辑快捷键使用文本输入 gpui 键串（不是原生 key capture）。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::api::actions::kernel::{ActionId, ActionRegistry};
use crate::api::actions::keymap::format_keystrokes;
use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, ReadGlobal as _, Rgba, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, WeakEntity,
    Window, div, px,
};
use crate::api::settings::schema::{
    KEYMAP_SETTINGS_KEY, KeymapSettings, UserKeymapScheme, load_keymap_settings,
};
use crate::api::settings::ui::controls;
use keyide_platform::keymap::{
    DEFAULT_KEYMAP_SCHEME_ID, KeymapBinding, KeymapService, normalize_keystrokes,
};

use keyide_platform::application::Application;
use keyide_platform::serde_json::{self, Value};
use keyide_platform::settings::SettingScope;

use super::keymap_data::{KeymapActionNode, KeymapGroup, KeymapTreeEntry, build_keymap_groups};
use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPagesHost, SettingsView};

const PAGE_WIDTH: f32 = 596.;
const PAGE_HEIGHT: f32 = 540.;

const SCHEME_LEFT: f32 = 3.;
const SCHEME_TOP: f32 = 3.;
const SCHEME_WIDTH: f32 = 194.;
const SCHEME_HEIGHT: f32 = 28.;
const HELP_LEFT: f32 = 207.;
const HELP_TOP: f32 = 10.;
const GEAR_LEFT: f32 = 231.;
const GEAR_TOP: f32 = 9.;
const LINK_LEFT: f32 = 3.;
const LINK_TOP: f32 = 40.;
const SEPARATOR_TOP: f32 = 69.;
const EXPAND_LEFT: f32 = 8.;
const COLLAPSE_LEFT: f32 = 34.;
const EDIT_LEFT: f32 = 60.;
const TOOLBAR_TOP: f32 = 76.;
const TOOLBAR_BUTTON: f32 = 24.;
const SEARCH_LEFT: f32 = 301.;
const SEARCH_TOP: f32 = 74.;
const SEARCH_WIDTH: f32 = 226.;
const FIND_LEFT: f32 = 537.;
const CLEAR_LEFT: f32 = 563.;
const TREE_TOP: f32 = 105.;
const TREE_HEIGHT: f32 = 425.;
const ROW_HEIGHT: f32 = 24.;
const TREE_PAD_X: f32 = 12.;
const TREE_PAD_TOP: f32 = 4.;

const TOOLBAR_ICON: u32 = 0xB4_B6BB;
const TOOLBAR_ICON_STRONG: u32 = 0xC3_C5CB;
const TOOLBAR_DISABLED: u32 = 0x5A_5A_5A;
const ARROW_COLOR: u32 = 0x84_868C;
const KEYCAP_BORDER: u32 = 0x4E_4F51;
const KEYCAP_TEXT: u32 = 0x9F_A2A8;
const LINK_BLUE: u32 = 0x71_A1FE;
const SELECTED_UNFOCUSED: u32 = 0x33_353B;
const HIGHLIGHT_BG: u32 = 0x78_6339;
const MENU_ITEM_HEIGHT: f32 = 24.;

const LINK_TEXT: &str = "在 设置 中获取更多按键映射 | 插件";
const HELP_TITLE: &str = "按键映射帮助";
const DIALOG_COPY_TITLE: &str = "复制按键映射";
const DIALOG_RENAME_TITLE: &str = "重命名按键映射";
const DIALOG_DELETE_TITLE: &str = "删除按键映射";
const DIALOG_DELETE_BODY: &str = "是否要删除“{name}”方案?";
const DIALOG_EDIT_TITLE: &str = "编辑快捷键";
const DIALOG_ADD_SHORTCUT_TITLE: &str = "键盘快捷键";
const DIALOG_CONFLICT_TITLE: &str = "警告";
const DIALOG_CONFLICT_BODY: &str = "该快捷键已分配给其他操作。是否要移除其他分配?";
const DIALOG_FIND_SHORTCUT_TITLE: &str = "通过快捷键查找操作";
const DIALOG_SCHEME_HINT: &str = "按 Enter 保存，按 Esc 取消";
const ERROR_EMPTY_NAME: &str = "名称不得为空";
const ERROR_DUPLICATE_NAME: &str = "名称已被使用。请更改为唯一名称。";
const ERROR_ALL_EMPTY_NAMES: &str = "所有按键映射都应具有非空名称";
const ERROR_ALL_DUPLICATE_NAMES: &str = "所有按键映射都应使用唯一名称";
const ERROR_INVALID_SHORTCUT: &str = "无效的快捷键";
const ERROR_MISSING_PARENT: &str = "按键映射的父方案不存在";

const CHEVRON_RIGHT_SVG: &[u8] = br##"<svg width="5" height="8" viewBox="0 0 5 8" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 1L4 4L1 7" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const CHEVRON_DOWN_SVG: &[u8] = br##"<svg width="8" height="5" viewBox="0 0 8 5" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 1L4 4L7 1" stroke="#000000" stroke-width="1.2" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const COMBO_CHEVRON_SVG: &[u8] = br##"<svg width="8" height="6" viewBox="0 0 8 6" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 1.5L4 4.5L7 1.5" stroke="#000000" stroke-width="1.3" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const FOLDER_SVG: &[u8] = br##"<svg width="14" height="12" viewBox="0 0 14 12" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 2.5C1 1.95 1.45 1.5 2 1.5H5.2L6.6 3H12C12.55 3 13 3.45 13 4V9.5C13 10.05 12.55 10.5 12 10.5H2C1.45 10.5 1 10.05 1 9.5V2.5Z" stroke="#000000" stroke-width="1.1" fill="none"/></svg>"##;
const EXPAND_ALL_SVG: &[u8] = br##"<svg width="8" height="14" viewBox="0 0 8 14" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 5L4 2L7 5" stroke="#000000" stroke-width="1.3" stroke-linecap="square" stroke-linejoin="miter"/><path d="M1 9L4 12L7 9" stroke="#000000" stroke-width="1.3" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const COLLAPSE_ALL_SVG: &[u8] = br##"<svg width="8" height="12" viewBox="0 0 8 12" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 5L4 2L7 5" stroke="#000000" stroke-width="1.3" stroke-linecap="square" stroke-linejoin="miter"/><path d="M1 7L4 10L7 7" stroke="#000000" stroke-width="1.3" stroke-linecap="square" stroke-linejoin="miter"/></svg>"##;
const EDIT_SHORTCUTS_SVG: &[u8] = br##"<svg width="14" height="15" viewBox="0 0 14 15" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M8.5 2.5L11.5 5.5L4.5 12.5H1.5V9.5L8.5 2.5Z" stroke="#000000" stroke-width="1.2" stroke-linejoin="round"/><path d="M10.5 12.5L12.5 9.5L14 12.5Z" fill="#000000"/></svg>"##;
const SEARCH_SVG: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="7" cy="7" r="4.2" stroke="#000000" stroke-width="1.2"/><path d="M10.2 10.2L13.5 13.5" stroke="#000000" stroke-width="1.2" stroke-linecap="square"/><path d="M11.5 4L13 5.5L11.5 7" stroke="#000000" stroke-width="1.1" stroke-linecap="square"/></svg>"##;
const FIND_SHORTCUT_SVG: &[u8] = br##"<svg width="14" height="14" viewBox="0 0 14 14" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="6" cy="6" r="3.8" stroke="#000000" stroke-width="1.2"/><path d="M8.8 8.8L12 12" stroke="#000000" stroke-width="1.2" stroke-linecap="square"/></svg>"##;
const CLEAR_FILTER_SVG: &[u8] = br##"<svg width="10" height="10" viewBox="0 0 10 10" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M1 1L9 9M9 1L1 9" stroke="#000000" stroke-width="1.2" stroke-linecap="square"/></svg>"##;

fn hsla(hex: u32) -> Hsla {
    Hsla::from(Rgba {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    })
}

fn normalize_keystroke_field(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(ERROR_INVALID_SHORTCUT.to_string());
    }
    normalize_keystrokes(trimmed).map_err(|_| ERROR_INVALID_SHORTCUT.to_string())
}

fn scheme_display(id: &str, raw_name: &str) -> String {
    if id == DEFAULT_KEYMAP_SCHEME_ID {
        "Windows".to_string()
    } else {
        raw_name.to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct UserSchemeDraft {
    name: String,
    parent: Option<String>,
    overrides: BTreeMap<String, Option<String>>,
}

impl UserSchemeDraft {
    fn from_saved(saved: &UserKeymapScheme) -> Self {
        Self {
            name: saved.name.trim().to_string(),
            parent: saved.parent.clone(),
            overrides: saved.overrides.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeymapMenu {
    Scheme,
    Gear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum KeymapDialog {
    EditShortcuts {
        action: String,
    },
    AddShortcut {
        action: String,
    },
    Conflict {
        action: String,
        keystrokes: String,
        conflicts: Vec<String>,
    },
    SchemeCopy,
    SchemeRename,
    SchemeDelete,
    FindShortcut,
}

impl KeymapDialog {
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::EditShortcuts { .. } => "edit-shortcuts",
            Self::AddShortcut { .. } => "add-shortcut",
            Self::Conflict { .. } => "conflict",
            Self::SchemeCopy => "scheme-copy",
            Self::SchemeRename => "scheme-rename",
            Self::SchemeDelete => "scheme-delete",
            Self::FindShortcut => "find-shortcut",
        }
    }
}

/// 按键映射页草稿与 UI 状态。
pub(super) struct KeymapState {
    view: WeakEntity<SettingsView>,
    active_scheme: String,
    user_schemes: Vec<UserSchemeDraft>,
    baseline_active: String,
    baseline_user_schemes: Vec<UserSchemeDraft>,
    selected_key: Option<String>,
    selected_action: Option<String>,
    expanded: BTreeSet<String>,
    pub open_menu: Option<KeymapMenu>,
    pub dialog: Option<KeymapDialog>,
    pub help_open: bool,
    pub shortcut_filter: Option<String>,
    scheme_name_error: Option<String>,
    shortcut_error: Option<String>,
    filter_error: Option<String>,
    search_input: Entity<InputState>,
    shortcut_input: Entity<InputState>,
    scheme_name_input: Entity<InputState>,
    filter_input: Entity<InputState>,
    tree_scroll: crate::api::kit::ScrollHandle,
    _subscriptions: [Subscription; 4],
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<KeymapState> {
    OwnedPage::new(cx, |cx| KeymapState::new(init.view.clone(), window, cx))
}

impl KeymapState {
    fn new(view: WeakEntity<SettingsView>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (active_scheme, user_schemes) = load_draft_from_settings(cx);
        let search_input = cx.new(|cx| InputState::new(window, cx));
        let shortcut_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(SharedString::from("Ctrl+Alt+K")));
        let scheme_name_input = cx.new(|cx| InputState::new(window, cx));
        let filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(SharedString::from("Ctrl+Alt+K")));
        let subscriptions = [
            &search_input,
            &filter_input,
            &shortcut_input,
            &scheme_name_input,
        ]
        .map(|input| {
            cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.keymap_clear_input_errors();
                    cx.notify();
                }
            })
        });
        Self {
            view,
            baseline_active: active_scheme.clone(),
            baseline_user_schemes: user_schemes.clone(),
            active_scheme,
            user_schemes,
            selected_key: Some("group:editor-actions".to_string()),
            selected_action: None,
            expanded: BTreeSet::new(),
            open_menu: None,
            dialog: None,
            help_open: false,
            shortcut_filter: None,
            scheme_name_error: None,
            shortcut_error: None,
            filter_error: None,
            search_input,
            shortcut_input,
            scheme_name_input,
            filter_input,
            tree_scroll: crate::api::kit::ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![
            self.search_input.clone(),
            self.shortcut_input.clone(),
            self.scheme_name_input.clone(),
            self.filter_input.clone(),
        ]
    }
}

fn keymap_service(cx: &App) -> Option<std::rc::Rc<KeymapService>> {
    crate::api::host::host_application(cx).map(|application| application.keymap())
}

fn builtin_scheme_taken_names(
    service: &KeymapService,
    users: &[UserSchemeDraft],
) -> HashSet<String> {
    let mut names = HashSet::new();
    for scheme in service.schemes() {
        if service.is_user_scheme(&scheme.id) || users.iter().any(|user| user.name == scheme.id) {
            continue;
        }
        names.insert(scheme_display(&scheme.id, &scheme.name));
        names.insert(scheme.id.clone());
    }
    for user in users {
        names.insert(user.name.clone());
    }
    names
}

fn builtin_only_taken_names(service: &KeymapService, users: &[UserSchemeDraft]) -> HashSet<String> {
    let mut names = HashSet::new();
    for scheme in service.schemes() {
        if service.is_user_scheme(&scheme.id) || users.iter().any(|user| user.name == scheme.id) {
            continue;
        }
        names.insert(scheme_display(&scheme.id, &scheme.name));
        names.insert(scheme.id.clone());
    }
    names.insert("Windows".to_string());
    names.insert(DEFAULT_KEYMAP_SCHEME_ID.to_string());
    names
}

fn unique_copy_name(display: &str, taken: &HashSet<String>) -> String {
    let base = format!("{display} 副本");
    if !taken.contains(&base) {
        return base;
    }
    let mut index = 2;
    loop {
        let candidate = format!("{display} 副本 {index}");
        if !taken.contains(&candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn sorted_dropdown_schemes(
    service: &KeymapService,
    users: &[UserSchemeDraft],
) -> Vec<(String, String, bool)> {
    let mut builtin: Vec<(String, String, bool)> = Vec::new();
    let mut seen = BTreeSet::new();
    for scheme in service.schemes() {
        if service.is_user_scheme(&scheme.id) || users.iter().any(|user| user.name == scheme.id) {
            continue;
        }
        if seen.insert(scheme.id.clone()) {
            builtin.push((
                scheme.id.clone(),
                scheme_display(&scheme.id, &scheme.name),
                true,
            ));
        }
    }
    if seen.insert(DEFAULT_KEYMAP_SCHEME_ID.to_string()) {
        builtin.push((
            DEFAULT_KEYMAP_SCHEME_ID.to_string(),
            "Windows".to_string(),
            true,
        ));
    }
    builtin.sort_by(|a, b| {
        let a_default = a.0 == DEFAULT_KEYMAP_SCHEME_ID;
        let b_default = b.0 == DEFAULT_KEYMAP_SCHEME_ID;
        b_default
            .cmp(&a_default)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
            .then_with(|| a.0.cmp(&b.0))
    });
    let mut user_rows: Vec<(String, String, bool)> = users
        .iter()
        .map(|user| (user.name.clone(), user.name.clone(), false))
        .collect();
    user_rows.sort_by(|a, b| a.1.cmp(&b.1));
    builtin.extend(user_rows);
    builtin
}

fn load_draft_from_settings(cx: &App) -> (String, Vec<UserSchemeDraft>) {
    let Some(application) = crate::api::host::host_application(cx) else {
        return (DEFAULT_KEYMAP_SCHEME_ID.to_string(), Vec::new());
    };
    let service = application.keymap();
    let settings = load_keymap_settings(&application).unwrap_or_default();
    let mut user_schemes: Vec<UserSchemeDraft> = settings
        .user_schemes
        .iter()
        .filter(|scheme| !scheme.name.trim().is_empty())
        .map(UserSchemeDraft::from_saved)
        .collect();
    user_schemes.sort_by(|a, b| a.name.cmp(&b.name));
    let mut active = settings
        .scheme
        .clone()
        .unwrap_or_else(|| DEFAULT_KEYMAP_SCHEME_ID.to_string());
    let is_user_active = user_schemes.iter().any(|user| user.name == active);
    // 旧版 `keymap.settings` 把用户覆盖挂在活动内置方案上；迁移为可变副本方案（IDEA 内置方案不可改）。
    if !settings.overrides.is_empty() && !is_user_active {
        let taken = builtin_scheme_taken_names(&service, &user_schemes);
        let display = if active == DEFAULT_KEYMAP_SCHEME_ID {
            "Windows".to_string()
        } else {
            service
                .scheme(&active)
                .map(|scheme| scheme.name)
                .unwrap_or_else(|| active.clone())
        };
        let copy = unique_copy_name(&display, &taken);
        user_schemes.push(UserSchemeDraft {
            name: copy.clone(),
            parent: Some(active.clone()),
            overrides: settings.overrides.clone(),
        });
        user_schemes.sort_by(|a, b| a.name.cmp(&b.name));
        active = copy;
    }
    if !user_schemes.iter().any(|user| user.name == active) && service.scheme(&active).is_none() {
        active = DEFAULT_KEYMAP_SCHEME_ID.to_string();
    }
    (active, user_schemes)
}

fn effective_bindings_for_draft(
    service: &KeymapService,
    users: &[UserSchemeDraft],
    scheme_id: &str,
) -> Vec<KeymapBinding> {
    let mut chain: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current = Some(scheme_id.to_string());
    while let Some(id) = current {
        if !seen.insert(id.clone()) {
            break;
        }
        chain.push(id.clone());
        current = if let Some(user) = users.iter().find(|user| user.name == id) {
            user.parent.clone()
        } else {
            service.scheme(&id).and_then(|scheme| scheme.parent)
        };
    }
    chain.reverse();
    let mut merged: Vec<KeymapBinding> = Vec::new();
    for id in chain {
        let is_user = users.iter().any(|user| user.name == id);
        if !is_user && let Some(scheme) = service.scheme(&id) {
            for binding in scheme.bindings {
                if let Some(existing) = merged
                    .iter_mut()
                    .find(|existing| existing.action == binding.action)
                {
                    *existing = binding;
                } else {
                    merged.push(binding);
                }
            }
        }
        if let Some(user) = users.iter().find(|user| user.name == id) {
            for (action, value) in &user.overrides {
                match value {
                    Some(keystrokes) => {
                        if let Some(existing) = merged
                            .iter_mut()
                            .find(|existing| &existing.action == action)
                        {
                            existing.keystrokes = keystrokes.clone();
                        } else {
                            merged.push(KeymapBinding::new(action.clone(), keystrokes.clone()));
                        }
                    }
                    None => {
                        merged.retain(|binding| &binding.action != action);
                    }
                }
            }
        }
    }
    merged
}

fn effective_binding_map(service: &KeymapService, state: &KeymapState) -> HashMap<String, String> {
    effective_bindings_for_draft(service, &state.user_schemes, &state.active_scheme)
        .into_iter()
        .map(|binding| (binding.action, binding.keystrokes))
        .collect()
}

fn scheme_description(cx: &App, service: &KeymapService, state: &KeymapState, id: &str) -> String {
    if let Some(user) = state.user_schemes.iter().find(|user| user.name == id) {
        let parent_name = user
            .parent
            .as_deref()
            .map(|parent| {
                if parent == DEFAULT_KEYMAP_SCHEME_ID {
                    "Windows".to_string()
                } else {
                    service
                        .scheme(parent)
                        .map(|scheme| scheme.name)
                        .unwrap_or_else(|| parent.to_string())
                }
            })
            .unwrap_or_else(|| "Windows".to_string());
        return format!("基于 {parent_name} 按键映射");
    }
    if id == DEFAULT_KEYMAP_SCHEME_ID {
        return super::tr(cx, "settings.keymap.default_description").to_string();
    }
    service
        .scheme(id)
        .map(|scheme| format!("{} 按键映射", scheme.name))
        .unwrap_or_default()
}

#[derive(Debug)]
enum RowKind {
    Group {
        title: String,
        depth: usize,
        expandable: bool,
        expanded: bool,
    },
    Action {
        node: KeymapActionNode,
        depth: usize,
        modified: bool,
    },
}

#[derive(Debug)]
struct RowView {
    key: String,
    kind: RowKind,
}

fn row_has_children(children: &[KeymapTreeEntry]) -> bool {
    !children.is_empty()
}

struct RowFilter<'a> {
    query: &'a str,
    shortcut_filter: Option<&'a str>,
    bindings: &'a HashMap<String, String>,
    modified: &'a HashSet<String>,
}

impl<'a> RowFilter<'a> {
    fn is_active(&self) -> bool {
        !self.query.is_empty() || self.shortcut_filter.is_some()
    }

    fn matches(&self, node: &KeymapActionNode) -> bool {
        if let Some(shortcut) = self.shortcut_filter
            && self.bindings.get(&node.id).map(String::as_str) != Some(shortcut)
        {
            return false;
        }
        if !self.query.is_empty() {
            let needle = self.query.to_lowercase();
            let title = node.title.to_lowercase();
            if !title.contains(&needle) && !node.id.to_lowercase().contains(&needle) {
                return false;
            }
        }
        true
    }
}

fn tree_contains_match(entries: &[KeymapTreeEntry], filter: &RowFilter<'_>) -> bool {
    entries.iter().any(|entry| match entry {
        KeymapTreeEntry::Action(node) => filter.matches(node),
        KeymapTreeEntry::Group { children, .. } => tree_contains_match(children, filter),
    })
}

fn collect_children_rows(
    entries: &[KeymapTreeEntry],
    parent_path: &str,
    depth: usize,
    expanded: &BTreeSet<String>,
    filter: &RowFilter<'_>,
    rows: &mut Vec<RowView>,
) {
    for entry in entries {
        match entry {
            KeymapTreeEntry::Group {
                id,
                title,
                children,
            } => {
                if filter.is_active() && !tree_contains_match(children, filter) {
                    continue;
                }
                let key = format!("{parent_path}/{id}");
                let is_expanded = filter.is_active() || expanded.contains(&key);
                let expandable = row_has_children(children);
                rows.push(RowView {
                    key: key.clone(),
                    kind: RowKind::Group {
                        title: title.clone(),
                        depth,
                        expandable,
                        expanded: is_expanded,
                    },
                });
                if expandable && is_expanded {
                    collect_children_rows(children, &key, depth + 1, expanded, filter, rows);
                }
            }
            KeymapTreeEntry::Action(node) => {
                if !filter.matches(node) {
                    continue;
                }
                rows.push(RowView {
                    key: format!("{parent_path}/action:{}", node.id),
                    kind: RowKind::Action {
                        node: node.clone(),
                        depth,
                        modified: filter.modified.contains(node.id.as_str()),
                    },
                });
            }
        }
    }
}

fn collect_expandable_keys(
    entries: &[KeymapTreeEntry],
    parent_path: &str,
    out: &mut BTreeSet<String>,
) {
    for entry in entries {
        if let KeymapTreeEntry::Group { id, children, .. } = entry {
            let key = format!("{parent_path}/{id}");
            if row_has_children(children) {
                out.insert(key.clone());
                collect_expandable_keys(children, &key, out);
            }
        }
    }
}

fn build_rows(
    groups: &[KeymapGroup],
    state: &KeymapState,
    query: &str,
    bindings: &HashMap<String, String>,
    modified: &HashSet<String>,
) -> Vec<RowView> {
    let filter = RowFilter {
        query,
        shortcut_filter: state.shortcut_filter.as_deref(),
        bindings,
        modified,
    };
    let mut rows = Vec::new();
    for group in groups {
        if filter.is_active() && !tree_contains_match(&group.children, &filter) {
            continue;
        }
        let key = format!("group:{}", group.id);
        let expandable = row_has_children(&group.children);
        let expanded = filter.is_active() || state.expanded.contains(&key);
        rows.push(RowView {
            key: key.clone(),
            kind: RowKind::Group {
                title: group.title.to_string(),
                depth: 0,
                expandable,
                expanded,
            },
        });
        if expandable && expanded {
            collect_children_rows(
                &group.children,
                &key,
                1,
                &state.expanded,
                &filter,
                &mut rows,
            );
        }
    }
    rows
}

fn title_fragments(title: &str, query: &str, text_color: Hsla, s: &Settings) -> AnyElement {
    if query.is_empty() {
        return div()
            .text_color(text_color)
            .child(title.to_string())
            .into_any_element();
    }
    let needle = query.to_lowercase();
    let haystack = title.to_lowercase();
    let Some(byte_index) = haystack.find(&needle) else {
        return div()
            .text_color(text_color)
            .child(title.to_string())
            .into_any_element();
    };
    let end_index = byte_index + needle.len();
    if !title.is_char_boundary(byte_index) || !title.is_char_boundary(end_index) {
        return div()
            .text_color(text_color)
            .child(title.to_string())
            .into_any_element();
    }
    let prefix = &title[..byte_index];
    let matched = &title[byte_index..end_index];
    let suffix = &title[end_index..];
    div()
        .flex()
        .items_center()
        .text_color(text_color)
        .when(!prefix.is_empty(), |this| this.child(prefix.to_string()))
        .child(
            div()
                .bg(hsla(HIGHLIGHT_BG))
                .text_color(s.text)
                .child(matched.to_string()),
        )
        .when(!suffix.is_empty(), |this| this.child(suffix.to_string()))
        .into_any_element()
}

fn menu_item_row(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = label.into();
    div()
        .id(id.into())
        .aria_label(label.clone())
        .test_support()
        .h(px(MENU_ITEM_HEIGHT))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .px(px(9.))
        .rounded(px(3.))
        .text_size(px(13.))
        .line_height(px(16.))
        .text_color(if enabled { s.text } else { s.text_disabled })
        .when(selected, |this| this.bg(s.row_selected_bg))
        .when(!selected && enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(s.row_hover_bg))
                .on_click(on_click)
        })
        .child(label)
        .into_any_element()
}

impl KeymapState {
    fn keymap_clear_input_errors(&mut self) {
        self.scheme_name_error = None;
        self.shortcut_error = None;
        self.filter_error = None;
    }

    fn keymap_service_for(&self, cx: &App) -> Option<std::rc::Rc<KeymapService>> {
        keymap_service(cx)
    }

    fn keymap_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (active, users) = load_draft_from_settings(cx);
        self.active_scheme = active.clone();
        self.baseline_active = active;
        self.user_schemes = users.clone();
        self.baseline_user_schemes = users;
        self.selected_key = Some("group:editor-actions".to_string());
        self.selected_action = None;
        self.expanded.clear();
        self.open_menu = None;
        self.dialog = None;
        self.help_open = false;
        self.shortcut_filter = None;
        self.scheme_name_error = None;
        self.shortcut_error = None;
        self.filter_error = None;
        self.search_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.scheme_name_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.shortcut_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.filter_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn keymap_dirty(&self) -> bool {
        self.active_scheme != self.baseline_active
            || self.user_schemes != self.baseline_user_schemes
    }

    fn keymap_validate(&self, cx: &App) -> Result<(), String> {
        let service = self.keymap_service_for(cx);
        let builtin_names = service
            .as_ref()
            .map(|service| builtin_only_taken_names(service, &self.user_schemes))
            .unwrap_or_else(|| {
                let mut names = HashSet::new();
                names.insert("Windows".to_string());
                names.insert(DEFAULT_KEYMAP_SCHEME_ID.to_string());
                names
            });
        let user_names: HashSet<String> = self
            .user_schemes
            .iter()
            .map(|user| user.name.trim().to_string())
            .collect();
        let mut seen = HashSet::new();
        for user in &self.user_schemes {
            let name = user.name.trim();
            if name.is_empty() {
                return Err(ERROR_ALL_EMPTY_NAMES.to_string());
            }
            if !seen.insert(name.to_string()) || builtin_names.contains(name) {
                return Err(ERROR_ALL_DUPLICATE_NAMES.to_string());
            }
            if let Some(parent) = &user.parent {
                let parent_exists = builtin_names.contains(parent) || user_names.contains(parent);
                if parent.trim().is_empty() || !parent_exists {
                    return Err(ERROR_MISSING_PARENT.to_string());
                }
            }
        }
        Ok(())
    }

    fn keymap_settings_snapshot(&self) -> KeymapSettings {
        let mut users: Vec<UserKeymapScheme> = self
            .user_schemes
            .iter()
            .map(|user| UserKeymapScheme {
                name: user.name.clone(),
                parent: user.parent.clone(),
                overrides: user.overrides.clone(),
            })
            .collect();
        users.sort_by(|a, b| a.name.cmp(&b.name));
        KeymapSettings {
            scheme: Some(self.active_scheme.clone()),
            overrides: BTreeMap::new(),
            user_schemes: users,
        }
    }

    fn keymap_apply_runtime(
        &self,
        application: Option<&Application>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let global = crate::api::host::host_application(cx);
        let application = global
            .as_ref()
            .or(application)
            .ok_or_else(|| "没有应用内核，无法应用按键映射".to_string())?;
        let failures = crate::api::actions::keymap::apply_saved_keymap_settings(application);
        if !failures.is_empty() {
            return Err(format!("键位应用失败: {}", failures.join("；")));
        }
        let failures = crate::api::actions::keymap::install(cx);
        if failures.is_empty() {
            Ok(())
        } else {
            Err(format!("键位应用失败: {}", failures.join("；")))
        }
    }

    fn keymap_mark_saved(&mut self) {
        self.baseline_active = self.active_scheme.clone();
        self.baseline_user_schemes = self.user_schemes.clone();
        self.open_menu = None;
        self.dialog = None;
        self.help_open = false;
        self.scheme_name_error = None;
        self.shortcut_error = None;
        self.filter_error = None;
    }

    fn keymap_ensure_working_scheme(&mut self, cx: &App) {
        if self
            .user_schemes
            .iter()
            .any(|user| user.name == self.active_scheme)
        {
            return;
        }
        let Some(service) = self.keymap_service_for(cx) else {
            return;
        };
        let display = if self.active_scheme == DEFAULT_KEYMAP_SCHEME_ID {
            "Windows".to_string()
        } else {
            service
                .scheme(&self.active_scheme)
                .map(|scheme| scheme.name)
                .unwrap_or_else(|| self.active_scheme.clone())
        };
        let taken = builtin_scheme_taken_names(&service, &self.user_schemes);
        let copy = unique_copy_name(&display, &taken);
        self.user_schemes.push(UserSchemeDraft {
            name: copy.clone(),
            parent: Some(self.active_scheme.clone()),
            overrides: BTreeMap::new(),
        });
        self.user_schemes.sort_by(|a, b| a.name.cmp(&b.name));
        self.active_scheme = copy;
    }

    fn keymap_set_working_override(
        &mut self,
        cx: &App,
        action: &str,
        value: Option<Option<String>>,
    ) {
        self.keymap_ensure_working_scheme(cx);
        if let Some(user) = self
            .user_schemes
            .iter_mut()
            .find(|user| user.name == self.active_scheme)
        {
            match value {
                Some(override_value) => {
                    user.overrides.insert(action.to_string(), override_value);
                }
                None => {
                    user.overrides.remove(action);
                }
            }
        }
    }

    fn keymap_active_scheme_display(&self) -> String {
        if self.active_scheme == DEFAULT_KEYMAP_SCHEME_ID {
            "Windows".to_string()
        } else {
            self.active_scheme.clone()
        }
    }

    fn keymap_is_user_scheme(&self, name: &str) -> bool {
        self.user_schemes.iter().any(|user| user.name == name)
    }

    fn keymap_toggle_menu(&mut self, menu: KeymapMenu, cx: &mut Context<Self>) {
        self.dialog = None;
        self.help_open = false;
        self.open_menu = if self.open_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    fn keymap_close_menu(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.help_open = false;
        cx.notify();
    }

    fn keymap_toggle_help(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.help_open = !self.help_open;
        cx.notify();
    }

    fn keymap_close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        self.open_menu = None;
        self.help_open = false;
        self.scheme_name_error = None;
        self.shortcut_error = None;
        self.filter_error = None;
        cx.notify();
    }

    fn keymap_pick_scheme(&mut self, id: String, cx: &mut Context<Self>) {
        self.active_scheme = id;
        self.open_menu = None;
        self.selected_action = None;
        self.selected_key = Some("group:editor-actions".to_string());
        cx.notify();
    }

    fn keymap_open_scheme_dialog(
        &mut self,
        dialog: KeymapDialog,
        initial_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_menu = None;
        self.help_open = false;
        self.scheme_name_error = None;
        self.shortcut_error = None;
        self.filter_error = None;
        self.scheme_name_input
            .update(cx, |input, cx| input.set_value(initial_name, window, cx));
        self.dialog = Some(dialog);
        cx.notify();
    }

    fn keymap_gear_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let service = self.keymap_service_for(cx);
        let taken = service
            .as_ref()
            .map(|service| builtin_scheme_taken_names(service, &self.user_schemes))
            .unwrap_or_default();
        let display = self.keymap_active_scheme_display();
        let name = unique_copy_name(&display, &taken);
        self.keymap_open_scheme_dialog(KeymapDialog::SchemeCopy, name, window, cx);
    }

    fn keymap_gear_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.active_scheme.clone();
        if !self.keymap_is_user_scheme(&active) {
            return;
        }
        self.keymap_open_scheme_dialog(KeymapDialog::SchemeRename, active, window, cx);
    }

    fn keymap_gear_reset(&mut self, cx: &mut Context<Self>) {
        let active = self.active_scheme.clone();
        let Some(user) = self
            .user_schemes
            .iter_mut()
            .find(|user| user.name == active)
        else {
            return;
        };
        user.overrides.clear();
        self.open_menu = None;
        cx.notify();
    }

    fn keymap_gear_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.active_scheme.clone();
        if !self.keymap_is_user_scheme(&active) {
            return;
        }
        self.keymap_open_scheme_dialog(KeymapDialog::SchemeDelete, String::new(), window, cx);
    }

    fn keymap_confirm_scheme_name(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let raw = self.scheme_name_input.read(cx).value().to_string();
        let name = raw.trim().to_string();
        if name.is_empty() {
            self.scheme_name_error = Some(ERROR_EMPTY_NAME.to_string());
            cx.notify();
            return;
        }
        let Some(service) = self.keymap_service_for(cx) else {
            return;
        };
        let mut taken = builtin_scheme_taken_names(&service, &self.user_schemes);
        if matches!(dialog, KeymapDialog::SchemeRename) {
            taken.remove(&self.active_scheme);
        }
        if taken.contains(&name) {
            self.scheme_name_error = Some(ERROR_DUPLICATE_NAME.to_string());
            cx.notify();
            return;
        }
        match dialog {
            KeymapDialog::SchemeCopy => {
                let parent = self.active_scheme.clone();
                self.user_schemes.push(UserSchemeDraft {
                    name: name.clone(),
                    parent: Some(parent),
                    overrides: BTreeMap::new(),
                });
                self.user_schemes.sort_by(|a, b| a.name.cmp(&b.name));
                self.active_scheme = name;
            }
            KeymapDialog::SchemeRename => {
                let old = self.active_scheme.clone();
                if let Some(user) = self.user_schemes.iter_mut().find(|user| user.name == old) {
                    user.name = name.clone();
                }
                for user in &mut self.user_schemes {
                    if user.parent.as_deref() == Some(old.as_str()) {
                        user.parent = Some(name.clone());
                    }
                }
                self.user_schemes.sort_by(|a, b| a.name.cmp(&b.name));
                self.active_scheme = name;
            }
            _ => return,
        }
        self.dialog = None;
        self.scheme_name_error = None;
        cx.notify();
    }

    fn keymap_confirm_scheme_delete(&mut self, cx: &mut Context<Self>) {
        let old = self.active_scheme.clone();
        let Some(index) = self.user_schemes.iter().position(|user| user.name == old) else {
            self.dialog = None;
            cx.notify();
            return;
        };
        let removed = self.user_schemes.remove(index);
        let fallback = removed.parent.clone();
        for user in &mut self.user_schemes {
            if user.parent.as_deref() == Some(old.as_str()) {
                user.parent = fallback.clone();
            }
        }
        let fallback_exists = fallback.as_deref().is_some_and(|parent| {
            self.user_schemes.iter().any(|user| user.name == parent)
                || self
                    .keymap_service_for(cx)
                    .is_none_or(|service| service.scheme(parent).is_some())
        });
        self.active_scheme = if fallback_exists {
            fallback.unwrap_or_else(|| DEFAULT_KEYMAP_SCHEME_ID.to_string())
        } else {
            DEFAULT_KEYMAP_SCHEME_ID.to_string()
        };
        self.dialog = None;
        self.selected_action = None;
        self.selected_key = Some("group:editor-actions".to_string());
        cx.notify();
    }

    fn keymap_toggle_group(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.expanded.remove(&key) {
            self.expanded.insert(key);
        }
        cx.notify();
    }

    fn keymap_select_row(&mut self, key: String, action: Option<String>, cx: &mut Context<Self>) {
        self.selected_key = Some(key);
        self.selected_action = action;
        cx.notify();
    }

    fn keymap_expand_all(&mut self, groups: &[KeymapGroup], cx: &mut Context<Self>) {
        let mut expanded = BTreeSet::new();
        for group in groups {
            let key = format!("group:{}", group.id);
            if row_has_children(&group.children) {
                expanded.insert(key.clone());
                collect_expandable_keys(&group.children, &key, &mut expanded);
            }
        }
        self.expanded = expanded;
        cx.notify();
    }

    fn keymap_collapse_all(&mut self, cx: &mut Context<Self>) {
        self.expanded.clear();
        cx.notify();
    }

    fn keymap_open_edit_shortcuts(
        &mut self,
        action: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::keymap_action_live(cx, &action) {
            return;
        }
        self.open_menu = None;
        self.help_open = false;
        self.scheme_name_error = None;
        self.shortcut_error = None;
        self.filter_error = None;
        self.shortcut_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.dialog = Some(KeymapDialog::EditShortcuts { action });
        cx.notify();
    }

    fn keymap_edit_add_shortcut(&mut self, action: String, cx: &mut Context<Self>) {
        self.shortcut_error = None;
        self.dialog = Some(KeymapDialog::AddShortcut { action });
        cx.notify();
    }

    fn keymap_confirm_add_shortcut(&mut self, cx: &mut Context<Self>) {
        let Some(KeymapDialog::AddShortcut { action }) = self.dialog.clone() else {
            return;
        };
        let raw = self.shortcut_input.read(cx).value().to_string();
        let normalized = match normalize_keystroke_field(&raw) {
            Ok(value) => value,
            Err(error) => {
                self.shortcut_error = Some(error);
                cx.notify();
                return;
            }
        };
        let conflicts = if let Some(service) = self.keymap_service_for(cx) {
            effective_bindings_for_draft(&service, &self.user_schemes, &self.active_scheme)
                .into_iter()
                .filter(|binding| {
                    binding.action != action
                        && binding.keystrokes == normalized
                        && binding.context.is_none()
                })
                .map(|binding| binding.action)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if conflicts.is_empty() {
            self.keymap_set_working_override(cx, &action, Some(Some(normalized)));
            self.dialog = None;
            self.shortcut_error = None;
            self.selected_key = Some(format!("action:{action}"));
            self.selected_action = Some(action);
        } else {
            self.shortcut_error = None;
            self.dialog = Some(KeymapDialog::Conflict {
                action,
                keystrokes: normalized,
                conflicts,
            });
        }
        cx.notify();
    }

    fn keymap_resolve_conflict(&mut self, choice: &str, cx: &mut Context<Self>) {
        let Some(KeymapDialog::Conflict {
            action,
            keystrokes,
            conflicts,
        }) = self.dialog.clone()
        else {
            return;
        };
        match choice {
            "remove" => {
                for conflicting in conflicts {
                    self.keymap_set_working_override(cx, &conflicting, Some(None));
                }
                self.keymap_set_working_override(cx, &action, Some(Some(keystrokes)));
                self.dialog = None;
                self.selected_key = Some(format!("action:{action}"));
                self.selected_action = Some(action);
            }
            "keep" => {
                self.keymap_set_working_override(cx, &action, Some(Some(keystrokes)));
                self.dialog = None;
                self.selected_key = Some(format!("action:{action}"));
                self.selected_action = Some(action);
            }
            _ => {
                self.dialog = None;
            }
        }
        cx.notify();
    }

    fn keymap_edit_remove_shortcut(&mut self, action: String, cx: &mut Context<Self>) {
        self.keymap_set_working_override(cx, &action, Some(None));
        self.dialog = None;
        self.selected_key = Some(format!("action:{action}"));
        self.selected_action = Some(action);
        cx.notify();
    }

    fn keymap_edit_reset_action(&mut self, action: String, cx: &mut Context<Self>) {
        let active = self.active_scheme.clone();
        if !self.keymap_is_user_scheme(&active) {
            return;
        }
        self.keymap_set_working_override(cx, &action, None);
        self.dialog = None;
        self.selected_key = Some(format!("action:{action}"));
        self.selected_action = Some(action);
        cx.notify();
    }

    fn keymap_open_find_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.help_open = false;
        self.filter_error = None;
        let initial = self.shortcut_filter.clone().unwrap_or_default();
        self.filter_input
            .update(cx, |input, cx| input.set_value(initial, window, cx));
        self.dialog = Some(KeymapDialog::FindShortcut);
        cx.notify();
    }

    fn keymap_confirm_find_shortcut(&mut self, cx: &mut Context<Self>) {
        let raw = self.filter_input.read(cx).value().to_string();
        match normalize_keystroke_field(&raw) {
            Ok(normalized) => {
                self.shortcut_filter = Some(normalized);
                self.filter_error = None;
                self.dialog = None;
            }
            Err(error) => {
                self.filter_error = Some(error);
            }
        }
        cx.notify();
    }

    fn keymap_clear_shortcut_filter(&mut self, cx: &mut Context<Self>) {
        self.shortcut_filter = None;
        cx.notify();
    }

    fn keymap_open_link_plugins(&mut self, cx: &mut Context<Self>) {
        let view = self.view.clone();
        cx.defer(move |cx| {
            let _ = view.update(cx, |view, cx| {
                view.select_page("plugins", true, cx);
            });
        });
    }

    fn keymap_icon_button(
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
            .top(px(TOOLBAR_TOP))
            .size(px(TOOLBAR_BUTTON))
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

    fn keymap_action_live(cx: &App, action: &str) -> bool {
        ActionRegistry::global(cx)
            .entry(ActionId::new(action.to_string()))
            .is_some_and(|entry| {
                matches!(entry.kind, crate::api::actions::kernel::Kind::Live { .. })
            })
    }

    fn keymap_action_title(cx: &App, action: &str) -> String {
        ActionRegistry::global(cx)
            .entry(ActionId::new(action.to_string()))
            .map(|entry| entry.text.to_string())
            .unwrap_or_else(|| action.to_string())
    }

    fn keymap_reference_shortcut(cx: &App, action: &str) -> Option<String> {
        ActionRegistry::global(cx)
            .entry(ActionId::new(action.to_string()))
            .and_then(|entry| entry.shortcut.as_ref().map(|value| value.to_string()))
    }

    fn keymap_page(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let Some(service) = self.keymap_service_for(cx) else {
            return div()
                .id("settings-keymap-missing")
                .test_support()
                .child("没有应用内核，无法读取键位设置")
                .into_any_element();
        };
        let registry = ActionRegistry::global(cx);
        let groups =
            build_keymap_groups(registry, crate::api::actions::menu_model::current_menus(cx));
        let bindings = effective_binding_map(&service, self);
        let modified: HashSet<String> = self
            .user_schemes
            .iter()
            .find(|user| user.name == self.active_scheme)
            .map(|user| user.overrides.keys().cloned().collect())
            .unwrap_or_default();
        let query = self.search_input.read(cx).value().to_string();
        let rows = build_rows(&groups, self, &query, &bindings, &modified);
        let selected_key = self.selected_key.clone();
        let active_display = if self.active_scheme == DEFAULT_KEYMAP_SCHEME_ID {
            "Windows".to_string()
        } else {
            self.active_scheme.clone()
        };

        // ---------- 方案下拉（闭合态） ----------
        let scheme_combo = {
            let weak = cx.weak_entity();
            let menu_open = self.open_menu == Some(KeymapMenu::Scheme);
            div()
                .id("settings-keymap-scheme")
                .aria_label(active_display.clone())
                .test_support()
                .absolute()
                .left(px(SCHEME_LEFT))
                .top(px(SCHEME_TOP))
                .w(px(SCHEME_WIDTH))
                .h(px(SCHEME_HEIGHT))
                .flex()
                .items_center()
                .rounded(px(4.))
                .border_1()
                .border_color(if menu_open { s.accent } else { s.input_border })
                .bg(s.menu_bg)
                .cursor_pointer()
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.keymap_toggle_menu(KeymapMenu::Scheme, cx);
                    });
                })
                .child(
                    div()
                        .pl(px(9.))
                        .pr(px(4.))
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(active_display.clone()),
                )
                .child(div().flex_1())
                .child(
                    div().pr(px(10.)).flex().items_center().child(
                        crate::api::kit::component::Icon::default()
                            .data(COMBO_CHEVRON_SVG)
                            .size(px(8.))
                            .text_color(hsla(0x9F_A3AA)),
                    ),
                )
                .into_any_element()
        };

        // ---------- ? 帮助 / 齿轮 / 链接 ----------
        let help_button = {
            let weak = cx.weak_entity();
            div()
                .id("settings-keymap-help")
                .aria_label(HELP_TITLE)
                .test_support()
                .absolute()
                .left(px(HELP_LEFT))
                .top(px(HELP_TOP))
                .size(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(s.text_secondary)
                .cursor_pointer()
                .text_size(px(10.))
                .line_height(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(s.text_secondary)
                .child("?")
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.keymap_toggle_help(cx));
                })
                .into_any_element()
        };
        let gear_button = {
            let weak = cx.weak_entity();
            div()
                .absolute()
                .left(px(GEAR_LEFT))
                .top(px(GEAR_TOP))
                .size(px(16.))
                .child(controls::gear_button(
                    "settings-keymap-gear",
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.keymap_toggle_menu(KeymapMenu::Gear, cx);
                        });
                    },
                ))
                .into_any_element()
        };
        let link_button = {
            let weak = cx.weak_entity();
            div()
                .id("settings-keymap-link")
                .aria_label(LINK_TEXT)
                .test_support()
                .absolute()
                .left(px(LINK_LEFT))
                .top(px(LINK_TOP))
                .h(px(16.))
                .cursor_pointer()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(hsla(LINK_BLUE))
                .child(LINK_TEXT)
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.keymap_open_link_plugins(cx));
                })
                .into_any_element()
        };
        let separator = div()
            .id("settings-keymap-separator")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(SEPARATOR_TOP))
            .w(px(PAGE_WIDTH))
            .h(px(1.))
            .bg(s.menu_border);

        // ---------- 工具栏 ----------
        let selected_live_action = self
            .selected_action
            .clone()
            .filter(|action| Self::keymap_action_live(cx, action));
        let expand_button = {
            let weak = cx.weak_entity();
            let groups_for_click = groups.clone();
            Self::keymap_icon_button(
                "settings-keymap-expand",
                "展开全部",
                EXPAND_LEFT,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let groups = groups_for_click.clone();
                    let _ = weak.update(cx, |this, cx| this.keymap_expand_all(&groups, cx));
                },
                crate::api::kit::component::Icon::default()
                    .data(EXPAND_ALL_SVG)
                    .size(px(8.))
                    .text_color(hsla(TOOLBAR_ICON))
                    .into_any_element(),
            )
        };
        let collapse_button = {
            let weak = cx.weak_entity();
            Self::keymap_icon_button(
                "settings-keymap-collapse",
                "折叠全部",
                COLLAPSE_LEFT,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.keymap_collapse_all(cx));
                },
                crate::api::kit::component::Icon::default()
                    .data(COLLAPSE_ALL_SVG)
                    .size(px(8.))
                    .text_color(hsla(TOOLBAR_ICON))
                    .into_any_element(),
            )
        };
        let edit_button = {
            let weak = cx.weak_entity();
            let action = selected_live_action.clone();
            let enabled = action.is_some();
            Self::keymap_icon_button(
                "settings-keymap-edit",
                "编辑快捷键",
                EDIT_LEFT,
                enabled,
                s,
                move |_: &ClickEvent, window, cx| {
                    let Some(action) = action.clone() else {
                        return;
                    };
                    let _ = weak.update(cx, |this, cx| {
                        this.keymap_open_edit_shortcuts(action, window, cx);
                    });
                },
                crate::api::kit::component::Icon::default()
                    .data(EDIT_SHORTCUTS_SVG)
                    .size(px(14.))
                    .text_color(if enabled {
                        hsla(TOOLBAR_ICON_STRONG)
                    } else {
                        hsla(TOOLBAR_DISABLED)
                    })
                    .into_any_element(),
            )
        };

        let search_field = {
            let input = Input::new(&self.search_input)
                .aria_label("搜索操作")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.))
                .rounded(px(4.))
                .prefix(
                    crate::api::kit::component::Icon::default()
                        .data(SEARCH_SVG)
                        .size(px(16.))
                        .text_color(s.icon),
                );
            div()
                .id("settings-keymap-search")
                .test_support()
                .absolute()
                .left(px(SEARCH_LEFT))
                .top(px(SEARCH_TOP))
                .w(px(SEARCH_WIDTH))
                .h(px(28.))
                .child(crate::api::kit::Styled::h(input, px(28.)))
        };
        let find_button = {
            let weak = cx.weak_entity();
            Self::keymap_icon_button(
                "settings-keymap-find-shortcut",
                "通过快捷键查找操作",
                FIND_LEFT,
                true,
                s,
                move |_: &ClickEvent, window, cx| {
                    let _ = weak.update(cx, |this, cx| this.keymap_open_find_shortcut(window, cx));
                },
                div()
                    .relative()
                    .size(px(14.))
                    .child(
                        crate::api::kit::component::Icon::default()
                            .data(FIND_SHORTCUT_SVG)
                            .size(px(14.))
                            .text_color(hsla(TOOLBAR_ICON)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(8.))
                            .top(px(8.))
                            .size(px(3.))
                            .bg(hsla(0x54_8A_F7)),
                    )
                    .into_any_element(),
            )
        };
        let clear_filter_button: Option<AnyElement> = if self.shortcut_filter.is_some() {
            let weak = cx.weak_entity();
            Some(Self::keymap_icon_button(
                "settings-keymap-clear-filter",
                "清除筛选",
                CLEAR_LEFT,
                true,
                s,
                move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.keymap_clear_shortcut_filter(cx));
                },
                crate::api::kit::component::Icon::default()
                    .data(CLEAR_FILTER_SVG)
                    .size(px(10.))
                    .text_color(hsla(TOOLBAR_ICON))
                    .into_any_element(),
            ))
        } else {
            None
        };

        // ---------- 动作树 ----------
        let mut row_elements: Vec<AnyElement> = Vec::with_capacity(rows.len());
        let mut seen_action_ids: HashMap<&str, usize> = HashMap::new();
        for (index, row) in rows.iter().enumerate() {
            let selected = selected_key.as_deref() == Some(row.key.as_str());
            match &row.kind {
                RowKind::Group {
                    title,
                    depth,
                    expandable,
                    expanded,
                } => {
                    let row_id = if *depth == 0 {
                        row.key
                            .strip_prefix("group:")
                            .map(|id| format!("settings-keymap-group-{id}"))
                            .unwrap_or_else(|| format!("settings-keymap-row-{index}"))
                    } else {
                        format!("settings-keymap-subgroup-{index}")
                    };
                    let weak = cx.weak_entity();
                    let click_key = row.key.clone();
                    let indent = (*depth as f32) * 19. + 4.;
                    row_elements.push(
                        div()
                            .id(SharedString::from(row_id))
                            .aria_label(title.clone())
                            .test_support()
                            .relative()
                            .h(px(ROW_HEIGHT))
                            .w_full()
                            .flex_none()
                            .flex()
                            .items_center()
                            .pl(px(indent))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .when(selected, |this| this.bg(hsla(SELECTED_UNFOCUSED)))
                            .when(!selected, |this| {
                                this.hover(|style| style.bg(s.row_hover_bg))
                            })
                            .on_click(move |_: &ClickEvent, _, cx| {
                                let key = click_key.clone();
                                let _ = weak.update(cx, |this, cx| {
                                    this.keymap_toggle_group(key.clone(), cx);
                                    this.selected_key = Some(key);
                                    this.selected_action = None;
                                    cx.notify();
                                });
                            })
                            .child(
                                div()
                                    .w(px(12.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(if *expandable {
                                        crate::api::kit::component::Icon::default()
                                            .data(if *expanded {
                                                CHEVRON_DOWN_SVG
                                            } else {
                                                CHEVRON_RIGHT_SVG
                                            })
                                            .size(px(6.))
                                            .text_color(hsla(ARROW_COLOR))
                                            .into_any_element()
                                    } else {
                                        div().size(px(1.)).into_any_element()
                                    }),
                            )
                            .child(div().w(px(7.)).flex_none())
                            .child(
                                div()
                                    .w(px(14.))
                                    .h(px(12.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        crate::api::kit::component::Icon::default()
                                            .data(FOLDER_SVG)
                                            .size(px(14.))
                                            .text_color(s.icon),
                                    ),
                            )
                            .child(div().w(px(5.)).flex_none())
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .text_color(s.text)
                                    .child(title_fragments(title, &query, s.text, s)),
                            )
                            .into_any_element(),
                    );
                }
                RowKind::Action {
                    node,
                    depth,
                    modified,
                } => {
                    let count = seen_action_ids.entry(node.id.as_str()).or_insert(0);
                    *count += 1;
                    let row_id = if *count == 1 {
                        format!("settings-keymap-action-{}", node.id)
                    } else {
                        format!("settings-keymap-action-{}-{}", node.id, *count)
                    };
                    let weak = cx.weak_entity();
                    let action_id = node.id.clone();
                    let click_key = row.key.clone();
                    let indent = (*depth as f32) * 19. + 61.;
                    let title_color = if *modified { s.link } else { s.text };
                    let shortcut_text = bindings
                        .get(&node.id)
                        .map(|keystrokes| format_keystrokes(keystrokes).to_string());
                    let mut row_el = div()
                        .id(SharedString::from(row_id))
                        .aria_label(node.title.clone())
                        .test_support()
                        .relative()
                        .h(px(ROW_HEIGHT))
                        .w_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .pl(px(indent))
                        .rounded(px(4.))
                        .cursor_pointer()
                        .when(selected, |this| this.bg(hsla(SELECTED_UNFOCUSED)))
                        .when(!selected, |this| {
                            this.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let key = click_key.clone();
                            let action = action_id.clone();
                            let _ = weak.update(cx, |this, cx| {
                                this.keymap_select_row(key.clone(), Some(action.clone()), cx);
                            });
                        })
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(16.))
                                .child(title_fragments(&node.title, &query, title_color, s)),
                        );
                    if let Some(shortcut_text) = shortcut_text {
                        row_el = row_el.child(
                            div()
                                .absolute()
                                .right(px(19.))
                                .top(px(2.))
                                .flex()
                                .items_center()
                                .gap(px(2.))
                                .children(
                                    shortcut_text
                                        .split_whitespace()
                                        .flat_map(|chord| chord.split('+'))
                                        .filter(|token| !token.is_empty())
                                        .map(|token| {
                                            div()
                                                .h(px(19.))
                                                .px(px(4.))
                                                .flex()
                                                .items_center()
                                                .rounded(px(4.))
                                                .border_1()
                                                .border_color(hsla(KEYCAP_BORDER))
                                                .text_size(px(11.))
                                                .line_height(px(16.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(hsla(KEYCAP_TEXT))
                                                .child(token.to_string())
                                                .into_any_element()
                                        }),
                                ),
                        );
                    }
                    row_elements.push(row_el.into_any_element());
                }
            }
        }
        if row_elements.is_empty() {
            row_elements.push(
                div()
                    .h(px(ROW_HEIGHT))
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.))
                    .text_color(s.text_secondary)
                    .child("没有匹配的操作")
                    .into_any_element(),
            );
        }
        let tree_box = div()
            .id("settings-keymap-tree")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(TREE_TOP))
            .w(px(PAGE_WIDTH))
            .h(px(TREE_HEIGHT))
            .border_1()
            .border_color(s.border)
            .overflow_hidden()
            .child(
                div()
                    .id("settings-keymap-tree-scroll")
                    .test_support()
                    .relative()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.tree_scroll)
                    .px(px(TREE_PAD_X))
                    .pt(px(TREE_PAD_TOP))
                    .child(div().flex().flex_col().w_full().children(row_elements)),
            )
            .child(
                crate::api::kit::component::scroll::Scrollbar::vertical(&self.tree_scroll)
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

        let mut page = div()
            .id("settings-keymap-page")
            .test_support()
            .relative()
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(scheme_combo)
            .child(help_button)
            .child(gear_button)
            .child(link_button)
            .child(separator)
            .child(expand_button)
            .child(collapse_button)
            .child(edit_button)
            .child(search_field)
            .child(find_button);
        if let Some(clear) = clear_filter_button {
            page = page.child(clear);
        }
        page = page.child(tree_box);

        // ---------- 菜单覆盖层 ----------
        if self.open_menu.is_some() || self.help_open {
            let weak = cx.weak_entity();
            page = page.child(
                div()
                    .id("settings-keymap-menu-backdrop")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(PAGE_WIDTH))
                    .h(px(PAGE_HEIGHT))
                    .occlude()
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.keymap_close_menu(cx));
                    }),
            );
        }
        if self.help_open {
            let description = scheme_description(cx, &service, self, &self.active_scheme);
            page = page.child(
                div()
                    .id("settings-keymap-help-popup")
                    .test_support()
                    .absolute()
                    .left(px(150.))
                    .top(px(30.))
                    .w(px(320.))
                    .p(px(8.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.menu_border)
                    .bg(s.menu_bg)
                    .occlude()
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(s.text)
                    .child(description),
            );
        }
        if self.open_menu == Some(KeymapMenu::Scheme) {
            let options = sorted_dropdown_schemes(&service, &self.user_schemes);
            let mut menu = div()
                .id("settings-keymap-scheme-menu")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(34.))
                .w(px(200.))
                .p(px(4.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .flex()
                .flex_col()
                .occlude();
            for (index, (id, display, builtin)) in options.into_iter().enumerate() {
                let selected = id == self.active_scheme;
                let weak = cx.weak_entity();
                let pick = id.clone();
                let label = if builtin {
                    display
                } else {
                    format!(" {display}")
                };
                menu = menu.child(menu_item_row(
                    format!("settings-keymap-scheme-option-{index}"),
                    label,
                    selected,
                    true,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let id = pick.clone();
                        let _ = weak.update(cx, |this, cx| this.keymap_pick_scheme(id, cx));
                    },
                ));
            }
            page = page.child(controls::choice_popup(menu));
        }
        if self.open_menu == Some(KeymapMenu::Gear) {
            let active_is_user = self.keymap_is_user_scheme(&self.active_scheme);
            let reset_enabled = self
                .user_schemes
                .iter()
                .find(|user| user.name == self.active_scheme)
                .is_some_and(|user| !user.overrides.is_empty());
            let mut menu = div()
                .id("settings-keymap-gear-menu")
                .test_support()
                .absolute()
                .left(px(200.))
                .top(px(30.))
                .w(px(200.))
                .p(px(4.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .flex()
                .flex_col()
                .occlude();
            {
                let weak = cx.weak_entity();
                menu = menu.child(menu_item_row(
                    "settings-keymap-gear-copy",
                    "复制…",
                    false,
                    true,
                    s,
                    move |_: &ClickEvent, window, cx| {
                        let _ = weak.update(cx, |this, cx| this.keymap_gear_copy(window, cx));
                    },
                ));
            }
            {
                let weak = cx.weak_entity();
                menu = menu.child(menu_item_row(
                    "settings-keymap-gear-rename",
                    "重命名…",
                    false,
                    active_is_user,
                    s,
                    move |_: &ClickEvent, window, cx| {
                        let _ = weak.update(cx, |this, cx| this.keymap_gear_rename(window, cx));
                    },
                ));
            }
            {
                let weak = cx.weak_entity();
                menu = menu.child(menu_item_row(
                    "settings-keymap-gear-reset",
                    "恢复默认设置",
                    false,
                    active_is_user && reset_enabled,
                    s,
                    move |_: &ClickEvent, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.keymap_gear_reset(cx));
                    },
                ));
            }
            {
                let weak = cx.weak_entity();
                menu = menu.child(menu_item_row(
                    "settings-keymap-gear-delete",
                    "删除…",
                    false,
                    active_is_user,
                    s,
                    move |_: &ClickEvent, window, cx| {
                        let _ = weak.update(cx, |this, cx| this.keymap_gear_delete(window, cx));
                    },
                ));
            }
            page = page.child(controls::choice_popup(menu));
        }

        // ---------- 对话框 ----------
        if let Some(dialog) = self.dialog.clone() {
            let dialog_el = self.keymap_dialog_element(s, &dialog, &service, cx);
            page = page.child(dialog_el);
        }
        page.into_any_element()
    }

    fn keymap_dialog_element(
        &self,
        s: &Settings,
        dialog: &KeymapDialog,
        service: &KeymapService,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let backdrop = {
            let weak = cx.weak_entity();
            div()
                .id("settings-keymap-dialog-backdrop")
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(PAGE_WIDTH))
                .h(px(PAGE_HEIGHT))
                .occlude()
                .on_click(move |_: &ClickEvent, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.keymap_close_dialog(cx));
                })
        };
        let (title, width, height): (String, f32, f32) = match dialog {
            KeymapDialog::EditShortcuts { .. } => (DIALOG_EDIT_TITLE.to_string(), 440., 252.),
            KeymapDialog::AddShortcut { .. } => (DIALOG_ADD_SHORTCUT_TITLE.to_string(), 440., 216.),
            KeymapDialog::Conflict { .. } => (DIALOG_CONFLICT_TITLE.to_string(), 460., 214.),
            KeymapDialog::SchemeCopy => (DIALOG_COPY_TITLE.to_string(), 400., 168.),
            KeymapDialog::SchemeRename => (DIALOG_RENAME_TITLE.to_string(), 400., 168.),
            KeymapDialog::SchemeDelete => (DIALOG_DELETE_TITLE.to_string(), 400., 152.),
            KeymapDialog::FindShortcut => (DIALOG_FIND_SHORTCUT_TITLE.to_string(), 440., 180.),
        };
        let left = (PAGE_WIDTH - width) / 2.;
        let top = 130.;
        let mut panel = div()
            .id("settings-keymap-dialog")
            .test_support()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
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
                    .id("settings-keymap-dialog-title")
                    .test_support()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(title),
            );
        match dialog {
            KeymapDialog::SchemeCopy | KeymapDialog::SchemeRename => {
                let input = Input::new(&self.scheme_name_input)
                    .aria_label("按键映射名称")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(8.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .rounded(px(4.));
                panel = panel
                    .child(
                        div()
                            .id("settings-keymap-scheme-name")
                            .test_support()
                            .w_full()
                            .h(px(28.))
                            .child(crate::api::kit::Styled::h(input, px(28.))),
                    )
                    .child(
                        div()
                            .id("settings-keymap-scheme-hint")
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .child(DIALOG_SCHEME_HINT),
                    );
                if let Some(error) = &self.scheme_name_error {
                    panel = panel.child(
                        div()
                            .id("settings-keymap-scheme-error")
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.error)
                            .child(error.clone()),
                    );
                }
                let weak_cancel = cx.weak_entity();
                let weak_ok = cx.weak_entity();
                panel = panel.child(div().flex_1()).child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-keymap-scheme-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_cancel.update(cx, |this, cx| {
                                    this.keymap_close_dialog(cx);
                                });
                            },
                        ))
                        .child(controls::outline_button(
                            "settings-keymap-scheme-ok",
                            "确定",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_ok.update(cx, |this, cx| {
                                    this.keymap_confirm_scheme_name(cx);
                                });
                            },
                        )),
                );
            }
            KeymapDialog::SchemeDelete => {
                let body = DIALOG_DELETE_BODY.replace("{name}", &self.active_scheme);
                let weak_cancel = cx.weak_entity();
                let weak_ok = cx.weak_entity();
                panel = panel
                    .child(
                        div()
                            .id("settings-keymap-delete-message")
                            .test_support()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .child(body),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(controls::outline_button(
                                "settings-keymap-delete-cancel",
                                "取消",
                                72.,
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    let _ = weak_cancel.update(cx, |this, cx| {
                                        this.keymap_close_dialog(cx);
                                    });
                                },
                            ))
                            .child(controls::outline_button(
                                "settings-keymap-delete-ok",
                                "删除",
                                72.,
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    let _ = weak_ok.update(cx, |this, cx| {
                                        this.keymap_confirm_scheme_delete(cx);
                                    });
                                },
                            )),
                    );
            }
            KeymapDialog::EditShortcuts { action } => {
                let action = action.clone();
                let action_title = Self::keymap_action_title(cx, &action);
                let bindings = effective_binding_map(service, self);
                let current = bindings.get(&action).cloned();
                let has_own_override = self
                    .user_schemes
                    .iter()
                    .find(|user| user.name == self.active_scheme)
                    .is_some_and(|user| user.overrides.contains_key(&action));
                let reference = Self::keymap_reference_shortcut(cx, &action);
                panel = panel.child(
                    div()
                        .id("settings-keymap-edit-action")
                        .test_support()
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(s.text)
                        .child(action_title),
                );
                if let Some(shortcut) = &current {
                    panel = panel.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .child(format!("当前快捷键: {}", format_keystrokes(shortcut))),
                    );
                }
                if let Some(reference) = &reference {
                    panel = panel.child(
                        div()
                            .id("settings-keymap-edit-reference")
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .child(format!(
                                "{}: {reference}",
                                super::tr(cx, "settings.keymap.reference_prefix")
                            )),
                    );
                }
                let weak_add = cx.weak_entity();
                let add_action = action.clone();
                let add_btn = div()
                    .id("settings-keymap-edit-add")
                    .test_support()
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(s.input_border)
                    .cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .text_size(px(13.))
                    .text_color(s.text)
                    .child("添加键盘快捷键")
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let action = add_action.clone();
                        let _ = weak_add.update(cx, |this, cx| {
                            this.keymap_edit_add_shortcut(action, cx);
                        });
                    });
                let mut action_list = div().flex().flex_col().gap(px(6.)).child(add_btn);
                if let Some(shortcut) = &current {
                    let weak_remove = cx.weak_entity();
                    let remove_action = action.clone();
                    action_list = action_list.child(
                        div()
                            .id("settings-keymap-edit-remove")
                            .test_support()
                            .h(px(28.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(s.input_border)
                            .cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .text_size(px(13.))
                            .text_color(s.text)
                            .child(format!("移除 {}", format_keystrokes(shortcut)))
                            .on_click(move |_: &ClickEvent, _, cx| {
                                let action = remove_action.clone();
                                let _ = weak_remove.update(cx, |this, cx| {
                                    this.keymap_edit_remove_shortcut(action, cx);
                                });
                            }),
                    );
                }
                if has_own_override {
                    let weak_reset = cx.weak_entity();
                    let reset_action = action.clone();
                    action_list = action_list.child(
                        div()
                            .id("settings-keymap-edit-reset")
                            .test_support()
                            .h(px(28.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(s.input_border)
                            .cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .text_size(px(13.))
                            .text_color(s.text)
                            .child("重置快捷键")
                            .on_click(move |_: &ClickEvent, _, cx| {
                                let action = reset_action.clone();
                                let _ = weak_reset.update(cx, |this, cx| {
                                    this.keymap_edit_reset_action(action, cx);
                                });
                            }),
                    );
                }
                let weak_cancel = cx.weak_entity();
                panel = panel.child(action_list).child(div().flex_1()).child(
                    div().flex().justify_end().child(controls::outline_button(
                        "settings-keymap-edit-cancel",
                        "取消",
                        72.,
                        true,
                        s,
                        move |_: &ClickEvent, _, cx| {
                            let _ = weak_cancel.update(cx, |this, cx| {
                                this.keymap_close_dialog(cx);
                            });
                        },
                    )),
                );
            }
            KeymapDialog::AddShortcut { action } => {
                let action_title = Self::keymap_action_title(cx, action);
                let input = Input::new(&self.shortcut_input)
                    .aria_label("快捷键")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(8.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .rounded(px(4.));
                panel = panel
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(s.text)
                            .child(action_title),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .child("快捷键（gpui 键串，如 Ctrl+Alt+K）："),
                    )
                    .child(
                        div()
                            .id("settings-keymap-shortcut-input")
                            .test_support()
                            .w_full()
                            .h(px(28.))
                            .child(crate::api::kit::Styled::h(input, px(28.))),
                    );
                if let Some(error) = &self.shortcut_error {
                    panel = panel.child(
                        div()
                            .id("settings-keymap-shortcut-error")
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.error)
                            .child(error.clone()),
                    );
                }
                let weak_cancel = cx.weak_entity();
                let weak_ok = cx.weak_entity();
                panel = panel.child(div().flex_1()).child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-keymap-shortcut-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_cancel.update(cx, |this, cx| {
                                    this.keymap_close_dialog(cx);
                                });
                            },
                        ))
                        .child(controls::outline_button(
                            "settings-keymap-shortcut-ok",
                            "确定",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_ok.update(cx, |this, cx| {
                                    this.keymap_confirm_add_shortcut(cx);
                                });
                            },
                        )),
                );
            }
            KeymapDialog::Conflict {
                action,
                keystrokes,
                conflicts,
            } => {
                let action_title = Self::keymap_action_title(cx, action);
                let conflict_titles: Vec<String> = conflicts
                    .iter()
                    .map(|id| Self::keymap_action_title(cx, id))
                    .collect();
                panel = panel
                    .child(
                        div()
                            .id("settings-keymap-conflict-message")
                            .test_support()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(s.text)
                            .child(DIALOG_CONFLICT_BODY),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .child(format!(
                                "{} ({}) → {}",
                                action_title,
                                format_keystrokes(keystrokes),
                                conflict_titles.join("、")
                            )),
                    )
                    .child(div().flex_1())
                    .child({
                        let weak_remove = cx.weak_entity();
                        let weak_keep = cx.weak_entity();
                        let weak_cancel = cx.weak_entity();
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(controls::outline_button(
                                "settings-keymap-conflict-remove",
                                "移除",
                                72.,
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    let _ = weak_remove.update(cx, |this, cx| {
                                        this.keymap_resolve_conflict("remove", cx);
                                    });
                                },
                            ))
                            .child(controls::outline_button(
                                "settings-keymap-conflict-keep",
                                "保留",
                                72.,
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    let _ = weak_keep.update(cx, |this, cx| {
                                        this.keymap_resolve_conflict("keep", cx);
                                    });
                                },
                            ))
                            .child(controls::outline_button(
                                "settings-keymap-conflict-cancel",
                                "取消",
                                72.,
                                true,
                                s,
                                move |_: &ClickEvent, _, cx| {
                                    let _ = weak_cancel.update(cx, |this, cx| {
                                        this.keymap_resolve_conflict("cancel", cx);
                                    });
                                },
                            ))
                    });
            }
            KeymapDialog::FindShortcut => {
                let input = Input::new(&self.filter_input)
                    .aria_label("快捷键")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(8.))
                    .bg(s.input_bg)
                    .border_color(s.input_border)
                    .text_color(s.text)
                    .text_size(px(13.))
                    .rounded(px(4.));
                panel = panel
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.text_secondary)
                            .child("输入快捷键过滤动作（gpui 键串，如 Ctrl+S）："),
                    )
                    .child(
                        div()
                            .id("settings-keymap-filter-input")
                            .test_support()
                            .w_full()
                            .h(px(28.))
                            .child(crate::api::kit::Styled::h(input, px(28.))),
                    );
                if let Some(error) = &self.filter_error {
                    panel = panel.child(
                        div()
                            .id("settings-keymap-filter-error")
                            .test_support()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(s.error)
                            .child(error.clone()),
                    );
                }
                let weak_cancel = cx.weak_entity();
                let weak_ok = cx.weak_entity();
                panel = panel.child(div().flex_1()).child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(controls::outline_button(
                            "settings-keymap-filter-cancel",
                            "取消",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_cancel.update(cx, |this, cx| {
                                    this.keymap_close_dialog(cx);
                                });
                            },
                        ))
                        .child(controls::outline_button(
                            "settings-keymap-filter-ok",
                            "确定",
                            72.,
                            true,
                            s,
                            move |_: &ClickEvent, _, cx| {
                                let _ = weak_ok.update(cx, |this, cx| {
                                    this.keymap_confirm_find_shortcut(cx);
                                });
                            },
                        )),
                );
            }
        }
        div()
            .id("settings-keymap-dialog-layer")
            .test_support()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(PAGE_WIDTH))
            .h(px(PAGE_HEIGHT))
            .child(backdrop)
            .child(panel)
            .into_any_element()
    }
}

impl OwnedPageState for KeymapState {
    const PAGE_ID: &'static str = "keymap";
    const KEY_PREFIX: &'static str = KEYMAP_SETTINGS_KEY;

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.input_entities()
    }

    fn is_dirty(&self, _cx: &App) -> bool {
        self.keymap_dirty()
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        self.keymap_validate(cx)
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.keymap_dirty() {
            return Vec::new();
        }
        let value = serde_json::to_value(self.keymap_settings_snapshot())
            .expect("键位方案仅包含可序列化的字符串、列表和映射");
        vec![(
            KEYMAP_SETTINGS_KEY.to_owned(),
            SettingScope::Application,
            value,
        )]
    }

    fn mark_saved(&mut self, _cx: &App) {
        self.keymap_mark_saved();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keymap_discard(window, cx);
    }

    fn after_apply(
        &mut self,
        application: Option<&Application>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.keymap_apply_runtime(application, cx)?;
        self.keymap_mark_saved();
        Ok(())
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        self.keymap_page(style, cx)
    }
}

impl SettingsPagesHost {
    pub fn keymap_dirty(&self, cx: &App) -> bool {
        self.owned_page_state::<KeymapState>(cx).keymap_dirty()
    }

    pub fn keymap_active_scheme(&self, cx: &App) -> String {
        self.owned_page_state::<KeymapState>(cx)
            .active_scheme
            .clone()
    }

    pub fn keymap_active_scheme_display(&self, cx: &App) -> String {
        self.owned_page_state::<KeymapState>(cx)
            .keymap_active_scheme_display()
    }

    pub fn keymap_user_scheme_names(&self, cx: &App) -> Vec<String> {
        self.owned_page_state::<KeymapState>(cx)
            .user_schemes
            .iter()
            .map(|user| user.name.clone())
            .collect()
    }

    pub fn keymap_user_scheme_parent(&self, cx: &App, name: &str) -> Option<Option<String>> {
        self.owned_page_state::<KeymapState>(cx)
            .user_schemes
            .iter()
            .find(|user| user.name == name)
            .map(|user| user.parent.clone())
    }

    pub fn keymap_user_scheme_overrides(
        &self,
        cx: &App,
        name: &str,
    ) -> Option<BTreeMap<String, Option<String>>> {
        self.owned_page_state::<KeymapState>(cx)
            .user_schemes
            .iter()
            .find(|user| user.name == name)
            .map(|user| user.overrides.clone())
    }

    pub fn keymap_selected_action(&self, cx: &App) -> Option<String> {
        self.owned_page_state::<KeymapState>(cx)
            .selected_action
            .clone()
    }

    pub fn keymap_selected_key(&self, cx: &App) -> Option<String> {
        self.owned_page_state::<KeymapState>(cx)
            .selected_key
            .clone()
    }

    pub fn keymap_menu_open(&self, cx: &App) -> Option<&'static str> {
        match self.owned_page_state::<KeymapState>(cx).open_menu {
            Some(KeymapMenu::Scheme) => Some("scheme"),
            Some(KeymapMenu::Gear) => Some("gear"),
            None => None,
        }
    }

    pub fn keymap_dialog_kind(&self, cx: &App) -> Option<&'static str> {
        self.owned_page_state::<KeymapState>(cx)
            .dialog
            .as_ref()
            .map(KeymapDialog::kind)
    }

    pub fn keymap_dialog_error(&self, cx: &App) -> Option<String> {
        let state = self.owned_page_state::<KeymapState>(cx);
        state
            .scheme_name_error
            .as_ref()
            .or(state.shortcut_error.as_ref())
            .or(state.filter_error.as_ref())
            .cloned()
    }

    pub fn keymap_search_input(&self, cx: &App) -> Entity<InputState> {
        self.owned_page_state::<KeymapState>(cx)
            .search_input
            .clone()
    }

    pub fn keymap_shortcut_input(&self, cx: &App) -> Entity<InputState> {
        self.owned_page_state::<KeymapState>(cx)
            .shortcut_input
            .clone()
    }

    pub fn keymap_scheme_name_input(&self, cx: &App) -> Entity<InputState> {
        self.owned_page_state::<KeymapState>(cx)
            .scheme_name_input
            .clone()
    }

    pub fn keymap_filter_input(&self, cx: &App) -> Entity<InputState> {
        self.owned_page_state::<KeymapState>(cx)
            .filter_input
            .clone()
    }
}
