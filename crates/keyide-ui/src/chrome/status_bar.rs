//! 状态栏：槽位布局、产品状态栏项、任务区与插件状态栏小组件。
//! 左侧工程/文件/分支数据由组合根通过 [`StatusBarHost`] 按窗口显式注入。

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::Icon;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::{
    AnyElement, App, ClickEvent, Global, Hsla, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, img, px,
};
use keyide_platform::application::{Application, Project};
use keyide_platform::status_bar::StatusBarSide;
use keyide_platform::ui::host::HostWindowId;

use crate::actions::builtin::{FocusToolWindow, TitleBarPlaceholderAction};
use crate::actions::kernel::InvokePluginAction;
use crate::design::{
    StatusBarProductItem, current_icon, current_ide_theme, current_status_bar_content,
};
use crate::host::{current_product_brand, host_application};
use crate::panels::PanelName;

/// 左侧状态栏内容：优先面包屑，其次带图标的单标签；都空时使用中性/产品默认名。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusBarLeftContent {
    pub breadcrumb: Option<Vec<String>>,
    pub label: Option<String>,
    pub icon: Option<&'static str>,
}

/// 活动任务区的中性视图数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusBarTaskInfo {
    pub id: keyide_platform::tasks::TaskId,
    pub label: String,
    pub cancellable: bool,
}

/// 状态栏右侧编辑器位置/格式信息（来自活动标签真实文档与光标）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusBarEditorInfo {
    pub line: u32,
    pub column: u32,
    pub line_ending: String,
    pub encoding: String,
    pub indent: String,
}

/// 状态栏构建态语义（IDLE 不显示；进行中/成功/失败/取消区分）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusBarBuildState {
    Running,
    Cancelling,
    Succeeded,
    Failed,
    Cancelled,
}

impl StatusBarBuildState {
    pub fn label(self) -> &'static str {
        match self {
            StatusBarBuildState::Running => "正在构建…",
            StatusBarBuildState::Cancelling => "正在取消构建…",
            StatusBarBuildState::Succeeded => "构建成功",
            StatusBarBuildState::Failed => "构建失败",
            StatusBarBuildState::Cancelled => "构建已取消",
        }
    }
}

/// 状态栏构建态视图数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusBarBuildInfo {
    pub state: StatusBarBuildState,
    pub label: String,
}

/// 状态栏宿主数据注入（按显式窗口隔离）。
pub trait StatusBarHost: 'static {
    fn application(&self, cx: &App, window: HostWindowId) -> Option<Application>;
    fn project(&self, cx: &App, window: HostWindowId) -> Option<Project>;
    fn left_content(&self, cx: &App, window: HostWindowId) -> StatusBarLeftContent;
    fn active_tasks(&self, cx: &App, window: HostWindowId) -> Vec<StatusBarTaskInfo>;
    fn cancel_task(
        &self,
        cx: &mut App,
        window: HostWindowId,
        task_id: keyide_platform::tasks::TaskId,
    );
    /// 活动编辑器的行:列/换行/编码/缩进信息；无打开文件时返回 `None`（不画空项）。
    fn editor_info(&self, _cx: &App, _window: HostWindowId) -> Option<StatusBarEditorInfo> {
        None
    }
    /// 当前构建态；空闲或未接入构建服务时返回 `None`（不显示构建项）。
    fn build_info(&self, _cx: &App, _window: HostWindowId) -> Option<StatusBarBuildInfo> {
        None
    }
}

struct StatusBarHostState(Option<Rc<dyn StatusBarHost>>);

impl Global for StatusBarHostState {}

/// 安装状态栏宿主数据注入（覆盖已有实现）。
pub fn install_status_bar_host(cx: &mut App, host: Rc<dyn StatusBarHost>) {
    cx.set_global(StatusBarHostState(Some(host)));
}

fn status_bar_host(cx: &App) -> Option<Rc<dyn StatusBarHost>> {
    cx.try_global::<StatusBarHostState>()
        .and_then(|state| state.0.clone())
}

/// 渲染状态栏（指定窗口的显式布局键与宿主数据）。
pub fn status_bar(cx: &App, window: HostWindowId) -> AnyElement {
    let Some(theme) = current_ide_theme(cx) else {
        return div().size_full().into_any_element();
    };
    let host = status_bar_host(cx);
    let application = host
        .as_ref()
        .and_then(|host| host.application(cx, window))
        .or_else(|| host_application(cx));
    let project = host.as_ref().and_then(|host| host.project(cx, window));
    let chrome = &theme.active.chrome;
    let fg = theme.active.title_bar.icon;
    let hover_bg = theme.active.settings.row_hover_bg;
    StatusBar::new()
        .h(chrome.status_bar_height)
        .bg(chrome.status_bar_background)
        .border_t(chrome.status_bar_top_border_width)
        .left(
            div()
                .h_full()
                .flex()
                .items_center()
                .children(contributed_widgets(
                    cx,
                    application.as_ref(),
                    StatusBarSide::Left,
                    fg,
                    hover_bg,
                ))
                .child(left_item(
                    cx,
                    window,
                    host.as_deref(),
                    project.as_ref(),
                    fg,
                    hover_bg,
                )),
        )
        .right(
            div()
                .h_full()
                .flex()
                .items_center()
                .children(contributed_widgets(
                    cx,
                    application.as_ref(),
                    StatusBarSide::Right,
                    fg,
                    hover_bg,
                ))
                .child(right_item(cx, window, host.as_deref(), fg, hover_bg)),
        )
        .into_any_element()
}

fn contributed_widgets(
    cx: &App,
    application: Option<&Application>,
    side: StatusBarSide,
    fg: Hsla,
    hover_bg: Hsla,
) -> Vec<AnyElement> {
    let Some(application) = application else {
        return Vec::new();
    };
    let product_id = current_product_brand(cx)
        .map(|brand| brand.id)
        .unwrap_or_default();
    let context = crate::status_bar::StatusBarContext::new(product_id);
    let status_bar = crate::status_bar::StatusBar::from_application(application, context);
    status_bar
        .widgets(side)
        .into_iter()
        .map(|widget| {
            let aria = widget
                .tooltip
                .clone()
                .unwrap_or_else(|| widget.text.clone());
            let mut row = div()
                .id(SharedString::from(format!(
                    "status-bar-widget-{}",
                    widget.id
                )))
                .aria_label(aria)
                .test_support()
                .h_full()
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(12.))
                .text_color(fg);
            if let Some(icon) = &widget.icon {
                row = row.child(
                    Icon::default()
                        .data(&current_icon(cx, icon))
                        .size(px(16.))
                        .text_color(fg),
                );
            }
            row = row.child(div().whitespace_nowrap().child(widget.text.clone()));
            if let Some(command) = &widget.command {
                let command = SharedString::from(command.clone());
                row = row
                    .cursor_pointer()
                    .rounded(px(4.))
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(move |_: &gpui_kit::ClickEvent, window, cx| {
                        window.dispatch_action(Box::new(InvokePluginAction(command.clone())), cx);
                    });
            }
            row.into_any_element()
        })
        .collect()
}

fn left_item(
    cx: &App,
    window: HostWindowId,
    host: Option<&dyn StatusBarHost>,
    project: Option<&Project>,
    fg: Hsla,
    hover_bg: Hsla,
) -> AnyElement {
    let content = current_status_bar_content(cx);
    let injected = host
        .map(|host| host.left_content(cx, window))
        .unwrap_or_default();
    if let Some(segments) = injected.breadcrumb
        && !segments.is_empty()
    {
        return breadcrumb(segments, fg, hover_bg, cx);
    }
    let project_name = project
        .map(|project| project.name().to_string())
        .unwrap_or_else(|| content.default_project_name.to_string());
    let label = injected.label.unwrap_or(project_name);
    let icon_key = injected.icon.unwrap_or("vcs");
    let icon = Icon::default()
        .data(&current_icon(cx, icon_key))
        .size(px(16.))
        .text_color(fg);
    div()
        .id("status-bar-left")
        .aria_label(label.clone())
        .test_support()
        .h_full()
        .pl(px(4.))
        .pr(px(4.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .gap(px(5.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_click(move |_: &ClickEvent, window, cx| {
            window.dispatch_action(
                Box::new(TitleBarPlaceholderAction(SharedString::from(
                    "分支/工程选择器",
                ))),
                cx,
            );
        })
        .child(icon)
        .child(
            div()
                .text_size(px(12.))
                .text_color(fg)
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

fn breadcrumb(segments: Vec<String>, fg: Hsla, hover_bg: Hsla, cx: &App) -> AnyElement {
    let aria = segments.join(" > ");
    let mut row = div()
        .id("status-bar-left")
        .aria_label(aria)
        .test_support()
        .h_full()
        .pl(px(6.))
        .pr(px(4.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .gap(px(2.))
        .text_size(px(12.))
        .text_color(fg)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_click(move |_: &ClickEvent, window, cx| {
            window.dispatch_action(Box::new(FocusToolWindow(PanelName("project"))), cx);
        });
    let last = segments.len().saturating_sub(1);
    for (index, segment) in segments.into_iter().enumerate() {
        row = row.child(div().whitespace_nowrap().child(segment));
        if index < last {
            row = row.child(
                Icon::default()
                    .data(&current_icon(cx, "chevronRight"))
                    .size(px(16.))
                    .text_color(fg),
            );
        }
    }
    row.into_any_element()
}

fn right_item(
    cx: &App,
    window: HostWindowId,
    host: Option<&dyn StatusBarHost>,
    fg: Hsla,
    hover_bg: Hsla,
) -> AnyElement {
    let content = current_status_bar_content(cx);
    let product_items: Vec<AnyElement> = content
        .product_items
        .iter()
        .map(|item| product_item(cx, fg, hover_bg, item))
        .collect();
    let tasks = task_area(cx, host, window, fg);
    let build = build_item(cx, host, window, fg, hover_bg);
    let editor_info = editor_info_items(cx, host, window, fg, hover_bg);
    let mut children: Vec<AnyElement> = Vec::new();
    if let Some(tasks) = tasks {
        children.push(tasks);
    }
    if let Some(build) = build {
        children.push(build);
    }
    children.extend(editor_info);
    children.extend(product_items);
    if children.is_empty() {
        return div().into_any_element();
    }
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .children(children)
        .into_any_element()
}

fn build_item(
    cx: &App,
    host: Option<&dyn StatusBarHost>,
    window: HostWindowId,
    fg: Hsla,
    hover_bg: Hsla,
) -> Option<AnyElement> {
    let info = host?.build_info(cx, window)?;
    Some(
        div()
            .id("status-bar-build")
            .aria_label(info.label.clone())
            .test_support()
            .h_full()
            .px(px(6.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .text_size(px(12.))
            .text_color(fg)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(move |_: &ClickEvent, window, cx| {
                window.dispatch_action(Box::new(FocusToolWindow(PanelName("build"))), cx);
            })
            .child(info.label)
            .into_any_element(),
    )
}

fn editor_info_items(
    cx: &App,
    host: Option<&dyn StatusBarHost>,
    window: HostWindowId,
    fg: Hsla,
    hover_bg: Hsla,
) -> Vec<AnyElement> {
    let Some(info) = host.and_then(|host| host.editor_info(cx, window)) else {
        return Vec::new();
    };
    let entries = [
        (
            "status-bar-position",
            format!("{}:{}", info.line, info.column),
            "转到行/列",
        ),
        ("status-bar-line-ending", info.line_ending, "更改行尾序列"),
        ("status-bar-encoding", info.encoding, "更改文件编码"),
        ("status-bar-indent", info.indent, "更改缩进"),
    ];
    entries
        .into_iter()
        .map(|(id, label, placeholder)| {
            let action = SharedString::from(placeholder);
            div()
                .id(id)
                .aria_label(label.clone())
                .test_support()
                .h_full()
                .px(px(6.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .text_size(px(12.))
                .text_color(fg)
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_click(move |_: &ClickEvent, window, cx| {
                    window.dispatch_action(Box::new(TitleBarPlaceholderAction(action.clone())), cx);
                })
                .child(label)
                .into_any_element()
        })
        .collect()
}

fn product_item(cx: &App, fg: Hsla, hover_bg: Hsla, item: &StatusBarProductItem) -> AnyElement {
    let action_label = SharedString::from(item.text);
    let mut row = div()
        .id(SharedString::from(item.id))
        .aria_label(SharedString::from(item.aria_label))
        .test_support()
        .h_full()
        .pl(px(4.))
        .pr(px(12.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .gap(px(15.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_click(move |_: &ClickEvent, window, cx| {
            window.dispatch_action(
                Box::new(TitleBarPlaceholderAction(action_label.clone())),
                cx,
            );
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(
                    Icon::default()
                        .data(&current_icon(cx, item.icon))
                        .size(px(16.))
                        .text_color(fg),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(fg)
                        .whitespace_nowrap()
                        .child(SharedString::from(item.text)),
                ),
        );
    if let Some(status_icon) = item.status_icon {
        row = row.child(
            div()
                .id(SharedString::from(item.status_icon_id))
                .test_support()
                .size(px(16.))
                .flex_none()
                .child(
                    img(Arc::new(Image::from_bytes(
                        ImageFormat::Svg,
                        current_icon(cx, status_icon).to_vec(),
                    )))
                    .size_full(),
                ),
        );
    }
    row.into_any_element()
}

fn task_area(
    cx: &App,
    host: Option<&dyn StatusBarHost>,
    window: HostWindowId,
    fg: Hsla,
) -> Option<AnyElement> {
    let host = host?;
    let active = host.active_tasks(cx, window);
    let first = active.first()?.clone();
    let mut label = first.label.clone();
    if active.len() > 1 {
        label.push_str(&format!(" +{}", active.len() - 1));
    }
    let cancel = first.cancellable.then(|| {
        div()
            .id("status-bar-task-cancel")
            .aria_label("取消任务")
            .test_support()
            .text_size(px(11.))
            .text_color(fg)
            .cursor_pointer()
            .child("取消")
            .on_click(move |_: &gpui_kit::ClickEvent, _window, cx| {
                if let Some(host) = status_bar_host(cx) {
                    host.cancel_task(cx, window, first.id);
                }
            })
    });
    let mut row = div()
        .id("status-bar-tasks")
        .aria_label(label.clone())
        .test_support()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(fg)
                .whitespace_nowrap()
                .child(label),
        );
    if let Some(cancel) = cancel {
        row = row.child(cancel);
    }
    Some(row.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_state_labels_are_distinct_and_non_empty() {
        let labels: Vec<_> = [
            StatusBarBuildState::Running,
            StatusBarBuildState::Cancelling,
            StatusBarBuildState::Succeeded,
            StatusBarBuildState::Failed,
            StatusBarBuildState::Cancelled,
        ]
        .into_iter()
        .map(StatusBarBuildState::label)
        .collect();
        assert!(labels.iter().all(|label| !label.is_empty()));
        let mut unique = labels.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), labels.len());
    }
}
