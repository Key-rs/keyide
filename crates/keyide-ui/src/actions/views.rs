//! 视图组（F-4）：窗口菜单的成员由工具窗注册表现算。

use gpui_kit::component::dock::DockPlacement;

use crate::actions::builtin::{FocusToolWindow, MENU_SEARCH};
use crate::actions::kernel::{ActionId, ActionRegistry, Entry, Member};
use crate::actions::keymap;
use crate::panels::PanelName;
use crate::tool_windows::registry::{Registry, ToolWindowContribution};

/// 平台"Id 去空格"的落地：按 `-`/`_` 切词，逐词首字母大写。
pub fn pascal(name: &str) -> String {
    name.split(['-', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

pub fn activate_id(name: &str) -> String {
    format!("Activate{}ToolWindow", pascal(name))
}

fn mnemonic(action_id: &str) -> u32 {
    keymap::bindings()
        .iter()
        .filter(|binding| binding.action == action_id)
        .filter_map(|binding| match binding.keystrokes.as_bytes() {
            [b'a', b'l', b't', b'-', digit] if digit.is_ascii_digit() => Some(u32::from(*digit)),
            _ => None,
        })
        .min()
        .unwrap_or(u32::MAX)
}

/// 唯一的筛选+排序口：滤掉中心区，按平台比较器排序。
pub fn tool_windows(panels: &Registry) -> Vec<&ToolWindowContribution> {
    let mut out: Vec<&ToolWindowContribution> = panels
        .tool_windows()
        .iter()
        .filter(|panel| panel.anchor != DockPlacement::Center)
        .collect();
    out.sort_by(|a, b| {
        mnemonic(&activate_id(a.name.0))
            .cmp(&mnemonic(&activate_id(b.name.0)))
            .then_with(|| a.name.0.to_lowercase().cmp(&b.name.0.to_lowercase()))
    });
    out
}

/// 读面板注册表，往动作注册表里写 `Activate<Id>ToolWindow` 条目。
pub fn entries(panels: &Registry, actions: &mut ActionRegistry) -> Vec<String> {
    let mut failures = Vec::new();
    for panel in tool_windows(panels) {
        let name = panel.name.0;
        let entry = Entry::live(panel.title, MENU_SEARCH, move || {
            Box::new(FocusToolWindow(PanelName(name)))
        });
        if let Some(failure) = actions.register(ActionId::new(activate_id(name)), entry) {
            failures.push(failure);
        }
    }
    failures
}

/// 窗口组的成员。
pub fn members(panels: &Registry) -> Vec<Member> {
    tool_windows(panels)
        .into_iter()
        .map(|panel| Member::Action(ActionId::new(activate_id(panel.name.0))))
        .collect()
}
