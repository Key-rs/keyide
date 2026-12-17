//! `platform` 单元：图标全部出自 CLion 的 `lib/intellij.platform.icons.jar`。
//!
//! 每一行的出处注释从 `src/dock/panels.rs` 的 `SPECS` 逐字搬过来（切片 10·3 删除那张表）。

use gpui_kit::component::dock::DockPlacement;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

use crate::dock::panels;
use crate::plugin::{self, PanelFacts, PanelName, ToolWindowContribution};

pub struct PlatformPlugin;

impl Plugin for PlatformPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("platform", "Platform", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        for contribution in [
            project(),
            commit(),
            structure(),
            build(),
            run(),
            debug(),
            problems(),
            notifications(),
        ] {
            plugin::contribute_tool_window(host, contribution);
        }
    }
}

fn project() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("project"),
        title: "项目",
        hint: "工程树占位：M4 接 LSP 与文件系统。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 LEFT stripe 第 1 枚，`isVisible = true`。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowProject → expui/toolwindows/project@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/project@20x20_dark.svg")),
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "platform",
        factory: panels::project_tree_factory(facts),
    }
}

fn commit() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("commit"),
        title: "提交",
        hint: "本地变更与提交占位：M5 接版本控制。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 LEFT stripe 第 2 枚。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowCommit → expui/toolwindows/commit@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/commit@20x20_dark.svg")),
        closable: facts.closable,
        split: false,
        order: 1,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}

fn structure() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("structure"),
        title: "结构",
        hint: "当前文件符号大纲（Tree-sitter / LSP）。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 LEFT stripe 第 3 枚，带 `isSplit = true`——见下面 `split`。在本表的竖条
        // 格序里它排第 4，因为 `Pull Requests` 由描述符注册插在它之前。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowStructure → expui/toolwindows/structure@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/structure@20x20_dark.svg")),
        closable: facts.closable,
        // 平台默认表 V2 的 LEFT stripe 里**只有** `Structure` 带 `isSplit = true`
        // （`defaultToolWindowlayoutProvider.kt:284-287`），所以它是唯一改动画线的格子。
        split: true,
        order: 3,
        plugin: "platform",
        factory: panels::structure_factory(facts),
    }
}

fn build() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("build"),
        title: "构建",
        hint: "构建输出占位。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 实测在左竖条下组第 3 格；平台默认表里没有 CLion 的 Build，出处只有截图。
        anchor: DockPlacement::Bottom,
        // AllIcons.Toolwindows.ToolWindowBuild → expui/toolwindows/build@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/build@20x20_dark.svg")),
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}

fn run() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("run"),
        title: "运行",
        hint: "运行配置控制台（P5）。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        anchor: DockPlacement::Bottom,
        // 不占默认竖条/默认布局：由 Run 动作 reveal 打开，保持既有外观尺寸不变。
        icon: None,
        closable: facts.closable,
        split: false,
        order: 3,
        plugin: "platform",
        factory: panels::run_factory(facts),
    }
}

fn debug() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("debug"),
        title: "调试",
        hint: "调试会话、断点、栈帧与变量（P5）。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        anchor: DockPlacement::Bottom,
        icon: None,
        closable: facts.closable,
        split: false,
        order: 4,
        plugin: "platform",
        factory: panels::debug_factory(facts),
    }
}

fn problems() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("problems"),
        title: "问题",
        hint: "编译与分析诊断占位。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 BOTTOM stripe 有 `Problems` 与 `Problems View`，实测下组末段那枚感叹号。
        anchor: DockPlacement::Bottom,
        // AllIcons.Toolwindows.ToolWindowProblems → expui/toolwindows/problems@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/problems@20x20_dark.svg")),
        closable: facts.closable,
        split: false,
        order: 2,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}

fn notifications() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("notifications"),
        title: "通知",
        hint: "通知中心占位。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 RIGHT stripe 第 1 枚，也在 CLion 自己的 `CLionPlugin.xml` 里声明过。
        anchor: DockPlacement::Right,
        // AllIcons.Toolwindows.ToolWindowNotifications → expui/toolwindows/notifications@20x20_dark.svg
        icon: Some(include_bytes!(
            "../assets/icons/notifications@20x20_dark.svg"
        )),
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}
