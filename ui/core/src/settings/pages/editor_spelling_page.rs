//! 设置窗口「拼写」页（`editor.spelling`，IDEA Community bundled Grazie）。
//!
//! 依据 `.scratch/specs/editor-spelling.md`：Project 作用域保存字典/自定义字典/项目词，
//! Application 作用域应用词；自定义字典和接受的单词由拼写检查消费。
//! 文件路径暂用应用内输入弹层，支持 .dic/.txt/无扩展名。

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::component::input::InputState;
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, px,
};
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsError, SettingsService};

use super::SettingsPagesHost;
use super::raw_keys::RawKeySet;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets::{self, DialogButtonSpec};

const PAGE_ID: &str = "editor.spelling";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.spelling");
const LABEL_SINGLE: &str = "使用一个字典保存单词:";
const LABEL_CUSTOM: &str = "自定义字典(纯文本单词列表 , hunspell):";
const LABEL_WORDS: &str = "接受的单词:";
const EMPTY_WORDS: &str = "未添加单词";
const LINK_TEXT: &str = "配置拼写检查…";
const SUFFIX_GRAY: u32 = 0x80_80_80;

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

fn keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .bool("use_single_dictionary", SettingScope::Project, false)
        .choice(
            "dictionary_to_save",
            SettingScope::Project,
            "project",
            &["application", "project"],
        )
        .value(
            "custom_dictionaries",
            SettingScope::Project,
            json!([]),
            validate_string_array,
        )
        .value(
            "project_words",
            SettingScope::Project,
            json!([]),
            validate_string_array,
        )
        .value(
            "application_words",
            SettingScope::Application,
            json!([]),
            validate_string_array,
        )
}

pub(crate) fn register_settings(settings: &SettingsService) -> Result<(), SettingsError> {
    keys()
        .register(Some(settings))
        .map_err(|message| SettingsError::Validation {
            key: PREFIX.to_string(),
            message,
        })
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

fn sorted_unique(mut items: Vec<String>) -> Vec<String> {
    items.sort();
    items.dedup();
    items
}

fn is_dictionary_path(text: &str) -> bool {
    let path = Path::new(text);
    match path.extension().and_then(|ext| ext.to_str()) {
        None => true,
        Some(ext) => ext.eq_ignore_ascii_case("dic") || ext.eq_ignore_ascii_case("txt"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DialogKind {
    Dict,
    Word,
}

struct InnerState {
    settings: Option<SettingsService>,
    use_single: bool,
    dictionary: String,
    baseline_use_single: bool,
    baseline_dictionary: String,
    custom: Vec<String>,
    baseline_custom: Vec<String>,
    words: Vec<String>,
    baseline_project: Vec<String>,
    baseline_application: Vec<String>,
    selected_dict: Option<usize>,
    selected_word: Option<usize>,
    combo_open: bool,
    dialog: Option<DialogKind>,
    dialog_error: Option<String>,
}

impl InnerState {
    fn load(&mut self) {
        let loaded = keys().load_all(self.settings.as_ref());
        let use_single = loaded
            .get("use_single_dictionary")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let dictionary = loaded
            .get("dictionary_to_save")
            .and_then(Value::as_str)
            .unwrap_or("project")
            .to_string();
        let custom = strings_from(loaded.get("custom_dictionaries").unwrap_or(&json!([])));
        let project = sorted_unique(strings_from(
            loaded.get("project_words").unwrap_or(&json!([])),
        ));
        let application = sorted_unique(strings_from(
            loaded.get("application_words").unwrap_or(&json!([])),
        ));
        let words = sorted_unique(project.iter().chain(&application).cloned().collect());
        self.use_single = use_single;
        self.dictionary = dictionary.clone();
        self.baseline_use_single = use_single;
        self.baseline_dictionary = dictionary;
        self.custom = custom.clone();
        self.baseline_custom = custom;
        self.baseline_project = project;
        self.baseline_application = application;
        self.words = words;
        self.selected_dict = None;
        self.selected_word = None;
        self.combo_open = false;
        self.dialog = None;
        self.dialog_error = None;
    }

    fn words_dirty(&self) -> bool {
        let current: std::collections::BTreeSet<&str> =
            self.words.iter().map(String::as_str).collect();
        let baseline: std::collections::BTreeSet<&str> = self
            .baseline_project
            .iter()
            .chain(&self.baseline_application)
            .map(String::as_str)
            .collect();
        current != baseline
    }

    fn is_dirty(&self) -> bool {
        let dict_dirty = self.use_single && self.dictionary != self.baseline_dictionary;
        self.use_single != self.baseline_use_single
            || dict_dirty
            || self.custom != self.baseline_custom
            || self.words_dirty()
    }

    fn word_updates(&self) -> (Vec<String>, Vec<String>) {
        let mut added: Vec<String> = self
            .words
            .iter()
            .filter(|word| {
                !self.baseline_project.contains(word) && !self.baseline_application.contains(word)
            })
            .cloned()
            .collect();
        added.sort();
        let mut project: Vec<String> = self
            .baseline_project
            .iter()
            .filter(|word| self.words.contains(word))
            .cloned()
            .collect();
        project.extend(added);
        let project = sorted_unique(project);
        let application = sorted_unique(
            self.baseline_application
                .iter()
                .filter(|word| self.words.contains(word))
                .cloned()
                .collect(),
        );
        (project, application)
    }

    fn updates(&self) -> Vec<(String, SettingScope, Value)> {
        let keys = keys();
        let mut updates = Vec::new();
        if self.use_single != self.baseline_use_single {
            updates.push((
                keys.key_of("use_single_dictionary"),
                SettingScope::Project,
                Value::Bool(self.use_single),
            ));
        }
        if self.use_single && self.dictionary != self.baseline_dictionary {
            updates.push((
                keys.key_of("dictionary_to_save"),
                SettingScope::Project,
                Value::String(self.dictionary.clone()),
            ));
        }
        if self.custom != self.baseline_custom {
            updates.push((
                keys.key_of("custom_dictionaries"),
                SettingScope::Project,
                json!(self.custom),
            ));
        }
        if self.words_dirty() {
            let (project, application) = self.word_updates();
            if project != self.baseline_project {
                updates.push((
                    keys.key_of("project_words"),
                    SettingScope::Project,
                    json!(project),
                ));
            }
            if application != self.baseline_application {
                updates.push((
                    keys.key_of("application_words"),
                    SettingScope::Application,
                    json!(application),
                ));
            }
        }
        updates
    }

    fn mark_saved(&mut self) {
        self.baseline_use_single = self.use_single;
        if self.use_single {
            self.baseline_dictionary = self.dictionary.clone();
        }
        self.baseline_custom = self.custom.clone();
        let (project, application) = self.word_updates();
        self.baseline_project = project;
        self.baseline_application = application;
    }
}

pub(super) struct EditorSpellingPageModule {
    state: Rc<RefCell<InnerState>>,
    dict_input: Entity<InputState>,
    word_input: Entity<InputState>,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: PageInitContext,
) -> EditorSpellingPageModule {
    let _ = keys().register(init.settings.as_ref());
    let dict_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
    let word_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
    let state = Rc::new(RefCell::new(InnerState {
        settings: init.settings,
        use_single: false,
        dictionary: "project".into(),
        baseline_use_single: false,
        baseline_dictionary: "project".into(),
        custom: Vec::new(),
        baseline_custom: Vec::new(),
        words: Vec::new(),
        baseline_project: Vec::new(),
        baseline_application: Vec::new(),
        selected_dict: None,
        selected_word: None,
        combo_open: false,
        dialog: None,
        dialog_error: None,
    }));
    state.borrow_mut().load();
    EditorSpellingPageModule {
        state,
        dict_input,
        word_input,
    }
}

impl SettingsPageModule<SettingsPagesHost> for EditorSpellingPageModule {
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
        vec![self.dict_input.clone(), self.word_input.clone()]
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
        host: &SettingsPagesHost,
        node: &crate::api::settings::ui::tree::TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        let (
            use_single,
            dictionary,
            custom,
            words,
            selected_dict,
            selected_word,
            combo_open,
            dialog,
            dialog_error,
        ) = {
            let s = self.state.borrow();
            (
                s.use_single,
                s.dictionary.clone(),
                s.custom.clone(),
                s.words.clone(),
                s.selected_dict,
                s.selected_word,
                s.combo_open,
                s.dialog,
                s.dialog_error.clone(),
            )
        };
        let dict_label = if dictionary == "application" {
            "应用程序级"
        } else {
            "项目级"
        };
        let mut page = div()
            .id("settings-editor-spelling-page")
            .aria_label(node.title.clone())
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(540.))
            .child(widgets::checkbox_row(
                "settings-editor-spelling-single",
                LABEL_SINGLE,
                0.,
                6.,
                use_single,
                true,
                style,
                {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        state.borrow_mut().use_single = !use_single;
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ))
            .child(
                div()
                    .id("settings-editor-spelling-save-dictionary")
                    .aria_label(dict_label)
                    .test_support()
                    .absolute()
                    .left(px(256.))
                    .top(px(0.))
                    .w(px(138.))
                    .h(px(28.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if use_single {
                        style.input_border
                    } else {
                        style.menu_border
                    })
                    .when(use_single, |this| this.bg(style.menu_bg).cursor_pointer())
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl(px(8.))
                    .pr(px(9.))
                    .on_click({
                        let state = Rc::clone(&self.state);
                        let weak = weak.clone();
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            let mut s = state.borrow_mut();
                            if s.use_single {
                                s.combo_open = !s.combo_open;
                            }
                            drop(s);
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }
                    })
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(if use_single {
                                style.text
                            } else {
                                style.text_disabled
                            })
                            .child(dict_label),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(if use_single {
                                style.scope_icon
                            } else {
                                style.text_disabled
                            })
                            .child("▾"),
                    ),
            )
            .child(
                div()
                    .id("settings-editor-spelling-custom-label")
                    .aria_label(LABEL_CUSTOM)
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(41.))
                    .text_size(px(13.))
                    .line_height(px(17.))
                    .text_color(style.text)
                    .child(LABEL_CUSTOM),
            )
            .child(
                div()
                    .id("settings-editor-spelling-dictionaries-box")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(63.))
                    .w(px(596.))
                    .h(px(111.))
                    .border_1()
                    .border_color(style.border),
            )
            .child(widgets::icon_button(
                "settings-editor-spelling-dict-add",
                "添加自定义字典",
                widgets::PLUS_SVG,
                2.,
                64.,
                24.,
                24.,
                13.,
                true,
                style,
                {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    let input = self.dict_input.clone();
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                        let mut s = state.borrow_mut();
                        s.dialog = Some(DialogKind::Dict);
                        s.dialog_error = None;
                        drop(s);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ))
            .child(widgets::icon_button(
                "settings-editor-spelling-dict-remove",
                "移除自定义字典",
                widgets::MINUS_SVG,
                28.,
                64.,
                24.,
                24.,
                13.,
                selected_dict.is_some_and(|index| index >= 2),
                style,
                {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let mut s = state.borrow_mut();
                        if let Some(index) = s.selected_dict
                            && index >= 2
                            && index - 2 < s.custom.len()
                        {
                            s.custom.remove(index - 2);
                            s.selected_dict = None;
                        }
                        drop(s);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ))
            .child(widgets::icon_button(
                "settings-editor-spelling-dict-edit",
                "编辑自定义字典",
                widgets::PENCIL_SVG,
                54.,
                64.,
                24.,
                24.,
                13.,
                selected_dict.is_some(),
                style,
                {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    let view = host.view.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let path = {
                            let s = state.borrow();
                            match s.selected_dict {
                                Some(index) if index >= 2 => {
                                    s.custom.get(index - 2).cloned().unwrap_or_default()
                                }
                                Some(0) => "options/spellchecker-dictionary.xml".to_string(),
                                Some(_) => {
                                    concat!(".i", "dea/dictionaries/project.xml").to_string()
                                }
                                None => String::new(),
                            }
                        };
                        let message = format!("在路径 {path} 下找不到字典");
                        let _ = view.update(cx, |view, cx| {
                            view.set_message(Some(message), false);
                            cx.notify();
                        });
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ));
        // dictionary rows
        let mut rows: Vec<(String, bool)> = vec![
            ("应用程序级字典".to_string(), true),
            ("项目级字典".to_string(), true),
        ];
        for path in &custom {
            rows.push((path.clone(), false));
        }
        for (index, (text, built_in)) in rows.iter().enumerate() {
            let row_y = 89. + 21. * index as f32;
            let selected = selected_dict == Some(index);
            let state = Rc::clone(&self.state);
            let weak = weak.clone();
            let mut label_parts = vec![
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(style.text)
                    .child(text.clone())
                    .into_any_element(),
                div()
                    .pl(px(4.))
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(widgets::hsla(SUFFIX_GRAY))
                    .child(if *built_in { "[内置]" } else { "[自定义]" })
                    .into_any_element(),
            ];
            if index == 0 && selected_dict == Some(0) {
                label_parts.truncate(2);
            }
            page = page.child(
                div()
                    .id(format!("settings-editor-spelling-dict-row-{index}"))
                    .test_support()
                    .absolute()
                    .left(px(1.))
                    .top(px(row_y))
                    .w(px(594.))
                    .h(px(21.))
                    .flex()
                    .items_center()
                    .pl(px(4.))
                    .when(selected, |this| this.bg(style.row_selected_bg))
                    .cursor_pointer()
                    .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        state.borrow_mut().selected_dict = Some(index);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    })
                    .children(label_parts),
            );
        }
        page = page
            .child(
                div()
                    .id("settings-editor-spelling-words-label")
                    .aria_label(LABEL_WORDS)
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(187.))
                    .text_size(px(13.))
                    .line_height(px(17.))
                    .text_color(style.text)
                    .child(LABEL_WORDS),
            )
            .child(
                div()
                    .id("settings-editor-spelling-words-box")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(209.))
                    .w(px(596.))
                    .h(px(239.))
                    .border_1()
                    .border_color(style.border),
            )
            .child(widgets::icon_button(
                "settings-editor-spelling-word-add",
                "添加新单词",
                widgets::PLUS_SVG,
                2.,
                210.,
                24.,
                24.,
                13.,
                true,
                style,
                {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    let input = self.word_input.clone();
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                        let mut s = state.borrow_mut();
                        s.dialog = Some(DialogKind::Word);
                        s.dialog_error = None;
                        drop(s);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ))
            .child(widgets::icon_button(
                "settings-editor-spelling-word-remove",
                "移除单词",
                widgets::MINUS_SVG,
                28.,
                210.,
                24.,
                24.,
                13.,
                selected_word.is_some(),
                style,
                {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let mut s = state.borrow_mut();
                        if let Some(index) = s.selected_word
                            && index < s.words.len()
                        {
                            s.words.remove(index);
                            s.selected_word = None;
                        }
                        drop(s);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
            ));
        if words.is_empty() {
            page = page.child(widgets::empty_state_at(
                "settings-editor-spelling-words-empty",
                EMPTY_WORDS,
                0.,
                235.,
                596.,
                212.,
                style,
            ));
        } else {
            for (index, word) in words.iter().enumerate() {
                let y = 235. + 24. * index as f32;
                if y + 24. > 447. {
                    break;
                }
                let state = Rc::clone(&self.state);
                let weak = weak.clone();
                page = page.child(
                    div()
                        .id(format!("settings-editor-spelling-word-row-{index}"))
                        .test_support()
                        .absolute()
                        .left(px(1.))
                        .top(px(y))
                        .w(px(594.))
                        .h(px(24.))
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .when(selected_word == Some(index), |this| {
                            this.bg(style.row_selected_bg)
                        })
                        .cursor_pointer()
                        .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            state.borrow_mut().selected_word = Some(index);
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        })
                        .text_size(px(13.))
                        .text_color(style.text)
                        .child(word.clone()),
                );
            }
        }
        page = page.child(
            div()
                .id("settings-editor-spelling-inspections-link")
                .aria_label(LINK_TEXT)
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(461.))
                .text_size(px(13.))
                .line_height(px(17.))
                .text_color(style.link)
                .hover(|hover| hover.text_color(style.link_hover))
                .cursor_pointer()
                .on_click({
                    let view = host.view.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let _ = view.update(cx, |view, cx| {
                            view.select_page("editor.inspections", true, cx);
                        });
                    }
                })
                .child(LINK_TEXT),
        );
        if combo_open && use_single {
            for (i, (value, label)) in [("application", "应用程序级"), ("project", "项目级")]
                .iter()
                .enumerate()
            {
                let state = Rc::clone(&self.state);
                let weak = weak.clone();
                let value = value.to_string();
                page = page.child(
                    div()
                        .id(format!("settings-editor-spelling-dict-option-{value}"))
                        .aria_label(*label)
                        .test_support()
                        .absolute()
                        .left(px(256.))
                        .top(px(28. + 24. * i as f32))
                        .w(px(138.))
                        .h(px(24.))
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .rounded(px(3.))
                        .bg(style.menu_bg)
                        .border_1()
                        .border_color(style.menu_border)
                        .cursor_pointer()
                        .hover(|hover| hover.bg(style.row_hover_bg))
                        .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            let mut s = state.borrow_mut();
                            s.dictionary = value.clone();
                            s.combo_open = false;
                            drop(s);
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        })
                        .text_size(px(13.))
                        .text_color(style.text)
                        .child(*label),
                );
            }
        }
        if let Some(kind) = dialog {
            let (title, input, field) = match kind {
                DialogKind::Dict => ("添加自定义字典", &self.dict_input, "dict"),
                DialogKind::Word => ("添加新单词", &self.word_input, "word"),
            };
            let input_box = widgets::input_box(
                format!("settings-editor-spelling-dialog-{field}-input"),
                input,
                "输入",
                16.,
                40.,
                388.,
                28.,
                true,
                style,
            );
            let state_ok = Rc::clone(&self.state);
            let state_cancel = Rc::clone(&self.state);
            let weak_ok = weak.clone();
            let weak_cancel = weak.clone();
            let word_input_text = input.clone();
            let dict_input_text = self.dict_input.clone();
            let ok = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let mut s = state_ok.borrow_mut();
                match kind {
                    DialogKind::Dict => {
                        let text = dict_input_text.read(cx).value().to_string();
                        let trimmed = text.trim();
                        if trimmed.is_empty() {
                            s.dialog_error = Some("请输入路径。".to_string());
                        } else if !is_dictionary_path(trimmed) {
                            s.dialog_error = Some(
                                "所选文件类型不受支持。请选择 .dic 或 .txt 文件，或使用不带扩展名的文件。"
                                    .to_string(),
                            );
                        } else if s.custom.iter().any(|item| item == trimmed) {
                            s.dialog_error = Some("该路径已在列表中。".to_string());
                        } else {
                            s.custom.push(trimmed.to_string());
                            s.selected_dict = Some(1 + s.custom.len());
                            s.dialog = None;
                            s.dialog_error = None;
                        }
                    }
                    DialogKind::Word => {
                        let text = word_input_text.read(cx).value().to_string();
                        let trimmed = text.trim();
                        if trimmed.is_empty() {
                            s.dialog_error = Some("输入单词为空。".to_string());
                        } else if s.words.iter().any(|word| word == trimmed) {
                            s.dialog_error = Some(format!("单词 '{trimmed}' 已经在字典中。"));
                        } else {
                            s.words.push(trimmed.to_string());
                            s.selected_word = Some(s.words.len() - 1);
                            s.dialog = None;
                            s.dialog_error = None;
                        }
                    }
                }
                drop(s);
                let _ = weak_ok.update(cx, |_, cx| cx.notify());
            };
            let cancel = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let mut s = state_cancel.borrow_mut();
                s.dialog = None;
                s.dialog_error = None;
                drop(s);
                let _ = weak_cancel.update(cx, |_, cx| cx.notify());
            };
            let footer = widgets::dialog_footer(
                420.,
                140.,
                dialog_error.as_deref(),
                DialogButtonSpec::new("settings-editor-spelling-dialog-ok", "确定", true, true),
                DialogButtonSpec::new(
                    "settings-editor-spelling-dialog-cancel",
                    "取消",
                    true,
                    false,
                ),
                style,
                ok,
                cancel,
            );
            let mut children = vec![input_box];
            children.extend(footer);
            page = page.child(widgets::dialog_shell(
                "settings-editor-spelling-dialog-layer",
                "settings-editor-spelling-dialog",
                596.,
                540.,
                88.,
                160.,
                420.,
                140.,
                Some(title),
                style,
                {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        let mut s = state.borrow_mut();
                        s.dialog = None;
                        s.dialog_error = None;
                        drop(s);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                },
                children,
            ));
        }
        page.into_any_element()
    }

    fn debug_input(&self, _host: &SettingsPagesHost, field: &str) -> Option<Entity<InputState>> {
        match field {
            "word" | "word_input" => Some(self.word_input.clone()),
            "dict" | "dict_input" => Some(self.dict_input.clone()),
            _ => None,
        }
    }

    fn debug_value(&self, _host: &SettingsPagesHost, field: &str) -> Option<String> {
        let s = self.state.borrow();
        match field {
            "use_single" => Some(s.use_single.to_string()),
            "dictionary" => Some(s.dictionary.clone()),
            "words" => Some(s.words.join(",")),
            "custom" => Some(s.custom.join(",")),
            _ => None,
        }
    }
}
