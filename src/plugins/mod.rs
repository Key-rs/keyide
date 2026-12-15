//! 内置插件：CLion 的功能按 jar 出处分成四个来源单元。
//!
//! 单元边界就是"图标出自哪个 jar"——`src/dock/panels.rs` 的 `SPECS` 每一行注释里都记着这个
//! 出处，切片 10 把它升格成插件边界。编辑区是框架自己的中心表面，不在这里。

pub mod cmake;
pub mod platform;
pub mod terminal;
pub mod vcs_github;

use crate::plugin::Plugin;

/// 启动时装的全部内置插件。注册顺序不代表竖条格序——格序由每条贡献的 `order` 决定。
pub const BUILTIN_PLUGINS: &[&dyn Plugin] = &[
    &platform::PlatformPlugin,
    &vcs_github::VcsGithubPlugin,
    &terminal::TerminalPlugin,
    &cmake::CMakePlugin,
];

/// 测试用：四个内置单元 + 核心的编辑区贡献，也就是运行时注册表的全部内容。
#[cfg(test)]
pub fn full_registry() -> crate::plugin::Registry {
    use crate::plugin::{Registry, install_into};
    let mut registry = Registry::new();
    let failures = install_into(&mut registry, BUILTIN_PLUGINS);
    assert!(failures.is_empty(), "内置插件不该有注册失败：{failures:?}");
    registry
        .accept(crate::dock::panels::editor_contribution())
        .expect("核心的编辑区贡献不该注册失败");
    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_table_lists_the_four_jar_units() {
        // 单元边界就是"图标出自哪个 jar"，不许合并也不许顺手加一个空单元。
        let ids: Vec<_> = BUILTIN_PLUGINS.iter().map(|plugin| plugin.id()).collect();
        assert_eq!(ids, ["platform", "vcs-github", "terminal", "cmake"]);
    }

    #[test]
    fn every_panel_is_owned_by_the_unit_that_declares_it() {
        // 切片 10·3 删掉了"哪块名字归哪个单元"的逐项对拍，这里补上：宿主覆盖 `plugin`
        // 的机制在 `plugin::mod` 测过，这条钉的是四个单元 + 核心编辑区的映射本身。
        let registry = full_registry();
        let mut owned = registry
            .tool_windows()
            .iter()
            .map(|contribution| (contribution.name.0, contribution.plugin))
            .collect::<Vec<_>>();
        owned.sort_unstable();
        let mut expected = [
            ("build", "platform"),
            ("commit", "platform"),
            ("editor", "core"),
            ("notifications", "platform"),
            ("problems", "platform"),
            ("project", "platform"),
            ("pull-requests", "vcs-github"),
            ("structure", "platform"),
            ("targets", "cmake"),
            ("terminal", "terminal"),
        ];
        expected.sort_unstable();
        assert_eq!(owned, expected, "面板名字的归属单元变了");
    }
}
