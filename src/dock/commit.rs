//! 提交（Commit）工具窗口（P5 → INF-P1.4a）：CLion Islands 风格提交面板。
//!
//! 布局对齐 CLion NonModalCommitPanel + ChangesViewCommitPanel：
//! - 上方 60%：变更树（刷新/显示差异/回滚工具栏 + 变更列表根节点 + 带复选框的文件行；
//!   单击选中并刷新差异，双击在编辑器打开文件）；
//! - 下方 40%：提交消息编辑区（等宽字体、#2B2D30 底、焦点蓝框、Ctrl+Enter 提交）、
//!   修正提交开关与已包含变更图例、内联错误/进度行、主「提交」按钮、「提交并推送…」与
//!   「提交选项」齿轮弹层。
//!
//! 所有颜色与几何来自 `theme::settings` / `theme::tree` / `theme::vcs`，不写死色值。

use std::collections::BTreeSet;
use std::sync::Arc;

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, Hsla, Image, ImageFormat, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseDownEvent, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window, div, img, px,
};
use keyide_platform::vcs::{FileStatus, VcsCapabilities, VcsChange};
use keyide_platform::vfs::FileType;

use crate::dock::tree;
use crate::plugin::PanelFacts;
use crate::theme::{self, Settings, Vcs};
use crate::vcs::{VcsRuntime, VcsStatus};
use crate::vcs_actions::ShowDiffAction;

// 提交面板图标统一经图标主题取（`refresh`/`diff`/`revert`/`changelist`/`chevron`/`settings`）。

const PANEL_ID: &str = "commit-panel";
const TREE_ID: &str = "commit-tree-scroll";
const MESSAGE_ID: &str = "commit-message";
const COMMIT_BUTTON_ID: &str = "commit-button";
const PUSH_BUTTON_ID: &str = "commit-push-button";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TriState {
    Unchecked,
    Checked,
    Indeterminate,
}

impl TriState {
    fn next_checked(self) -> bool {
        !matches!(self, Self::Checked)
    }

    fn from_paths<'a>(
        paths: impl Iterator<Item = &'a std::path::PathBuf>,
        included: &BTreeSet<std::path::PathBuf>,
    ) -> Self {
        let mut total = 0usize;
        let mut checked = 0usize;
        for path in paths {
            total += 1;
            if included.contains(path) {
                checked += 1;
            }
        }
        if total == 0 || checked == 0 {
            Self::Unchecked
        } else if checked == total {
            Self::Checked
        } else {
            Self::Indeterminate
        }
    }
}

pub struct CommitPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    runtime: Option<Entity<VcsRuntime>>,
    editor: Option<Entity<crate::editor_session::EditorSession>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    message_input: Entity<TextareaState>,
    seen_commit_serial: u64,
    collapsed_lists: BTreeSet<String>,
    show_options: bool,
    suppress_input_clear: bool,
    _observe_runtime: Option<Subscription>,
    _observe_input: Subscription,
}

impl CommitPanel {
    pub(crate) fn new(facts: PanelFacts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let runtime = crate::workspace_session::vcs(cx);
        let editor = crate::workspace_session::editor(cx);
        let handle = crate::workspace_runtime::current_handle(cx);
        let seen_commit_serial = runtime
            .as_ref()
            .map(|handle| handle.read(cx).commit_serial())
            .unwrap_or(0);
        let message_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("提交消息")
                .rows(6)
                .soft_wrap(true)
        });
        let observe_input = cx.subscribe_in(
            &message_input,
            window,
            |this: &mut CommitPanel, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    if !this.suppress_input_clear
                        && let Some(runtime) = &this.runtime
                    {
                        runtime.update(cx, |runtime, cx| runtime.clear_operation_error(cx));
                    }
                    cx.notify();
                }
            },
        );
        let observe_runtime = runtime.as_ref().map(|handle| {
            cx.observe_in(handle, window, |this, runtime, window, cx| {
                let commit_serial = runtime.read(cx).commit_serial();
                if commit_serial != this.seen_commit_serial {
                    this.seen_commit_serial = commit_serial;
                    let summary = runtime
                        .read(cx)
                        .last_commit()
                        .map(|commit| commit.summary.clone())
                        .unwrap_or_default();
                    this.suppress_input_clear = true;
                    this.message_input.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                        input.focus(window, cx);
                    });
                    this.suppress_input_clear = false;
                    if !summary.is_empty() {
                        let message = format!("已提交：{summary}");
                        window.defer(cx, move |window, cx| {
                            crate::notifications::info(
                                window,
                                cx,
                                keyide_platform::notifications::VCS_GROUP,
                                message,
                            );
                        });
                    }
                }
                cx.notify();
            })
        });
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            runtime,
            editor,
            handle,
            message_input,
            seen_commit_serial,
            collapsed_lists: BTreeSet::new(),
            show_options: false,
            suppress_input_clear: false,
            _observe_runtime: observe_runtime,
            _observe_input: observe_input,
        }
    }

    fn submit(&mut self, push: bool, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        {
            let runtime = runtime.read(cx);
            let capabilities = runtime.capabilities();
            let enabled = runtime.provider_name().is_some()
                && capabilities.commit
                && !runtime.is_busy()
                && !runtime.included_paths().is_empty()
                && (!push || capabilities.push);
            if !enabled {
                return;
            }
        }
        let message = self.message_input.read(cx).value().to_string();
        runtime.update(cx, |runtime, cx| {
            if push {
                runtime.commit_and_push(message, cx);
            } else {
                runtime.commit(message, cx);
            }
        });
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.key == "enter" && keystroke.modifiers.control {
            self.submit(false, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if keystroke.key == "escape" && self.show_options {
            self.show_options = false;
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn toggle_list(&mut self, list_id: &str, cx: &mut Context<Self>) {
        if !self.collapsed_lists.remove(list_id) {
            self.collapsed_lists.insert(list_id.to_string());
        }
        cx.notify();
    }

    fn request_rollback(&mut self, cx: &mut Context<Self>) {
        let (Some(runtime), Some(selected)) = (
            self.runtime.clone(),
            self.runtime.as_ref().and_then(|runtime| {
                runtime
                    .read(cx)
                    .selected()
                    .map(std::path::Path::to_path_buf)
            }),
        ) else {
            return;
        };
        let root = runtime.read(cx).root().map(std::path::Path::to_path_buf);
        let name = crate::vcs::relative_display(root.as_deref(), &selected);
        let description = format!("是否要回滚 {name} 的本地更改？此操作无法撤销。");
        let _ = crate::dialogs::open_confirm(
            cx,
            keyide_platform::dialogs::DialogRequest::confirm(
                "回滚更改",
                description,
                "回滚",
                "取消",
            )
            .destructive(),
            move |cx| {
                runtime.update(cx, |runtime, cx| {
                    runtime.rollback(vec![selected.clone()], cx);
                });
            },
        );
    }

    fn render_tree(
        &mut self,
        runtime: &Entity<VcsRuntime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let tree = theme::tree(cx).clone();
        let s = theme::settings(cx).clone();
        let vcs = theme::vcs(cx).clone();
        let rt = runtime.read(cx);
        let status = rt.status().clone();
        let lists = rt.lists().to_vec();
        let selected = rt.selected().map(std::path::Path::to_path_buf);
        let included_paths: BTreeSet<_> = rt.included_paths().into_iter().collect();
        let root = rt.root().map(std::path::Path::to_path_buf);
        let capabilities = rt.capabilities();
        let busy = rt.is_busy();

        let can_rollback = capabilities.rollback && !busy && selected.is_some();
        let can_diff = selected.is_some();
        let runtime_refresh = runtime.clone();
        let refresh = toolbar_button(
            &s,
            "commit-refresh",
            "刷新",
            &theme::icons::icon(cx, "refresh"),
            !busy && matches!(status, VcsStatus::Ready | VcsStatus::Failed(_)),
            move |_: &ClickEvent, _, cx| {
                runtime_refresh.update(cx, |runtime, cx| runtime.refresh(cx));
            },
        );
        let show_diff = toolbar_button(
            &s,
            "commit-show-diff",
            "显示差异",
            &theme::icons::icon(cx, "diff"),
            can_diff,
            move |_: &ClickEvent, window, cx| {
                window.dispatch_action(Box::new(ShowDiffAction), cx);
            },
        );
        let rollback = toolbar_button(
            &s,
            "commit-rollback",
            "回滚更改",
            &theme::icons::icon(cx, "revert"),
            can_rollback,
            cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.request_rollback(cx);
            }),
        );

        let toolbar = div()
            .id("commit-changes-toolbar")
            .test_support()
            .h(px(28.))
            .flex_none()
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(2.))
            .child(refresh)
            .child(show_diff)
            .child(rollback);

        let editor_for_open = self.editor.clone();
        let handle_for_open = self.handle.clone();
        let mut rows: Vec<gpui_kit::AnyElement> = Vec::new();
        let mut row_index = 0usize;
        if lists.iter().all(|list| list.changes.is_empty()) {
            let message = match status {
                VcsStatus::Loading => "正在读取版本控制状态…",
                VcsStatus::Ready => "没有可提交的更改",
                VcsStatus::Failed(_) => "无法读取版本控制状态",
                VcsStatus::Idle => "未检测到版本控制",
            };
            rows.push(
                div()
                    .id("commit-tree-empty")
                    .aria_label(message.to_string())
                    .test_support()
                    .px(tree.insets.left + px(4.))
                    .py(px(8.))
                    .text_size(px(13.))
                    .text_color(tree.path_foreground)
                    .child(message)
                    .into_any_element(),
            );
            if let VcsStatus::Failed(error) = &status {
                rows.push(
                    div()
                        .id("commit-status-error")
                        .aria_label(error.clone())
                        .test_support()
                        .px(tree.insets.left + px(4.))
                        .text_size(px(12.))
                        .text_color(vcs.conflicted)
                        .child(error.to_string())
                        .into_any_element(),
                );
            }
        } else {
            for (list_index, list) in lists.iter().enumerate() {
                let list_id = list.id.clone();
                let collapsed = self.collapsed_lists.contains(&list_id);
                let list_state = TriState::from_paths(
                    list.changes.iter().map(|change| &change.path),
                    &included_paths,
                );
                let list_paths: Vec<_> = list
                    .changes
                    .iter()
                    .map(|change| change.path.clone())
                    .collect();
                let toggle_list = cx.listener({
                    let list_id = list_id.clone();
                    move |this: &mut CommitPanel, _: &ClickEvent, _window, cx| {
                        this.toggle_list(&list_id, cx);
                    }
                });
                let runtime_for_check = runtime.clone();
                let list_checkbox = render_checkbox(
                    ("commit-list-checkbox", list_index),
                    format!("包含变更列表 {}", list.name),
                    list_state,
                    !busy,
                    &s,
                    move |checked, _, cx| {
                        let paths = list_paths.clone();
                        runtime_for_check.update(cx, |runtime, cx| {
                            for path in paths {
                                runtime.set_included(&path, checked, cx);
                            }
                        });
                    },
                );
                let chevron_icon = theme::icons::icon(
                    cx,
                    if collapsed {
                        "chevronRight"
                    } else {
                        "chevronDown"
                    },
                );
                let list_chevron = div()
                    .id(("commit-list-toggle", list_index))
                    .aria_label(if collapsed {
                        format!("展开变更列表 {}", list.name)
                    } else {
                        format!("折叠变更列表 {}", list.name)
                    })
                    .test_support()
                    .size(tree.chevron_size)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener({
                        let list_id = list_id.clone();
                        move |this: &mut CommitPanel, _: &ClickEvent, _window, cx| {
                            cx.stop_propagation();
                            this.toggle_list(&list_id, cx);
                        }
                    }))
                    .child(
                        img(Arc::new(Image::from_bytes(
                            ImageFormat::Svg,
                            chevron_icon.to_vec(),
                        )))
                        .size(tree.chevron_size),
                    );

                let mut list_row = div()
                    .id(("commit-list-row", list_index))
                    .aria_label(list.name.clone())
                    .test_support()
                    .relative()
                    .h(tree.row_height)
                    .flex_none()
                    .flex()
                    .items_center()
                    .pl(tree.insets.left)
                    .pr(tree.insets.right)
                    .gap(px(2.))
                    .on_click(toggle_list);
                if collapsed {
                    // 折叠行背景保持与普通树行一致，不画额外态。
                }
                list_row = list_row
                    .child(list_chevron)
                    .child(list_checkbox)
                    .child(
                        img(Arc::new(Image::from_bytes(
                            ImageFormat::Svg,
                            theme::icons::icon(cx, "changelist").to_vec(),
                        )))
                        .size(tree.icon_size),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(13.))
                            .text_color(tree.foreground)
                            .child(list.name.clone()),
                    );
                rows.push(list_row.into_any_element());

                if collapsed {
                    continue;
                }
                for change in &list.changes {
                    let checkbox_state = if included_paths.contains(&change.path) {
                        TriState::Checked
                    } else {
                        TriState::Unchecked
                    };
                    let runtime_for_check = runtime.clone();
                    let path_for_check = change.path.clone();
                    let checkbox = render_checkbox(
                        ("commit-checkbox", row_index),
                        format!("包含 {}", relative_path(root.as_deref(), &change.path)),
                        checkbox_state,
                        !busy,
                        &s,
                        move |checked, _, cx| {
                            let path = path_for_check.clone();
                            runtime_for_check.update(cx, |runtime, cx| {
                                runtime.set_included(&path, checked, cx);
                            });
                        },
                    );
                    let relative = relative_path(root.as_deref(), &change.path);
                    let is_selected = selected.as_deref() == Some(change.path.as_path());
                    let color = status_color(&vcs, change.status);
                    let runtime_for_click = runtime.clone();
                    let path_for_click = change.path.clone();
                    let editor_for_click = editor_for_open.clone();
                    let handle_for_click = handle_for_open.clone();
                    let row = div()
                        .id(("commit-row", row_index))
                        .aria_label(relative.clone())
                        .test_support()
                        .relative()
                        .h(tree.row_height)
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .pl(tree.insets.left + tree.indent_step)
                        .pr(tree.insets.right)
                        .hover(|style| style.bg(s.row_hover_bg))
                        .on_click(
                            move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                                let path = path_for_click.clone();
                                runtime_for_click
                                    .update(cx, |runtime, cx| runtime.select_file(&path, cx));
                                if event.click_count() >= 2 {
                                    let Some(vfs) = handle_for_click
                                        .as_ref()
                                        .map(|handle| handle.project().vfs().clone())
                                    else {
                                        return;
                                    };
                                    if let Some(editor) = editor_for_click.clone() {
                                        editor.update(cx, |session, cx| {
                                            let _ = session.open_file(&path, &vfs, window, cx);
                                        });
                                    }
                                    return;
                                }
                                window.dispatch_action(Box::new(ShowDiffAction), cx);
                            },
                        )
                        .when(is_selected, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .left(px(4.))
                                    .right(px(4.))
                                    .top_0()
                                    .bottom_0()
                                    .rounded(tree.selection_radius)
                                    .bg(s.row_selected_bg),
                            )
                        })
                        .child(checkbox)
                        .child(
                            img(Arc::new(Image::from_bytes(
                                ImageFormat::Svg,
                                file_icon_for_path(cx, &change.path).to_vec(),
                            )))
                            .size(tree.icon_size)
                            .flex_none(),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(13.))
                                .text_color(color)
                                .child(relative),
                        );
                    rows.push(row.into_any_element());
                    row_index += 1;
                }
            }
        }
        let _ = window;

        div()
            .id("commit-tree-pane")
            .test_support()
            .flex()
            .flex_col()
            .flex_basis(px(0.))
            .flex_grow(3.)
            .min_h(px(80.))
            .child(toolbar)
            .child(
                div()
                    .id(TREE_ID)
                    .test_support()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .pt(tree.insets.top)
                    .pb(tree.insets.bottom)
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_commit_actions(
        &mut self,
        runtime: &Entity<VcsRuntime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let s = theme::settings(cx).clone();
        let mono = cx.theme().mono_font_family.clone();
        let rt = runtime.read(cx);
        let capabilities: VcsCapabilities = rt.capabilities();
        let busy = rt.is_busy();
        let included_paths = rt.included_paths();
        let included_changes = rt.included_changes();
        let amend = rt.amend();
        let operation = rt.operation().map(|operation| operation.label.clone());
        let error = rt.operation_error().map(str::to_string);

        let vcs = theme::vcs(cx).clone();
        let legend = legend_entries(&included_changes, &vcs);
        let legend_label = legend
            .iter()
            .map(|(text, _)| text.clone())
            .collect::<Vec<_>>()
            .join(" ");
        let runtime_for_amend = runtime.clone();
        let amend_checkbox = render_checkbox(
            "commit-amend",
            "修正提交",
            if amend {
                TriState::Checked
            } else {
                TriState::Unchecked
            },
            capabilities.amend && !busy,
            &s,
            move |checked, _, cx| {
                runtime_for_amend.update(cx, |runtime, cx| runtime.set_amend(checked, cx));
            },
        );
        let status_toolbar = div()
            .id("commit-status-toolbar")
            .test_support()
            .h(px(28.))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .when(capabilities.amend, |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(amend_checkbox)
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(s.text)
                                .child("修正提交"),
                        ),
                )
            })
            .child(div().flex_1())
            .when(!legend.is_empty(), |this| {
                this.child(
                    div()
                        .id("commit-legend")
                        .aria_label(legend_label)
                        .test_support()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .children(legend.into_iter().map(|(text, color)| {
                            div()
                                .text_size(px(12.))
                                .text_color(color)
                                .child(text)
                                .into_any_element()
                        })),
                )
            });

        let message_focused = self
            .message_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);

        div()
            .id("commit-compose-pane")
            .test_support()
            .flex()
            .flex_col()
            .flex_basis(px(0.))
            .flex_grow(2.)
            .min_h(px(160.))
            .relative()
            .child(status_toolbar)
            .child(
                div()
                    .px(px(12.))
                    .pb(px(6.))
                    .flex_1()
                    .min_h(px(96.))
                    .flex()
                    .child(
                        div()
                            .id(MESSAGE_ID)
                            .aria_label("提交消息")
                            .test_support()
                            .size_full()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if message_focused {
                                s.accent
                            } else {
                                s.input_border
                            })
                            .bg(theme::vcs(cx).commit_editor_bg)
                            .px(px(6.))
                            .py(px(6.))
                            .child(
                                Textarea::new(&self.message_input)
                                    .aria_label("提交消息")
                                    .appearance(false)
                                    .bordered(false)
                                    .h_full()
                                    .font_family(mono)
                                    .text_size(px(13.))
                                    .text_color(s.text),
                            ),
                    ),
            )
            .when_some(operation, |this, label| {
                this.child(
                    div()
                        .id("commit-progress")
                        .test_support()
                        .px(px(12.))
                        .pb(px(4.))
                        .text_size(px(12.))
                        .text_color(s.text_muted)
                        .child(format!("{label}…")),
                )
            })
            .when_some(error, |this, error| {
                this.child(
                    div()
                        .id("commit-error")
                        .aria_label(error.clone())
                        .test_support()
                        .px(px(12.))
                        .pb(px(4.))
                        .text_size(px(12.))
                        .line_height(gpui_kit::relative(1.4))
                        .text_color(s.error)
                        .child(error),
                )
            })
            .child(self.render_action_row(
                runtime,
                &s,
                capabilities,
                busy,
                !included_paths.is_empty(),
                cx,
            ))
            .when(self.show_options, |this| {
                this.child(self.render_options_popup(runtime, &s, capabilities, busy, amend))
            })
            .into_any_element()
    }

    fn render_action_row(
        &mut self,
        runtime: &Entity<VcsRuntime>,
        s: &Settings,
        capabilities: VcsCapabilities,
        busy: bool,
        has_included: bool,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let can_commit = capabilities.commit && !busy && has_included;
        let runtime_commit = runtime.clone();
        let message_input = self.message_input.clone();
        let commit = primary_button(
            COMMIT_BUTTON_ID,
            "提交",
            can_commit,
            s,
            move |_: &ClickEvent, _, cx| {
                let message = message_input.read(cx).value().to_string();
                runtime_commit.update(cx, |runtime, cx| {
                    runtime.commit(message, cx);
                });
            },
        );
        let can_push = capabilities.push && !busy && has_included;
        let runtime_push = runtime.clone();
        let message_input_push = self.message_input.clone();
        let push = secondary_button(
            PUSH_BUTTON_ID,
            "提交并推送…",
            can_push,
            s,
            move |_: &ClickEvent, _, cx| {
                let message = message_input_push.read(cx).value().to_string();
                runtime_push.update(cx, |runtime, cx| {
                    runtime.commit_and_push(message, cx);
                });
            },
        );
        let hover_bg = s.row_hover_bg;
        let gear = div()
            .id("commit-options-button")
            .aria_label("提交选项")
            .test_support()
            .size(px(24.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            // 齿轮自身的按下不能触发面板级“点外面关闭”，否则点击会先关再开。
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation()
            })
            .on_click(
                cx.listener(|this: &mut CommitPanel, _: &ClickEvent, _window, cx| {
                    this.show_options = !this.show_options;
                    cx.notify();
                }),
            )
            .child(
                img(Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    theme::icons::icon(cx, "settings").to_vec(),
                )))
                .size(px(16.))
                .flex_none(),
            )
            .into_any_element();
        div()
            .id("commit-action-row")
            .h(px(34.))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(commit)
            .child(push)
            .child(div().flex_1())
            .child(gear)
            .into_any_element()
    }

    fn render_options_popup(
        &mut self,
        runtime: &Entity<VcsRuntime>,
        s: &Settings,
        capabilities: VcsCapabilities,
        busy: bool,
        amend: bool,
    ) -> gpui_kit::AnyElement {
        let runtime_for_check = runtime.clone();
        let amend_checkbox = render_checkbox(
            "commit-options-amend",
            "修正提交",
            if amend {
                TriState::Checked
            } else {
                TriState::Unchecked
            },
            capabilities.amend && !busy,
            s,
            move |checked, _, cx| {
                runtime_for_check.update(cx, |runtime, cx| runtime.set_amend(checked, cx));
            },
        );
        div()
            .id("commit-options-popup")
            .aria_label("提交选项")
            .test_support()
            .occlude()
            .absolute()
            .right(px(8.))
            .bottom(px(38.))
            .w(gpui_kit::relative(0.86))
            .max_w(px(320.))
            .p(px(10.))
            .rounded(px(8.))
            .bg(s.menu_bg)
            .border_1()
            .border_color(s.menu_border)
            // 弹层内部的按下不冒泡到面板级关闭处理；点击外部由面板关闭。
            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation()
            })
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child("提交选项"),
            )
            .child(
                div()
                    .mt(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(amend_checkbox)
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(s.text)
                            .child("修正提交"),
                    ),
            )
            .child(
                div()
                    .mt(px(4.))
                    .pl(px(22.))
                    .text_size(px(11.))
                    .text_color(s.menu_secondary)
                    .child("将更改合并到上一次提交"),
            )
            .into_any_element()
    }
}

impl EventEmitter<PanelEvent> for CommitPanel {}

impl Focusable for CommitPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for CommitPanel {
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

impl Panel for CommitPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for CommitPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .id(PANEL_ID)
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this: &mut CommitPanel, _: &MouseDownEvent, _, cx| {
                    if this.show_options {
                        this.show_options = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_down_out(cx.listener(|this: &mut CommitPanel, _, _, cx| {
                if this.show_options {
                    this.show_options = false;
                    cx.notify();
                }
            }));
        let Some(runtime) = self.runtime.clone() else {
            return panel.child(empty_state("未检测到版本控制", cx));
        };
        let provider_available = runtime.read(cx).provider_name().is_some();
        if !provider_available {
            return panel.child(empty_state("未检测到版本控制", cx));
        }
        let s = theme::settings(cx).clone();
        let tree = theme::tree(cx).clone();
        let vcs = theme::vcs(cx).clone();
        let _ = (&s, &tree, &vcs);
        let top = self.render_tree(&runtime, window, cx);
        let bottom = self.render_commit_actions(&runtime, window, cx);
        panel
            .child(top)
            .child(
                div()
                    .h(px(1.))
                    .flex_none()
                    .w_full()
                    .bg(theme::settings(cx).border),
            )
            .child(bottom)
    }
}

fn empty_state(message: &str, cx: &App) -> impl IntoElement {
    let tree = theme::tree(cx);
    div()
        .id("commit-empty-state")
        .aria_label(message.to_string())
        .test_support()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(tree.path_foreground)
        .child(message.to_string())
}

fn relative_path(root: Option<&std::path::Path>, path: &std::path::Path) -> String {
    crate::vcs::relative_display(root, path)
}

fn status_color(vcs: &Vcs, status: FileStatus) -> Hsla {
    match status {
        FileStatus::Modified => vcs.modified,
        FileStatus::Added => vcs.added,
        FileStatus::Deleted => vcs.deleted,
        FileStatus::Untracked => vcs.untracked,
        FileStatus::Renamed => vcs.renamed,
        FileStatus::Conflicted => vcs.conflicted,
    }
}

fn file_icon_for_path(cx: &App, path: &std::path::Path) -> std::sync::Arc<[u8]> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    let file_type = match extension.as_deref() {
        Some("rs") => FileType::new("rust"),
        Some("c") => FileType::new("c"),
        Some("cpp" | "cc" | "cxx") => FileType::new("cpp"),
        Some("h" | "hpp" | "hh") => FileType::new("header"),
        Some("json") => FileType::new("json"),
        Some("md" | "markdown") => FileType::new("markdown"),
        Some("toml") => FileType::new("toml"),
        Some("yaml" | "yml") => FileType::new("yaml"),
        Some("xml") => FileType::new("xml"),
        Some("sh" | "bash" | "zsh") => FileType::new("shell"),
        _ => FileType::unknown(),
    };
    tree::file_type_icon_for(cx, &file_type)
}

fn legend_entries(included: &[VcsChange], vcs: &Vcs) -> Vec<(String, Hsla)> {
    let mut added = 0usize;
    let mut modified = 0usize;
    let mut deleted = 0usize;
    for change in included {
        match change.status {
            FileStatus::Added | FileStatus::Untracked => added += 1,
            FileStatus::Deleted => deleted += 1,
            FileStatus::Modified | FileStatus::Renamed | FileStatus::Conflicted => modified += 1,
        }
    }
    let mut chunks = Vec::new();
    if added > 0 {
        chunks.push((format!("{added} 已新增"), vcs.added));
    }
    if modified > 0 {
        chunks.push((format!("{modified} 已修改"), vcs.modified));
    }
    if deleted > 0 {
        chunks.push((format!("{deleted} 已删除"), vcs.deleted));
    }
    chunks
}

#[allow(clippy::too_many_arguments)]
fn render_checkbox(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    state: TriState,
    enabled: bool,
    s: &Settings,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElementAlias {
    let checked = matches!(state, TriState::Checked);
    let indeterminate = matches!(state, TriState::Indeterminate);
    let filled = checked || indeterminate;
    let mut checkbox = div()
        .id(id)
        .aria_label(label)
        .test_support()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(if filled { s.accent } else { s.input_border })
        .bg(if filled { s.accent } else { s.input_bg });
    if indeterminate {
        checkbox = checkbox.child(div().w(px(8.)).h(px(2.)).bg(s.accent_foreground));
    } else if checked {
        checkbox = checkbox.child(
            Icon::new(IconName::Check)
                .size(px(12.))
                .text_color(s.accent_foreground),
        );
    }
    if enabled {
        let next = state.next_checked();
        checkbox = checkbox
            .cursor_pointer()
            .hover(move |style| style.border_color(s.link))
            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                on_toggle(next, window, cx);
            });
    } else {
        checkbox = checkbox.opacity(0.45);
    }
    checkbox.into_any_element()
}

type AnyElementAlias = gpui_kit::AnyElement;

fn toolbar_button(
    s: &Settings,
    id: &'static str,
    label: &str,
    icon: &[u8],
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElementAlias {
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
        .child(
            img(Arc::new(Image::from_bytes(ImageFormat::Svg, icon.to_vec())))
                .size(px(16.))
                .flex_none(),
        );
    if enabled {
        let hover_bg = s.row_hover_bg;
        button = button
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(on_click);
    } else {
        button = button.opacity(0.4);
    }
    button.into_any_element()
}

fn primary_button(
    id: &'static str,
    label: &str,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElementAlias {
    let mut button = div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .h(px(28.))
        .min_w(px(72.))
        .px(px(12.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(s.accent_foreground)
        .bg(s.accent)
        .child(label.to_string());
    if enabled {
        let hover = s.accent_hover;
        button = button
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(on_click);
    } else {
        button = button.opacity(0.45);
    }
    button.into_any_element()
}

fn secondary_button(
    id: &'static str,
    label: &str,
    enabled: bool,
    s: &Settings,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElementAlias {
    let mut button = div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .h(px(28.))
        .px(px(8.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .text_color(s.text)
        .child(label.to_string());
    if enabled {
        let hover_bg = s.row_hover_bg;
        button = button
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(on_click);
    } else {
        button = button.opacity(0.35);
    }
    button.into_any_element()
}

#[cfg(test)]
mod tests;
