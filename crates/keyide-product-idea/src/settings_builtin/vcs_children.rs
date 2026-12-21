//! Version Control hub 代码组装子页（对应 IDEA VcsManagerConfigurable.buildConfigurables()）。
//!
//! 这些页不在 XML 描述符中，由 children_provider 动态挂到 `vcs` 复合同页；
//! 权重 0，随 hub 的 provider 可用性与 owner 过滤；撤回/刷新由平台目录重新展开。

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
    BuiltinPageDescriptor::generic(
        "vcs.changelist",
        "更改列表",
        "配置更改列表冲突处理方式。",
        &["changelist", "更改列表", "冲突"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
    )
    .source_id("project.propVCSSupport.ChangelistConflict")
    .parent("vcs"),
    BuiltinPageDescriptor::generic(
        "vcs.commit",
        "提交",
        "配置提交对话框行为与提交前检查。",
        &["commit", "提交", "更改列表"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
    )
    .source_id("project.propVCSSupport.CommitDialog")
    .parent("vcs"),
    BuiltinPageDescriptor::generic(
        "vcs.confirmation",
        "确认",
        "配置版本控制操作的确认与提示。",
        &["confirmation", "确认", "提示", "版本控制"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
    )
    .source_id("project.propVCSSupport.Confirmation")
    .parent("vcs"),
    BuiltinPageDescriptor::generic(
        "vcs.mapping",
        "目录映射",
        "配置版本控制目录映射。",
        &["directory", "mappings", "目录映射", "映射", "版本控制"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
    )
    .source_id("project.propVCSSupport.DirectoryMappings")
    .parent("vcs"),
    BuiltinPageDescriptor::generic(
        "vcs.file-status-colors",
        "文件状态颜色",
        "配置文件状态在版本控制视图中的显示颜色。",
        &["file", "status", "colors", "文件状态颜色", "颜色"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
    )
    .source_id("file.status.colors")
    .parent("vcs"),
    BuiltinPageDescriptor::generic(
        "vcs.ignored-files",
        "已忽略的文件",
        "配置被版本控制忽略的文件与目录。",
        &["ignored", "files", "已忽略的文件", "忽略", "版本控制"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
    )
    .source_id("project.propVCSSupport.Ignored.Files")
    .parent("vcs"),
    BuiltinPageDescriptor::generic(
        "vcs.issue-navigation",
        "问题导航",
        "配置提交信息与问题跟踪器的导航规则。",
        &["issue", "navigation", "问题导航", "任务"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
    )
    .source_id("project.propVCSSupport.Issue.Navigation")
    .parent("vcs"),
    BuiltinPageDescriptor::generic(
        "vcs.shelf",
        "搁置",
        "配置搁置更改与补丁的行为。",
        &["shelf", "搁置", "补丁", "版本控制"],
        PROJ,
        ide("intellij.platform.vcs.impl"),
    )
    .source_id("Shelf.Project.Settings")
    .parent("vcs"),
];

/// `children_provider` 回调：返回 Version Control hub 的代码组装子页描述符。
pub fn vcs_hub_children() -> Vec<ConfigurableEP> {
    VCS_HUB_CHILDREN
        .iter()
        .map(BuiltinPageDescriptor::to_registered_page)
        .map(|registered| registered.descriptor)
        .collect()
}
