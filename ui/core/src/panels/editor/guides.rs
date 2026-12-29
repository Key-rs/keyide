//! Code Style column rulers, painted without adding any input hitboxes.

use crate::api::kit::component::input::EditorState;
use crate::api::kit::{
    Bounds, Entity, Font, Hsla, IntoElement, Pixels, SharedString, Styled as _, TextRun, canvas,
    fill, point, px, size,
};
use crate::editor::preferences::GuideColumns;

pub(super) fn render(
    state: &Entity<EditorState>,
    columns: GuideColumns,
    font: &Font,
    font_size: Pixels,
    color: Hsla,
) -> Option<impl IntoElement> {
    if columns.is_empty() {
        return None;
    }
    let state = state.clone();
    let run = TextRun {
        len: 1,
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    Some(
        canvas(
            move |bounds, window, cx| {
                // This sibling runs after the editor's prepaint has published
                // the current layout. text_bounds already includes horizontal
                // scroll; input_bounds is the stationary, padded viewport.
                let state = state.read(cx);
                let text = state.text_bounds()?;
                let viewport = state.input_bounds();
                let gutter = state.line_number_width();
                let origin = text.left() + gutter;
                let clip = Bounds::from_corners(
                    point(viewport.left() + gutter, viewport.top()),
                    viewport.bottom_right(),
                )
                .intersect(&bounds);
                if clip.size.width <= px(0.) || clip.size.height <= px(0.) {
                    return None;
                }
                let cell = window
                    .text_system()
                    .shape_line(SharedString::new_static("0"), font_size, &[run], None)
                    .width;
                (cell > px(0.)).then_some((origin, clip, cell))
            },
            move |_, geometry, window, _| {
                let Some((origin, clip, cell)) = geometry else {
                    return;
                };
                for column in columns.iter() {
                    let x = (origin + cell * f32::from(column)).round();
                    if x < clip.left() || x >= clip.right() {
                        continue;
                    }
                    window.paint_quad(fill(
                        Bounds::new(
                            point(x, clip.top()),
                            size(px(1.).min(clip.right() - x), clip.size.height),
                        ),
                        color,
                    ));
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}
