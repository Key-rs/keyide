//! 设置入口菜单测试（P7.4）：CLion 菜单项/顺序/图标/快捷键、键盘与外部点击关闭、占位项通知。

use super::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, InteractiveElement as _, IntoElement, Keystroke,
    ParentElement as _, Render, Styled as _, TestAppContext, TestSupportExt as _,
    VisualTestContext, div, size,
};
use std::cell::RefCell;
use std::rc::Rc;

struct Harness {
    menu: Entity<SettingsEntryMenu>,
}

impl Harness {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            menu: cx.new(SettingsEntryMenu::new),
        }
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("menu-harness")
            .size_full()
            .relative()
            .child(
                div()
                    .id("menu-outside")
                    .test_support()
                    .absolute()
                    .left(px(10.))
                    .top(px(10.))
                    .size(px(40.)),
            )
            .child(self.menu.clone())
    }
}

fn open_harness(cx: &mut TestAppContext) -> (Entity<Harness>, &'static mut VisualTestContext) {
    cx.update(|cx| {
        crate::app::init(cx);
    });
    let slot: Rc<RefCell<Option<Entity<Harness>>>> = Rc::new(RefCell::new(None));
    let slot_in = slot.clone();
    let window: AnyWindowHandle = cx
        .open_window(size(px(800.), px(600.)), move |window, cx| {
            let harness = cx.new(Harness::new);
            *slot_in.borrow_mut() = Some(harness.clone());
            gpui_kit::base::Root::new(harness, window, cx)
        })
        .into();
    let harness = slot.borrow_mut().take().expect("Harness entity");
    let cx = VisualTestContext::from_window(window, cx).into_mut();
    cx.run_until_parked();
    (harness, cx)
}

fn toggle_menu(view: &Entity<Harness>, window: &mut Window, cx: &mut App) {
    view.update(cx, |harness, cx| {
        harness.menu.update(cx, |menu, cx| menu.toggle(window, cx));
    });
}

#[gpui_kit::test]
fn settings_entry_menu_copies_clion_entries_icons_shortcuts_and_dismisses(cx: &mut TestAppContext) {
    let (view, cx) = open_harness(cx);
    cx.update(|window, cx| {
        let menu = view.read(cx).menu.clone();
        window.render_frame(cx);
        assert!(window.try_find("settings-entry-menu").is_none());
        toggle_menu(&view, window, cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-entry-menu").is_some());
        assert_eq!(menu.read(cx).selected_index(), Some(0));

        let expected: [(&str, &str); 8] = [
            ("settings-menu-run-anything", "运行任何内容…"),
            ("settings-menu-open-settings", "设置…"),
            ("settings-menu-plugins", "插件…"),
            ("settings-menu-backup-sync", "Backup and Sync…"),
            ("settings-menu-theme", "主题…"),
            ("settings-menu-keymap", "按键映射…"),
            ("settings-menu-view-mode", "视图模式…"),
            ("settings-menu-customize-toolbar", "自定义主工具栏"),
        ];
        let mut last_y = f32::MIN;
        let panel = window.find("settings-entry-menu").bounds();
        assert!((f32::from(panel.size.width) - 200.).abs() <= 1.);
        assert!(
            (f32::from(panel.size.height) - 246.).abs() <= 1.,
            "CLion 新 UI 弹出菜单高应为 246（2 边框 + 16 上下内边距 + 8×24 行 + 4×9 分隔线），实测 {}",
            f32::from(panel.size.height)
        );
        for (id, label) in expected {
            let bounds = window.find(id).bounds();
            assert!(f32::from(bounds.origin.y) > last_y, "{id} 应排在上一项下方");
            assert!(
                (f32::from(bounds.size.height) - 24.).abs() <= 1.,
                "CLion 新 UI 列表行高应为 24，{id} 实测 {}",
                f32::from(bounds.size.height)
            );
            last_y = f32::from(bounds.origin.y);
            assert_eq!(window.find(id).label(), Some(label));
        }
        for index in 0..4 {
            assert!(
                window
                    .try_find(format!("settings-menu-separator-{index}"))
                    .is_some(),
                "缺少分隔线 {index}"
            );
        }
        assert_eq!(
            window
                .find("settings-menu-shortcut-settings-menu-run-anything")
                .label(),
            Some("Ctrl Ctrl")
        );
        assert_eq!(
            window
                .find("settings-menu-shortcut-settings-menu-open-settings")
                .label(),
            Some("Ctrl+Alt+S")
        );
        assert_eq!(
            window
                .find("settings-menu-status-settings-menu-backup-sync")
                .label(),
            Some("关闭")
        );
        assert!(
            window
                .try_find("settings-menu-arrow-settings-menu-customize-toolbar")
                .is_some(),
            "自定义主工具栏应有子菜单箭头"
        );

        // ↓ 跳过分隔线落到“设置…”（MENU_ENTRIES 下标 2）；Esc 关闭。
        window.dispatch_keystroke(Keystroke::parse("down").unwrap(), cx);
        window.render_frame(cx);
        assert_eq!(menu.read(cx).selected_index(), Some(2));
        window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-entry-menu").is_none());
        assert_eq!(menu.read(cx).selected_index(), None);

        // 重新打开后点击外部关闭。
        toggle_menu(&view, window, cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-entry-menu").is_some());
        window.click("menu-outside", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-entry-menu").is_none());
    });
}

#[gpui_kit::test]
fn settings_entry_menu_placeholder_item_closes_menu_and_notifies(cx: &mut TestAppContext) {
    let (view, cx) = open_harness(cx);
    cx.update(|window, cx| {
        let menu = view.read(cx).menu.clone();
        window.render_frame(cx);
        toggle_menu(&view, window, cx);
        window.render_frame(cx);
        window.click("settings-menu-plugins", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-entry-menu").is_none());
        assert_eq!(menu.read(cx).selected_index(), None);
    });
}
