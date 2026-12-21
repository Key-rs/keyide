//! Version Control hub 代码组装子页（对应 IDEA VcsManagerConfigurable.buildConfigurables()）。
//!
//! 这些页不在 XML 描述符中，由 children_provider 动态挂到 `vcs` 复合同页；
//! 权重按 IDEA `VcsManagerConfigurable.buildConfigurables()` 实际顺序固定，随 hub 的 provider
//! 可用性与 owner 过滤；撤回/刷新由平台目录重新展开。
//!
//! `vcs.ignored-files` 在 IDEA 受 Registry `vcs.ignorefile.generation` 控制（默认 false），
//! keyide 尚未建模该 Registry 开关，因此暂不挂入默认目录（避免出现通用假页）；保留描述符
//! 供后续 Ignored Files 真实页接入。

use keyide_platform::settings::SettingScope;
use keyide_platform::ui::settings::ConfigurableEP;

use super::{BuiltinOwner, BuiltinPageDescriptor};

pub const VCS_HUB_CHILDREN_PROVIDER: &str = "vcs.hub.children";

const PROJ: SettingScope = SettingScope::Project;

const fn ide(module: &'static str) -> BuiltinOwner {
    BuiltinOwner::Ide(module)
}

pub const VCS_HUB_CHILDREN: &[BuiltinPageDescriptor] = &[
    // ------------------------------------------------------------- version control
    BuiltinPageDescriptor::factory(
        "vcs.changelist",
        "更改列表",
        "配置更改列表冲突处理方式。",
        &["changelist", "更改列表", "冲突"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
        "vcs.changelist",
    )
    .source(
        "project.propVCSSupport.ChangelistConflict",
        "configurable.ChangelistConflictConfigurable.display.name",
        "messages.VcsBundle",
    )
    .parent("vcs")
    .weight(100),
    BuiltinPageDescriptor::factory(
        "vcs.commit",
        "提交",
        "配置提交对话框行为与提交前检查。",
        &["commit", "提交", "更改列表"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
        "vcs-commit",
    )
    .source(
        "project.propVCSSupport.CommitDialog",
        "commit.dialog.configurable",
        "messages.VcsBundle",
    )
    .parent("vcs")
    .weight(90),
    BuiltinPageDescriptor::factory(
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
        PROJ,
        ide("intellij.platform.vcs.impl"),
        "vcs.confirmation",
    )
    .source(
        "project.propVCSSupport.Confirmation",
        "configurable.VcsGeneralConfigurationConfigurable.display.name",
        "messages.VcsBundle",
    )
    .parent("vcs")
    .weight(80),
    BuiltinPageDescriptor::factory(
        "vcs.mapping",
        "目录映射",
        "配置版本控制目录映射。",
        &["directory", "mappings", "目录映射", "映射", "版本控制"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
        "vcs.mapping",
    )
    .source(
        "project.propVCSSupport.DirectoryMappings",
        "configurable.VcsDirectoryConfigurationPanel.display.name",
        "messages.VcsBundle",
    )
    .parent("vcs")
    .weight(70),
    BuiltinPageDescriptor::factory(
        "vcs.file-status-colors",
        "文件状态颜色",
        "配置文件状态在版本控制视图中的显示颜色。",
        &["file", "status", "colors", "文件状态颜色", "颜色"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
        "vcs.file-status-colors",
    )
    .source(
        "file.status.colors",
        "title.file.status.colors",
        "messages.ApplicationBundle",
    )
    .parent("vcs")
    .weight(60),
    BuiltinPageDescriptor::factory(
        "vcs.issue-navigation",
        "问题导航",
        "配置提交信息与问题跟踪器的导航规则。",
        &["issue", "navigation", "问题导航", "任务"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
        "vcs.issue-navigation",
    )
    .source(
        "project.propVCSSupport.Issue.Navigation",
        "configurable.IssueNavigationConfigurationPanel.display.name",
        "messages.VcsBundle",
    )
    .parent("vcs")
    .weight(50),
    BuiltinPageDescriptor::factory(
        "vcs.shelf",
        "搁置",
        "配置成功应用后移除搁置文件、保存基本修订版本与搁置位置。",
        &["shelf", "搁置", "版本控制", "位置", "基本修订版本"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
        "vcs.shelf",
    )
    .source(
        "project.propVCSSupport.Shelf",
        "shelf.tab",
        "messages.VcsBundle",
    )
    .parent("vcs")
    .weight(30),
];

/// 默认隐藏的 VCS 子页（IDEA Registry `vcs.ignorefile.generation` 默认 false）。
#[allow(dead_code)]
pub const VCS_HIDDEN_CHILDREN: &[BuiltinPageDescriptor] = &[BuiltinPageDescriptor::generic(
    "vcs.ignored-files",
    "已忽略的文件",
    "配置被版本控制忽略的文件与目录。",
    &["ignored", "files", "已忽略的文件", "忽略", "版本控制"],
    PROJ,
    ide("intellij.platform.vcs.impl"),
)
.source(
    "project.propVCSSupport.Ignored.Files",
    "ignored.file.tab.title",
    "messages.VcsBundle",
)
.parent("vcs")
.weight(55)];

/// `children_provider` 回调：返回 Version Control hub 的代码组装子页描述符。
pub fn vcs_hub_children() -> Vec<ConfigurableEP> {
    VCS_HUB_CHILDREN
        .iter()
        .map(BuiltinPageDescriptor::to_registered_page)
        .map(|registered| registered.descriptor)
        .collect()
}
