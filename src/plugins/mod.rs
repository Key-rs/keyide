//! 内置插件：CLion 的功能按 jar 出处分成四个来源单元。
//!
//! 单元边界就是"图标出自哪个 jar"——`src/dock/panels.rs` 的 `SPECS` 每一行注释里都记着这个
//! 出处，切片 10 把它升格成插件边界。编辑区是框架自己的中心表面，不在这里。

// `BUILTIN_PLUGINS` 与四个单元的生产调用方在切片 10·3：`app::init` 装注册表、竖条与布局
// 读贡献。在那之前整棵树只有测试在用，`dead_code` 是预期内的（口径同 `src/plugin/mod.rs`）。
#![allow(dead_code)]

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
