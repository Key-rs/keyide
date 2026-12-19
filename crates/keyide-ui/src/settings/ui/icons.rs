//! 设置窗口图标（P7.1）：页面种类图标与顶栏/页脚小图标。
//!
//! 小图标从本机 IDEA 2026.3.1 `intellij.platform.icons.jar` 逐字节提取
//! （`actions/back_dark.svg`、`actions/forward_dark.svg`、`expui/general/help_dark.svg`、
//! `expui/general/pin_dark.svg`、`expui/general/pinSelected_dark.svg`）；chevron 与
//! 侧栏切换用 gpui-kit 默认图标集。

use gpui_kit::component::{Icon, IconName};
use gpui_kit::{App, Hsla, Pixels, Styled as _, px};

use super::tree::NodeKind;
use crate::design;

const TESTS_ICON: &[u8] = br###"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#CED0D6" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm3.1 4.6-3.7 4.2a.75.75 0 0 1-1.1 0L4.9 8.7a.75.75 0 1 1 1.1-1l.9.9 3.1-3.6a.75.75 0 0 1 1.1 1.1z"/></svg>"###;

fn icon(data: &[u8], size: Pixels, color: Hsla) -> Icon {
    Icon::default().data(data).size(size).text_color(color)
}

pub(super) fn page_icon(kind: NodeKind, size: Pixels, color: Hsla, cx: &App) -> Icon {
    let data: Vec<u8> = match kind {
        NodeKind::Run => design::current_icon(cx, "run").to_vec(),
        NodeKind::Debug => design::current_icon(cx, "debug").to_vec(),
        NodeKind::Test => TESTS_ICON.to_vec(),
        NodeKind::LanguageServers
        | NodeKind::Keymap
        | NodeKind::Appearance
        | NodeKind::Plugins
        | NodeKind::Operations
        | NodeKind::Group
        | NodeKind::Placeholder
        | NodeKind::Plugin => design::current_icon(cx, "settings@20x20").to_vec(),
    };
    icon(&data, size, color)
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

pub(super) fn help_icon(color: Hsla, cx: &App) -> Icon {
    icon(&design::current_icon(cx, "help"), px(16.), color)
}

pub(super) fn pin_icon(pinned: bool, color: Hsla, cx: &App) -> Icon {
    let data = if pinned {
        design::current_icon(cx, "pinSelected")
    } else {
        design::current_icon(cx, "pin")
    };
    icon(&data, px(16.), color)
}

pub(super) fn sidebar_icon(sidebar_visible: bool, color: Hsla) -> Icon {
    let name = if sidebar_visible {
        IconName::PanelLeftClose
    } else {
        IconName::PanelLeftOpen
    };
    Icon::new(name).size(px(16.)).text_color(color)
}
