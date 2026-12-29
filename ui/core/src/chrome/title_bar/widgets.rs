//! 顶栏控件的小积木。所有尺寸、圆角、间距与颜色都读 `TitleBar` 令牌，
//! 这里只做摆放；图标 key 来自产品安装的 `TitleBarContent`，字节由当前图标主题快照解析。
//!
//! 每个可见控件都由 `TitleBarFocus` 提供独立 `FocusHandle`（Tab 可达 + 键盘
//! Enter/Space 激活 + `focus_visible` 焦点环），禁用态走 `TitleBarDisabled` 令牌映射：
//! 阻断点击、退出 Tab 顺序并标记 `a11y_disabled`。

use std::sync::Arc;

use crate::design::{TitleBar, TitleBarContent, current_icon};
use gpui_kit::base::{A11yDisabledExt as _, TestSupportExt as _};
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, FocusHandle, FontWeight, Hsla, Image, ImageFormat,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, WindowControlArea, div, img,
    linear_color_stop, linear_gradient,
};

use super::dropdown::TitleBarDropdownKind;
use super::{
    DebugFromWidget, RunFromWidget, TitleBarControl, TitleBarDisabled, TitleBarFocus,
    ToggleMainMenu,
};
use crate::actions::builtin::{
    BuildProjectAction, DebugActiveAction, OpenTitleBarDropdown, OpenToolwindowMenu,
    RunActiveConfigAction, SearchEverywhereAction, StopActiveRunAction,
    ToggleSettingsEntryMenuAction,
};
use crate::panels::PanelName;

/// 标题栏控件渲染上下文：令牌 + 产品图标/文案 + 每控件焦点句柄 + 禁用位集。
#[derive(Clone, Copy)]
pub(super) struct WidgetCtx<'a> {
    pub bar: &'a TitleBar,
    pub content: &'a TitleBarContent,
    pub focus: &'a TitleBarFocus,
    pub disabled: TitleBarDisabled,
    pub workspace_actions: bool,
    pub cx: &'a App,
}

impl WidgetCtx<'_> {
    fn is_disabled(self, control: TitleBarControl) -> bool {
        self.disabled.contains(control)
    }

    fn handle(self, control: TitleBarControl) -> FocusHandle {
        self.focus
            .handle(control)
            .tab_stop(!self.is_disabled(control))
    }
}

/// 单色 SVG 一律经 `Icon::data` 走 alpha 掩模再按令牌染色：GPUI 的 `Icon` 只保留形状，
/// 烘焙色（`#CED0D6` / `#57965C`）不直接上屏。多色产品 logo 另走 `logo()` 的 `img` 路径。
fn icon(data: &[u8], size: Pixels, color: Hsla) -> Icon {
    Icon::default().data(data).size(size).text_color(color)
}

fn combo(
    ctx: WidgetCtx<'_>,
    control: TitleBarControl,
    menu: &'static str,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let bar = ctx.bar;
    let disabled = ctx.is_disabled(control);
    let hover = if disabled {
        Hsla::transparent_black()
    } else {
        bar.hover
    };
    let pressed = if disabled {
        Hsla::transparent_black()
    } else {
        bar.pressed
    };
    let ring = bar.foreground;
    let handle = ctx.handle(control);
    let menu_key = SharedString::from(menu);
    let menu_key_mouse = menu_key.clone();
    let menu_key_keyboard = menu_key;
    div()
        .id(control.id())
        .aria_label(control.label())
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .h(bar.button_size)
        .pl(bar.combo_padding)
        .pr(bar.combo_padding)
        .rounded(bar.button_radius)
        .opacity(if disabled { 0.4 } else { 1.0 })
        .track_focus(&handle)
        .focus_visible(move |style| style.border_1().border_color(ring))
        .hover(move |style| style.bg(hover))
        .active(move |style| style.bg(pressed))
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            if disabled {
                cx.stop_propagation();
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(
                Box::new(OpenTitleBarDropdown {
                    menu: menu_key_mouse.clone(),
                    anchor_x: f32::from(event.position.x),
                }),
                cx,
            );
        })
        .on_click(move |event: &ClickEvent, window, cx| {
            if disabled {
                cx.stop_propagation();
                return;
            }
            if !matches!(event, ClickEvent::Keyboard(_)) {
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(
                Box::new(OpenTitleBarDropdown {
                    menu: menu_key_keyboard.clone(),
                    anchor_x: f32::from(event.position().x),
                }),
                cx,
            );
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

fn chevron(ctx: WidgetCtx<'_>) -> impl IntoElement {
    icon(
        &current_icon(ctx.cx, ctx.content.icons.chevron),
        ctx.bar.icon_small,
        ctx.bar.icon,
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

pub(super) fn hamburger(ctx: WidgetCtx<'_>) -> impl IntoElement {
    let bar = ctx.bar;
    let disabled = ctx.is_disabled(TitleBarControl::Menu);
    let hover = if disabled {
        Hsla::transparent_black()
    } else {
        bar.hover
    };
    let pressed = if disabled {
        Hsla::transparent_black()
    } else {
        bar.pressed
    };
    let ring = bar.foreground;
    let handle = ctx.handle(TitleBarControl::Menu);
    div()
        .id("titlebar-menu")
        .aria_label("主菜单")
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(bar.button_size)
        .h(bar.button_size)
        .rounded(bar.button_radius)
        .opacity(if disabled { 0.4 } else { 1.0 })
        .track_focus(&handle)
        .focus_visible(move |style| style.border_1().border_color(ring))
        .hover(move |style| style.bg(hover))
        .active(move |style| style.bg(pressed))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if disabled {
                cx.stop_propagation();
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(ToggleMainMenu), cx);
        })
        .on_click(move |event: &ClickEvent, window, cx| {
            if disabled {
                cx.stop_propagation();
                return;
            }
            if !matches!(event, ClickEvent::Keyboard(_)) {
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(ToggleMainMenu), cx);
        })
        .child(icon(
            &current_icon(ctx.cx, ctx.content.icons.menu),
            bar.icon_large,
            bar.icon,
        ))
        .a11y_disabled(disabled)
}

pub(super) fn project_combo(ctx: WidgetCtx<'_>, name: &str) -> impl IntoElement {
    let disabled = ctx.is_disabled(TitleBarControl::Project);
    combo(
        ctx,
        TitleBarControl::Project,
        TitleBarDropdownKind::Project.key(),
    )
    .child(avatar(ctx.bar, name))
    .child(div().ml(ctx.bar.combo_icon_gap).child(label(name, ctx.bar)))
    .child(div().ml(ctx.bar.combo_chevron_gap).child(chevron(ctx)))
    .a11y_disabled(disabled)
}

pub(super) fn branch_combo(ctx: WidgetCtx<'_>, branch: &str) -> impl IntoElement {
    let disabled = ctx.is_disabled(TitleBarControl::Branch);
    combo(
        ctx,
        TitleBarControl::Branch,
        TitleBarDropdownKind::Branch.key(),
    )
    .child(icon(
        &current_icon(ctx.cx, ctx.content.icons.branch),
        ctx.bar.icon_small,
        ctx.bar.icon,
    ))
    .child(
        div()
            .ml(ctx.bar.combo_icon_gap)
            .child(label(branch, ctx.bar)),
    )
    .child(div().ml(ctx.bar.combo_chevron_gap).child(chevron(ctx)))
    .a11y_disabled(disabled)
}

pub(super) fn home_combo(ctx: WidgetCtx<'_>, title: &str) -> impl IntoElement {
    let disabled = ctx.is_disabled(TitleBarControl::Home);
    combo(ctx, TitleBarControl::Home, TitleBarDropdownKind::Home.key())
        .aria_label(title.to_string())
        .child(icon(
            &current_icon(ctx.cx, ctx.content.icons.home),
            ctx.bar.icon_small,
            ctx.bar.icon,
        ))
        .child(div().ml(ctx.bar.home_icon_gap).child(label(title, ctx.bar)))
        .child(div().ml(ctx.bar.combo_chevron_gap).child(chevron(ctx)))
        .a11y_disabled(disabled)
}

pub(super) fn profile_combo(ctx: WidgetCtx<'_>, profile: &str) -> impl IntoElement {
    let disabled = ctx.is_disabled(TitleBarControl::Profile);
    combo(
        ctx,
        TitleBarControl::Profile,
        TitleBarDropdownKind::Profile.key(),
    )
    .child(label(profile, ctx.bar))
    .child(div().ml(ctx.bar.combo_chevron_gap).child(chevron(ctx)))
    .a11y_disabled(disabled)
}

pub(super) fn run_config_combo(ctx: WidgetCtx<'_>, name: &str) -> impl IntoElement {
    let disabled = ctx.is_disabled(TitleBarControl::RunConfig);
    combo(
        ctx,
        TitleBarControl::RunConfig,
        TitleBarDropdownKind::RunConfig.key(),
    )
    .aria_label(name.to_owned())
    .child(icon(
        &current_icon(ctx.cx, ctx.content.icons.run_configuration),
        ctx.bar.icon_small,
        ctx.bar.icon,
    ))
    .child(div().ml(ctx.bar.combo_icon_gap).child(label(name, ctx.bar)))
    .child(div().ml(ctx.bar.combo_chevron_gap).child(chevron(ctx)))
    .a11y_disabled(disabled)
}

pub(super) fn search_button(ctx: WidgetCtx<'_>) -> impl IntoElement {
    pressable_action(ctx, TitleBarControl::Search, SearchEverywhereAction)
        .w(ctx.bar.button_size)
        .child(icon(
            &current_icon(ctx.cx, ctx.content.icons.search),
            ctx.bar.icon_large,
            ctx.bar.icon,
        ))
        .a11y_disabled(ctx.is_disabled(TitleBarControl::Search))
}

pub(super) fn settings_button(ctx: WidgetCtx<'_>) -> impl IntoElement {
    pressable_action(
        ctx,
        TitleBarControl::Settings,
        ToggleSettingsEntryMenuAction,
    )
    .w(ctx.bar.button_size)
    .child(icon(
        &current_icon(ctx.cx, ctx.content.icons.settings),
        ctx.bar.icon_large,
        ctx.bar.icon,
    ))
    .a11y_disabled(ctx.is_disabled(TitleBarControl::Settings))
}

/// 带动作的标题栏按钮：统一 hover/pressed/focus-visible/disabled 形状，点击或键盘
/// Enter/Space 派发动作（禁用时阻断并退出 Tab 顺序）。
fn pressable_action<A: gpui_kit::Action + Clone + 'static>(
    ctx: WidgetCtx<'_>,
    control: TitleBarControl,
    action: A,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let bar = ctx.bar;
    let disabled = ctx.is_disabled(control);
    let hover = if disabled {
        Hsla::transparent_black()
    } else {
        bar.hover
    };
    let pressed = if disabled {
        Hsla::transparent_black()
    } else {
        bar.pressed
    };
    let ring = bar.foreground;
    let handle = ctx.handle(control);
    let mouse_action = action.clone();
    let keyboard_action = action;
    div()
        .id(control.id())
        .aria_label(control.label())
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(bar.button_size)
        .rounded(bar.button_radius)
        .opacity(if disabled { 0.4 } else { 1.0 })
        .track_focus(&handle)
        .focus_visible(move |style| style.border_1().border_color(ring))
        .hover(move |style| style.bg(hover))
        .active(move |style| style.bg(pressed))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if disabled {
                cx.stop_propagation();
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(mouse_action.clone()), cx);
        })
        .on_click(move |event: &ClickEvent, window, cx| {
            if disabled {
                cx.stop_propagation();
                return;
            }
            if !matches!(event, ClickEvent::Keyboard(_)) {
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(keyboard_action.clone()), cx);
        })
}

pub(super) fn build_button(ctx: WidgetCtx<'_>) -> impl IntoElement {
    pressable_action(ctx, TitleBarControl::Build, BuildProjectAction)
        .w(ctx.bar.button_size)
        .child(icon(
            &current_icon(ctx.cx, ctx.content.icons.build),
            ctx.bar.icon_small,
            ctx.bar.icon,
        ))
        .a11y_disabled(ctx.is_disabled(TitleBarControl::Build))
}

/// 运行中态的主按钮和停止按钮要有实心背景（绿色重跑 / 红色停止），hover/pressed 不再顶掉底色。
fn solid_action<A: gpui_kit::Action + Clone + 'static>(
    ctx: WidgetCtx<'_>,
    control: TitleBarControl,
    action: A,
    background: Hsla,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let bar = ctx.bar;
    let disabled = ctx.is_disabled(control);
    let ring = bar.foreground;
    let handle = ctx.handle(control);
    let mouse_action = action.clone();
    let keyboard_action = action;
    div()
        .id(control.id())
        .aria_label(control.label())
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(bar.button_size)
        .h(bar.button_size)
        .rounded(bar.button_radius)
        .bg(if disabled {
            background.opacity(0.4)
        } else {
            background
        })
        .opacity(if disabled { 0.5 } else { 1.0 })
        .track_focus(&handle)
        .focus_visible(move |style| style.border_1().border_color(ring))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if disabled {
                cx.stop_propagation();
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(mouse_action.clone()), cx);
        })
        .on_click(move |event: &ClickEvent, window, cx| {
            if disabled {
                cx.stop_propagation();
                return;
            }
            if !matches!(event, ClickEvent::Keyboard(_)) {
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            window.dispatch_action(Box::new(keyboard_action.clone()), cx);
        })
}

pub(super) fn run_button(ctx: WidgetCtx<'_>, running: bool) -> AnyElement {
    if ctx.workspace_actions {
        run_button_with_action(ctx, running, RunFromWidget)
    } else {
        run_button_with_action(ctx, running, RunActiveConfigAction)
    }
}

fn run_button_with_action<A: gpui_kit::Action + Clone + 'static>(
    ctx: WidgetCtx<'_>,
    running: bool,
    action: A,
) -> AnyElement {
    let bar = ctx.bar;
    let disabled = ctx.is_disabled(TitleBarControl::Run);
    if running {
        solid_action(ctx, TitleBarControl::Run, action, bar.running_background)
            .child(icon(
                &current_icon(ctx.cx, ctx.content.icons.rerun),
                bar.icon_small,
                bar.running_foreground,
            ))
            .a11y_disabled(disabled)
            .into_any_element()
    } else {
        pressable_action(ctx, TitleBarControl::Run, action)
            .w(bar.button_size)
            .child(icon(
                &current_icon(ctx.cx, ctx.content.icons.run),
                bar.icon_small,
                bar.run_green,
            ))
            .a11y_disabled(disabled)
            .into_any_element()
    }
}

pub(super) fn stop_button(ctx: WidgetCtx<'_>) -> AnyElement {
    let bar = ctx.bar;
    let disabled = ctx.is_disabled(TitleBarControl::Stop);
    solid_action(
        ctx,
        TitleBarControl::Stop,
        StopActiveRunAction,
        bar.stop_background,
    )
    .child(icon(
        &current_icon(ctx.cx, ctx.content.icons.stop),
        bar.icon_small,
        bar.running_foreground,
    ))
    .a11y_disabled(disabled)
    .into_any_element()
}

pub(super) fn debug_button(ctx: WidgetCtx<'_>) -> impl IntoElement {
    let button = if ctx.workspace_actions {
        pressable_action(ctx, TitleBarControl::Debug, DebugFromWidget)
    } else {
        pressable_action(ctx, TitleBarControl::Debug, DebugActiveAction)
    };
    button
        .w(ctx.bar.button_size)
        .child(icon(
            &current_icon(ctx.cx, ctx.content.icons.debug),
            ctx.bar.icon_small,
            ctx.bar.run_green,
        ))
        .a11y_disabled(ctx.is_disabled(TitleBarControl::Debug))
}

pub(super) fn more_button(ctx: WidgetCtx<'_>) -> impl IntoElement {
    pressable_action(
        ctx,
        TitleBarControl::More,
        OpenToolwindowMenu(PanelName("project")),
    )
    .w(ctx.bar.button_size)
    .child(icon(
        &current_icon(ctx.cx, ctx.content.icons.more),
        ctx.bar.icon_small,
        ctx.bar.icon,
    ))
    .a11y_disabled(ctx.is_disabled(TitleBarControl::More))
}

/// 新建会话分裂按钮：左段 [图标 + 文字]｜1×20 竖线｜右段 [▾]。
/// AI 会话后端未接入：整组按 IDEA 禁用态渲染（0.4 弱化、a11y 禁用、不进 Tab 顺序、
/// 不派发假动作/占位通知）；会话能力接线后再转可用。尺寸/圆角/分隔线照实测。
pub(super) fn new_chat_button(ctx: WidgetCtx<'_>, title: &str) -> impl IntoElement {
    let bar = ctx.bar;
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(bar.button_size)
        .opacity(0.4)
        .child(
            div()
                .id(TitleBarControl::NewChat.id())
                .test_support()
                .flex()
                .flex_none()
                .items_center()
                .h(bar.button_size)
                .pl(bar.combo_padding)
                .pr(bar.newchat_divider_gap)
                .rounded_tl(bar.button_radius)
                .rounded_bl(bar.button_radius)
                .child(icon(
                    &current_icon(ctx.cx, ctx.content.icons.new_chat),
                    bar.icon_small,
                    bar.icon,
                ))
                .child(div().ml(bar.combo_icon_gap).child(label(title, bar)))
                .a11y_disabled(true),
        )
        .child(
            div()
                .flex_none()
                .w(bar.separator_width)
                .h(bar.split_height)
                .bg(bar.separator),
        )
        .child(
            div()
                .id(TitleBarControl::NewChatMenu.id())
                .test_support()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(bar.button_size)
                .pl(bar.newchat_divider_gap)
                .pr(bar.combo_padding)
                .rounded_tr(bar.button_radius)
                .rounded_br(bar.button_radius)
                .child(chevron(ctx))
                .a11y_disabled(true),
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

pub(super) fn window_controls(ctx: WidgetCtx<'_>, maximized: bool) -> impl IntoElement {
    let bar = ctx.bar;
    let content = ctx.content;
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
            ctx.cx,
        ))
        .child(window_button(
            bar,
            maximize_icon,
            WindowAction::Maximize,
            maximize_label,
            ctx.cx,
        ))
        .child(window_button(
            bar,
            content.icons.close,
            WindowAction::Close,
            "关闭",
            ctx.cx,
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
