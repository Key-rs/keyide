//! 视图组：窗口菜单的成员由插件注册表现算，不是抄来的表（spec §4.1 第 11 组 + 平台
//! `Activate<Id去空格>ToolWindow` 运行时注册规则）。

use gpui_kit::component::dock::DockPlacement;

use crate::action::keymap;
use crate::action::{ActionId, ActionRegistry, Entry, Member, catalog};
use crate::plugin::{Registry, ToolWindowContribution};

/// 平台"Id 去空格"的落地：按 `-`/`_` 切词，逐词首字母大写。
pub fn pascal(name: &str) -> String {
    // brief 写的是闭包 `|c| c == '-' || c == '_'`，clippy 1.100 的
    // `manual_pattern_char_comparison` 在 `-D warnings` 下打回，故用字符数组（语义等价）。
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

/// 平台 `getMnemonicForToolWindow`（`ActivateToolWindowAction.kt:89-112`）：
/// 只有"修饰键恰为 Alt 且主键是数字"的快捷键才算数，返回那个数字字符；否则 `-1`。
/// `alt-f12` 主键不是数字 ⇒ 落 `u32::MAX`（平台折成 `Integer.MAX_VALUE`）。
/// 我们的"活动键位表"就是 `keymap::bindings()`；同一动作多条时取最小，
/// 平台取的是键表里第一条命中，这里要的是确定性而不是逐位复刻。
fn mnemonic(action_id: &str) -> u32 {
    keymap::bindings()
        .iter()
        .filter(|binding| binding.action == action_id)
        .filter_map(|binding| match binding.keystrokes.as_bytes() {
            // brief 写的是 `Some(*digit)`，那是 `u8`，与下面的 `u32::MAX` 兜底不同型（E0308），
            // 故升成 `u32`；比较语义不变。
            [b'a', b'l', b't', b'-', digit] if digit.is_ascii_digit() => Some(u32::from(*digit)),
            _ => None,
        })
        .min()
        .unwrap_or(u32::MAX)
}

/// **唯一的筛选+排序口**：`entries` 与 `members` 都走它，避免"登记了却不在菜单里"的裂缝。
/// 滤掉中心区（编辑区不是工具窗口，平台只遍历 `manager.getToolWindows()`，
/// `ToolWindowsGroup.java:51-60`），再按平台比较器排（`:75-88`）。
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

/// 纯函数：读面板注册表，往动作注册表里写 `Activate<Id>ToolWindow` 条目。
/// 返回失败清单（id 撞车等），由调用方出声（CONVENTIONS §4）。
pub fn entries(panels: &Registry, actions: &mut ActionRegistry) -> Vec<String> {
    let mut failures = Vec::new();
    for panel in tool_windows(panels) {
        let name = panel.name.0;
        let entry = Entry::live(panel.title, catalog::MENU_SEARCH, move || {
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName(name)))
        });
        if let Some(failure) = actions.register(ActionId::new(activate_id(name)), entry) {
            failures.push(failure);
        }
    }
    failures
}

/// 窗口组的成员。槽位序仍由 `catalog::top_level` 定，这里只给内容——
/// 内容序 = 平台比较器序（见 `tool_windows`），不是注册表灌入序。
pub fn members(panels: &Registry) -> Vec<Member> {
    tool_windows(panels)
        .into_iter()
        .map(|panel| Member::Action(ActionId::new(activate_id(panel.name.0))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{Place, present};
    use crate::plugin::{PanelFactory, PanelName, Registry, ToolWindowContribution};
    use gpui_kit::TestAppContext;
    use gpui_kit::component::dock::DockPlacement;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn pascal_splits_on_dash_and_underscore() {
        assert_eq!(pascal("project"), "Project");
        assert_eq!(pascal("pull-requests"), "PullRequests");
        assert_eq!(pascal("build_tool"), "BuildTool");
    }

    #[test]
    fn the_id_follows_the_platform_spelling() {
        // alt 1 在 $default.xml 里的 id 就是 ActivateProjectToolWindow。
        assert_eq!(
            activate_id("project"),
            "ActivateProjectToolWindow".to_string()
        );
    }

    fn fake(name: &'static str) -> ToolWindowContribution {
        anchored(name, DockPlacement::Left)
    }

    fn anchored(name: &'static str, anchor: DockPlacement) -> ToolWindowContribution {
        // 夹具照 `src/plugin/mod.rs:195` 的写法：工厂闭包在注册表测试里绝不该被调到。
        let factory: PanelFactory = std::sync::Arc::new(|_| panic!("夹具只读名字，不该建视图"));
        // 偏离 brief 的一处：夹具的 `order` 原写死 0，而 `Registry::accept`
        // （`src/plugin/mod.rs:141-150`）要求**同一 anchor 内 order 唯一**——五条 Left 夹具全给 0，
        // 从第二条起就返回 `Err`，测试里的 `.unwrap()` 当场炸；`DockPlacement` 只有
        // Center/Left/Bottom/Right 四格（`gpui-kit/crates/base/src/dock/state.rs:161-170`），
        // 也腾不出五个互不相同、又不会被中心区那道筛选吃掉的 anchor。故 order 由本模块自增：视图层的
        // 筛选只看 anchor、排序只看 mnemonic 与名字，`order` 在这条路上根本不参与，夹具拿几都不改变断言。
        static NEXT_ORDER: AtomicU32 = AtomicU32::new(0);
        let order = NEXT_ORDER.fetch_add(1, Ordering::Relaxed);
        ToolWindowContribution {
            name: PanelName(name),
            // 标题这里直接用面板名，好让下面的断言比的是"注册表给了什么"，不是某个写死的中文串。
            title: name,
            hint: "测试用的贡献。",
            anchor,
            icon: None,
            closable: true,
            split: false,
            order,
            plugin: "fake",
            factory,
        }
    }

    #[test]
    fn members_follow_the_platform_comparator_not_the_registry_order() {
        // 平台比较器：先 Alt+数字 的数字（`ActivateToolWindowAction.kt:89-112`），
        // 其余 Integer.MAX_VALUE，再按 id 大小写不敏感字母序（`ToolWindowsGroup.java:75-88`）。
        // 故意按乱序灌进去，输出必须被排成平台那个序。
        let mut panels = Registry::new();
        for name in ["terminal", "Problems", "structure", "commit", "project"] {
            panels.accept(fake(name)).unwrap();
        }
        let ids: Vec<String> = members(&panels)
            .iter()
            .map(|member| match member {
                Member::Action(id) => id.as_str().to_string(),
                _ => panic!("窗口组不该冒非动作成员"),
            })
            .collect();
        assert_eq!(
            ids,
            vec![
                // project=alt-1、structure=alt-7 抢占前两位；terminal 是 alt-f12，
                // 主键不是数字 ⇒ 与其余面板一起走字母序（commit < problems < terminal）。
                "ActivateProjectToolWindow",
                "ActivateStructureToolWindow",
                "ActivateCommitToolWindow",
                "ActivateProblemsToolWindow",
                "ActivateTerminalToolWindow",
            ],
            "成员序必须等于平台比较器的结果"
        );
    }

    #[test]
    fn the_center_surface_is_not_a_tool_window() {
        // 编辑区占一条 ToolWindowContribution（anchor 为 Center），但它不是工具窗口：
        // 既不进窗口组，也不该登记 ActivateEditorToolWindow 条目。
        let mut panels = Registry::new();
        panels.accept(fake("project")).unwrap();
        panels
            .accept(anchored("editor", DockPlacement::Center))
            .unwrap();
        assert_eq!(
            members(&panels),
            vec![Member::Action(ActionId::new("ActivateProjectToolWindow"))],
            "窗口组里冒出了中心区"
        );
        let mut actions = ActionRegistry::default();
        assert!(entries(&panels, &mut actions).is_empty());
        assert!(
            actions
                .entry(ActionId::new("ActivateEditorToolWindow"))
                .is_none(),
            "中心区被登记成了动作"
        );
    }

    #[test]
    fn entries_and_members_follow_the_registry_not_a_hardcoded_list() {
        // 复用切片 10 的"注册表驱动"证明法：换一个名字进去，输出就得跟着变。
        let mut panels = Registry::new();
        panels.accept(fake("project")).unwrap();
        let mut actions = ActionRegistry::default();
        let failures = entries(&panels, &mut actions);
        assert!(failures.is_empty(), "登记失败: {failures:?}");
        assert_eq!(
            members(&panels),
            vec![Member::Action(ActionId::new("ActivateProjectToolWindow"))]
        );
        assert_eq!(
            actions
                .entry(ActionId::new("ActivateProjectToolWindow"))
                .map(|entry| entry.text.to_string()),
            Some("project".to_string()),
            "标题必须取自注册表那条贡献的 title"
        );

        let mut other = Registry::new();
        other.accept(fake("pull-requests")).unwrap();
        let mut second = ActionRegistry::default();
        assert!(entries(&other, &mut second).is_empty());
        assert_eq!(
            members(&other),
            vec![Member::Action(ActionId::new(
                "ActivatePullRequestsToolWindow"
            ))],
            "换注册表内容就该换成员——不是写死的表"
        );
    }

    #[gpui_kit::test]
    fn a_tool_window_entry_is_visible_in_the_bar(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            assert!(
                present(
                    ActionId::new("ActivateTerminalToolWindow"),
                    Place::MainMenu,
                    cx
                )
                .enabled
            );
        });
    }
}
