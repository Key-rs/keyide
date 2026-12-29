//! Inline Code Vision labels on the editor's native spacer rows.

use std::path::Path;
use std::rc::Rc;

use gpui_kit::base::{Button, Side};
use gpui_kit::component::input::EditorState;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyElement, App, AvailableSpace, ContentMask, DismissEvent, Entity, Focusable as _,
    InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Pixels, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    WeakEntity, Window, anchored, canvas, deferred, div, point, px, relative,
};
use keyide_platform::language::Location;

use crate::design::Settings;
use crate::editor::session::{EditorSession, VisionLine};
use crate::host::{host_application, host_project, log_warn};

// The inline IDs pair with the zero-based buffer row, not its display row.
const USAGES_ID: &str = "editor-code-vision-usages";
const AUTHOR_ID: &str = "editor-code-vision-author";
const RESULTS_ID: &str = "editor-code-vision-results";

#[derive(Clone, Copy)]
struct Appearance {
    chinese: bool,
    muted: gpui_kit::Hsla,
    link: gpui_kit::Hsla,
    hover: gpui_kit::Hsla,
}

impl Appearance {
    fn usages(self, count: usize) -> (SharedString, SharedString) {
        let label = if self.chinese {
            format!("{count} 处用法")
        } else if count == 1 {
            "1 usage".to_string()
        } else {
            format!("{count} usages")
        };
        let show = if self.chinese {
            format!("显示{label}")
        } else {
            format!("Show {label}")
        };
        (label.into(), show.into())
    }

    fn author(self, name: &str) -> SharedString {
        if self.chinese {
            format!("作者：{name}").into()
        } else {
            format!("Author: {name}").into()
        }
    }
}

struct OpenChooser {
    row: usize,
    anchor: usize,
    usages: Rc<[Location]>,
    menu: Entity<PopupMenu>,
    _dismiss: Subscription,
}

type Chooser = Entity<Option<OpenChooser>>;

#[derive(Clone)]
struct Navigation {
    session: WeakEntity<EditorSession>,
    editor: Entity<EditorState>,
}

impl Navigation {
    fn is_current(&self, session: &EditorSession) -> bool {
        session
            .active_tab()
            .is_some_and(|tab| tab.editor().entity_id() == self.editor.entity_id())
    }

    fn jump(&self, location: &Location, window: &mut Window, cx: &mut App) {
        let Some(session) = self.session.upgrade() else {
            return;
        };
        session.update(cx, |session, cx| {
            if self.is_current(session)
                && let Err(error) =
                    session.jump_to_text_range(&location.path, location.range, window, cx)
            {
                log_warn(cx, error);
            }
        });
    }
}

pub(super) fn render(
    state: &Entity<EditorState>,
    session: &Entity<EditorSession>,
    lines: Rc<[VisionLine]>,
    settings: &Settings,
    cx: &App,
) -> Option<AnyElement> {
    if lines.is_empty() {
        return None;
    }
    let appearance = Appearance {
        chinese: host_application(cx).is_none_or(|app| app.i18n().locale().starts_with("zh")),
        muted: settings.text_muted,
        link: settings.link,
        hover: settings.link_hover,
    };
    let navigation = Navigation {
        editor: state.clone(),
        session: session.downgrade(),
    };
    let editor_id = state.entity_id();
    Some(
        canvas(
            move |bounds, window, cx| {
                let chooser = window.use_keyed_state((RESULTS_ID, editor_id), cx, |_, _| None);
                let (clip, track) = {
                    let editor = navigation.editor.read(cx);
                    let mut viewport = editor.input_bounds();
                    let gutter = editor.line_number_width();
                    if editor.presentation().gutter_side() == Side::Left {
                        viewport.origin.x += gutter;
                    }
                    viewport.size.width -= gutter;
                    let clip = viewport
                        .intersect(&bounds)
                        .intersect(&window.content_mask().bounds);
                    (clip, editor.visible_row_range().zip(editor.line_height()))
                };
                let mut rows = Vec::new();
                let mut menu = None;
                if clip.size.width > px(0.)
                    && clip.size.height > px(0.)
                    && let Some((visible, pitch)) = track
                {
                    // The session keeps one entry per buffer row, sorted. Avoid
                    // touching off-screen declarations in large source files.
                    let start = lines.partition_point(|line| line.line < visible.start);
                    let end = lines.partition_point(|line| line.line < visible.end);
                    let font_size = (pitch * 0.65).min(px(12.));
                    window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                        for line in &lines[start..end] {
                            let editor = navigation.editor.read(cx);
                            let Some(row) = editor.row_bounds(line.line) else {
                                continue; // Includes declarations hidden by a fold.
                            };
                            let top = row.top() - pitch;
                            if top >= clip.bottom() || row.top() <= clip.top() {
                                continue;
                            }
                            let Some(anchor) = editor.range_to_bounds(&(line.anchor..line.anchor))
                            else {
                                continue;
                            };
                            let left = anchor.left();
                            if left >= clip.right() {
                                continue;
                            }

                            let mut row = inline_row(
                                line,
                                pitch,
                                font_size,
                                appearance,
                                &chooser,
                                &navigation,
                            );
                            let size = row.layout_as_root(AvailableSpace::min_size(), window, cx);
                            if left + size.width <= clip.left() {
                                continue;
                            }
                            row.prepaint_at(point(left, top), window, cx);
                            rows.push(row);
                            if let Some(open) = chooser.read(cx).as_ref()
                                && open.row == line.line
                                && open.anchor == line.anchor
                                && line.usages.as_ref().is_some_and(|usages| {
                                    Rc::ptr_eq(usages, &open.usages) || usages == &open.usages
                                })
                            {
                                menu = Some((
                                    point(left.max(clip.left()), (top + pitch).min(clip.bottom())),
                                    open.menu.clone(),
                                ));
                            }
                        }
                    });
                }

                let menu = menu.map(|(origin, menu)| {
                    let mut popup = deferred(
                        anchored()
                            .position(origin)
                            .snap_to_window_with_margin(px(8.))
                            .child(div().id(RESULTS_ID).test_support().child(menu)),
                    )
                    .into_any_element();
                    popup.prepaint_as_root(origin, AvailableSpace::min_size(), window, cx);
                    popup
                });
                if menu.is_none() {
                    close_if_hidden(&chooser, &navigation.editor, window, cx);
                }
                (clip, rows, menu)
            },
            |_, (clip, rows, menu), window, cx| {
                if !rows.is_empty() {
                    window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                        for mut row in rows {
                            row.paint(window, cx);
                        }
                    });
                }
                if let Some(mut menu) = menu {
                    menu.paint(window, cx);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
    )
}

fn inline_row(
    line: &VisionLine,
    pitch: Pixels,
    font_size: Pixels,
    appearance: Appearance,
    chooser: &Chooser,
    navigation: &Navigation,
) -> AnyElement {
    let mut row = div()
        .h(pitch)
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(font_size)
        .line_height(relative(1.2))
        .text_color(appearance.muted)
        .whitespace_nowrap();
    if let Some(usages) = &line.usages {
        let (label, show) = appearance.usages(usages.len());
        let id = (USAGES_ID, line.line);
        if usages.is_empty() {
            row = row.child(
                div()
                    .id(id)
                    .aria_label(label.clone())
                    .test_support()
                    .child(label),
            );
        } else {
            let usages = usages.clone();
            let chooser = chooser.clone();
            let navigation = navigation.clone();
            let buffer_row = line.line;
            let anchor = line.anchor;
            row = row.child(
                Button::new(id)
                    .role(Role::Button)
                    .accessibility_label(show.clone())
                    .cursor_pointer()
                    .text_color(appearance.link)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .hover(move |style| style.text_color(appearance.hover).underline())
                    .tooltip(move |window, cx| Tooltip::new(show.clone()).build(window, cx))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        open_chooser(
                            &chooser,
                            &navigation,
                            buffer_row,
                            anchor,
                            &usages,
                            window,
                            cx,
                        );
                    })
                    .child(label),
            );
        }
    }
    if let Some(author) = &line.author {
        let label = appearance.author(author);
        let tooltip = label.clone();
        row = row.child(
            div()
                .id((AUTHOR_ID, line.line))
                .role(Role::Label)
                .aria_label(label.clone())
                .test_support()
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .child(label),
        );
    }
    row.into_any_element()
}

fn location_label(location: &Location, root: Option<&Path>) -> String {
    let path = root
        .and_then(|root| location.path.strip_prefix(root).ok())
        .unwrap_or(&location.path);
    let position = location.range.start;
    format!(
        "{}:{}:{}",
        path.display(),
        u64::from(position.line) + 1,
        u64::from(position.character) + 1,
    )
}

fn open_chooser(
    chooser: &Chooser,
    navigation: &Navigation,
    row: usize,
    anchor: usize,
    usages: &Rc<[Location]>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(session) = navigation.session.upgrade() else {
        return;
    };
    if !navigation.is_current(session.read(cx)) {
        return;
    }
    let previous = window
        .focused(cx)
        .unwrap_or_else(|| navigation.editor.focus_handle(cx));
    let project = host_project(cx);
    let root = project.as_ref().and_then(|project| project.root());
    let menu_label = if host_application(cx).is_none_or(|app| app.i18n().locale().starts_with("zh"))
    {
        "用法列表"
    } else {
        "Usages"
    };
    let menu = PopupMenu::build(window, cx, move |menu, _, _| {
        let mut menu = menu
            .accessibility_id(RESULTS_ID)
            .accessibility_label(menu_label)
            .action_context(previous)
            .scrollable(true);
        for (index, location) in usages.iter().enumerate() {
            let usages = usages.clone();
            let navigation = navigation.clone();
            menu = menu.item(
                PopupMenuItem::new(location_label(location, root))
                    .on_click(move |_, window, cx| navigation.jump(&usages[index], window, cx)),
            );
        }
        menu
    });
    let dismiss = window.subscribe(&menu, cx, {
        let chooser = chooser.downgrade();
        move |menu, _: &DismissEvent, window, cx| {
            let _ = chooser.update(cx, |open, _| {
                if open
                    .as_ref()
                    .is_some_and(|open| open.menu.entity_id() == menu.entity_id())
                {
                    *open = None;
                    window.refresh();
                }
            });
        }
    });
    menu.focus_handle(cx).focus(window, cx);
    chooser.update(cx, |open, _| {
        *open = Some(OpenChooser {
            row,
            anchor,
            usages: usages.clone(),
            menu,
            _dismiss: dismiss,
        });
    });
    window.refresh();
}

fn close_if_hidden(
    chooser: &Chooser,
    editor: &Entity<EditorState>,
    window: &mut Window,
    cx: &mut App,
) {
    if chooser.read(cx).is_none() {
        return;
    }
    let open = chooser
        .update(cx, |open, _| open.take())
        .expect("open chooser");
    let menu_focus = open.menu.focus_handle(cx);
    if menu_focus.contains_focused(window, cx) {
        let editor_focus = editor.focus_handle(cx);
        // Don't change native accessibility focus midway through prepaint.
        window.defer(cx, move |window, cx| {
            if menu_focus.is_focused(window) {
                editor_focus.focus(window, cx);
            }
        });
    }
}
