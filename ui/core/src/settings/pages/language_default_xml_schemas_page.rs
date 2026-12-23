//! 设置窗口「默认 XML 架构」页（`language.default-xml-schemas`）。
//!
//! 依据 `.scratch/specs/language-default-xml-schemas.md` 与本机 IDEA Community OSS
//! `DefaultSchemasConfigurable`：
//! - Project 作用域三键：`html_doctype_mode`（html4/html5/other，默认 html5）、
//!   `other_doctype`（任意字符串，默认空）、`xml_schema_version`（1.0/1.1，默认 1.0）；
//! - 控件：默认 HTML 语言级别三选一 + 仅 Other 启用/可见的 doctype 输入框；
//!   XML Schema 版本二选一；无页面说明/按钮/校验错误；
//! - 切换单选不改写其他草稿，Apply 按真实状态写变化键，Reset 从持久化恢复并清空
//!   非 Other 的输入显示（对齐 IDEA reset 对 HTML4/HTML5 `setText("")` 语义）。

use std::cell::RefCell;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::component::input::{InputEvent, InputState};
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, WeakEntity, Window, div, px,
};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets;

const PAGE_ID: &str = "language.default-xml-schemas";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("language.default-xml-schemas");

const TITLE_HTML: &str = "默认 HTML 语言级别:";
const LABEL_HTML4: &str = "HTML 4 (\"http://www.w3.org/TR/html4/loose.dtd\")";
const LABEL_HTML5: &str = "HTML 5";
const LABEL_OTHER: &str = "其他文档类型:";
const TITLE_VERSION: &str = "XML 架构版本:";
const LABEL_XML10: &str = "XML 架构 1.0";
const LABEL_XML11: &str = "XML 架构 1.1";

const MODES: &[&str] = &["html4", "html5", "other"];
const VERSIONS: &[&str] = &["1.0", "1.1"];

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .choice("html_doctype_mode", SettingScope::Project, "html5", MODES)
        .string("other_doctype", SettingScope::Project, "")
        .choice("xml_schema_version", SettingScope::Project, "1.0", VERSIONS)
}

struct InnerState {
    mode: String,
    other: String,
    version: String,
    baseline_mode: String,
    baseline_other: String,
    baseline_version: String,
    settings: Option<SettingsService>,
}

impl InnerState {
    fn load(&mut self) {
        let loaded = keys().load_all(self.settings.as_ref());
        let mode = loaded
            .get("html_doctype_mode")
            .and_then(Value::as_str)
            .unwrap_or("html5")
            .to_string();
        let other = loaded
            .get("other_doctype")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let version = loaded
            .get("xml_schema_version")
            .and_then(Value::as_str)
            .unwrap_or("1.0")
            .to_string();
        self.mode = mode.clone();
        self.other = other.clone();
        self.version = version.clone();
        self.baseline_mode = mode;
        self.baseline_other = other;
        self.baseline_version = version;
    }

    fn is_dirty(&self) -> bool {
        let html_dirty = if self.mode == "other" {
            self.mode != self.baseline_mode || self.other != self.baseline_other
        } else {
            self.mode != self.baseline_mode
        };
        html_dirty || self.version != self.baseline_version
    }

    fn updates(&self) -> Vec<(String, SettingScope, Value)> {
        let keys = keys();
        let mut updates = Vec::new();
        let html_changed = if self.mode == "other" {
            self.mode != self.baseline_mode || self.other != self.baseline_other
        } else {
            self.mode != self.baseline_mode || !self.baseline_other.is_empty()
        };
        if html_changed {
            updates.push((
                keys.key_of("html_doctype_mode"),
                SettingScope::Project,
                json!(self.mode),
            ));
            updates.push((
                keys.key_of("other_doctype"),
                SettingScope::Project,
                json!(if self.mode == "other" {
                    self.other.clone()
                } else {
                    String::new()
                }),
            ));
        }
        if self.version != self.baseline_version {
            updates.push((
                keys.key_of("xml_schema_version"),
                SettingScope::Project,
                json!(self.version),
            ));
        }
        updates
    }

    fn mark_saved(&mut self) {
        self.baseline_mode = self.mode.clone();
        self.baseline_other = if self.mode == "other" {
            self.other.clone()
        } else {
            String::new()
        };
        self.baseline_version = self.version.clone();
    }
}

pub(super) struct DefaultXmlSchemasPageModule {
    state: Rc<RefCell<InnerState>>,
    input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: PageInitContext,
) -> DefaultXmlSchemasPageModule {
    let _ = keys().register(init.settings.as_ref());
    let loaded = keys().load_all(init.settings.as_ref());
    let initial_text = loaded
        .get("other_doctype")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let input = cx.new(|cx| InputState::new(window, cx).default_value(initial_text));
    let state = Rc::new(RefCell::new(InnerState {
        mode: String::new(),
        other: String::new(),
        version: String::new(),
        baseline_mode: String::new(),
        baseline_other: String::new(),
        baseline_version: String::new(),
        settings: init.settings,
    }));
    state.borrow_mut().load();
    let state_for_input = Rc::clone(&state);
    let input_for_change = input.clone();
    let subscription = cx.subscribe(&input, move |_host, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let text = input_for_change.read(cx).value().to_string();
            state_for_input.borrow_mut().other = text;
            cx.notify();
        }
    });
    DefaultXmlSchemasPageModule {
        state,
        input,
        _subscriptions: vec![subscription],
    }
}

impl DefaultXmlSchemasPageModule {
    fn sync_input(&self, cx: &App) {
        let text = self.input.read(cx).value().to_string();
        self.state.borrow_mut().other = text;
    }
}

impl SettingsPageModule<SettingsPagesHost> for DefaultXmlSchemasPageModule {
    fn page_id(&self) -> &'static str {
        PAGE_ID
    }

    fn factory_key(&self) -> &'static str {
        PAGE_ID
    }

    fn key_prefix(&self) -> &'static str {
        PREFIX
    }

    fn input_entities(&self, _host: &SettingsPagesHost, _cx: &App) -> Vec<Entity<InputState>> {
        vec![self.input.clone()]
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, cx: &App) -> bool {
        self.sync_input(cx);
        self.state.borrow().is_dirty()
    }

    fn validate(&self, _host: &SettingsPagesHost, cx: &App) -> Result<(), String> {
        self.sync_input(cx);
        Ok(())
    }

    fn build_updates(
        &self,
        _host: &SettingsPagesHost,
        cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        self.sync_input(cx);
        self.state.borrow().updates()
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, cx: &mut Context<SettingsPagesHost>) {
        self.sync_input(cx);
        self.state.borrow_mut().mark_saved();
    }

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.state.borrow_mut().load();
        let text = self.state.borrow().other.clone();
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    fn render(
        &self,
        _host: &SettingsPagesHost,
        node: &crate::api::settings::ui::tree::TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let (mode, version) = {
            let state = self.state.borrow();
            (state.mode.clone(), state.version.clone())
        };
        let other_enabled = mode == "other";
        let weak = cx.weak_entity();
        fn mode_click(
            state: Rc<RefCell<InnerState>>,
            weak: WeakEntity<SettingsPagesHost>,
            next: &'static str,
        ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                state.borrow_mut().mode = next.to_string();
                let _ = weak.update(cx, |_, cx| cx.notify());
            }
        }
        fn version_click(
            state: Rc<RefCell<InnerState>>,
            weak: WeakEntity<SettingsPagesHost>,
            next: &'static str,
        ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                state.borrow_mut().version = next.to_string();
                let _ = weak.update(cx, |_, cx| cx.notify());
            }
        }
        let title = |id: &'static str, text: &'static str, y: f32| {
            div()
                .id(id)
                .aria_label(text)
                .test_support()
                .absolute()
                .left(px(7.))
                .top(px(y))
                .text_size(px(13.))
                .line_height(px(17.))
                .text_color(style.text)
                .child(text)
        };
        let mut page = div()
            .id("settings-default-xml-schemas-page")
            .aria_label(node.title.clone())
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(540.))
            .child(title(
                "settings-default-xml-schemas-title-html",
                TITLE_HTML,
                1.,
            ))
            .child(widgets::radio_row(
                "settings-default-xml-schemas-html4",
                LABEL_HTML4,
                31.,
                25.,
                mode == "html4",
                true,
                style,
                mode_click(Rc::clone(&self.state), weak.clone(), "html4"),
            ))
            .child(widgets::radio_row(
                "settings-default-xml-schemas-html5",
                LABEL_HTML5,
                31.,
                54.,
                mode == "html5",
                true,
                style,
                mode_click(Rc::clone(&self.state), weak.clone(), "html5"),
            ))
            .child(widgets::radio_row(
                "settings-default-xml-schemas-other",
                LABEL_OTHER,
                31.,
                86.,
                other_enabled,
                true,
                style,
                mode_click(Rc::clone(&self.state), weak.clone(), "other"),
            ));
        if other_enabled {
            page = page.child(widgets::input_box(
                "settings-default-xml-schemas-doctype-input",
                &self.input,
                "其他文档类型",
                148.,
                80.,
                448.,
                28.,
                true,
                style,
            ));
        }
        page.child(title(
            "settings-default-xml-schemas-title-version",
            TITLE_VERSION,
            119.,
        ))
        .child(widgets::radio_row(
            "settings-default-xml-schemas-xml10",
            LABEL_XML10,
            31.,
            143.,
            version == "1.0",
            true,
            style,
            version_click(Rc::clone(&self.state), weak.clone(), "1.0"),
        ))
        .child(widgets::radio_row(
            "settings-default-xml-schemas-xml11",
            LABEL_XML11,
            31.,
            172.,
            version == "1.1",
            true,
            style,
            version_click(Rc::clone(&self.state), weak.clone(), "1.1"),
        ))
        .into_any_element()
    }

    fn debug_value(&self, _host: &SettingsPagesHost, field: &str) -> Option<String> {
        let state = self.state.borrow();
        match field {
            "html_doctype_mode" | "mode" => Some(state.mode.clone()),
            "other_doctype" | "other" => Some(state.other.clone()),
            "xml_schema_version" | "version" => Some(state.version.clone()),
            _ => None,
        }
    }

    fn debug_input(&self, _host: &SettingsPagesHost, field: &str) -> Option<Entity<InputState>> {
        match field {
            "doctype" | "doctype_input" | "other_doctype" | "other" => Some(self.input.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_effective_dirty_match_idea_semantics() {
        let mut state = InnerState {
            mode: "html5".into(),
            other: String::new(),
            version: "1.0".into(),
            baseline_mode: "html5".into(),
            baseline_other: String::new(),
            baseline_version: "1.0".into(),
            settings: None,
        };
        assert!(!state.is_dirty());
        state.mode = "other".into();
        state.other = "http://example.com/custom.dtd".into();
        assert!(state.is_dirty());
        state.mode = "html5".into();
        assert!(
            !state.is_dirty(),
            "HTML5 忽略 Other 草稿，与源码 getDoctype 一致"
        );
        state.version = "1.1".into();
        assert!(state.is_dirty());
        state.version = "1.0".into();
        assert!(!state.is_dirty());
        assert!(state.updates().is_empty());
    }
}
