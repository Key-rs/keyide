//! Version Control hub 的代码组装子页描述符（归属 VCS 核心插件）。

use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::ConfigurableEP;

pub const VCS_HUB_CHILDREN_PROVIDER: &str = "vcs.hub.children";

fn child(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    keywords: &[&'static str],
    weight: i32,
) -> ConfigurableEP {
    let mut ep = ConfigurableEP::new(id, title)
        .with_description(description)
        .with_keywords(keywords.iter().copied())
        .in_scope(SettingScope::Project)
        .with_parent("vcs")
        .with_group_weight(weight)
        .with_factory_key(id);
    if id == "vcs.log" {
        ep = ep.with_keywords([
            "vcs",
            "log",
            "日志",
            "版本控制",
            "视图选项",
            "可见列",
            "索引",
            "文件历史记录",
        ]);
    }
    ep
}

/// `children_provider` 回调：返回 Version Control hub 的代码组装子页描述符。
pub fn vcs_hub_children() -> Vec<ConfigurableEP> {
    vec![
        child(
            "vcs.changelist",
            "更改列表",
            "配置更改列表冲突处理方式。",
            &["changelist", "更改列表", "冲突"],
            100,
        ),
        child(
            "vcs.commit",
            "提交",
            "配置提交对话框行为与提交前检查。",
            &["commit", "提交", "更改列表"],
            90,
        ),
        child(
            "vcs.confirmation",
            "确认",
            "配置版本控制操作的确认、提示与历史行为。",
            &[
                "confirmation",
                "确认",
                "提示",
                "版本控制",
                "更新",
                "补丁",
                "历史",
            ],
            80,
        ),
        child(
            "vcs.mapping",
            "目录映射",
            "配置版本控制目录映射。",
            &["directory", "mappings", "目录映射", "映射", "版本控制"],
            70,
        ),
        child(
            "vcs.file-status-colors",
            "文件状态颜色",
            "配置文件状态在版本控制视图中的显示颜色。",
            &["file", "status", "colors", "文件状态颜色", "颜色"],
            60,
        ),
        child(
            "vcs.issue-navigation",
            "问题导航",
            "配置提交信息与问题跟踪器的导航规则。",
            &["issue", "navigation", "问题导航", "任务"],
            50,
        ),
        child(
            "vcs.log",
            "日志",
            "配置版本控制日志显示、索引与文件历史选项。",
            &["vcs", "log", "日志", "版本控制"],
            40,
        ),
        child(
            "vcs.shelf",
            "搁置",
            "配置成功应用后移除搁置文件、保存基本修订版本与搁置位置。",
            &["shelf", "搁置", "版本控制", "位置", "基本修订版本"],
            30,
        ),
    ]
}
