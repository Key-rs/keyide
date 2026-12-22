//! 编辑器 LSP 交互弹层（INF-P1.3c）：重命名与参数信息。
//!
//! 视觉对齐 IDEA Islands 弹出面令牌：`Popup.background = gray-30 (#26282C)`、
//! `Popup.borderColor = gray-40 (#33353B)`、圆角 8、`Microsoft YaHei UI` 12px 文本、
//! 选中/高亮蓝 `blue-100/blue-50`。弹层通过自定义 `Element` 锚定在编辑器当前帧光标
//! 下方，放不下时翻到光标上方。

use std::ops::Range;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{EditorState, Input};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, Entity, FontWeight, GlobalElementId,
    HighlightStyle, InspectorElementId, InteractiveElement as _, IntoElement, LayoutId,
    ParentElement as _, Pixels, Point, SharedString, Size, StatefulInteractiveElement as _,
    Styled as _, StyledText, TestSupportExt as _, WeakEntity, Window, deferred, div, px, relative,
};
use keyide_platform::language::{SignatureHelp, SignatureInformation};

use crate::design::{Settings, current_settings};
use crate::editor::session::{EditorSession, RenamePromptView, SignatureHelpView};

type PopupBuilder = Box<dyn Fn(Point<Pixels>, &mut Window, &mut App) -> AnyElement>;

struct AnchoredEditorPopup {
    editor: WeakEntity<EditorState>,
    build: PopupBuilder,
    content: Option<AnyElement>,
}

impl AnchoredEditorPopup {
    fn new(
        editor: WeakEntity<EditorState>,
        build: impl Fn(Point<Pixels>, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            editor,
            build: Box::new(build),
            content: None,
        }
    }
}

impl Element for AnchoredEditorPopup {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui_kit::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (
            window.request_layout(gpui_kit::Style::default(), [], cx),
            (),
        )
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content = None;
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        let Some(geometry) = editor.read(cx).prepaint_caret_geometry() else {
            return;
        };
        let gap = px(4.);
        let caret_top = geometry.cursor_bounds().origin.y + geometry.scroll_offset().y;
        let anchor = Point::new(
            geometry.cursor_bounds().origin.x - gap,
            caret_top + geometry.line_height() + gap,
        );
        let room = Bounds::new(Point::default(), window.viewport_size());
        let mut content = (self.build)(anchor, window, cx);
        let size = content.layout_as_root(
            Size {
                width: AvailableSpace::Definite(room.size.width),
                height: AvailableSpace::Definite(room.size.height),
            },
            window,
            cx,
        );
        let mut x = anchor.x.min(room.right() - size.width).max(room.left());
        let mut y = anchor.y;
        if y + size.height > room.bottom() && caret_top - gap - size.height >= room.top() {
            y = caret_top - gap - size.height;
        } else if y + size.height > room.bottom() {
            y = (room.bottom() - size.height).max(room.top());
        }
        x = x.max(room.left());
        content.prepaint_at(Point::new(x, y), window, cx);
        self.content = Some(content);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(content) = self.content.as_mut() {
            content.paint(window, cx);
        }
    }
}

fn popup_button(
    s: &Settings,
    id: &'static str,
    label: &str,
    primary: bool,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover_bg = if primary {
        s.accent_hover
    } else {
        s.row_hover_bg
    };
    let fg = if primary { s.accent_foreground } else { s.text };
    div()
        .id(id)
        .aria_label(label.to_string())
        .test_support()
        .h(px(24.))
        .px_3()
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(fg)
        .border_1()
        .border_color(if primary { s.accent } else { s.input_border })
        .bg(if primary {
            s.accent
        } else {
            gpui_kit::Hsla::transparent_black()
        })
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(hover_bg))
                .on_click(move |_event, window, cx| on_click(window, cx))
        })
        .when(!enabled, |this| this.opacity(0.45))
        .child(label.to_string())
        .into_any_element()
}

/// 重命名弹层：IDEA 深色小弹层，锚定光标，Enter 应用 / Esc 取消。
pub fn rename_popup(
    editor: Entity<EditorState>,
    session: Entity<EditorSession>,
    view: RenamePromptView,
) -> AnyElement {
    let session_for_build = session;
    let view_for_build = view;
    deferred(AnchoredEditorPopup::new(
        editor.downgrade(),
        move |_anchor, _window, cx| {
            let Some(s) = current_settings(cx) else {
                return div().into_any_element();
            };
            let view = view_for_build.clone();
            let session_for_cancel = session_for_build.clone();
            let session_for_apply = session_for_build.clone();
            let session_for_outside = session_for_build.clone();
            let cancel = popup_button(
                &s,
                "rename-cancel",
                "取消",
                false,
                !view.pending,
                move |window, cx| {
                    session_for_cancel.update(cx, |session, cx| {
                        session.cancel_rename(window, cx);
                    });
                },
            );
            let apply = popup_button(
                &s,
                "rename-apply",
                "重命名",
                true,
                !view.pending,
                move |window, cx| {
                    session_for_apply.update(cx, |session, cx| {
                        session.confirm_rename(window, cx);
                    });
                },
            );
            let input = Input::new(&view.input)
                .aria_label("新名称")
                .focus_bordered(false)
                .w_full()
                .text_size(px(13.))
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .rounded(px(6.));
            div()
                .id("rename-popup")
                .aria_label(format!("重命名符号 {}", view.original_name))
                .test_support()
                .occlude()
                .flex()
                .flex_col()
                .gap_2()
                .w(px(320.))
                .p(px(10.))
                .rounded(px(8.))
                .bg(s.menu_bg)
                .border_1()
                .border_color(s.menu_border)
                .font_family("Microsoft YaHei UI")
                .on_mouse_down_out(move |_, window, cx| {
                    session_for_outside.update(cx, |session, cx| {
                        if session.has_rename_prompt() {
                            session.cancel_rename(window, cx);
                        }
                    });
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(s.text)
                                .child("重命名符号"),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(s.menu_secondary)
                                .child("Enter 应用 · Esc 取消"),
                        ),
                )
                .child(input)
                .when_some(view.error.clone(), |this, error| {
                    this.child(
                        div()
                            .id("rename-error")
                            .aria_label(error.clone())
                            .test_support()
                            .text_size(px(12.))
                            .line_height(relative(1.4))
                            .text_color(s.error)
                            .child(error),
                    )
                })
                .when(view.pending, |this| {
                    this.child(
                        div()
                            .id("rename-pending")
                            .test_support()
                            .text_size(px(12.))
                            .text_color(s.menu_secondary)
                            .child("正在应用重命名…"),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(cancel)
                        .child(apply),
                )
                .into_any_element()
        },
    ))
    .with_priority(gpui_kit::base::layer_priority(
        gpui_kit::base::POPUP_PRIORITY,
    ))
    .into_any_element()
}

/// 在当前签名标签里按参数顺序定位每个参数文本的字节范围（用于高亮活动参数）。
pub(crate) fn signature_parameter_ranges(signature: &SignatureInformation) -> Vec<Range<usize>> {
    let mut ranges = Vec::with_capacity(signature.parameters.len());
    let mut search_from = 0usize;
    for parameter in &signature.parameters {
        let needle = parameter.label.trim();
        if needle.is_empty() || search_from > signature.label.len() {
            ranges.push(0..0);
            continue;
        }
        let found = signature
            .label
            .get(search_from..)
            .and_then(|rest| rest.find(needle).map(|offset| search_from + offset))
            .or_else(|| signature.label.find(needle));
        match found {
            Some(start) => {
                let end = start + needle.len();
                ranges.push(start..end);
                search_from = end;
            }
            None => ranges.push(0..0),
        }
    }
    ranges
}

/// 活动参数在签名行中的高亮范围与样式（IDEA `Parameter Info`：当前参数蓝色加粗）。
fn signature_active_highlight(
    signature: &SignatureInformation,
    active_parameter: Option<usize>,
    link: gpui_kit::Hsla,
) -> Option<(Range<usize>, HighlightStyle)> {
    let index = active_parameter.filter(|index| *index < signature.parameters.len())?;
    let range = signature_parameter_ranges(signature).get(index)?.clone();
    if range.is_empty() {
        return None;
    }
    Some((
        range,
        HighlightStyle {
            color: Some(link),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        },
    ))
}

fn signature_content(s: &Settings, mono_font: SharedString, help: &SignatureHelp) -> AnyElement {
    let signature_index = help
        .active_signature
        .map(|index| index as usize)
        .unwrap_or(0);
    let Some(signature) = help.signatures.get(signature_index) else {
        return div().into_any_element();
    };
    let active_parameter = help
        .active_parameter
        .map(|index| index as usize)
        .filter(|index| *index < signature.parameters.len());
    let highlights = signature_active_highlight(signature, active_parameter, s.link)
        .into_iter()
        .collect::<Vec<_>>();
    let documentation = signature.documentation.clone().or_else(|| {
        active_parameter
            .and_then(|index| signature.parameters.get(index))
            .and_then(|parameter| parameter.documentation.clone())
    });
    let signature_text =
        StyledText::new(SharedString::from(signature.label.clone())).with_highlights(highlights);
    div()
        .id("signature-help-popup")
        .aria_label(signature.label.clone())
        .test_support()
        .occlude()
        .flex()
        .flex_col()
        .gap_2()
        .min_w(px(200.))
        .max_w(px(520.))
        .p(px(10.))
        .rounded(px(8.))
        .bg(s.menu_bg)
        .border_1()
        .border_color(s.menu_border)
        .font_family("Microsoft YaHei UI")
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .id("signature-help-signature")
                        .aria_label(signature.label.clone())
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .font_family(mono_font)
                        .text_size(px(12.))
                        .line_height(relative(1.5))
                        .text_color(s.text)
                        .child(signature_text),
                )
                .when(help.signatures.len() > 1, |this| {
                    let count = format!("{}/{}", signature_index + 1, help.signatures.len());
                    this.child(
                        div()
                            .id("signature-help-count")
                            .aria_label(count.clone())
                            .test_support()
                            .flex_none()
                            .text_size(px(11.))
                            .text_color(s.menu_secondary)
                            .child(count),
                    )
                }),
        )
        .when_some(
            documentation.filter(|doc| !doc.trim().is_empty()),
            |this, doc| {
                this.child(
                    div()
                        .id("signature-help-documentation")
                        .aria_label(doc.clone())
                        .test_support()
                        .text_size(px(12.))
                        .line_height(relative(1.45))
                        .text_color(s.text_muted)
                        .child(doc),
                )
            },
        )
        .into_any_element()
}

/// 参数信息弹层：IDEA `Parameter Info` 风格（签名主行 + 活动参数蓝字 + 文档）。
pub fn signature_help_popup(editor: Entity<EditorState>, view: SignatureHelpView) -> AnyElement {
    deferred(AnchoredEditorPopup::new(
        editor.downgrade(),
        move |_anchor, _window, cx| {
            let Some(s) = current_settings(cx) else {
                return div().into_any_element();
            };
            let mono = cx.theme().mono_font_family.clone();
            signature_content(&s, mono, &view.help)
        },
    ))
    .with_priority(gpui_kit::base::layer_priority(
        gpui_kit::base::POPUP_PRIORITY,
    ))
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::language::ParameterInformation;

    #[test]
    fn parameter_ranges_highlight_the_active_parameter_in_signature_label() {
        let signature = SignatureInformation {
            label: "fn add(left: i32, right: i32) -> i32".into(),
            documentation: None,
            parameters: vec![
                ParameterInformation {
                    label: "left: i32".into(),
                    documentation: None,
                },
                ParameterInformation {
                    label: "right: i32".into(),
                    documentation: None,
                },
            ],
        };
        let ranges = signature_parameter_ranges(&signature);
        assert_eq!(&signature.label[ranges[0].clone()], "left: i32");
        assert_eq!(&signature.label[ranges[1].clone()], "right: i32");
        assert_ne!(ranges[0].start, ranges[1].start);
    }

    #[test]
    fn active_parameter_highlight_uses_idea_link_color_and_semibold_weight() {
        let signature = SignatureInformation {
            label: "fn add(left: i32, right: i32) -> i32".into(),
            documentation: None,
            parameters: vec![
                ParameterInformation {
                    label: "left: i32".into(),
                    documentation: None,
                },
                ParameterInformation {
                    label: "right: i32".into(),
                    documentation: None,
                },
            ],
        };
        let link = gpui_kit::hsla(0.6, 0.9, 0.6, 1.0);
        let (range, style) =
            signature_active_highlight(&signature, Some(1), link).expect("活动参数高亮");
        assert_eq!(&signature.label[range], "right: i32");
        assert_eq!(style.color, Some(link));
        assert_eq!(style.font_weight, Some(FontWeight::SEMIBOLD));
        assert!(
            signature_active_highlight(&signature, Some(9), link).is_none(),
            "越界参数索引不应产生高亮"
        );
        assert!(signature_active_highlight(&signature, None, link).is_none());
    }

    #[test]
    fn missing_documentation_parameters_get_empty_ranges() {
        let signature = SignatureInformation {
            label: "fn f(a, b)".into(),
            documentation: None,
            parameters: vec![
                ParameterInformation {
                    label: "a".into(),
                    documentation: None,
                },
                ParameterInformation {
                    label: "".into(),
                    documentation: None,
                },
            ],
        };
        let ranges = signature_parameter_ranges(&signature);
        assert_eq!(ranges[0], 5..6);
        assert!(ranges[1].is_empty());
    }
}
