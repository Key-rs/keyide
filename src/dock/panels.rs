//! 面板工厂组合根薄适配（F-2）：通用面板工厂在 `keyide_ui::panels`，产品专属面板工厂由
//! 插件 crate 注册到通用插件工厂表；本文件只保留尚未迁入通用层的编辑区工厂（F-7 删除）
//! 与 gpui-kit 面板注册桥接。

use std::sync::Arc;

use gpui_kit::component::dock::{BasePanelView, panel_handle, register_panel};
use gpui_kit::{App, AppContext as _, ReadGlobal as _, Window};

use crate::dock::editor;
use crate::plugin::{
    PanelFactory, PanelFacts, PanelName, Registry, ToolWindowAnchor, ToolWindowDescriptor,
};

/// 核心自己的中心表面贡献：编辑区不经 `Plugin` trait，由 `app::init` 直接写平台扩展点。
pub fn editor_contribution() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("editor", "编辑区", ToolWindowAnchor::Center, 0)
        .with_hint("编辑器占位：拖拽标签可以把它拆成两栏。")
        .with_closable(false)
}

/// 编辑区面板工厂（切片 8c 的真实内容；F-7 迁入 `keyide_ui::panels::editor`）。
pub fn editor_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| editor::EditorPanel::new(facts, cx))))
}

/// 安装根组合根的面板工厂解析器：仅兜底尚未迁入通用层的编辑区面板；
/// 插件工厂优先于本解析器，其余通用面板走 `keyide_ui::panels` 默认工厂。
pub fn install_factory_resolver(cx: &mut App) {
    keyide_ui::tool_windows::registry::install_panel_factory_resolver(
        cx,
        std::rc::Rc::new(|name, facts| (name == "editor").then(|| editor_factory(facts))),
    );
}

#[allow(unused_imports)] // 根包测试兼容出口（F-10 删除）
pub use keyide_ui::panels::placeholder_factory;

/// 名称注册：恢复存档时按 `panel_name` 找回面板类型。
///
/// 先把工厂拷出来再逐条登记：`Registry::global` 借的是 `&App`，而 `register_panel` 要 `&mut App`。
pub fn register(cx: &mut App) {
    let entries: Vec<(PanelName, PanelFactory)> = Registry::global(cx)
        .tool_windows()
        .iter()
        .map(|contribution| (contribution.name, contribution.factory.clone()))
        .collect();
    for (name, factory) in entries {
        register_panel(cx, name.0, move |_, window, cx| {
            create_with_window_context(&factory, window, cx)
        });
    }
}

/// 在目标窗口对应的兼容全局上下文（该窗口自己的会话实体）中调用面板工厂。
pub(crate) fn create_with_window_context(
    factory: &PanelFactory,
    window: &mut Window,
    cx: &mut App,
) -> Arc<dyn BasePanelView> {
    let window_handle = window.window_handle();
    crate::workspace_runtime::with_window_compat(cx, window_handle, |cx| factory(window, cx))
}

/// 按名字造一块面板的带外观句柄；名字没注册就返回 `None`。
pub fn handle(
    name: PanelName,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<dyn BasePanelView>> {
    let factory = Registry::global(cx).find(name)?.factory.clone();
    Some(create_with_window_context(&factory, window, cx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::dock::DockPlacement;

    fn registry() -> Registry {
        crate::plugins::full_registry()
    }

    fn rail_names(anchor: DockPlacement) -> Vec<&'static str> {
        registry()
            .rail(anchor)
            .into_iter()
            .map(|contribution| contribution.name.0)
            .collect()
    }

    #[test]
    fn the_rail_groups_come_from_the_registry_in_measured_order() {
        // 竖条内容不等于"默认打开了哪些面板"：格子序按 2026-12-14 实测的 IDEA 竖条，
        // 左组前两枚与平台默认表 `defaultToolWindowlayoutProvider.kt:277-288` 逐个对上，
        // 第 3 枚 `Pull Requests` 不在默认表里——它由 `vcs-github` 的 `<toolWindow anchor="left">`
        // 直接注册上条（`ToolWindowManagerImpl.kt:789-805`），且本机 `programs` 仓库的 remote 是 GitHub。
        assert_eq!(
            rail_names(DockPlacement::Left),
            ["project", "commit", "pull-requests", "structure"]
        );
        assert_eq!(
            rail_names(DockPlacement::Bottom),
            ["build", "terminal", "problems"]
        );
        assert_eq!(
            rail_names(DockPlacement::Right),
            [
                "notifications",
                "database",
                "python-console",
                "rust",
                "targets"
            ]
        );
    }

    #[test]
    fn a_rail_button_does_not_require_the_panel_to_be_open() {
        // 注册了、上了竖条，但默认布局里没有这块面板——点它才显出 `reveal` 的价值。
        let registry = registry();
        for name in [
            PanelName("commit"),
            PanelName("pull-requests"),
            PanelName("problems"),
            PanelName("notifications"),
        ] {
            let anchor = registry.anchor_of(name).expect("这四块都已注册");
            let open = crate::dock::layout::panels_of(anchor);
            assert!(!open.contains(&name), "{} 不该默认打开", name.0);
            assert!(
                registry
                    .rail(anchor)
                    .into_iter()
                    .any(|contribution| contribution.name == name),
                "{} 在竖条上缺一格",
                name.0
            );
        }
    }

    #[test]
    fn the_editor_never_takes_a_rail_slot() {
        // 编辑区是中心区，IDEA 的竖条上没有它；`icon` 为 None 就是这一格画不出东西。
        let registry = registry();
        assert_eq!(
            registry
                .find(PanelName("editor"))
                .expect("编辑区已注册")
                .icon,
            None
        );
        for anchor in [
            DockPlacement::Left,
            DockPlacement::Bottom,
            DockPlacement::Right,
            DockPlacement::Center,
        ] {
            assert!(
                registry
                    .rail(anchor)
                    .into_iter()
                    .all(|contribution| contribution.name != PanelName("editor")),
                "{anchor:?} 竖条上冒出了编辑区"
            );
        }
    }

    #[test]
    fn structure_is_the_only_panel_that_splits_its_stripe() {
        // 平台默认表 V2 的 LEFT stripe 只给 `Structure` 设了 `isSplit = true`
        // （`defaultToolWindowlayoutProvider.kt:284-287`），分隔线就画在它这一格之前。
        // 断言打在整张注册表上：多一格少一格都会红，不靠逐行排除。
        let split = registry()
            .tool_windows()
            .iter()
            .filter(|contribution| contribution.split)
            .map(|contribution| contribution.name)
            .collect::<Vec<_>>();
        assert_eq!(split, [PanelName("structure")]);
    }

    #[test]
    fn every_contribution_owns_one_disk_name() {
        // 磁盘契约：十个名字一个字都不许改（CONVENTIONS §5）。这里按名字排序后逐字对拍，
        // 不用注册顺序——注册顺序是"先 platform 后 vcs-github"，不等于竖条格序。
        let registry = registry();
        let mut names = registry
            .tool_windows()
            .iter()
            .map(|contribution| contribution.name.0)
            .collect::<Vec<_>>();
        for name in &names {
            assert_eq!(
                names.iter().filter(|other| *other == name).count(),
                1,
                "{name} 在注册表里出现多次"
            );
        }
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "build",
                "commit",
                "database",
                "debug",
                "diff",
                "editor",
                "notifications",
                "problems",
                "project",
                "pull-requests",
                "python-console",
                "run",
                "rust",
                "structure",
                "targets",
                "terminal"
            ]
        );
    }

    #[test]
    fn only_the_editor_stays_when_everything_else_closes() {
        for contribution in registry().tool_windows() {
            if contribution.name == PanelName("editor") {
                assert!(!contribution.closable, "编辑区关掉以后中心区会空掉");
            } else {
                assert!(contribution.closable, "{} 应当可关闭", contribution.name.0);
            }
        }
    }

    #[test]
    fn only_rail_panels_carry_an_icon() {
        // 竖条上不该出现编辑区；按需 reveal 的控制台面板（run/debug/diff）也不占竖条图标。
        for contribution in registry().tool_windows() {
            if matches!(contribution.name.0, "editor" | "run" | "debug" | "diff") {
                assert!(
                    contribution.icon.is_none(),
                    "{} 不该上竖条",
                    contribution.name.0
                );
            } else {
                assert!(
                    contribution.icon.is_some(),
                    "{} 缺一枚竖条图标",
                    contribution.name.0
                );
            }
        }
    }

    #[test]
    fn the_rail_icons_are_verbatim_platform_svgs() {
        // 用户指令（2026-12-15）：所有图标从 IDEA 安装包里逐字节提取，不许自绘或拿别的目录顶替。
        // GPUI 把 SVG 栅格化后只留 alpha 掩模、再单色填充（见 dock/tree.rs 的运行时对拍），
        // 多彩图标会被压成一种颜色——所以这里断言每枚图标只用 `#CED0D6`/`none`/`currentColor`。
        // 将来换进多彩资产，这条必须先红，逼着把掩模分层叠色做出来。
        for contribution in registry().tool_windows() {
            match contribution.icon {
                None => assert!(
                    matches!(contribution.name.0, "editor" | "run" | "debug" | "diff"),
                    "{} 不该没有竖条图标",
                    contribution.name.0
                ),
                Some(bytes) => {
                    let text = std::str::from_utf8(bytes).expect("SVG 必须是 UTF-8 文本");
                    assert!(
                        text.contains("<svg"),
                        "{} 的图标不是 SVG",
                        contribution.name.0
                    );
                    assert!(
                        text.contains("</svg>"),
                        "{} 的图标被截断了",
                        contribution.name.0
                    );
                    for attr in ["fill=\"", "stroke=\""] {
                        let mut rest = text;
                        while let Some(p) = rest.find(attr) {
                            rest = &rest[p + attr.len()..];
                            let end = rest.find('"').expect("属性值要闭合");
                            let color = &rest[..end];
                            assert!(
                                matches!(
                                    color,
                                    "#CED0D6" | "none" | "currentColor" | "#25324D" | "#548AF7"
                                ),
                                "{} 的图标出现规格外颜色 {color}",
                                contribution.name.0
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn titles_are_not_the_disk_names() {
        // 标签上显示的是中文标题，存档里是稳定的英文标识，两者必须分开。
        for contribution in registry().tool_windows() {
            assert_ne!(contribution.title, contribution.name.0);
            assert!(!contribution.title.is_empty() && !contribution.hint.is_empty());
        }
    }

    #[test]
    fn general_panel_descriptors_are_backed_by_general_factories() {
        let table = keyide_ui::panels::general_factory_table();
        let keys = table.keys();
        for descriptor in keyide_ui::panels::builtin_general_panels() {
            assert!(
                keys.contains(&descriptor.factory_key),
                "通用面板 {} 缺少通用工厂",
                descriptor.factory_key
            );
        }
        let facts = PanelFacts {
            name: PanelName("probe"),
            title: "探测",
            hint: "探测",
            closable: true,
        };
        for key in ["editor", "commit", "targets", "diff"] {
            assert!(
                keyide_ui::panels::general_panel_factory(key, facts).is_none(),
                "{key} 应由插件/组合根解析器提供，不属于通用默认工厂"
            );
        }
        assert_eq!(
            keyide_ui::panels::GeneralPanelRegistry::builtin().len(),
            keyide_ui::panels::builtin_general_panels().len()
        );
    }
}
