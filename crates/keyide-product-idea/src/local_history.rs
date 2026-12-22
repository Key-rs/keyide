//! 本地历史窗口（INF-P1.4c）：IDEA Local History 对话框风格的文件历史查看/还原/标签。
//!
//! 左侧为历史版本与标签时间线（30% 宽），右侧复用 Idea Islands 差异行样式展示
//! 「所选历史版本 ↔ 当前工作区」的并排差异；支持按内容/路径过滤、放置用户标签、
//! 确认后把文件还原到历史版本（保留打开文档同步与 VCS 刷新）。

use std::cell::RefCell;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use keyide_platform::application::Project;
use keyide_platform::dialogs::DialogService;
use keyide_platform::diff::{
    DiffCell, DiffContentRequest, DiffRequest, DiffResult, EMPTY_CONTENT_SOURCE, SideBySideRow,
    SideRowKind,
};
use keyide_platform::local_history::{
    HistoryChangeKind, HistoryLabel, HistoryLabelKind, HistoryRevision, LocalHistoryService,
};
use keyide_platform::tasks::CancelToken;
use keyide_platform::vfs::FileKind;
use keyide_ui::api::kit::component::input::{Input, InputEvent, InputState};
use keyide_ui::api::kit::component::{Icon, IconName, TitleBar};
use keyide_ui::api::kit::prelude::FluentBuilder as _;
use keyide_ui::api::kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, ClickEvent, Context, Entity,
    FocusHandle, Focusable, Global, HighlightStyle, Hsla, Image, ImageFormat,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _, StyledText,
    Subscription, Task, TaskExt as _, TestSupportExt as _, TitlebarOptions,
    UniformListScrollHandle, WeakEntity, Window, WindowBounds, WindowKind, WindowOptions, div, img,
    point, px, relative, size, uniform_list,
};

use keyide_ui::api::design::{
    ColorUtil, Editor, Settings, UiColor, Vcs, current_icon, current_ide_theme, current_mono_font,
};
use keyide_ui::api::dialogs::DialogOutcomeHandler;
use keyide_ui::api::panels::panel_host;

const WINDOW_WIDTH: f32 = 1000.;
const WINDOW_HEIGHT: f32 = 680.;
const DIFF_GUTTER_WIDTH: f32 = 56.;
const DIFF_FONT_SIZE: f32 = 13.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalHistoryScope {
    File(PathBuf),
    Project,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum RowKey {
    Revision(u64),
    Label(u64),
}

#[derive(Clone)]
pub enum TimelineRow {
    Revision(HistoryRevision),
    Label(HistoryLabel),
}

impl TimelineRow {
    fn key(&self) -> RowKey {
        match self {
            Self::Revision(revision) => RowKey::Revision(revision.id),
            Self::Label(label) => RowKey::Label(label.id),
        }
    }

    pub fn timestamp_ms(&self) -> u64 {
        match self {
            Self::Revision(revision) => revision.timestamp_ms,
            Self::Label(label) => label.timestamp_ms,
        }
    }
}

struct LocalDiffState {
    revision: HistoryRevision,
    result: DiffResult,
}

#[derive(Default)]
pub struct LocalHistoryWindowSlot(
    pub RefCell<Option<(AnyWindowHandle, WeakEntity<LocalHistoryView>)>>,
);

impl Global for LocalHistoryWindowSlot {}

/// VCS 刷新回调（宿主注入）。
pub type RefreshVcsFn = Rc<dyn Fn(&mut App)>;

/// 本地历史窗口宿主依赖（产品组合根注入）。
#[derive(Clone)]
pub struct LocalHistoryHost {
    pub project: Option<Project>,
    pub refresh_vcs: Option<RefreshVcsFn>,
    pub dialog_service: DialogService,
    pub outcome_handler: Option<DialogOutcomeHandler>,
}

pub struct LocalHistoryView {
    project: Option<Project>,
    refresh_vcs: Option<RefreshVcsFn>,
    service: Option<LocalHistoryService>,
    root: Option<PathBuf>,
    pub scope: LocalHistoryScope,
    pub rows: Vec<TimelineRow>,
    selected_key: Option<RowKey>,
    pub filter: Entity<InputState>,
    pub label_input: Entity<InputState>,
    label_prompt: bool,
    diff: Option<LocalDiffState>,
    diff_error: Option<String>,
    diff_scroll_handle: UniformListScrollHandle,
    message: Option<String>,
    message_is_error: bool,
    focus_handle: FocusHandle,
    /// 通用对话框宿主：本地历史窗口自身弹确认框时响应到本窗口。
    dialog_runtime: Entity<keyide_ui::api::dialogs::DialogRuntime>,
    _subscriptions: Vec<Subscription>,
    _events_task: Option<Task<()>>,
}

impl LocalHistoryView {
    fn new(
        scope: LocalHistoryScope,
        host: LocalHistoryHost,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let project = host.project;
        let refresh_vcs = host.refresh_vcs;
        let service = project.as_ref().map(Project::local_history);
        let root = project
            .as_ref()
            .and_then(|project| project.root().map(Path::to_path_buf));
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("按内容搜索"));
        let label_input = cx.new(|cx| InputState::new(window, cx).placeholder("标签名称"));
        let subscriptions = vec![cx.subscribe(
            &filter,
            |this: &mut LocalHistoryView, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.refresh(cx);
                    cx.notify();
                }
            },
        )];
        let focus_handle = cx.focus_handle();
        let dialog_runtime = cx.new(|cx| {
            keyide_ui::api::dialogs::DialogRuntime::new(
                host.dialog_service,
                host.outcome_handler,
                cx,
            )
        });
        let mut view = Self {
            project,
            refresh_vcs,
            service: service.clone(),
            root,
            scope,
            rows: Vec::new(),
            selected_key: None,
            filter,
            label_input,
            label_prompt: false,
            diff: None,
            diff_error: None,
            diff_scroll_handle: UniformListScrollHandle::new(),
            message: None,
            message_is_error: false,
            focus_handle: focus_handle.clone(),
            dialog_runtime,
            _subscriptions: subscriptions,
            _events_task: None,
        };
        if let Some(service) = service {
            let mut events = service.event_stream();
            view._events_task = Some(cx.spawn(async move |weak, cx| {
                while events.next().await.is_some() {
                    if weak
                        .update(cx, |view, cx| {
                            view.refresh(cx);
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
        view.refresh(cx);
        window.focus(&focus_handle, cx);
        view
    }

    fn set_scope(&mut self, scope: LocalHistoryScope, window: &mut Window, cx: &mut Context<Self>) {
        self.scope = scope;
        self.selected_key = None;
        self.label_prompt = false;
        self.message = None;
        self.filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.refresh(cx);
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let query = self.filter.read(cx).value().trim().to_lowercase();
        let rows = match &self.service {
            Some(service) => self.build_rows(service, &query),
            None => Vec::new(),
        };
        let previous = self.selected_key.clone();
        let selected_key = if let Some(previous) = previous
            && rows.iter().any(|row| row.key() == previous)
        {
            Some(previous)
        } else {
            rows.iter()
                .find(|row| matches!(row, TimelineRow::Revision(_)))
                .map(TimelineRow::key)
                .or_else(|| rows.first().map(TimelineRow::key))
        };
        self.rows = rows;
        self.selected_key = selected_key;
        self.recompute_diff();
    }

    fn build_rows(&self, service: &LocalHistoryService, query: &str) -> Vec<TimelineRow> {
        match &self.scope {
            LocalHistoryScope::File(path) => service
                .revisions(path)
                .into_iter()
                .filter(|revision| revision_matches(revision, query, self.root.as_deref()))
                .map(TimelineRow::Revision)
                .collect(),
            LocalHistoryScope::Project => {
                let mut rows: Vec<TimelineRow> = service
                    .recent_revisions(100)
                    .into_iter()
                    .filter(|revision| revision_matches(revision, query, self.root.as_deref()))
                    .map(TimelineRow::Revision)
                    .collect();
                rows.extend(
                    service
                        .labels()
                        .into_iter()
                        .filter(|label| label_matches(label, query))
                        .map(TimelineRow::Label),
                );
                rows.sort_by(|left, right| {
                    right
                        .timestamp_ms()
                        .cmp(&left.timestamp_ms())
                        .then_with(|| match (left, right) {
                            (TimelineRow::Revision(left), TimelineRow::Revision(right)) => {
                                right.id.cmp(&left.id)
                            }
                            (TimelineRow::Label(left), TimelineRow::Label(right)) => {
                                right.id.cmp(&left.id)
                            }
                            (TimelineRow::Revision(_), TimelineRow::Label(_)) => Ordering::Less,
                            (TimelineRow::Label(_), TimelineRow::Revision(_)) => Ordering::Greater,
                        })
                });
                rows
            }
        }
    }

    fn selected_revision(&self) -> Option<HistoryRevision> {
        let key = self.selected_key.as_ref()?;
        self.rows.iter().find_map(|row| match row {
            TimelineRow::Revision(revision) if &RowKey::Revision(revision.id) == key => {
                Some(revision.clone())
            }
            _ => None,
        })
    }

    fn selected_label(&self) -> Option<HistoryLabel> {
        let key = self.selected_key.as_ref()?;
        self.rows.iter().find_map(|row| match row {
            TimelineRow::Label(label) if &RowKey::Label(label.id) == key => Some(label.clone()),
            _ => None,
        })
    }

    fn recompute_diff(&mut self) {
        let Some(project) = self.project.as_ref() else {
            self.diff = None;
            self.diff_error = None;
            return;
        };
        let Some(revision) = self.selected_revision() else {
            self.diff = None;
            self.diff_error = None;
            return;
        };
        let root = self.root.clone().unwrap_or_default();
        let left =
            DiffContentRequest::local_history(&root, &revision.path, revision.id.to_string());
        let exists = project
            .vfs()
            .metadata(&revision.path)
            .is_ok_and(|metadata| metadata.kind == FileKind::File);
        let right = if exists {
            DiffContentRequest::workspace(&root, &revision.path)
        } else {
            DiffContentRequest::empty(&root, &revision.path)
        };
        let request = DiffRequest::new(left, right);
        match project.diff().compare(request, &CancelToken::new()) {
            Ok(result) => {
                self.diff = Some(LocalDiffState { revision, result });
                self.diff_error = None;
                self.diff_scroll_handle
                    .scroll_to_item(0, ScrollStrategy::Top);
            }
            Err(error) => {
                self.diff = None;
                self.diff_error = Some(error.to_string());
            }
        }
    }

    fn select_row(&mut self, key: RowKey, cx: &mut Context<Self>) {
        if self.selected_key.as_ref() != Some(&key) {
            self.selected_key = Some(key);
            self.diff_scroll_handle
                .scroll_to_item(0, ScrollStrategy::Top);
            self.recompute_diff();
            cx.notify();
        }
    }

    fn step_revision(&mut self, forward: bool, cx: &mut Context<Self>) {
        let current = self.selected_key.as_ref();
        let indices: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, TimelineRow::Revision(_)))
            .map(|(index, _)| index)
            .collect();
        if indices.is_empty() {
            return;
        }
        let position = current
            .and_then(|key| {
                self.rows
                    .iter()
                    .position(|row| &row.key() == key)
                    .filter(|index| indices.contains(index))
                    .and_then(|index| indices.iter().position(|candidate| *candidate == index))
            })
            .unwrap_or(0);
        let next = if forward {
            (position + 1).min(indices.len() - 1)
        } else {
            position.saturating_sub(1)
        };
        let key = self.rows[indices[next]].key();
        self.select_row(key, cx);
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key == "enter" && self.label_prompt {
            self.submit_label(window, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if keystroke.key == "escape" {
            if self.label_prompt {
                self.cancel_label(window, cx);
            } else {
                window.remove_window();
            }
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if !self.label_prompt && keystroke.key == "down" {
            self.step_revision(true, cx);
            window.prevent_default();
            cx.stop_propagation();
        } else if !self.label_prompt && keystroke.key == "up" {
            self.step_revision(false, cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    }

    fn open_label_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.label_prompt = true;
        self.label_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn cancel_label(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.label_prompt = false;
        self.label_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn submit_label_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.submit_label(window, cx);
    }

    fn submit_label(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.label_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let Some(service) = self.service.as_ref() else {
            return;
        };
        if let Some(label) = service.put_label(&name, HistoryLabelKind::User, None) {
            self.message = Some(format!("已创建标签 {}", label.name));
            self.message_is_error = false;
        }
        self.label_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.label_prompt = false;
        self.refresh(cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn request_revert(&mut self, cx: &mut Context<Self>) {
        let Some(revision) = self.selected_revision() else {
            return;
        };
        let relative = relative_display(self.root.as_deref(), &revision.path);
        let when = format_timestamp(revision.timestamp_ms);
        let description = if revision.kind == HistoryChangeKind::Deleted {
            format!("是否要将 {relative} 还原到 {when} 的删除状态？文件将被移除。")
        } else {
            format!("是否要将 {relative} 还原到 {when} 的历史版本？\n当前内容将被替换。")
        };
        let weak = cx.weak_entity();
        if let Some(host) = panel_host(cx) {
            (host.confirm)(
                cx,
                "还原",
                &description,
                "还原",
                "取消",
                true,
                Box::new(move |cx| {
                    let _ = weak.update(cx, |view, cx| {
                        view.apply_revert(cx);
                    });
                }),
            );
        }
    }

    fn apply_revert(&mut self, cx: &mut Context<Self>) {
        let (Some(project), Some(revision)) = (self.project.clone(), self.selected_revision())
        else {
            return;
        };
        let result = if revision.kind == HistoryChangeKind::Deleted {
            if project.vfs().metadata(&revision.path).is_ok() {
                project
                    .vfs()
                    .delete(&revision.path)
                    .map_err(|error| error.to_string())
            } else {
                Ok(())
            }
        } else {
            project
                .vfs()
                .write_text(&revision.path, &revision.content)
                .map_err(|error| error.to_string())
        };
        match result {
            Ok(()) => {
                if project.documents().get(&revision.path).is_some() {
                    let _ = project.documents().reload(&revision.path);
                }
                if let Some(refresh) = &self.refresh_vcs {
                    refresh(cx);
                }
                let relative = relative_display(self.root.as_deref(), &revision.path);
                self.message = Some(format!(
                    "已将 {relative} 还原到 {} 的历史版本",
                    format_timestamp(revision.timestamp_ms)
                ));
                self.message_is_error = false;
                self.refresh(cx);
            }
            Err(error) => {
                self.message = Some(format!("还原失败: {error}"));
                self.message_is_error = true;
            }
        }
        cx.notify();
    }

    fn window_title(&self) -> String {
        let root = self.root.as_deref();
        let scope = match &self.scope {
            LocalHistoryScope::File(path) => relative_display(root, path),
            LocalHistoryScope::Project => {
                if let Some(project) = &self.project {
                    format!("最近更改 - {}", project.name())
                } else {
                    "最近更改".to_string()
                }
            }
        };
        format!("本地历史记录 - {scope}")
    }

    fn render_titlebar(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let title = self.window_title();
        let icon = Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            current_icon(cx, "history").to_vec(),
        ));
        TitleBar::new()
            .h(px(36.))
            .pl_0()
            .border_b_1()
            .border_color(s.border)
            .bg(s.titlebar_bg)
            .text_color(s.text)
            .child(
                div()
                    .id("local-history-window-title")
                    .aria_label(title.clone())
                    .test_support()
                    .h_full()
                    .pl_4()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(img(icon).size(px(14.)))
                    .child(div().text_size(px(13.)).child(title)),
            )
            .into_any_element()
    }

    fn render_sidebar(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let can_revert = self.selected_revision().is_some();
        let revert = icon_toolbar_button(
            "local-history-revert",
            "还原",
            &current_icon(cx, "revert"),
            can_revert,
            s,
            cx.listener(|this: &mut LocalHistoryView, _: &ClickEvent, _window, cx| {
                this.request_revert(cx);
            }),
        );
        let put_label = text_toolbar_button(
            "local-history-put-label",
            "标签",
            true,
            s,
            cx.listener(|this: &mut LocalHistoryView, _: &ClickEvent, window, cx| {
                this.open_label_prompt(window, cx);
            }),
        );
        let search = Input::new(&self.filter)
            .aria_label("搜索历史")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .text_size(px(12.))
            .bg(s.input_bg)
            .border_color(s.input_border)
            .text_color(s.text)
            .rounded(px(6.))
            .prefix(Icon::new(IconName::Search).size(px(12.)).text_color(s.icon));
        let toolbar = div()
            .id("local-history-toolbar")
            .test_support()
            .h(px(36.))
            .flex_none()
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .border_b_1()
            .border_color(s.border)
            .child(revert)
            .child(put_label)
            .child(div().flex_1().min_w(px(0.)).child(search));

        let label_prompt = self.label_prompt.then(|| {
            let input = Input::new(&self.label_input)
                .aria_label("标签名称")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .text_size(px(12.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .rounded(px(6.));
            div()
                .id("local-history-label-prompt")
                .test_support()
                .h(px(34.))
                .flex_none()
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .border_b_1()
                .border_color(s.border)
                .child(div().flex_1().min_w(px(0.)).child(input))
                .child(text_toolbar_button(
                    "local-history-label-confirm",
                    "确定",
                    true,
                    s,
                    cx.listener(Self::submit_label_click),
                ))
                .child(text_toolbar_button(
                    "local-history-label-cancel",
                    "取消",
                    true,
                    s,
                    cx.listener(|this: &mut LocalHistoryView, _: &ClickEvent, window, cx| {
                        this.cancel_label(window, cx);
                    }),
                ))
        });

        let list: AnyElement = if self.rows.is_empty() {
            let message = if self.filter.read(cx).value().trim().is_empty() {
                "没有本地历史记录"
            } else {
                "没有匹配的历史记录"
            };
            div()
                .id("local-history-empty")
                .aria_label(message.to_string())
                .test_support()
                .flex_1()
                .px(px(12.))
                .py(px(12.))
                .text_size(px(12.))
                .text_color(s.text_muted)
                .child(message)
                .into_any_element()
        } else {
            let hover_bg = s.row_hover_bg;
            let rows = self
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let selected = self.selected_key.as_ref() == Some(&row.key());
                    let key = row.key();
                    let (title, date, is_label) = match row {
                        TimelineRow::Revision(revision) => {
                            let relative = relative_display(self.root.as_deref(), &revision.path);
                            (
                                format!("{} · {relative}", change_kind_label(revision.kind)),
                                format_timestamp(revision.timestamp_ms),
                                false,
                            )
                        }
                        TimelineRow::Label(label) => (
                            format!("标签 · {}", label.name),
                            format_timestamp(label.timestamp_ms),
                            true,
                        ),
                    };
                    let label_aria = format!("{date} {title}");
                    let text_color = if is_label { s.link } else { s.text };
                    div()
                        .id(("local-history-row", index))
                        .aria_label(label_aria)
                        .test_support()
                        .w_full()
                        .h(px(48.))
                        .flex_none()
                        .px(px(10.))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(2.))
                        .cursor_pointer()
                        .border_l_2()
                        .border_color(if selected {
                            s.accent
                        } else {
                            Hsla::transparent_black()
                        })
                        .when(selected, |this| this.bg(s.row_selected_bg))
                        .when(!selected, |this| {
                            this.hover(move |style| style.bg(hover_bg))
                        })
                        .on_click(cx.listener(
                            move |this: &mut LocalHistoryView, _: &ClickEvent, _, cx| {
                                this.select_row(key.clone(), cx);
                            },
                        ))
                        .child(
                            div()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(12.))
                                .text_color(text_color)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(s.menu_secondary)
                                .child(date),
                        )
                })
                .collect::<Vec<_>>();
            div()
                .id("local-history-list")
                .test_support()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .children(rows)
                .into_any_element()
        };

        div()
            .id("local-history-sidebar")
            .test_support()
            .w(relative(0.30))
            .min_w(px(240.))
            .max_w(px(360.))
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(s.border)
            .child(toolbar)
            .when_some(label_prompt, |this, prompt| this.child(prompt))
            .child(list)
            .into_any_element()
    }

    fn render_diff_pane(
        &self,
        s: &Settings,
        vcs: &Vcs,
        editor: &Editor,
        mono_font: &SharedString,
    ) -> AnyElement {
        let pane = div()
            .id("local-history-diff-pane")
            .test_support()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .bg(vcs.diff_content_bg);

        if self.project.is_none() || self.service.is_none() {
            return pane
                .child(diff_notice("当前没有打开的工程", s.text_muted))
                .into_any_element();
        }
        if let Some(error) = &self.diff_error {
            return pane.child(diff_notice(error, s.error)).into_any_element();
        }
        if let Some(label) = self.selected_label() {
            return pane
                .child(diff_notice(
                    &format!(
                        "标签：{} · {}",
                        label.name,
                        format_timestamp(label.timestamp_ms)
                    ),
                    s.text_muted,
                ))
                .into_any_element();
        }
        let Some(diff) = self.diff.as_ref() else {
            return pane
                .child(diff_notice(
                    if self.rows.is_empty() {
                        "没有可显示的历史记录"
                    } else {
                        "选择一条历史记录查看差异"
                    },
                    s.text_muted,
                ))
                .into_any_element();
        };
        let revision = &diff.revision;
        let relative = relative_display(self.root.as_deref(), &revision.path);
        let count = diff.result.change_count();
        let status = if count > 0 {
            format!("{count}个差异")
        } else {
            "没有差异".to_string()
        };
        let left_title = format!("{} · {relative}", format_timestamp(revision.timestamp_ms));
        let right_title = if diff.result.right.source == EMPTY_CONTENT_SOURCE {
            format!("当前 · {relative}（文件不存在）")
        } else {
            format!("当前 · {relative}")
        };
        let status_row = div()
            .id("local-history-diff-status")
            .aria_label(status.clone())
            .test_support()
            .h(px(26.))
            .flex_none()
            .px(px(8.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(editor.gutter_separator)
            .text_size(px(12.))
            .text_color(s.text_muted)
            .child(status);
        let titles = div()
            .id("local-history-diff-titles")
            .test_support()
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(editor.gutter_separator)
            .child(diff_title(
                "local-history-diff-title-left",
                left_title,
                s.text_muted,
            ))
            .child(
                div()
                    .w(px(1.))
                    .self_stretch()
                    .flex_none()
                    .bg(editor.gutter_separator),
            )
            .child(diff_title(
                "local-history-diff-title-right",
                right_title,
                s.text_muted,
            ));

        let rows = diff.result.diff.rows().to_vec();
        let body: AnyElement = if rows.is_empty() {
            diff_notice("没有差异", s.text_muted)
        } else {
            let rows = Arc::new(rows);
            let vcs_for_rows = vcs.clone();
            let editor_for_rows = editor.clone();
            let mono_for_rows = mono_font.clone();
            uniform_list(
                "local-history-diff-rows",
                rows.len(),
                move |range, _window, _cx| {
                    let rows = rows.clone();
                    range
                        .map(|row_index| {
                            render_diff_row(
                                row_index,
                                &rows[row_index],
                                &vcs_for_rows,
                                &editor_for_rows,
                                &mono_for_rows,
                            )
                        })
                        .collect::<Vec<_>>()
                },
            )
            .track_scroll(&self.diff_scroll_handle)
            .w_full()
            .flex_1()
            .min_h(px(0.))
            .into_any_element()
        };
        pane.child(status_row)
            .child(titles)
            .child(body)
            .into_any_element()
    }

    fn render_footer(&self, s: &Settings) -> AnyElement {
        let message = self.message.clone();
        let is_error = self.message_is_error;
        div()
            .id("local-history-footer")
            .test_support()
            .h(px(26.))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .border_t_1()
            .border_color(s.border)
            .bg(s.footer_bg)
            .when_some(message, |this, message| {
                this.child(
                    div()
                        .id("local-history-message")
                        .aria_label(message.clone())
                        .test_support()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(12.))
                        .text_color(if is_error { s.error } else { s.text_muted })
                        .child(message),
                )
            })
            .into_any_element()
    }
}

impl Focusable for LocalHistoryView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for LocalHistoryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = current_ide_theme(cx) else {
            return div().id("local-history-root").test_support().size_full();
        };
        let s = theme.active.settings.clone();
        let vcs = theme.active.vcs.clone();
        let editor = theme.active.editor.clone();
        let mono_font: SharedString = current_mono_font(cx).into();
        let titlebar = self.render_titlebar(&s, cx);
        let sidebar = self.render_sidebar(&s, cx);
        let diff_pane = self.render_diff_pane(&s, &vcs, &editor, &mono_font);
        let footer = self.render_footer(&s);
        div()
            .id("local-history-root")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(s.sidebar_bg)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(sidebar)
                    .child(diff_pane),
            )
            .child(footer)
            .child(self.dialog_runtime.clone())
    }
}

/// 产品组合根适配：从窗口/活动工作区运行时解析工程与 VCS 上下文并打开本地历史窗口。
pub fn open(
    scope: LocalHistoryScope,
    window: &mut keyide_ui::api::kit::Window,
    cx: &mut keyide_ui::api::kit::App,
) {
    use keyide_ui::api::runtime::window as runtime_registry;
    use keyide_ui::api::runtime::workspace::WorkspaceRuntime;

    let runtime = runtime_registry::runtime_for_window::<WorkspaceRuntime>(cx, window)
        .or_else(|| runtime_registry::active_runtime::<WorkspaceRuntime>(cx));
    let (project, vcs) = match runtime {
        Some(runtime) => {
            let runtime = runtime.read(cx);
            (Some(runtime.project()), Some(runtime.session.vcs().clone()))
        }
        None => {
            let project = runtime_registry::active_handle::<WorkspaceRuntime>(cx)
                .map(|handle| handle.project());
            let vcs = runtime_registry::active_runtime::<WorkspaceRuntime>(cx)
                .map(|runtime| runtime.read(cx).session.vcs().clone());
            (project, vcs)
        }
    };
    let dialog_service = keyide_ui::api::host::current_application(cx)
        .map(|application| (*application.dialogs()).clone())
        .unwrap_or_default();
    let refresh_vcs: Option<RefreshVcsFn> = vcs.map(|vcs| {
        let refresh: RefreshVcsFn = Rc::new(move |cx: &mut keyide_ui::api::kit::App| {
            vcs.update(cx, |vcs, cx| vcs.refresh(cx));
        });
        refresh
    });
    open_with_host(
        scope,
        window,
        cx,
        LocalHistoryHost {
            project,
            refresh_vcs,
            dialog_service,
            outcome_handler: Some(Rc::new(keyide_ui::api::dialogs::handle_outcome)),
        },
    );
}

pub fn open_with_host(
    scope: LocalHistoryScope,
    window: &mut Window,
    cx: &mut App,
    host: LocalHistoryHost,
) {
    let project = host.project.clone();
    let root = project
        .as_ref()
        .and_then(|project| project.root().map(Path::to_path_buf));
    let title = match &scope {
        LocalHistoryScope::File(path) => {
            format!("本地历史记录 - {}", relative_display(root.as_deref(), path))
        }
        LocalHistoryScope::Project => {
            let name = project
                .as_ref()
                .map(|project| project.name().to_string())
                .unwrap_or_else(|| "工程".to_string());
            format!("本地历史记录 - 最近更改 - {name}")
        }
    };
    if let Some(slot) = cx.try_global::<LocalHistoryWindowSlot>() {
        let existing = slot.0.borrow().clone();
        if let Some((handle, weak)) = existing
            && cx.windows().contains(&handle)
        {
            let same_project = weak
                .update(cx, |view, _| {
                    view.project.as_ref().map(Project::id) == project.as_ref().map(Project::id)
                })
                .unwrap_or(false);
            if same_project {
                let scope_for_update = scope.clone();
                let mut updated = false;
                let _ = handle.update(cx, |_, dialog_window, cx| {
                    updated = weak
                        .update(cx, |view, cx| {
                            view.set_scope(scope_for_update, dialog_window, cx);
                        })
                        .is_ok();
                    if updated {
                        dialog_window.set_window_title(&title);
                        dialog_window.activate_window();
                    }
                });
                if updated {
                    return;
                }
            }
        }
    }
    let options = local_history_window_options(window.bounds(), title);
    keyide_ui::api::kit::open_window(options, cx, move |window, cx| {
        let view = cx.new(|cx| LocalHistoryView::new(scope, host, window, cx));
        cx.set_global(LocalHistoryWindowSlot(RefCell::new(Some((
            window.window_handle(),
            view.downgrade(),
        )))));
        view
    })
    .detach_and_log_err(cx);
}

fn local_history_window_options(parent: Bounds<Pixels>, title: String) -> WindowOptions {
    let origin = point(
        parent.origin.x + px((f32::from(parent.size.width) - WINDOW_WIDTH) / 2.0),
        parent.origin.y + px((f32::from(parent.size.height) - WINDOW_HEIGHT) / 2.0),
    );
    let mut options = TitleBar::window_options();
    options.window_bounds = Some(WindowBounds::Windowed(Bounds {
        origin,
        size: size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)),
    }));
    options.titlebar = Some(TitlebarOptions {
        title: Some(title.into()),
        appears_transparent: true,
        traffic_light_position: Some(point(px(9.), px(9.))),
    });
    options.kind = WindowKind::Dialog;
    options.window_min_size = Some(size(px(760.), px(520.)));
    options
}

fn change_kind_label(kind: HistoryChangeKind) -> &'static str {
    match kind {
        HistoryChangeKind::Initial => "初始版本",
        HistoryChangeKind::Created => "创建",
        HistoryChangeKind::Modified => "修改",
        HistoryChangeKind::Deleted => "已删除",
    }
}

fn revision_matches(revision: &HistoryRevision, query: &str, root: Option<&Path>) -> bool {
    if query.is_empty() {
        return true;
    }
    if change_kind_label(revision.kind)
        .to_lowercase()
        .contains(query)
    {
        return true;
    }
    if relative_display(root, &revision.path)
        .to_lowercase()
        .contains(query)
    {
        return true;
    }
    revision.content.to_lowercase().contains(query)
}

fn label_matches(label: &HistoryLabel, query: &str) -> bool {
    query.is_empty() || label.name.to_lowercase().contains(query) || "标签".contains(query)
}

pub fn format_timestamp(timestamp_ms: u64) -> String {
    let seconds = timestamp_ms / 1000;
    let days = (seconds / 86_400) as i64;
    let rem = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn relative_display(root: Option<&Path>, path: &Path) -> String {
    let Some(root) = root else {
        return path.display().to_string();
    };
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

fn icon_image(bytes: &[u8], size: f32) -> impl IntoElement {
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        bytes.to_vec(),
    )))
    .size(px(size))
}

fn icon_toolbar_button(
    id: &'static str,
    label: &str,
    icon: &[u8],
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover_bg = s.row_hover_bg;
    let mut button = div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .child(icon_image(icon, 16.));
    if enabled {
        button = button
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(on_click);
    } else {
        button = button.opacity(0.4);
    }
    button.into_any_element()
}

fn text_toolbar_button(
    id: &'static str,
    label: &str,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover_bg = s.row_hover_bg;
    let mut button = div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .h(px(24.))
        .px(px(8.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .text_size(px(12.))
        .text_color(s.text)
        .child(label.to_string());
    if enabled {
        button = button
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(on_click);
    } else {
        button = button.opacity(0.4);
    }
    button.into_any_element()
}

fn diff_notice(message: &str, color: Hsla) -> AnyElement {
    div()
        .id("local-history-diff-notice")
        .aria_label(message.to_string())
        .test_support()
        .w_full()
        .px(px(12.))
        .py(px(12.))
        .text_size(px(13.))
        .text_color(color)
        .child(message.to_string())
        .into_any_element()
}

fn diff_title(id: &'static str, text: String, color: Hsla) -> AnyElement {
    div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .min_w(px(0.))
        .flex_1()
        .px(px(6.))
        .py(px(6.))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(12.))
        .text_color(color)
        .child(text)
        .into_any_element()
}

fn render_diff_row(
    row_index: usize,
    row: &SideBySideRow,
    vcs: &Vcs,
    editor: &Editor,
    mono_font: &SharedString,
) -> AnyElement {
    let base_bg = vcs.diff_content_bg;
    let kind_bg = match row.kind {
        SideRowKind::Equal => base_bg,
        SideRowKind::Inserted => vcs.diff_inserted_bg,
        SideRowKind::Deleted => vcs.diff_deleted_bg,
        SideRowKind::Modified => vcs.diff_modified_bg,
    };
    let padding_bg = match row.kind {
        SideRowKind::Inserted | SideRowKind::Deleted => kind_bg.opacity(200.0 / 255.0),
        SideRowKind::Equal | SideRowKind::Modified => base_bg,
    };
    let left_bg = match row.kind {
        SideRowKind::Deleted | SideRowKind::Modified => kind_bg,
        SideRowKind::Inserted => padding_bg,
        SideRowKind::Equal => base_bg,
    };
    let right_bg = match row.kind {
        SideRowKind::Inserted | SideRowKind::Modified => kind_bg,
        SideRowKind::Deleted => padding_bg,
        SideRowKind::Equal => base_bg,
    };
    let inner_bg =
        ColorUtil::blend(UiColor::new(kind_bg), UiColor::new(editor.code_text), 0.12).hsla();
    let line_number_color = if row.change_index.is_some() {
        editor.line_number_fg_current
    } else {
        editor.line_number_fg
    };
    let separator = editor.gutter_separator;
    let row_height = editor.line_pitch;
    let left = match row.left.as_ref() {
        Some(cell) => div()
            .id(("local-history-left-pane", row_index))
            .test_support()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .bg(left_bg)
            .child(diff_gutter_cell(
                row_index,
                Pane::Left,
                Some(cell),
                line_number_color,
                separator,
                mono_font,
            ))
            .child(diff_code_cell(
                row_index,
                Pane::Left,
                cell,
                inner_bg,
                editor.code_text,
                mono_font,
            )),
        None => div()
            .id(("local-history-left-pane", row_index))
            .test_support()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .bg(left_bg)
            .child(diff_gutter_cell(
                row_index,
                Pane::Left,
                None,
                line_number_color,
                separator,
                mono_font,
            ))
            .child(div().flex_1()),
    };
    let right = match row.right.as_ref() {
        Some(cell) => div()
            .id(("local-history-right-pane", row_index))
            .test_support()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .bg(right_bg)
            .child(diff_gutter_cell(
                row_index,
                Pane::Right,
                Some(cell),
                line_number_color,
                separator,
                mono_font,
            ))
            .child(diff_code_cell(
                row_index,
                Pane::Right,
                cell,
                inner_bg,
                editor.code_text,
                mono_font,
            )),
        None => div()
            .id(("local-history-right-pane", row_index))
            .test_support()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .bg(right_bg)
            .child(diff_gutter_cell(
                row_index,
                Pane::Right,
                None,
                line_number_color,
                separator,
                mono_font,
            ))
            .child(div().flex_1()),
    };
    div()
        .id(("local-history-diff-row", row_index))
        .aria_label(format!("历史差异行 {row_index}"))
        .test_support()
        .w_full()
        .h(row_height)
        .flex_none()
        .flex()
        .items_center()
        .bg(base_bg)
        .child(left)
        .child(div().w(px(1.)).h_full().flex_none().bg(separator))
        .child(right)
        .into_any_element()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Left,
    Right,
}

impl Pane {
    fn gutter_id(self, row_index: usize) -> (&'static str, usize) {
        match self {
            Self::Left => ("local-history-left-gutter", row_index),
            Self::Right => ("local-history-right-gutter", row_index),
        }
    }

    fn number_id(self, row_index: usize) -> (&'static str, usize) {
        match self {
            Self::Left => ("local-history-left-number", row_index),
            Self::Right => ("local-history-right-number", row_index),
        }
    }

    fn text_id(self, row_index: usize) -> (&'static str, usize) {
        match self {
            Self::Left => ("local-history-left-text", row_index),
            Self::Right => ("local-history-right-text", row_index),
        }
    }
}

fn diff_gutter_cell(
    row_index: usize,
    pane: Pane,
    cell: Option<&DiffCell>,
    line_number_color: Hsla,
    separator: Hsla,
    mono_font: &SharedString,
) -> AnyElement {
    let number = cell
        .map(|cell| cell.line_number.to_string())
        .unwrap_or_default();
    div()
        .id(pane.gutter_id(row_index))
        .test_support()
        .w(px(DIFF_GUTTER_WIDTH))
        .h_full()
        .flex_none()
        .flex()
        .items_center()
        .border_r_1()
        .border_color(separator)
        .child(
            div()
                .id(pane.number_id(row_index))
                .aria_label(number.clone())
                .test_support()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .justify_end()
                .pr(px(6.))
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(mono_font.clone())
                .text_size(px(12.))
                .text_color(line_number_color)
                .child(number),
        )
        .into_any_element()
}

fn diff_code_cell(
    row_index: usize,
    pane: Pane,
    cell: &DiffCell,
    inner_bg: Hsla,
    code_text: Hsla,
    mono_font: &SharedString,
) -> AnyElement {
    let text = cell.text.clone();
    let content: AnyElement = if let Some(range) = cell.changed.as_ref()
        && !range.is_empty()
        && range.end <= text.len()
    {
        StyledText::new(SharedString::from(text.clone()))
            .with_highlights(vec![(
                range.clone(),
                HighlightStyle {
                    background_color: Some(inner_bg),
                    color: Some(code_text),
                    ..Default::default()
                },
            )])
            .into_any_element()
    } else {
        text.clone().into_any_element()
    };
    div()
        .id(pane.text_id(row_index))
        .aria_label(text)
        .test_support()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .items_center()
        .pl(px(6.))
        .pr(px(8.))
        .overflow_hidden()
        .whitespace_nowrap()
        .font_family(mono_font.clone())
        .text_size(px(DIFF_FONT_SIZE))
        .text_color(code_text)
        .child(content)
        .into_any_element()
}
