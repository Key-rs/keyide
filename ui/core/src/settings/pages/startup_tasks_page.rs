//! IDEA `ProjectStartupConfigurable`: local project-open tasks selected from the RunManager.

use crate::api::kit::component::Icon;
use crate::api::kit::component::scroll::{Scrollbar, ScrollbarMode};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, Context, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent,
    ParentElement as _, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, WeakEntity, Window, div, point, px, relative,
};
use crate::design::Settings;
use crate::settings::ui::{SettingsPageChrome, SettingsView};
use keyide_platform::application::Project;
use keyide_platform::execution::startup_tasks::{self, LOCAL_TASKS_KEY, StartupTask};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::SettingScope;

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState, show_message};
use super::widgets::{self, MenuItem};
use super::{PageInitContext, SettingsPagesHost};

const PAGE: &str = "tools.startup-tasks";
const ADD_DROPDOWN_ICON: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" xmlns="http://www.w3.org/2000/svg"><path d="M7 1v13M1 7.5h13" stroke="#000000"/><path d="M11 12h5l-4 4h-1z" fill="#000000"/></svg>"##;
const RUN_ICON: &[u8] = br##"<svg width="16" height="16" viewBox="0 0 16 16" xmlns="http://www.w3.org/2000/svg"><path d="M5 3.5v9l7-4.5z" stroke="#000000" stroke-linejoin="round" fill="none"/></svg>"##;
const TOOLBAR_H: f32 = 25.;
const LABEL_H: f32 = 21.;

fn id(suffix: &str) -> String {
    elem_id(PAGE, suffix)
}

fn local(zh: bool, en: &'static str, cn: &'static str) -> &'static str {
    if zh { cn } else { en }
}

pub(super) struct StartupTasksPage {
    project: Option<Project>,
    settings_view: WeakEntity<SettingsView>,
    saved: Vec<StartupTask>,
    tasks: Vec<StartupTask>,
    selected: Option<usize>,
    choices: Vec<StartupTask>,
    choice: Option<usize>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    menu_scroll: ScrollHandle,
}

pub(super) fn init_page(
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<StartupTasksPage> {
    OwnedPage::new(cx, |cx| {
        let saved = read_tasks(init.project.as_ref());
        StartupTasksPage {
            project: init.project.clone(),
            settings_view: init.view.clone(),
            tasks: saved.clone(),
            selected: (!saved.is_empty()).then_some(0),
            saved,
            choices: Vec::new(),
            choice: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            menu_scroll: ScrollHandle::new(),
        }
    })
}

fn navigate(key: &str, selected: Option<usize>, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    match key {
        "up" => Some(selected.map_or(last, |selected| selected.saturating_sub(1))),
        "down" => Some(selected.map_or(0, |selected| (selected + 1).min(last))),
        "home" => Some(0),
        "end" => Some(last),
        _ => None,
    }
}

fn reveal(scroll: &ScrollHandle, index: usize, inset: f32) {
    let offset = scroll.offset();
    let start = px(inset + index as f32 * widgets::ROW_HEIGHT);
    let end = start + px(widgets::ROW_HEIGHT);
    let height = scroll.bounds().size.height;
    if height <= px(0.) {
        return;
    }
    if start + offset.y < px(0.) {
        scroll.set_offset(point(offset.x, -start));
    } else if end + offset.y > height {
        scroll.set_offset(point(offset.x, height - end));
    }
}

fn read_tasks(project: Option<&Project>) -> Vec<StartupTask> {
    let Some(project) = project else {
        return Vec::new();
    };
    let mut tasks = startup_tasks::load(project.settings_service()).unwrap_or_default();
    project.run_manager().with_configurations(|configs| {
        tasks.retain(|task| {
            configs
                .find(&task.id)
                .is_some_and(|config| task.matches(config))
        });
    });
    tasks
}

impl StartupTasksPage {
    fn zh(&self) -> bool {
        self.project
            .as_ref()
            .is_none_or(|project| project.application().i18n().locale().starts_with("zh"))
    }

    fn can_add(&self) -> bool {
        self.project.as_ref().is_some_and(|project| {
            let manager = project.run_manager();
            manager.with_configurations(|configs| {
                configs.configurations.iter().any(|config| {
                    !self.tasks.iter().any(|task| task.id == config.id)
                        && startup_tasks::can_run(&manager, config)
                })
            })
        })
    }

    fn toggle_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.choices.is_empty() {
            let Some(project) = self.project.as_ref() else {
                return;
            };
            let manager = project.run_manager();
            manager.with_configurations(|configs| {
                self.choices.extend(
                    configs
                        .configurations
                        .iter()
                        .filter(|config| {
                            !self.tasks.iter().any(|task| task.id == config.id)
                                && startup_tasks::can_run(&manager, config)
                        })
                        .map(StartupTask::from),
                );
            });
            startup_tasks::sort_tasks(&mut self.choices);
            self.choice = None;
            self.menu_scroll = ScrollHandle::new();
            self.focus.focus(window, cx);
        } else {
            self.choices.clear();
        }
        cx.notify();
    }

    fn add(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(task) = self.choices.get(index).cloned() else {
            return;
        };
        self.choices.clear();
        let available = self.project.as_ref().is_some_and(|project| {
            let manager = project.run_manager();
            manager.with_configurations(|list| {
                list.find(&task.id).is_some_and(|config| {
                    task.matches(config) && startup_tasks::can_run(&manager, config)
                })
            })
        });
        if available {
            let id = task.id.clone();
            self.tasks.push(task);
            startup_tasks::sort_tasks(&mut self.tasks);
            self.selected = self.tasks.iter().position(|task| task.id == id);
            if let Some(index) = self.selected {
                reveal(&self.scroll, index, 0.);
            }
        } else {
            let message = if self.zh() {
                format!(
                    "无法将运行配置 '{}' 添加到启动任务，因为它不能以 '运行' 操作启动。",
                    task.name
                )
            } else {
                format!(
                    "Unable to add Run Configuration '{}' to Startup Tasks because it cannot be started with the 'Run' action.",
                    task.name
                )
            };
            show_message(&self.settings_view, &message, cx);
        }
        cx.notify();
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.selected {
            self.tasks.remove(index);
            self.selected = self.tasks.len().checked_sub(1).map(|last| index.min(last));
            cx.notify();
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.choices.is_empty() {
            if let Some(index) = navigate(key, self.selected, self.tasks.len()) {
                self.selected = Some(index);
                reveal(&self.scroll, index, 0.);
            } else if key == "delete" && self.selected.is_some() {
                self.remove(cx);
            } else {
                return;
            }
        } else if let Some(index) = navigate(key, self.choice, self.choices.len()) {
            self.choice = Some(index);
            reveal(&self.menu_scroll, index, 5.);
        } else if key == "escape" {
            self.choices.clear();
        } else if key == "enter" {
            if let Some(index) = self.choice {
                self.add(index, cx);
            }
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn toolbar(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let zh = self.zh();
        div()
            .id(id("toolbar"))
            .test_support()
            .relative()
            .h(px(TOOLBAR_H))
            .flex_none()
            .border_b_1()
            .border_color(style.border)
            .child(widgets::icon_button(
                id("add"),
                local(zh, "Add Run Configuration", "添加运行配置"),
                ADD_DROPDOWN_ICON,
                1.,
                0.,
                24.,
                24.,
                16.,
                self.can_add(),
                style,
                cx.listener(|page, _, window, cx| page.toggle_choices(window, cx)),
            ))
            .child(widgets::icon_button(
                id("remove"),
                local(zh, "Remove Run Configuration", "移除运行配置"),
                widgets::MINUS_SVG,
                27.,
                0.,
                24.,
                24.,
                16.,
                self.selected.is_some(),
                style,
                cx.listener(|page, _, _, cx| page.remove(cx)),
            ))
            .into_any_element()
    }

    fn body(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let zh = self.zh();
        let empty = local(
            zh,
            "Add run configurations with the + button",
            "使用 + 按钮添加运行配置",
        );
        div()
            .id(id("body"))
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .when(self.tasks.is_empty(), |body| {
                body.child(
                    div()
                        .id(id("empty"))
                        .test_support()
                        .aria_label(empty)
                        .absolute()
                        .top(relative(1. / 3.))
                        .mt(px(-widgets::TEXT_LINE_HEIGHT / 3.))
                        .w_full()
                        .h(px(widgets::TEXT_LINE_HEIGHT))
                        .flex()
                        .justify_center()
                        .text_color(style.text_secondary)
                        .child(empty),
                )
            })
            .when(!self.tasks.is_empty(), |body| {
                body.child(
                    div()
                        .id(id("rows"))
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(self.tasks.iter().enumerate().map(|(index, task)| {
                            div()
                                .id(id(&format!("row-{index}")))
                                .test_support()
                                .aria_label(task.name.clone())
                                .w_full()
                                .h(px(widgets::ROW_HEIGHT))
                                .flex()
                                .items_center()
                                .gap(px(2.))
                                .pl(px(2.))
                                .when(self.selected == Some(index), |row| {
                                    row.bg(style.row_selected_bg)
                                })
                                .when(self.selected != Some(index), |row| {
                                    row.hover(|hover| hover.bg(style.row_hover_bg))
                                })
                                .on_click(cx.listener(move |page, _, window, cx| {
                                    page.selected = Some(index);
                                    page.focus.focus(window, cx);
                                    cx.notify();
                                }))
                                .child(
                                    Icon::default()
                                        .data(RUN_ICON)
                                        .size(px(16.))
                                        .text_color(style.icon),
                                )
                                .child(div().truncate().child(task.name.clone()))
                        })),
                )
                .child(
                    Scrollbar::vertical(&self.scroll)
                        .mode(ScrollbarMode::Always)
                        .viewport_from_layout(),
                )
            })
            .into_any_element()
    }

    fn popup(&self, style: &Settings, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let backdrop = div()
            .id(id("add-dismiss"))
            .test_support()
            .absolute()
            .size_full()
            .occlude()
            .on_click(cx.listener(|page, _, _, cx| {
                page.choices.clear();
                cx.notify();
            }));
        let items: Vec<_> = self
            .choices
            .iter()
            .enumerate()
            .map(|(index, task)| MenuItem {
                id: id(&format!("add-item-{index}")),
                label: task.name.clone(),
                selected: self.choice == Some(index),
            })
            .collect();
        let height = 10. + widgets::ROW_HEIGHT * items.len() as f32;
        let width = 260.;
        let weak = cx.weak_entity();
        let menu = widgets::popup_menu(
            id("add-popup"),
            items,
            0.,
            0.,
            width,
            style,
            move |i, _, cx| {
                let _ = weak.update(cx, |page, cx| page.add(i, cx));
            },
        );
        let viewport = div()
            .id(id("add-viewport"))
            .absolute()
            .top(px(LABEL_H + TOOLBAR_H))
            .left(px(2.))
            .w(px(width))
            .h(px(height))
            .max_h(relative(0.8))
            .overflow_y_scroll()
            .track_scroll(&self.menu_scroll)
            .child(div().relative().w_full().h(px(height)).child(menu));
        [backdrop.into_any_element(), viewport.into_any_element()]
    }
}

impl OwnedPageState for StartupTasksPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str =
        keyide_platform::product_settings_key_prefix!("tools.startup-tasks");
    const CUSTOM_CHROME: bool = true;

    fn chrome(&self, _: &Settings, _: &mut Context<Self>) -> SettingsPageChrome {
        SettingsPageChrome {
            owns_scrolling: true,
            ..Default::default()
        }
    }

    fn is_dirty(&self, _: &App) -> bool {
        self.tasks != self.saved
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty(cx) {
            return Vec::new();
        }
        let Some(project) = self.project.as_ref() else {
            return Vec::new();
        };
        let tasks = project.run_manager().with_configurations(|list| {
            json!(
                self.tasks
                    .iter()
                    .filter(|task| {
                        list.find(&task.id)
                            .is_some_and(|config| task.matches(config))
                    })
                    .collect::<Vec<_>>()
            )
        });
        vec![(LOCAL_TASKS_KEY.to_owned(), SettingScope::Project, tasks)]
    }

    fn mark_saved(&mut self, _: &App) {
        let selected = self
            .selected
            .and_then(|index| self.tasks.get(index))
            .map(|task| &task.id);
        let saved = read_tasks(self.project.as_ref());
        self.selected = selected.and_then(|id| saved.iter().position(|task| &task.id == id));
        self.tasks.clone_from(&saved);
        self.saved = saved;
        self.choices.clear();
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.saved = read_tasks(self.project.as_ref());
        self.tasks.clone_from(&self.saved);
        self.selected = (!self.saved.is_empty()).then_some(0);
        self.choices.clear();
        self.scroll = ScrollHandle::new();
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let zh = self.zh();
        let column = local(zh, "Run Configuration", "运行配置");
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(px(16.))
            .pt(px(9.))
            .pb(px(16.))
            .child(
                div()
                    .id(id("page"))
                    .test_support()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .text_size(px(widgets::TEXT_SIZE))
                    .line_height(px(widgets::TEXT_LINE_HEIGHT))
                    .text_color(style.text)
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                        page.key_down(event, cx);
                    }))
                    .child(
                        div()
                            .id(id("description"))
                            .test_support()
                            .h(px(LABEL_H))
                            .pb(px(4.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id(id("description-left"))
                                    .test_support()
                                    .truncate()
                                    .child(local(
                                        zh,
                                        "To be started on project opening:",
                                        "在项目打开时启动:",
                                    )),
                            )
                            .child(
                                div()
                                    .id(id("description-right"))
                                    .test_support()
                                    .truncate()
                                    .text_color(style.text_secondary)
                                    .child(local(
                                        zh,
                                        "Run tasks and tools via run configurations",
                                        "通过运行配置运行任务和工具",
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id(id("box"))
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .border_1()
                            .border_color(style.border)
                            .bg(style.content_bg)
                            .child(self.toolbar(style, cx))
                            .child(
                                div()
                                    .id(id("header"))
                                    .test_support()
                                    .h(px(25.))
                                    .flex_none()
                                    .border_b_1()
                                    .border_color(style.border)
                                    .flex()
                                    .items_center()
                                    .pl(px(8.))
                                    .child(
                                        div().id(id("header-name")).test_support().child(column),
                                    ),
                            )
                            .child(self.body(style, cx)),
                    )
                    .when(!self.choices.is_empty(), |page| {
                        page.children(self.popup(style, cx))
                    }),
            )
            .into_any_element()
    }
}
