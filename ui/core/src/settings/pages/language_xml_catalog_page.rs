//! 设置窗口「XML 目录」页（`language.xml.catalog`）。
//!
//! 依据 `.scratch/specs/language-xml-catalog.md` 与本机 IDEA Community OSS
//! `XMLCatalogConfigurable`：页面只有一行「类别属性文件:」标签 + 字段 + 内嵌浏览图标。
//! 真实持久化键为 Application 作用域 `idea.settings.xml-catalog.catalog_properties_file`；
//! `~` 按 IDEA `TextFieldWithBrowseButton` 语义在 Apply/Dirty 比较时展开为主目录路径。
//! keyide 暂无原生文件选择服务，浏览按钮打开应用内路径选择弹层（非死控件，后续可替换为
//! 真实目录浏览器）。

use std::cell::RefCell;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets::{self, DialogButtonSpec};

const PAGE_ID: &str = "language.xml.catalog";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("xml-catalog");
const LABEL: &str = "类别属性文件:";
const DIALOG_TITLE: &str = "XML 目录属性文件";

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX).string("catalog_properties_file", SettingScope::Application, "")
}

fn expand_user_home(text: &str) -> String {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    if home.is_empty() {
        return text.to_string();
    }
    if text == "~" {
        return home;
    }
    if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        return format!("{}/{}", home.trim_end_matches(['/', '\\']), rest);
    }
    text.to_string()
}

struct InnerState {
    baseline: String,
    dialog_open: bool,
    settings: Option<SettingsService>,
}

impl InnerState {
    fn load_baseline(&mut self) {
        let loaded = keys().load_all(self.settings.as_ref());
        self.baseline = loaded
            .get("catalog_properties_file")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
    }
}

pub(super) struct XmlCatalogPageModule {
    state: Rc<RefCell<InnerState>>,
    input: Entity<InputState>,
    dialog_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: PageInitContext,
) -> XmlCatalogPageModule {
    let _ = keys().register(init.settings.as_ref());
    let loaded = keys().load_all(init.settings.as_ref());
    let initial = loaded
        .get("catalog_properties_file")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let input = cx.new(|cx| InputState::new(window, cx).default_value(initial.clone()));
    let dialog_input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
    let state = Rc::new(RefCell::new(InnerState {
        baseline: String::new(),
        dialog_open: false,
        settings: init.settings,
    }));
    state.borrow_mut().load_baseline();
    let subscription = {
        let input = input.clone();
        cx.subscribe(&input, move |_host, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
    };
    XmlCatalogPageModule {
        state,
        input,
        dialog_input,
        _subscriptions: vec![subscription],
    }
}

impl XmlCatalogPageModule {
    fn current_text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }
}

impl SettingsPageModule<SettingsPagesHost> for XmlCatalogPageModule {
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
        vec![self.input.clone(), self.dialog_input.clone()]
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, cx: &App) -> bool {
        expand_user_home(&self.current_text(cx)) != self.state.borrow().baseline
    }

    fn build_updates(
        &self,
        _host: &SettingsPagesHost,
        cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        let expanded = expand_user_home(&self.current_text(cx));
        if expanded == self.state.borrow().baseline {
            return Vec::new();
        }
        vec![(
            keys().key_of("catalog_properties_file"),
            SettingScope::Application,
            Value::String(expanded),
        )]
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, cx: &mut Context<SettingsPagesHost>) {
        self.state.borrow_mut().baseline = expand_user_home(&self.current_text(cx));
    }

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.state.borrow_mut().load_baseline();
        let baseline = self.state.borrow().baseline.clone();
        self.input
            .update(cx, |input, cx| input.set_value(baseline, window, cx));
        cx.notify();
    }

    fn render(
        &self,
        _host: &SettingsPagesHost,
        node: &crate::api::settings::ui::tree::TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        let state = Rc::clone(&self.state);
        let weak_open = weak.clone();
        let dialog_input = self.dialog_input.clone();
        let input_for_open = self.input.clone();
        let open_browse = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let text = input_for_open.read(cx).value().to_string();
            dialog_input.update(cx, |input, cx| input.set_value(text, window, cx));
            state.borrow_mut().dialog_open = true;
            let _ = weak_open.update(cx, |_, cx| cx.notify());
        };
        let state = Rc::clone(&self.state);
        let weak_cancel = weak.clone();
        let cancel = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            state.borrow_mut().dialog_open = false;
            let _ = weak_cancel.update(cx, |_, cx| cx.notify());
        };
        let state = Rc::clone(&self.state);
        let weak_ok = weak.clone();
        let dialog_input = self.dialog_input.clone();
        let main_input = self.input.clone();
        let ok = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let value = dialog_input.read(cx).value().to_string();
            main_input.update(cx, |input, cx| input.set_value(value, window, cx));
            state.borrow_mut().dialog_open = false;
            let _ = weak_ok.update(cx, |_, cx| cx.notify());
        };
        let state = Rc::clone(&self.state);
        let weak_backdrop = weak.clone();
        let backdrop = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            state.borrow_mut().dialog_open = false;
            let _ = weak_backdrop.update(cx, |_, cx| cx.notify());
        };

        let field_input = Input::new(&self.input)
            .aria_label("类别属性文件")
            .cleanable(false)
            .focus_bordered(false)
            .w_full()
            .px(px(9.))
            .rounded(px(4.))
            .bg(style.input_bg)
            .border_color(style.input_border)
            .text_color(style.text)
            .text_size(px(13.));
        let field_input = crate::api::kit::Styled::h(field_input, px(28.));
        let field = div()
            .id("settings-xml-catalog-field")
            .test_support()
            .absolute()
            .left(px(130.))
            .top(px(0.))
            .w(px(466.))
            .h(px(28.))
            .child(field_input)
            .child(
                div()
                    .id("settings-xml-catalog-browse")
                    .aria_label("浏览…")
                    .test_support()
                    .absolute()
                    .right(px(8.))
                    .top(px(6.))
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(open_browse)
                    .child(controls::folder_icon(style.scope_icon)),
            );
        let mut page = div()
            .id("settings-xml-catalog-page")
            .aria_label(node.title.clone())
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(540.))
            .child(
                div()
                    .id("settings-xml-catalog-label")
                    .aria_label(LABEL)
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(124.))
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(style.text)
                    .child(LABEL),
            )
            .child(field);
        if self.state.borrow().dialog_open {
            let dialog_input_box = widgets::input_box(
                "settings-xml-catalog-dialog-input",
                &self.dialog_input,
                "XML 目录属性文件",
                16.,
                44.,
                468.,
                28.,
                true,
                style,
            );
            let footer = widgets::dialog_footer(
                500.,
                120.,
                None,
                DialogButtonSpec::new("settings-xml-catalog-dialog-ok", "确定", true, true),
                DialogButtonSpec::new("settings-xml-catalog-dialog-cancel", "取消", true, false),
                style,
                ok,
                cancel,
            );
            let mut children = vec![dialog_input_box];
            children.extend(footer);
            page = page.child(widgets::dialog_shell(
                "settings-xml-catalog-dialog-layer",
                "settings-xml-catalog-dialog",
                596.,
                540.,
                48.,
                96.,
                500.,
                120.,
                Some(DIALOG_TITLE),
                style,
                backdrop,
                children,
            ));
        }
        page.into_any_element()
    }

    fn debug_input(&self, _host: &SettingsPagesHost, field: &str) -> Option<Entity<InputState>> {
        match field {
            "path" | "catalog_properties_file" | "catalog" | "input" => Some(self.input.clone()),
            "dialog" | "dialog_input" => Some(self.dialog_input.clone()),
            _ => None,
        }
    }

    fn debug_value(&self, _host: &SettingsPagesHost, field: &str) -> Option<String> {
        if field == "baseline" {
            Some(self.state.borrow().baseline.clone())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_expansion_matches_idea_path_semantics() {
        let old_home = std::env::var("HOME").ok();
        let old_profile = std::env::var("USERPROFILE").ok();
        unsafe {
            std::env::set_var("HOME", "/tmp/home");
        }
        assert_eq!(expand_user_home("~"), "/tmp/home");
        assert_eq!(expand_user_home("~/a"), "/tmp/home/a");
        assert_eq!(expand_user_home("~\\a"), "/tmp/home/a");
        assert_eq!(expand_user_home("~foo"), "~foo");
        assert_eq!(expand_user_home(""), "");
        match old_home {
            Some(value) => unsafe { std::env::set_var("HOME", value) },
            None => unsafe { std::env::remove_var("HOME") },
        }
        match old_profile {
            Some(value) => unsafe { std::env::set_var("USERPROFILE", value) },
            None => unsafe { std::env::remove_var("USERPROFILE") },
        }
    }
}
