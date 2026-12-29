//! IDEA-style Search Everywhere popup: tabs, recent files on empty query,
//! `/` command mode, per-tab contributor filtering and non-project toggle.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::base::{A11yDisabledExt as _, IndexPath, h_flex, v_flex};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Action, AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, Entity, Image,
    ImageFormat, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, ReadGlobal as _, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    img, px, rgb,
};
use keyide_platform::application::{Application, Project};
use keyide_platform::language::{LineColumn, TextRange};
use keyide_platform::search::{SearchAction, SearchResult, SearchState, is_class_symbol_kind};
use keyide_platform::tasks::CancelToken;

pub use super::builtin::{GotoAction, SearchEverywhereAction};
use super::kernel::{ActionId, ActionRegistry, Kind};
use super::{keymap, search};

pub const SEARCH_EVERYWHERE_ID: &str = "search-everywhere";
pub const SEARCH_EVERYWHERE_TAB_PREFIX: &str = "search-everywhere-tab";
pub const SEARCH_EVERYWHERE_INCLUDE_NON_PROJECT_ID: &str = "search-everywhere-include-non-project";
pub const SEARCH_EVERYWHERE_FILTER_ID: &str = "search-everywhere-filter";
pub const SEARCH_EVERYWHERE_VIEW_OPTIONS_ID: &str = "search-everywhere-view-options";
pub const SEARCH_EVERYWHERE_SELECTION_ID: &str = "search-everywhere-selection";
pub const SEARCH_EVERYWHERE_OPEN_RIGHT_ID: &str = "search-everywhere-open-right-split";
pub const SEARCH_EVERYWHERE_OPEN_RIGHT_HEADER_ID: &str =
    "search-everywhere-open-right-split-header";

// IDEA New UI (dark) Search Everywhere pixel metrics measured from the reference at 1x.
const POPUP_WIDTH: f32 = 698.;
const INNER_WIDTH: f32 = 696.;
const INNER_HEIGHT: f32 = 598.;
const HEADER_HEIGHT: f32 = 42.;
const HEADER_PL: f32 = 6.;
const HEADER_PR: f32 = 20.;
const SEARCH_TOP_GAP: f32 = 5.;
const SEARCH_HEIGHT: f32 = 33.;
const SEARCH_ML: f32 = 5.;
const SEARCH_MR: f32 = 5.;
const LIST_PT: f32 = 9.;
const LIST_PX: f32 = 6.;
const ROW_HEIGHT: f32 = 24.;
const FOOTER_HEIGHT: f32 = 28.;

const COLOR_POPUP_BG: u32 = 0x26282C;
const COLOR_POPUP_BORDER: u32 = 0x33353B;
const COLOR_TEXT: u32 = 0xD1D3D9;
const COLOR_MUTED: u32 = 0x73767C;
const COLOR_LINK: u32 = 0x71A1FE;
const COLOR_FOCUS: u32 = 0x3871E1;
const COLOR_SELECTED_ROW: u32 = 0x2A4371;
const COLOR_SELECTED_TAB: u32 = 0x233558;
const COLOR_ICON: u32 = 0xC3C5CB;
const COLOR_ICON_BLUE: u32 = 0x548AF7;
const COLOR_ROW_HOVER: u32 = 0x2F3136;

const SEARCH_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="5.5" cy="6.5" r="4.4" fill="none" stroke="#C3C5CB" stroke-width="1.2"/><path d="M8.8 9.8L11.8 12.8" stroke="#C3C5CB" stroke-width="1.4" stroke-linecap="round"/><path d="M11 6.5h4.6L13.3 9.1Z" fill="#C3C5CB"/></svg>"##;
const CHECK_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path d="M2.2 6.2L4.9 8.9L9.8 3.4" fill="none" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const HEADER_PANEL_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="11" height="11" rx="1.5" fill="none" stroke="#C3C5CB" stroke-width="1"/><path d="M2.5 6.5h11" stroke="#C3C5CB" stroke-width="1"/><rect x="5" y="8" width="6" height="4" fill="#73767C"/></svg>"##;
const HEADER_FILTER_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M2.5 2.5H13.5L9 7V12.6C9 13.3 8.2 13.6 7.6 13.2L6.4 12.4C5.8 12 5.5 11.3 5.5 10.6V7Z" fill="none" stroke="#C3C5CB" stroke-width="1.1" stroke-linejoin="round"/></svg>"##;
const HEADER_OPEN_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="11" height="11" rx="1.5" fill="none" stroke="#C3C5CB" stroke-width="1"/><path d="M9.8 6.2L6.2 9.8M6.2 7V9.8H9" fill="none" stroke="#C3C5CB" stroke-width="1.2" stroke-linecap="square"/></svg>"##;
const FILE_TEXT_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2" y="3" width="12" height="1" fill="#C3C5CB"/><rect x="2" y="6" width="8" height="1" fill="#C3C5CB"/><rect x="2" y="9" width="12" height="1" fill="#C3C5CB"/><rect x="2" y="12" width="8" height="1" fill="#C3C5CB"/></svg>"##;
const FILE_TOML_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="11" height="11" rx="2" fill="#25324D" stroke="#548AF7" stroke-width="1"/><path d="M5 4.5h6M8 4.5v7" stroke="#548AF7" stroke-width="1.5"/></svg>"##;
const FILE_MARKDOWN_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M0.8 11.6V4.4h2.2l2.1 4 2.1-4h2.2v7.2H7.3V7.2L5.1 10.8 2.9 7.2v4.4Z" fill="#548AF7"/><rect x="11.7" y="4" width="1.5" height="5.2" fill="#548AF7"/><path d="M9.4 8.6h6L12.4 11.8Z" fill="#548AF7"/></svg>"##;
const ACTION_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="11" height="11" rx="2" fill="none" stroke="#C3C5CB" stroke-width="1.1"/><path d="M5.1 5.4L8 8L5.1 10.6M8.6 10.8h2.6" fill="none" stroke="#C3C5CB" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const SYMBOL_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M6.3 3.2H4.8A1.8 1.8 0 0 0 3 5v6a1.8 1.8 0 0 0 1.8 1.8h1.5M9.7 3.2h1.5A1.8 1.8 0 0 1 13 5v6a1.8 1.8 0 0 1-1.8 1.8H9.7" fill="none" stroke="#548AF7" stroke-width="1.2" stroke-linecap="round"/><path d="M8 5.4v5.2" stroke="#C3C5CB" stroke-width="1.1"/></svg>"##;
const CLASS_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="11" height="11" rx="2" fill="none" stroke="#548AF7" stroke-width="1.2"/><path d="M9.6 6.2a2.6 2.6 0 1 0 0 3.6" fill="none" stroke="#C3C5CB" stroke-width="1.2" stroke-linecap="round"/></svg>"##;
const SETTING_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><circle cx="8" cy="8" r="2.2" fill="none" stroke="#C3C5CB" stroke-width="1.1"/><path d="M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6l1.4 1.4M11 11l1.4 1.4M12.4 3.6L11 5M5 11l-1.4 1.4" stroke="#C3C5CB" stroke-width="1.1" stroke-linecap="round"/></svg>"##;
const MODULE_ICON_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="M1.5 2.5h8l3 3v8h-11Z" fill="#43454A" stroke="#C3C5CB" stroke-width="1"/><path d="M9.5 2.5v3h3" fill="none" stroke="#C3C5CB" stroke-width="1"/><rect x="9" y="8.5" width="6" height="6" rx="1.2" fill="none" stroke="#548AF7" stroke-width="1.3"/></svg>"##;

/// IDEA Search Everywhere tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchEverywhereTab {
    #[default]
    All,
    Classes,
    Files,
    Symbols,
    Actions,
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq, gpui_kit::Action)]
#[action(namespace = action, no_json)]
pub struct SearchInTab(pub SearchEverywhereTab);

impl SearchEverywhereTab {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Classes,
        Self::Files,
        Self::Symbols,
        Self::Actions,
        Self::Text,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Classes => "Classes",
            Self::Files => "Files",
            Self::Symbols => "Symbols",
            Self::Actions => "Actions",
            Self::Text => "Text",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Classes => "classes",
            Self::Files => "files",
            Self::Symbols => "symbols",
            Self::Actions => "actions",
            Self::Text => "text",
        }
    }

    fn query_tab(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            other => Some(other.id()),
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::All | Self::Actions => "Type / to see commands",
            Self::Classes => "Search classes",
            Self::Files => "Search files",
            Self::Symbols => "Search symbols",
            Self::Text => "Search text",
        }
    }

    fn accepts_group(self, group: &str) -> bool {
        match self {
            Self::All => group != "actions",
            Self::Classes => group == "symbols",
            Self::Files => group == "files",
            Self::Symbols => group == "symbols",
            Self::Actions => group == "actions" || group == "settings",
            Self::Text => group == "text",
        }
    }

    fn next(self, backwards: bool) -> Self {
        let index = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        let len = Self::ALL.len();
        let next = if backwards {
            (index + len - 1) % len
        } else {
            (index + 1) % len
        };
        Self::ALL[next]
    }
}

#[derive(Clone, Debug)]
pub enum PaletteAction {
    Action(ActionId),
    Search(SearchAction),
}

/// The row glyph before the title. Kept separate from contributor ids so plugins
/// and custom categories get a sensible generic icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteHitKind {
    Action,
    File,
    Class,
    Symbol,
    Text,
    Setting,
    Custom,
}

#[derive(Clone, Debug)]
pub struct PaletteHit {
    pub title: SharedString,
    pub subtitle: SharedString,
    pub right: SharedString,
    pub shortcut: Option<SharedString>,
    pub enabled: bool,
    pub kind: PaletteHitKind,
    pub action: PaletteAction,
}

pub struct Palette {
    query: Entity<InputState>,
    _query_subscription: Subscription,
    window: gpui_kit::AnyWindowHandle,
    tab: SearchEverywhereTab,
    include_non_project: bool,
    hide_disabled: bool,
    selected: usize,
    scroll: ScrollHandle,
}

impl Palette {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let window_handle = window.window_handle();
        let query = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe_in(
            &query,
            window,
            |this: &mut Palette, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.selected = 0;
                    this.scroll.scroll_to_item(0);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.activate_index(this.selected, window, cx);
                }
                _ => {}
            },
        );
        Self {
            query,
            _query_subscription: subscription,
            window: window_handle,
            tab: SearchEverywhereTab::All,
            include_non_project: false,
            hide_disabled: false,
            selected: 0,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn tab(&self) -> SearchEverywhereTab {
        self.tab
    }

    pub fn include_non_project(&self) -> bool {
        self.include_non_project
    }

    pub fn query(&self, cx: &App) -> String {
        self.query.read(cx).value().to_string()
    }

    pub fn set_query(
        &mut self,
        query: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query: SharedString = query.into();
        self.query
            .update(cx, |input, cx| input.set_value(query, window, cx));
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    pub fn matched_count(&self, cx: &App) -> usize {
        let query = self.query(cx);
        self.hits(&query, cx).len()
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |input, cx| input.focus(window, cx));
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

    /// Default entry: All tab, empty query. Used by double Shift and the title-bar search button.
    pub fn open(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        Self::open_in_tab(this, SearchEverywhereTab::All, window, cx);
    }

    /// Open directly on a tab (Find Action / Ctrl+Shift+A opens Actions).
    pub fn open_in_tab(
        this: &Entity<Self>,
        tab: SearchEverywhereTab,
        window: &mut Window,
        cx: &mut App,
    ) {
        this.update(cx, |this, cx| {
            this.tab = tab;
            this.include_non_project = false;
            this.hide_disabled = false;
            this.selected = 0;
            this.query
                .update(cx, |query, cx| query.set_value("", window, cx));
            this.scroll.scroll_to_item(0);
            cx.notify();
        });
        let palette = this.clone();
        window.open_dialog(cx, {
            move |dialog, _, _| {
                let palette = palette.clone();
                let shadow_color = gpui_kit::Hsla::from(rgb(0x000000));
                dialog
                    .width(px(POPUP_WIDTH))
                    .centered()
                    .close_button(false)
                    .overlay(false)
                    .p_0()
                    .bg(rgb(COLOR_POPUP_BG))
                    .border_color(rgb(COLOR_POPUP_BORDER))
                    .rounded(px(8.))
                    .shadow(vec![
                        gpui_kit::BoxShadow::new(px(0.), px(4.), shadow_color.opacity(0.24))
                            .blur_radius(px(14.)),
                        gpui_kit::BoxShadow::new(px(0.), px(1.), shadow_color.opacity(0.3))
                            .blur_radius(px(3.)),
                    ])
                    .content(move |content, _, _| content.child(palette.clone()))
            }
        });
        let palette = this.clone();
        window.defer(cx, move |window, cx| {
            palette.update(cx, |palette, cx| palette.focus(window, cx));
        });
    }

    fn project_search_enabled(&self, cx: &App) -> bool {
        self.project(cx)
            .is_some_and(|project| project.root().is_some())
    }

    fn refocus_input(&self, window: &mut Window, cx: &mut App) {
        let query = self.query.clone();
        query.update(cx, |input, cx| input.focus(window, cx));
    }

    fn set_tab(&mut self, tab: SearchEverywhereTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        self.refocus_input(window, cx);
        cx.notify();
    }

    fn cycle_tab(&mut self, backwards: bool, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.tab.next(backwards);
        self.set_tab(next, window, cx);
    }

    fn toggle_include_non_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.include_non_project = !self.include_non_project;
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        self.refocus_input(window, cx);
        cx.notify();
    }

    fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_disabled = !self.hide_disabled;
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        self.refocus_input(window, cx);
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(host) = crate::host::action_host(cx) {
            host.open_settings(window, cx, None, None);
        }
        window.close_dialog(cx);
    }

    fn recent_files(&self, cx: &App) -> Vec<PathBuf> {
        crate::runtime::workspace::runtime_for_handle(self.window, cx)
            .map(|runtime| {
                runtime
                    .read(cx)
                    .session
                    .editor()
                    .read(cx)
                    .recent_files()
                    .to_vec()
            })
            .unwrap_or_default()
    }

    fn project_name(project: &Project) -> SharedString {
        project
            .root()
            .and_then(|root| root.file_name())
            .map(|name| SharedString::from(name.to_string_lossy().into_owned()))
            .unwrap_or_else(|| SharedString::from("project"))
    }

    fn location_for_path(root: Option<&Path>, path: &Path) -> String {
        let relative = root
            .and_then(|root| path.strip_prefix(root).ok())
            .unwrap_or(path);
        let parent = relative
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(|parent| parent.to_string_lossy().replace('/', "\\"));
        parent.unwrap_or_else(|| ".".to_owned())
    }

    fn location_from_file_subtitle(title: &str, subtitle: &str) -> String {
        let trimmed = subtitle.trim_end_matches('/');
        if trimmed.is_empty() || trimmed == title {
            return ".".to_owned();
        }
        if let Some(parent) = trimmed.strip_suffix(&format!("/{title}")) {
            return if parent.is_empty() {
                ".".to_owned()
            } else {
                parent.replace('/', "\\")
            };
        }
        if let Some(parent) = trimmed.strip_suffix(&format!("\\{title}")) {
            return if parent.is_empty() {
                ".".to_owned()
            } else {
                parent.to_owned()
            };
        }
        trimmed.replace('/', "\\")
    }

    fn recent_file_hits(
        &self,
        project: Option<&Project>,
        query: &str,
        cx: &App,
    ) -> Vec<PaletteHit> {
        let root = project.and_then(Project::root);
        let project_name = project.map(Self::project_name).unwrap_or_default();
        let query = query.trim().to_lowercase();
        let mut seen = std::collections::HashSet::new();
        let mut hits = Vec::new();
        for path in self.recent_files(cx) {
            if !seen.insert(path.clone()) {
                continue;
            }
            if !self.include_non_project && root.is_some_and(|root| !path.starts_with(root)) {
                continue;
            }
            let title = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            if !query.is_empty() && !title.to_lowercase().contains(&query) {
                continue;
            }
            let subtitle = Self::location_for_path(root, &path);
            hits.push(PaletteHit {
                title: title.into(),
                subtitle: subtitle.into(),
                right: project_name.clone(),
                shortcut: None,
                enabled: true,
                kind: PaletteHitKind::File,
                action: PaletteAction::Search(SearchAction::OpenFile {
                    path,
                    line: None,
                    column: None,
                    range: None,
                }),
            });
            if hits.len() >= search::LIMIT {
                break;
            }
        }
        hits
    }

    fn legacy_hits(query: &str, cx: &App) -> Vec<PaletteHit> {
        let effective = query.strip_prefix(search::COMMAND_PREFIX).unwrap_or(query);
        let candidates = search::candidates(cx);
        search::search(effective, &candidates)
            .into_iter()
            .map(|candidate| PaletteHit {
                title: candidate.title.clone(),
                subtitle: SharedString::default(),
                right: candidate.group.clone(),
                shortcut: keymap::shortcut_text_in(cx, candidate.id.as_str()),
                enabled: candidate.enabled,
                kind: PaletteHitKind::Action,
                action: PaletteAction::Action(candidate.id.clone()),
            })
            .collect()
    }

    fn action_legacy_hits(&self, query: &str, cx: &App) -> Vec<PaletteHit> {
        let effective = query.strip_prefix(search::COMMAND_PREFIX).unwrap_or(query);
        Self::legacy_hits(effective, cx)
    }

    fn map_result(
        project: &Project,
        group_id: &str,
        group_title: &str,
        result: &SearchResult,
        cx: &App,
    ) -> Option<PaletteHit> {
        let (kind, subtitle, right) = match group_id {
            "files" => (
                PaletteHitKind::File,
                Self::location_from_file_subtitle(&result.title, &result.subtitle),
                Self::project_name(project).to_string(),
            ),
            "symbols" => {
                let kind = if result.symbol_kind.is_some_and(is_class_symbol_kind) {
                    PaletteHitKind::Class
                } else {
                    PaletteHitKind::Symbol
                };
                (
                    kind,
                    result.subtitle.replace('/', "\\"),
                    Self::project_name(project).to_string(),
                )
            }
            "text" => (
                PaletteHitKind::Text,
                result.subtitle.replace('/', "\\"),
                Self::project_name(project).to_string(),
            ),
            "actions" => (
                PaletteHitKind::Action,
                result.subtitle.clone(),
                group_title.to_owned(),
            ),
            "settings" => (
                PaletteHitKind::Setting,
                result.subtitle.clone(),
                group_title.to_owned(),
            ),
            _ => (
                PaletteHitKind::Custom,
                result.subtitle.clone(),
                group_title.to_owned(),
            ),
        };
        let shortcut = match &result.action {
            SearchAction::Command(id) => keymap::shortcut_text_in(cx, id),
            _ => None,
        };
        Some(PaletteHit {
            title: result.title.clone().into(),
            subtitle: subtitle.into(),
            right: right.into(),
            shortcut,
            enabled: result.enabled,
            kind,
            action: PaletteAction::Search(result.action.clone()),
        })
    }

    fn hits_with_state(&self, query: &str, cx: &App) -> (Vec<PaletteHit>, Option<SearchState>) {
        let (mut hits, state) = self.compute_hits_with_state(query, cx);
        if self.hide_disabled {
            hits.retain(|hit| hit.enabled);
            if hits.is_empty() && state == Some(SearchState::Results) {
                return (hits, Some(SearchState::Empty));
            }
        }
        (hits, state)
    }

    fn fallback_hits(
        &self,
        project: Option<&Project>,
        query: &str,
        cx: &App,
    ) -> (Vec<PaletteHit>, Option<SearchState>) {
        match self.tab {
            SearchEverywhereTab::All | SearchEverywhereTab::Actions => {
                (Self::legacy_hits(query, cx), None)
            }
            SearchEverywhereTab::Files => {
                let hits = self.recent_file_hits(project, query, cx);
                let state = if hits.is_empty() {
                    SearchState::Empty
                } else {
                    SearchState::Results
                };
                (hits, Some(state))
            }
            _ => (Vec::new(), Some(SearchState::Empty)),
        }
    }

    fn compute_hits_with_state(
        &self,
        query: &str,
        cx: &App,
    ) -> (Vec<PaletteHit>, Option<SearchState>) {
        let Some(project) = self.project(cx).filter(|project| project.root().is_some()) else {
            return self.fallback_hits(None, query, cx);
        };

        let command_query = query
            .strip_prefix(search::COMMAND_PREFIX)
            .map(str::trim_start);
        let command_mode = command_query.is_some()
            && matches!(
                self.tab,
                SearchEverywhereTab::All | SearchEverywhereTab::Actions
            );

        if command_mode {
            let hits = self.action_legacy_hits(query, cx);
            let state = if hits.is_empty() {
                SearchState::Empty
            } else {
                SearchState::Results
            };
            return (hits, Some(state));
        }

        if query.trim().is_empty() {
            let hits = match self.tab {
                SearchEverywhereTab::All | SearchEverywhereTab::Files => {
                    self.recent_file_hits(Some(&project), "", cx)
                }
                SearchEverywhereTab::Actions => self.action_legacy_hits("", cx),
                _ => Vec::new(),
            };
            let state = if hits.is_empty() {
                SearchState::Empty
            } else {
                SearchState::Results
            };
            return (hits, Some(state));
        }

        if self.tab == SearchEverywhereTab::Actions {
            let hits = self.action_legacy_hits(query, cx);
            let state = if hits.is_empty() {
                SearchState::Empty
            } else {
                SearchState::Results
            };
            return (hits, Some(state));
        }

        let Some(host) = crate::host::action_host(cx) else {
            return self.fallback_hits(Some(&project), query, cx);
        };
        let cancel = CancelToken::new();
        let Some(response) = host.search_everywhere_in_tab(
            cx,
            self.application(cx),
            project.clone(),
            query,
            self.tab.query_tab(),
            self.include_non_project,
            search::LIMIT,
            &cancel,
        ) else {
            return self.fallback_hits(Some(&project), query, cx);
        };
        let search_state = response.state();
        let mut hits = Vec::new();
        for (group, result) in response.results() {
            if !self.tab.accepts_group(&group.contributor_id) {
                continue;
            }
            if self.tab == SearchEverywhereTab::Classes
                && !result.symbol_kind.is_some_and(is_class_symbol_kind)
            {
                continue;
            }
            if let Some(hit) = Self::map_result(
                &project,
                &group.contributor_id,
                &group.contributor_title,
                result,
                cx,
            ) {
                hits.push(hit);
            }
        }
        let state = match search_state {
            SearchState::Cancelled => SearchState::Cancelled,
            _ if hits.is_empty() => SearchState::Empty,
            _ => SearchState::Results,
        };
        (hits, Some(state))
    }

    pub fn hits(&self, query: &str, cx: &App) -> Vec<PaletteHit> {
        self.hits_with_state(query, cx).0
    }

    fn hit_at(&self, row: usize, cx: &App) -> Option<PaletteHit> {
        let query = self.query(cx);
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

    fn on_popup_mouse_down_out(
        &mut self,
        _: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.close_dialog(cx);
    }

    fn on_popup_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        match key {
            "tab" if !event.keystroke.modifiers.control => {
                self.cycle_tab(event.keystroke.modifiers.shift, window, cx);
                cx.stop_propagation();
            }
            "down" => {
                self.move_selection(1, cx);
                cx.stop_propagation();
            }
            "up" => {
                self.move_selection(-1, cx);
                cx.stop_propagation();
            }
            "escape" => {
                window.close_dialog(cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().to_string();
        let hits = self.hits(&query, cx);
        if hits.is_empty() {
            return;
        }
        let len = hits.len();
        let mut index = self.selected.min(len - 1);
        for _ in 0..len {
            index = (index as isize + delta).rem_euclid(len as isize) as usize;
            if hits[index].enabled {
                break;
            }
        }
        self.selected = index;
        self.scroll.scroll_to_item(index);
        cx.notify();
    }

    fn activate_index(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.hit_at(index, cx) else {
            return;
        };
        if !hit.enabled {
            return;
        }
        window.close_dialog(cx);
        window.defer(cx, move |window, cx| Self::activate_hit(hit, window, cx));
    }
}

impl Render for Palette {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query_value = self.query.read(cx).value();
        let query = query_value.to_string();
        let everywhere = self.project_search_enabled(cx);
        let (hits, search_state) = self.hits_with_state(&query, cx);
        if hits.is_empty() {
            self.selected = 0;
        } else if self.selected >= hits.len() {
            self.selected = hits.len() - 1;
        }
        let selected = self.selected;
        let empty_message = match search_state {
            Some(SearchState::Cancelled) => "Search cancelled",
            Some(SearchState::Empty | SearchState::Results) => "No matching results",
            None => "No matching actions",
        };
        let placeholder = if everywhere
            || !matches!(
                self.tab,
                SearchEverywhereTab::All | SearchEverywhereTab::Actions
            ) {
            self.tab.placeholder()
        } else {
            "Type / to see commands"
        };

        let this = cx.entity();
        let mut tabs = h_flex().items_center().gap(px(6.));
        for entry in SearchEverywhereTab::ALL {
            let is_selected = entry == self.tab;
            let palette = this.clone();
            let pad = if entry == SearchEverywhereTab::All {
                px(12.5)
            } else {
                px(10.)
            };
            tabs = tabs.child(
                div()
                    .id(ElementId::Name(
                        format!("{SEARCH_EVERYWHERE_TAB_PREFIX}-{}", entry.id()).into(),
                    ))
                    .aria_label(entry.title())
                    .test_support()
                    .h(px(26.))
                    .px(pad)
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .text_color(rgb(COLOR_TEXT))
                    .when(is_selected, |this| this.bg(rgb(COLOR_SELECTED_TAB)))
                    .when(!is_selected, |this| {
                        this.hover(|style| style.bg(rgb(COLOR_ROW_HOVER)))
                    })
                    .cursor_pointer()
                    .on_click(move |_: &ClickEvent, window, cx| {
                        palette.update(cx, |palette, cx| {
                            palette.set_tab(entry, window, cx);
                            palette.refocus_input(window, cx);
                        });
                        cx.stop_propagation();
                    })
                    .child(entry.title()),
            );
        }

        let checkbox_palette = this.clone();
        let checkbox = h_flex()
            .id(SEARCH_EVERYWHERE_INCLUDE_NON_PROJECT_ID)
            .aria_label("Include non-project items")
            .test_support()
            .h(px(24.))
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(move |_: &ClickEvent, window, cx| {
                checkbox_palette.update(cx, |palette, cx| {
                    palette.toggle_include_non_project(window, cx);
                });
                cx.stop_propagation();
            })
            .child(
                div()
                    .size(px(16.))
                    .rounded(px(2.))
                    .border_1()
                    .border_color(rgb(COLOR_ICON))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(self.include_non_project, |this| {
                        this.bg(rgb(COLOR_ICON_BLUE))
                            .border_color(rgb(COLOR_ICON_BLUE))
                            .child(svg_icon(CHECK_ICON_SVG, px(12.)))
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(13.))
                    .text_color(rgb(COLOR_TEXT))
                    .child("Include non-project items"),
            );

        let options_button = icon_button(
            SEARCH_EVERYWHERE_VIEW_OPTIONS_ID,
            "Open settings",
            HEADER_PANEL_ICON_SVG,
            false,
            this.clone(),
            |palette, window, cx| palette.open_settings(window, cx),
        );
        let filter_button = icon_button(
            SEARCH_EVERYWHERE_FILTER_ID,
            "Filter results",
            HEADER_FILTER_ICON_SVG,
            self.hide_disabled,
            this.clone(),
            |palette, window, cx| palette.toggle_filter(window, cx),
        );
        let open_header_button = icon_button(
            SEARCH_EVERYWHERE_OPEN_RIGHT_HEADER_ID,
            "Open In Right Split",
            HEADER_OPEN_ICON_SVG,
            false,
            this.clone(),
            |palette, window, cx| {
                let index = palette.selected;
                palette.activate_index(index, window, cx);
            },
        );

        let header = h_flex()
            .w_full()
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .items_center()
            .justify_between()
            .pl(px(HEADER_PL))
            .pr(px(HEADER_PR))
            .child(tabs)
            .child(
                h_flex().items_center().gap(px(14.)).child(checkbox).child(
                    h_flex()
                        .items_center()
                        .gap(px(8.))
                        .child(options_button)
                        .child(filter_button)
                        .child(open_header_button),
                ),
            );

        let hint_query = self.query.clone();
        let placeholder: SharedString = placeholder.into();
        let query_input = Input::new(&self.query)
            .aria_label("Search Everywhere")
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .overflow_hidden()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(0.))
            .py(px(0.))
            .text_size(px(13.))
            .text_color(rgb(COLOR_TEXT));
        let search_field = div()
            .id("search-everywhere-input-field")
            .test_support()
            .relative()
            .flex_none()
            .ml(px(SEARCH_ML))
            .mr(px(SEARCH_MR))
            .mt(px(SEARCH_TOP_GAP))
            .h(px(SEARCH_HEIGHT))
            .flex()
            .items_center()
            .gap(px(7.))
            .pl(px(7.))
            .rounded(px(4.))
            .border_2()
            .border_color(rgb(COLOR_FOCUS))
            .child(svg_icon(SEARCH_ICON_SVG, px(16.)))
            .child(query_input)
            .when(query_value.is_empty(), |field| {
                field.child(
                    div()
                        .absolute()
                        .right(px(9.))
                        .top_0()
                        .bottom_0()
                        .pb(px(2.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .text_color(rgb(COLOR_MUTED))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            hint_query.update(cx, |input, cx| input.focus(window, cx));
                            cx.stop_propagation();
                        })
                        .child(placeholder),
                )
            });

        let mut rows = Vec::with_capacity(hits.len());
        for (index, hit) in hits.iter().enumerate() {
            let row_selected = index == selected && !hits.is_empty();
            let row_palette = this.clone();
            let enabled = hit.enabled;
            let row = h_flex()
                .id(IndexPath::new(index).section(0))
                .aria_label(hit.title.clone())
                .test_support()
                .w_full()
                .h(px(ROW_HEIGHT))
                .flex_none()
                .items_center()
                .gap(px(6.))
                .pl(px(8.))
                .pr(px(8.))
                .rounded(px(4.))
                .when(row_selected, |row| row.bg(rgb(COLOR_SELECTED_ROW)))
                .when(!row_selected, |row| {
                    row.hover(|style| style.bg(rgb(COLOR_ROW_HOVER)))
                })
                .when(enabled, |row| row.cursor_pointer())
                .on_click(move |_: &ClickEvent, window, cx| {
                    if enabled {
                        row_palette.update(cx, |palette, cx| {
                            palette.activate_index(index, window, cx);
                        });
                    }
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .size(px(16.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(svg_icon(hit_icon_svg(hit), px(16.))),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(6.))
                        .overflow_hidden()
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(13.))
                                .text_color(rgb(if enabled { COLOR_TEXT } else { COLOR_MUTED }))
                                .child(hit.title.clone()),
                        )
                        .when(!hit.subtitle.is_empty(), |line| {
                            line.child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(rgb(COLOR_MUTED))
                                    .child(hit.subtitle.clone()),
                            )
                        }),
                )
                .when_some(hit.shortcut.clone(), |row, shortcut| {
                    row.child(
                        div()
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(rgb(COLOR_MUTED))
                            .child(shortcut),
                    )
                })
                .child(
                    h_flex()
                        .flex_none()
                        .items_center()
                        .gap(px(7.))
                        .when(!hit.right.is_empty(), |group| {
                            group.child(
                                div()
                                    .flex_none()
                                    .text_size(px(13.))
                                    .text_color(rgb(COLOR_TEXT))
                                    .child(hit.right.clone()),
                            )
                        })
                        .child(
                            div()
                                .size(px(16.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(svg_icon(MODULE_ICON_SVG, px(16.))),
                        ),
                )
                .a11y_disabled(!enabled);
            rows.push(row.into_any_element());
        }

        let list = v_flex()
            .id("search-everywhere-results")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .pt(px(LIST_PT))
            .px(px(LIST_PX))
            .when(hits.is_empty(), |list| {
                list.child(
                    div()
                        .h(px(ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .px(px(4.))
                        .text_size(px(13.))
                        .text_color(rgb(COLOR_MUTED))
                        .child(empty_message),
                )
            })
            .children(rows);

        let selected_hit = hits.get(selected).cloned();
        let footer_title: SharedString = selected_hit
            .as_ref()
            .map(|hit| hit.title.clone())
            .unwrap_or_default();
        let footer_enabled = selected_hit.as_ref().is_some_and(|hit| hit.enabled);
        let footer_palette = this.clone();
        let footer = h_flex()
            .w_full()
            .h(px(FOOTER_HEIGHT))
            .flex_none()
            .items_center()
            .justify_between()
            .pl(px(10.))
            .pr(px(14.))
            .pb(px(2.))
            .child(
                div()
                    .id(SEARCH_EVERYWHERE_SELECTION_ID)
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(rgb(COLOR_MUTED))
                    .child(footer_title),
            )
            .child(
                div()
                    .id(SEARCH_EVERYWHERE_OPEN_RIGHT_ID)
                    .aria_label("Open In Right Split")
                    .test_support()
                    .flex_none()
                    .text_size(px(13.))
                    .pb(px(2.))
                    .text_color(rgb(if footer_enabled {
                        COLOR_LINK
                    } else {
                        COLOR_MUTED
                    }))
                    .when(footer_enabled, |this| this.cursor_pointer())
                    .on_click(move |_: &ClickEvent, window, cx| {
                        footer_palette.update(cx, |palette, cx| {
                            palette.activate_index(selected, window, cx);
                        });
                        cx.stop_propagation();
                    })
                    .child("Open In Right Split"),
            );

        div()
            .id(SEARCH_EVERYWHERE_ID)
            .aria_label("Search Everywhere")
            .test_support()
            .font_family("Segoe UI")
            .text_color(rgb(COLOR_TEXT))
            .w(px(INNER_WIDTH))
            .h(px(INNER_HEIGHT))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(Self::on_popup_mouse_down_out))
            .capture_key_down(cx.listener(Self::on_popup_key_down))
            .child(header)
            .child(search_field)
            .child(list)
            .child(footer)
    }
}

fn hit_icon_svg(hit: &PaletteHit) -> &'static [u8] {
    match hit.kind {
        PaletteHitKind::File => {
            let lower = hit.title.to_ascii_lowercase();
            if lower.ends_with(".toml") || lower.ends_with(".lock") {
                FILE_TOML_ICON_SVG
            } else if lower.ends_with(".md") {
                FILE_MARKDOWN_ICON_SVG
            } else {
                FILE_TEXT_ICON_SVG
            }
        }
        PaletteHitKind::Text => FILE_TEXT_ICON_SVG,
        PaletteHitKind::Action => ACTION_ICON_SVG,
        PaletteHitKind::Class => CLASS_ICON_SVG,
        PaletteHitKind::Symbol => SYMBOL_ICON_SVG,
        PaletteHitKind::Setting => SETTING_ICON_SVG,
        PaletteHitKind::Custom => FILE_TEXT_ICON_SVG,
    }
}

fn icon_button(
    id: &'static str,
    aria: &'static str,
    svg: &'static [u8],
    active: bool,
    palette: Entity<Palette>,
    on_click: fn(&mut Palette, &mut Window, &mut Context<Palette>),
) -> AnyElement {
    div()
        .id(id)
        .aria_label(aria)
        .test_support()
        .size(px(18.))
        .flex_none()
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(rgb(COLOR_ROW_HOVER)))
        .when(active, |this| this.bg(rgb(COLOR_SELECTED_TAB)))
        .child(svg_icon(svg, px(16.)))
        .on_click(move |_: &ClickEvent, window, cx| {
            palette.update(cx, |palette, cx| on_click(palette, window, cx));
            cx.stop_propagation();
        })
        .into_any_element()
}

fn svg_icon(svg: &'static [u8], size: Pixels) -> AnyElement {
    img(Arc::new(Image::from_bytes(ImageFormat::Svg, svg.to_vec())))
        .w(size)
        .h(size)
        .flex_none()
        .into_any_element()
}
