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

/// 平台 `getMnemonicForToolWindow`（`platform/platform-impl/src/com/intellij/ide/actions/ActivateToolWindowAction.kt:89-112`，
/// 其中 `:80` 是 `"Activate${id.replace(" ", "")}ToolWindow"`、`:106` 是 `VK_0..VK_9` 那格、
/// `:112` 返回 `-1`）：
/// 只有"修饰键恰为 Alt 且主键是数字"的快捷键才算数，返回那个数字字符；否则不计（折成 `u32::MAX`）。
/// `alt-f12` 主键不是数字 ⇒ 落 `u32::MAX`（平台折成 `Integer.MAX_VALUE`）。
/// 我们的"活动键位表"就是 `keymap::bindings()`。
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
        .min() // 差形已登记：同一动作多条时取最小，平台取键表第一条命中——要确定性，不逐位复刻。
        .unwrap_or(u32::MAX)
}

/// **唯一的筛选+排序口**：`entries` 与 `members` 都走它，避免"登记了却不在菜单里"的裂缝。
/// 滤掉中心区（编辑区不是工具窗口，平台只遍历 `manager.getToolWindows()`，
/// `platform/platform-impl/src/com/intellij/ide/actions/ToolWindowsGroup.java:51` 的
/// `manager.getToolWindows()`），
/// 再按平台比较器排（同文件 `:75` 的 `sort`、`:79-80` 的 comparator、`:83-86` 把 `-1` 折成
/// `Integer.MAX_VALUE`）。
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
    use crate::plugin::{
        PanelFactory, PanelName, Registry, ToolWindowContribution, ToolWindowExtensions,
    };
    use gpui_kit::TestAppContext;
    use gpui_kit::component::dock::DockPlacement;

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

    /// 夹具标题：一条与任何面板名都不相同的固定串。生产里 `title` 是中文界面名
    /// （`terminal` 面板的 title 就是「终端」，`src/plugins/terminal.rs:18`），`name` 是
    /// kebab/小写英文，两者必然不同形。夹具若把 `title` 写成 `name`（brief 原样如此），
    /// 下面"标题必须取自注册表那条贡献的 title"就成了同义反复，`entries` 误读
    /// `panel.name.0` 也没人报警——真机上画面会立刻变英文。
    const FIXTURE_TITLE: &str = "夹具标题";

    fn fake(name: &'static str, order: u32) -> ToolWindowContribution {
        anchored(name, DockPlacement::Left, order)
    }

    fn anchored(name: &'static str, anchor: DockPlacement, order: u32) -> ToolWindowContribution {
        // 夹具照 `src/plugin/mod.rs` 测试里的工厂写法（现居 `:195`）：闭包在注册表测试里绝不该被调到。
        let factory: PanelFactory = std::sync::Arc::new(|_, _| panic!("夹具只读名字，不该建视图"));
        // `order` 由调用点显式给常量：`Registry::accept`（`src/plugin/mod.rs`，现居 `:130-146`）要求
        // **同一 anchor 内 order 唯一**，一个测试里灌五条就得给五个互不相同的值（`DockPlacement`
        // 只有 Center/Left/Bottom/Right 四格，靠 anchor 腾不出五个位置）。
        // 不用模块级自增静态量：并行用例会让它交错推进，夹具 order 成为不确定的数，是将来的偶红源。
        // 视图层不读 order——筛选只看 anchor、排序只看 mnemonic 与名字。若排序哪天吃了 order，
        // `members_follow_the_platform_comparator_not_the_registry_order` 立刻红，正是要它红。
        ToolWindowContribution {
            name: PanelName(name),
            title: FIXTURE_TITLE,
            hint: "测试用的贡献。",
            anchor,
            icon: None,
            closable: true,
            split: false,
            order,
            plugin: "fake",
            factory,
            extensions: ToolWindowExtensions::NONE,
        }
    }

    #[test]
    fn members_follow_the_platform_comparator_not_the_registry_order() {
        // 平台比较器：先 Alt+数字 的数字（`ActivateToolWindowAction.kt:89-112`），
        // 其余 Integer.MAX_VALUE，再按 id 大小写不敏感字母序（`ToolWindowsGroup.java:75-88`）。
        // 故意按乱序灌进去，输出必须被排成平台那个序。
        let mut panels = Registry::new();
        // (面板名, 夹具 order)：名字乱序灌入才是本条要证的事，order 只用来满足 `accept`
        // 的同 anchor 唯一性前提，给五个互不相同的常量，绝不参与排序（见 `anchored` 注释）。
        for (name, order) in [
            ("terminal", 10),
            ("Problems", 11),
            ("structure", 12),
            ("commit", 13),
            ("project", 14),
        ] {
            panels.accept(fake(name, order)).unwrap();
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
        panels.accept(fake("project", 20)).unwrap();
        panels
            .accept(anchored("editor", DockPlacement::Center, 21))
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
        panels.accept(fake("project", 30)).unwrap();
        let mut actions = ActionRegistry::default();
        let failures = entries(&panels, &mut actions);
        assert!(failures.is_empty(), "登记失败: {failures:?}");
        assert_eq!(
            members(&panels),
            vec![Member::Action(ActionId::new("ActivateProjectToolWindow"))]
        );
        // 比的是夹具那条 title，而夹具的 title 与 name 互不相同（见 `FIXTURE_TITLE`）：
        // `entries` 若错取 `panel.name.0`，这里拿到的是 "project"，立刻红。
        assert_eq!(
            actions
                .entry(ActionId::new("ActivateProjectToolWindow"))
                .map(|entry| entry.text.to_string()),
            Some(FIXTURE_TITLE.to_string()),
            "标题必须取自注册表那条贡献的 title，不是 name"
        );

        let mut other = Registry::new();
        other.accept(fake("pull-requests", 31)).unwrap();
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
            let terminal = ActionId::new("ActivateTerminalToolWindow");
            // `.enabled` 单看只能证明"这条 id 登记了"：`Entry::live` 把 enabled 写死成
            // 恒真闭包（`src/action/mod.rs` 里 `Entry::live` 构造 `Kind::Live` 那一支的
            // `enabled: Rc::new(|_| true)`，现居 `:122`）。
            // 真正证明"进菜单栏"的是下面两条 visible。
            assert!(present(terminal.clone(), Place::MainMenu, cx).enabled);
            // visible = `entry.places.contains(&place)`（`src/action/mod.rs` 的 `present()`，
            // 现居 `:263-275`，那一句在 `:274`）。
            // `views::entries` 的位集若被换成不含 MainMenu 的常量，整条窗口菜单变空——本条红。
            assert!(
                present(terminal.clone(), Place::MainMenu, cx).visible,
                "现算的条目必须进常驻菜单栏（位集掉了 MainMenu 就红在这里）"
            );
            // 同一位集的另一格：命令面板。位集若被换成只含 MainMenu 的常量，本条红。
            assert!(
                present(terminal.clone(), Place::ActionSearch, cx).visible,
                "现算的条目同样该进命令面板（位集掉了 ActionSearch 就红在这里）"
            );
            // 文本出自面板注册表的 title：生产里 terminal 面板的 title 是「终端」，
            // 期望串逐字取自 `src/plugins/terminal.rs:18`（同文件 `name` 是 `terminal`）。
            // `entries` 错取 `panel.name.0` 时画面会变英文，这里拦住——不是新算出来的期望值。
            assert_eq!(
                present(terminal, Place::MainMenu, cx).text,
                "终端",
                "条目文本必须取自注册表那条贡献的 title（出处 src/plugins/terminal.rs:18）"
            );
        });
    }
}
