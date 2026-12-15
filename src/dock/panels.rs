//! 面板注册表：`panel_name` 的唯一来源、每块面板的竖条归属，以及占位面板本体。
//!
//! [`SPECS`] 是注册表——对应 IntelliJ 侧"一个 `RegisterToolWindowTask` 声明一块工具窗口"
//! 的形态：竖条画哪几格、归属哪条、存档叫什么，全部只在这一张表里说一次。
//! 默认布局打开了其中几块是另一件事，见 `dock::layout`。
//!
//! 接真实内容时替换 `render`，契约与名称不动。

use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{
    BasePanel, BasePanelView, DockPlacement, Panel, PanelEvent, panel_handle, register_panel,
};
use gpui_kit::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div,
};

use crate::dock::tree;
use crate::plugin::{PanelFactory, PanelFacts, PanelName, ToolWindowContribution};

/// 面板的标识。全集见 [`PanelKind::ALL`]，每块的静态事实只写在 [`SPECS`] 一行里。
///
/// [`Spec::name`] 是磁盘上的契约：改名等于让已有用户布局找回不到面板，
/// 一经确定不得修改（CONVENTIONS.md §5）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    Project,
    Commit,
    PullRequests,
    Structure,
    Build,
    Terminal,
    Problems,
    Notifications,
    Targets,
    Editor,
}

/// 一块面板在注册表里的全部静态事实。
///
/// 字段对着平台侧的两处形状来：`RegisterToolWindowTaskData`（id / anchor / icon /
/// canCloseContent）与 `defaultToolWindowlayoutProvider.kt` 的 `ToolWindowDescriptor`
/// （anchor / isShowStripeButton / isSplit / order）。这里不另存 `order`——声明顺序就是格子序，
/// 平台侧的 order 同样是按 stripe 下标赋的（PLAN §2.5 第 7 档推论 1）。
pub struct Spec {
    pub kind: PanelKind,
    /// 存档里写死的名字，只出现一次来源，就是这张表。
    pub name: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    /// 落在哪条竖条 / 中心区，对应平台的 `ToolWindowAnchor`。
    pub anchor: DockPlacement,
    /// 竖条图标的 SVG 字节，从本机 CLion 安装包逐字节提取（用户指令 2026-12-15：
    /// 不许自绘、不许拿别的图标目录顶替）。落盘文件保留 jar 内原始文件名，
    /// 出处与提取脚本见 `tools/extract-platform-icons.py`。
    /// `None` = 这块不上竖条，竖条上没有它的格子。
    pub icon: Option<&'static [u8]>,
    pub closable: bool,
    /// 这块格子之前要不要插一道分隔线，对应平台的 `ToolWindowDescriptor.isSplit`。
    ///
    /// 平台侧它是从注册属性算出来的（`secondary || side`，见 PLAN §2.5 第 6 档），
    /// 到 V2 默认表这里已经落成布尔量，所以本表也只存结果，不存推导。
    pub split: bool,
}

/// 注册表。同一 `anchor` 内的**声明顺序 = 竖条格子序**，按 2026-12-14 实测的 CLion 竖条排；
/// 每行的 anchor 出处写在行上，没出处的面板不进这张表（PLAN §2.3 的"不许造东西"）。
const SPECS: &[Spec] = &[
    Spec {
        kind: PanelKind::Project,
        name: "project",
        title: "项目",
        hint: "工程树占位：M4 接 LSP 与文件系统。",
        // 平台默认表 LEFT stripe 第 1 枚，`isVisible = true`。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowProject → expui/toolwindows/project@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/project@20x20_dark.svg")),
        closable: true,
        split: false,
    },
    Spec {
        kind: PanelKind::Commit,
        name: "commit",
        title: "提交",
        hint: "本地变更与提交占位：M5 接版本控制。",
        // 平台默认表 LEFT stripe 第 2 枚。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowCommit → expui/toolwindows/commit@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/commit@20x20_dark.svg")),
        closable: true,
        split: false,
    },
    Spec {
        kind: PanelKind::PullRequests,
        name: "pull-requests",
        title: "拉取请求",
        hint: "GitHub 拉取请求占位：M5 接版本控制。",
        // 不在平台默认表里，出处是 `vcs-github` 的 `<toolWindow id="Pull Requests" anchor="left">`：
        // 描述符注册的窗口按自己的 anchor 直接上条（`ToolWindowManagerImpl.kt:789-805`），
        // 本机 `programs` 仓库 remote 是 GitHub 所以它可用。实测在左竖条上组第 3 枚。
        anchor: DockPlacement::Left,
        // GithubIcons.PullRequestsToolWindow 是 load(expuiPath, path) 双路径加载，expui 优先
        // → org/jetbrains/plugins/github/expui/pullRequests_dark.svg
        icon: Some(include_bytes!("../assets/icons/pullRequests_dark.svg")),
        closable: true,
        split: false,
    },
    Spec {
        kind: PanelKind::Structure,
        name: "structure",
        title: "结构",
        hint: "当前文件符号占位。",
        // 平台默认表 LEFT stripe 第 3 枚，带 `isSplit = true`——见下面 `split`。在本表的竖条
        // 格序里它排第 4，因为 `Pull Requests` 由描述符注册插在它之前。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowStructure → expui/toolwindows/structure@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/structure@20x20_dark.svg")),
        closable: true,
        // 平台默认表 V2 的 LEFT stripe 里**只有** `Structure` 带 `isSplit = true`
        // （`defaultToolWindowlayoutProvider.kt:284-287`），所以它是唯一改动画线的格子。
        split: true,
    },
    Spec {
        kind: PanelKind::Build,
        name: "build",
        title: "构建",
        hint: "构建输出占位。",
        // 实测在左竖条下组第 3 格；平台默认表里没有 CLion 的 Build，出处只有截图。
        anchor: DockPlacement::Bottom,
        // AllIcons.Toolwindows.ToolWindowBuild → expui/toolwindows/build@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/build@20x20_dark.svg")),
        closable: true,
        split: false,
    },
    Spec {
        kind: PanelKind::Terminal,
        name: "terminal",
        title: "终端",
        hint: "终端占位。",
        // 平台默认表 BOTTOM stripe；实测在下组第 5 格。
        anchor: DockPlacement::Bottom,
        // TerminalIcons.OpenTerminal_13x13 是 load(expuiPath, path) 双路径加载，expui 优先
        // → icons/expui/toolwindow/terminal@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/terminal@20x20_dark.svg")),
        closable: true,
        split: false,
    },
    Spec {
        kind: PanelKind::Problems,
        name: "problems",
        title: "问题",
        hint: "编译与分析诊断占位。",
        // 平台默认表 BOTTOM stripe 有 `Problems` 与 `Problems View`，实测下组末段那枚感叹号。
        anchor: DockPlacement::Bottom,
        // AllIcons.Toolwindows.ToolWindowProblems → expui/toolwindows/problems@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/problems@20x20_dark.svg")),
        closable: true,
        split: false,
    },
    Spec {
        kind: PanelKind::Notifications,
        name: "notifications",
        title: "通知",
        hint: "通知中心占位。",
        // 平台默认表 RIGHT stripe 第 1 枚，也在 CLion 自己的 `CLionPlugin.xml` 里声明过。
        anchor: DockPlacement::Right,
        // AllIcons.Toolwindows.ToolWindowNotifications → expui/toolwindows/notifications@20x20_dark.svg
        icon: Some(include_bytes!(
            "../assets/icons/notifications@20x20_dark.svg"
        )),
        closable: true,
        split: false,
    },
    Spec {
        kind: PanelKind::Targets,
        name: "targets",
        title: "目标",
        hint: "CMake 目标与工具链占位。",
        // 归口未定（PLAN §2.5 缺口 4）：平台默认表把 `Services` 放在 BOTTOM，而实测右竖条
        // 没有一枚明显是目标管理的按钮。核实之前先按现状留在 RIGHT，不改名也不挪。
        anchor: DockPlacement::Right,
        // 归口未定，图标先取 CMake 工程 flavor 的工具窗字形：
        // CMakePlainProjectFlavor.getToolwindowIcon() → CLionCMakeIcons.CMakeToolWindow
        // → icons/expui/CMakeToolWindow@20x20_dark.svg（cmake core jar）
        icon: Some(include_bytes!(
            "../assets/icons/CMakeToolWindow@20x20_dark.svg"
        )),
        closable: true,
        split: false,
    },
    Spec {
        kind: PanelKind::Editor,
        name: "editor",
        title: "编辑区",
        hint: "编辑器占位：拖拽标签可以把它拆成两栏。",
        anchor: DockPlacement::Center,
        icon: None,
        // 编辑区关掉以后中心区会空掉，所以它不可关闭。
        closable: false,
        split: false,
    },
];

impl PanelKind {
    /// 注册与布局遍历用的全集，由 [`SPECS`] 推出来，不另存一份免得两处脱节。
    pub const ALL: [PanelKind; SPECS.len()] = {
        let mut kinds = [PanelKind::Project; SPECS.len()];
        let mut i = 0;
        while i < SPECS.len() {
            kinds[i] = SPECS[i].kind;
            i += 1;
        }
        kinds
    };

    fn spec(self) -> &'static Spec {
        SPECS
            .iter()
            .find(|spec| spec.kind == self)
            .expect("每个 PanelKind 都必须在 SPECS 里有一行")
    }

    /// 存档里写死的名字。
    pub fn name(self) -> &'static str {
        self.spec().name
    }

    pub fn title(self) -> &'static str {
        self.spec().title
    }

    pub fn hint(self) -> &'static str {
        self.spec().hint
    }

    /// 这块面板归属的竖条（或中心区）。默认布局的分区也读它，不再另算一份。
    pub fn anchor(self) -> DockPlacement {
        self.spec().anchor
    }

    /// 竖条图标的 SVG 字节。用户指令（2026-12-15）：图标一律从 CLion 安装包逐字节提取，
    /// 不自绘、不拿 Lucide 之类的目录顶替——PLAN §2.3 早先的"语义等价物替换"决定就此作废。
    /// 提取脚本与逐条出处见 `tools/extract-platform-icons.py`。
    pub fn icon(self) -> Option<&'static [u8]> {
        self.spec().icon
    }

    pub fn closable(self) -> bool {
        self.spec().closable
    }
}

/// 某条竖条该画哪些格子，按注册表里的声明顺序给出。
///
/// 口径是**注册表**而不是"当前打开了哪些面板"：CLion 的竖条在下组摆了 7 枚按钮，
/// 而底下同时打开的工具窗口只有几个，用打开列表驱动竖条就会少画（PLAN §2.5 第 4 档）。
/// `icon` 为 `None` 的面板没有格子可画，一并滤掉。
pub fn rail(anchor: DockPlacement) -> impl Iterator<Item = &'static Spec> {
    SPECS
        .iter()
        .filter(move |spec| spec.anchor == anchor && spec.icon.is_some())
}

/// 还没有真实内容的面板共用的占位实现；Project 已换 [`crate::dock::tree::ProjectTreePanel`]。
pub struct PlaceholderPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
}

impl PlaceholderPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
        }
    }
}

/// 占位面板工厂。
///
/// 面板自己存一份静态事实：`BasePanel::panel_name(&self)` 与 `Panel::title(&mut self, ..)`
/// 都没有 `cx`，拿不到注册表，所以这四项只能在造工厂时拷给它。
pub fn placeholder_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |cx| panel_handle(cx.new(move |cx| PlaceholderPanel::new(facts, cx))))
}

/// 项目树面板工厂（切片 8b 的真实内容）。
pub fn project_tree_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |cx| panel_handle(cx.new(move |cx| tree::ProjectTreePanel::new(facts, cx))))
}

/// 核心自己的中心表面贡献：编辑区不经 `Plugin` trait，由 `app::init` 直接写注册表。
///
/// 生产调用方在切片 10·3 的 `app::init` 接线里；在那之前只有测试经 `plugins::full_registry` 用它。
#[allow(dead_code)]
pub fn editor_contribution() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("editor"),
        title: "编辑区",
        hint: "编辑器占位：拖拽标签可以把它拆成两栏。",
        closable: false,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        anchor: DockPlacement::Center,
        icon: None,
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "core",
        factory: placeholder_factory(facts),
    }
}

fn facts_of(kind: PanelKind) -> PanelFacts {
    PanelFacts {
        name: PanelName(kind.name()),
        title: kind.title(),
        hint: kind.hint(),
        closable: kind.closable(),
    }
}

/// 名称注册：恢复存档时按 `panel_name` 找回面板类型。
pub fn register(cx: &mut App) {
    for kind in PanelKind::ALL {
        register_panel(cx, kind.name(), move |_, _, cx| handle(kind, cx));
    }
}

/// 带外观的句柄。
///
/// `DockLayout::panel` 走的是裸实体适配，皮肤层按具体句柄类型向下转型取标题、
/// 工具栏与菜单，转不出来就全部退化掉——所以布局一律经过这里构建。
/// Project 面板已经有真实内容（切片 8b 的树），其余仍是占位。
pub fn handle(kind: PanelKind, cx: &mut App) -> Arc<dyn BasePanelView> {
    let facts = facts_of(kind);
    match kind {
        PanelKind::Project => project_tree_factory(facts)(cx),
        _ => placeholder_factory(facts)(cx),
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
    use crate::dock::layout;

    fn names() -> Vec<&'static str> {
        PanelKind::ALL.iter().map(|kind| kind.name()).collect()
    }

    fn rail_kinds(anchor: DockPlacement) -> Vec<PanelKind> {
        rail(anchor).map(|spec| spec.kind).collect()
    }

    #[test]
    fn the_rail_groups_come_from_the_registry_in_measured_order() {
        // 竖条内容不等于"默认打开了哪些面板"：格子序按 2026-12-14 实测的 CLion 竖条，
        // 左组前两枚与平台默认表 `defaultToolWindowlayoutProvider.kt:277-288` 逐个对上，
        // 第 3 枚 `Pull Requests` 不在默认表里——它由 `vcs-github` 的 `<toolWindow anchor="left">`
        // 直接注册上条（`ToolWindowManagerImpl.kt:789-805`），且本机 `programs` 仓库的 remote 是 GitHub。
        assert_eq!(
            rail_kinds(DockPlacement::Left),
            [
                PanelKind::Project,
                PanelKind::Commit,
                PanelKind::PullRequests,
                PanelKind::Structure
            ]
        );
        assert_eq!(
            rail_kinds(DockPlacement::Bottom),
            [PanelKind::Build, PanelKind::Terminal, PanelKind::Problems]
        );
        assert_eq!(
            rail_kinds(DockPlacement::Right),
            [PanelKind::Notifications, PanelKind::Targets]
        );
    }

    #[test]
    fn a_rail_button_does_not_require_the_panel_to_be_open() {
        // 注册了、上了竖条，但默认布局里没有这块面板——点它才显出 `reveal` 的价值。
        for kind in [
            PanelKind::Commit,
            PanelKind::PullRequests,
            PanelKind::Problems,
            PanelKind::Notifications,
        ] {
            let open = layout::panels_of(kind.anchor());
            assert!(!open.contains(&kind), "{kind:?} 不该默认打开");
            assert!(
                rail(kind.anchor()).any(|spec| spec.kind == kind),
                "{kind:?} 在竖条上缺一格"
            );
        }
    }

    #[test]
    fn the_editor_never_takes_a_rail_slot() {
        // 编辑区是中心区，CLion 的竖条上没有它；`icon` 为 None 就是这一格画不出东西。
        assert_eq!(PanelKind::Editor.icon(), None);
        for anchor in [
            DockPlacement::Left,
            DockPlacement::Bottom,
            DockPlacement::Right,
            DockPlacement::Center,
        ] {
            assert!(
                rail(anchor).all(|spec| spec.kind != PanelKind::Editor),
                "{anchor:?} 竖条上冒出了编辑区"
            );
        }
    }

    #[test]
    fn structure_is_the_only_panel_that_splits_its_stripe() {
        // 平台默认表 V2 的 LEFT stripe 只给 `Structure` 设了 `isSplit = true`
        // （`defaultToolWindowlayoutProvider.kt:284-287`），分隔线就画在它这一格之前。
        // 断言打在整张表上：多一格少一格都会红，不靠逐行排除。
        let split = SPECS
            .iter()
            .filter(|spec| spec.split)
            .map(|spec| spec.kind)
            .collect::<Vec<_>>();
        assert_eq!(split, [PanelKind::Structure]);
    }

    #[test]
    fn every_kind_owns_one_disk_name() {
        let names = names();
        for kind in PanelKind::ALL {
            assert!(names.iter().filter(|name| **name == kind.name()).count() == 1);
        }
        assert_eq!(names.len(), PanelKind::ALL.len());
    }

    #[test]
    fn only_the_editor_stays_when_everything_else_closes() {
        assert!(!PanelKind::Editor.closable());
        assert!(
            PanelKind::ALL
                .iter()
                .filter(|kind| **kind != PanelKind::Editor)
                .all(|kind| kind.closable())
        );
    }

    #[test]
    fn only_rail_panels_carry_an_icon() {
        // 竖条上不该出现编辑区，所以它没有图标；其余面板都必须有，否则 rail 会画出一个空位。
        assert_eq!(PanelKind::Editor.icon(), None);
        for kind in PanelKind::ALL {
            if kind != PanelKind::Editor {
                assert!(kind.icon().is_some(), "{kind:?} 缺一枚竖条图标");
            }
        }
    }

    #[test]
    fn the_rail_icons_are_verbatim_platform_svgs() {
        // 用户指令（2026-12-15）：所有图标从 CLion 安装包里逐字节提取，不许自绘或拿别的目录顶替。
        // GPUI 把 SVG 栅格化后只留 alpha 掩模、再单色填充（见 dock/tree.rs 的运行时对拍），
        // 多彩图标会被压成一种颜色——所以这里断言每枚图标只用 `#CED0D6`/`none`/`currentColor`。
        // 将来换进多彩资产，这条必须先红，逼着把掩模分层叠色做出来。
        for kind in PanelKind::ALL {
            match kind.icon() {
                None => assert_eq!(kind, PanelKind::Editor, "{kind:?} 不该没有竖条图标"),
                Some(bytes) => {
                    let text = std::str::from_utf8(bytes).expect("SVG 必须是 UTF-8 文本");
                    assert!(text.contains("<svg"), "{kind:?} 的图标不是 SVG");
                    assert!(text.contains("</svg>"), "{kind:?} 的图标被截断了");
                    for attr in ["fill=\"", "stroke=\""] {
                        let mut rest = text;
                        while let Some(p) = rest.find(attr) {
                            rest = &rest[p + attr.len()..];
                            let end = rest.find('"').expect("属性值要闭合");
                            let color = &rest[..end];
                            assert!(
                                matches!(color, "#CED0D6" | "none" | "currentColor"),
                                "{kind:?} 的图标出现规格外颜色 {color}"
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
        for kind in PanelKind::ALL {
            assert_ne!(kind.title(), kind.name());
            assert!(!kind.title().is_empty() && !kind.hint().is_empty());
        }
    }

    #[test]
    fn the_builtin_registry_matches_the_shipped_specs_row_for_row() {
        // 切片 10 的第一道保险：内置单元搬到 src/plugins/ 之后，注册表里的每条贡献必须与今天
        // SPECS 的那一行逐字相同——名字、标题、提示、归属、图标字节、closable、split，
        // 一个字段都不许漂。SPECS 在切片 10·3 删除，这条测试随之迁走。
        let registry = crate::plugins::full_registry();
        assert_eq!(registry.tool_windows().len(), SPECS.len());
        for spec in SPECS {
            let contribution = registry
                .find(PanelName(spec.name))
                .unwrap_or_else(|| panic!("{} 没有进注册表", spec.name));
            assert_eq!(contribution.title, spec.title, "{}", spec.name);
            assert_eq!(contribution.hint, spec.hint, "{}", spec.name);
            assert_eq!(contribution.anchor, spec.anchor, "{}", spec.name);
            assert_eq!(contribution.icon, spec.icon, "{}", spec.name);
            assert_eq!(contribution.closable, spec.closable, "{}", spec.name);
            assert_eq!(contribution.split, spec.split, "{}", spec.name);
        }
    }

    #[test]
    fn the_rail_order_matches_the_measured_stripe_sequence() {
        // 格序由 order 决定，不是注册顺序：platform 先装，PullRequests 后装，但左竖条
        // 实测是 Project、Commit、PullRequests、Structure。
        let registry = crate::plugins::full_registry();
        let names = |anchor| {
            registry
                .rail(anchor)
                .into_iter()
                .map(|contribution| contribution.name.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(DockPlacement::Left),
            ["project", "commit", "pull-requests", "structure"]
        );
        assert_eq!(
            names(DockPlacement::Bottom),
            ["build", "terminal", "problems"]
        );
        assert_eq!(names(DockPlacement::Right), ["notifications", "targets"]);
    }

    #[test]
    fn every_contribution_names_the_plugin_that_owns_it() {
        let registry = crate::plugins::full_registry();
        let owner = |name| registry.find(PanelName(name)).expect("已注册").plugin;
        assert_eq!(owner("project"), "platform");
        assert_eq!(owner("pull-requests"), "vcs-github");
        assert_eq!(owner("terminal"), "terminal");
        assert_eq!(owner("targets"), "cmake");
        assert_eq!(owner("editor"), "core");
    }
}
