//! 设置窗口图标（P7.1）：页面种类图标与顶栏/页脚小图标。
//!
//! 小图标从本机 CLion 2026.3.1 `intellij.platform.icons.jar` 逐字节提取
//! （`actions/back_dark.svg`、`actions/forward_dark.svg`、`expui/general/help_dark.svg`、
//! `expui/general/pin_dark.svg`、`expui/general/pinSelected_dark.svg`）；chevron 与
//! 侧栏切换用 gpui-kit 默认图标集。

use gpui_kit::component::{Icon, IconName};
use gpui_kit::{Hsla, Pixels, Styled as _, px};

use super::tree::NodeKind;

const TESTS_ICON: &[u8] = br###"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#CED0D6" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm3.1 4.6-3.7 4.2a.75.75 0 0 1-1.1 0L4.9 8.7a.75.75 0 1 1 1.1-1l.9.9 3.1-3.6a.75.75 0 0 1 1.1 1.1z"/></svg>"###;
const PLUGIN_ICON: &[u8] = include_bytes!("../assets/icons/settings@20x20_dark.svg");
const RUN_ICON: &[u8] = include_bytes!("../assets/icons/run_dark.svg");
const DEBUG_ICON: &[u8] = include_bytes!("../assets/icons/debug_dark.svg");
const BACK_ICON: &[u8] = include_bytes!("../assets/icons/back_dark.svg");
const FORWARD_ICON: &[u8] = include_bytes!("../assets/icons/forward_dark.svg");
const HELP_ICON: &[u8] = include_bytes!("../assets/icons/help_dark.svg");
const PIN_ICON: &[u8] = include_bytes!("../assets/icons/pin_dark.svg");
const PIN_SELECTED_ICON: &[u8] = include_bytes!("../assets/icons/pinSelected_dark.svg");

fn icon(data: &'static [u8], size: Pixels, color: Hsla) -> Icon {
    Icon::default().data(data).size(size).text_color(color)
}

pub(super) fn page_icon(kind: NodeKind, size: Pixels, color: Hsla) -> Icon {
    let data = match kind {
        NodeKind::Run => RUN_ICON,
        NodeKind::Debug => DEBUG_ICON,
        NodeKind::Test => TESTS_ICON,
        NodeKind::LanguageServers
        | NodeKind::Keymap
        | NodeKind::Group
        | NodeKind::Placeholder
        | NodeKind::Plugin => PLUGIN_ICON,
    };
    icon(data, size, color)
}

pub(super) fn title_icon(color: Hsla) -> Icon {
    icon(PLUGIN_ICON, px(16.), color)
}

pub(super) fn back_icon(color: Hsla) -> Icon {
    icon(BACK_ICON, px(16.), color)
}

pub(super) fn forward_icon(color: Hsla) -> Icon {
    icon(FORWARD_ICON, px(16.), color)
}

pub(super) fn help_icon(color: Hsla) -> Icon {
    icon(HELP_ICON, px(16.), color)
}

pub(super) fn pin_icon(pinned: bool, color: Hsla) -> Icon {
    let data = if pinned { PIN_SELECTED_ICON } else { PIN_ICON };
    icon(data, px(16.), color)
}

pub(super) fn sidebar_icon(sidebar_visible: bool, color: Hsla) -> Icon {
    let name = if sidebar_visible {
        IconName::PanelLeftClose
    } else {
        IconName::PanelLeftOpen
    };
    Icon::new(name).size(px(16.)).text_color(color)
}
