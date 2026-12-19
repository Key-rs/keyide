//! 状态栏：槽位按 IDEA 2026.3 摆，内容取真实工程/分支/编辑器数据。
//!
//! 左：有活动文件时显示 `工程 > 相对路径` 面包屑；无活动文件时显示当前 VCS 分支（未就绪回退工程名）。
//! 右：产品状态栏项（由产品包通过 `StatusBarContent` 注入，如检查 widget）+ 任务区；
//! 尺寸/底色/文字颜色来自通用主题令牌快照，图标字节由当前图标快照解析。

use std::path::Path;
use std::sync::Arc;

use gpui_kit::component::Icon;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::{
    AnyElement, App, Entity, Hsla, Image, ImageFormat, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, div, img, px,
};
use keyide_ui::design::{
    StatusBarProductItem, current_icon, current_ide_theme, current_status_bar_content,
};
use keyide_ui::host::current_product_brand;

use crate::workspace_runtime::WorkspaceRuntime;
use crate::workspace_session::WorkspaceSession;

use keyide_platform::application::{Application, Project};
use keyide_platform::status_bar::StatusBarSide;

/// 兼容入口：按当前活动运行时读取；状态栏单测独立渲染时使用。
#[cfg(test)]
pub fn status_bar(cx: &App) -> AnyElement {
    if let Some(runtime) = crate::workspace_runtime::current_runtime(cx) {
        return status_bar_for(&runtime, cx);
    }
    render_status_bar(cx, None, None, None)
}

/// 指定窗口运行时渲染状态栏（每窗口独立工程/编辑会话/VCS/任务状态）。
pub fn status_bar_for(runtime: &Entity<WorkspaceRuntime>, cx: &App) -> AnyElement {
    let (project, application, session) = {
        let runtime = runtime.read(cx);
        (
            runtime.project(),
            runtime.application(),
            runtime.session.clone(),
        )
    };
    render_status_bar(cx, Some(&project), Some(&application), Some(&session))
}

fn render_status_bar(
    cx: &App,
    project: Option<&Project>,
    application: Option<&Application>,
    session: Option<&WorkspaceSession>,
) -> AnyElement {
    let Some(theme) = current_ide_theme(cx) else {
        return div().size_full().into_any_element();
    };
    let chrome = &theme.active.chrome;
    let fg = theme.active.title_bar.icon;
    let hover_bg = theme.active.settings.row_hover_bg;
    // 插件贡献的状态栏小组件按侧别追加在内置项之后；无贡献时包装层不改变任何外观。
    // `StatusBar` 没有固定高度，全靠 item 的 `py_1` 撑，空栏会塌成 8 像素；它同样在
    // `render` 末尾调 `refine_style`，所以这两个调用点给的尺寸说多少就是多少。
    // 顶描边必须显式给：库里写死 `.border_t_1()`，而 IDEA 的 `StatusBar.topBorderWidth = 0`，
    // 不写这一条状态栏上沿就多一条线（PLAN §2.5 第 4 档）。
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
                    application,
                    StatusBarSide::Left,
                    fg,
                    hover_bg,
                ))
                .child(left_item(cx, project, session, fg)),
        )
        .right(
            div()
                .h_full()
                .flex()
                .items_center()
                .children(contributed_widgets(
                    cx,
                    application,
                    StatusBarSide::Right,
                    fg,
                    hover_bg,
                ))
                .child(right_item(cx, session, fg)),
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
    // UIF-6：状态栏 widget 由通用宿主模型统一排序/过滤（新工厂 EP + 旧 widget EP 兼容）。
    let product_id = current_product_brand(cx)
        .map(|brand| brand.id)
        .unwrap_or_default();
    let context = keyide_ui::status_bar::StatusBarContext::new(product_id);
    let status_bar = keyide_ui::status_bar::StatusBar::from_application(application, context);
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
                        window.dispatch_action(
                            Box::new(crate::action::InvokePluginAction(command.clone())),
                            cx,
                        );
                    });
            }
            row.into_any_element()
        })
        .collect()
}

fn left_item(
    cx: &App,
    project: Option<&Project>,
    session: Option<&WorkspaceSession>,
    fg: Hsla,
) -> AnyElement {
    let content = current_status_bar_content(cx);
    let project_name = project
        .map(|project| project.name().to_string())
        .unwrap_or_else(|| content.default_project_name.to_string());
    let root = project
        .and_then(|project| project.root())
        .map(Path::to_path_buf);
    let active = session.and_then(|session| {
        let tab = session.editor.read(cx).active_tab()?;
        Some((tab.name().to_string(), tab.path().to_path_buf()))
    });

    if let Some((name, path)) = active {
        let relative = root
            .as_deref()
            .and_then(|root| path.strip_prefix(root).ok())
            .map(Path::to_path_buf);
        let segments: Vec<String> = match relative {
            Some(relative) => std::iter::once(project_name.clone())
                .chain(
                    relative
                        .components()
                        .filter_map(|component| {
                            component
                                .as_os_str()
                                .to_str()
                                .map(std::string::ToString::to_string)
                        })
                        .collect::<Vec<_>>(),
                )
                .collect(),
            None => vec![name],
        };
        return breadcrumb(segments, fg, cx);
    }

    let branch = session.and_then(|session| {
        let vcs = session.vcs.read(cx);
        vcs.branch().map(str::to_string)
    });
    let label = branch.unwrap_or_else(|| project_name.clone());
    let icon = Icon::default()
        .data(&current_icon(cx, "vcs"))
        .size(px(16.))
        .text_color(fg);
    div()
        .id("status-bar-left")
        .aria_label(label.clone())
        .test_support()
        .h_full()
        .pl(px(4.))
        .flex()
        .items_center()
        .gap(px(5.))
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

fn breadcrumb(segments: Vec<String>, fg: Hsla, cx: &App) -> AnyElement {
    let aria = segments.join(" > ");
    let mut row = div()
        .id("status-bar-left")
        .aria_label(aria)
        .test_support()
        .h_full()
        .pl(px(6.))
        .flex()
        .items_center()
        .gap(px(2.))
        .text_size(px(12.))
        .text_color(fg);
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

fn right_item(cx: &App, session: Option<&WorkspaceSession>, fg: Hsla) -> AnyElement {
    let content = current_status_bar_content(cx);
    let mut product_items: Vec<AnyElement> = content
        .product_items
        .iter()
        .map(|item| product_item(cx, fg, item))
        .collect();
    let tasks = task_area(cx, fg, session);
    match (tasks, product_items.len()) {
        (None, 0) => div().into_any_element(),
        (None, 1) => product_items.remove(0),
        (Some(tasks), 0) => tasks,
        (Some(tasks), _) => div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(tasks)
            .children(product_items)
            .into_any_element(),
        (None, _) => div()
            .flex()
            .items_center()
            .children(product_items)
            .into_any_element(),
    }
}

fn product_item(cx: &App, fg: Hsla, item: &StatusBarProductItem) -> AnyElement {
    let mut row = div()
        .id(SharedString::from(item.id))
        .aria_label(SharedString::from(item.aria_label))
        .test_support()
        .h_full()
        .pr(px(12.))
        .flex()
        .items_center()
        .gap(px(15.))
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

/// 状态栏任务区：显示当前活动任务/阶段/确定进度与取消入口；无活动任务时不占位。
fn task_area(cx: &App, fg: Hsla, session: Option<&WorkspaceSession>) -> Option<AnyElement> {
    let runtime = session.map(|session| session.task_status.clone())?;
    let runtime = runtime.read(cx);
    let active = runtime.active_tasks();
    let first = active.first()?.clone();
    let progress = &first.progress;
    let mut label = format!("任务：{}", first.label);
    if let Some(stage) = &progress.stage
        && !stage.trim().is_empty()
        && stage != &first.label
    {
        label.push_str(&format!(" · {stage}"));
    }
    if let Some(total) = progress.total {
        label.push_str(&format!(" {}/{}", progress.done, total));
    } else if progress.done > 0 {
        label.push_str(&format!(" {}", progress.done));
    }
    if active.len() > 1 {
        label.push_str(&format!(" +{}", active.len() - 1));
    }
    let service = runtime.service().clone();
    let task_id = first.id;
    let cancellable = progress.cancellable;
    let cancel = cancellable.then(|| {
        div()
            .id("status-bar-task-cancel")
            .aria_label("取消任务")
            .test_support()
            .text_size(px(11.))
            .text_color(fg)
            .cursor_pointer()
            .child("取消")
            .on_click(move |_: &gpui_kit::ClickEvent, _window, _cx| {
                service.cancel(task_id);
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
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Render, TestAppContext, Window, div, size,
    };
    use keyide_ui::runtime::TaskServiceGpuiExt as _;

    struct Harness;

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(div().flex_1())
                .child(status_bar(cx))
        }
    }

    #[gpui_kit::test]
    fn active_task_shows_progress_and_cancel_button_cancels_it(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let handle = cx.update(|cx| {
            project
                .tasks()
                .spawn_gpui(cx, "慢任务", |cancel, progress| async move {
                    progress.set_stage("处理中");
                    progress.set_progress(1, Some(4));
                    cancel.wait().await;
                    Err::<(), keyide_platform::TaskError>(keyide_platform::TaskError::Cancelled)
                })
        });
        cx.run_until_parked();
        let handle_window: gpui_kit::AnyWindowHandle = cx
            .open_window(size(px(900.), px(300.)), |window, cx| {
                let view = cx.new(|_| Harness);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        cx.update_window(handle_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("status-bar-tasks").is_some());
            let label = window
                .find("status-bar-tasks")
                .label()
                .unwrap_or_default()
                .to_string();
            assert!(label.contains("慢任务"), "任务区显示任务名：{label}");
            assert!(label.contains("处理中"), "任务区显示阶段：{label}");
            assert!(label.contains("1/4"), "任务区显示确定进度：{label}");
            window.click("status-bar-task-cancel", cx);
        })
        .expect("窗口更新");
        cx.run_until_parked();
        assert_eq!(
            handle.outcome(),
            Some(keyide_platform::TaskOutcome::Cancelled),
            "点击取消应取消活动任务"
        );
        cx.update_window(handle_window, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("status-bar-tasks").is_none(),
                "任务结束后状态栏任务区消失"
            );
        })
        .expect("窗口更新");
    }

    #[gpui_kit::test]
    fn the_status_bar_fills_both_slots_at_the_measured_height(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let handle: gpui_kit::AnyWindowHandle = cx
            .open_window(size(px(900.), px(300.)), |window, cx| {
                let view = cx.new(|_| Harness);
                gpui_kit::base::Root::new(view, window, cx)
            })
            .into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let left = window.find("status-bar-left").bounds();
            let right = window.find("status-bar-cargo-check").bounds();
            let status_icon = window.find("status-bar-status-icon").bounds();
            assert_eq!(f32::from(status_icon.size.width), 16.);
            assert_eq!(f32::from(status_icon.size.height), 16.);
            // 状态栏高 32 贴窗口底（y=268..300），左右内容在条内垂直居中。
            let center = |bounds: gpui_kit::Bounds<gpui_kit::Pixels>| {
                f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.
            };
            assert!(center(left) > 283. && center(left) < 285., "左侧内容居中");
            assert!(center(right) > 283. && center(right) < 285., "右侧内容居中");
            assert!(f32::from(left.origin.y) >= 268.);
            assert!(f32::from(right.origin.y) >= 268.);
            assert_eq!(
                window.find("status-bar-cargo-check").label(),
                Some("Cargo Check")
            );
            assert_eq!(window.find("status-bar-left").label(), Some("keyide"));
            // 右侧齿轮+文字+预留 16px 槽位与右缘保持 20px 总留白（8 栏内距 + 12 item 右距）。
            assert!(
                (f32::from(right.origin.x + right.size.width) - (900. - 8.)).abs() <= 1.,
                "右侧 item 应贴状态栏右内距"
            );
        })
        .unwrap();
    }
}
