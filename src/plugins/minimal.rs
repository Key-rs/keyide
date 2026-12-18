//! `minimal` 第二产品单元（P5.5）：只贡献最小面板集——真实项目树与通知中心。
//!
//! 不依赖 CLion 的面板/图标资产；两枚竖条图标是内联自绘 SVG，标题栏 logo 来自
//! `product.rs`。核心编辑区仍由装配入口以 `core` 直接贡献，命令面板/设置页/动作/键位
//! 与通知能力全部由产品核心共享提供。

use gpui_kit::component::dock::DockPlacement;
use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

use crate::dock::panels;
use crate::plugin::{self, PanelFacts, PanelName, ToolWindowContribution};

const PROJECT_ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20"><path fill="#CED0D6" d="M3 5.5A1.5 1.5 0 0 1 4.5 4h3.6l1.6 2h5.8A1.5 1.5 0 0 1 17 7.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 3 14.5z"/></svg>"##;

const NOTIFICATIONS_ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20"><path fill="#CED0D6" d="M10 3a4 4 0 0 0-4 4v3l-1.5 2h11L14 10V7a4 4 0 0 0-4-4zm0 14a2 2 0 0 0 2-2H8a2 2 0 0 0 2 2z"/></svg>"##;

pub struct MinimalPlugin;

impl Plugin for MinimalPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("minimal", "Minimal", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        for contribution in [project(), notifications()] {
            plugin::contribute_tool_window(host, contribution);
        }
    }
}

fn project() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("project"),
        title: "项目",
        hint: "真实工程文件树。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        anchor: DockPlacement::Left,
        icon: Some(PROJECT_ICON),
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "minimal",
        factory: panels::project_tree_factory(facts),
    }
}

fn notifications() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("notifications"),
        title: "通知",
        hint: "通知中心：共享通知能力的最小工具窗口。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        anchor: DockPlacement::Right,
        icon: Some(NOTIFICATIONS_ICON),
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "minimal",
        factory: panels::notifications_factory(facts),
    }
}
