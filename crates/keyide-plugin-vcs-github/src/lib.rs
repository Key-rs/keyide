//! `vcs-github` 单元：图标出自 `plugins/vcs-github/lib/intellij.vcs.github.jar`。
//!
//! 平台默认表里没有它——出处是插件自己的 `<toolWindow id="Pull Requests" anchor="left">`，
//! 描述符注册的窗口按自己的 anchor 直接上条（`ToolWindowManagerImpl.kt:789-805`）。
//! 它排在 `Structure` 之前，这正是"格序必须显式给 order"的来由。

pub mod pull_requests;

pub use pull_requests::PullRequestsPanel;

use std::sync::Arc;

use keyide_ui::kit::AppContext as _;
use keyide_ui::kit::component::dock::panel_handle;
use keyide_ui::panels::{PanelFactory, PanelFacts};

/// 插件向通用 UI 注册的面板工厂。
pub fn pull_requests_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| PullRequestsPanel::new(facts, cx))))
}

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::tool_windows::{
    ToolWindowAnchor, ToolWindowDescriptor, contribute as contribute_tool_window,
};

pub struct VcsGithubPlugin;

impl Plugin for VcsGithubPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("vcs-github", "GitHub", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_tool_window(
            host,
            ToolWindowDescriptor::new("pull-requests", "拉取请求", ToolWindowAnchor::Left, 2)
                .with_hint("GitHub 拉取请求占位：M5 接版本控制。")
                // 不在平台默认表里；实测在左竖条上组第 3 枚，本机 `programs` 仓库 remote 是 GitHub。
                // GithubIcons.PullRequestsToolWindow 是 load(expuiPath, path) 双路径加载，expui 优先
                // → org/jetbrains/plugins/github/expui/pullRequests_dark.svg
                .with_icon(include_bytes!("../assets/icons/pullRequests_dark.svg")),
        );
    }
}
