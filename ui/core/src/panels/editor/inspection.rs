//! Active-file inspection summary and mark-only diagnostic rail.

use gpui_kit::base::Scrollbar;
use gpui_kit::component::input::{EditorState, Rope, RopeExt as _};
use gpui_kit::component::{Icon, IconName, Theme, tooltip::Tooltip};
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, Entity, GlobalElementId, Hsla,
    InspectorElementId, InteractiveElement as _, IntoElement, LayoutId, ParentElement as _, Pixels,
    Position, SharedString, StatefulInteractiveElement as _, Style, Styled as _,
    TestSupportExt as _, WeakEntity, Window, div, point, px, size,
};
use keyide_platform::language::{Diagnostic, DiagnosticSeverity, LineColumn, TextRange};

use crate::design::Settings;
use crate::editor::session::EditorSession;

pub const INSPECTION_SUMMARY_ID: &str = "editor-inspection-summary";
pub const INSPECTION_ERROR_ID: &str = "editor-inspection-errors";
pub const INSPECTION_WARNING_ID: &str = "editor-inspection-warnings";
pub const INSPECTION_INFO_ID: &str = "editor-inspection-information";
pub const INSPECTION_HINT_ID: &str = "editor-inspection-hints";
pub const INSPECTION_PREV_ID: &str = "editor-inspection-previous";
pub const INSPECTION_NEXT_ID: &str = "editor-inspection-next";
pub const INSPECTION_MARK_ID: &str = "editor-inspection-mark";

const RAIL_WIDTH: Pixels = px(4.);
const RAIL_GAP: Pixels = px(1.);
const MARK_HEIGHT: Pixels = px(3.);
const MARK_PITCH: f64 = 4.;
const SUMMARY_GAP: Pixels = px(6.);

struct Severity {
    id: &'static str,
    label: &'static str,
    color: Hsla,
}

fn severity_index(severity: DiagnosticSeverity) -> usize {
    match severity {
        DiagnosticSeverity::Error => 0,
        DiagnosticSeverity::Warning => 1,
        DiagnosticSeverity::Information => 2,
        DiagnosticSeverity::Hint => 3,
    }
}

pub(super) struct Inspection {
    pub rail: AnyElement,
    pub summary: AnyElement,
}

pub(super) fn render(
    session: &Entity<EditorSession>,
    editor: &Entity<EditorState>,
    kit: &Theme,
    settings: &Settings,
    summary_top: Pixels,
    cx: &App,
) -> Option<Inspection> {
    let session_state = session.read(cx);
    let tab = session_state.active_tab()?;
    let diagnostics = tab.diagnostics();
    let mut counts = [0usize; 4];
    for item in diagnostics {
        counts[severity_index(item.severity)] += 1;
    }

    // The inspection widget is UI chrome, not syntax highlighting. Use
    // surface tokens: a syntax scheme can suppress diagnostic foregrounds.
    let severities = [
        Severity {
            id: INSPECTION_ERROR_ID,
            label: "错误",
            color: settings.error,
        },
        Severity {
            id: INSPECTION_WARNING_ID,
            label: "警告",
            color: kit.warning,
        },
        Severity {
            id: INSPECTION_INFO_ID,
            label: "信息",
            color: settings.link,
        },
        Severity {
            id: INSPECTION_HINT_ID,
            label: "提示",
            color: settings.text_muted,
        },
    ];
    let navigation = Navigation {
        session: session.downgrade(),
        editor: editor.downgrade(),
    };
    let rail = DiagnosticRail {
        navigation: navigation.clone(),
        colors: severities.each_ref().map(|severity| severity.color),
    };
    let mut summary = div()
        .id(INSPECTION_SUMMARY_ID)
        .aria_label("当前文件检查")
        .test_support()
        .absolute()
        .top(summary_top)
        .right(Scrollbar::width() + RAIL_GAP + RAIL_WIDTH + SUMMARY_GAP)
        .h(px(24.))
        .px_1()
        .gap_1()
        .flex()
        .items_center()
        .rounded(px(5.))
        .border_1()
        .border_color(kit.border)
        .bg(settings.menu_bg)
        .text_size(px(12.));

    if diagnostics.is_empty() {
        summary = summary.child(
            div()
                .id("editor-inspection-clean")
                .aria_label("未报告问题")
                .test_support()
                .px_1()
                .text_color(settings.text_muted)
                .child("未报告问题"),
        );
    } else {
        summary = summary
            .occlude()
            .children(
                severities
                    .into_iter()
                    .zip(counts)
                    .filter_map(|(severity, count)| {
                        (count != 0).then(|| {
                            let label = SharedString::from(format!("{} {}", count, severity.label));
                            div()
                                .id(severity.id)
                                .aria_label(label.clone())
                                .test_support()
                                .text_color(severity.color)
                                .child(label)
                        })
                    }),
            )
            .child(navigation_button(navigation.clone(), false, settings))
            .child(navigation_button(navigation, true, settings));
    }

    Some(Inspection {
        rail: rail.into_any_element(),
        summary: summary.into_any_element(),
    })
}

fn navigation_button(navigation: Navigation, next: bool, settings: &Settings) -> AnyElement {
    let (id, label, icon) = if next {
        (INSPECTION_NEXT_ID, "下一个问题", IconName::ChevronDown)
    } else {
        (INSPECTION_PREV_ID, "上一个问题", IconName::ChevronUp)
    };
    let hover = settings.row_hover_bg;
    div()
        .id(id)
        .aria_label(label)
        .test_support()
        .size(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .text_color(settings.text)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            navigation.jump(window, cx, |editor, diagnostics| {
                let selection = editor.selected_range();
                let text = editor.text();
                let current = (
                    line_column(text, selection.start),
                    line_column(text, selection.end),
                );
                let key = |item: &Diagnostic| (item.range.start, item.range.end);
                if next {
                    let index = diagnostics.partition_point(|item| key(item) <= current);
                    diagnostics.get(index).or_else(|| diagnostics.first())
                } else {
                    let index = diagnostics.partition_point(|item| key(item) < current);
                    index
                        .checked_sub(1)
                        .and_then(|index| diagnostics.get(index))
                        .or_else(|| diagnostics.last())
                }
                .map(|item| item.range)
            });
        })
        .child(Icon::new(icon).size(px(14.)))
        .into_any_element()
}

#[derive(Clone)]
struct Navigation {
    session: WeakEntity<EditorSession>,
    editor: WeakEntity<EditorState>,
}

impl Navigation {
    fn jump(
        &self,
        window: &mut Window,
        cx: &mut App,
        target: impl FnOnce(&EditorState, &[Diagnostic]) -> Option<TextRange>,
    ) {
        let (Some(session), Some(editor)) = (self.session.upgrade(), self.editor.upgrade()) else {
            return;
        };
        let Some(tab) = session.read(cx).active_tab() else {
            return;
        };
        if tab.editor().entity_id() != editor.entity_id() {
            return;
        }
        let Some(range) = target(editor.read(cx), tab.diagnostics()) else {
            return;
        };
        let path = tab.path().to_owned();
        session.update(cx, |session, cx| {
            let _ = session.jump_to_text_range(&path, range, window, cx);
        });
    }
}

fn line_column(text: &Rope, offset: usize) -> LineColumn {
    let point = text.offset_to_point(offset);
    let column = text.slice_line(point.row).byte_to_utf16_idx(point.column);
    LineColumn::new(point.row as u32, column as u32)
}

fn byte_offset(text: &Rope, position: LineColumn) -> usize {
    let row = position.line as usize;
    let line = text.slice_line(row);
    let column = (position.character as usize).min(line.len_utf16());
    let mut offset = line.utf16_to_byte_idx(column);
    // Match the session location converter when a column bisects a surrogate pair.
    if line.byte_to_utf16_idx(offset) < column {
        offset += line.char(offset).len_utf8();
    }
    text.line_start_offset(row) + offset
}

struct DiagnosticRail {
    navigation: Navigation,
    colors: [Hsla; 4],
}

impl Element for DiagnosticRail {
    type RequestLayoutState = ();
    type PrepaintState = Vec<(usize, AnyElement)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style {
            position: Position::Absolute,
            ..Default::default()
        };
        style.inset.top = px(0.).into();
        style.inset.bottom = px(0.).into();
        style.inset.right = (Scrollbar::width() + RAIL_GAP).into();
        style.size.width = RAIL_WIDTH.into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (Some(session), Some(editor)) = (
            self.navigation.session.upgrade(),
            self.navigation.editor.upgrade(),
        ) else {
            return Vec::new();
        };
        let mut marks = {
            let Some(tab) = session.read(cx).active_tab() else {
                return Vec::new();
            };
            if tab.editor().entity_id() != editor.entity_id() || tab.diagnostics().is_empty() {
                return Vec::new();
            }
            let editor = editor.read(cx);
            let Some(line_height) = editor.line_height() else {
                return Vec::new();
            };
            let input = editor.input_bounds();
            let map = editor.display_map();
            let text = editor.text();
            let f64_px = |value: Pixels| f64::from(f32::from(value));
            // The native track includes vertical padding and the scroll extent may
            // include blank space after EOF. Use the same extent, not a line ratio.
            let track_height = f64_px(bounds.size.height);
            let content_height =
                editor.content_height_f64() + track_height - f64_px(input.size.height);
            // Keep the perpendicular scrollbar's whole bottom edge available.
            let rail_height = track_height - f64_px(Scrollbar::width());
            let available = rail_height - f64_px(MARK_HEIGHT);
            if content_height <= 0. || available < 0. {
                return Vec::new();
            }
            let origin = f64_px(input.top() - bounds.top());
            let slot = |diagnostic: &Diagnostic| {
                let row =
                    map.offset_to_display_row(byte_offset(text, diagnostic.range.start), false);
                let y = origin + (row as f64 + 0.5) * f64_px(line_height);
                let fraction = (y / content_height).clamp(0., 1.);
                (fraction * available / MARK_PITCH).floor() as usize
            };

            // Each vertical slot has one hit target. Hidden or densely packed problems
            // share a tooltip; their strongest severity is visible and wins the click.
            let diagnostics = tab.diagnostics();
            // Session diagnostics are in document order, and projection preserves it.
            let mut slots = diagnostics.iter().map(slot).enumerate().peekable();
            let mut marks = Vec::new();
            while let Some((start, slot)) = slots.next() {
                let mut index = start;
                let mut severity = severity_index(diagnostics[start].severity);
                let mut end = start + 1;
                while let Some((other, _)) = slots.next_if(|&(_, next)| next == slot) {
                    let rank = severity_index(diagnostics[other].severity);
                    if rank < severity {
                        severity = rank;
                        index = other;
                    }
                    end = other + 1;
                }
                let target = &diagnostics[index];
                let mut message = target.message.clone();
                for other in (start..end).filter(|&other| other != index) {
                    message.push('\n');
                    message.push_str(&diagnostics[other].message);
                }
                let label = SharedString::from(message);
                let range = target.range;
                let navigation = self.navigation.clone();
                let mark = div()
                    .id((INSPECTION_MARK_ID, index))
                    .aria_label(label.clone())
                    .test_support()
                    .w(RAIL_WIDTH)
                    .h(MARK_HEIGHT)
                    .rounded(px(1.))
                    .bg(self.colors[severity])
                    .occlude()
                    .cursor_pointer()
                    .tooltip(move |window, cx| {
                        Tooltip::new(label.clone())
                            .max_w(px(360.))
                            .build(window, cx)
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        navigation.jump(window, cx, |_, diagnostics| {
                            diagnostics
                                .get(index)
                                .filter(|item| item.range == range)
                                .map(|item| item.range)
                        });
                    })
                    .into_any_element();
                marks.push((slot, mark));
            }
            marks
        };
        for (slot, mark) in &mut marks {
            mark.layout_as_root(
                size(
                    AvailableSpace::Definite(RAIL_WIDTH),
                    AvailableSpace::Definite(MARK_HEIGHT),
                ),
                window,
                cx,
            );
            mark.prepaint_at(
                point(
                    bounds.left(),
                    bounds.top() + px((*slot as f64 * MARK_PITCH) as f32),
                ),
                window,
                cx,
            );
        }
        marks
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        marks: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (_, mark) in marks {
            mark.paint(window, cx);
        }
    }
}
