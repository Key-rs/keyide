//! 汉堡按钮展开的顶部菜单（IntelliJ `ExpandableMenu` + `MainMenuButton` 的 gpui 版）。
//!
//! 平台行为（`_ref/intellij-community` 的 `ExpandableMenu.kt` / `MainMenuButton.kt`）：
//! - 点 ☰（`ShowMode` 非合并态）→ 展开横向菜单条（从 logo 右缘 44 起铺到窗口右缘），
//!   并把第一组（`getItemToSelect()` 返回下标 0 = `文件(F)`）的弹出菜单自动打开；
//! - 菜单条面板宽度 = 菜单内容宽 + 12，右侧 1px 边用 header 底色；剩余区域盖一层
//!   header 底色 60% 的遮罩（`ExpandableMenu.ALPHA = (255 * 0.6)`），点遮罩关闭；
//! - 弹出菜单：选中项派发动作并关闭；Esc / 点外部由 `PopupMenu` 的 dismiss 链路关闭，
//!   同时 `DismissEvent` 让整条展开菜单收起，回到 ☰ 工具栏；有菜单激活时悬停其它标题切换菜单。
//!
//! 复用 `carrier::refresh` 维护的 `GlobalState::app_menus()` 快照，内核一行不改。

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::GlobalState;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, DismissEvent, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, MouseButton, ObjectFit, OwnedMenu, OwnedMenuItem,
    ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Subscription, Window, anchored, deferred, div, img, point, px,
};

use keyide_ui::design::{
    current_chrome, current_title_bar, current_title_bar_gradient, open_gradient_params,
};

/// 遮罩不透明度：`ExpandableMenu.ALPHA = (255 * 0.6).toInt()`，用 header 底色叠 60%。
const SHADOW_ALPHA: f32 = 0.6;

pub struct ExpandedMenu {
    expanded: bool,
    selected: Option<usize>,
    popup: Option<Entity<PopupMenu>>,
    popup_origin: Point<Pixels>,
    dismiss_subscription: Option<Subscription>,
    action_context: Option<FocusHandle>,
    /// 每个顶层菜单项在本帧布局里的左缘（窗口坐标），给弹出菜单的 `anchored().position` 用。
    /// 上一帧的菜单条布局已经量过；首帧自动打开第一项时按面板左缘 44 兜底。
    item_lefts: Rc<RefCell<Vec<Pixels>>>,
}

impl ExpandedMenu {
    pub fn new(cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            expanded: false,
            selected: None,
            popup: None,
            popup_origin: Point::default(),
            dismiss_subscription: None,
            action_context: None,
            item_lefts: Rc::new(RefCell::new(Vec::new())),
        })
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// 点 ☰：未展开 → 打开并自动展开第一组菜单；已展开 → 收起（`switchState` 的 toggle 语义）。
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.expanded {
            self.close(window, cx);
        } else {
            self.expanded = true;
            self.open(0, window, cx);
            cx.notify();
        }
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.expanded && self.popup.is_none() {
            return;
        }
        self.expanded = false;
        self.selected = None;
        self.popup = None;
        self.dismiss_subscription = None;
        if let Some(context) = self.action_context.take()
            && !context.contains_focused(window, cx)
        {
            window.focus(&context, cx);
        }
        cx.notify();
    }

    fn toggle_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected == Some(index) {
            self.close(window, cx);
        } else if self.expanded {
            self.open(index, window, cx);
            cx.notify();
        }
    }

    fn hover_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.expanded && self.selected.is_some() && self.selected != Some(index) {
            self.open(index, window, cx);
            cx.notify();
        }
    }

    fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.popup = None;
        self.dismiss_subscription = None;
        let menu = {
            let menus = GlobalState::global(cx).app_menus();
            menus.get(index).cloned()
        };
        let Some(menu) = menu else {
            self.close(window, cx);
            return;
        };
        if self.action_context.is_none() {
            self.action_context = window.focused(cx);
        }
        let Some(bar) = current_title_bar(cx) else {
            return;
        };
        let Some(chrome) = current_chrome(cx) else {
            return;
        };
        let height = chrome.title_bar_height;
        let panel_left = bar.logo_inset + bar.logo_size + bar.header_gap;
        let x = self
            .item_lefts
            .borrow()
            .get(index)
            .copied()
            .unwrap_or(panel_left);
        // JMenu 的弹出菜单贴菜单项下缘：项盒 30 高居中在 40 栏里 → y = (h + 30)/2 = 35。
        let y = px((f32::from(height) + f32::from(bar.button_size)) / 2.);
        self.popup_origin = point(x, y);
        let context = self.action_context.clone();
        let popup = build_popup(window, cx, &menu, context);

        let focus = popup.read(cx).focus_handle(cx);
        if !focus.contains_focused(window, cx) {
            focus.focus(window, cx);
        }
        self.dismiss_subscription = Some(cx.subscribe_in(
            &popup,
            window,
            |_this, source: &Entity<PopupMenu>, _: &DismissEvent, window, cx| {
                // 平台 ExpandableMenu 用 invokeLater 延迟决定收起：点另一个顶层菜单时，
                // 旧的 popup 先发 Dismiss，紧接着新菜单替换进来，不能当场把整条收起。
                let source = source.clone();
                cx.defer_in(window, move |this, window, cx| {
                    if this.popup.as_ref() == Some(&source) {
                        this.close(window, cx);
                    }
                });
            },
        ));
        self.selected = Some(index);
        self.popup = Some(popup);
    }
}

/// 把 `GlobalState` 里的 `OwnedMenu` 快照转成 kit `PopupMenu`（递归子菜单）。
///
/// `OwnedMenuItem` 的 `action` 可以 `boxed_clone`，所以先克隆整棵再进 builder，
/// 避免在 builder 闭包里再借 `App`。
fn build_popup(
    window: &mut Window,
    cx: &mut App,
    menu: &OwnedMenu,
    action_context: Option<FocusHandle>,
) -> Entity<PopupMenu> {
    let mut items = Vec::new();
    for item in &menu.items {
        match item {
            OwnedMenuItem::Separator => items.push(PopupMenuItem::separator()),
            OwnedMenuItem::SystemMenu(_) => {}
            OwnedMenuItem::Submenu(submenu) => {
                let child = build_popup(window, cx, submenu, action_context.clone());
                items.push(
                    PopupMenuItem::submenu(submenu.name.clone(), child).disabled(submenu.disabled),
                );
            }
            OwnedMenuItem::Action {
                name,
                action,
                checked,
                disabled,
                ..
            } => items.push(
                PopupMenuItem::new(name.clone())
                    .action(action.boxed_clone())
                    .checked(*checked)
                    .disabled(*disabled),
            ),
        }
    }
    let label = menu.name.clone();
    PopupMenu::build(window, cx, move |mut popup, _, _| {
        if let Some(context) = action_context {
            popup = popup.action_context(context);
        }
        popup = popup.accessibility_label(label);
        for item in items {
            popup = popup.item(item);
        }
        popup
    })
}

impl Render for ExpandedMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.expanded {
            return div().size_full().into_any_element();
        }
        let Some(bar) = current_title_bar(cx) else {
            return div().size_full().into_any_element();
        };
        let Some(chrome) = current_chrome(cx) else {
            return div().size_full().into_any_element();
        };
        let height = chrome.title_bar_height;
        let overlay_left = bar.logo_inset + bar.logo_size + bar.header_gap;
        let params = open_gradient_params(&bar, height);
        let backdrop = img(Arc::new(current_title_bar_gradient(cx, params)))
            .absolute()
            .top_0()
            .left(-overlay_left)
            .w(bar.open_gradient_left + bar.gradient_width)
            .h(height)
            .object_fit(ObjectFit::Fill);
        let titles: Vec<SharedString> = GlobalState::global(cx)
            .app_menus()
            .iter()
            .map(|menu| menu.name.clone())
            .collect();
        let popup = self.popup.clone();
        let popup_origin = self.popup_origin;
        let view = cx.entity();
        let hover = bar.hover;
        let item_lefts = self.item_lefts.clone();

        let menu_strip = div()
            .id("keyide-expanded-menu")
            .test_support()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h_full()
            .overflow_hidden()
            .pr(bar.menu_panel_extra)
            .border_r(bar.separator_width)
            .border_color(bar.background)
            .bg(bar.background)
            .child(backdrop)
            .children(titles.into_iter().enumerate().map(|(ix, title)| {
                let view_click = view.clone();
                let view_hover = view.clone();
                let lefts = item_lefts.clone();
                let selected = self.selected == Some(ix);
                div()
                    .id(ix)
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(bar.button_size)
                    .px(bar.menu_item_padding_x)
                    .rounded(bar.button_radius)
                    .hover(|style| style.bg(hover))
                    .when(selected, |this| this.bg(hover))
                    .text_size(bar.menu_font_size)
                    .text_color(bar.foreground)
                    .whitespace_nowrap()
                    .child(title)
                    .child(
                        gpui_kit::canvas(
                            move |bounds, _, _| {
                                let mut lefts = lefts.borrow_mut();
                                if lefts.len() <= ix {
                                    lefts.resize(ix + 1, px(0.));
                                }
                                lefts[ix] = bounds.origin.x;
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .on_hover(move |hovered, window, cx| {
                        if *hovered {
                            view_hover.update(cx, |this, cx| this.hover_menu(ix, window, cx));
                        }
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        view_click.update(cx, |this, cx| this.toggle_menu(ix, window, cx));
                    })
                    .when(selected, |this| {
                        this.when_some(popup.clone(), |this, popup| {
                            this.child(deferred(
                                anchored()
                                    .position(popup_origin)
                                    .snap_to_window_with_margin(px(8.))
                                    .child(div().occlude().child(popup)),
                            ))
                        })
                    })
            }));

        let view_shadow = view.clone();
        div()
            .id("keyide-expanded-overlay")
            .test_support()
            .flex()
            .size_full()
            .child(menu_strip)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .bg(bar.background.opacity(SHADOW_ALPHA))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        view_shadow.update(cx, |this, cx| this.close(window, cx));
                    }),
            )
            .into_any_element()
    }
}

/// 给测试/断言用：返回一组可读的内部状态；渲染路径不读。
#[cfg(test)]
impl ExpandedMenu {
    pub(crate) fn selected_index(&self) -> Option<usize> {
        self.selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::title_bar::{TitleBarMode, TitleBarProject, ToggleMainMenu, title_bar};
    use gpui_kit::component::menu::AppMenuBar;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        Context, Modifiers, MouseButton, Render, TestAppContext, VisualTestContext, Window, div,
        point, px, size,
    };

    struct Harness {
        menu: Entity<ExpandedMenu>,
        app_bar: Entity<AppMenuBar>,
        focus: FocusHandle,
    }

    impl Harness {
        fn on_toggle(&mut self, _: &ToggleMainMenu, window: &mut Window, cx: &mut Context<Self>) {
            self.menu.update(cx, |menu, cx| menu.toggle(window, cx));
            cx.notify();
        }
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let overlay = self
                .menu
                .read(cx)
                .is_expanded()
                .then(|| self.menu.clone().into_any_element());
            div()
                .size_full()
                .track_focus(&self.focus)
                .on_action(cx.listener(Self::on_toggle))
                .child(title_bar(
                    Some(TitleBarProject {
                        name: "keyide",
                        branch: "main",
                        profile: "dev",
                        run_configuration: "Run keyide",
                    }),
                    TitleBarMode::Hamburger,
                    self.app_bar.clone(),
                    overlay,
                    false,
                    false,
                    cx,
                ))
        }
    }

    fn open(cx: &mut TestAppContext) -> (VisualTestContext, Entity<ExpandedMenu>) {
        cx.update(crate::app::init);
        let menu = cx.update(ExpandedMenu::new);
        let app_bar = cx.update(crate::action::carrier::install_bar);
        let focus = cx.update(|cx| cx.focus_handle());
        let focus_for_harness = focus.clone();
        let menu_for_harness = menu.clone();
        let window = cx.open_window(size(px(1384.), px(700.)), move |_, _| Harness {
            menu: menu_for_harness,
            app_bar,
            focus: focus_for_harness,
        });
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.update(|window, cx| {
            focus.focus(window, cx);
            window.draw(cx).clear(cx);
        });
        (vcx, menu)
    }

    fn click(cx: &mut VisualTestContext, x: f32, y: f32) {
        let at = point(px(x), px(y));
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
    }

    #[gpui_kit::test]
    fn clicking_the_hamburger_expands_the_menu_and_opens_file(cx: &mut TestAppContext) {
        let (mut cx, menu) = open(cx);
        click(&mut cx, 59., 20.);
        cx.update(|_, cx| {
            assert!(menu.read(cx).is_expanded());
            assert_eq!(menu.read(cx).selected_index(), Some(0));
        });
        let (strip, popup) = cx.update(|window, _| {
            (
                window.find("keyide-expanded-menu").bounds(),
                window.find("popup-menu").bounds(),
            )
        });
        assert_eq!(f32::from(strip.origin.x), 44.);
        assert!((f32::from(popup.origin.x) - 44.).abs() <= 1.);
        assert_eq!(f32::from(popup.origin.y), 35.);
        // 弹出菜单开着时悬停另一个顶层标题：切到那一组，不能把整条收起。
        cx.simulate_mouse_move(point(px(120.), px(20.)), None, Modifiers::default());
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        cx.update(|_, cx| {
            assert!(menu.read(cx).is_expanded());
            assert_eq!(menu.read(cx).selected_index(), Some(1));
        });
        let second = cx.update(|window, _| window.find("popup-menu").bounds());
        // 12px 菜单字号：第 2 项（编辑）左缘在 headless 字体度量下约 x92（13px 时为 95.5）。
        assert!((f32::from(second.origin.x) - 92.).abs() <= 1.);
        assert_eq!(f32::from(second.origin.y), 35.);
        // 点遮罩（右侧空白区）关闭，与 ExpandableMenu 的 ShadowComponent 一致。
        click(&mut cx, 1200., 300.);
        cx.update(|_, cx| assert!(!menu.read(cx).is_expanded()));
    }
}
