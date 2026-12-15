//! 插件扩展点：核心只认"一块工具窗口贡献"，不认识任何具体面板。
//!
//! 这一层是通用 IDE 外壳的缝（`docs/2026-12-15-plugin-architecture-design.md` §4）：
//! 面板身份是开放的 [`PanelName`]，静态事实随贡献进 [`Registry`]，竖条格序由显式 `order` 决定
//! ——插件把面板插进平台默认表中间时，声明顺序就不再等于格子序（实测左竖条是
//! Project、Commit、PullRequests、Structure，而 PullRequests 出自 `vcs-github`）。
//!
//! 本切片只有"工具窗口"一种扩展点。编辑区也不经 [`Plugin`] trait：它是框架自己的中心表面，
//! 由 `app::init` 用 [`contribute`] 直接写注册表（规格 §3.1）。

// 切片 10·3 之前生产代码还没有调用方：`install`、`contribute`、`Host::tool_window`、
// [`Plugin`]、[`ToolWindowContribution`]（含 `factory` 字段）与 [`Registry`] 的全部方法
// 只有测试与 `src/plugins/` 在用；等 10·3 把 `app::init`、竖条与布局接到注册表上，
// 这条 allow 就能删。
#![allow(dead_code)]

use std::sync::Arc;

use gpui_kit::component::dock::{BasePanelView, DockPlacement};
use gpui_kit::{App, Global};

/// 一块面板的身份。磁盘契约：存档里写的就是这个字符串，改名等于让已有布局找回不到面板
/// （CONVENTIONS.md §5）。
///
/// `'static` 不是装饰：gpui-base 的 `Panel::panel_name(&self) -> &'static str` 要的是它。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelName(pub &'static str);

/// 面板自己必须随身带着的静态事实。
///
/// `BasePanel::panel_name(&self)` 与 `Panel::title(&mut self, ..)` 都没有 `cx`，面板拿不到
/// 注册表；这四项只能在造工厂时拷给它。插件把同一份字面量既写进贡献、又拷进工厂，
/// 注册表才只有一处事实来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelFacts {
    pub name: PanelName,
    pub title: &'static str,
    pub hint: &'static str,
    pub closable: bool,
}

/// 造一块面板的带外观句柄。`Arc` 是因为注册表要在 `register_panel` 的 `'static` 闭包里留住它。
pub type PanelFactory = Arc<dyn Fn(&mut App) -> Arc<dyn BasePanelView>>;

/// 一块工具窗口贡献：注册表里的一行。
///
/// 字段对着平台侧的两处形状：`RegisterToolWindowTaskData`（id / anchor / icon /
/// canCloseContent）与 `defaultToolWindowlayoutProvider.kt` 的 `ToolWindowDescriptor`
/// （anchor / isShowStripeButton / isSplit / order）。
pub struct ToolWindowContribution {
    pub name: PanelName,
    pub title: &'static str,
    pub hint: &'static str,
    /// 落在哪条竖条 / 中心区，对应平台的 `ToolWindowAnchor`。
    pub anchor: DockPlacement,
    /// 竖条图标的 SVG 字节。`None` = 这块不上竖条，竖条上没有它的格子。
    pub icon: Option<&'static [u8]>,
    pub closable: bool,
    /// 这块格子之前要不要插一道分隔线，对应平台的 `ToolWindowDescriptor.isSplit`。
    pub split: bool,
    /// 同一 `anchor` 内的格子序。必须显式给：插件把面板插进平台默认表中间时，
    /// 声明顺序不再等于格子序（规格 §4.2）。
    pub order: u32,
    /// 贡献它的插件 id。宿主会以 [`Host`] 记下的 id 覆盖这个字段——写错也诊断不错。
    pub plugin: &'static str,
    pub factory: PanelFactory,
}

/// 一个插件：自带 id，声明自己贡献什么。
pub trait Plugin {
    fn id(&self) -> &'static str;
    fn contribute(&self, host: &mut Host);
}

/// 插件写注册表的入口。它替插件记账：id 覆盖到每条贡献上，失败进清单而不打断启动。
pub struct Host<'a> {
    registry: &'a mut Registry,
    plugin: &'static str,
    failures: &'a mut Vec<String>,
}

impl Host<'_> {
    pub fn tool_window(&mut self, mut contribution: ToolWindowContribution) {
        contribution.plugin = self.plugin;
        if let Err(reason) = self.registry.accept(contribution) {
            self.failures.push(reason);
        }
    }
}

/// 全部工具窗口贡献。两条不变量由 [`Registry::accept`] 守：
/// 名字全局唯一；同一 `anchor` 内 `order` 唯一。
#[derive(Default)]
pub struct Registry {
    tool_windows: Vec<ToolWindowContribution>,
}

impl Global for Registry {}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tool_windows(&self) -> &[ToolWindowContribution] {
        &self.tool_windows
    }

    pub fn find(&self, name: PanelName) -> Option<&ToolWindowContribution> {
        self.tool_windows
            .iter()
            .find(|contribution| contribution.name == name)
    }

    /// 这块面板属于哪条竖条 / 中心区；没注册的名字没有归属。
    pub fn anchor_of(&self, name: PanelName) -> Option<DockPlacement> {
        self.find(name).map(|contribution| contribution.anchor)
    }

    /// 某条竖条上的格子，按 `order` 排。没有图标的贡献不上竖条。
    pub fn rail(&self, anchor: DockPlacement) -> Vec<&ToolWindowContribution> {
        let mut out: Vec<_> = self
            .tool_windows
            .iter()
            .filter(|contribution| contribution.anchor == anchor && contribution.icon.is_some())
            .collect();
        out.sort_by_key(|contribution| contribution.order);
        out
    }

    /// 注册表唯一的写入入口。冲突返回原因，不写入。
    pub(crate) fn accept(&mut self, contribution: ToolWindowContribution) -> Result<(), String> {
        if self
            .tool_windows
            .iter()
            .any(|other| other.name == contribution.name)
        {
            return Err(format!(
                "插件 {} 重复贡献了面板名 {}",
                contribution.plugin, contribution.name.0
            ));
        }
        if self
            .tool_windows
            .iter()
            .any(|other| other.anchor == contribution.anchor && other.order == contribution.order)
        {
            return Err(format!(
                "插件 {} 在 {:?} 上重复用了 order {}",
                contribution.plugin, contribution.anchor, contribution.order
            ));
        }
        self.tool_windows.push(contribution);
        Ok(())
    }
}

/// 把一组插件装进注册表，返回失败清单。纯函数：不碰 `App`，测试不用开窗口。
pub fn install_into(registry: &mut Registry, plugins: &[&dyn Plugin]) -> Vec<String> {
    let mut failures = Vec::new();
    for plugin in plugins {
        let mut host = Host {
            registry: &mut *registry,
            plugin: plugin.id(),
            failures: &mut failures,
        };
        plugin.contribute(&mut host);
    }
    failures
}

/// 装进全局并返回失败清单。启动只调一次。
pub fn install(plugins: &[&dyn Plugin], cx: &mut App) -> Vec<String> {
    let mut registry = Registry::new();
    let failures = install_into(&mut registry, plugins);
    cx.set_global(registry);
    failures
}

/// 核心自己的贡献：不经 [`Plugin`] trait，直接写全局注册表。失败返回原因。
///
/// 前置条件：[`install`] 已经跑过（全局里已有 [`Registry`]），否则 `global_mut` 会 panic。
pub fn contribute(contribution: ToolWindowContribution, cx: &mut App) -> Option<String> {
    cx.global_mut::<Registry>().accept(contribution).err()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contribution(
        name: &'static str,
        anchor: DockPlacement,
        order: u32,
        icon: Option<&'static [u8]>,
    ) -> ToolWindowContribution {
        let factory: PanelFactory = Arc::new(|_| panic!("注册表测试不构建面板视图"));
        ToolWindowContribution {
            name: PanelName(name),
            title: "假面板",
            hint: "测试用的贡献。",
            anchor,
            icon,
            closable: true,
            split: false,
            order,
            plugin: "写错了也会被宿主覆盖",
            factory,
        }
    }

    struct Fake;

    impl Plugin for Fake {
        fn id(&self) -> &'static str {
            "fake"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution(
                "fake",
                DockPlacement::Left,
                7,
                Some(b"<svg></svg>"),
            ));
        }
    }

    struct Late;

    impl Plugin for Late {
        fn id(&self) -> &'static str {
            "late"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution(
                "late",
                DockPlacement::Left,
                1,
                Some(b"<svg></svg>"),
            ));
        }
    }

    struct Hidden;

    impl Plugin for Hidden {
        fn id(&self) -> &'static str {
            "hidden"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution("hidden", DockPlacement::Left, 3, None));
        }
    }

    struct Clash;

    impl Plugin for Clash {
        fn id(&self) -> &'static str {
            "clash"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution(
                "fake",
                DockPlacement::Left,
                9,
                Some(b"<svg></svg>"),
            ));
        }
    }

    struct SameOrder;

    impl Plugin for SameOrder {
        fn id(&self) -> &'static str {
            "same-order"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution(
                "other",
                DockPlacement::Left,
                7,
                Some(b"<svg></svg>"),
            ));
        }
    }

    #[test]
    fn the_rail_is_sorted_by_order_not_by_registration() {
        // 插件把面板插进平台默认表中间时，声明顺序不再等于格子序，所以必须显式给 order。
        let mut registry = Registry::new();
        let failures = install_into(&mut registry, &[&Fake, &Late]);
        assert!(failures.is_empty(), "{failures:?}");
        let names: Vec<_> = registry
            .rail(DockPlacement::Left)
            .into_iter()
            .map(|contribution| contribution.name)
            .collect();
        assert_eq!(names, [PanelName("late"), PanelName("fake")]);
    }

    #[test]
    fn an_iconless_contribution_never_takes_a_rail_slot() {
        let mut registry = Registry::new();
        install_into(&mut registry, &[&Hidden]);
        assert!(registry.rail(DockPlacement::Left).is_empty());
        assert!(
            registry.find(PanelName("hidden")).is_some(),
            "没上竖条不等于没注册"
        );
    }

    #[test]
    fn a_duplicate_name_is_rejected_and_reported() {
        let mut registry = Registry::new();
        let failures = install_into(&mut registry, &[&Fake, &Clash]);
        assert_eq!(registry.tool_windows().len(), 1);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("clash"), "{failures:?}");
        assert!(failures[0].contains("fake"), "{failures:?}");
    }

    #[test]
    fn a_duplicate_order_in_one_anchor_is_rejected_and_reported() {
        let mut registry = Registry::new();
        let failures = install_into(&mut registry, &[&Fake, &SameOrder]);
        assert_eq!(registry.tool_windows().len(), 1);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("same-order"), "{failures:?}");
    }

    #[test]
    fn the_host_records_its_own_plugin_id() {
        let mut registry = Registry::new();
        install_into(&mut registry, &[&Fake]);
        assert_eq!(
            registry.find(PanelName("fake")).expect("已注册").plugin,
            "fake"
        );
    }

    #[test]
    fn an_unknown_name_has_no_anchor() {
        let registry = Registry::new();
        // 用 is_none 而不是 assert_eq!(.., None)：后者会被 clippy 的 eq_op_pattern 判成告警，
        // 而门禁是 -D warnings。
        assert!(registry.anchor_of(PanelName("nope")).is_none());
        assert!(registry.find(PanelName("nope")).is_none());
    }
}
