//! 设置「插件」页（INF-P2.2b / Phase 4b）：统一列出内置插件与运行时插件清单
//! （同源于 `ExtensionHostService::unified_catalog`），运行插件提供 Extension Host 生命周期入口。

use std::collections::{BTreeMap, BTreeSet};

use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::component::{Icon, IconName};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window,
    deferred, div, px, relative,
};
use keyide_platform::application::Application;
use keyide_platform::extension_host::{HostStatus, RuntimePluginDescriptor};
use keyide_platform::plugin::{CatalogDescriptor, PluginOrigin};

use super::owned_page::{OwnedPage, OwnedPageState};
use super::{PageInitContext, SettingsPagesHost, tr_bundle};
use crate::api::design::Settings;
use crate::api::settings::ui::SettingsPageChrome;
use crate::api::settings::ui::forms::paragraph;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::SettingScope;

const BUNDLE: &str = "messages.IdeBundle";
const SEARCH: &str = "plugin.manager.search.all.plugins";
const FILTER: &str = "plugins.configurable.filter.plugins";
const COLLAPSED_LIMIT: usize = 3;
const FILTER_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="none" stroke="black" stroke-linejoin="round" d="M2 3h12L9 9v3l-2 1V9z"/></svg>"#;
const PLUGIN_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M8 3v5m8-5v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4"/></svg>"#;

#[derive(Clone, Copy, Eq, PartialEq)]
enum StatusFilter {
    All,
    Enabled,
    Disabled,
}

impl StatusFilter {
    fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
        }
    }

    fn matches(self, enabled: bool) -> bool {
        match self {
            Self::All => true,
            Self::Enabled => enabled,
            Self::Disabled => !enabled,
        }
    }
}

pub(super) struct PluginsPage {
    application: Option<Application>,
    search: Entity<InputState>,
    selection: Option<&'static str>,
    filter: StatusFilter,
    filter_open: bool,
    expanded: [bool; 3],
    pending_enabled: BTreeMap<&'static str, bool>,
    _search_subscription: Subscription,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> OwnedPage<PluginsPage> {
    OwnedPage::new(cx, |cx| {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr_bundle(cx, BUNDLE, SEARCH)));
        let search_subscription = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        PluginsPage {
            application: init.application.clone(),
            search,
            selection: None,
            filter: StatusFilter::All,
            filter_open: false,
            expanded: [false; 3],
            pending_enabled: BTreeMap::new(),
            _search_subscription: search_subscription,
        }
    })
}

impl PluginsPage {
    fn toggle_plugin(&mut self, id: &'static str, enabled: bool, saved_enabled: bool) {
        if enabled == saved_enabled {
            self.pending_enabled.remove(id);
        } else {
            self.pending_enabled.insert(id, enabled);
        }
    }
}

impl OwnedPageState for PluginsPage {
    const PAGE_ID: &'static str = "plugins";
    const KEY_PREFIX: &'static str = "";
    const CUSTOM_CHROME: bool = true;

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        vec![self.search.clone()]
    }

    fn is_dirty(&self, _cx: &App) -> bool {
        !self.pending_enabled.is_empty()
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        Vec::new()
    }

    fn mark_saved(&mut self, _cx: &App) {}

    fn after_apply(
        &mut self,
        application: Option<&Application>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.pending_enabled.is_empty() {
            return Ok(());
        }
        let application = application
            .or(self.application.as_ref())
            .ok_or("没有应用内核，无法保存插件状态")?;
        let host = crate::api::host::settings_host(cx).ok_or("没有设置宿主，无法保存插件状态")?;
        let mut targets: Vec<_> = self
            .pending_enabled
            .iter()
            .map(|(&id, &enabled)| (enabled, id))
            .collect();
        targets.sort_unstable();
        for (enabled, id) in targets {
            if application
                .is_plugin_enabled(id)
                .map_err(|err| err.to_string())?
                != enabled
            {
                host.set_plugin_enabled(cx, id, enabled);
                if application
                    .is_plugin_enabled(id)
                    .map_err(|err| err.to_string())?
                    != enabled
                {
                    return Err(format!("无法保存插件 {id} 的启用状态"));
                }
            }
            self.pending_enabled.remove(id);
        }
        Ok(())
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.pending_enabled.clear();
        cx.notify();
    }

    fn chrome(&self, s: &Settings, cx: &mut Context<Self>) -> SettingsPageChrome {
        let search = Input::new(&self.search)
            .aria_label(tr_bundle(cx, BUNDLE, SEARCH))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(13.))
            .text_color(s.text)
            .prefix(Icon::new(IconName::Search).size(px(15.)).text_color(s.icon));
        let labels = [
            (
                StatusFilter::All,
                super::tr(cx, "keyide.plugins.filter.all"),
            ),
            (
                StatusFilter::Enabled,
                super::tr(cx, "keyide.plugins.filter.enabled"),
            ),
            (
                StatusFilter::Disabled,
                super::tr(cx, "keyide.plugins.filter.disabled"),
            ),
        ];
        let menu = self.filter_open.then(|| {
            div()
                .id("settings-plugins-filter-menu")
                .test_support()
                .absolute()
                .top(px(29.))
                .right_0()
                .w(px(144.))
                .rounded(px(4.))
                .border_1()
                .border_color(s.menu_border)
                .bg(s.menu_bg)
                .occlude()
                .children(labels.into_iter().map(|(filter, label)| {
                    div()
                        .id(format!("settings-plugins-filter-{}", filter.key()))
                        .test_support()
                        .aria_label(label.clone())
                        .px(px(9.))
                        .h(px(26.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .text_color(s.text)
                        .when(self.filter == filter, |row| row.bg(s.row_selected_bg))
                        .cursor_pointer()
                        .hover(|row| row.bg(s.row_hover_bg))
                        .on_click(cx.listener(move |state, _, _, cx| {
                            state.filter = filter;
                            state.filter_open = false;
                            cx.notify();
                        }))
                        .child(label)
                }))
        });
        let toolbar = div()
            .relative()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .max_w(px(362.))
            .ml(px(18.))
            .mt(px(8.))
            .child(
                div()
                    .id("settings-plugins-search")
                    .test_support()
                    .h(px(28.))
                    .min_w_0()
                    .flex_1()
                    .child(crate::api::kit::Styled::h(search, px(28.))),
            )
            .child(
                div()
                    .id("settings-plugins-filter")
                    .test_support()
                    .aria_label(tr_bundle(cx, BUNDLE, FILTER))
                    .size(px(24.))
                    .flex_none()
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|row| row.bg(s.row_hover_bg))
                    .when(
                        self.filter_open || self.filter != StatusFilter::All,
                        |row| row.bg(s.row_selected_bg),
                    )
                    .on_click(cx.listener(|state, _, _, cx| {
                        state.filter_open = !state.filter_open;
                        cx.notify();
                    }))
                    .child(
                        Icon::default()
                            .data(FILTER_ICON)
                            .size(px(15.))
                            .text_color(s.icon),
                    ),
            )
            .when_some(menu, |bar, menu| bar.child(deferred(menu).with_priority(1)))
            .into_any_element();
        SettingsPageChrome {
            toolbar: Some(toolbar),
            owns_scrolling: true,
        }
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let Some(application) = self.application.as_ref() else {
            return paragraph(s, "没有应用内核，无法读取插件目录");
        };
        let service = application.extension_hosts();
        let catalog = service.unified_catalog(application);
        let disabled: BTreeSet<_> = application
            .disabled_plugin_ids()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let enabled = |entry: &CatalogDescriptor| {
            entry.enabled
                && self
                    .pending_enabled
                    .get(entry.id.0)
                    .copied()
                    .unwrap_or_else(|| !disabled.contains(entry.id.0))
        };
        let query = self.search.read(cx).value().trim().to_lowercase();
        let mut visible: Vec<_> = catalog
            .descriptors()
            .iter()
            .filter(|entry| {
                if !self.filter.matches(enabled(entry)) {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                let id = entry.id.0.to_lowercase();
                let name = entry.name.to_lowercase();
                let mut desc = None;
                query.split_whitespace().all(|part| {
                    id.contains(part)
                        || name.contains(part)
                        || (entry.origin == PluginOrigin::Runtime
                            && desc
                                .get_or_insert_with(|| {
                                    service
                                        .descriptor(entry.id.0)
                                        .map(|runtime| runtime.description.to_lowercase())
                                        .unwrap_or_default()
                                })
                                .contains(part))
                })
            })
            .collect();
        visible.sort_by(|a, b| {
            a.name
                .as_str()
                .cmp(b.name.as_str())
                .then_with(|| a.id.cmp(&b.id))
        });
        let selected = self
            .selection
            .and_then(|id| visible.iter().copied().find(|entry| entry.id.0 == id))
            .or_else(|| visible.first().copied());
        let sections = [
            (
                PluginOrigin::LanguagePack,
                super::tr(cx, "keyide.plugins.language_packs"),
                "settings-plugins-show-language-packs",
            ),
            (
                PluginOrigin::Runtime,
                tr_bundle(cx, BUNDLE, "plugin.manager.tab.installed"),
                "settings-plugins-show-installed",
            ),
            (
                PluginOrigin::Builtin,
                super::tr(cx, "keyide.plugins.bundled"),
                "settings-plugins-show-bundled",
            ),
        ];
        let list = sections
            .into_iter()
            .enumerate()
            .filter_map(|(index, (origin, label, toggle_id))| {
                let rows = visible
                    .iter()
                    .copied()
                    .filter(|entry| entry.origin == origin);
                let count = rows.clone().count();
                if count == 0 {
                    return None;
                }
                let collapsible =
                    query.is_empty() && self.filter == StatusFilter::All && count > COLLAPSED_LIMIT;
                let expanded = self.expanded[index];
                let limit = if collapsible && !expanded {
                    COLLAPSED_LIMIT
                } else {
                    count
                };
                let clear_selection_on_collapse = self.selection.is_some_and(|id| {
                    rows.clone()
                        .skip(COLLAPSED_LIMIT)
                        .any(|entry| entry.id.0 == id)
                });
                let rows = rows.take(limit).map(|entry| {
                    let id = entry.id.0;
                    let status = if enabled(entry) { "●" } else { "○" };
                    div()
                        .id(format!("settings-plugin-row-{id}"))
                        .test_support()
                        .aria_label(entry.name.clone())
                        .flex()
                        .items_center()
                        .h(px(52.))
                        .gap_2()
                        .px(px(8.))
                        .rounded(px(4.))
                        .when(
                            selected.is_some_and(|selected| selected.id.0 == id),
                            |row| row.bg(s.row_selected_bg),
                        )
                        .cursor_pointer()
                        .hover(|row| row.bg(s.row_hover_bg))
                        .on_click(cx.listener(move |state, _, _, cx| {
                            state.selection = Some(id);
                            cx.notify();
                        }))
                        .child(
                            Icon::default()
                                .data(PLUGIN_ICON)
                                .size(px(32.))
                                .text_color(s.icon),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(s.text)
                                        .truncate()
                                        .child(entry.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(s.text_muted)
                                        .child(entry.version.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(s.text_muted)
                                .child(status),
                        )
                });
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .px(px(8.))
                                .py(px(5.))
                                .text_size(px(12.))
                                .text_color(s.text_secondary)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("{label} {count}")),
                        )
                        .children(rows)
                        .when(collapsible, |section| {
                            let label = if expanded {
                                tr_bundle(cx, BUNDLE, "plugins.configurable.show.less")
                            } else {
                                super::tr_bundle_format(
                                    cx,
                                    BUNDLE,
                                    "plugins.configurable.show.hidden.row",
                                    &[("0", &(count - COLLAPSED_LIMIT).to_string())],
                                )
                            };
                            section.child(
                                div()
                                    .id(toggle_id)
                                    .test_support()
                                    .aria_label(label.clone())
                                    .px(px(8.))
                                    .py(px(5.))
                                    .text_size(px(12.))
                                    .text_color(s.accent)
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |state, _, _, cx| {
                                        state.expanded[index] = !expanded;
                                        if expanded && clear_selection_on_collapse {
                                            state.selection = None;
                                        }
                                        cx.notify();
                                    }))
                                    .child(label),
                            )
                        }),
                )
            })
            .collect::<Vec<_>>();
        let details = selected.map(|entry| match entry.origin {
            PluginOrigin::Builtin => {
                builtin_plugin_card(entry, !enabled(entry), disabled.contains(entry.id.0), cx)
            }
            PluginOrigin::LanguagePack => language_pack_card(
                entry,
                application,
                !enabled(entry),
                disabled.contains(entry.id.0),
                cx,
            ),
            PluginOrigin::Runtime => service
                .descriptor(entry.id.0)
                .map(|descriptor| {
                    plugin_card(
                        application,
                        &descriptor,
                        entry.id.0,
                        !enabled(entry),
                        disabled.contains(entry.id.0),
                        cx,
                    )
                })
                .unwrap_or_else(|| paragraph(s, &entry.name)),
        });
        let failures = service.manifest_failures();
        let resolution = service.resolve_default_with_application(application, &disabled);
        let notes = failures
            .iter()
            .map(ToString::to_string)
            .chain(
                resolution
                    .failures
                    .iter()
                    .map(|failure| format!("{}: {}", failure.plugin, failure.message)),
            )
            .collect::<Vec<_>>();
        div()
            .id("settings-plugins-page")
            .test_support()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .mt(px(8.))
            .border_t_1()
            .border_color(s.border)
            .child(
                div()
                    .id("settings-plugins-list")
                    .test_support()
                    .w(px(314.))
                    .max_w(relative(0.55))
                    .flex_none()
                    .min_w_0()
                    .border_r_1()
                    .border_color(s.border)
                    .overflow_y_scroll()
                    .p(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .children(list)
                            .children(notes.into_iter().map(|note| paragraph(s, &note))),
                    ),
            )
            .child(
                div()
                    .id("settings-plugins-details")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scroll()
                    .p(px(16.))
                    .child(details.unwrap_or_else(|| {
                        div()
                            .id("settings-plugins-no-match")
                            .test_support()
                            .child(paragraph(s, &super::tr(cx, "keyide.plugins.no_match")))
                            .into_any_element()
                    })),
            )
            .into_any_element()
    }
}

fn language_pack_card(
    entry: &CatalogDescriptor,
    application: &Application,
    user_disabled: bool,
    saved_disabled: bool,
    cx: &mut Context<PluginsPage>,
) -> AnyElement {
    let Some(s) = crate::api::design::current_settings(cx) else {
        return div().into_any_element();
    };
    let id = entry.id.0;
    let pack = application
        .i18n()
        .language_packs()
        .into_iter()
        .find(|pack| pack.id == id);
    let status_label = if user_disabled {
        super::tr(cx, "keyide.plugins.status.disabled")
    } else {
        super::tr(cx, "keyide.plugins.status.enabled")
    };
    let source = pack.as_ref().map(|pack| {
        if pack.bundled {
            super::tr(cx, "keyide.plugins.language_pack.bundled")
        } else {
            super::tr(cx, "keyide.plugins.language_pack.installed")
        }
    });
    let mut lines: Vec<AnyElement> = vec![
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-language-status-{id}")),
            &super::tr(cx, "keyide.plugins.field.status"),
            &status_label,
        ),
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-language-version-{id}")),
            &super::tr(cx, "keyide.plugins.field.version"),
            &entry.version,
        ),
    ];
    if let Some(pack) = &pack {
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-language-locale-{id}")),
            &super::tr(cx, "keyide.plugins.field.locale"),
            &format!("{} ({})", pack.display_name, pack.locale),
        ));
        if let Some(source) = source {
            lines.push(key_value_line(
                &s,
                SharedString::from(format!("settings-plugin-language-source-{id}")),
                &super::tr(cx, "keyide.plugins.field.source"),
                &source,
            ));
        }
    }
    let label = if user_disabled {
        super::tr(cx, "keyide.plugins.action.enable")
    } else {
        super::tr(cx, "keyide.plugins.action.disable")
    };
    let actions = vec![host_button(
        &s,
        SharedString::from(format!("settings-plugin-language-toggle-{id}")),
        label,
        move |state, _| state.toggle_plugin(id, user_disabled, !saved_disabled),
        cx,
    )];
    lines.push(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex().flex_row().gap_2().children(actions))
            .into_any_element(),
    );
    plugin_details(&s, &entry.name, None, lines)
}

fn builtin_plugin_card(
    descriptor: &CatalogDescriptor,
    user_disabled: bool,
    saved_disabled: bool,
    cx: &mut Context<PluginsPage>,
) -> AnyElement {
    let Some(s) = crate::api::design::current_settings(cx) else {
        return div().into_any_element();
    };
    let manifest_disabled = !descriptor.enabled;
    let status_label = if manifest_disabled {
        super::tr(cx, "keyide.plugins.status.manifest_disabled")
    } else if user_disabled {
        super::tr(cx, "keyide.plugins.status.disabled")
    } else {
        super::tr(cx, "keyide.plugins.status.enabled")
    };
    let id = descriptor.id.0;
    let optional_suffix = super::tr(cx, "keyide.plugins.optional");
    let dependencies = if descriptor.dependencies.is_empty() {
        super::tr(cx, "keyide.plugins.none").to_string()
    } else {
        descriptor
            .dependencies
            .iter()
            .map(|dependency| {
                let mut text = dependency.id.0.to_string();
                if dependency.optional {
                    text.push_str(&optional_suffix);
                }
                match (&dependency.min_version, &dependency.max_version) {
                    (Some(min), Some(max)) => text.push_str(&format!(" [{min}, {max}]")),
                    (Some(min), None) => text.push_str(&format!(" >= {min}")),
                    (None, Some(max)) => text.push_str(&format!(" <= {max}")),
                    (None, None) => {}
                }
                text
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let builtin_suffix = super::tr(cx, "keyide.plugins.builtin_suffix");
    let mut lines = vec![
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-builtin-status-{id}")),
            &super::tr(cx, "keyide.plugins.field.status"),
            &status_label,
        ),
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-builtin-meta-{id}")),
            &super::tr(cx, "keyide.plugins.field.version"),
            &format!("{}{}", descriptor.version, builtin_suffix),
        ),
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-builtin-deps-{id}")),
            &super::tr(cx, "keyide.plugins.field.dependencies"),
            &dependencies,
        ),
    ];
    if let Some(error) = &descriptor.validation_error {
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-builtin-diagnostic-{id}")),
            &super::tr(cx, "keyide.plugins.field.diagnostic"),
            error,
        ));
    }
    if !manifest_disabled {
        let actions = vec![host_button(
            &s,
            SharedString::from(format!("settings-plugin-builtin-toggle-{id}")),
            if user_disabled {
                super::tr(cx, "keyide.plugins.action.enable")
            } else {
                super::tr(cx, "keyide.plugins.action.disable")
            },
            move |state, _| state.toggle_plugin(id, user_disabled, !saved_disabled),
            cx,
        )];
        lines.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().flex().flex_row().gap_2().children(actions))
                .into_any_element(),
        );
    }
    plugin_details(&s, &descriptor.name, None, lines)
}

fn plugin_card(
    application: &Application,
    descriptor: &RuntimePluginDescriptor,
    id: &'static str,
    user_disabled: bool,
    saved_disabled: bool,
    cx: &mut Context<PluginsPage>,
) -> AnyElement {
    let Some(s) = crate::api::design::current_settings(cx) else {
        return div().into_any_element();
    };
    let service = application.extension_hosts();
    let snapshot = service.host(&descriptor.id);
    let status = snapshot.as_ref().map(|host| host.status.clone());
    let manifest_disabled = !descriptor.enabled;
    let status_label = if manifest_disabled {
        super::tr(cx, "keyide.plugins.status.manifest_disabled")
    } else if user_disabled {
        super::tr(cx, "keyide.plugins.status.disabled")
    } else {
        status_label(status.as_ref(), cx)
    };
    let managed = crate::api::host::settings_host(cx)
        .is_some_and(|host| host.plugin_is_managed(cx, &descriptor.id));
    let plugin_id = descriptor.id.clone();

    let meta = format!(
        "{} · schema v{} · API v{} · {} {} {}",
        descriptor.version,
        descriptor.schema_version,
        descriptor.api_version,
        super::tr(cx, "keyide.plugins.label.startup"),
        descriptor.entry.program,
        descriptor.entry.args.join(" ")
    );
    let activation = descriptor
        .effective_activation()
        .iter()
        .map(|rule| rule.display_label())
        .collect::<Vec<_>>()
        .join("; ");
    let static_counts = descriptor.static_contribution_counts();
    let static_summary = format!(
        "{} {} · {} {} · {} {} · {} {} · {} {}",
        super::tr(cx, "keyide.plugins.summary.commands"),
        static_counts.commands,
        super::tr(cx, "keyide.plugins.summary.settings"),
        static_counts.settings,
        super::tr(cx, "keyide.plugins.summary.languages"),
        static_counts.languages,
        super::tr(cx, "keyide.plugins.summary.file_types"),
        static_counts.file_types,
        super::tr(cx, "keyide.plugins.summary.debug_adapters"),
        static_counts.debug_adapters
    );
    let mut lines: Vec<AnyElement> = vec![
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-status-{}", descriptor.id)),
            &super::tr(cx, "keyide.plugins.field.status"),
            &status_label,
        ),
        key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-meta-{}", descriptor.id)),
            &super::tr(cx, "keyide.plugins.field.version"),
            meta.trim_end(),
        ),
    ];
    if descriptor.is_v2() {
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-activation-{}", descriptor.id)),
            &super::tr(cx, "keyide.plugins.field.activation"),
            activation.as_str(),
        ));
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-static-{}", descriptor.id)),
            &super::tr(cx, "keyide.plugins.field.static_contributions"),
            &static_summary,
        ));
    }
    if let Some(update) = service.plugin_update(&descriptor.id) {
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-update-{}", descriptor.id)),
            &super::tr(cx, "keyide.plugins.field.update"),
            &format!("{} → {}", update.from_version, update.to_version),
        ));
    }
    if !descriptor.permissions.is_empty() {
        let permissions = descriptor
            .permissions
            .iter()
            .map(|permission| permission.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-permissions-{}", descriptor.id)),
            &super::tr(cx, "keyide.plugins.field.permissions"),
            &permissions,
        ));
    }
    if let Some(snapshot) = &snapshot {
        let mut details = format!(
            "{} {} · {} {} · {} {} · {} {}",
            super::tr(cx, "keyide.plugins.summary.commands"),
            snapshot.command_count,
            super::tr(cx, "keyide.plugins.summary.settings"),
            snapshot.setting_count,
            super::tr(cx, "keyide.plugins.summary.languages"),
            snapshot.language_count,
            super::tr(cx, "keyide.plugins.summary.debug_adapters"),
            snapshot.debug_adapter_count
        );
        if snapshot.file_type_count > 0 {
            details = format!(
                "{details} · {} {}",
                super::tr(cx, "keyide.plugins.summary.file_types"),
                snapshot.file_type_count
            );
        }
        if let (Some(name), Some(version)) = (&snapshot.host_name, &snapshot.host_version) {
            details = format!(
                "{} {name} {version} · {details}",
                super::tr(cx, "keyide.plugins.label.host")
            );
        }
        lines.push(key_value_line(
            &s,
            SharedString::from(format!("settings-plugin-contributions-{}", descriptor.id)),
            &super::tr(cx, "keyide.plugins.field.contributions"),
            &details,
        ));
        if let Some(last_activation) = &snapshot.last_activation {
            lines.push(key_value_line(
                &s,
                SharedString::from(format!("settings-plugin-last-activation-{}", descriptor.id)),
                &super::tr(cx, "keyide.plugins.field.last_activated"),
                last_activation,
            ));
        }
    }
    if status == Some(HostStatus::Failed)
        && let Some(error) = snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.last_error.clone())
    {
        let last_error = super::tr(cx, "keyide.plugins.field.last_error").replace("{0}", &error);
        lines.push(
            div()
                .id(SharedString::from(format!(
                    "settings-plugin-error-{}",
                    descriptor.id
                )))
                .aria_label(last_error.clone())
                .test_support()
                .text_size(px(12.))
                .line_height(relative(1.5))
                .text_color(s.text_muted)
                .child(last_error)
                .into_any_element(),
        );
    }

    let mut actions: Vec<AnyElement> = Vec::new();
    if !manifest_disabled {
        actions.push(host_button(
            &s,
            SharedString::from(format!("settings-plugin-toggle-{}", descriptor.id)),
            if user_disabled {
                super::tr(cx, "keyide.plugins.action.enable")
            } else {
                super::tr(cx, "keyide.plugins.action.disable")
            },
            move |state, _| state.toggle_plugin(id, user_disabled, !saved_disabled),
            cx,
        ));
    }
    if !saved_disabled && !user_disabled && !manifest_disabled {
        actions.push(host_button(
            &s,
            SharedString::from(format!("settings-plugin-restart-{}", descriptor.id)),
            if status == Some(HostStatus::Failed) {
                super::tr(cx, "keyide.plugins.action.retry")
            } else if managed || status == Some(HostStatus::Running) {
                super::tr(cx, "keyide.plugins.action.restart")
            } else {
                super::tr(cx, "keyide.plugins.action.start")
            },
            {
                let plugin_id = plugin_id.clone();
                move |_, cx| {
                    if let Some(host) = crate::api::host::settings_host(cx) {
                        host.restart_plugin_host(cx, &plugin_id);
                    }
                }
            },
            cx,
        ));
        if managed {
            actions.push(host_button(
                &s,
                SharedString::from(format!("settings-plugin-stop-{}", descriptor.id)),
                super::tr(cx, "keyide.plugins.action.stop"),
                {
                    let plugin_id = plugin_id.clone();
                    move |_, cx| {
                        if let Some(host) = crate::api::host::settings_host(cx) {
                            host.stop_plugin_host(cx, &plugin_id);
                        }
                    }
                },
                cx,
            ));
        }
    }
    if !actions.is_empty() {
        lines.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().flex().flex_row().gap_2().children(actions))
                .into_any_element(),
        );
    }

    let description =
        (!descriptor.description.trim().is_empty()).then_some(descriptor.description.as_str());
    plugin_details(&s, &descriptor.name, description, lines)
}

fn plugin_details(
    s: &Settings,
    title: &str,
    description: Option<&str>,
    lines: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(s.text)
                .child(title.to_owned()),
        )
        .when_some(description, |detail, text| detail.child(paragraph(s, text)))
        .children(lines)
        .into_any_element()
}

fn key_value_line(s: &Settings, id: SharedString, label: &str, value: &str) -> AnyElement {
    div()
        .id(id)
        .aria_label(format!("{label}: {value}"))
        .test_support()
        .flex()
        .flex_row()
        .items_start()
        .gap_2()
        .text_size(px(12.))
        .line_height(relative(1.5))
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .text_color(s.text_muted)
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(s.text)
                .child(value.to_string()),
        )
        .into_any_element()
}

fn host_button(
    s: &Settings,
    id: SharedString,
    text: impl Into<SharedString>,
    action: impl Fn(&mut PluginsPage, &mut App) + 'static,
    cx: &mut Context<PluginsPage>,
) -> AnyElement {
    let text: SharedString = text.into();
    div()
        .id(id)
        .aria_label(text.clone())
        .test_support()
        .h(px(28.))
        .min_w(px(64.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(s.border)
        .bg(s.input_bg)
        .text_size(px(12.))
        .text_color(s.text)
        .cursor_pointer()
        .on_click(cx.listener(move |state, _: &ClickEvent, _, cx| {
            action(state, cx);
            cx.notify();
        }))
        .child(text)
        .into_any_element()
}

fn status_label(status: Option<&HostStatus>, cx: &App) -> gpui_kit::SharedString {
    let key = match status {
        Some(HostStatus::Inactive) | None => "keyide.plugins.host.inactive",
        Some(HostStatus::Starting) => "keyide.plugins.host.starting",
        Some(HostStatus::Running) => "keyide.plugins.host.running",
        Some(HostStatus::Failed) => "keyide.plugins.host.failed",
        Some(HostStatus::Stopped) => "keyide.plugins.host.stopped",
    };
    super::tr(cx, key)
}
