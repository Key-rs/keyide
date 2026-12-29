//! 设置「插件」页（INF-P2.2b / Phase 4b）：统一列出内置插件与运行时插件清单
//! （同源于 `ExtensionHostService::unified_catalog`），运行插件提供 Extension Host 生命周期入口。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use std::sync::mpsc;
use std::time::Duration;

use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::component::{Icon, IconName};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, TestSupportExt as _, Window,
    deferred, div, px, relative,
};
use keyide_platform::application::Application;
use keyide_platform::extension_host::{
    CanonicalPluginStatus, CanonicalPluginSummary, FetchedRepositoryPackage, HostStatus,
    InstallPlan, RepositoryPackageSummary, RepositoryUpdate, RuntimePluginDescriptor,
};
use keyide_platform::plugin::{CatalogDescriptor, PluginId, PluginOrigin};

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

#[derive(Clone, Copy, Eq, PartialEq)]
enum RepositoryTaskKind {
    Checking,
    Catalog,
    Preparing,
}

enum RepositoryTaskMessage {
    Updates {
        source: String,
        result: Result<Vec<RepositoryUpdate>, String>,
    },
    Catalog {
        source: String,
        result: Result<Vec<RepositoryPackageSummary>, String>,
    },
    Package {
        result: Box<Result<FetchedRepositoryPackage, String>>,
    },
}

struct RepositoryTaskState {
    kind: RepositoryTaskKind,
    receiver: mpsc::Receiver<RepositoryTaskMessage>,
}

pub(super) struct PluginsPage {
    application: Option<Application>,
    search: Entity<InputState>,
    install_path: Entity<InputState>,
    publisher_name: Entity<InputState>,
    publisher_key: Entity<InputState>,
    repository_path: Entity<InputState>,
    audit_filter: Entity<InputState>,
    refresh_interval: Entity<InputState>,
    secret_plugin_id: Entity<InputState>,
    secret_key: Entity<InputState>,
    secret_value: Entity<InputState>,
    pending_install: Option<InstallPlan>,
    install_error: Option<String>,
    manage_open: bool,
    manage_message: Option<String>,
    repository_checked: bool,
    repository_updates: Vec<RepositoryUpdate>,
    repository_packages: Vec<RepositoryPackageSummary>,
    repository_catalog_source: Option<String>,
    repository_task: Option<RepositoryTaskState>,
    repository_poll_task: Option<Task<()>>,
    repository_watch_task: Option<Task<()>>,
    repository_watch_seen: u64,
    selection: Option<&'static str>,
    filter: StatusFilter,
    filter_open: bool,
    expanded: [bool; 3],
    pending_enabled: BTreeMap<&'static str, bool>,
    _search_subscription: Subscription,
    _install_subscription: Subscription,
    _publisher_name_subscription: Subscription,
    _publisher_key_subscription: Subscription,
    _repository_subscription: Subscription,
    _audit_filter_subscription: Subscription,
    _refresh_interval_subscription: Subscription,
    _secret_plugin_subscription: Subscription,
    _secret_key_subscription: Subscription,
    _secret_value_subscription: Subscription,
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
        let install_path = cx.new(|cx| {
            InputState::new(window, cx).placeholder(super::tr(cx, "keyide.plugins.install.path"))
        });
        let install_subscription = cx.subscribe(&install_path, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let publisher_name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(super::tr(cx, "keyide.plugins.manage.publisher_name"))
        });
        let publisher_name_subscription =
            cx.subscribe(&publisher_name, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let publisher_key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(super::tr(cx, "keyide.plugins.manage.publisher_key"))
        });
        let publisher_key_subscription =
            cx.subscribe(&publisher_key, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let repository_path = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(super::tr(cx, "keyide.plugins.manage.repository"))
        });
        let repository_subscription =
            cx.subscribe(&repository_path, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let audit_filter = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(super::tr(cx, "keyide.plugins.manage.audit_filter"))
        });
        let audit_filter_subscription =
            cx.subscribe(&audit_filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let refresh_interval = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(super::tr(cx, "keyide.plugins.manage.refresh_interval"))
        });
        let refresh_interval_subscription =
            cx.subscribe(&refresh_interval, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let secret_plugin_id = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(super::tr(cx, "keyide.plugins.manage.secret_plugin_id"))
        });
        let secret_plugin_subscription =
            cx.subscribe(&secret_plugin_id, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let secret_key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(super::tr(cx, "keyide.plugins.manage.secret_key"))
        });
        let secret_key_subscription = cx.subscribe(&secret_key, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let secret_value = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(super::tr(cx, "keyide.plugins.manage.secret_value"))
        });
        let secret_value_subscription =
            cx.subscribe(&secret_value, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
        let mut page = PluginsPage {
            application: init.application.clone(),
            search,
            install_path,
            publisher_name,
            publisher_key,
            repository_path,
            audit_filter,
            refresh_interval,
            secret_plugin_id,
            secret_key,
            secret_value,
            pending_install: None,
            install_error: None,
            manage_open: false,
            manage_message: None,
            repository_checked: false,
            repository_updates: Vec::new(),
            repository_packages: Vec::new(),
            repository_catalog_source: None,
            repository_task: None,
            repository_poll_task: None,
            repository_watch_task: None,
            repository_watch_seen: 0,
            selection: None,
            filter: StatusFilter::All,
            filter_open: false,
            expanded: [false; 3],
            pending_enabled: BTreeMap::new(),
            _search_subscription: search_subscription,
            _install_subscription: install_subscription,
            _publisher_name_subscription: publisher_name_subscription,
            _publisher_key_subscription: publisher_key_subscription,
            _repository_subscription: repository_subscription,
            _audit_filter_subscription: audit_filter_subscription,
            _refresh_interval_subscription: refresh_interval_subscription,
            _secret_plugin_subscription: secret_plugin_subscription,
            _secret_key_subscription: secret_key_subscription,
            _secret_value_subscription: secret_value_subscription,
        };
        page.start_repository_watch(cx);
        page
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
        let canonical = application.canonical_plugins();
        let canonical_summaries = canonical.summaries(application);
        let update_map: BTreeMap<String, String> = canonical
            .cached_repository_updates()
            .into_iter()
            .map(|update| (update.plugin_id, update.available_version))
            .collect();
        let entries: Vec<CatalogDescriptor> = catalog.descriptors().to_vec();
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
        let mut visible: Vec<_> = entries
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
                                        .or_else(|| {
                                            canonical_summaries
                                                .iter()
                                                .find(|summary| summary.manifest.id == entry.id.0)
                                                .map(|summary| {
                                                    summary.manifest.description.to_lowercase()
                                                })
                                        })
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
                    let update_badge = update_map.get(id).map(|version| {
                        super::tr(cx, "keyide.plugins.update_available").replace("{0}", version)
                    });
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
                        .when_some(update_badge, |row, badge| {
                            row.child(
                                div()
                                    .id(SharedString::from(format!(
                                        "settings-plugin-update-badge-{id}"
                                    )))
                                    .test_support()
                                    .text_size(px(11.))
                                    .text_color(s.accent)
                                    .child(badge),
                            )
                        })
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
        let details = if let Some(plan) = &self.pending_install {
            Some(install_consent_card(
                s,
                plan,
                self.install_error.as_deref(),
                cx,
            ))
        } else {
            selected.map(|entry| match entry.origin {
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
                PluginOrigin::Runtime => {
                    if let Some(summary) = canonical_summaries
                        .iter()
                        .find(|summary| summary.manifest.id == entry.id.0)
                    {
                        canonical_plugin_card(
                            s,
                            summary,
                            application,
                            !enabled(entry),
                            disabled.contains(entry.id.0),
                            cx,
                        )
                    } else {
                        service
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
                            .unwrap_or_else(|| paragraph(s, &entry.name))
                    }
                }
            })
        };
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
            .chain(canonical.load_failures())
            .chain(
                canonical
                    .dependency_diagnostics(application)
                    .into_iter()
                    .map(|diagnostic| format!("{}: {}", diagnostic.plugin, diagnostic.message)),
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
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(self.install_panel(s, cx))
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

impl PluginsPage {
    fn install_panel(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let input = Input::new(&self.install_path)
            .aria_label(super::tr(cx, "keyide.plugins.install.path"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let toggle_label = if self.manage_open {
            super::tr(cx, "keyide.plugins.manage.hide")
        } else {
            super::tr(cx, "keyide.plugins.manage.show")
        };
        let mut bar = div()
            .id("settings-plugins-install-bar")
            .test_support()
            .flex()
            .flex_col()
            .gap_1()
            .child(input)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(host_button(
                        s,
                        SharedString::from("settings-plugins-install-button"),
                        super::tr(cx, "keyide.plugins.install.button"),
                        |state, app| {
                            let raw = state.install_path.read(app).value().trim().to_string();
                            let Some(application) = state.application.clone() else {
                                state.install_error =
                                    Some("没有应用内核，无法安装插件".to_string());
                                return;
                            };
                            if raw.is_empty() {
                                state.install_error = Some(
                                    tr_bundle(app, BUNDLE, "keyide.plugins.install.path_required")
                                        .to_string(),
                                );
                                return;
                            }
                            match application
                                .canonical_plugins()
                                .prepare_install(&application, Path::new(&raw))
                            {
                                Ok(plan) => {
                                    state.pending_install = Some(plan);
                                    state.install_error = None;
                                }
                                Err(error) => {
                                    state.install_error = Some(error);
                                }
                            }
                        },
                        cx,
                    ))
                    .child(context_button(
                        s,
                        SharedString::from("settings-plugins-manage-toggle"),
                        toggle_label,
                        |state, cx| {
                            state.manage_open = !state.manage_open;
                            if state.manage_open {
                                state.start_repository_watch(cx);
                            }
                        },
                        cx,
                    )),
            );
        if let Some(error) = self.install_error.as_deref() {
            bar = bar.child(
                div()
                    .id("settings-plugins-install-error")
                    .aria_label(error.to_string())
                    .test_support()
                    .text_size(px(11.))
                    .text_color(s.text_muted)
                    .child(error.to_string()),
            );
        }
        if self.manage_open {
            bar = bar.child(self.manage_panel(s, cx));
        }
        bar.into_any_element()
    }

    fn manage_panel(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let publishers = self
            .application
            .as_ref()
            .map(|application| application.canonical_plugins().trusted_publishers())
            .unwrap_or_default();
        let configured = self
            .application
            .as_ref()
            .map(|application| application.canonical_plugins().repositories())
            .unwrap_or_default();
        let cached_updates = self
            .application
            .as_ref()
            .map(|application| application.canonical_plugins().cached_repository_updates())
            .unwrap_or_default();
        let cached_errors = self
            .application
            .as_ref()
            .map(|application| {
                application
                    .canonical_plugins()
                    .cached_repository_update_errors()
            })
            .unwrap_or_default();
        let catalog_query = self.search.read(cx).value().trim().to_lowercase();
        let installed_versions: BTreeMap<String, String> = self
            .application
            .as_ref()
            .map(|application| {
                application
                    .canonical_plugins()
                    .summaries(application)
                    .into_iter()
                    .map(|summary| (summary.manifest.id, summary.manifest.version.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let audit_filter = self.audit_filter.read(cx).value().trim().to_lowercase();
        let audit_lines: Vec<String> = self
            .application
            .as_ref()
            .map(|application| {
                application
                    .canonical_plugins()
                    .read_audit_log(&audit_filter, 12)
            })
            .unwrap_or_default();
        let legacy_extensions = self
            .application
            .as_ref()
            .map(|application| {
                application
                    .canonical_plugins()
                    .legacy_extension_migrations(application)
            })
            .unwrap_or_default();
        let display_updates: &[RepositoryUpdate] =
            if self.repository_updates.is_empty() && !self.repository_checked {
                &cached_updates
            } else {
                &self.repository_updates
            };
        let publisher_rows: Vec<AnyElement> = publishers
            .iter()
            .enumerate()
            .map(|(index, (publisher, keys))| {
                let publisher_owned = publisher.clone();
                let key_rows: Vec<AnyElement> = keys
                    .iter()
                    .enumerate()
                    .map(|(key_index, key)| {
                        let short_key: String = key.chars().take(12).collect();
                        let publisher_key = publisher.clone();
                        let key_owned = key.clone();
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(11.))
                                    .text_color(s.text_muted)
                                    .child(format!("{short_key}…")),
                            )
                            .child(host_button(
                                s,
                                SharedString::from(format!(
                                    "settings-plugins-revoke-publisher-{index}-{key_index}"
                                )),
                                super::tr(cx, "keyide.plugins.manage.revoke"),
                                move |state, app| {
                                    let Some(application) = state.application.clone() else {
                                        return;
                                    };
                                    match application
                                        .canonical_plugins()
                                        .revoke_publisher_key(&publisher_key, &key_owned)
                                    {
                                        Ok(()) => {
                                            state.manage_message = Some(
                                                super::tr(app, "keyide.plugins.manage.key_revoked")
                                                    .to_string(),
                                            );
                                        }
                                        Err(error) => state.manage_message = Some(error),
                                    }
                                },
                                cx,
                            ))
                            .into_any_element()
                    })
                    .collect();
                div()
                    .id(SharedString::from(format!(
                        "settings-plugins-publisher-{index}"
                    )))
                    .test_support()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(11.))
                                    .text_color(s.text)
                                    .child(format!("{publisher} · {} key(s)", keys.len())),
                            )
                            .child(host_button(
                                s,
                                SharedString::from(format!(
                                    "settings-plugins-remove-publisher-{index}"
                                )),
                                super::tr(cx, "keyide.plugins.manage.remove"),
                                move |state, app| {
                                    let Some(application) = state.application.clone() else {
                                        return;
                                    };
                                    match application
                                        .canonical_plugins()
                                        .remove_trusted_publisher(&publisher_owned)
                                    {
                                        Ok(()) => {
                                            state.manage_message = Some(
                                                super::tr(
                                                    app,
                                                    "keyide.plugins.manage.publisher_removed",
                                                )
                                                .to_string(),
                                            );
                                        }
                                        Err(error) => state.manage_message = Some(error),
                                    }
                                },
                                cx,
                            )),
                    )
                    .children(key_rows)
                    .into_any_element()
            })
            .collect();
        let mut publisher_rows = publisher_rows;
        if publisher_rows.is_empty() {
            publisher_rows.push(paragraph(
                s,
                &super::tr(cx, "keyide.plugins.manage.no_publishers"),
            ));
        }
        let repository_rows: Vec<AnyElement> = configured
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let source_owned = source.clone();
                div()
                    .id(SharedString::from(format!(
                        "settings-plugins-repository-{index}"
                    )))
                    .test_support()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.))
                            .text_color(s.text)
                            .child(source.clone()),
                    )
                    .child(host_button(
                        s,
                        SharedString::from(format!("settings-plugins-remove-repository-{index}")),
                        super::tr(cx, "keyide.plugins.manage.remove"),
                        move |state, app| {
                            let Some(application) = state.application.clone() else {
                                return;
                            };
                            match application
                                .canonical_plugins()
                                .remove_repository(&source_owned)
                            {
                                Ok(()) => {
                                    state
                                        .repository_updates
                                        .retain(|update| update.source != source_owned);
                                    state.manage_message = Some(
                                        super::tr(app, "keyide.plugins.manage.repository_removed")
                                            .to_string(),
                                    );
                                }
                                Err(error) => state.manage_message = Some(error),
                            }
                        },
                        cx,
                    ))
                    .into_any_element()
            })
            .collect();
        let mut repository_rows = repository_rows;
        if repository_rows.is_empty() {
            repository_rows.push(paragraph(
                s,
                &super::tr(cx, "keyide.plugins.manage.no_repositories"),
            ));
        }
        let update_rows: Vec<AnyElement> = display_updates
            .iter()
            .map(|update| {
                let plugin_id = update.plugin_id.clone();
                let source = update.source.clone();
                let text = format!(
                    "{} · {} → {}",
                    update.plugin_id, update.installed_version, update.available_version
                );
                div()
                    .id(SharedString::from(format!(
                        "settings-plugins-update-{}",
                        update.plugin_id
                    )))
                    .test_support()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.))
                            .text_color(s.text)
                            .child(text),
                    )
                    .child(context_button(
                        s,
                        SharedString::from(format!(
                            "settings-plugins-upgrade-{}",
                            update.plugin_id
                        )),
                        super::tr(cx, "keyide.plugins.manage.upgrade"),
                        move |state, cx| {
                            if state.repository_task.is_some() {
                                state.manage_message =
                                    Some(super::tr(cx, "keyide.plugins.manage.busy").to_string());
                                return;
                            }
                            let source = if source.is_empty() {
                                state.repository_path.read(cx).value().trim().to_string()
                            } else {
                                source.clone()
                            };
                            state.start_repository_package(source, plugin_id.clone(), cx);
                        },
                        cx,
                    ))
                    .into_any_element()
            })
            .collect();
        let name_input = Input::new(&self.publisher_name)
            .aria_label(super::tr(cx, "keyide.plugins.manage.publisher_name"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let key_input = Input::new(&self.publisher_key)
            .aria_label(super::tr(cx, "keyide.plugins.manage.publisher_key"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let repo_input = Input::new(&self.repository_path)
            .aria_label(super::tr(cx, "keyide.plugins.manage.repository"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let audit_input = Input::new(&self.audit_filter)
            .aria_label(super::tr(cx, "keyide.plugins.manage.audit_filter"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let refresh_input = Input::new(&self.refresh_interval)
            .aria_label(super::tr(cx, "keyide.plugins.manage.refresh_interval"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let secret_plugin_input = Input::new(&self.secret_plugin_id)
            .aria_label(super::tr(cx, "keyide.plugins.manage.secret_plugin_id"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let secret_key_input = Input::new(&self.secret_key)
            .aria_label(super::tr(cx, "keyide.plugins.manage.secret_key"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let secret_value_input = Input::new(&self.secret_value)
            .aria_label(super::tr(cx, "keyide.plugins.manage.secret_value"))
            .cleanable(true)
            .focus_bordered(false)
            .w_full()
            .bg(s.input_bg)
            .border_color(s.input_border)
            .rounded(px(4.))
            .text_size(px(12.))
            .text_color(s.text);
        let busy_label = self.repository_task.as_ref().map(|task| match task.kind {
            RepositoryTaskKind::Checking => super::tr(cx, "keyide.plugins.manage.checking"),
            RepositoryTaskKind::Catalog => super::tr(cx, "keyide.plugins.manage.browsing"),
            RepositoryTaskKind::Preparing => super::tr(cx, "keyide.plugins.manage.preparing"),
        });
        let catalog_rows: Vec<AnyElement> = self
            .repository_packages
            .iter()
            .filter(|package| {
                catalog_query.is_empty()
                    || catalog_query.split_whitespace().all(|part| {
                        format!(
                            "{} {} {} {}",
                            package.name, package.version, package.publisher, package.id
                        )
                        .to_lowercase()
                        .contains(part)
                    })
            })
            .map(|package| {
                let installed = installed_versions
                    .get(&package.id)
                    .is_some_and(|version| version == &package.version);
                let installed_other = installed_versions.contains_key(&package.id);
                let source = self.repository_catalog_source.clone().unwrap_or_default();
                let plugin_id = package.id.clone();
                div()
                    .id(SharedString::from(format!(
                        "settings-plugins-catalog-{}-{}",
                        package.id, package.version
                    )))
                    .test_support()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.))
                            .text_color(s.text)
                            .child(format!(
                                "{} {} · {} ({})",
                                package.name, package.version, package.publisher, package.id
                            )),
                    )
                    .when(!installed, |row| {
                        row.child(context_button(
                            s,
                            SharedString::from(format!(
                                "settings-plugins-catalog-install-{}-{}",
                                package.id, package.version
                            )),
                            if installed_other {
                                super::tr(cx, "keyide.plugins.manage.upgrade")
                            } else {
                                super::tr(cx, "keyide.plugins.manage.install")
                            },
                            move |state, cx| {
                                if state.repository_task.is_some() {
                                    state.manage_message = Some(
                                        super::tr(cx, "keyide.plugins.manage.busy").to_string(),
                                    );
                                    return;
                                }
                                state.start_repository_package(
                                    source.clone(),
                                    plugin_id.clone(),
                                    cx,
                                );
                            },
                            cx,
                        ))
                    })
                    .into_any_element()
            })
            .collect();
        let legacy_rows: Vec<AnyElement> = legacy_extensions
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let id = entry.id.clone();
                let status_label = match entry.status {
                    keyide_platform::extension_host::LegacyMigrationStatus::Pending => {
                        super::tr(cx, "keyide.plugins.manage.legacy_status_pending")
                    }
                    keyide_platform::extension_host::LegacyMigrationStatus::Migrated => {
                        super::tr(cx, "keyide.plugins.manage.legacy_status_migrated")
                    }
                    keyide_platform::extension_host::LegacyMigrationStatus::Installed => {
                        super::tr(cx, "keyide.plugins.manage.legacy_status_installed")
                    }
                };
                let mut detail = format!(
                    "{} {} {} · {}",
                    entry.name, entry.version, entry.id, status_label
                );
                if let Some(error) = &entry.detail {
                    detail = format!("{detail} · {error}");
                }
                let can_migrate = matches!(
                    entry.status,
                    keyide_platform::extension_host::LegacyMigrationStatus::Pending
                ) && entry.detail.is_none();
                div()
                    .id(SharedString::from(format!(
                        "settings-plugins-legacy-{index}"
                    )))
                    .test_support()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.))
                            .text_color(s.text)
                            .child(detail),
                    )
                    .when(can_migrate, |row| {
                        row.child(host_button(
                            s,
                            SharedString::from(format!("settings-plugins-migrate-{index}")),
                            super::tr(cx, "keyide.plugins.manage.legacy_generate"),
                            move |state, app| {
                                let Some(application) = state.application.clone() else {
                                    return;
                                };
                                match application
                                    .canonical_plugins()
                                    .migrate_legacy_extension(&application, &id)
                                {
                                    Ok(path) => {
                                        let message = super::tr(
                                            app,
                                            "keyide.plugins.manage.legacy_generated",
                                        )
                                        .replace("{0}", &path.display().to_string());
                                        state.manage_message = Some(message);
                                    }
                                    Err(error) => state.manage_message = Some(error),
                                }
                            },
                            cx,
                        ))
                    })
                    .into_any_element()
            })
            .collect();
        div()
            .id("settings-plugins-manage-panel")
            .test_support()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(8.))
            .rounded(px(4.))
            .border_1()
            .border_color(s.border)
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(super::tr(cx, "keyide.plugins.manage.publishers_title")),
            )
            .children(publisher_rows)
            .child(name_input)
            .child(key_input)
            .child(host_button(
                s,
                SharedString::from("settings-plugins-add-publisher"),
                super::tr(cx, "keyide.plugins.manage.add_publisher"),
                |state, app| {
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    let name = state.publisher_name.read(app).value().trim().to_string();
                    let key = state.publisher_key.read(app).value().trim().to_string();
                    match application
                        .canonical_plugins()
                        .add_trusted_publisher(&name, &key)
                    {
                        Ok(()) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.publisher_added").to_string(),
                            );
                        }
                        Err(error) => state.manage_message = Some(error),
                    }
                },
                cx,
            ))
            .child(host_button(
                s,
                SharedString::from("settings-plugins-rotate-publisher"),
                super::tr(cx, "keyide.plugins.manage.rotate_key"),
                |state, app| {
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    let name = state.publisher_name.read(app).value().trim().to_string();
                    let key = state.publisher_key.read(app).value().trim().to_string();
                    match application
                        .canonical_plugins()
                        .rotate_publisher_key(&name, &key)
                    {
                        Ok(()) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.key_rotated").to_string(),
                            );
                        }
                        Err(error) => state.manage_message = Some(error),
                    }
                },
                cx,
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(super::tr(cx, "keyide.plugins.manage.repository_title")),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(s.text_muted)
                    .child(super::tr(cx, "keyide.plugins.manage.repositories_title")),
            )
            .children(repository_rows)
            .child(host_button(
                s,
                SharedString::from("settings-plugins-add-official-marketplace"),
                super::tr(cx, "keyide.plugins.manage.add_official_marketplace"),
                |state, app| {
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    match application.canonical_plugins().add_official_marketplace() {
                        Ok(()) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.official_added").to_string(),
                            );
                        }
                        Err(error) => state.manage_message = Some(error),
                    }
                },
                cx,
            ))
            .child(repo_input)
            .child(context_button(
                s,
                SharedString::from("settings-plugins-check-updates"),
                super::tr(cx, "keyide.plugins.manage.check_updates"),
                |state, cx| {
                    if state.repository_task.is_some() {
                        state.manage_message =
                            Some(super::tr(cx, "keyide.plugins.manage.busy").to_string());
                        return;
                    }
                    let raw = state.repository_path.read(cx).value().trim().to_string();
                    if raw.is_empty() {
                        state.manage_message = Some(
                            super::tr(cx, "keyide.plugins.manage.repository_required").to_string(),
                        );
                        return;
                    }
                    state.start_repository_check(raw, cx);
                },
                cx,
            ))
            .child(context_button(
                s,
                SharedString::from("settings-plugins-browse-repository"),
                super::tr(cx, "keyide.plugins.manage.browse"),
                |state, cx| {
                    if state.repository_task.is_some() {
                        state.manage_message =
                            Some(super::tr(cx, "keyide.plugins.manage.busy").to_string());
                        return;
                    }
                    let raw = state.repository_path.read(cx).value().trim().to_string();
                    if raw.is_empty() {
                        state.manage_message = Some(
                            super::tr(cx, "keyide.plugins.manage.repository_required").to_string(),
                        );
                        return;
                    }
                    state.start_repository_catalog(raw, cx);
                },
                cx,
            ))
            .child(host_button(
                s,
                SharedString::from("settings-plugins-cleanup-storage"),
                super::tr(cx, "keyide.plugins.manage.cleanup_storage"),
                |state, app| {
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    match application.canonical_plugins().cleanup_storage() {
                        Ok(freed) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.storage_cleaned")
                                    .replace("{0}", &freed.to_string()),
                            );
                        }
                        Err(error) => state.manage_message = Some(error),
                    }
                },
                cx,
            ))
            .child(host_button(
                s,
                SharedString::from("settings-plugins-export-audit"),
                super::tr(cx, "keyide.plugins.manage.export_audit"),
                |state, app| {
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    match application.canonical_plugins().export_audit_log() {
                        Ok(path) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.audit_exported")
                                    .replace("{0}", &path.display().to_string()),
                            );
                        }
                        Err(error) => state.manage_message = Some(error),
                    }
                },
                cx,
            ))
            .children(update_rows)
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(super::tr(cx, "keyide.plugins.manage.catalog_title")),
            )
            .when(catalog_rows.is_empty(), |panel| {
                panel.child(paragraph(
                    s,
                    &super::tr(cx, "keyide.plugins.manage.catalog_empty"),
                ))
            })
            .children(catalog_rows)
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(super::tr(cx, "keyide.plugins.manage.audit_title")),
            )
            .child(audit_input)
            .when(audit_lines.is_empty(), |panel| {
                panel.child(paragraph(
                    s,
                    &super::tr(cx, "keyide.plugins.manage.audit_empty"),
                ))
            })
            .when(!audit_lines.is_empty(), |panel| {
                panel.child(
                    div()
                        .id("settings-plugins-audit-log")
                        .test_support()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_size(px(11.))
                        .text_color(s.text_muted)
                        .children(audit_lines.into_iter().map(|line| div().child(line))),
                )
            })
            .child(refresh_input)
            .child(host_button(
                s,
                SharedString::from("settings-plugins-apply-refresh-interval"),
                super::tr(cx, "keyide.plugins.manage.apply_interval"),
                |state, app| {
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    let raw = state.refresh_interval.read(app).value().trim().to_string();
                    match raw.parse::<u64>() {
                        Ok(seconds) => match application
                            .canonical_plugins()
                            .set_repository_refresh_interval_seconds(seconds)
                        {
                            Ok(()) => {
                                state.manage_message = Some(
                                    super::tr(app, "keyide.plugins.manage.interval_updated")
                                        .to_string(),
                                );
                            }
                            Err(error) => state.manage_message = Some(error),
                        },
                        Err(_) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.interval_invalid")
                                    .to_string(),
                            );
                        }
                    }
                },
                cx,
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(super::tr(cx, "keyide.plugins.manage.secret_title")),
            )
            .child(secret_plugin_input)
            .child(secret_key_input)
            .child(secret_value_input)
            .child(host_button(
                s,
                SharedString::from("settings-plugins-save-secret"),
                super::tr(cx, "keyide.plugins.manage.save_secret"),
                |state, app| {
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    let id = state.secret_plugin_id.read(app).value().trim().to_string();
                    let key = state.secret_key.read(app).value().trim().to_string();
                    let value = state.secret_value.read(app).value().to_string();
                    match application.canonical_plugins().set_plugin_secret(
                        &application,
                        &id,
                        &key,
                        &value,
                    ) {
                        Ok(()) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.secret_saved").to_string(),
                            );
                        }
                        Err(error) => state.manage_message = Some(error),
                    }
                },
                cx,
            ))
            .child(host_button(
                s,
                SharedString::from("settings-plugins-delete-secret"),
                super::tr(cx, "keyide.plugins.manage.delete_secret"),
                |state, app| {
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    let id = state.secret_plugin_id.read(app).value().trim().to_string();
                    let key = state.secret_key.read(app).value().trim().to_string();
                    match application.canonical_plugins().delete_plugin_secret(
                        &application,
                        &id,
                        &key,
                    ) {
                        Ok(true) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.secret_deleted").to_string(),
                            );
                        }
                        Ok(false) => {
                            state.manage_message = Some(
                                super::tr(app, "keyide.plugins.manage.secret_missing").to_string(),
                            );
                        }
                        Err(error) => state.manage_message = Some(error),
                    }
                },
                cx,
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.text)
                    .child(super::tr(cx, "keyide.plugins.manage.legacy_title")),
            )
            .child(div().text_size(px(11.)).text_color(s.text_muted).child(
                super::tr(cx, "keyide.plugins.manage.legacy_deprecation").replace(
                    "{0}",
                    keyide_platform::extension_host::LEGACY_EXTENSION_HOST_DEPRECATION_DATE,
                ),
            ))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(s.text_muted)
                    .child(super::tr(cx, "keyide.plugins.manage.legacy_dynamic")),
            )
            .when(legacy_rows.is_empty(), |panel| {
                panel.child(paragraph(
                    s,
                    &super::tr(cx, "keyide.plugins.manage.legacy_none"),
                ))
            })
            .children(legacy_rows)
            .when_some(busy_label, |panel, label| {
                panel.child(
                    div()
                        .id("settings-plugins-manage-busy")
                        .test_support()
                        .text_size(px(11.))
                        .text_color(s.text)
                        .child(label),
                )
            })
            .when_some(self.manage_message.as_deref(), |panel, message| {
                panel.child(
                    div()
                        .id("settings-plugins-manage-message")
                        .test_support()
                        .text_size(px(11.))
                        .text_color(s.text_muted)
                        .child(message.to_string()),
                )
            })
            .when(
                self.manage_message.is_none() && !cached_errors.is_empty(),
                |panel| {
                    panel.child(
                        div()
                            .id("settings-plugins-manage-errors")
                            .test_support()
                            .text_size(px(11.))
                            .text_color(s.text_muted)
                            .child(cached_errors.join("; ")),
                    )
                },
            )
            .into_any_element()
    }

    fn start_repository_check(&mut self, source: String, cx: &mut Context<Self>) {
        let Some(application) = self.application.clone() else {
            self.manage_message = Some("没有应用内核，无法检查仓库".to_string());
            return;
        };
        let manager = application.canonical_plugins();
        let client = manager.repository_client();
        let installed: Vec<(String, String)> = manager
            .summaries(&application)
            .into_iter()
            .map(|summary| (summary.manifest.id, summary.manifest.version.to_string()))
            .collect();
        let (sender, receiver) = mpsc::channel();
        let thread_source = source.clone();
        let spawned = std::thread::Builder::new()
            .name("keyide-plugin-repo-check".to_string())
            .spawn(move || {
                let result = client.check_updates(&thread_source, &installed);
                let _ = sender.send(RepositoryTaskMessage::Updates {
                    source: thread_source,
                    result,
                });
            });
        if spawned.is_err() {
            self.manage_message =
                Some(super::tr(cx, "keyide.plugins.manage.task_spawn_failed").to_string());
            return;
        }
        self.repository_task = Some(RepositoryTaskState {
            kind: RepositoryTaskKind::Checking,
            receiver,
        });
        self.manage_message = None;
        self.spawn_repository_poll(cx);
    }

    fn start_repository_catalog(&mut self, source: String, cx: &mut Context<Self>) {
        let Some(application) = self.application.clone() else {
            self.manage_message = Some("没有应用内核，无法浏览仓库".to_string());
            return;
        };
        let client = application.canonical_plugins().repository_client();
        let (sender, receiver) = mpsc::channel();
        let thread_source = source.clone();
        let spawned = std::thread::Builder::new()
            .name("keyide-plugin-repo-catalog".to_string())
            .spawn(move || {
                let result = client.list_packages(&thread_source);
                let _ = sender.send(RepositoryTaskMessage::Catalog {
                    source: thread_source,
                    result,
                });
            });
        if spawned.is_err() {
            self.manage_message =
                Some(super::tr(cx, "keyide.plugins.manage.task_spawn_failed").to_string());
            return;
        }
        self.repository_task = Some(RepositoryTaskState {
            kind: RepositoryTaskKind::Catalog,
            receiver,
        });
        self.manage_message = None;
        self.spawn_repository_poll(cx);
    }

    fn start_repository_package(
        &mut self,
        source: String,
        plugin_id: String,
        cx: &mut Context<Self>,
    ) {
        if source.is_empty() {
            self.manage_message =
                Some(super::tr(cx, "keyide.plugins.manage.repository_required").to_string());
            return;
        }
        let Some(application) = self.application.clone() else {
            return;
        };
        let client = application.canonical_plugins().repository_client();
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("keyide-plugin-repo-fetch".to_string())
            .spawn(move || {
                let result = client.fetch_package(&source, &plugin_id);
                let _ = sender.send(RepositoryTaskMessage::Package {
                    result: Box::new(result),
                });
            });
        if spawned.is_err() {
            self.manage_message =
                Some(super::tr(cx, "keyide.plugins.manage.task_spawn_failed").to_string());
            return;
        }
        self.repository_task = Some(RepositoryTaskState {
            kind: RepositoryTaskKind::Preparing,
            receiver,
        });
        self.manage_message = None;
        self.spawn_repository_poll(cx);
    }

    fn start_repository_watch(&mut self, cx: &mut Context<Self>) {
        if self.repository_watch_task.is_some() {
            return;
        }
        let Some(application) = self.application.clone() else {
            return;
        };
        self.repository_watch_seen = application
            .canonical_plugins()
            .repository_updates_revision();
        self.repository_watch_task = Some(cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let alive = weak
                    .update(cx, |state, cx| {
                        let Some(application) = state.application.clone() else {
                            return;
                        };
                        let revision = application
                            .canonical_plugins()
                            .repository_updates_revision();
                        if revision == state.repository_watch_seen {
                            return;
                        }
                        state.repository_watch_seen = revision;
                        if state.repository_task.is_some() {
                            return;
                        }
                        state.repository_updates =
                            application.canonical_plugins().cached_repository_updates();
                        state.repository_checked = true;
                        let errors = application
                            .canonical_plugins()
                            .cached_repository_update_errors();
                        state.manage_message = (state.repository_updates.is_empty()
                            && !errors.is_empty())
                        .then(|| errors.join("; "));
                        cx.notify();
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        }));
    }

    fn spawn_repository_poll(&mut self, cx: &mut Context<Self>) {
        self.repository_poll_task = Some(cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let done = weak
                    .update(cx, |state, cx| state.poll_repository_task(cx))
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        }));
    }

    fn poll_repository_task(&mut self, cx: &mut Context<Self>) -> bool {
        let message = match self.repository_task.as_ref() {
            Some(task) => match task.receiver.try_recv() {
                Ok(message) => Some(Ok(message)),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(())),
            },
            None => return true,
        };
        match message {
            Some(Ok(message)) => {
                self.repository_task = None;
                self.handle_repository_message(message, cx);
                cx.notify();
                true
            }
            Some(Err(())) => {
                self.repository_task = None;
                self.manage_message =
                    Some(super::tr(cx, "keyide.plugins.manage.task_failed").to_string());
                cx.notify();
                true
            }
            None => false,
        }
    }

    fn handle_repository_message(
        &mut self,
        message: RepositoryTaskMessage,
        cx: &mut Context<Self>,
    ) {
        match message {
            RepositoryTaskMessage::Updates { source, result } => {
                self.repository_checked = true;
                match result {
                    Ok(updates) => {
                        if let Some(application) = self.application.clone() {
                            let _ = application.canonical_plugins().add_repository(&source);
                        }
                        let empty = updates.is_empty();
                        self.repository_updates = updates;
                        self.manage_message = empty
                            .then(|| super::tr(cx, "keyide.plugins.manage.no_updates").to_string());
                    }
                    Err(error) => {
                        self.repository_updates.clear();
                        self.manage_message = Some(error);
                    }
                }
            }
            RepositoryTaskMessage::Catalog { source, result } => match result {
                Ok(packages) => {
                    let empty = packages.is_empty();
                    self.repository_packages = packages;
                    self.repository_catalog_source = Some(source);
                    self.manage_message = Some(if empty {
                        super::tr(cx, "keyide.plugins.manage.catalog_empty").to_string()
                    } else {
                        super::tr(cx, "keyide.plugins.manage.catalog_title").to_string()
                    });
                }
                Err(error) => {
                    self.repository_packages.clear();
                    self.repository_catalog_source = None;
                    self.manage_message = Some(error);
                }
            },
            RepositoryTaskMessage::Package { result } => match *result {
                Ok(fetched) => {
                    if let Some(application) = self.application.clone() {
                        let plan = application
                            .canonical_plugins()
                            .plan_fetched_package(fetched);
                        self.pending_install = Some(plan);
                        self.install_error = None;
                        self.manage_message = None;
                    }
                }
                Err(error) => self.manage_message = Some(error),
            },
        }
    }
}

fn context_button(
    s: &Settings,
    id: SharedString,
    text: impl Into<SharedString>,
    action: impl Fn(&mut PluginsPage, &mut Context<PluginsPage>) + 'static,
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

fn install_consent_card(
    s: &Settings,
    plan: &InstallPlan,
    error: Option<&str>,
    cx: &mut Context<PluginsPage>,
) -> AnyElement {
    let manifest = &plan.manifest;
    let runtime = match &manifest.runtime {
        keyide_platform::plugin_api::PluginRuntime::Declarative => "declarative",
        keyide_platform::plugin_api::PluginRuntime::Wasm { .. } => "wasm",
        keyide_platform::plugin_api::PluginRuntime::TrustedProcess { .. } => "trusted_process",
        keyide_platform::plugin_api::PluginRuntime::SandboxedProcess { .. } => "sandboxed_process",
    };
    let permissions = if manifest.permissions.is_empty() {
        super::tr(cx, "keyide.plugins.none").to_string()
    } else {
        manifest
            .permissions
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let added = plan
        .added_permissions
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let dependencies = if manifest.dependencies.is_empty() {
        super::tr(cx, "keyide.plugins.none").to_string()
    } else {
        manifest
            .dependencies
            .iter()
            .map(|dependency| {
                let mut text = dependency.id.clone();
                if let Some(min) = &dependency.min_version {
                    text.push_str(&format!(" >= {min}"));
                }
                if let Some(max) = &dependency.max_version {
                    text.push_str(&format!(" <= {max}"));
                }
                if dependency.optional {
                    text.push_str(" (optional)");
                }
                text
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let title = if plan.is_upgrade {
        format!(
            "{} {} -> {}",
            super::tr(cx, "keyide.plugins.install.upgrade"),
            plan.previous_version.as_deref().unwrap_or("?"),
            manifest.version
        )
    } else {
        super::tr(cx, "keyide.plugins.install.title").to_string()
    };
    let mut lines = vec![
        key_value_line(
            s,
            SharedString::from("settings-plugins-consent-id"),
            &super::tr(cx, "keyide.plugins.field.id"),
            &manifest.id,
        ),
        key_value_line(
            s,
            SharedString::from("settings-plugins-consent-version"),
            &super::tr(cx, "keyide.plugins.field.version"),
            &format!("{} · {runtime} · {}", manifest.version, manifest.publisher),
        ),
        key_value_line(
            s,
            SharedString::from("settings-plugins-consent-permissions"),
            &super::tr(cx, "keyide.plugins.field.permissions"),
            &permissions,
        ),
    ];
    if let Some(signature) = &plan.signature {
        let short_hash = signature
            .package_sha256
            .get(..16)
            .unwrap_or(&signature.package_sha256);
        lines.push(key_value_line(
            s,
            SharedString::from("settings-plugins-consent-signature"),
            &super::tr(cx, "keyide.plugins.install.signature"),
            &format!("{} · sha256:{short_hash}…", signature.publisher),
        ));
    }
    if !added.is_empty() && plan.is_upgrade {
        lines.push(key_value_line(
            s,
            SharedString::from("settings-plugins-consent-added"),
            &super::tr(cx, "keyide.plugins.install.added_permissions"),
            &added,
        ));
    }
    if !plan.executables.is_empty() {
        lines.push(key_value_line(
            s,
            SharedString::from("settings-plugins-consent-executables"),
            &super::tr(cx, "keyide.plugins.install.executables"),
            &plan.executables.join("; "),
        ));
    }
    lines.push(key_value_line(
        s,
        SharedString::from("settings-plugins-consent-dependencies"),
        &super::tr(cx, "keyide.plugins.install.dependencies"),
        &dependencies,
    ));
    if plan.is_trusted_process() {
        lines.push(
            div()
                .id("settings-plugins-consent-trusted-warning")
                .aria_label(super::tr(cx, "keyide.plugins.install.trusted_warning"))
                .test_support()
                .text_size(px(12.))
                .text_color(s.text_muted)
                .child(super::tr(cx, "keyide.plugins.install.trusted_warning"))
                .into_any_element(),
        );
    }
    if matches!(
        manifest.runtime,
        keyide_platform::plugin_api::PluginRuntime::SandboxedProcess { .. }
    ) {
        lines.push(
            div()
                .id("settings-plugins-consent-sandboxed-info")
                .aria_label(super::tr(cx, "keyide.plugins.install.sandboxed_info"))
                .test_support()
                .text_size(px(12.))
                .text_color(s.text_muted)
                .child(super::tr(cx, "keyide.plugins.install.sandboxed_info"))
                .into_any_element(),
        );
    }
    if let Some(error) = error {
        lines.push(
            div()
                .id("settings-plugins-consent-error")
                .aria_label(error.to_string())
                .test_support()
                .text_size(px(12.))
                .text_color(s.text)
                .child(error.to_string())
                .into_any_element(),
        );
    }
    lines.push(
        div()
            .flex()
            .flex_row()
            .gap_2()
            .child(host_button(
                s,
                SharedString::from("settings-plugins-install-confirm"),
                super::tr(cx, "keyide.plugins.install.confirm"),
                move |state, app| {
                    let Some(plan) = state.pending_install.take() else {
                        return;
                    };
                    let Some(application) = state.application.clone() else {
                        return;
                    };
                    match application
                        .canonical_plugins()
                        .install_confirmed(&application, &plan)
                    {
                        Ok(summary) => {
                            state.selection = Some(PluginId::interned(&summary.manifest.id).0);
                            state.install_error = None;
                            crate::actions::kernel::refresh_application_actions(app);
                        }
                        Err(error) => {
                            state.install_error = Some(error);
                        }
                    }
                },
                cx,
            ))
            .child(host_button(
                s,
                SharedString::from("settings-plugins-install-cancel"),
                super::tr(cx, "keyide.plugins.install.cancel"),
                |state, _| {
                    state.pending_install = None;
                    state.install_error = None;
                },
                cx,
            ))
            .into_any_element(),
    );
    let description =
        (!manifest.description.trim().is_empty()).then_some(manifest.description.as_str());
    div()
        .id("settings-plugins-consent")
        .test_support()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(s.text)
                .child(title),
        )
        .when_some(description, |card, text| card.child(paragraph(s, text)))
        .children(lines)
        .into_any_element()
}

fn canonical_plugin_card(
    s: &Settings,
    summary: &CanonicalPluginSummary,
    application: &Application,
    user_disabled: bool,
    saved_disabled: bool,
    cx: &mut Context<PluginsPage>,
) -> AnyElement {
    let id = summary.manifest.id.clone();
    let id_static = PluginId::interned(&id).0;
    let meta = format!(
        "{} · {} · {}",
        summary.manifest.version,
        summary.runtime_kind(),
        summary.manifest.publisher
    );
    let permissions = if summary.manifest.permissions.is_empty() {
        super::tr(cx, "keyide.plugins.none").to_string()
    } else {
        summary
            .manifest
            .permissions
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let logs: Vec<String> = summary
        .logs
        .iter()
        .map(|entry| format!("[{}] {}", entry.level, entry.message))
        .collect();
    let mut lines: Vec<AnyElement> = vec![
        {
            let status_key = match summary.status {
                CanonicalPluginStatus::Inactive => "keyide.plugins.host.inactive",
                CanonicalPluginStatus::Active => "keyide.plugins.host.running",
                CanonicalPluginStatus::Stopped => "keyide.plugins.host.stopped",
                CanonicalPluginStatus::Failed => "keyide.plugins.host.failed",
            };
            let status_label = super::tr(cx, status_key);
            key_value_line(
                s,
                SharedString::from(format!("settings-plugin-status-{id}")),
                &super::tr(cx, "keyide.plugins.field.status"),
                &status_label,
            )
        },
        key_value_line(
            s,
            SharedString::from(format!("settings-plugin-meta-{id}")),
            &super::tr(cx, "keyide.plugins.field.version"),
            &meta,
        ),
        key_value_line(
            s,
            SharedString::from(format!("settings-plugin-permissions-{id}")),
            &super::tr(cx, "keyide.plugins.field.permissions"),
            &permissions,
        ),
        key_value_line(
            s,
            SharedString::from(format!("settings-plugin-paths-{id}")),
            &super::tr(cx, "keyide.plugins.field.storage"),
            &format!(
                "data={} · cache={}",
                summary.data_dir.display(),
                summary.cache_dir.display()
            ),
        ),
    ];
    if matches!(
        summary.manifest.runtime,
        keyide_platform::plugin_api::PluginRuntime::TrustedProcess { .. }
    ) {
        lines.push(
            div()
                .id(SharedString::from(format!(
                    "settings-plugin-trusted-warning-{id}"
                )))
                .aria_label(super::tr(cx, "keyide.plugins.install.trusted_warning"))
                .test_support()
                .text_size(px(12.))
                .text_color(s.text_muted)
                .child(super::tr(cx, "keyide.plugins.install.trusted_warning"))
                .into_any_element(),
        );
    }
    if matches!(
        summary.manifest.runtime,
        keyide_platform::plugin_api::PluginRuntime::SandboxedProcess { .. }
    ) {
        lines.push(
            div()
                .id(SharedString::from(format!(
                    "settings-plugin-sandboxed-info-{id}"
                )))
                .aria_label(super::tr(cx, "keyide.plugins.install.sandboxed_info"))
                .test_support()
                .text_size(px(12.))
                .text_color(s.text_muted)
                .child(super::tr(cx, "keyide.plugins.install.sandboxed_info"))
                .into_any_element(),
        );
    }
    if let Some(error) = &summary.last_error {
        lines.push(
            div()
                .id(SharedString::from(format!("settings-plugin-error-{id}")))
                .aria_label(error.clone())
                .test_support()
                .text_size(px(12.))
                .text_color(s.text_muted)
                .child(error.clone())
                .into_any_element(),
        );
    }
    let persisted_logs = application.canonical_plugins().read_plugin_logs(&id, 8);
    if !persisted_logs.is_empty() {
        lines.push(
            div()
                .id(SharedString::from(format!(
                    "settings-plugin-persisted-logs-{id}"
                )))
                .aria_label(persisted_logs.join("\n"))
                .test_support()
                .flex()
                .flex_col()
                .gap_1()
                .text_size(px(11.))
                .text_color(s.text_muted)
                .children(persisted_logs.into_iter().map(|line| div().child(line)))
                .into_any_element(),
        );
    }
    if !logs.is_empty() {
        lines.push(
            div()
                .id(SharedString::from(format!("settings-plugin-logs-{id}")))
                .aria_label(logs.join("\n"))
                .test_support()
                .flex()
                .flex_col()
                .gap_1()
                .text_size(px(11.))
                .text_color(s.text_muted)
                .children(logs.into_iter().map(|line| div().child(line)))
                .into_any_element(),
        );
    }
    let mut actions: Vec<AnyElement> = Vec::new();
    actions.push(host_button(
        s,
        SharedString::from(format!("settings-plugin-toggle-{id}")),
        if user_disabled {
            super::tr(cx, "keyide.plugins.action.enable")
        } else {
            super::tr(cx, "keyide.plugins.action.disable")
        },
        move |state, _| state.toggle_plugin(id_static, user_disabled, !saved_disabled),
        cx,
    ));
    if summary.busy {
        let cancel_id = id.clone();
        actions.push(host_button(
            s,
            SharedString::from(format!("settings-plugin-cancel-{id}")),
            super::tr(cx, "keyide.plugins.action.cancel"),
            move |state, app| {
                if let Some(application) = state.application.clone() {
                    application.canonical_plugins().cancel_command(&cancel_id);
                }
                crate::actions::kernel::refresh_application_actions(app);
            },
            cx,
        ));
    }
    if !user_disabled {
        let restart_id = id.clone();
        actions.push(host_button(
            s,
            SharedString::from(format!("settings-plugin-restart-{id}")),
            super::tr(cx, "keyide.plugins.action.restart"),
            move |state, app| {
                let Some(application) = state.application.clone() else {
                    return;
                };
                if let Err(error) = application
                    .canonical_plugins()
                    .restart_plugin(&application, &restart_id)
                {
                    state.install_error = Some(error);
                }
                crate::actions::kernel::refresh_application_actions(app);
            },
            cx,
        ));
        let stop_id = id.clone();
        actions.push(host_button(
            s,
            SharedString::from(format!("settings-plugin-stop-{id}")),
            super::tr(cx, "keyide.plugins.action.stop"),
            move |state, app| {
                if let Some(application) = state.application.clone() {
                    application
                        .canonical_plugins()
                        .stop_plugin(&application, &stop_id);
                }
                crate::actions::kernel::refresh_application_actions(app);
            },
            cx,
        ));
    }
    let clear_id = id.clone();
    actions.push(host_button(
        s,
        SharedString::from(format!("settings-plugin-clear-data-{id}")),
        super::tr(cx, "keyide.plugins.action.clear_data"),
        move |state, app| {
            let Some(application) = state.application.clone() else {
                return;
            };
            match application.canonical_plugins().clear_plugin_data(&clear_id) {
                Ok(()) => {
                    state.install_error =
                        Some(super::tr(app, "keyide.plugins.action.data_cleared").to_string());
                }
                Err(error) => state.install_error = Some(error),
            }
        },
        cx,
    ));
    let logs_id = id.clone();
    actions.push(host_button(
        s,
        SharedString::from(format!("settings-plugin-export-logs-{id}")),
        super::tr(cx, "keyide.plugins.action.export_logs"),
        move |state, app| {
            let Some(application) = state.application.clone() else {
                return;
            };
            match application.canonical_plugins().export_plugin_logs(&logs_id) {
                Ok(path) => {
                    state.install_error = Some(
                        super::tr(app, "keyide.plugins.action.logs_exported")
                            .replace("{0}", &path.display().to_string()),
                    );
                }
                Err(error) => state.install_error = Some(error),
            }
        },
        cx,
    ));
    let uninstall_id = id.clone();
    actions.push(host_button(
        s,
        SharedString::from(format!("settings-plugin-uninstall-{id}")),
        super::tr(cx, "keyide.plugins.action.uninstall"),
        move |state, app| {
            let Some(application) = state.application.clone() else {
                return;
            };
            match application
                .canonical_plugins()
                .uninstall(&application, &uninstall_id)
            {
                Ok(()) => {
                    state.selection = None;
                    state.install_error = None;
                    crate::actions::kernel::refresh_application_actions(app);
                }
                Err(error) => {
                    state.install_error = Some(error);
                }
            }
        },
        cx,
    ));
    lines.push(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().flex().flex_row().gap_2().children(actions))
            .into_any_element(),
    );
    let description = (!summary.manifest.description.trim().is_empty())
        .then_some(summary.manifest.description.as_str());
    plugin_details(s, &summary.manifest.name, description, lines)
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
    lines.push(
        div()
            .id(SharedString::from(format!(
                "settings-plugin-legacy-warning-{}",
                descriptor.id
            )))
            .test_support()
            .text_size(px(12.))
            .text_color(s.text_muted)
            .child(
                super::tr(cx, "keyide.plugins.manage.legacy_deprecation").replace(
                    "{0}",
                    keyide_platform::extension_host::LEGACY_EXTENSION_HOST_DEPRECATION_DATE,
                ),
            )
            .into_any_element(),
    );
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

impl SettingsPagesHost {
    pub fn plugins_install_input(&self, cx: &App) -> Entity<InputState> {
        self.owned_page_state::<PluginsPage>(cx)
            .install_path
            .clone()
    }
}

impl SettingsPagesHost {
    pub fn plugins_publisher_name_input(&self, cx: &App) -> Entity<InputState> {
        self.owned_page_state::<PluginsPage>(cx)
            .publisher_name
            .clone()
    }

    pub fn plugins_publisher_key_input(&self, cx: &App) -> Entity<InputState> {
        self.owned_page_state::<PluginsPage>(cx)
            .publisher_key
            .clone()
    }

    pub fn plugins_repository_input(&self, cx: &App) -> Entity<InputState> {
        self.owned_page_state::<PluginsPage>(cx)
            .repository_path
            .clone()
    }
}
