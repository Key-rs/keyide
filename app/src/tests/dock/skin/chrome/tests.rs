use super::header::*;
use crate::dock::test_harness::{open, open_in};
use crate::plugin::PanelName;
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext as _, TestAppContext};

#[gpui_kit::test]
fn the_header_band_takes_the_theme_height_not_the_library_thirty(cx: &mut TestAppContext) {
    let handle = open(cx, &[PanelName("project")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let want = f32::from(
            keyide_ui::api::design::current_header(cx)
                .expect("header tokens")
                .height,
        );
        let band = f32::from(window.find(HEADER_ID).bounds().size.height);
        assert_eq!(band, want, "面板头高度该来自令牌，而不是库内写死的 30");
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_title_starts_at_the_header_label_inset(cx: &mut TestAppContext) {
    let handle = open(cx, &[PanelName("project")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let want = f32::from(
            keyide_ui::api::design::current_header(cx)
                .expect("header tokens")
                .label_insets
                .left,
        );
        let band = window.find(HEADER_ID).bounds();
        let title = window.find(HEADER_TITLE_ID).bounds();
        // 实测锚点：IDEA 的「项目」文字起点 x53 = 竖条 41 + 12，也就是带内 12。
        assert_eq!(
            f32::from(title.origin.x - band.origin.x),
            want,
            "标题起点的内缩该读 ToolWindow.Header.labelLeftRightInsets"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn two_panels_turn_the_band_into_tabs_without_any_underline(cx: &mut TestAppContext) {
    // 新 UI 的标签绘制器是 `IslandsTabPainter`，它的 `paintUnderline` 是空函数
    // （IslandsTabPainter.kt:152-153），选中标签只画圆角矩形填充加描边（:170-201）。
    // 会画线的是旧 UI 的 `JBDefaultTabPainter.paintUnderline`（:73-86），本主题走不到。
    // 实测印证：IDEA 无损图里 `#4A88C7` 在面板头带零命中，只散在文件树与编辑区文字上。
    let handle = open(cx, &[PanelName("project"), PanelName("commit")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let band = window.find(HEADER_ID).bounds();
        let first = window.find((TAB_ID, 0usize)).bounds();
        let second = window.find((TAB_ID, 1usize)).bounds();

        assert!(
            window.try_find((HEADER_UNDERLINE_ID, 0usize)).is_none(),
            "新 UI 不画下划线，选中的标签格里冒出了下划线元素"
        );
        assert!(window.try_find((HEADER_UNDERLINE_ID, 1usize)).is_none());
        // 两格是 IDEA 2026.3 的圆角 chip：首格距面板左缘 tab_left、高 tab_height，
        // 第二格排在第一格右侧 tab_gap 处；右侧有 more/hide 动作。
        let tokens = keyide_ui::api::design::current_header(cx).expect("header tokens");
        assert_eq!(
            f32::from(first.origin.x),
            f32::from(band.origin.x) + f32::from(tokens.tab_left)
        );
        assert_eq!(f32::from(first.size.height), f32::from(tokens.tab_height));
        assert_eq!(f32::from(second.size.height), f32::from(tokens.tab_height));
        assert_eq!(
            f32::from(second.origin.x),
            f32::from(first.origin.x) + f32::from(first.size.width) + f32::from(tokens.tab_gap),
            "标签 chip 之间应留 tab_gap"
        );
        let actions = window.find(HEADER_ACTIONS_ID).bounds();
        assert!(window.try_find(HEADER_MORE_ID).is_some());
        let hide = window.find(HEADER_HIDE_ID).bounds();
        assert_eq!(
            f32::from(hide.origin.x + hide.size.width) + f32::from(tokens.tab_left),
            f32::from(actions.origin.x + actions.size.width),
            "hide 按钮右缘应留 tab_left"
        );
    })
    .unwrap();
}

#[test]
fn the_gate_keeps_only_the_two_conditions_m4_can_model() {
    // 四条件里 M4 只对应得上前两条：`anchor == BOTTOM` 与 `TABBED && contentCount > 1`。
    // 逐条摆开，是为了让"把门写成恒真/恒假"这种变异有地方咬。
    assert!(draws_bottom_line(Some(DockPlacement::Bottom), 1));
    assert!(draws_bottom_line(Some(DockPlacement::Left), 2));
    assert!(draws_bottom_line(Some(DockPlacement::Right), 3));
    assert!(!draws_bottom_line(Some(DockPlacement::Right), 1));
    assert!(!draws_bottom_line(Some(DockPlacement::Left), 0));
    // 中心区不是工具窗口；查不到归属维持改动前的行为。
    assert!(draws_bottom_line(Some(DockPlacement::Center), 1));
    assert!(draws_bottom_line(None, 1));
}

/// 底线落在带的最后一行：贴底、满宽、1 像素高。这几条断言同时钉住"线改成元素"之后
/// 内容区仍是上面 40 行——带高与下划线锚点由另两条测试守。
fn assert_line_hugs_the_band_bottom(window: &gpui_kit::Window) {
    let band = window.find(HEADER_ID).bounds();
    let line = window.find(HEADER_LINE_ID).bounds();
    assert_eq!(
        f32::from(line.size.height),
        1.,
        "底线宽出一行就不再是 hairline"
    );
    assert_eq!(f32::from(line.origin.x), f32::from(band.origin.x));
    assert_eq!(f32::from(line.size.width), f32::from(band.size.width));
    assert_eq!(
        f32::from(line.origin.y + line.size.height),
        f32::from(band.origin.y + band.size.height),
        "底线没有贴在带的下沿"
    );
}

#[gpui_kit::test]
fn a_single_panel_in_a_side_dock_draws_no_bottom_line(cx: &mut TestAppContext) {
    // 平台把 `drawBottomLine` 收成四条 OR（`ToolWindowHeader.paintComponent:342-353`）：
    // 右栏这一块既不是 BOTTOM、组里又只有一块内容，另两条 M4 还没有概念 ⇒ 一条都不成立。
    // IDEA 无损图同结论：带下沿连续多列零墨迹（PLAN §2.5「IDEA 无损复核」那张表的
    // "头部下沿有无描边"行）。关掉线只换掉最后一行的颜色，带高必须不动。
    let handle = open_in(cx, DockPlacement::Right, &[PanelName("targets")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let want = f32::from(
            keyide_ui::api::design::current_header(cx)
                .expect("header tokens")
                .height,
        );
        let band = f32::from(window.find(HEADER_ID).bounds().size.height);
        assert_eq!(band, want, "少画一条线不该把带子撑矮或长高");
        assert!(
            window.try_find(HEADER_LINE_ID).is_none(),
            "侧栏单面板画了平台条件下不成立的底线"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_tabbed_group_in_a_side_dock_draws_the_bottom_line(cx: &mut TestAppContext) {
    // 第二条件：`contentUiType == TABBED && contentCount > 1`。两块面板进同一组就成立。
    let handle = open_in(
        cx,
        DockPlacement::Left,
        &[PanelName("project"), PanelName("commit")],
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_line_hugs_the_band_bottom(window);
        // 内容区让出最后一行：改成"覆盖式的一行"之后，标签格仍然只占上面 40 行，
        // 这条带子的下划线锚点才与切片 6 逐像素验过的 y80..82 保持同一个口径。
        let band = window.find(HEADER_ID).bounds();
        let tab = window.find((TAB_ID, 0usize)).bounds();
        let tokens = keyide_ui::api::design::current_header(cx).expect("header tokens");
        assert_eq!(f32::from(tab.size.height), f32::from(tokens.tab_height));
        assert_eq!(
            f32::from(tab.origin.y - band.origin.y),
            (f32::from(band.size.height) - 1. - f32::from(tab.size.height)) / 2.,
            "28 高 chip 在 40 行内容里垂直居中，让出底线那一行"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_bottom_dock_draws_the_bottom_line_even_with_one_panel(cx: &mut TestAppContext) {
    // 第一条件：`toolWindow.anchor == ToolWindowAnchor.BOTTOM`，它单独就够，不看内容数。
    let handle = open_in(cx, DockPlacement::Bottom, &[PanelName("build")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_line_hugs_the_band_bottom(window);
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_islands_gap_and_radius_follow_theme_tokens(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::app::init(cx);
        let chrome = crate::theme::chrome(cx);
        assert_eq!(f32::from(chrome.island_gap), 5.);
        assert_eq!(f32::from(chrome.island_radius), 10.);
    });
    let handle = open(cx, &[PanelName("project")]);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let band = window.find(HEADER_ID).bounds();
        assert!(window.try_find(HEADER_MORE_ID).is_some());
        assert!(window.try_find(HEADER_HIDE_ID).is_some());
        let hide = window.find(HEADER_HIDE_ID).bounds();
        assert_eq!(f32::from(hide.size.width), 24.);
        assert_eq!(f32::from(hide.size.height), 24.);
        assert_eq!(
            f32::from(band.origin.x + band.size.width) - f32::from(hide.origin.x + hide.size.width),
            8.
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn tool_window_header_tabs_hide_and_more_dispatch_real_actions(cx: &mut TestAppContext) {
    use gpui_kit::base::TestSupportExt as _;
    use gpui_kit::component::dock::DockArea;
    use gpui_kit::{
        Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
        Render, Styled as _, Window, div, px, size,
    };
    use keyide_ui::api::actions::builtin::{HideToolWindow, OpenToolwindowMenu};
    use std::cell::RefCell;
    use std::rc::Rc;

    struct HeaderHarness {
        area: Entity<DockArea>,
        focus: FocusHandle,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Render for HeaderHarness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("header-harness")
                .test_support()
                .size_full()
                .tab_group()
                .track_focus(&self.focus)
                .on_action(cx.listener(|this, action: &HideToolWindow, _, cx| {
                    this.log.borrow_mut().push(format!("hide:{}", action.0.0));
                    cx.notify();
                }))
                .on_action(cx.listener(|this, action: &OpenToolwindowMenu, _, cx| {
                    this.log.borrow_mut().push(format!("menu:{}", action.0.0));
                    cx.notify();
                }))
                .child(self.area.clone())
        }
    }

    cx.update(crate::app::init);
    let focus = cx.update(|cx| cx.focus_handle());
    let log = Rc::new(RefCell::new(Vec::new()));
    let focus_for_window = focus.clone();
    let log_for_window = log.clone();
    let handle: gpui_kit::AnyWindowHandle = cx
        .open_window(size(px(900.), px(600.)), move |window, cx| {
            let area = cx.new(|cx| {
                let skin = gpui_kit::component::dock::DockSkin::new(cx);
                let weak = cx.weak_entity();
                DockArea::new(
                    "header-test",
                    Some(crate::dock::persistence::LAYOUT_VERSION),
                    window,
                    cx,
                )
                .with_renderer(std::rc::Rc::new(
                    crate::dock::skin::KeyideDock::new(skin, weak),
                ))
            });
            let layout = [PanelName("project"), PanelName("commit")]
                .into_iter()
                .fold(
                    gpui_kit::component::dock::DockLayout::tabs(),
                    |layout, name| {
                        let view = crate::dock::panels::handle(name, window, cx).expect("面板");
                        layout.panel_view(view, cx)
                    },
                );
            area.update(cx, |area, cx| {
                area.set_dock(DockPlacement::Center, layout, window, cx);
            });
            HeaderHarness {
                area,
                focus: focus_for_window,
                log: log_for_window,
            }
        })
        .into();

    cx.update_window(handle, |_, window, cx| {
        focus.focus(window, cx);
        window.render_frame(cx);
        assert_eq!(window.find(HEADER_MORE_ID).label(), Some("更多"));
        assert_eq!(window.find(HEADER_HIDE_ID).label(), Some("隐藏面板"));
        assert!(window.try_find((TAB_ID, 0usize)).is_some());
        assert!(window.try_find((TAB_ID, 1usize)).is_some());
        // 点击第二个标签切换到 commit（激活标签切换）。
        window.click((TAB_ID, 1usize), cx);
        window.render_frame(cx);
        window.click(HEADER_MORE_ID, cx);
        window.click(HEADER_HIDE_ID, cx);
    })
    .unwrap();
    cx.run_until_parked();
    let entries = log.borrow().clone();
    assert!(
        entries.contains(&"menu:commit".to_string()),
        "更多按钮派发当前激活标签的 OpenToolwindowMenu：{entries:?}"
    );
    assert!(
        entries.contains(&"hide:commit".to_string()),
        "隐藏按钮派发当前激活标签的 HideToolWindow：{entries:?}"
    );
}

#[gpui_kit::test]
fn a_dropped_in_theme_moves_the_band_without_recompiling(cx: &mut TestAppContext) {
    // PLAN §5 的验收点：41 这条线归数据不归代码。同名主题的 `components` 会盖在内置那份
    // 之上解析（`loader::load_file` 传 `builtin_section()` 当回退作用域），所以这里只写
    // 一条键也解得开——其余令牌照旧，画面只跟着动这一条。
    let dir = std::env::temp_dir().join(format!("keyide-header-band-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("taller.json"),
        r#"{"name":"IDEA Islands","themes":[{"name":"IDEA Islands Dark","mode":"dark",
             "ide":{"components":{"ToolWindow.Header.height":"64"}}}]}"#,
    )
    .unwrap();

    let handle = open(cx, &[PanelName("project")]);
    let failures = cx.update(|cx| crate::theme::install(&dir, cx));
    assert!(
        failures.is_empty(),
        "塞进去的应当是一份合法主题: {failures:?}"
    );

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let band = f32::from(window.find(HEADER_ID).bounds().size.height);
        assert_eq!(band, 64., "只改 JSON 不改代码，带高就该跟着动");
    })
    .unwrap();

    std::fs::remove_dir_all(&dir).unwrap();
}
