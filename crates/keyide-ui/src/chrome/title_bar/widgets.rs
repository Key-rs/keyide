//! 顶栏控件的小积木。所有尺寸、圆角、间距与颜色都读 `TitleBar` 令牌，
//! 这里只做摆放；图标 key 来自产品安装的 `TitleBarContent`，字节由当前图标主题快照解析。

use std::sync::Arc;

use crate::design::{TitleBar, TitleBarContent, current_icon};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClickEvent, Div, ElementId, FontWeight, Hsla, Image, ImageFormat,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, WindowControlArea, div, img,
    linear_color_stop, linear_gradient,
};

use super::ToggleMainMenu;
use crate::actions::builtin::{
    BuildProjectAction, DebugActiveAction, GotoAction, OpenToolwindowMenu, RunActiveConfigAction,
    StopActiveRunAction, TitleBarPlaceholderAction, ToggleSettingsEntryMenuAction,
};
use crate::panels::PanelName;

/// 单色 SVG 一律经 `Icon::data` 走 alpha 掩模再按令牌染色：GPUI 的 `Icon` 只保留形状，
/// 烘焙色（`#CED0D6` / `#57965C`）不直接上屏。多色产品 logo 另走 `logo()` 的 `img` 路径。
fn icon(data: &[u8], size: Pixels, color: Hsla) -> Icon {
    Icon::default().data(data).size(size).text_color(color)
}

fn combo(
    id: &'static str,
    bar: &TitleBar,
    placeholder: &'static str,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let hover = bar.hover;
    let pressed = bar.pressed;
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .h(bar.button_size)
        .pl(bar.combo_padding)
        .pr(bar.combo_padding)
        .rounded(bar.button_radius)
        .hover(|style| style.bg(hover))
        .active(|style| style.bg(pressed))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(TitleBarPlaceholderAction(placeholder.into())), cx);
        })
}

fn label(text: impl Into<SharedString>, bar: &TitleBar) -> Div {
    div()
        .flex_none()
        .text_size(bar.font_size)
        .text_color(bar.foreground)
        .whitespace_nowrap()
        .child(text.into())
}

fn chevron(bar: &TitleBar, content: &TitleBarContent, cx: &gpui_kit::App) -> impl IntoElement {
    icon(
        &current_icon(cx, content.icons.chevron),
        bar.icon_small,
        bar.icon,
    )
}

/// 产品 logo：多色 SVG 必须走 `img(ImageFormat::Svg)`，走 `Icon::data` 会只剩单色掩模。
pub(super) fn logo(bytes: &'static [u8], size: Pixels) -> impl IntoElement {
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        bytes.to_vec(),
    )))
    .w(size)
    .h(size)
    .flex_none()
}

/// 工程头像：20×20、半径 4、左下→右上双色渐变（`AvatarUtils.generateColoredAvatar`），
/// 白字取 `AvatarUtils.initials`：多词取首词与末词首字母，单词取首字母。
fn avatar(bar: &TitleBar, project: &str) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(bar.avatar_size)
        .h(bar.avatar_size)
        .rounded(bar.avatar_radius)
        .overflow_hidden()
        .bg(linear_gradient(
            45.,
            linear_color_stop(bar.avatar_end, 0.),
            linear_color_stop(bar.avatar_start, 1.),
        ))
        .text_size(bar.avatar_font_size)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(bar.avatar_foreground)
        .child(initial(project))
}

fn initial(project: &str) -> String {
    let words: Vec<&str> = project
        .split([' ', ',', '-', '_', '.', '\''])
        .filter(|word| !word.is_empty())
        .collect();
    let first_char = |word: &str| word.chars().find(|c| c.is_alphanumeric());
    let mut out = String::new();
    if let Some(first) = words.first().and_then(|word| first_char(word)) {
        out.extend(first.to_uppercase());
    }
    if words.len() > 1
        && let Some(last) = words.last().and_then(|word| first_char(word))
    {
        out.extend(last.to_uppercase());
    }
    out
}

pub(super) fn hamburger(
    bar: &TitleBar,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let hover = bar.hover;
    let pressed = bar.pressed;
    div()
        .id("titlebar-menu")
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(bar.button_size)
        .h(bar.button_size)
        .rounded(bar.button_radius)
        .hover(|style| style.bg(hover))
        .active(|style| style.bg(pressed))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(ToggleMainMenu), cx);
        })
        .child(icon(
            &current_icon(cx, content.icons.menu),
            bar.icon_large,
            bar.icon,
        ))
}

pub(super) fn project_combo(
    bar: &TitleBar,
    name: &str,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    combo("titlebar-project", bar, "工程选择器")
        .child(avatar(bar, name))
        .child(div().ml(bar.combo_icon_gap).child(label(name, bar)))
        .child(
            div()
                .ml(bar.combo_chevron_gap)
                .child(chevron(bar, content, cx)),
        )
}

pub(super) fn branch_combo(
    bar: &TitleBar,
    branch: &str,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    combo("titlebar-branch", bar, "分支选择器")
        .child(icon(
            &current_icon(cx, content.icons.branch),
            bar.icon_small,
            bar.icon,
        ))
        .child(div().ml(bar.combo_icon_gap).child(label(branch, bar)))
        .child(
            div()
                .ml(bar.combo_chevron_gap)
                .child(chevron(bar, content, cx)),
        )
}

pub(super) fn home_combo(
    bar: &TitleBar,
    title: &str,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    combo("titlebar-home", bar, "主页菜单")
        .aria_label(title.to_string())
        .child(icon(
            &current_icon(cx, content.icons.home),
            bar.icon_small,
            bar.icon,
        ))
        .child(div().ml(bar.home_icon_gap).child(label(title, bar)))
        .child(
            div()
                .ml(bar.combo_chevron_gap)
                .child(chevron(bar, content, cx)),
        )
}

pub(super) fn profile_combo(
    bar: &TitleBar,
    profile: &str,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    combo("titlebar-profile", bar, "配置选择器")
        .child(label(profile, bar))
        .child(
            div()
                .ml(bar.combo_chevron_gap)
                .child(chevron(bar, content, cx)),
        )
}

pub(super) fn run_config_combo(
    bar: &TitleBar,
    name: &str,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    combo("titlebar-run-config", bar, "运行配置选择器")
        .child(icon(
            &current_icon(cx, content.icons.run_configuration),
            bar.icon_small,
            bar.icon,
        ))
        .child(div().ml(bar.combo_icon_gap).child(label(name, bar)))
        .child(
            div()
                .ml(bar.combo_chevron_gap)
                .child(chevron(bar, content, cx)),
        )
}

pub(super) fn search_button(
    bar: &TitleBar,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    pressable_action("titlebar-search", bar, GotoAction)
        .w(bar.button_size)
        .child(icon(
            &current_icon(cx, content.icons.search),
            bar.icon_large,
            bar.icon,
        ))
}

pub(super) fn settings_button(
    bar: &TitleBar,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    pressable_action("titlebar-settings", bar, ToggleSettingsEntryMenuAction)
        .w(bar.button_size)
        .child(icon(
            &current_icon(cx, content.icons.settings),
            bar.icon_large,
            bar.icon,
        ))
}

/// 带动作的标题栏按钮：与 [`pressable`] 同样的 hover/pressed 形状，点击派发动作。
fn pressable_action<A: gpui_kit::Action + Clone + 'static>(
    id: impl Into<ElementId>,
    bar: &TitleBar,
    action: A,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let hover = bar.hover;
    let pressed = bar.pressed;
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(bar.button_size)
        .rounded(bar.button_radius)
        .hover(|style| style.bg(hover))
        .active(|style| style.bg(pressed))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(action.clone()), cx);
        })
}

pub(super) fn build_button(
    bar: &TitleBar,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    pressable_action("titlebar-build", bar, BuildProjectAction)
        .w(bar.button_size)
        .child(icon(
            &current_icon(cx, content.icons.build),
            bar.icon_small,
            bar.icon,
        ))
}

/// 运行中态的主按钮和停止按钮要有实心背景（绿色重跑 / 红色停止），hover/pressed 不再顶掉底色。
fn solid_action<A: gpui_kit::Action + Clone + 'static>(
    id: impl Into<ElementId>,
    bar: &TitleBar,
    action: A,
    background: Hsla,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(bar.button_size)
        .h(bar.button_size)
        .rounded(bar.button_radius)
        .bg(background)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(action.clone()), cx);
        })
}

pub(super) fn run_button(
    bar: &TitleBar,
    running: bool,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> AnyElement {
    if running {
        solid_action(
            "titlebar-run",
            bar,
            RunActiveConfigAction,
            bar.running_background,
        )
        .child(icon(
            &current_icon(cx, content.icons.rerun),
            bar.icon_small,
            bar.running_foreground,
        ))
        .into_any_element()
    } else {
        pressable_action("titlebar-run", bar, RunActiveConfigAction)
            .w(bar.button_size)
            .child(icon(
                &current_icon(cx, content.icons.run),
                bar.icon_small,
                bar.run_green,
            ))
            .into_any_element()
    }
}

pub(super) fn stop_button(
    bar: &TitleBar,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> AnyElement {
    solid_action(
        "titlebar-stop",
        bar,
        StopActiveRunAction,
        bar.stop_background,
    )
    .child(icon(
        &current_icon(cx, content.icons.stop),
        bar.icon_small,
        bar.running_foreground,
    ))
    .into_any_element()
}

pub(super) fn debug_button(
    bar: &TitleBar,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    pressable_action("titlebar-debug", bar, DebugActiveAction)
        .w(bar.button_size)
        .child(icon(
            &current_icon(cx, content.icons.debug),
            bar.icon_small,
            bar.run_green,
        ))
}

pub(super) fn more_button(
    bar: &TitleBar,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    pressable_action(
        "titlebar-more",
        bar,
        OpenToolwindowMenu(PanelName("project")),
    )
    .w(bar.button_size)
    .child(icon(
        &current_icon(cx, content.icons.more),
        bar.icon_small,
        bar.icon,
    ))
}

/// 新建会话分裂按钮：左段 [图标 + 文字]｜1×20 竖线｜右段 [▾]。
fn segment(
    id: &'static str,
    bar: &TitleBar,
    placeholder: &'static str,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let hover = bar.hover;
    let pressed = bar.pressed;
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .h(bar.button_size)
        .hover(|style| style.bg(hover))
        .active(|style| style.bg(pressed))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(TitleBarPlaceholderAction(placeholder.into())), cx);
        })
}

pub(super) fn new_chat_button(
    bar: &TitleBar,
    title: &str,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(bar.button_size)
        .child(
            segment("titlebar-new-chat", bar, "新建会话")
                .pl(bar.combo_padding)
                .pr(bar.newchat_divider_gap)
                .rounded_tl(bar.button_radius)
                .rounded_bl(bar.button_radius)
                .child(icon(
                    &current_icon(cx, content.icons.new_chat),
                    bar.icon_small,
                    bar.icon,
                ))
                .child(div().ml(bar.combo_icon_gap).child(label(title, bar))),
        )
        .child(
            div()
                .flex_none()
                .w(bar.separator_width)
                .h(bar.split_height)
                .bg(bar.separator),
        )
        .child(
            segment("titlebar-new-chat-menu", bar, "新建会话选项")
                .pl(bar.newchat_divider_gap)
                .pr(bar.combo_padding)
                .rounded_tr(bar.button_radius)
                .rounded_br(bar.button_radius)
                .child(chevron(bar, content, cx)),
        )
}

#[derive(Clone, Copy)]
pub(super) enum WindowAction {
    Minimize,
    Maximize,
    Close,
}

/// 自绘窗口按钮：47 宽、吃满栏高，Windows 上挂 `window_control_area` 交给系统命中测试，
/// 其他平台自己调 `minimize_window` / `zoom_window` / `remove_window`（与 kit 的 WindowControl 同构）。
///
/// Windows 上有两处必须照 kit `WindowControl` 来：① 按钮要 `occlude`，否则父级 `#bar` 的
/// `Drag` hitbox 也包含该点且在 `window_control_hitboxes` 里先插入，WM_NCHITTEST 永远返回
/// HTCAPTION，三键点不动；② 不能挂 `on_mouse_down` 去 `prevent_default/stop_propagation`，
/// 否则 GPUI 把 WM_NCLBUTTONDOWN 当已处理吞掉，既不记 `nc_button_pressed` 也不派发系统最小化/
/// 最大化/关闭。其余平台仍由 `on_click` 自己调窗口方法。
pub(super) fn window_button(
    bar: &TitleBar,
    icon_key: &str,
    action: WindowAction,
    aria_label: &'static str,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let (id, area) = match action {
        WindowAction::Minimize => ("titlebar-minimize", WindowControlArea::Min),
        WindowAction::Maximize => ("titlebar-maximize", WindowControlArea::Max),
        WindowAction::Close => ("titlebar-close", WindowControlArea::Close),
    };
    let hover = bar.hover;
    let pressed = bar.pressed;
    div()
        .id(id)
        .aria_label(aria_label)
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(bar.window_button_width)
        .h_full()
        .hover(|style| style.bg(hover))
        .active(|style| style.bg(pressed))
        .when(cfg!(target_os = "windows"), |this| {
            this.occlude().window_control_area(area)
        })
        .when(!cfg!(target_os = "windows"), |this| {
            this.on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_: &ClickEvent, window, cx| {
                cx.stop_propagation();
                match action {
                    WindowAction::Minimize => window.minimize_window(),
                    WindowAction::Maximize => window.zoom_window(),
                    WindowAction::Close => window.remove_window(),
                }
            })
        })
        .child(icon(
            &current_icon(cx, icon_key),
            bar.icon_small,
            bar.window_foreground,
        ))
}

pub(super) fn window_controls(
    bar: &TitleBar,
    maximized: bool,
    content: &TitleBarContent,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let (maximize_icon, maximize_label) = if maximized {
        (content.icons.restore, "还原")
    } else {
        (content.icons.maximize, "最大化")
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .h_full()
        .child(window_button(
            bar,
            content.icons.minimize,
            WindowAction::Minimize,
            "最小化",
            cx,
        ))
        .child(window_button(
            bar,
            maximize_icon,
            WindowAction::Maximize,
            maximize_label,
            cx,
        ))
        .child(window_button(
            bar,
            content.icons.close,
            WindowAction::Close,
            "关闭",
            cx,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_avatar_initials_follow_the_platform_word_rule() {
        // AvatarUtils.initials：keyide → K；多词取首词首字母 + 末词首字母。
        assert_eq!(initial("keyide"), "K");
        assert_eq!(initial("MyProject"), "M");
        assert_eq!(initial("my-project"), "MP");
        assert_eq!(initial("John Smith"), "JS");
    }
}
