//! `vcs-github` 单元：图标出自 `plugins/vcs-github/lib/intellij.vcs.github.jar`。
//!
//! 平台默认表里没有它——出处是插件自己的 `<toolWindow id="Pull Requests" anchor="left">`，
//! 描述符注册的窗口按自己的 anchor 直接上条（`ToolWindowManagerImpl.kt:789-805`）。
//! 它排在 `Structure` 之前，这正是"格序必须显式给 order"的来由。

use gpui_kit::component::dock::DockPlacement;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};

use crate::dock::panels;
use crate::plugin::{self, PanelFacts, PanelName, ToolWindowContribution};

pub struct VcsGithubPlugin;

impl Plugin for VcsGithubPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("vcs-github", "GitHub", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        let facts = PanelFacts {
            name: PanelName("pull-requests"),
            title: "拉取请求",
            hint: "GitHub 拉取请求占位：M5 接版本控制。",
            closable: true,
        };
        plugin::contribute_tool_window(
            host,
            ToolWindowContribution {
                name: facts.name,
                title: facts.title,
                hint: facts.hint,
                // 不在平台默认表里；实测在左竖条上组第 3 枚，本机 `programs` 仓库 remote 是 GitHub。
                anchor: DockPlacement::Left,
                // GithubIcons.PullRequestsToolWindow 是 load(expuiPath, path) 双路径加载，expui 优先
                // → org/jetbrains/plugins/github/expui/pullRequests_dark.svg
                icon: Some(include_bytes!("../assets/icons/pullRequests_dark.svg")),
                closable: facts.closable,
                split: false,
                order: 2,
                plugin: "vcs-github",
                factory: panels::placeholder_factory(facts),
            },
        );
    }
}
