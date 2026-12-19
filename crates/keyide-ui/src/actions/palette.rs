//! 搜索/命令面板宿主（F-4 起迁入 `keyide_ui::actions::palette`）：
//! 无文件夹工程沿用既有动作候选管线，打开真实文件夹后接入平台统一搜索模型。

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
use keyide_platform::application::{Application, Project};
use keyide_platform::language::{LineColumn, TextRange};
use keyide_platform::search::{SearchAction, SearchState};
use keyide_platform::tasks::CancelToken;

pub use super::builtin::GotoAction;
use super::kernel::{ActionId, ActionRegistry, Kind};
use super::{keymap, search};

#[derive(Clone)]
pub enum PaletteAction {
    Action(ActionId),
    Search(SearchAction),
}

#[derive(Clone)]
pub struct PaletteHit {
    pub title: SharedString,
    pub subtitle: SharedString,
    pub right: SharedString,
    pub shortcut: Option<SharedString>,
    pub enabled: bool,
    pub action: PaletteAction,
}

pub struct Palette {
    pub state: Entity<CommandState>,
    window: gpui_kit::AnyWindowHandle,
}

impl Palette {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let window_handle = window.window_handle();
        Self {
            state: cx.new(|cx| CommandState::new(window, cx)),
            window: window_handle,
        }
    }

    fn project(&self, cx: &App) -> Option<Project> {
        crate::host::host_window(cx, self.window)
            .map(|host| host.project())
            .or_else(|| crate::host::host_project(cx))
    }

    fn application(&self, cx: &App) -> Application {
        crate::host::host_window(cx, self.window)
            .map(|host| host.application())
            .or_else(|| crate::host::host_application(cx))
            .unwrap_or_else(|| Application::new(keyide_platform::paths::config_dir()))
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
                let palette = palette.clone();
                dialog.content(move |content, _, _| content.child(palette.clone()))
            }
        });
        let palette = this.clone();
        window.defer(cx, move |window, cx| {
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
        if query.starts_with(search::COMMAND_PREFIX) {
            return (Self::legacy_hits(query, cx), None);
        }
        let Some(host) = crate::host::action_host(cx) else {
            return (Self::legacy_hits(query, cx), None);
        };
        let cancel = CancelToken::new();
        let Some(response) = host.search_everywhere(
            cx,
            self.application(cx),
            project,
            query,
            search::LIMIT,
            &cancel,
        ) else {
            return (Self::legacy_hits(query, cx), None);
        };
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

    pub fn hits(&self, query: &str, cx: &App) -> Vec<PaletteHit> {
        self.hits_with_state(query, cx).0
    }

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

    pub fn action_for(&self, id: &ActionId, cx: &App) -> Option<Box<dyn Action>> {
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
                let range = range.or_else(|| {
                    line.map(|line| {
                        let position = LineColumn::new(line, column.unwrap_or(0));
                        TextRange::new(position, position)
                    })
                });
                let result = crate::host::action_host(cx).map_or_else(
                    || Err("动作宿主未装配".to_string()),
                    |host| host.open_file_at(window, cx, &path, range),
                );
                if let Err(error) = result
                    && let Some(host) = crate::host::action_host(cx)
                {
                    host.notify_warning(
                        window,
                        cx,
                        &format!("无法打开文件 {}：{error}", path.display()),
                    );
                }
            }
            SearchAction::OpenSettings { page, query } => {
                if let Some(host) = crate::host::action_host(cx) {
                    host.open_settings(window, cx, page.as_deref(), query.as_deref());
                }
            }
        }
    }

    pub fn activate_hit(hit: PaletteHit, window: &mut Window, cx: &mut App) {
        match hit.action {
            PaletteAction::Action(id) => Self::dispatch_action(&id, window, cx),
            PaletteAction::Search(action) => Self::activate_search_action(action, window, cx),
        }
    }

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
                    window.close_dialog(cx);
                    window.defer(cx, move |window, cx| Self::activate_hit(hit, window, cx));
                }
            })
            .items(Self::rows(&query, &hits))
    }
}
