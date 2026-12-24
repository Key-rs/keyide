//! Project inspection profiles (Errors): show only stable rules declared by real providers.

use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::component::{Icon, IconName};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, deferred, div, px,
};
use crate::design::Settings;
use crate::settings::ui::controls::{self, CheckState};
use keyide_platform::language::PsiProviderRegistry;
use keyide_platform::language::inspections::{
    InspectionLevel, InspectionProfile, InspectionProfiles, InspectionRule, PREFIX, ProfileId,
    ProfileScope,
};
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::widgets::{self, DialogButtonSpec, MenuItem};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost};

const PAGE: &str = "editor.inspections";
const W: f32 = 596.;
const H: f32 = 540.;
const TREE_Y: f32 = 79.;
const TREE_H: f32 = 432.;
const TREE_W: f32 = 288.;
const DETAILS_X: f32 = 308.;
const SPLIT_Y: f32 = TREE_H / 2.;
const FILTER_X: f32 = 161.;
const PROFILE_X: f32 = 68.;
const PROFILE_W: f32 = 194.;
const ACTIONS_X: f32 = PROFILE_X + PROFILE_W + 6.;
const FILTER_ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none"><path d="M2 3h11L9 8v4l-3 2V8Z" stroke="#000" stroke-linejoin="round"/><path d="m13 16 3-3v3Z" fill="#000"/></svg>"##;
const EXPAND_ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="m5 6 3-3 3 3m-6 4 3 3 3-3" stroke="#000" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const COLLAPSE_ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><path d="m5 3 3 3 3-3m-6 10 3-3 3 3" stroke="#000" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const LEVELS: [(InspectionLevel, &str); 4] = [
    (InspectionLevel::Error, "错误"),
    (InspectionLevel::Warning, "警告"),
    (InspectionLevel::Information, "信息"),
    (InspectionLevel::Hint, "提示"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Enabled,
    Disabled,
    Modified,
}
const FILTERS: [(Filter, &str); 4] = [
    (Filter::All, "全部检查"),
    (Filter::Enabled, "已启用"),
    (Filter::Disabled, "已禁用"),
    (Filter::Modified, "已修改"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Profiles,
    Actions,
    Filter,
    Severity(InspectionRule),
}
#[derive(Clone, Copy)]
enum Action {
    Copy(ProfileScope),
    Rename,
    Restore,
    Delete,
}

impl Action {
    fn title(self, current: ProfileScope) -> &'static str {
        match self {
            Self::Copy(scope) if scope == current => "复制配置文件",
            Self::Copy(ProfileScope::Ide) => "复制到 IDE",
            Self::Copy(ProfileScope::Project) => "复制到项目",
            Self::Rename => "重命名配置文件",
            Self::Restore => "还原配置文件",
            Self::Delete => "删除配置文件",
        }
    }

    fn has_name(self) -> bool {
        matches!(self, Self::Copy(_) | Self::Rename)
    }
}

struct InspectionsPage {
    settings: Option<SettingsService>,
    registry: Option<PsiProviderRegistry>,
    has_project: bool,
    saved: InspectionProfiles,
    draft: InspectionProfiles,
    search: Entity<InputState>,
    name: Entity<InputState>,
    open: std::collections::BTreeSet<&'static str>,
    selected: Option<InspectionRule>,
    filter: Filter,
    menu: Option<Menu>,
    dialog: Option<Action>,
    error: Option<String>,
    _subscriptions: [Subscription; 2],
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let settings = init.settings.clone();
        let has_project = init.project.is_some();
        let saved = InspectionProfiles::load(settings.as_ref(), has_project);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索检查"));
        let name = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [
            cx.subscribe(
                &search,
                |_: &mut InspectionsPage, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            ),
            cx.subscribe_in(
                &name,
                window,
                |page: &mut InspectionsPage, _, event: &InputEvent, _, cx| match event {
                    InputEvent::PressEnter { .. } => page.submit(cx),
                    InputEvent::Change => {
                        page.error = None;
                        cx.notify();
                    }
                    _ => {}
                },
            ),
        ];
        InspectionsPage {
            settings,
            registry: init.application.as_ref().map(|app| app.psi_registry()),
            has_project,
            draft: saved.clone(),
            saved,
            search,
            name,
            open: Default::default(),
            selected: None,
            filter: Filter::default(),
            menu: None,
            dialog: None,
            error: None,
            _subscriptions: subscriptions,
        }
    })
}

fn id(field: &str) -> String {
    elem_id(PAGE, field)
}
fn scope_label(scope: ProfileScope) -> &'static str {
    match scope {
        ProfileScope::Ide => "IDE",
        ProfileScope::Project => "项目",
    }
}
fn profile_label(p: &ProfileId) -> String {
    let title = if p.name == p.scope.default_name() {
        match p.scope {
            ProfileScope::Ide => "默认",
            ProfileScope::Project => "项目默认",
        }
    } else {
        &p.name
    };
    format!("{title} · {}", scope_label(p.scope))
}

impl InspectionsPage {
    fn profile(&self) -> &InspectionProfile {
        self.draft
            .get(&self.draft.selected)
            .expect("selected profile exists")
    }
    fn profile_mut(&mut self) -> &mut InspectionProfile {
        let selected = self.draft.selected.clone();
        self.draft
            .get_mut(&selected)
            .expect("selected profile exists")
    }

    fn toggle_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = (self.menu != Some(menu)).then_some(menu);
        cx.notify();
    }

    fn select_rule(&mut self, rule: InspectionRule, enabled: Option<bool>, cx: &mut Context<Self>) {
        if let Some(enabled) = enabled {
            let mut state = self.profile().rule(&rule);
            state.enabled = enabled;
            self.profile_mut().set_rule(&rule, state);
        }
        self.selected = Some(rule);
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.dialog else {
            return;
        };
        let current = self.draft.selected.clone();
        let result = match action {
            Action::Copy(_) | Action::Rename => {
                let scope = match action {
                    Action::Copy(scope) => scope,
                    _ => current.scope,
                };
                let next = ProfileId {
                    scope,
                    name: self.name.read(cx).value().trim().into(),
                };
                if matches!(action, Action::Rename) && next == current {
                    Ok(())
                } else {
                    self.draft
                        .insert(next.clone(), self.profile().clone())
                        .map(|()| {
                            if matches!(action, Action::Rename) {
                                self.draft.remove(&current);
                            }
                            self.draft.selected = next;
                        })
                }
            }
            Action::Restore => {
                *self.profile_mut() = InspectionProfile::default();
                Ok(())
            }
            Action::Delete => {
                self.draft.remove(&current);
                Ok(())
            }
        };
        match result {
            Ok(()) => {
                self.dialog = None;
                self.error = None;
            }
            Err(message) => self.error = Some(message),
        }
        cx.notify();
    }

    fn open_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.dialog = Some(action);
        self.error = None;
        if action.has_name() {
            let name = if matches!(action, Action::Rename) {
                self.draft.selected.name.clone()
            } else {
                String::new()
            };
            self.name.update(cx, |name_input, cx| {
                name_input.set_value(name, window, cx);
                name_input.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn filtered(&self, rule: &InspectionRule, query: &str) -> bool {
        let state = self.profile().rule(rule);
        let enabled = match self.filter {
            Filter::All => true,
            Filter::Enabled => state.enabled,
            Filter::Disabled => !state.enabled,
            Filter::Modified => state != rule.default_state,
        };
        enabled
            && (query.is_empty()
                || [rule.group, rule.name, rule.code]
                    .into_iter()
                    .any(|label| label.to_lowercase().contains(query)))
    }

    fn tree(
        &self,
        rules: &[InspectionRule],
        searching: bool,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut groups: std::collections::BTreeMap<_, Vec<_>> = Default::default();
        for &rule in rules {
            groups.entry(rule.group).or_default().push(rule);
        }
        let mut tree = div()
            .id(id("tree"))
            .test_support()
            .absolute()
            .left_0()
            .top(px(TREE_Y))
            .w(px(TREE_W))
            .h(px(TREE_H))
            .border_1()
            .border_color(s.border)
            .overflow_y_scroll();
        for (group, rows) in groups {
            let expanded = searching || self.open.contains(group);
            let all = self.profile();
            let enabled = rows.iter().filter(|rule| all.rule(rule).enabled).count();
            let aggregate = if enabled == rows.len() {
                CheckState::On
            } else if enabled == 0 {
                CheckState::Off
            } else {
                CheckState::Partial
            };
            let visible_rules = rows.clone();
            tree = tree.child(
                div()
                    .h(px(21.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(6.))
                    .child(
                        div()
                            .id(id(&format!("group-{group}")))
                            .test_support()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                Icon::new(if expanded {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(px(10.))
                                .text_color(s.icon),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(s.text)
                                    .child(group),
                            )
                            .when(!searching, |row| {
                                row.cursor_pointer()
                                    .on_click(cx.listener(move |page, _, _, cx| {
                                        if !page.open.remove(group) {
                                            page.open.insert(group);
                                        }
                                        cx.notify();
                                    }))
                            }),
                    )
                    .child(controls::checkbox_box_state(
                        id(&format!("group-toggle-{group}")),
                        aggregate,
                        true,
                        s,
                        cx.listener(move |page, _, _, cx| {
                            let profile = page.profile_mut();
                            for rule in &visible_rules {
                                let mut state = profile.rule(rule);
                                state.enabled = aggregate != CheckState::On;
                                profile.set_rule(rule, state);
                            }
                            cx.notify();
                        }),
                    )),
            );
            if !expanded {
                continue;
            }
            for rule in rows {
                let state = self.profile().rule(&rule);
                tree = tree.child(
                    div()
                        .id(id(&format!("rule-{}", rule.code)))
                        .test_support()
                        .h(px(21.))
                        .flex()
                        .pl(px(24.))
                        .pr(px(6.))
                        .items_center()
                        .gap(px(6.))
                        .when(self.selected == Some(rule), |row| row.bg(s.row_selected_bg))
                        .child(div().flex_1().child(controls::label(rule.name, s)))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(s.text_secondary)
                                .child(level_label(state.level)),
                        )
                        .child(controls::checkbox_box(
                            id(&format!("rule-toggle-{}", rule.code)),
                            state.enabled,
                            true,
                            s,
                            cx.listener(move |page, _, _, cx| {
                                cx.stop_propagation();
                                page.select_rule(rule, Some(!state.enabled), cx);
                            }),
                        ))
                        .cursor_pointer()
                        .on_click(
                            cx.listener(move |page, _, _, cx| page.select_rule(rule, None, cx)),
                        ),
                );
            }
        }
        tree.into_any_element()
    }

    fn panel(
        &self,
        selected: Option<InspectionRule>,
        hint: &'static str,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = div()
            .id(id("details"))
            .test_support()
            .absolute()
            .left(px(DETAILS_X))
            .top(px(TREE_Y))
            .w(px(W - DETAILS_X))
            .h(px(TREE_H))
            .child(
                div()
                    .absolute()
                    .top(px(SPLIT_Y))
                    .w_full()
                    .h(px(1.))
                    .bg(s.border),
            );
        let Some(rule) = selected else {
            return panel
                .child(widgets::comment_block(
                    id("hint"),
                    hint,
                    0.,
                    0.,
                    W - DETAILS_X,
                    50.,
                    s,
                ))
                .into_any_element();
        };
        panel
            .child(widgets::label_box(
                id("detail-title"),
                rule.name,
                0.,
                0.,
                272.,
                24.,
                s,
                s.text,
                13.,
            ))
            .child(widgets::comment_block(
                id("description"),
                rule.description,
                0.,
                32.,
                270.,
                64.,
                s,
            ))
            .child(widgets::label_box(
                id("severity-label"),
                "严重性:",
                0.,
                236.,
                65.,
                28.,
                s,
                s.text,
                13.,
            ))
            .child(widgets::combo_at(
                id("severity"),
                level_label(self.profile().rule(&rule).level),
                None,
                74.,
                236.,
                130.,
                true,
                s,
                cx.listener(move |page, _, _, cx| page.toggle_menu(Menu::Severity(rule), cx)),
            ))
            .into_any_element()
    }

    fn menu(&self, menu: Menu, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let item = |field: &str, label: String, selected| MenuItem {
            id: id(field),
            label,
            selected,
        };
        match menu {
            Menu::Profiles => {
                let profiles: Vec<_> = [ProfileScope::Project, ProfileScope::Ide]
                    .into_iter()
                    .filter(|scope| *scope != ProfileScope::Project || self.has_project)
                    .flat_map(|scope| {
                        self.draft.names(scope).map(move |name| ProfileId {
                            scope,
                            name: name.into(),
                        })
                    })
                    .collect();
                let items = profiles
                    .iter()
                    .enumerate()
                    .map(|(index, p)| {
                        item(
                            &format!("profile-{index}"),
                            profile_label(p),
                            *p == self.draft.selected,
                        )
                    })
                    .collect();
                widgets::popup_menu(
                    id("profile-menu"),
                    items,
                    PROFILE_X,
                    31.,
                    250.,
                    s,
                    move |index, _, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.draft.selected = profiles[index].clone();
                            page.menu = None;
                            cx.notify();
                        });
                    },
                )
            }
            Menu::Filter => {
                let items = FILTERS
                    .into_iter()
                    .enumerate()
                    .map(|(i, (filter, label))| {
                        item(&format!("filter-{i}"), label.into(), self.filter == filter)
                    })
                    .collect();
                widgets::popup_menu(
                    id("filter-menu"),
                    items,
                    FILTER_X,
                    72.,
                    130.,
                    s,
                    move |index, _, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.filter = FILTERS[index].0;
                            page.menu = None;
                            cx.notify();
                        });
                    },
                )
            }
            Menu::Severity(rule) => {
                let items = LEVELS
                    .into_iter()
                    .enumerate()
                    .map(|(i, (level, label))| {
                        item(
                            &format!("level-{i}"),
                            label.into(),
                            self.profile().rule(&rule).level == level,
                        )
                    })
                    .collect();
                widgets::popup_menu(
                    id("severity-menu"),
                    items,
                    DETAILS_X + 74.,
                    TREE_Y + 236. + widgets::CONTROL_HEIGHT,
                    130.,
                    s,
                    move |index, _, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            let mut state = page.profile().rule(&rule);
                            state.level = LEVELS[index].0;
                            page.profile_mut().set_rule(&rule, state);
                            page.menu = None;
                            cx.notify();
                        });
                    },
                )
            }
            Menu::Actions => {
                let scope = self.draft.selected.scope;
                let mut actions = vec![("copy", Action::Copy(scope))];
                if self.has_project {
                    actions.push((
                        "copy-scope",
                        Action::Copy(if scope == ProfileScope::Ide {
                            ProfileScope::Project
                        } else {
                            ProfileScope::Ide
                        }),
                    ));
                }
                let named = self.draft.selected.name != scope.default_name();
                if named {
                    actions.push(("rename", Action::Rename));
                }
                actions.push(("restore", Action::Restore));
                if named {
                    actions.push(("delete", Action::Delete));
                }
                let items = actions
                    .iter()
                    .map(|(field, action)| item(field, action.title(scope).into(), false))
                    .collect();
                widgets::popup_menu(
                    id("action-menu"),
                    items,
                    ACTIONS_X,
                    31.,
                    170.,
                    s,
                    move |index, window, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.open_action(actions[index].1, window, cx)
                        });
                    },
                )
            }
        }
    }

    fn dialog(&self, action: Action, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let mut content = Vec::new();
        if action.has_name() {
            content.push(
                div()
                    .id(id("profile-name"))
                    .test_support()
                    .absolute()
                    .left(px(14.))
                    .right(px(14.))
                    .top(px(50.))
                    .child(
                        Input::new(&self.name)
                            .aria_label("配置文件名称")
                            .cleanable(false),
                    )
                    .into_any_element(),
            );
        } else {
            content.push(widgets::comment_block(
                id("confirm"),
                profile_label(&self.draft.selected),
                14.,
                49.,
                365.,
                48.,
                s,
            ));
        }
        content.extend(widgets::dialog_footer(
            380.,
            148.,
            self.error.as_deref(),
            DialogButtonSpec::new(id("dialog-apply"), "确定", true, true),
            DialogButtonSpec::new(id("dialog-cancel"), "取消", true, false),
            s,
            cx.listener(|page, _, _, cx| page.submit(cx)),
            cx.listener(|page, _, _, cx| {
                page.dialog = None;
                cx.notify();
            }),
        ));
        widgets::dialog_shell(
            id("dialog-layer"),
            id("dialog"),
            W,
            H,
            108.,
            110.,
            380.,
            148.,
            Some(action.title(self.draft.selected.scope)),
            s,
            cx.listener(|page, _, _, cx| {
                page.dialog = None;
                cx.notify();
            }),
            content,
        )
    }
}

fn level_label(level: InspectionLevel) -> &'static str {
    LEVELS
        .iter()
        .find(|(known, _)| *known == level)
        .map_or("", |(_, label)| *label)
}

impl OwnedPageState for InspectionsPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(W);
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.search.clone(), self.name.clone()]
    }
    fn is_dirty(&self, _: &App) -> bool {
        self.saved != self.draft
    }
    fn build_updates(&self, _: &App) -> Vec<(String, SettingScope, Value)> {
        self.draft.updates(&self.saved)
    }
    fn mark_saved(&mut self, _: &App) {
        self.saved.clone_from(&self.draft);
    }
    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.saved = InspectionProfiles::load(self.settings.as_ref(), self.has_project);
        self.draft.clone_from(&self.saved);
        self.menu = None;
        self.dialog = None;
        self.error = None;
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let rules = self
            .registry
            .as_ref()
            .map_or_else(Vec::new, PsiProviderRegistry::inspection_rules);
        let query = self.search.read(cx).value().trim().to_lowercase();
        let searching = !query.is_empty();
        let visible: Vec<_> = rules
            .iter()
            .copied()
            .filter(|rule| self.filtered(rule, &query))
            .collect();
        let selected = self
            .selected
            .filter(|rule| visible.contains(rule) && (searching || self.open.contains(rule.group)));
        let hint = if rules.is_empty() {
            "当前没有语言扩展提供检查。"
        } else if visible.is_empty() {
            "没有符合当前搜索或筛选条件的检查。"
        } else {
            "选择一项检查以查看说明和严重性。"
        };
        let can_expand = !searching && visible.iter().any(|rule| !self.open.contains(rule.group));
        let can_collapse = !searching && visible.iter().any(|rule| self.open.contains(rule.group));
        let locked = self.profile().locked;
        let mut page = div()
            .id(id("page"))
            .test_support()
            .relative()
            .w(px(W))
            .h(px(H))
            .child(widgets::label_box(
                id("profile-label"),
                "配置文件:",
                0.,
                3.,
                PROFILE_X,
                28.,
                s,
                s.text,
                13.,
            ))
            .child(widgets::combo_at(
                id("profile"),
                profile_label(&self.draft.selected),
                None,
                PROFILE_X,
                3.,
                PROFILE_W,
                self.has_project,
                s,
                cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Profiles, cx)),
            ))
            .child(
                div()
                    .id(id("actions"))
                    .test_support()
                    .aria_label("配置文件操作")
                    .absolute()
                    .left(px(ACTIONS_X))
                    .top(px(3.))
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(controls::actions_gear_icon(s.icon))
                    .on_click(cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Actions, cx))),
            )
            .child(
                div()
                    .absolute()
                    .top(px(35.))
                    .w_full()
                    .h(px(1.))
                    .bg(s.menu_border),
            )
            .child(
                div()
                    .id(id("search"))
                    .test_support()
                    .absolute()
                    .left(px(3.))
                    .top(px(44.))
                    .w(px(147.))
                    .child(
                        Input::new(&self.search)
                            .aria_label("搜索检查")
                            .cleanable(true)
                            .focus_bordered(false)
                            .h(px(28.))
                            .bg(s.content_bg)
                            .border_color(s.input_border)
                            .prefix(Icon::new(IconName::Search).size(px(14.)).text_color(s.icon)),
                    ),
            )
            .when(self.filter != Filter::All, |page| {
                page.child(
                    div()
                        .absolute()
                        .left(px(FILTER_X))
                        .top(px(46.))
                        .size(px(24.))
                        .rounded(px(3.))
                        .bg(s.row_selected_bg),
                )
            })
            .child(widgets::icon_button(
                id("filter"),
                match self.filter {
                    Filter::All => "筛选：全部检查",
                    Filter::Enabled => "筛选：已启用的检查",
                    Filter::Disabled => "筛选：已禁用的检查",
                    Filter::Modified => "筛选：已修改的检查",
                },
                FILTER_ICON,
                FILTER_X,
                46.,
                24.,
                24.,
                18.,
                true,
                s,
                cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Filter, cx)),
            ))
            .child(
                div()
                    .absolute()
                    .left(px(189.))
                    .top(px(48.))
                    .w(px(1.))
                    .h(px(20.))
                    .bg(s.menu_border),
            )
            .child(widgets::icon_button(
                id("expand"),
                "全部展开",
                EXPAND_ICON,
                194.,
                46.,
                24.,
                24.,
                16.,
                can_expand,
                s,
                cx.listener({
                    let groups: Vec<_> = visible.iter().map(|rule| rule.group).collect();
                    move |page, _, _, cx| {
                        page.open.extend(groups.iter().copied());
                        cx.notify();
                    }
                }),
            ))
            .child(widgets::icon_button(
                id("collapse"),
                "全部收起",
                COLLAPSE_ICON,
                220.,
                46.,
                24.,
                24.,
                16.,
                can_collapse,
                s,
                cx.listener(|page, _, _, cx| {
                    page.open.clear();
                    cx.notify();
                }),
            ))
            .child(self.tree(&visible, searching, s, cx))
            .child(self.panel(selected, hint, s, cx));
        page = page.child(widgets::checkbox_row(
            id("locked"),
            "默认禁用新增的检查",
            0.,
            519.,
            locked,
            true,
            s,
            cx.listener(move |page, _, _, cx| {
                page.profile_mut().set_locked(!locked, &rules);
                cx.notify();
            }),
        ));
        if let Some(menu) = self.menu {
            page = page
                .child(
                    deferred(widgets::popup_backdrop(
                        id("backdrop"),
                        W,
                        H,
                        cx.listener(|page, _, _, cx| {
                            page.menu = None;
                            cx.notify();
                        }),
                    ))
                    .with_priority(1),
                )
                .child(deferred(self.menu(menu, s, cx)).with_priority(2));
        }
        if let Some(action) = self.dialog {
            page = page.child(self.dialog(action, s, cx));
        }
        page.into_any_element()
    }
}
