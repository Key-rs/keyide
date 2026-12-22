//! 工具窗口贡献注册表（F-2）：从平台 `TOOL_WINDOW_EP` 投影工具窗口条目，
//! 面板工厂通过 `PanelFactoryResolver`/插件面板工厂注册表惰性解析，产品/插件不污染通用层。

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::dock::DockPlacement;
use gpui_kit::{App, Global};
use keyide_platform::Application;
use keyide_platform::extensions::ExtensionError;
use keyide_platform::plugin::PluginHost;
pub use keyide_platform::tool_windows::{
    TOOL_WINDOW_EP, ToolWindowAnchor, ToolWindowDescriptor, ToolWindowExtensions,
};

use crate::panels::{
    PanelFactory, PanelFacts, PanelName, general_panel_factory, placeholder_factory,
    plugin_panel_factory,
};

/// 产品侧投影出的工具窗口条目：平台描述 + 面板工厂 + 宿主记录的插件 id。
#[derive(Clone)]
pub struct ToolWindowContribution {
    pub name: PanelName,
    pub title: &'static str,
    #[allow(dead_code)] // 提示文案由面板工厂的 PanelFacts 持有；保留给后续工具窗头/浮窗。
    pub hint: &'static str,
    pub anchor: DockPlacement,
    pub icon: Option<&'static [u8]>,
    #[allow(dead_code)] // 可关闭性由面板工厂的 PanelFacts 执行。
    pub closable: bool,
    pub split: bool,
    pub order: u32,
    pub plugin: &'static str,
    pub factory: PanelFactory,
    /// 平台描述声明的浮窗/最大化/窗口化宿主扩展能力。
    #[allow(dead_code)]
    pub extensions: ToolWindowExtensions,
}

/// 面板工厂解析回调（组合根注入产品默认工厂表；插件工厂优先于本解析器）。
pub type PanelFactoryResolver = Rc<dyn Fn(&str, PanelFacts) -> Option<PanelFactory>>;

struct PanelFactoryResolverState(Option<PanelFactoryResolver>);

impl Global for PanelFactoryResolverState {}

/// 安装产品面板工厂解析器（组合根 bootstrap 时注入；可覆盖）。
pub fn install_panel_factory_resolver(cx: &mut App, resolver: PanelFactoryResolver) {
    cx.set_global(PanelFactoryResolverState(Some(resolver)));
}

/// 解析面板工厂：插件工厂注册表 → 产品解析器 → 通用默认工厂 → 通用占位工厂。
pub fn resolve_panel_factory(cx: &App, name: &str, facts: PanelFacts) -> PanelFactory {
    if let Some(factory) = plugin_panel_factory(cx, name, facts) {
        return factory;
    }
    if let Some(resolver) = cx
        .try_global::<PanelFactoryResolverState>()
        .and_then(|state| state.0.clone())
        && let Some(factory) = resolver(name, facts)
    {
        return factory;
    }
    if let Some(factory) = general_panel_factory(name, facts) {
        return factory;
    }
    placeholder_factory(facts)
}

fn lazy_panel_factory(name: &'static str, facts: PanelFacts) -> PanelFactory {
    Arc::new(move |window, cx| {
        let factory = resolve_panel_factory(cx, name, facts);
        factory(window, cx)
    })
}

/// 核心在装载插件前声明本扩展点（委托平台）。
pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    keyide_platform::tool_windows::declare_extensions(application)
}

/// 插件宿主写工具窗口贡献的入口：只接受平台中性描述。
pub fn contribute_tool_window(host: &mut PluginHost<'_>, descriptor: ToolWindowDescriptor) {
    keyide_platform::tool_windows::contribute(host, descriptor);
}

fn dock_placement(anchor: ToolWindowAnchor) -> DockPlacement {
    match anchor {
        ToolWindowAnchor::Left => DockPlacement::Left,
        ToolWindowAnchor::Right => DockPlacement::Right,
        ToolWindowAnchor::Bottom => DockPlacement::Bottom,
        ToolWindowAnchor::Center => DockPlacement::Center,
    }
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

    /// 从平台扩展点现算投影；工厂延迟到面板实际创建时按 Host/插件/产品解析。
    pub fn from_extensions(application: &Application) -> (Self, Vec<String>) {
        let mut registry = Self::new();
        let mut failures = Vec::new();
        for entry in application.extensions().items(&TOOL_WINDOW_EP) {
            let descriptor = *entry.value;
            let facts = PanelFacts {
                name: PanelName(descriptor.id),
                title: descriptor.title,
                hint: descriptor.hint,
                closable: descriptor.closable,
            };
            let contribution = ToolWindowContribution {
                name: facts.name,
                title: facts.title,
                hint: facts.hint,
                anchor: dock_placement(descriptor.anchor),
                icon: descriptor.icon,
                closable: descriptor.closable,
                split: descriptor.split,
                order: descriptor.order,
                plugin: entry.plugin.0,
                factory: lazy_panel_factory(descriptor.id, facts),
                extensions: descriptor.extensions,
            };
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
    pub fn accept(&mut self, contribution: ToolWindowContribution) -> Result<(), String> {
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
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;

    use gpui_kit::{
        AnyWindowHandle, AppContext as _, Context, IntoElement, Render, Styled as _,
        TestAppContext, div, px, size,
    };
    use keyide_platform::plugin::{Plugin, PluginDescriptor};

    use crate::panels::register_panel_factory;

    fn application() -> Application {
        let app = Application::new(PathBuf::from("target/test-tmp/tool-window-registry-tests"));
        declare_extensions(&app).expect("声明工具窗口扩展点");
        app
    }

    fn facts(name: &'static str) -> PanelFacts {
        PanelFacts {
            name: PanelName(name),
            title: "假面板",
            hint: "测试用的贡献。",
            closable: true,
        }
    }

    fn contribution(
        name: &'static str,
        anchor: ToolWindowAnchor,
        order: u32,
        icon: Option<&'static [u8]>,
    ) -> ToolWindowDescriptor {
        let mut descriptor = ToolWindowDescriptor::new(name, "假面板", anchor, order)
            .with_hint("测试用的贡献。")
            .with_closable(true);
        if let Some(icon) = icon {
            descriptor = descriptor.with_icon(icon);
        }
        descriptor
    }

    struct Fake;
    impl Plugin for Fake {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("fake", "Fake", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_tool_window(
                host,
                contribution("fake", ToolWindowAnchor::Left, 7, Some(b"<svg></svg>"))
                    .with_floating()
                    .with_maximizable()
                    .with_windowed(),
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
                contribution("late", ToolWindowAnchor::Left, 1, Some(b"<svg></svg>")),
            );
        }
    }

    struct Hidden;
    impl Plugin for Hidden {
        fn descriptor(&self) -> PluginDescriptor {
            PluginDescriptor::new("hidden", "Hidden", "1.0")
        }
        fn contribute(&self, host: &mut PluginHost<'_>) {
            contribute_tool_window(
                host,
                contribution("hidden", ToolWindowAnchor::Left, 3, None),
            );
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
                contribution("fake", ToolWindowAnchor::Left, 9, Some(b"<svg></svg>")),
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
                contribution("other", ToolWindowAnchor::Left, 7, Some(b"<svg></svg>")),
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
    fn the_host_records_its_own_plugin_id_and_platform_extensions() {
        let app = application();
        let (registry, failures) = project(&app, &[&Fake]);
        assert!(failures.is_empty());
        let contribution = registry.find(PanelName("fake")).expect("已注册");
        assert_eq!(contribution.plugin, "fake");
        assert!(contribution.extensions.floating);
        assert!(contribution.extensions.maximizable);
        assert!(contribution.extensions.windowed);
        assert!(
            contribution
                .extensions
                .supports(keyide_platform::tool_windows::ToolWindowMode::Maximized)
        );
        assert!(
            contribution
                .extensions
                .supports(keyide_platform::tool_windows::ToolWindowMode::Floating)
        );
    }

    #[test]
    fn an_unknown_name_has_no_anchor() {
        let registry = Registry::new();
        assert!(registry.anchor_of(PanelName("nope")).is_none());
        assert!(registry.find(PanelName("nope")).is_none());
    }

    struct EmptyView;

    impl Render for EmptyView {
        fn render(&mut self, _: &mut gpui_kit::Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    fn open_test_window(cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.open_window(size(px(240.), px(180.)), |window, cx| {
            let view = cx.new(|_| EmptyView);
            gpui_kit::base::Root::new(view, window, cx)
        })
        .into()
    }

    thread_local! {
        static PLUGIN_FACTORY_BUILT: Cell<bool> = const { Cell::new(false) };
    }

    fn recording_plugin_factory(facts: PanelFacts) -> PanelFactory {
        PLUGIN_FACTORY_BUILT.with(|flag| flag.set(true));
        placeholder_factory(facts)
    }

    #[gpui_kit::test]
    fn without_resolver_general_factory_then_placeholder_fallback(cx: &mut TestAppContext) {
        let handle = open_test_window(cx);
        let general = cx.update(|cx| resolve_panel_factory(cx, "run", facts("run")));
        let unknown =
            cx.update(|cx| resolve_panel_factory(cx, "unknown-panel", facts("unknown-panel")));
        cx.update_window(handle, |_, window, cx| {
            assert_eq!(general(window, cx).panel_name(cx), "run");
            assert_eq!(unknown(window, cx).panel_name(cx), "unknown-panel");
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn resolver_overrides_general_and_plugin_factory_overrides_resolver(cx: &mut TestAppContext) {
        let handle = open_test_window(cx);
        let resolver_calls = Rc::new(RefCell::new(Vec::<String>::new()));
        let calls = resolver_calls.clone();
        cx.update(|cx| {
            install_panel_factory_resolver(
                cx,
                Rc::new(move |name, facts| {
                    calls.borrow_mut().push(name.to_string());
                    (name == "run").then(|| placeholder_factory(facts))
                }),
            );
        });

        let resolved = cx.update(|cx| resolve_panel_factory(cx, "run", facts("run")));
        cx.update_window(handle, |_, window, cx| {
            assert_eq!(resolved(window, cx).panel_name(cx), "run");
        })
        .unwrap();
        assert_eq!(resolver_calls.borrow().len(), 1);
        assert_eq!(resolver_calls.borrow()[0], "run");

        PLUGIN_FACTORY_BUILT.with(|flag| flag.set(false));
        cx.update(|cx| register_panel_factory(cx, "run", recording_plugin_factory));
        let overridden = cx.update(|cx| resolve_panel_factory(cx, "run", facts("run")));
        cx.update_window(handle, |_, window, cx| {
            assert_eq!(overridden(window, cx).panel_name(cx), "run");
        })
        .unwrap();
        assert!(
            PLUGIN_FACTORY_BUILT.with(Cell::get),
            "插件工厂应优先于产品解析器"
        );
        assert_eq!(
            resolver_calls.borrow().len(),
            1,
            "插件工厂命中后不应再咨询产品解析器"
        );
    }
}
