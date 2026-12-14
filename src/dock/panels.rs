//! 面板契约：`panel_name` 的唯一来源，以及占位面板本体。
//!
//! M2 只要每块区域"存在、标题对、能拖能关"，所以六块面板共用一个类型，
//! 按 [`PanelKind`] 分叉内容。接真实内容时替换 `render`，契约与名称不动。

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{
    BasePanel, BasePanelView, Panel, PanelEvent, panel_handle, register_panel,
};
use gpui_kit::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div,
};

/// 六块占位面板的标识。
///
/// [`PanelKind::name`] 是磁盘上的契约：改名等于让已有用户布局找回不到面板，
/// 一经确定不得修改（CONVENTIONS.md §5）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    Project,
    Structure,
    Targets,
    Editor,
    Build,
    Terminal,
}

impl PanelKind {
    /// 注册与布局遍历用的全集，顺序即注册顺序，与停靠位置无关。
    pub const ALL: [PanelKind; 6] = [
        PanelKind::Project,
        PanelKind::Structure,
        PanelKind::Targets,
        PanelKind::Editor,
        PanelKind::Build,
        PanelKind::Terminal,
    ];

    /// 存档里写死的名字，只出现一次来源，就是这里。
    pub fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Structure => "structure",
            Self::Targets => "targets",
            Self::Editor => "editor",
            Self::Build => "build",
            Self::Terminal => "terminal",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Project => "项目",
            Self::Structure => "结构",
            Self::Targets => "目标",
            Self::Editor => "编辑区",
            Self::Build => "构建",
            Self::Terminal => "终端",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Project => "工程树占位：M4 接 LSP 与文件系统。",
            Self::Structure => "当前文件符号占位。",
            Self::Targets => "CMake 目标与工具链占位。",
            Self::Editor => "编辑器占位：拖拽标签可以把它拆成两栏。",
            Self::Build => "构建输出占位。",
            Self::Terminal => "终端占位。",
        }
    }

    /// 竖条上的图标。JetBrains 侧的对应图标名写在注释里，本体一律换成 Lucide 目录里的语义等价物
    /// （PLAN §2.3 的许可边界）。用的是 `gpui_kit::assets::IconName` 全量目录——
    /// `component::IconName` 只有组件自带的那几十个名字，没有 `FolderTree` 这类。
    /// `None` = 这块不上竖条。
    pub fn icon(self) -> Option<IconName> {
        match self {
            // AllIcons.Toolwindows.ToolWindowProject
            Self::Project => Some(IconName::FolderTree),
            // AllIcons.Toolwindows.ToolWindowStructure
            Self::Structure => Some(IconName::ListTree),
            // 归口未定（`services` 还是 `dependencies`，PLAN §2.5 已登记），先取"一组构建产物"的语义。
            Self::Targets => Some(IconName::Boxes),
            Self::Editor => None,
            // AllIcons.Toolwindows.ToolWindowBuild
            Self::Build => Some(IconName::Hammer),
            Self::Terminal => Some(IconName::SquareTerminal),
        }
    }

    /// 编辑区关掉以后中心区会空掉，所以它不可关闭。
    pub fn closable(self) -> bool {
        !matches!(self, Self::Editor)
    }
}

/// 六块面板共用的占位实现。
pub struct PlaceholderPanel {
    kind: PanelKind,
    focus_handle: FocusHandle,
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
pub fn handle(kind: PanelKind, cx: &mut App) -> Arc<dyn BasePanelView> {
    panel_handle(cx.new(|cx| PlaceholderPanel {
        kind,
        focus_handle: cx.focus_handle(),
    }))
}

impl EventEmitter<PanelEvent> for PlaceholderPanel {}

impl Focusable for PlaceholderPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PlaceholderPanel {
    fn panel_name(&self) -> &'static str {
        self.kind.name()
    }

    fn closable(&self, _: &App) -> bool {
        self.kind.closable()
    }
}

impl Panel for PlaceholderPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.kind.title())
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
                    .child(self.kind.title()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.kind.hint()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<&'static str> {
        PanelKind::ALL.iter().map(|kind| kind.name()).collect()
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
        // 竖条上不该出现编辑区，所以它没有图标；其余四块侧栏面板都必须有，
        // 否则 rail 会画出一个空位。
        assert_eq!(PanelKind::Editor.icon(), None);
        for kind in PanelKind::ALL {
            if kind != PanelKind::Editor {
                assert!(kind.icon().is_some(), "{kind:?} 缺一枚竖条图标");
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
}
