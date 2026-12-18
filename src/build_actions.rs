//! 构建相关产品动作（INF-P1.2c）：构建/重新构建/清理当前目标。

use gpui_kit::Action;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = build, no_json)]
pub struct BuildProjectAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = build, no_json)]
pub struct RebuildProjectAction;

#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = build, no_json)]
pub struct CleanProjectAction;
