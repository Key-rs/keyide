//! 设置窗口图标（P7.1）：页面种类图标与顶栏/页脚小图标。
//!
//! 小图标从本机 IDEA 2026.3.1 `intellij.platform.icons.jar` 逐字节提取
//! （`actions/back_dark.svg`、`actions/forward_dark.svg`、`expui/general/help_dark.svg`、
//! `expui/general/pin_dark.svg`、`expui/general/pinSelected_dark.svg`、`expui/general/close_dark.svg`）。

use gpui_kit::component::Icon;
use gpui_kit::{App, Hsla, Styled as _, px};

use crate::design;

fn icon(data: &[u8], size: gpui_kit::Pixels, color: Hsla) -> Icon {
    Icon::default().data(data).size(size).text_color(color)
}

pub(super) fn title_icon(color: Hsla, cx: &App) -> Icon {
    icon(&design::current_icon(cx, "settings@20x20"), px(16.), color)
}

pub(super) fn back_icon(color: Hsla, cx: &App) -> Icon {
    icon(&design::current_icon(cx, "back"), px(16.), color)
}

pub(super) fn forward_icon(color: Hsla, cx: &App) -> Icon {
    icon(&design::current_icon(cx, "forward"), px(16.), color)
}

pub(super) fn close_icon(color: Hsla, cx: &App) -> Icon {
    icon(&design::current_icon(cx, "close"), px(16.), color)
}

pub(super) fn pin_icon(pinned: bool, color: Hsla, cx: &App) -> Icon {
    let data = if pinned {
        design::current_icon(cx, "pinSelected")
    } else {
        design::current_icon(cx, "pin")
    };
    icon(&data, px(16.), color)
}
