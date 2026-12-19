//! 面板注册：把注册表里的每条贡献登记给 gpui-kit，并给出两种面板实现的工厂。
//!
//! 面板的静态事实（名字、标题、归属、图标、order）不再住在这里：它们由 [`crate::plugins`]
//! 的四个内置单元与核心的 [`editor_contribution`] 贡献，运行时一律从
//! [`crate::plugin::Registry`] 读。接真实内容时替换 `render`，契约与名称不动。

use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{
    BasePanel, BasePanelView, Panel, PanelEvent, panel_handle, register_panel,
};
use gpui_kit::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, FontWeight, IntoElement,
    ParentElement as _, ReadGlobal as _, Render, SharedString, Styled as _, Window, div,
};

use crate::dock::build;
use crate::dock::commit;
use crate::dock::debug;
use crate::dock::diff;
use crate::dock::editor;
use crate::dock::notifications;
use crate::dock::problems;
use crate::dock::run;
use crate::dock::structure;
use crate::dock::targets;
use crate::dock::terminal;
use crate::dock::tree;
use crate::plugin::{
    PanelFactory, PanelFacts, PanelName, Registry, ToolWindowAnchor, ToolWindowDescriptor,
};

/// 核心自己的中心表面贡献：编辑区不经 `Plugin` trait，由 `app::init` 直接写平台扩展点。
pub fn editor_contribution() -> ToolWindowDescriptor {
    ToolWindowDescriptor::new("editor", "编辑区", ToolWindowAnchor::Center, 0)
        .with_hint("编辑器占位：拖拽标签可以把它拆成两栏。")
        .with_closable(false)
}

/// 产品面板工厂表：按面板名注册产品专属工厂；未知/占位面板走通用占位工厂。
#[derive(Clone)]
pub struct PanelFactoryTable {
    entries: std::collections::HashMap<String, fn(PanelFacts) -> PanelFactory>,
}

impl Default for PanelFactoryTable {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelFactoryTable {
    pub fn new() -> Self {
        Self {
            entries: std::collections::HashMap::new(),
        }
    }

    pub fn register(
        mut self,
        name: impl Into<String>,
        factory: fn(PanelFacts) -> PanelFactory,
    ) -> Self {
        self.entries.insert(name.into(), factory);
        self
    }

    pub fn factory_for(&self, name: &str, facts: PanelFacts) -> PanelFactory {
        self.entries
            .get(name)
            .map_or_else(|| placeholder_factory(facts), |factory| factory(facts))
    }

    #[allow(dead_code)] // 测试与产品包 key 校验入口
    pub fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.entries.keys().cloned().collect();
        keys.sort_unstable();
        keys
    }
}

/// 通用面板类别到产品面板工厂的映射（UIF-6：通用面板描述符由 keyide-ui 提供，
/// 具体渲染工厂仍由产品包注册）。
fn general_panel_factory(kind: keyide_ui::panels::PanelKind) -> fn(PanelFacts) -> PanelFactory {
    use keyide_ui::panels::PanelKind;
    match kind {
        PanelKind::Run => run_factory,
        PanelKind::Debug => debug_factory,
        PanelKind::Terminal => terminal_factory,
        PanelKind::Problems => problems_factory,
        PanelKind::Structure => structure_factory,
        PanelKind::Notifications => notifications_factory,
        PanelKind::ProjectTree => project_tree_factory,
        PanelKind::Build => build_factory,
        PanelKind::Search => placeholder_factory,
    }
}

/// 产品默认面板工厂表（由产品包注册；框架只认 key，不认具体面板名）。
/// 产品专属面板（editor/commit/targets/build/diff）在此显式注册，通用面板由
/// `keyide_ui::panels::builtin_general_panels()` 描述符驱动挂接。
pub fn default_factory_table() -> PanelFactoryTable {
    let mut table = PanelFactoryTable::new()
        .register("editor", editor_factory)
        .register("commit", commit_factory)
        .register("targets", targets_factory)
        .register("build", build_factory)
        .register("diff", diff_factory);
    for descriptor in keyide_ui::panels::builtin_general_panels() {
        table = table.register(
            descriptor.factory_key,
            general_panel_factory(descriptor.kind),
        );
    }
    table
}

/// 按面板名解析产品侧面板工厂；插件注册的工厂优先，未知/占位面板使用占位工厂。
pub fn factory_for(name: &str, facts: PanelFacts) -> PanelFactory {
    let key = name.to_string();
    Arc::new(move |window, cx| {
        if let Some(factory) = keyide_ui::panels::plugin_panel_factory(cx, &key, facts) {
            return factory(window, cx);
        }
        default_factory_table().factory_for(&key, facts)(window, cx)
    })
}

/// 占位面板工厂。
///
/// 面板自己存一份静态事实：`BasePanel::panel_name(&self)` 与 `Panel::title(&mut self, ..)`
/// 都没有 `cx`，拿不到注册表，所以这四项只能在造工厂时拷给它。
pub fn placeholder_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| PlaceholderPanel::new(facts, cx))))
}

/// 项目树面板工厂（切片 8b 的真实内容）。
pub fn project_tree_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| tree::ProjectTreePanel::new(facts, cx))))
}

/// 结构面板工厂（P3 真实大纲内容）。
pub fn structure_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| structure::StructurePanel::new(facts, cx))))
}

/// 目标面板工厂（P4 外部构建系统导入状态/目标列表）。
pub fn targets_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| targets::TargetsPanel::new(facts, cx))))
}

/// 构建面板工厂（INF-P1.2c 构建状态与输出）。
pub fn build_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| build::BuildPanel::new(facts, cx))))
}

/// 运行面板工厂（P5 运行状态与控制台输出）。
pub fn run_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| run::RunPanel::new(facts, cx))))
}

/// 调试面板工厂（P5 断点/栈帧/变量/输出）。
pub fn debug_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| debug::DebugPanel::new(facts, cx))))
}

/// 问题面板工厂（PSI-3 合并 LSP/PSI 诊断与来源展示）。
pub fn problems_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| problems::ProblemsPanel::new(facts, cx))))
}

/// 提交面板工厂（P5 真实 VCS 分支/变更列表；INF-P1.4a IDEA 风格提交工具窗口）。
pub fn commit_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |window, cx| {
        panel_handle(cx.new(move |cx| commit::CommitPanel::new(facts, window, cx)))
    })
}

/// 差异面板工厂（P5 unified diff 显示）。
pub fn diff_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| diff::DiffPanel::new(facts, cx))))
}

/// 编辑区面板工厂（切片 8c 的真实内容）。
pub fn editor_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| panel_handle(cx.new(move |cx| editor::EditorPanel::new(facts, cx))))
}

/// 通知中心面板工厂（INF-P0.5c 分组历史/动作/静音）。
pub fn notifications_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |_, cx| {
        panel_handle(cx.new(move |cx| notifications::NotificationsPanel::new(facts, cx)))
    })
}

/// 终端面板工厂（P6.4 行模式命令会话）。
pub fn terminal_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |window, cx| {
        let runtime = crate::workspace_session::terminal(cx);
        panel_handle(cx.new(move |cx| terminal::TerminalPanel::new(facts, runtime, window, cx)))
    })
}

/// 名称注册：恢复存档时按 `panel_name` 找回面板类型。
///
/// 先把工厂拷出来再逐条登记：`Registry::global` 借的是 `&App`，而 `register_panel` 要 `&mut App`。
pub fn register(cx: &mut App) {
    let entries: Vec<(PanelName, PanelFactory)> = Registry::global(cx)
        .tool_windows()
        .iter()
        .map(|contribution| (contribution.name, contribution.factory.clone()))
        .collect();
    for (name, factory) in entries {
        register_panel(cx, name.0, move |_, window, cx| {
            create_with_window_context(&factory, window, cx)
        });
    }
}

/// 在目标窗口对应的兼容全局上下文（该窗口自己的会话实体）中调用面板工厂。
pub(crate) fn create_with_window_context(
    factory: &PanelFactory,
    window: &mut Window,
    cx: &mut App,
) -> Arc<dyn BasePanelView> {
    let window_handle = window.window_handle();
    crate::workspace_runtime::with_window_compat(cx, window_handle, |cx| factory(window, cx))
}

/// 按名字造一块面板的带外观句柄；名字没注册就返回 `None`。
pub fn handle(
    name: PanelName,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<dyn BasePanelView>> {
    let factory = Registry::global(cx).find(name)?.factory.clone();
    Some(create_with_window_context(&factory, window, cx))
}

/// 还没有真实内容的面板共用的占位实现；Project 已换 [`crate::dock::tree::ProjectTreePanel`]。
pub struct PlaceholderPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
}

impl PlaceholderPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let handle = crate::workspace_runtime::current_handle(cx);
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            handle,
        }
    }
}

impl EventEmitter<PanelEvent> for PlaceholderPanel {}

impl Focusable for PlaceholderPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PlaceholderPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        crate::dock::tool_windows::is_visible_in(self.handle.as_ref(), cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for PlaceholderPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }
}

impl Render for PlaceholderPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(self.facts.title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.facts.hint),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::dock::DockPlacement;

    fn registry() -> Registry {
        crate::plugins::full_registry()
    }

    fn rail_names(anchor: DockPlacement) -> Vec<&'static str> {
        registry()
            .rail(anchor)
            .into_iter()
            .map(|contribution| contribution.name.0)
            .collect()
    }

    #[test]
    fn the_rail_groups_come_from_the_registry_in_measured_order() {
        // 竖条内容不等于"默认打开了哪些面板"：格子序按 2026-12-14 实测的 IDEA 竖条，
        // 左组前两枚与平台默认表 `defaultToolWindowlayoutProvider.kt:277-288` 逐个对上，
        // 第 3 枚 `Pull Requests` 不在默认表里——它由 `vcs-github` 的 `<toolWindow anchor="left">`
        // 直接注册上条（`ToolWindowManagerImpl.kt:789-805`），且本机 `programs` 仓库的 remote 是 GitHub。
        assert_eq!(
            rail_names(DockPlacement::Left),
            ["project", "commit", "pull-requests", "structure"]
        );
        assert_eq!(
            rail_names(DockPlacement::Bottom),
            ["build", "terminal", "problems"]
        );
        assert_eq!(
            rail_names(DockPlacement::Right),
            [
                "notifications",
                "database",
                "python-console",
                "rust",
                "targets"
            ]
        );
    }

    #[test]
    fn a_rail_button_does_not_require_the_panel_to_be_open() {
        // 注册了、上了竖条，但默认布局里没有这块面板——点它才显出 `reveal` 的价值。
        let registry = registry();
        for name in [
            PanelName("commit"),
            PanelName("pull-requests"),
            PanelName("problems"),
            PanelName("notifications"),
        ] {
            let anchor = registry.anchor_of(name).expect("这四块都已注册");
            let open = crate::dock::layout::panels_of(anchor);
            assert!(!open.contains(&name), "{} 不该默认打开", name.0);
            assert!(
                registry
                    .rail(anchor)
                    .into_iter()
                    .any(|contribution| contribution.name == name),
                "{} 在竖条上缺一格",
                name.0
            );
        }
    }

    #[test]
    fn the_editor_never_takes_a_rail_slot() {
        // 编辑区是中心区，IDEA 的竖条上没有它；`icon` 为 None 就是这一格画不出东西。
        let registry = registry();
        assert_eq!(
            registry
                .find(PanelName("editor"))
                .expect("编辑区已注册")
                .icon,
            None
        );
        for anchor in [
            DockPlacement::Left,
            DockPlacement::Bottom,
            DockPlacement::Right,
            DockPlacement::Center,
        ] {
            assert!(
                registry
                    .rail(anchor)
                    .into_iter()
                    .all(|contribution| contribution.name != PanelName("editor")),
                "{anchor:?} 竖条上冒出了编辑区"
            );
        }
    }

    #[test]
    fn structure_is_the_only_panel_that_splits_its_stripe() {
        // 平台默认表 V2 的 LEFT stripe 只给 `Structure` 设了 `isSplit = true`
        // （`defaultToolWindowlayoutProvider.kt:284-287`），分隔线就画在它这一格之前。
        // 断言打在整张注册表上：多一格少一格都会红，不靠逐行排除。
        let split = registry()
            .tool_windows()
            .iter()
            .filter(|contribution| contribution.split)
            .map(|contribution| contribution.name)
            .collect::<Vec<_>>();
        assert_eq!(split, [PanelName("structure")]);
    }

    #[test]
    fn every_contribution_owns_one_disk_name() {
        // 磁盘契约：十个名字一个字都不许改（CONVENTIONS §5）。这里按名字排序后逐字对拍，
        // 不用注册顺序——注册顺序是"先 platform 后 vcs-github"，不等于竖条格序。
        let registry = registry();
        let mut names = registry
            .tool_windows()
            .iter()
            .map(|contribution| contribution.name.0)
            .collect::<Vec<_>>();
        for name in &names {
            assert_eq!(
                names.iter().filter(|other| *other == name).count(),
                1,
                "{name} 在注册表里出现多次"
            );
        }
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "build",
                "commit",
                "database",
                "debug",
                "diff",
                "editor",
                "notifications",
                "problems",
                "project",
                "pull-requests",
                "python-console",
                "run",
                "rust",
                "structure",
                "targets",
                "terminal"
            ]
        );
    }

    #[test]
    fn only_the_editor_stays_when_everything_else_closes() {
        for contribution in registry().tool_windows() {
            if contribution.name == PanelName("editor") {
                assert!(!contribution.closable, "编辑区关掉以后中心区会空掉");
            } else {
                assert!(contribution.closable, "{} 应当可关闭", contribution.name.0);
            }
        }
    }

    #[test]
    fn only_rail_panels_carry_an_icon() {
        // 竖条上不该出现编辑区；按需 reveal 的控制台面板（run/debug/diff）也不占竖条图标。
        for contribution in registry().tool_windows() {
            if matches!(contribution.name.0, "editor" | "run" | "debug" | "diff") {
                assert!(
                    contribution.icon.is_none(),
                    "{} 不该上竖条",
                    contribution.name.0
                );
            } else {
                assert!(
                    contribution.icon.is_some(),
                    "{} 缺一枚竖条图标",
                    contribution.name.0
                );
            }
        }
    }

    #[test]
    fn the_rail_icons_are_verbatim_platform_svgs() {
        // 用户指令（2026-12-15）：所有图标从 IDEA 安装包里逐字节提取，不许自绘或拿别的目录顶替。
        // GPUI 把 SVG 栅格化后只留 alpha 掩模、再单色填充（见 dock/tree.rs 的运行时对拍），
        // 多彩图标会被压成一种颜色——所以这里断言每枚图标只用 `#CED0D6`/`none`/`currentColor`。
        // 将来换进多彩资产，这条必须先红，逼着把掩模分层叠色做出来。
        for contribution in registry().tool_windows() {
            match contribution.icon {
                None => assert!(
                    matches!(contribution.name.0, "editor" | "run" | "debug" | "diff"),
                    "{} 不该没有竖条图标",
                    contribution.name.0
                ),
                Some(bytes) => {
                    let text = std::str::from_utf8(bytes).expect("SVG 必须是 UTF-8 文本");
                    assert!(
                        text.contains("<svg"),
                        "{} 的图标不是 SVG",
                        contribution.name.0
                    );
                    assert!(
                        text.contains("</svg>"),
                        "{} 的图标被截断了",
                        contribution.name.0
                    );
                    for attr in ["fill=\"", "stroke=\""] {
                        let mut rest = text;
                        while let Some(p) = rest.find(attr) {
                            rest = &rest[p + attr.len()..];
                            let end = rest.find('"').expect("属性值要闭合");
                            let color = &rest[..end];
                            assert!(
                                matches!(
                                    color,
                                    "#CED0D6" | "none" | "currentColor" | "#25324D" | "#548AF7"
                                ),
                                "{} 的图标出现规格外颜色 {color}",
                                contribution.name.0
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn titles_are_not_the_disk_names() {
        // 标签上显示的是中文标题，存档里是稳定的英文标识，两者必须分开。
        for contribution in registry().tool_windows() {
            assert_ne!(contribution.title, contribution.name.0);
            assert!(!contribution.title.is_empty() && !contribution.hint.is_empty());
        }
    }

    #[test]
    fn general_panel_descriptors_are_backed_by_product_factories() {
        let table = default_factory_table();
        let keys = table.keys();
        for descriptor in keyide_ui::panels::builtin_general_panels() {
            assert!(
                keys.contains(&descriptor.factory_key),
                "通用面板 {} 缺少产品工厂",
                descriptor.factory_key
            );
        }
        for product_key in ["editor", "commit", "targets", "build", "diff", "search"] {
            assert!(
                keys.contains(&product_key.to_string()),
                "缺少面板工厂 {product_key}"
            );
        }
        assert_eq!(
            keyide_ui::panels::GeneralPanelRegistry::builtin().len(),
            keyide_ui::panels::builtin_general_panels().len()
        );
    }
}
