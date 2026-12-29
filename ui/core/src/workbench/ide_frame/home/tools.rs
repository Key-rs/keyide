use std::io;
use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _,
    PathPromptOptions, Render, Styled as _, WeakEntity, Window, div, px,
};
use keyide_platform::notifications::WORKSPACE_GROUP;
use keyide_platform::vfs::{LocalFileSystem, VfsError};

use super::super::Workspace;
use crate::editor::session::EditorSession;
use crate::notifications::{NotificationRuntime, warning};
use crate::panels::editor::EditorPanel;
use crate::panels::{
    NotificationsPanel, PanelFacts, PanelName, TerminalPanel, panel_service, register_panel_service,
};
use crate::runtime::window as window_runtime;
use crate::runtime::workspace::{self, WorkspaceRuntime};

const EDITOR: PanelFacts = PanelFacts {
    name: PanelName("editor"),
    title: "编辑器",
    hint: "",
    closable: false,
};
const TERMINAL: PanelFacts = PanelFacts {
    name: PanelName("terminal"),
    title: "终端",
    hint: "",
    closable: true,
};
const NOTIFICATIONS: PanelFacts = PanelFacts {
    name: PanelName("notifications"),
    title: "通知",
    hint: "",
    closable: true,
};

#[derive(Default)]
pub(in crate::workbench::ide_frame) struct HomeTools {
    editor: Option<(Entity<EditorPanel>, Entity<EditorSession>)>,
    terminal: Option<HomePane<TerminalPanel>>,
    terminal_visible: bool,
    notifications: Option<HomePane<NotificationsPanel>>,
}

struct HomePane<T: Render> {
    view: Entity<T>,
    workspace: WeakEntity<Workspace>,
}

impl<T: Render> HomePane<T> {
    fn render(
        &self,
        title: &'static str,
        close_id: &'static str,
        close_label: &'static str,
        close: fn(&mut Workspace, &mut Window, &mut Context<Workspace>),
    ) -> AnyElement {
        let workspace = self.workspace.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl_3()
                    .pr_1()
                    .child(title)
                    .child(
                        Button::new(close_id)
                            .accessibility_label(close_label)
                            .ghost()
                            .p_0()
                            .size(px(24.))
                            .child(Icon::new(IconName::Close).size(px(12.)))
                            .on_click(move |_, window, cx| {
                                let _ = workspace.update(cx, |frame, cx| close(frame, window, cx));
                            }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .child(self.view.clone()),
            )
            .into_any_element()
    }
}

impl HomeTools {
    pub(in crate::workbench::ide_frame) fn editor(&self, cx: &App) -> Option<AnyElement> {
        let (panel, session) = self.editor.as_ref()?;
        session
            .read(cx)
            .active_tab()
            .map(|_| panel.clone().into_any_element())
    }

    pub(in crate::workbench::ide_frame) fn terminal(&self) -> Option<AnyElement> {
        self.terminal
            .as_ref()
            .filter(|_| self.terminal_visible)
            .map(|panel| {
                panel.render(
                    "Terminal",
                    "home-close-terminal",
                    "Close Terminal",
                    close_terminal,
                )
            })
    }

    pub(in crate::workbench::ide_frame) fn notifications(&self) -> Option<AnyElement> {
        self.notifications.as_ref().map(|panel| {
            panel.render(
                "Notifications",
                "home-close-notifications",
                "Close Notifications",
                close_notifications,
            )
        })
    }
}

pub(crate) fn new_file(frame: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    new_standalone_file(frame, window, cx, "Untitled.txt", false);
}

pub(crate) fn new_markdown(
    frame: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    new_standalone_file(frame, window, cx, "Untitled.md", true);
}

fn new_standalone_file(
    frame: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
    default_name: &'static str,
    ensure_markdown: bool,
) {
    if frame.home.is_none() {
        return;
    }
    let directory = match home_directory() {
        Ok(directory) => directory,
        Err(error) => {
            warning(
                window,
                cx,
                WORKSPACE_GROUP,
                format!("无法选择保存目录：{error}"),
            );
            return;
        }
    };
    let receiver = cx.prompt_for_new_path(&directory, Some(default_name));
    cx.spawn_in(window, async move |this, cx| {
        let Ok(selection) = receiver.await else {
            return;
        };
        let _ = this.update_in(cx, |frame, window, cx| {
            if frame.home.is_none() {
                return;
            }
            match selection {
                Ok(Some(path)) => {
                    let Some(runtime) = rootless_runtime(window, cx) else {
                        return;
                    };
                    let path = if ensure_markdown {
                        markdown_path(path)
                    } else {
                        path
                    };
                    match create_markdown(&path) {
                        Ok(()) => open_path(frame, &path, &runtime, window, cx),
                        Err(error) => {
                            warning(
                                window,
                                cx,
                                WORKSPACE_GROUP,
                                format!("无法创建文件 {}：{error}", path.display()),
                            );
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    warning(
                        window,
                        cx,
                        WORKSPACE_GROUP,
                        format!("无法打开保存对话框：{error}"),
                    );
                }
            }
        });
    })
    .detach();
}

pub(crate) fn open_file(frame: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if frame.home.is_none() {
        return;
    }
    let receiver = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("打开文件".into()),
    });
    cx.spawn_in(window, async move |this, cx| {
        let Ok(selection) = receiver.await else {
            return;
        };
        let _ = this.update_in(cx, |frame, window, cx| {
            if frame.home.is_none() {
                return;
            }
            match selection {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.first()
                        && let Some(runtime) = rootless_runtime(window, cx)
                    {
                        open_path(frame, path, &runtime, window, cx);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    warning(
                        window,
                        cx,
                        WORKSPACE_GROUP,
                        format!("无法打开文件选择器：{error}"),
                    );
                }
            }
        });
    })
    .detach();
}

pub(in crate::workbench::ide_frame) fn restore_standalone_drafts(
    frame: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if frame.home.is_none() {
        return;
    }
    let Some(runtime) = window_runtime::runtime_for_window::<WorkspaceRuntime>(cx, window)
        .filter(|runtime| runtime.read(cx).handle.is_home())
    else {
        return;
    };
    let paths = runtime.read(cx).project().documents().recovery_paths();
    for path in paths {
        open_path(frame, &path, &runtime, window, cx);
    }
}

fn open_path(
    frame: &mut Workspace,
    path: &Path,
    runtime: &Entity<WorkspaceRuntime>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let runtime = runtime.read(cx);
    // Use the established window session so SaveAll and dirty-tab handling work unchanged.
    let session = runtime.session.editor();
    let vfs = runtime.project().vfs().clone();
    let handle = window.window_handle();
    let result = workspace::with_window_context(cx, handle, |cx| {
        session.update(cx, |editor, cx| editor.open_file(path, &vfs, window, cx))
    });
    if let Err(error) = result {
        warning(
            window,
            cx,
            WORKSPACE_GROUP,
            format!("无法打开文件 {}：{error}", path.display()),
        );
        return;
    }
    let tools = &mut frame.home.as_mut().unwrap().tools;
    if tools.editor.is_none() {
        let panel = workspace::with_window_context(cx, handle, |cx| {
            cx.new(|cx| EditorPanel::new(EDITOR, cx))
        });
        tools.editor = Some((panel, session));
    }
    cx.notify();
}

pub(crate) fn toggle_terminal(
    frame: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(home) = frame.home.as_mut() else {
        return;
    };
    let tools = &mut home.tools;
    if tools.terminal_visible {
        close_terminal(frame, window, cx);
        return;
    }
    if tools.terminal.is_none() {
        let Some(runtime) = rootless_runtime(window, cx) else {
            return;
        };
        let directory = match home_directory() {
            Ok(directory) => directory,
            Err(error) => {
                warning(
                    window,
                    cx,
                    WORKSPACE_GROUP,
                    format!("无法启动终端：{error}"),
                );
                return;
            }
        };
        // The terminal's session root is just its initial working directory, not an IDE project.
        let terminal = runtime.read(cx).session.terminal();
        terminal.update(cx, |terminal, cx| {
            terminal.open_global(directory, cx);
        });
        tools.terminal = Some(HomePane {
            view: cx.new(|cx| TerminalPanel::new(TERMINAL, Some(terminal), window, cx)),
            workspace: cx.weak_entity(),
        });
    }
    tools.terminal_visible = true;
    cx.notify();
}

fn close_terminal(frame: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if let Some(home) = frame.home.as_mut()
        && std::mem::take(&mut home.tools.terminal_visible)
    {
        focus_content(frame, window, cx);
        cx.notify();
    }
}

pub(crate) fn toggle_notifications(
    frame: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(home) = frame.home.as_mut() else {
        return;
    };
    if home.tools.notifications.is_some() {
        close_notifications(frame, window, cx);
        return;
    }
    let Some(runtime) = rootless_runtime(window, cx) else {
        return;
    };
    let notifications = runtime.read(cx).session.notifications();
    // NotificationsPanel captures the service on construction. Make that service window-specific
    // even while another workspace owns the active panel services.
    let previous = panel_service::<Entity<NotificationRuntime>>(cx);
    let swapped = previous.as_ref() != Some(&notifications);
    if swapped {
        register_panel_service(cx, notifications);
    }
    home.tools.notifications = Some(HomePane {
        view: cx.new(|cx| NotificationsPanel::new(NOTIFICATIONS, cx)),
        workspace: cx.weak_entity(),
    });
    if swapped && let Some(previous) = previous {
        register_panel_service(cx, previous);
    }
    cx.notify();
}

pub(crate) fn close_notifications(
    frame: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if let Some(home) = frame.home.as_mut()
        && home.tools.notifications.take().is_some()
    {
        focus_content(frame, window, cx);
        cx.notify();
    }
}

fn focus_content(frame: &Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let editor = frame
        .home
        .as_ref()
        .and_then(|home| home.tools.editor.as_ref())
        .and_then(|(_, session)| session.read(cx).active_tab())
        .map(|tab| tab.editor().clone());
    if let Some(editor) = editor {
        editor.update(cx, |editor, cx| editor.focus(window, cx));
    } else {
        window.focus(&frame.focus_handle(), cx);
    }
}

fn rootless_runtime(window: &mut Window, cx: &mut App) -> Option<Entity<WorkspaceRuntime>> {
    let runtime = window_runtime::runtime_for_window::<WorkspaceRuntime>(cx, window)
        .filter(|runtime| runtime.read(cx).handle.is_home());
    if runtime.is_none() {
        warning(window, cx, WORKSPACE_GROUP, "此窗口没有可用的独立工具会话");
    }
    runtime
}

fn home_directory() -> io::Result<PathBuf> {
    #[cfg(windows)]
    const HOME: &str = "USERPROFILE";
    #[cfg(not(windows))]
    const HOME: &str = "HOME";
    match std::env::var_os(HOME).map(PathBuf::from) {
        Some(path) if path.is_absolute() && path.is_dir() => Ok(path),
        _ => std::env::current_dir(),
    }
}

fn markdown_path(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("md");
    }
    path
}

fn create_markdown(path: &Path) -> Result<(), VfsError> {
    LocalFileSystem::new().create_file(path, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_markdown_never_overwrites_an_existing_file_after_adding_extension() {
        let directory =
            std::env::temp_dir().join(format!("keyide-home-markdown-{}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let fixture = directory.join("notes.md");
        std::fs::write(&fixture, "# Existing").unwrap();

        let collision = create_markdown(&markdown_path(directory.join("notes")));
        let original = std::fs::read_to_string(&fixture);
        let new_file = markdown_path(directory.join("draft"));
        let created = create_markdown(&new_file);
        let content = std::fs::read(directory.join("draft.md"));
        std::fs::remove_dir_all(&directory).unwrap();

        assert!(matches!(collision, Err(VfsError::AlreadyExists { .. })));
        assert_eq!(original.unwrap(), "# Existing");
        created.unwrap();
        assert_eq!(content.unwrap(), b"");
    }
}
