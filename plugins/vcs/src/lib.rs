//! 内置 VCS 核心插件：承载 provider 无关的 Version Control hub 与核心设置页；
//! Git/GitHub 等 VCS provider 专属设置页由各自插件贡献。

pub mod settings;
pub mod vcs_children;

use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::{ConfigurableEP, contribute_project_configurable};
use keyide_ui::api::settings::catalog::{
    register_children_provider, register_factory, register_provider,
};

pub const VCS_PROVIDER_AVAILABLE: &str = "platform.vcs.available";

pub struct VcsPlugin;

impl Plugin for VcsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("vcs", "VCS", "0.1.0").depends_on("platform")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        register_provider(VCS_PROVIDER_AVAILABLE, |_| true);
        register_children_provider(vcs_children::VCS_HUB_CHILDREN_PROVIDER, |_| {
            vcs_children::vcs_hub_children()
        });
        settings::register_factories();
        let hub = ConfigurableEP::new("vcs", "版本控制")
            .with_description("配置与项目中使用的版本控制相关的设置")
            .with_keywords([
                "vcs",
                "版本控制",
                "提交",
                "搁置",
                "日志",
                "目录映射",
                "文件状态颜色",
                "Git",
                "GitHub",
                "GitLab",
            ])
            .in_scope(SettingScope::Project)
            .as_group()
            .dynamic()
            .with_provider(VCS_PROVIDER_AVAILABLE)
            .with_children_provider(vcs_children::VCS_HUB_CHILDREN_PROVIDER)
            .with_group_weight(45);
        contribute_project_configurable(host, hub);
        register_factory("vcs");
    }
}
