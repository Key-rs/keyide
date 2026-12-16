//! `cmake` 单元：图标出自 `plugins/cmake/lib/modules/intellij.cmake.core.jar`。

use gpui_kit::component::dock::DockPlacement;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

use crate::dock::panels;
use crate::plugin::{self, PanelFacts, PanelName, ToolWindowContribution};

pub struct CMakePlugin;

impl Plugin for CMakePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("cmake", "CMake", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        let facts = PanelFacts {
            name: PanelName("targets"),
            title: "目标",
            hint: "CMake 目标与工具链占位。",
            closable: true,
        };
        plugin::contribute_tool_window(
            host,
            ToolWindowContribution {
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
            },
        );
    }
}
