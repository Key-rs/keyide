//! 搜索/命令面板宿主（INF-P0.4b 命令面板复用）。
//!
//! 无文件夹工程的占位项目沿用既有动作候选管线（空查询/`/` 语义保持不变）；
//! 打开真实文件夹后，同一宿主接入平台统一搜索模型，通过 `SearchService` 聚合
//! Actions / Files / Symbols / Text / Settings 等 contributor，并把统一结果的动作
//! 载荷接到编辑器跳转、动作派发与设置窗口打开。行渲染、高亮、空态与确认键全部复用。

use gpui_kit::base::{StyledExt as _, h_flex};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::label::Label;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Action, App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _,
    ReadGlobal as _, Render, SharedString, Styled as _, Window, div,
};
use keyide_platform::language::{LineColumn, TextRange};
use keyide_platform::search::{SearchAction, SearchScope, SearchState};
use keyide_platform::tasks::CancelToken;

use crate::action::{ActionId, ActionRegistry, Kind, keymap, search};

/// 平台出处：`localization-zh.jar` 的 `action.GotoAction.text=查找操作(_F)…`（助记符按本
/// 仓库惯例写成 `(F)`），键位是 `$default.xml:270-272` 的 control shift A。裁定 R10：
/// 平台也不把它放进任何位集，只占键位。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = action, no_json)]
pub struct GotoAction;

#[derive(Clone)]
enum PaletteAction {
    Action(ActionId),
    Search(SearchAction),
}

#[derive(Clone)]
struct PaletteHit {
    title: SharedString,
    subtitle: SharedString,
    right: SharedString,
    shortcut: Option<SharedString>,
    enabled: bool,
    action: PaletteAction,
}

pub struct Palette {
    state: Entity<CommandState>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
}

impl Palette {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = crate::workspace_runtime::runtime_for_window(window, cx)
            .map(|runtime| runtime.read(cx).handle.clone())
            .or_else(|| crate::workspace_runtime::current_handle(cx));
        Self {
            state: cx.new(|cx| CommandState::new(window, cx)),
            handle,
        }
    }

    fn project(&self, cx: &App) -> Option<keyide_platform::Project> {
        self.handle
            .as_ref()
            .map(crate::workspace_runtime::WorkspaceHandle::project)
            .or_else(|| crate::kernel::project(cx).cloned())
    }

    fn application(&self, cx: &App) -> keyide_platform::Application {
        self.handle
            .as_ref()
            .map(crate::workspace_runtime::WorkspaceHandle::application)
            .or_else(|| crate::kernel::application(cx).cloned())
            .unwrap_or_else(|| {
                keyide_platform::Application::new(keyide_platform::paths::config_dir())
            })
    }

    /// 入口。查询与 loading 位都归零：上一次面板的过滤态不留给下一次，每次都是全量起手。
    pub fn open(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        this.update(cx, |this, cx| {
            this.state.update(cx, |state, cx| {
                state.set_query("", window, cx);
                state.set_loading(false, window, cx);
            });
        });
        let palette = this.clone();
        window.open_dialog(cx, {
            move |dialog, _, _| {
                // 对话框的内容闭包是 `Fn`：浮层重建时它会再跑一遍，所以每次都递一份新句柄。
                let palette = palette.clone();
                dialog.content(move |content, _, _| content.child(palette.clone()))
            }
        });
        let palette = this.clone();
        window.defer(cx, move |window, cx| {
            // 焦点要等 Root 把对话框挂上再交：`open_dialog` 只登记浮层，落点下一拍才稳。
            let state = palette.read(cx).state.clone();
            state.update(cx, |state, cx| state.focus(window, cx));
        });
    }

    fn project_search_enabled(&self, cx: &App) -> bool {
        self.project(cx)
            .is_some_and(|project| project.root().is_some())
    }

    fn legacy_hits(query: &str, cx: &App) -> Vec<PaletteHit> {
        let candidates = search::candidates(cx);
        search::search(query, &candidates)
            .into_iter()
            .map(|candidate| PaletteHit {
                title: candidate.title.clone(),
                subtitle: SharedString::default(),
                right: candidate.group.clone(),
                shortcut: keymap::shortcut_text_in(cx, candidate.id.as_str()),
                enabled: candidate.enabled,
                action: PaletteAction::Action(candidate.id.clone()),
            })
            .collect()
    }

    fn hits_with_state(&self, query: &str, cx: &App) -> (Vec<PaletteHit>, Option<SearchState>) {
        let Some(project) = self.project(cx).filter(|project| project.root().is_some()) else {
            return (Self::legacy_hits(query, cx), None);
        };
        // `/` 仍是命令前缀（当前没有 TopHit 命令表，交空集以保持既有语义）。
        if query.starts_with(search::COMMAND_PREFIX) {
            return (Self::legacy_hits(query, cx), None);
        }
        let host = crate::search_everywhere::ProductSearchHost::for_project(
            cx,
            self.application(cx),
            Some(project.clone()),
        );
        let cancel = CancelToken::new();
        let response = project.search().search_everywhere(
            query,
            &SearchScope::Project,
            search::LIMIT,
            &cancel,
            &host,
        );
        let state = response.state();
        let hits = response
            .results()
            .into_iter()
            .map(|(group, result)| {
                let shortcut = match &result.action {
                    SearchAction::Command(id) => keymap::shortcut_text_in(cx, id),
                    _ => None,
                };
                PaletteHit {
                    title: SharedString::from(result.title.clone()),
                    subtitle: SharedString::from(result.subtitle.clone()),
                    right: SharedString::from(group.contributor_title.clone()),
                    shortcut,
                    enabled: result.enabled,
                    action: PaletteAction::Search(result.action.clone()),
                }
            })
            .collect();
        (hits, Some(state))
    }

    fn hits(&self, query: &str, cx: &App) -> Vec<PaletteHit> {
        self.hits_with_state(query, cx).0
    }

    /// 命中行 → 统一结果动作。越界一律 `None`：状态被并发改过时宁可什么都不发。
    fn hit_at(&self, row: usize, cx: &App) -> Option<PaletteHit> {
        let query = self.state.read(cx).query(cx);
        self.hits(&query, cx).into_iter().nth(row)
    }

    fn live_action(id: &ActionId, cx: &App) -> Option<Box<dyn Action>> {
        let entry = ActionRegistry::global(cx).entry(id.clone())?;
        match &entry.kind {
            Kind::Live { make, .. } => Some(make()),
            Kind::Stub => None,
        }
    }

    /// 只有 Live 条目发得出动作：Stub 不拿 `Unimplemented` 顶替——那会把"按了没反应"
    /// 伪装成"执行了一个占位动作"。确认键压在禁用行上时 kit 的 confirm 自己短路。
    #[cfg(test)]
    fn action_for(&self, id: &ActionId, cx: &App) -> Option<Box<dyn Action>> {
        Self::live_action(id, cx)
    }

    fn dispatch_action(id: &ActionId, window: &mut Window, cx: &mut App) {
        let Some(action) = Self::live_action(id, cx) else {
            return;
        };
        window.dispatch_action(action, cx);
    }

    fn activate_search_action(action: SearchAction, window: &mut Window, cx: &mut App) {
        match action {
            SearchAction::None => {}
            SearchAction::Command(id) => {
                Self::dispatch_action(&ActionId::new(id), window, cx);
            }
            SearchAction::OpenFile {
                path,
                line,
                column,
                range,
            } => {
                let (project, editor) =
                    match crate::workspace_runtime::runtime_for_window(window, cx) {
                        Some(runtime) => {
                            let runtime = runtime.read(cx);
                            (Some(runtime.project()), runtime.session.editor.clone())
                        }
                        None => (
                            crate::kernel::project(cx).cloned(),
                            match crate::workspace_session::editor(cx) {
                                Some(editor) => editor,
                                None => return,
                            },
                        ),
                    };
                let Some(project) = project else {
                    return;
                };
                let range = range.or_else(|| {
                    line.map(|line| {
                        let position = LineColumn::new(line, column.unwrap_or(0));
                        TextRange::new(position, position)
                    })
                });
                let vfs = project.vfs().clone();
                let result = editor.update(cx, |session, cx| {
                    session.jump_to_location(&path, range, &vfs, window, cx)
                });
                if let Err(error) = result {
                    crate::notifications::warning(
                        window,
                        cx,
                        keyide_platform::notifications::WORKSPACE_GROUP,
                        format!("无法打开文件 {}：{error}", path.display()),
                    );
                }
            }
            SearchAction::OpenSettings { page, query } => {
                crate::settings::open_at(window, cx, page.as_deref(), query.as_deref());
            }
        }
    }

    fn activate_hit(hit: PaletteHit, window: &mut Window, cx: &mut App) {
        match hit.action {
            PaletteAction::Action(id) => Self::dispatch_action(&id, window, cx),
            PaletteAction::Search(action) => Self::activate_search_action(action, window, cx),
        }
    }

    /// 行自绘（裁定 R8）：kit 的快捷键列反查不到本表——它走空 context 栈只认 gpui 绑定，
    /// 行尾提示在这里按本表现算；组名列来自候选的组链或 contributor 标题；图标位按 R2 留空。
    fn rows(query: &str, hits: &[PaletteHit]) -> Vec<CommandItem> {
        hits.iter()
            .enumerate()
            .map(|(index, hit)| {
                let title = hit.title.clone();
                let subtitle = hit.subtitle.clone();
                let right = hit.right.clone();
                let shortcut = hit.shortcut.clone();
                let pattern = query.to_string();
                CommandItem::new()
                    .label(title.clone())
                    .disabled(!hit.enabled)
                    .child(move |_, _| {
                        let mut label = Label::new(title.clone())
                            .id(ElementId::Name(format!("palette-{index}-{title}").into()))
                            .highlights(pattern.clone());
                        if !subtitle.is_empty() {
                            label = label.secondary(subtitle.clone());
                        }
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .overflow_hidden()
                                    .child(label)
                                    .when_some(shortcut.clone(), |row, text| {
                                        row.child(
                                            div().flex_none().text_xs().font_bold().child(text),
                                        )
                                    }),
                            )
                            .when(!right.is_empty(), |row| {
                                row.child(div().flex_none().text_sm().child(right.clone()))
                            })
                    })
            })
            .collect()
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 每次渲染都重算命中并把行集重灌给库：行内容闭包让库判定"模型变了"，
        // `update_matches` 会拿当前查询对着新行重跑，`matched_count` 始终等于命中数。
        let query = self.state.read(cx).query(cx);
        let everywhere = self.project_search_enabled(cx);
        let (hits, search_state) = self.hits_with_state(&query, cx);
        let placeholder = if everywhere {
            "搜索操作、文件、符号、文本与设置"
        } else {
            "键入操作名称"
        };
        let empty_message = match search_state {
            Some(SearchState::Cancelled) => "搜索已取消",
            Some(SearchState::Empty | SearchState::Results) => "没有匹配的结果",
            None => "没有匹配的操作",
        };

        let this = cx.entity();
        Command::new(&self.state)
            .bordered(false)
            .filterable(false)
            .placeholder(placeholder)
            .empty(move |_, _, _| div().px_3().py_4().text_sm().child(empty_message))
            .on_query(move |_, _, cx| {
                this.update(cx, |_, cx| cx.notify());
            })
            .on_confirm({
                let this = cx.entity();
                move |index, window, cx| {
                    let Some(hit) = this.read(cx).hit_at(index.row, cx) else {
                        return;
                    };
                    // R1 的顺序是硬的：先关窗（焦点还给触发点），再 defer 派发——
                    // 对话框还开着就派发，动作会落回浮层内部的焦点树。
                    window.close_dialog(cx);
                    window.defer(cx, move |window, cx| Self::activate_hit(hit, window, cx));
                }
            })
            .items(Self::rows(&query, &hits))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;
    use gpui_kit::base::IndexPath;
    use gpui_kit::test::TestWindowExt;

    /// 全量装配 + 开一扇只渲染 `Palette` 的测试窗。生产入口是 `Workspace`，这些契约只要
    /// "面板在一扇真窗里画过一帧"。
    fn open_palette(
        cx: &mut TestAppContext,
    ) -> (Entity<Palette>, &mut gpui_kit::VisualTestContext) {
        cx.update(crate::app::init);
        cx.add_window_view(Palette::new)
    }

    #[gpui_kit::test]
    fn empty_query_lists_every_candidate_with_the_first_hit_on_top(cx: &mut TestAppContext) {
        // 空查询下每条候选至少进"前缀"档（`search::rank` 对空模式恒 >=2），故面板起步就是
        // 全量：29 条的逐条计数见 search.rs 的
        // `candidates_flatten_the_action_search_tree_with_first_wins_dedup`（12·1 钉死）。
        // 首行标题逐字取自 `src/plugins/vcs_github.rs:22` 的 `title`；九条 Activate* 全是
        // Live（weight 0 档排在最前），其标题首字按码点 拉(U+62C9) 最小——提(U+63D0)、
        // 构(U+6784)、目(U+76EE)、终(U+7EC8)、结(U+7ED3)、通(U+901A)、问(U+95EE)、项(U+9879)
        // 都在它后面，所以"拉取请求"排第一。
        let (palette, cx) = open_palette(cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            let state = palette.read(cx).state.clone();
            assert_eq!(
                state.read(cx).matched_count(),
                crate::action::search::LIMIT,
                "空查询命中全部候选但面板上限 {} 条",
                crate::action::search::LIMIT
            );
            let first = window.find(IndexPath::new(0).section(0));
            // P8.4：Live 占位工具窗「Python 控制台」以拉丁字母 P 开头，码点小于中文标题，排最前。
            assert_eq!(first.label(), Some("Python 控制台"));
            // None 即未禁用：kit 的快照取的是 accesskit 的 Disabled 位
            // （`test_support.rs:534` 的 `is_disabled().then_some(true)`），不禁用就不写位。
            assert_eq!(first.disabled(), None, "Live 候选整行可点");
        });
    }

    #[gpui_kit::test]
    fn a_stub_candidate_comes_in_disabled(cx: &mut TestAppContext) {
        // "退出"只命中 Exit 一条（其余候选的标题与组名都不含这两字）。期望串逐字取自
        // `src/action/catalog.rs` 的 `("Exit", "退出(X)", MENU_SEARCH)`；Stub 行整行禁用。
        let (palette, cx) = open_palette(cx);
        cx.update(|window, cx| {
            let state = palette.read(cx).state.clone();
            state.update(cx, |state, cx| state.set_query("退出", window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let state = palette.read(cx).state.clone();
            assert_eq!(state.read(cx).matched_count(), 1);
            let first = window.find(IndexPath::new(0).section(0));
            assert_eq!(first.label(), Some("退出(X)"));
            assert_eq!(first.disabled(), Some(true), "Stub 候选整行禁用");
        });
    }

    #[gpui_kit::test]
    fn action_for_hands_out_live_actions_only(cx: &mut TestAppContext) {
        // Kind 契约在面板这侧的读法：Live 发真动作、Stub 发不出，不拿 `Unimplemented`
        // 顶替——那会把"按了没反应"伪装成"执行了一个占位动作"。
        let (palette, cx) = open_palette(cx);
        cx.update(|_, cx| {
            let live = palette
                .read(cx)
                .action_for(&ActionId::new("ActivateTerminalToolWindow"), cx);
            assert!(live.is_some(), "Activate* 是 Live，给得出动作");
            let open = palette.read(cx).action_for(&ActionId::new("OpenFile"), cx);
            assert!(open.is_some(), "OpenFile P2 起是 Live，发 OpenFolderAction");
            let stub = palette.read(cx).action_for(&ActionId::new("Exit"), cx);
            assert!(stub.is_none(), "Stub 不发 Unimplemented");
            let absent = palette
                .read(cx)
                .action_for(&ActionId::new("NoSuchAction"), cx);
            assert!(absent.is_none(), "没登记的 id 更发不出");
        });
    }

    #[gpui_kit::test]
    fn a_query_change_rerenders_the_rows(cx: &mut TestAppContext) {
        // 查询只该改行集："终端"恰好命中一条——`src/plugins/terminal.rs:18` 的 title 逐字
        // 就叫"终端"，其余 28 条的标题与组名都不含该串；"/" 是命令前缀（裁定 R3），
        // 内核直接交空集。
        let (palette, cx) = open_palette(cx);
        cx.update(|window, cx| {
            let state = palette.read(cx).state.clone();
            state.update(cx, |state, cx| state.set_query("终端", window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let state = palette.read(cx).state.clone();
            assert_eq!(state.read(cx).matched_count(), 1);
            let first = window.find(IndexPath::new(0).section(0));
            assert_eq!(first.label(), Some("终端"));
            // None 即未禁用（kit 快照只记 accesskit 的 Disabled 位，见上一条测试）。
            assert_eq!(first.disabled(), None);
        });
        cx.update(|window, cx| {
            let state = palette.read(cx).state.clone();
            state.update(cx, |state, cx| state.set_query("/", window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let state = palette.read(cx).state.clone();
            assert_eq!(state.read(cx).matched_count(), 0, "R3：/ 前缀交空集");
        });
    }

    fn temp_project(tag: &str) -> std::path::PathBuf {
        let base = std::env::temp_dir().join(format!(
            "keyide-palette-everywhere-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建工程目录");
        std::fs::write(
            root.join("src/main.rs"),
            "fn main() {\n    let secret_word = 1;\n    println!(\"{}\", secret_word);\n}\n",
        )
        .expect("写 main.rs");
        std::fs::write(root.join("README.md"), "project notes\n").expect("写 README");
        base
    }

    #[gpui_kit::test]
    fn folder_palette_aggregates_contributors_and_opens_text_symbol_file_and_settings(
        cx: &mut TestAppContext,
    ) {
        let base = temp_project("activate");
        let root = base.join("project");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let canonical_root = project.root().expect("工程根").to_path_buf();
        let main_path = canonical_root.join("src/main.rs");
        let (palette, cx) = cx.add_window_view(Palette::new);

        // 文本命中 → OpenFile(line) 打开文件并跳到命中行。
        cx.update(|window, cx| {
            let state = palette.read(cx).state.clone();
            state.update(cx, |state, cx| state.set_query("secret_word", window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let state = palette.read(cx).state.clone();
            let hits = palette.read(cx).hits("secret_word", cx);
            assert!(!hits.is_empty(), "全文搜索应命中 secret_word");
            assert_eq!(
                state.read(cx).matched_count(),
                hits.len(),
                "面板行数等于统一搜索结果数"
            );
            let text_hit = hits
                .into_iter()
                .find(|hit| {
                    matches!(
                        &hit.action,
                        PaletteAction::Search(SearchAction::OpenFile { line: Some(_), .. })
                    )
                })
                .expect("文本结果带行号动作");
            Palette::activate_hit(text_hit, window, cx);
        });
        cx.run_until_parked();
        let editor = cx.update(|_, cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        cx.read(|cx| {
            let session = editor.read(cx);
            let tab = session.active_tab().expect("文本结果应打开标签");
            assert_eq!(tab.path(), main_path.as_path());
            let expected_line_start = std::fs::read_to_string(&main_path)
                .expect("读 main.rs")
                .find("    let secret_word")
                .expect("第二行起点");
            assert_eq!(
                tab.editor().read(cx).selected_range().start,
                expected_line_start,
                "文本结果应把光标定位到命中行起点"
            );
        });

        // 符号命中 → OpenFile(range) 选中符号名。
        cx.update(|window, cx| {
            let hits = palette.read(cx).hits("main", cx);
            assert!(
                hits.iter().any(|hit| matches!(
                    &hit.action,
                    PaletteAction::Search(SearchAction::OpenFile { range: Some(_), .. })
                )),
                "符号类别应返回带选区的打开文件动作"
            );
            assert!(
                hits.iter().any(|hit| matches!(
                    &hit.action,
                    PaletteAction::Search(SearchAction::OpenFile {
                        line: None,
                        range: None,
                        ..
                    })
                )),
                "文件类别应返回打开文件动作"
            );
            let symbol_hit = hits
                .into_iter()
                .find(|hit| {
                    matches!(
                        &hit.action,
                        PaletteAction::Search(SearchAction::OpenFile { range: Some(_), .. })
                    )
                })
                .expect("符号命中");
            Palette::activate_hit(symbol_hit, window, cx);
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let session = editor.read(cx);
            let tab = session.active_tab().expect("符号标签");
            assert_eq!(tab.path(), main_path.as_path());
            let text = tab.text();
            let selected = tab.editor().read(cx).selected_range();
            assert_eq!(&text[selected.clone()], "main", "符号结果选中符号名");
        });

        // 文件命中 → 打开另一文件。
        cx.update(|window, cx| {
            let hits = palette.read(cx).hits("README", cx);
            let file_hit = hits
                .into_iter()
                .find(|hit| {
                    matches!(
                        &hit.action,
                        PaletteAction::Search(SearchAction::OpenFile {
                            line: None,
                            range: None,
                            ..
                        })
                    )
                })
                .expect("文件命中");
            Palette::activate_hit(file_hit, window, cx);
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let session = editor.read(cx);
            assert_eq!(
                session.active_tab().expect("文件标签").path(),
                canonical_root.join("README.md")
            );
        });

        // 设置命中 → 打开设置窗口并定位到「终端」页面。
        cx.update(|window, cx| {
            let hits = palette.read(cx).hits("终端", cx);
            let settings_hit = hits
                .into_iter()
                .find(|hit| {
                    matches!(
                        &hit.action,
                        PaletteAction::Search(SearchAction::OpenSettings { .. })
                    )
                })
                .expect("设置类别命中终端页面");
            Palette::activate_hit(settings_hit, window, cx);
        });
        cx.run_until_parked();
        let mut settings_checked = false;
        for handle in cx.windows() {
            let _ = cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                if window.try_find("settings-window-title").is_some() {
                    settings_checked = true;
                    assert_eq!(window.find("settings-title").label(), Some("终端"));
                }
            });
        }
        assert!(settings_checked, "设置结果应打开设置窗口并选中页面");
        std::fs::remove_dir_all(&base).ok();
    }

    struct PaletteSearchPlugin;

    impl keyide_platform::plugin::Plugin for PaletteSearchPlugin {
        fn descriptor(&self) -> keyide_platform::plugin::PluginDescriptor {
            keyide_platform::plugin::PluginDescriptor::new(
                "test.palette-search",
                "Palette Search Plugin",
                "1.0",
            )
        }

        fn contribute(&self, host: &mut keyide_platform::plugin::PluginHost<'_>) {
            struct PluginContributor;
            impl keyide_platform::search::SearchEverywhereContributor for PluginContributor {
                fn descriptor(&self) -> keyide_platform::search::SearchContributorDescriptor {
                    keyide_platform::search::SearchContributorDescriptor::new(
                        "plugin-category",
                        "插件类别",
                    )
                }

                fn search(
                    &self,
                    request: &keyide_platform::search::SearchRequest<'_>,
                ) -> Vec<keyide_platform::search::SearchResult> {
                    if !request.query.to_lowercase().contains("frob") {
                        return Vec::new();
                    }
                    vec![
                        keyide_platform::search::SearchResult::new("frob", "Frobnicate 插件项")
                            .highlighted_for(request.query),
                    ]
                }
            }
            keyide_platform::search::contribute(host, Box::new(PluginContributor));
        }
    }

    #[gpui_kit::test]
    fn folder_palette_shows_plugin_contributed_search_category(cx: &mut TestAppContext) {
        let base = temp_project("plugin-category");
        let root = base.join("project");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[&PaletteSearchPlugin])
                .expect("装入文件夹工程与插件");
        });
        cx.run_until_parked();
        let (palette, cx) = cx.add_window_view(Palette::new);
        cx.update(|window, cx| {
            window.render_frame(cx);
            let state = palette.read(cx).state.clone();
            state.update(cx, |state, cx| state.set_query("frob", window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let state = palette.read(cx).state.clone();
            assert_eq!(state.read(cx).matched_count(), 1);
            let first = window.find(IndexPath::new(0).section(0));
            assert_eq!(first.label(), Some("Frobnicate 插件项"));
            assert_eq!(first.disabled(), None);
        });
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn a_group_name_only_hit_keeps_every_row_visible(cx: &mut TestAppContext) {
        // 组名命中是 `.filterable(false)` 的钉子："窗口"不打中任何标题——九条 Activate* 的
        // 标题与其余 20 条候选的标题都不含该串，只打中组名"窗口(W)"（catalog.rs:238 的
        // WindowMenu 标题）。库的内置过滤按标题 contains 挑行（kit `state.rs:383-391` 的
        // `item_matches` → `matches_lowercase`，:416 开关缺省为 true），开着就会把九条整行
        // 滤掉、`matched_count` 掉到 0——删掉 palette.rs 的 `.filterable(false)` 本条即红。
        // 排序理由同首条测试：九条全在 degree 2 / weight 0 / mode Group 档，文本腿按码点
        // 拉(U+62C9) 最小，所以首行还是"拉取请求"。
        let (palette, cx) = open_palette(cx);
        cx.update(|window, cx| {
            let state = palette.read(cx).state.clone();
            state.update(cx, |state, cx| state.set_query("窗口", window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let state = palette.read(cx).state.clone();
            assert_eq!(state.read(cx).matched_count(), 16);
            let first = window.find(IndexPath::new(0).section(0));
            assert_eq!(first.label(), Some("Python 控制台"));
        });
    }
}
