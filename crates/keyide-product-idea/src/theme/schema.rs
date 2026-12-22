//! 主题文件里 keyide 读的那一段的形状。纯数据，不含解析逻辑（CONVENTIONS §12）。
//!
//! 顶层与 gpui-kit 的 `ThemeSet` 同形，所以一个 JSON 能被两套读取器共用：gpui-kit 拿 `colors`，
//! keyide 拿 `themes[].ide`。serde 默认忽略未知键，两段因此互不干扰——这是不 fork gpui-kit
//! 就能扩展 IDE 专有键的前提。

use std::collections::BTreeMap;

use keyide_platform::serde::Deserialize;
use keyide_ui::api::kit::component::ThemeMode;

/// 一个主题文件：与 `ThemeSet` 同形，`name` 与 `_ref` 之类的说明键由 serde 忽略。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct ThemeSet {
    pub themes: Vec<Theme>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct Theme {
    pub name: String,
    pub mode: ThemeMode,
    pub ide: Option<IdeSection>,
}

/// keyide 的那一段。`_note.` / `_ref` 这类下划线开头的键是给人看的出处说明，解析时跳过。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub struct IdeSection {
    /// 逻辑像素倍率，对应 IntelliJ 的 `JBUI.scale`。缺省按 1.0。
    pub scale: Option<f32>,
    /// L0：名字 → 颜色字面量。整个体系里唯一允许出现十六进制的地方。
    pub palette: BTreeMap<String, String>,
    /// L1：名字 → 名字，层数不限，照抄 IntelliJ `colors` 段的别名链。
    pub alias: BTreeMap<String, String>,
    /// L2：部件键 → 名字或数字。键名抄 IntelliJ 的叶子键；主题里没有对应键、靠实测得到的
    /// 数值一律用 `keyide.` 前缀，免得看着像抄来的。
    pub components: BTreeMap<String, String>,
    /// L2 的语法配色：高亮 token 名（`keyword`/`string`/...）→ 令牌名或颜色字面量。
    /// 缺省时逐键回退内置主题的 `syntax` 段，再按别名链解析。
    pub syntax: BTreeMap<String, String>,
    /// L2 的设置覆盖档，对应 IntelliJ `ui.alt.*`，由
    /// `differentToolwindowBackground` 触发；逐键回退 `components`。
    pub alt: BTreeMap<String, String>,
}

/// `_` 开头的键是注释，不是令牌。
pub(crate) fn is_note(key: &str) -> bool {
    key.starts_with('_')
}
