//! `vcs-github` 单元：图标出自 `plugins/vcs-github/lib/intellij.vcs.github.jar`。
//!
//! 平台默认表里没有它——出处是插件自己的 `<toolWindow id="Pull Requests" anchor="left">`，
//! 描述符注册的窗口按自己的 anchor 直接上条（`ToolWindowManagerImpl.kt:789-805`）。
//! 它排在 `Structure` 之前，这正是"格序必须显式给 order"的来由。

pub mod pull_requests;
pub mod settings;

pub use pull_requests::PullRequestsPanel;

use std::sync::Arc;

use keyide_ui::api::kit::AppContext as _;
use keyide_ui::api::kit::component::dock::panel_handle;
use keyide_ui::api::panels::{PanelFactory, PanelFacts};

/// 插件向通用 UI 注册的面板工厂。
pub fn pull_requests_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| PullRequestsPanel::new(facts, cx))))
}

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::settings::SettingScope;
use keyide_platform::tool_windows::{
    ToolWindowAnchor, ToolWindowDescriptor, contribute as contribute_tool_window,
};
use keyide_platform::ui::settings::{ConfigurableEP, contribute_project_configurable};

pub struct VcsGithubPlugin;

impl Plugin for VcsGithubPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("vcs-github", "GitHub", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        settings::register_factories();
        keyide_ui::api::panels::contribute_panel_factory(
            host,
            0,
            "pull-requests",
            pull_requests_factory,
        );
        contribute_tool_window(
            host,
            ToolWindowDescriptor::new("pull-requests", "拉取请求", ToolWindowAnchor::Left, 3)
                .with_hint("未找到拉取请求")
                // 不在平台默认表里；排在搜索之后位于左竖条上组第 4 枚，本机 `programs` 仓库 remote 是 GitHub。
                // GithubIcons.PullRequestsToolWindow 是 load(expuiPath, path) 双路径加载，expui 优先
                // → org/jetbrains/plugins/github/expui/pullRequests_dark.svg
                .with_icon(include_bytes!("../assets/icons/pullRequests_dark.svg")),
        );
        contribute_project_configurable(
            host,
            ConfigurableEP::new("vcs.github", "GitHub")
                .with_description("配置 GitHub 账户与集成设置。")
                .with_keywords(["github", "版本控制", "账户"])
                .in_scope(SettingScope::Project)
                .with_parent("vcs")
                .with_group_weight(-500)
                .with_factory_key("vcs.github"),
        );
        contribute_project_configurable(
            host,
            ConfigurableEP::new("vcs.gitlab", "GitLab")
                .with_description("配置 GitLab 账户与集成设置。")
                .with_keywords(["gitlab", "版本控制", "账户"])
                .in_scope(SettingScope::Project)
                .with_parent("vcs")
                .with_group_weight(-500)
                .with_factory_key("vcs.gitlab"),
        );
    }
}
