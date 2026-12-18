//! 目标（Targets）面板（P4）：显示 CMake/External System 导入状态、目标模块与编译数据库。
//!
//! 只读 `WorkspaceSession.import`，沿用 Tree 令牌与 Structure 的小圆点标记，不新增外观资产。

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, SharedString, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};

use keyide_platform::external_system::{SyncDiagnostic, SyncDiagnosticSeverity};

use crate::plugin::PanelFacts;
use crate::project_import::{ImportStatus, ProjectImportState};
use crate::theme::{self, Tree};

const TARGET_BULLET: &[u8] = br#"<svg width="8" height="8" viewBox="0 0 8 8" xmlns="http://www.w3.org/2000/svg"><circle cx="4" cy="4" r="2" fill="currentColor"/></svg>"#;

struct DisplayRow {
    label: String,
    detail: Option<String>,
}

pub struct TargetsPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    import: Option<Entity<ProjectImportState>>,
    _observe: Option<Subscription>,
}

impl TargetsPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let import = crate::workspace_session::import(cx);
        let observe = import
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            import,
            _observe: observe,
        }
    }

    fn rows(&self, cx: &App) -> (Option<String>, Vec<DisplayRow>) {
        let Some(import) = &self.import else {
            return (None, Vec::new());
        };
        let state = import.read(cx);
        match state.status() {
            ImportStatus::Idle => (
                Some("当前工程没有可导入的外部构建系统".to_string()),
                Vec::new(),
            ),
            ImportStatus::Running { system } => {
                let progress = state.progress();
                let detail = progress.message.clone().or_else(|| progress.stage.clone());
                let mut rows = Vec::new();
                if let Some(detail) = detail {
                    rows.push(DisplayRow {
                        label: "进度".to_string(),
                        detail: Some(detail),
                    });
                }
                (Some(format!("正在导入 {system} 工程…")), rows)
            }
            ImportStatus::Failed { system, message } => {
                let mut rows = diagnostic_rows(state, state.root());
                if rows.is_empty() {
                    rows.push(DisplayRow {
                        label: message.clone(),
                        detail: None,
                    });
                }
                let notice = if state.can_retry() {
                    format!("导入失败（{system}），可重试")
                } else {
                    format!("导入失败（{system}）")
                };
                (Some(notice), rows)
            }
            ImportStatus::Cancelled { system, message } => {
                let mut rows = diagnostic_rows(state, state.root());
                if rows.is_empty() {
                    rows.push(DisplayRow {
                        label: message.clone(),
                        detail: None,
                    });
                }
                let notice = if state.can_retry() {
                    format!("导入已取消（{system}），可重试")
                } else {
                    format!("导入已取消（{system}）")
                };
                (Some(notice), rows)
            }
            ImportStatus::Ready { system, .. } => {
                let mut rows = Vec::new();
                let database = state
                    .compile_commands()
                    .map(|path| short_path(state.root(), path))
                    .unwrap_or_else(|| "未生成（clangd 退回单文件分析）".to_string());
                rows.push(DisplayRow {
                    label: "构建系统".to_string(),
                    detail: Some(system.clone()),
                });
                rows.push(DisplayRow {
                    label: "编译数据库".to_string(),
                    detail: Some(database),
                });
                rows.extend(diagnostic_rows(state, state.root()));
                for dir in state.generated_dirs() {
                    rows.push(DisplayRow {
                        label: "生成目录".to_string(),
                        detail: Some(short_path(state.root(), dir)),
                    });
                }
                for dir in state.excluded_dirs() {
                    rows.push(DisplayRow {
                        label: "排除目录".to_string(),
                        detail: Some(short_path(state.root(), dir)),
                    });
                }
                for module in &state.model().modules {
                    let kind = match module.kind {
                        keyide_platform::project_model::ModuleKind::Executable => "可执行",
                        keyide_platform::project_model::ModuleKind::Library => "库",
                        keyide_platform::project_model::ModuleKind::Unknown => "模块",
                    };
                    let dependencies: Vec<&str> = module
                        .dependencies
                        .iter()
                        .filter_map(|entry| match entry {
                            keyide_platform::project_model::OrderEntry::Module { id, .. } => {
                                Some(id.as_str())
                            }
                            _ => None,
                        })
                        .collect();
                    let detail = if dependencies.is_empty() {
                        Some(kind.to_string())
                    } else {
                        Some(format!("{kind} → {}", dependencies.join(", ")))
                    };
                    rows.push(DisplayRow {
                        label: module.name.clone(),
                        detail,
                    });
                }
                if state.model().modules.is_empty() {
                    rows.push(DisplayRow {
                        label: "未解析到构建目标".to_string(),
                        detail: None,
                    });
                }
                (None, rows)
            }
        }
    }
}

impl EventEmitter<PanelEvent> for TargetsPanel {}

impl Focusable for TargetsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for TargetsPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        crate::dock::tool_windows::is_visible(cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for TargetsPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for TargetsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let (notice, rows) = self.rows(cx);
        let mut children: Vec<gpui_kit::AnyElement> = Vec::new();
        if let Some(notice) = notice {
            children.push(
                div()
                    .id(("targets-notice", 0usize))
                    .test_support()
                    .px(tree.insets.left)
                    .py(tree.insets.top)
                    .text_size(font_size)
                    .text_color(tree.path_foreground)
                    .child(notice)
                    .into_any_element(),
            );
        }
        for (index, row) in rows.into_iter().enumerate() {
            children.push(row_element(index, row, &tree, font_size).into_any_element());
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(children)
    }
}

fn diagnostic_rows(state: &ProjectImportState, root: Option<&std::path::Path>) -> Vec<DisplayRow> {
    state
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic_row(diagnostic, root))
        .collect()
}

fn diagnostic_row(diagnostic: &SyncDiagnostic, root: Option<&std::path::Path>) -> DisplayRow {
    let label = match diagnostic.severity {
        SyncDiagnosticSeverity::Error => "错误",
        SyncDiagnosticSeverity::Warning => "警告",
        SyncDiagnosticSeverity::Info => "信息",
    };
    let detail = match &diagnostic.path {
        Some(path) => format!("{}（{}）", diagnostic.message, short_path(root, path)),
        None => diagnostic.message.clone(),
    };
    DisplayRow {
        label: label.to_string(),
        detail: Some(detail),
    }
}

fn short_path(root: Option<&std::path::Path>, path: &std::path::Path) -> String {
    let Some(root) = root else {
        return path.display().to_string();
    };
    let Ok(relative) = path.strip_prefix(root) else {
        return path.display().to_string();
    };
    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn row_element(index: usize, row: DisplayRow, tree: &Tree, font_size: Pixels) -> impl IntoElement {
    let mut text = div()
        .flex()
        .items_center()
        .gap_1()
        .text_size(font_size)
        .text_color(tree.foreground)
        .child(row.label);
    if let Some(detail) = row.detail {
        text = text.child(
            div()
                .text_size(font_size)
                .text_color(tree.path_foreground)
                .child(detail),
        );
    }
    div()
        .id(("target-row", index))
        .test_support()
        .h(tree.row_height)
        .flex_none()
        .px(tree.insets.left)
        .flex()
        .items_center()
        .gap_1()
        .child(
            Icon::default()
                .data(TARGET_BULLET)
                .with_size(px(8.))
                .text_color(tree.path_foreground),
        )
        .child(text)
}
