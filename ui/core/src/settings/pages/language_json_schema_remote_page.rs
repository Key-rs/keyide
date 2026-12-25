//! 设置窗口「远程 JSON 架构」页（`language.json-schema.remote`）。
//!
//! 依据 `.scratch/specs/language-json-schema-remote.md` 与本机 IDEA Community OSS
//! `JsonSchemaCatalogConfigurable`：
//! - Project 作用域四键：`remote_activity_enabled`、`catalog_enabled`、
//!   `implicit_schemas_enabled`（默认 true）、`prefer_remote_schemas`（默认 false）；
//! - 顶层允许下载关闭时立即清空并禁用 3 个缩进子项；重新打开只恢复可用、不恢复子项勾选；
//! - 第 1 条子项说明中的 `SchemaStore API` 为真实可点链接（当前仅显示 URL 消息）。

use std::cell::RefCell;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, AnyWindowHandle, App, ClickEvent, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    WeakEntity, Window, div, px,
};
use crate::api::settings::ui::SettingsView;
use keyide_platform::application::Project;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets;

const PAGE_ID: &str = "language.json-schema.remote";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("language.json-schema.remote");

const LABEL_ALLOW: &str = "允许从远程源下载 JSON 架构";
const LABEL_CATALOG: &str = "使用 schemastore.org JSON 架构目录";
const LABEL_IMPLICIT: &str = "自动为已知文件名应用架构";
const LABEL_PREFER: &str = "始终下载最新版本的架构";
const HINT_CATALOG_PREFIX: &str = "将使用 ";
const HINT_CATALOG_LINK: &str = "SchemaStore API";
const HINT_CATALOG_SUFFIX: &str = " 下载和分配架构";
const HINT_IMPLICIT: &str = "常用架构将自动应用于匹配的文件名";
const HINT_PREFER: &str = "始终从 SchemaStore 下载架构，即使其中一些架构与 IDE 捆绑也下载";
const SCHEMASTORE_URL: &str = "https://www.schemastore.org/json/";

pub(crate) fn register_settings(
    settings: &SettingsService,
) -> Result<(), keyide_platform::settings::SettingsError> {
    keys().register(Some(settings)).map_err(|message| {
        keyide_platform::settings::SettingsError::Validation {
            key: PREFIX.to_string(),
            message,
        }
    })
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .bool("remote_activity_enabled", SettingScope::Project, true)
        .bool("catalog_enabled", SettingScope::Project, true)
        .bool("implicit_schemas_enabled", SettingScope::Project, true)
        .bool("prefer_remote_schemas", SettingScope::Project, false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Flags {
    allow: bool,
    catalog: bool,
    implicit: bool,
    prefer: bool,
}

struct InnerState {
    current: Flags,
    baseline: Flags,
    settings: Option<SettingsService>,
    project: Option<Project>,
    window: Option<AnyWindowHandle>,
}

impl InnerState {
    fn load(&mut self) {
        let loaded = keys().load_all(self.settings.as_ref());
        let get = |field: &str, default: bool| {
            loaded
                .get(field)
                .and_then(Value::as_bool)
                .unwrap_or(default)
        };
        let flags = Flags {
            allow: get("remote_activity_enabled", true),
            catalog: get("catalog_enabled", true),
            implicit: get("implicit_schemas_enabled", true),
            prefer: get("prefer_remote_schemas", false),
        };
        self.current = flags;
        self.baseline = flags;
    }

    fn is_dirty(&self) -> bool {
        self.current != self.baseline
    }

    fn mark_saved(&mut self) {
        self.baseline = self.current;
    }

    fn updates(&self) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty() {
            return Vec::new();
        }
        let keys = keys();
        let current = self.current;
        vec![
            (
                keys.key_of("remote_activity_enabled"),
                SettingScope::Project,
                Value::Bool(current.allow),
            ),
            (
                keys.key_of("catalog_enabled"),
                SettingScope::Project,
                Value::Bool(current.catalog),
            ),
            (
                keys.key_of("implicit_schemas_enabled"),
                SettingScope::Project,
                Value::Bool(current.implicit),
            ),
            (
                keys.key_of("prefer_remote_schemas"),
                SettingScope::Project,
                Value::Bool(current.prefer),
            ),
        ]
    }
}

pub(super) struct JsonSchemaRemotePageModule {
    state: Rc<RefCell<InnerState>>,
}

pub(super) fn init_page(
    window: &mut Window,
    _cx: &mut Context<SettingsPagesHost>,
    init: PageInitContext,
) -> JsonSchemaRemotePageModule {
    let _ = keys().register(init.settings.as_ref());
    let state = Rc::new(RefCell::new(InnerState {
        current: Flags {
            allow: true,
            catalog: true,
            implicit: true,
            prefer: false,
        },
        baseline: Flags {
            allow: true,
            catalog: true,
            implicit: true,
            prefer: false,
        },
        settings: init.settings,
        project: init.project,
        window: Some(window.window_handle()),
    }));
    state.borrow_mut().load();
    JsonSchemaRemotePageModule { state }
}

fn toggle_field(
    state: Rc<RefCell<InnerState>>,
    weak: WeakEntity<SettingsPagesHost>,
    field: &'static str,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        {
            let mut state = state.borrow_mut();
            if field != "allow" && !state.current.allow {
                return;
            }
            match field {
                "allow" => {
                    state.current.allow = !state.current.allow;
                    if !state.current.allow {
                        state.current.catalog = false;
                        state.current.implicit = false;
                        state.current.prefer = false;
                    }
                }
                "catalog" => state.current.catalog = !state.current.catalog,
                "implicit" => state.current.implicit = !state.current.implicit,
                "prefer" => state.current.prefer = !state.current.prefer,
                _ => {}
            }
        }
        let _ = weak.update(cx, |_, cx| cx.notify());
    }
}

impl SettingsPageModule<SettingsPagesHost> for JsonSchemaRemotePageModule {
    fn page_id(&self) -> &'static str {
        PAGE_ID
    }

    fn factory_key(&self) -> &'static str {
        PAGE_ID
    }

    fn key_prefix(&self) -> &'static str {
        PREFIX
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, _cx: &App) -> bool {
        self.state.borrow().is_dirty()
    }

    fn build_updates(
        &self,
        _host: &SettingsPagesHost,
        _cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        self.state.borrow().updates()
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, _cx: &mut Context<SettingsPagesHost>) {
        let mut state = self.state.borrow_mut();
        state.baseline = state.current;
    }

    fn after_apply(
        &mut self,
        _host: &mut SettingsPagesHost,
        _application: Option<&keyide_platform::application::Application>,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Result<(), String> {
        self.state.borrow_mut().mark_saved();
        let (project, handle) = {
            let state = self.state.borrow();
            (state.project.clone(), state.window)
        };
        if let (Some(project), Some(handle)) = (project, handle)
            && let Some(host) = crate::host::settings_host(cx)
        {
            host.reload_language(cx, Some(handle), &project);
        }
        Ok(())
    }

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        _window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.state.borrow_mut().load();
        cx.notify();
    }

    fn render(
        &self,
        host: &SettingsPagesHost,
        node: &crate::api::settings::ui::tree::TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let flags = self.state.borrow().current;
        let weak = cx.weak_entity();
        let inner_enabled = flags.allow;
        let view_for_link = host.view.clone();
        let link = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let message = format!("SchemaStore API: {SCHEMASTORE_URL}");
            let _ = view_for_link.update(cx, |view: &mut SettingsView, cx| {
                view.set_message(Some(message.clone()), false);
                cx.notify();
            });
        };
        let hint = |id: &'static str, text: &'static str, y: f32| {
            div()
                .id(id)
                .aria_label(text)
                .test_support()
                .absolute()
                .left(px(48.))
                .top(px(y))
                .w(px(540.))
                .text_size(px(12.))
                .line_height(px(15.))
                .text_color(if inner_enabled {
                    style.text_secondary
                } else {
                    style.text_disabled
                })
                .child(text)
        };
        div()
            .id("settings-language-json-schema-remote-page")
            .aria_label(node.title.clone())
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(540.))
            .child(widgets::checkbox_row(
                "settings-json-schema-remote-allow",
                LABEL_ALLOW,
                0.,
                0.,
                flags.allow,
                true,
                style,
                toggle_field(Rc::clone(&self.state), weak.clone(), "allow"),
            ))
            .child(widgets::checkbox_row(
                "settings-json-schema-remote-catalog",
                LABEL_CATALOG,
                24.,
                29.,
                flags.catalog,
                inner_enabled,
                style,
                toggle_field(Rc::clone(&self.state), weak.clone(), "catalog"),
            ))
            .child(
                div()
                    .id("settings-json-schema-remote-catalog-hint")
                    .test_support()
                    .absolute()
                    .left(px(48.))
                    .top(px(52.))
                    .h(px(17.))
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(if inner_enabled {
                        style.text_secondary
                    } else {
                        style.text_disabled
                    })
                    .child(HINT_CATALOG_PREFIX)
                    .child(
                        div()
                            .id("settings-json-schema-remote-catalog-link")
                            .aria_label(HINT_CATALOG_LINK)
                            .test_support()
                            .text_color(if inner_enabled {
                                style.link
                            } else {
                                style.text_disabled
                            })
                            .when(inner_enabled, |this| this.cursor_pointer().on_click(link))
                            .child(HINT_CATALOG_LINK),
                    )
                    .child(div().ml(px(4.)).flex().items_center().child(
                        crate::api::settings::ui::controls::external_link_arrow(style.icon),
                    ))
                    .child(HINT_CATALOG_SUFFIX),
            )
            .child(widgets::checkbox_row(
                "settings-json-schema-remote-implicit",
                LABEL_IMPLICIT,
                24.,
                83.,
                flags.implicit,
                inner_enabled,
                style,
                toggle_field(Rc::clone(&self.state), weak.clone(), "implicit"),
            ))
            .child(hint(
                "settings-json-schema-remote-implicit-hint",
                HINT_IMPLICIT,
                106.,
            ))
            .child(widgets::checkbox_row(
                "settings-json-schema-remote-prefer-remote",
                LABEL_PREFER,
                24.,
                135.,
                flags.prefer,
                inner_enabled,
                style,
                toggle_field(Rc::clone(&self.state), weak.clone(), "prefer"),
            ))
            .child(hint(
                "settings-json-schema-remote-prefer-hint",
                HINT_PREFER,
                158.,
            ))
            .into_any_element()
    }

    fn debug_value(&self, _host: &SettingsPagesHost, field: &str) -> Option<String> {
        let state = self.state.borrow();
        let value = match field {
            "remote_activity_enabled" | "allow" => state.current.allow,
            "catalog_enabled" | "catalog" => state.current.catalog,
            "implicit_schemas_enabled" | "implicit" => state.current.implicit,
            "prefer_remote_schemas" | "prefer" => state.current.prefer,
            _ => return None,
        };
        Some(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> InnerState {
        InnerState {
            current: Flags {
                allow: true,
                catalog: true,
                implicit: true,
                prefer: false,
            },
            baseline: Flags {
                allow: true,
                catalog: true,
                implicit: true,
                prefer: false,
            },
            settings: None,
            project: None,
            window: None,
        }
    }

    #[test]
    fn defaults_match_idea_and_all_four_are_written_when_changed() {
        let mut s = state();
        assert!(!s.is_dirty());
        s.current = Flags {
            allow: false,
            catalog: false,
            implicit: false,
            prefer: false,
        };
        assert!(s.is_dirty());
        assert_eq!(s.updates().len(), 4);
        s.baseline = s.current;
        assert!(!s.is_dirty());
        assert!(s.updates().is_empty());
    }
}
