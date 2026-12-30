//! 目标（Targets）面板（P4）：显示 CMake/External System 导入状态、目标模块与编译数据库。
//!
//! 只读 `WorkspaceSession.import`，沿用 Tree 令牌与 Structure 的小圆点标记，不新增外观资产。

use keyide_platform::external_system::TestCaseLaunch;
use keyide_ui::api::design::current_ide_theme;
use keyide_ui::api::kit::base::{Disableable as _, Selectable as _};
use keyide_ui::api::kit::component::button::Button;
use keyide_ui::api::kit::component::dock::{BasePanel, Panel, PanelEvent};
use keyide_ui::api::kit::component::{Icon, Sizable as _};
use keyide_ui::api::kit::{
    App, ClickEvent, Context, ElementId, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use keyide_ui::api::panels::{
    PanelFacts, TargetRowView, TargetTestAction, TargetTestCasesSnapshot, TargetsPanelService,
    TargetsPanelSnapshot, is_panel_visible, panel_service,
};

const TARGET_BULLET: &[u8] = br#"<svg width="8" height="8" viewBox="0 0 8 8" xmlns="http://www.w3.org/2000/svg"><circle cx="4" cy="4" r="2" fill="currentColor"/></svg>"#;

pub struct TargetsPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    service: Option<TargetsPanelService>,
    _observe: Option<Subscription>,
}

impl TargetsPanel {
    pub fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let service = panel_service::<TargetsPanelService>(cx);
        let observe = service.as_ref().map(|service| {
            let signal = service.signal();
            cx.observe(&signal, |_, _, cx| cx.notify())
        });
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            service,
            _observe: observe,
        }
    }

    pub fn rows(&self, cx: &App) -> (Option<String>, Vec<TargetRowView>) {
        let snapshot = self.snapshot(cx);
        (snapshot.notice, snapshot.rows)
    }

    fn snapshot(&self, cx: &App) -> TargetsPanelSnapshot {
        self.service
            .as_ref()
            .map(|service| service.snapshot(cx))
            .unwrap_or_default()
    }
}

impl EventEmitter<PanelEvent> for TargetsPanel {}

impl Focusable for TargetsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for TargetsPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn visible(&self, cx: &App) -> bool {
        is_panel_visible(cx, self.facts.name)
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for TargetsPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for TargetsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(theme) = current_ide_theme(cx) else {
            return div().size_full();
        };
        let tree = theme.active.tree.clone();
        let font_size = theme.active.header.font_size;
        let snapshot = self.snapshot(cx);
        let toolbar = self
            .service
            .clone()
            .filter(|_| snapshot.can_run_tests)
            .map(|service| {
                div().px(tree.insets.left).pb_1().flex_none().child(
                    Button::new("targets-run-tests")
                        .small()
                        .label("运行所选目标的测试")
                        .on_click(move |_, window, cx| service.run_tests(window, cx)),
                )
            });
        let mut rows = div()
            .id("targets-rows")
            .flex_1()
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll();
        if let Some(notice) = snapshot.notice {
            rows = rows.child(
                div()
                    .id(("targets-notice", 0usize))
                    .test_support()
                    .px(tree.insets.left)
                    .py(tree.insets.top)
                    .text_size(font_size)
                    .text_color(tree.path_foreground)
                    .child(notice),
            );
        }
        rows =
            rows.children(snapshot.rows.into_iter().enumerate().map(|(index, row)| {
                row_element(index, row, &tree, font_size, self.service.clone())
            }));
        if let (Some(tests), Some(service)) = (snapshot.test_cases, self.service.clone()) {
            rows = rows.child(test_cases(tests, service, &tree, font_size));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(toolbar)
            .child(rows)
    }
}

fn test_cases(
    snapshot: TargetTestCasesSnapshot,
    service: TargetsPanelService,
    tree: &keyide_ui::api::design::Tree,
    font_size: Pixels,
) -> impl IntoElement {
    let button = |id: ElementId, label: SharedString, action| {
        let service = service.clone();
        Button::new(id)
            .small()
            .label(label)
            .on_click(move |_, window, cx| service.test_case_action(action, window, cx))
    };
    let mut section = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_1()
        .px(tree.insets.left)
        .pt_2()
        .text_size(font_size)
        .text_color(tree.foreground)
        .child("测试用例");
    if snapshot.busy {
        section = section.child(button(
            "targets-cancel-test-case".into(),
            "取消准备".into(),
            TargetTestAction::Cancel,
        ));
    } else {
        let can_launch = snapshot.available && snapshot.selected.is_some();
        section = section.child(
            div()
                .flex()
                .gap_1()
                .flex_wrap()
                .child(
                    button(
                        "targets-discover-test-cases".into(),
                        "发现用例".into(),
                        TargetTestAction::Discover,
                    )
                    .disabled(!snapshot.available),
                )
                .child(
                    button(
                        "targets-run-test-case".into(),
                        "运行用例".into(),
                        TargetTestAction::Launch(TestCaseLaunch::Run),
                    )
                    .disabled(!can_launch),
                )
                .child(
                    button(
                        "targets-debug-test-case".into(),
                        "调试用例".into(),
                        TargetTestAction::Launch(TestCaseLaunch::Debug),
                    )
                    .disabled(!can_launch),
                ),
        );
    }
    if let Some(message) = snapshot.message {
        section = section.child(div().text_color(tree.path_foreground).child(message));
    }
    for (index, case) in snapshot.cases.iter().enumerate() {
        section = section.child(
            button(
                ("target-test-case", index).into(),
                format!("{} · {}", case.suite, case.name).into(),
                TargetTestAction::Select(index),
            )
            .selected(snapshot.selected == Some(index))
            .disabled(!snapshot.available),
        );
    }
    section
}

fn row_element(
    index: usize,
    row: TargetRowView,
    tree: &keyide_ui::api::design::Tree,
    font_size: Pixels,
    service: Option<TargetsPanelService>,
) -> impl IntoElement {
    let mut text = div()
        .flex()
        .items_center()
        .gap_1()
        .text_size(font_size)
        .text_color(tree.foreground)
        .child(row.label);
    if let Some(detail) = row.detail {
        text = text.child(
            div()
                .text_size(font_size)
                .text_color(tree.path_foreground)
                .child(detail),
        );
    }
    let mut element = div()
        .id(("target-row", index))
        .test_support()
        .h(tree.row_height)
        .flex_none()
        .px(tree.insets.left)
        .flex()
        .items_center()
        .gap_1()
        .child(
            Icon::default()
                .data(TARGET_BULLET)
                .with_size(px(8.))
                .text_color(tree.path_foreground),
        )
        .child(text);
    if let Some(target) = row.target {
        element = element.cursor_pointer().on_click(
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let Some(service) = service.clone() else {
                    return;
                };
                service.select_target(cx, Some(target.as_str()));
            },
        );
    }
    element
}
