//! 工具窗口扩展缝（P1）：贡献经平台 ExtensionPoint 注册，[`Registry`] 是给 UI 的只读投影。
//!
//! 平台内核（`keyide_platform`）负责插件描述符、依赖装载、通用扩展点；本模块定义产品侧的
//! 工具窗口扩展点与贡献形状，并从扩展点投影出旧的 [`Registry`]（`Global`）供竖条/停靠/动作
//! 继续读取。编辑区仍是核心直接贡献（`PluginId("core")`），不经 [`Plugin`] trait。

use std::sync::Arc;

use gpui_kit::Global;
use gpui_kit::component::dock::{BasePanelView, DockPlacement};
use keyide_platform::Application;
use keyide_platform::extensions::{ExtensionArea, ExtensionError, ExtensionPoint};
use keyide_platform::plugin::PluginHost;

/// 一块面板的身份。磁盘契约：存档里写的就是这个字符串，改名等于让已有布局找回不到面板
/// （CONVENTIONS.md §5）。
///
/// `'static` 不是装饰：gpui-base 的 `Panel::panel_name(&self) -> &'static str` 要的是它。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelName(pub &'static str);

/// 面板自己必须随身带着的静态事实。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelFacts {
    pub name: PanelName,
    pub title: &'static str,
    pub hint: &'static str,
    pub closable: bool,
}

/// 造一块面板的带外观句柄。`Arc` 是因为注册表要在 `register_panel` 的 `'static` 闭包里留住它。
pub type PanelFactory =
    Arc<dyn Fn(&mut gpui_kit::Window, &mut gpui_kit::App) -> Arc<dyn BasePanelView>>;

/// 一块工具窗口贡献。字段形状沿用切片 10；`order` 同时用作扩展点贡献排序。
#[derive(Clone)]
pub struct ToolWindowContribution {
    pub name: PanelName,
    pub title: &'static str,
    // 占位期面板的提示文案与可关闭性由工厂闭包自带一份 `PanelFacts`，注册表这两格
    // 生产侧还没有读点；接真实面板内容后读取。
    #[allow(dead_code)]
    pub hint: &'static str,
    /// 落在哪条竖条 / 中心区，对应平台的 `ToolWindowAnchor`。
    pub anchor: DockPlacement,
    /// 竖条图标的 SVG 字节。`None` = 这块不上竖条，竖条上没有它的格子。
    pub icon: Option<&'static [u8]>,
    #[allow(dead_code)]
    pub closable: bool,
    /// 这块格子之前要不要插一道分隔线，对应平台的 `ToolWindowDescriptor.isSplit`。
    pub split: bool,
    /// 同一 `anchor` 内的格子序。必须显式给。
    pub order: u32,
    /// 贡献它的插件 id。投影 `Registry` 时会用扩展点条目里的宿主记录覆盖这个字段。
    pub plugin: &'static str,
    pub factory: PanelFactory,
}

/// 产品侧工具窗口扩展点（应用级）。插件通过 [`contribute_tool_window`] 贡献。
pub const TOOL_WINDOW_EP: ExtensionPoint<ToolWindowContribution> =
    ExtensionPoint::new("keyide.toolWindow", ExtensionArea::Application);

/// 核心在装载插件前声明本扩展点。失败（重复声明）返回错误，由装配处出声。
pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&TOOL_WINDOW_EP)
}

/// 插件宿主写工具窗口贡献的入口：id 由宿主记录，贡献顺序取 `contribution.order`。
pub fn contribute_tool_window(host: &mut PluginHost<'_>, contribution: ToolWindowContribution) {
    let order = i32::try_from(contribution.order).unwrap_or(i32::MAX);
    host.register_extension(&TOOL_WINDOW_EP, order, contribution);
}

/// 全部工具窗口贡献的只读投影。两条不变量由 [`Registry::accept`] 守：名字全局唯一；
/// 同一 `anchor` 内 `order` 唯一。
#[derive(Default, Clone)]
pub struct Registry {
    tool_windows: Vec<ToolWindowContribution>,
}

impl Global for Registry {}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从平台扩展点现算投影；不合法的贡献不加入并返回失败原因。
    pub fn from_extensions(application: &Application) -> (Self, Vec<String>) {
        let mut registry = Self::new();
        let mut failures = Vec::new();
        for entry in application.extensions().items(&TOOL_WINDOW_EP) {
            let mut contribution = (*entry.value).clone();
            contribution.plugin = entry.plugin.0;
            if let Err(reason) = registry.accept(contribution) {
                failures.push(reason);
            }
        }
        (registry, failures)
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

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::plugin::{Plugin, PluginDescriptor, PluginHost};
    use std::path::PathBuf;

    fn application() -> Application {
        let app = Application::new(PathBuf::from("target/test-tmp/product-plugin-tests"));
        declare_extensions(&app).expect("声明工具窗口扩展点");
        app
    }

    fn contribution(
        name: &'static str,
        anchor: DockPlacement,
        order: u32,
        icon: Option<&'static [u8]>,
    ) -> ToolWindowContribution {
        let factory: PanelFactory = Arc::new(|_, _| panic!("注册表测试不构建面板视图"));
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
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("fake", "Fake", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_tool_window(
                host,
                contribution("fake", DockPlacement::Left, 7, Some(b"<svg></svg>")),
            );
        }
    }

    struct Late;
    impl Plugin for Late {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("late", "Late", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_tool_window(
                host,
                contribution("late", DockPlacement::Left, 1, Some(b"<svg></svg>")),
            );
        }
    }

    struct Hidden;
    impl Plugin for Hidden {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("hidden", "Hidden", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_tool_window(host, contribution("hidden", DockPlacement::Left, 3, None));
        }
    }

    struct Clash;
    impl Plugin for Clash {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("clash", "Clash", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_tool_window(
                host,
                contribution("fake", DockPlacement::Left, 9, Some(b"<svg></svg>")),
            );
        }
    }

    struct SameOrder;
    impl Plugin for SameOrder {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("same-order", "SameOrder", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_tool_window(
                host,
                contribution("other", DockPlacement::Left, 7, Some(b"<svg></svg>")),
            );
        }
    }

    fn project(application: &Application, plugins: &[&dyn Plugin]) -> (Registry, Vec<String>) {
        let report = application.load_plugins(plugins);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        Registry::from_extensions(application)
    }

    #[test]
    fn the_rail_is_sorted_by_order_not_by_registration() {
        let app = application();
        let (registry, failures) = project(&app, &[&Fake, &Late]);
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
        let app = application();
        let (registry, failures) = project(&app, &[&Hidden]);
        assert!(failures.is_empty());
        assert!(registry.rail(DockPlacement::Left).is_empty());
        assert!(
            registry.find(PanelName("hidden")).is_some(),
            "没上竖条不等于没注册"
        );
    }

    #[test]
    fn a_duplicate_name_is_rejected_and_reported() {
        let app = application();
        let report = app.load_plugins(&[&Fake, &Clash]);
        assert!(report.failures.is_empty());
        let (registry, failures) = Registry::from_extensions(&app);
        assert_eq!(registry.tool_windows().len(), 1);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("clash"), "{failures:?}");
        assert!(failures[0].contains("fake"), "{failures:?}");
    }

    #[test]
    fn a_duplicate_order_in_one_anchor_is_rejected_and_reported() {
        let app = application();
        let report = app.load_plugins(&[&Fake, &SameOrder]);
        assert!(report.failures.is_empty());
        let (registry, failures) = Registry::from_extensions(&app);
        assert_eq!(registry.tool_windows().len(), 1);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("same-order"), "{failures:?}");
    }

    #[test]
    fn the_host_records_its_own_plugin_id() {
        let app = application();
        let (registry, failures) = project(&app, &[&Fake]);
        assert!(failures.is_empty());
        assert_eq!(
            registry.find(PanelName("fake")).expect("已注册").plugin,
            "fake"
        );
    }

    #[test]
    fn an_unknown_name_has_no_anchor() {
        let registry = Registry::new();
        assert!(registry.anchor_of(PanelName("nope")).is_none());
        assert!(registry.find(PanelName("nope")).is_none());
    }
}
