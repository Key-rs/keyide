//! `cmake` 单元：图标出自 `plugins/cmake/lib/modules/intellij.cmake.core.jar`。

use gpui_kit::component::dock::DockPlacement;

use crate::dock::panels;
use crate::plugin::{Host, PanelFacts, PanelName, Plugin, ToolWindowContribution};

pub struct CMakePlugin;

impl Plugin for CMakePlugin {
    fn id(&self) -> &'static str {
        "cmake"
    }

    fn contribute(&self, host: &mut Host) {
        let facts = PanelFacts {
            name: PanelName("targets"),
            title: "目标",
            hint: "CMake 目标与工具链占位。",
            closable: true,
        };
        host.tool_window(ToolWindowContribution {
            name: facts.name,
            title: facts.title,
            hint: facts.hint,
            // 归口未定（PLAN §2.5 缺口 4）：平台默认表把 `Services` 放在 BOTTOM，而实测右竖条
            // 没有一枚明显是目标管理的按钮。核实之前先按现状留在 RIGHT，不改名也不挪。
            anchor: DockPlacement::Right,
            // 归口未定，图标先取 CMake 工程 flavor 的工具窗字形：
            // CMakePlainProjectFlavor.getToolwindowIcon() → CLionCMakeIcons.CMakeToolWindow
            // → icons/expui/CMakeToolWindow@20x20_dark.svg（cmake core jar）
            icon: Some(include_bytes!(
                "../assets/icons/CMakeToolWindow@20x20_dark.svg"
            )),
            closable: facts.closable,
            split: false,
            order: 1,
            plugin: "cmake",
            factory: panels::placeholder_factory(facts),
        });
    }
}
