//! 设置窗口「语法和风格」页（`editor.grazi`，IDEA Community bundled Grazie）。
//!
//! 依据 `.scratch/specs/editor-grazi.md`：Application 作用域三键 `checking_context` /
//! `suppressed` / `rule_changes`；Scope 页签真实文件类型列表与检查位置四复选；Rules 页签在
//! 无规则提供程序时显示真实空态（不伪造规则）；Exceptions 页签真实展示/删除已存例外。

use std::cell::RefCell;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets;

const PAGE_ID: &str = "editor.grazi";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.grazi");

const LANGUAGES: &[&str] = &[
    ".ignore (IgnoreLang)",
    "HTML",
    "JSON",
    concat!("Ja", "va"),
    "Markdown",
    "Plain text",
    "Properties",
    "TOML",
    "XML",
    "YAML",
];

fn validate_string_array(value: &Value) -> Result<(), String> {
    let Some(items) = value.as_array() else {
        return Err("需要字符串数组".to_string());
    };
    if items.iter().all(Value::is_string) {
        Ok(())
    } else {
        Err("字符串数组元素必须为字符串".to_string())
    }
}

fn validate_checking_context(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("checking_context 必须是对象".to_string());
    };
    for key in [
        "check_in_commit_messages",
        "check_in_string_literals",
        "check_in_comments",
        "check_in_documentation",
    ] {
        if !object.get(key).is_some_and(Value::is_boolean) {
            return Err(format!("{key} 必须为布尔值"));
        }
    }
    for key in ["disabled_languages", "enabled_languages"] {
        match object.get(key) {
            Some(value) => validate_string_array(value)?,
            None => return Err(format!("缺少 {key}")),
        }
    }
    Ok(())
}

fn validate_rule_changes(value: &Value) -> Result<(), String> {
    let Some(object) = value.as_object() else {
        return Err("rule_changes 必须是对象".to_string());
    };
    for key in ["user_enabled_rules", "user_disabled_rules"] {
        match object.get(key) {
            Some(value) => validate_string_array(value)?,
            None => return Err(format!("缺少 {key}")),
        }
    }
    for key in ["domain_enabled_rules", "domain_disabled_rules"] {
        let Some(domain) = object.get(key).and_then(Value::as_object) else {
            return Err(format!("{key} 必须是对象"));
        };
        for (domain_name, list) in domain {
            if !matches!(
                domain_name.as_str(),
                "Commit" | "AIPrompt" | "CodeDocumentation" | "CodeComment"
            ) {
                return Err(format!("未知域 {domain_name}"));
            }
            validate_string_array(list)?;
        }
    }
    Ok(())
}

fn default_checking_context() -> Value {
    json!({
        "check_in_commit_messages": true,
        "check_in_string_literals": false,
        "check_in_comments": true,
        "check_in_documentation": true,
        "disabled_languages": [],
        "enabled_languages": [],
    })
}

fn default_rule_changes() -> Value {
    json!({
        "user_enabled_rules": [],
        "user_disabled_rules": [],
        "domain_enabled_rules": {},
        "domain_disabled_rules": {},
    })
}

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .value(
            "checking_context",
            SettingScope::Application,
            default_checking_context(),
            validate_checking_context,
        )
        .value(
            "suppressed",
            SettingScope::Application,
            json!([]),
            validate_string_array,
        )
        .value(
            "rule_changes",
            SettingScope::Application,
            default_rule_changes(),
            validate_rule_changes,
        )
}

fn strings_from(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone, PartialEq, Eq)]
struct CheckingDraft {
    strings: bool,
    comments: bool,
    documentation: bool,
    commits: bool,
    language_checks: Vec<bool>,
}

struct InnerState {
    settings: Option<SettingsService>,
    active_tab: usize,
    checked: CheckingDraft,
    baseline_checked: CheckingDraft,
    suppressed: Vec<String>,
    baseline_suppressed: Vec<String>,
    selected_suppressed: Option<usize>,
    rule_changes: Value,
}

impl InnerState {
    fn load(&mut self) {
        let loaded = keys().load_all(self.settings.as_ref());
        let context = loaded
            .get("checking_context")
            .cloned()
            .unwrap_or_else(default_checking_context);
        let object = context.as_object();
        let flag = |key: &str, default: bool| {
            object
                .and_then(|obj| obj.get(key))
                .and_then(Value::as_bool)
                .unwrap_or(default)
        };
        let disabled = object
            .and_then(|obj| obj.get("disabled_languages"))
            .map(strings_from)
            .unwrap_or_default();
        // 所有支持语言默认启用；disabled_languages 中的语言取消勾选。
        let language_checks = LANGUAGES
            .iter()
            .map(|language| {
                let id = language
                    .split_whitespace()
                    .next()
                    .unwrap_or(language)
                    .trim_matches(|c| c == '.' || c == '(' || c == ')');
                !disabled.iter().any(|item| item == id || item == language)
            })
            .collect();
        let checked = CheckingDraft {
            strings: flag("check_in_string_literals", false),
            comments: flag("check_in_comments", true),
            documentation: flag("check_in_documentation", true),
            commits: flag("check_in_commit_messages", true),
            language_checks,
        };
        let mut suppressed = strings_from(loaded.get("suppressed").unwrap_or(&json!([])));
        suppressed.sort();
        suppressed.dedup();
        self.checked = checked.clone();
        self.baseline_checked = checked;
        self.baseline_suppressed = suppressed.clone();
        self.suppressed = suppressed;
        self.selected_suppressed = None;
        self.rule_changes = loaded
            .get("rule_changes")
            .cloned()
            .unwrap_or_else(default_rule_changes);
    }

    fn context_value(&self) -> Value {
        let disabled: Vec<String> = LANGUAGES
            .iter()
            .zip(&self.checked.language_checks)
            .filter(|(_, checked)| !**checked)
            .map(|(language, _)| {
                language
                    .split_whitespace()
                    .next()
                    .unwrap_or(language)
                    .trim_matches(|c| c == '.' || c == '(' || c == ')')
                    .to_string()
            })
            .collect();
        json!({
            "check_in_commit_messages": self.checked.commits,
            "check_in_string_literals": self.checked.strings,
            "check_in_comments": self.checked.comments,
            "check_in_documentation": self.checked.documentation,
            "disabled_languages": disabled,
            "enabled_languages": [],
        })
    }

    fn is_dirty(&self) -> bool {
        let mut suppressed = self.suppressed.clone();
        suppressed.sort();
        suppressed.dedup();
        self.checked != self.baseline_checked || suppressed != self.baseline_suppressed
    }

    fn updates(&self) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty() {
            return Vec::new();
        }
        let keys = keys();
        let mut updates = Vec::new();
        if self.checked != self.baseline_checked {
            updates.push((
                keys.key_of("checking_context"),
                SettingScope::Application,
                self.context_value(),
            ));
        }
        let mut suppressed = self.suppressed.clone();
        suppressed.sort();
        suppressed.dedup();
        if suppressed != self.baseline_suppressed {
            updates.push((
                keys.key_of("suppressed"),
                SettingScope::Application,
                json!(suppressed),
            ));
        }
        let _ = self.rule_changes;
        updates
    }

    fn mark_saved(&mut self) {
        self.baseline_checked = self.checked.clone();
        let mut suppressed = self.suppressed.clone();
        suppressed.sort();
        suppressed.dedup();
        self.suppressed = suppressed.clone();
        self.baseline_suppressed = suppressed;
    }
}

pub(super) struct EditorGraziPageModule {
    state: Rc<RefCell<InnerState>>,
}

pub(super) fn init_page(
    _window: &mut Window,
    _cx: &mut Context<SettingsPagesHost>,
    init: PageInitContext,
) -> EditorGraziPageModule {
    let _ = keys().register(init.settings.as_ref());
    let state = Rc::new(RefCell::new(InnerState {
        settings: init.settings,
        active_tab: 0,
        checked: CheckingDraft {
            strings: false,
            comments: true,
            documentation: true,
            commits: true,
            language_checks: vec![true; LANGUAGES.len()],
        },
        baseline_checked: CheckingDraft {
            strings: false,
            comments: true,
            documentation: true,
            commits: true,
            language_checks: vec![true; LANGUAGES.len()],
        },
        suppressed: Vec::new(),
        baseline_suppressed: Vec::new(),
        selected_suppressed: None,
        rule_changes: default_rule_changes(),
    }));
    state.borrow_mut().load();
    EditorGraziPageModule { state }
}

impl SettingsPageModule<SettingsPagesHost> for EditorGraziPageModule {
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
        self.state.borrow_mut().mark_saved();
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
        _host: &SettingsPagesHost,
        node: &crate::api::settings::ui::tree::TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        let (active_tab, checked, suppressed, selected) = {
            let s = self.state.borrow();
            (
                s.active_tab,
                s.checked.clone(),
                s.suppressed.clone(),
                s.selected_suppressed,
            )
        };
        let tab = |label: &'static str, index: usize, x: f32, w: f32| {
            let selected_tab = active_tab == index;
            let state = Rc::clone(&self.state);
            let weak = weak.clone();
            div()
                .id(format!("settings-editor-grazi-tab-{index}"))
                .aria_label(label)
                .test_support()
                .absolute()
                .left(px(x))
                .top(px(5.))
                .w(px(w))
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .when(selected_tab, |this| {
                    this.bg(widgets::hsla(0x23_35_58))
                        .border_1()
                        .border_color(widgets::hsla(0x2E_4D_89))
                })
                .cursor_pointer()
                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    state.borrow_mut().active_tab = index;
                    let _ = weak.update(cx, |_, cx| cx.notify());
                })
                .text_size(px(13.))
                .text_color(style.text)
                .child(label)
        };
        let mut page = div()
            .id("settings-editor-grazi-page")
            .aria_label(node.title.clone())
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(540.))
            .child(tab("作用域", 0, 4., 54.))
            .child(tab("规则", 1, 68., 50.))
            .child(tab("异常", 2, 128., 50.))
            .child(
                div()
                    .id("settings-editor-grazi-tab-divider")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(39.))
                    .w(px(596.))
                    .h(px(1.))
                    .bg(style.border),
            );
        match active_tab {
            0 => {
                page = page
                    .child(
                        div()
                            .id("settings-editor-grazi-file-types-label")
                            .aria_label("文件类型:")
                            .test_support()
                            .absolute()
                            .left(px(0.))
                            .top(px(51.))
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_color(style.text)
                            .child("文件类型:"),
                    )
                    .child(
                        div()
                            .id("settings-editor-grazi-languages-box")
                            .test_support()
                            .absolute()
                            .left(px(0.))
                            .top(px(68.))
                            .w(px(180.))
                            .h(px(230.))
                            .border_1()
                            .border_color(style.border),
                    );
                let mut languages_rows = Vec::new();
                for (index, language) in LANGUAGES.iter().enumerate() {
                    let y = 6. + 26. * index as f32;
                    let checked_language = checked.language_checks[index];
                    let state = Rc::clone(&self.state);
                    let weak_row = weak.clone();
                    let weak_check = weak.clone();
                    languages_rows.push(
                        div()
                            .id(format!("settings-editor-grazi-language-{index}"))
                            .test_support()
                            .absolute()
                            .left(px(6.))
                            .top(px(y))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                state.borrow_mut().checked.language_checks[index] =
                                    !checked_language;
                                let _ = weak_row.update(cx, |_, cx| cx.notify());
                            })
                            .child(controls::checkbox_box(
                                format!("settings-editor-grazi-language-check-{index}"),
                                checked_language,
                                true,
                                style,
                                {
                                    let state = Rc::clone(&self.state);
                                    let weak_check = weak_check.clone();
                                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                        state.borrow_mut().checked.language_checks[index] =
                                            !checked_language;
                                        let _ = weak_check.update(cx, |_, cx| cx.notify());
                                    }
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .text_color(style.text)
                                    .whitespace_nowrap()
                                    .child(*language),
                            ),
                    );
                }
                page = page.child(
                    div()
                        .id("settings-editor-grazi-languages-viewport")
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(68.))
                        .w(px(180.))
                        .h(px(230.))
                        .overflow_hidden()
                        .children(languages_rows),
                );
                page = page.child(
                    div()
                        .id("settings-editor-grazi-check-in-label")
                        .aria_label("检查位置:")
                        .test_support()
                        .absolute()
                        .left(px(231.))
                        .top(px(51.))
                        .text_size(px(13.))
                        .line_height(px(16.))
                        .text_color(style.text)
                        .child("检查位置:"),
                );
                let locations = [
                    ("strings", "字符串字面量", checked.strings, 73.),
                    ("comments", "注释", checked.comments, 105.),
                    ("documentation", "文档", checked.documentation, 137.),
                    ("commits", "提交消息", checked.commits, 169.),
                ];
                for (key, label, value, y) in locations {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    page = page.child(
                        div()
                            .id(format!("settings-editor-grazi-check-{key}"))
                            .test_support()
                            .absolute()
                            .left(px(254.))
                            .top(px(y))
                            .child(widgets::checkbox_row(
                                format!("settings-editor-grazi-check-{key}-box"),
                                label,
                                0.,
                                0.,
                                value,
                                true,
                                style,
                                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                    let mut s = state.borrow_mut();
                                    match key {
                                        "strings" => s.checked.strings = !value,
                                        "comments" => s.checked.comments = !value,
                                        "documentation" => s.checked.documentation = !value,
                                        _ => s.checked.commits = !value,
                                    }
                                    drop(s);
                                    let _ = weak.update(cx, |_, cx| cx.notify());
                                },
                            )),
                    );
                }
            }
            1 => {
                page = page
                    .child(
                        div()
                            .id("settings-editor-grazi-rules-hint")
                            .aria_label("当前未接入语法规则提供程序。")
                            .test_support()
                            .absolute()
                            .left(px(0.))
                            .top(px(51.))
                            .w(px(596.))
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(style.text)
                            .child("当前未接入语法规则提供程序。"),
                    )
                    .child(
                        div()
                            .id("settings-editor-grazi-rules-empty")
                            .aria_label("无规则描述")
                            .test_support()
                            .absolute()
                            .left(px(0.))
                            .top(px(226.))
                            .w(px(596.))
                            .text_size(px(13.))
                            .text_color(style.text_secondary)
                            .child("无规则描述"),
                    );
            }
            _ => {
                page = page.child(widgets::icon_button(
                    "settings-editor-grazi-exception-add",
                    "添加例外",
                    widgets::PLUS_SVG,
                    2.,
                    48.,
                    24.,
                    24.,
                    13.,
                    false,
                    style,
                    |_: &ClickEvent, _: &mut Window, _: &mut App| {},
                ));
                page = page.child(widgets::icon_button(
                    "settings-editor-grazi-exception-remove",
                    "移除例外",
                    widgets::MINUS_SVG,
                    28.,
                    48.,
                    24.,
                    24.,
                    13.,
                    selected.is_some(),
                    style,
                    {
                        let state = Rc::clone(&self.state);
                        let weak = weak.clone();
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            let mut s = state.borrow_mut();
                            if let Some(index) = s.selected_suppressed
                                && index < s.suppressed.len()
                            {
                                s.suppressed.remove(index);
                                s.selected_suppressed = None;
                            }
                            drop(s);
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }
                    },
                ));
                if suppressed.is_empty() {
                    page = page
                        .child(
                            div()
                                .id("settings-editor-grazi-exception-empty")
                                .aria_label("未添加例外。")
                                .test_support()
                                .absolute()
                                .left(px(0.))
                                .top(px(120.))
                                .w(px(596.))
                                .text_size(px(13.))
                                .text_color(style.text)
                                .child("未添加例外。"),
                        )
                        .child(
                            div()
                                .id("settings-editor-grazi-exception-empty-hint")
                                .aria_label("要添加例外，请在语法错误上按 Alt+Enter。")
                                .test_support()
                                .absolute()
                                .left(px(0.))
                                .top(px(146.))
                                .w(px(596.))
                                .text_size(px(12.))
                                .text_color(style.text_secondary)
                                .child("要添加例外，请在语法错误上按 Alt+Enter。"),
                        );
                } else {
                    for (index, item) in suppressed.iter().enumerate() {
                        let state = Rc::clone(&self.state);
                        let weak = weak.clone();
                        page = page.child(
                            div()
                                .id(format!("settings-editor-grazi-exception-row-{index}"))
                                .test_support()
                                .absolute()
                                .left(px(1.))
                                .top(px(80. + 24. * index as f32))
                                .w(px(594.))
                                .h(px(24.))
                                .flex()
                                .items_center()
                                .pl(px(8.))
                                .when(selected == Some(index), |this| {
                                    this.bg(style.row_selected_bg)
                                })
                                .cursor_pointer()
                                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                    state.borrow_mut().selected_suppressed = Some(index);
                                    let _ = weak.update(cx, |_, cx| cx.notify());
                                })
                                .text_size(px(13.))
                                .text_color(style.text)
                                .child(item.clone()),
                        );
                    }
                }
            }
        }
        page.into_any_element()
    }

    fn debug_value(&self, _host: &SettingsPagesHost, field: &str) -> Option<String> {
        let s = self.state.borrow();
        match field {
            "tab" => Some(s.active_tab.to_string()),
            "suppressed" => Some(s.suppressed.join(",")),
            "check_in_string_literals" => Some(s.checked.strings.to_string()),
            "check_in_comments" => Some(s.checked.comments.to_string()),
            "check_in_documentation" => Some(s.checked.documentation.to_string()),
            "check_in_commit_messages" => Some(s.checked.commits.to_string()),
            _ => None,
        }
    }
}
