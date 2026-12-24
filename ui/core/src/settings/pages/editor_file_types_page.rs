//! FileTypeConfigurable: recognized types, filename/HashBang patterns, and ignored names.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::api::design::{Settings, icons::current_icon};
use crate::api::host::host_application;
use crate::api::kit::component::Icon;
use crate::api::kit::component::input::{InputEvent, InputState};
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    KeyDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div, px,
};
use gpui_kit::prelude::FluentBuilder as _;
use keyide_platform::file_types::{
    FILE_NAME_ASSOCIATIONS_FIELD as NAMES, FILE_TYPE_SETTINGS_PREFIX as PREFIX,
    FileNameAssociations, FileTypeDescriptor, FileTypeRegistry, is_valid_file_name_pattern,
};
use keyide_platform::serde::{Serialize, de::DeserializeOwned};
use keyide_platform::serde_json::{Value, json, to_value};
use keyide_platform::settings::{SettingScope, SettingsSubscription};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::raw_keys::RawKeySet;
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, widgets};

const PAGE: &str = "editor.file-types";
const HASHBANGS: &str = "hashbang_patterns";
const IGNORED: &str = "ignored_patterns";
const APP: SettingScope = SettingScope::Application;
const WIDTH: f32 = 596.;
const HEIGHT: f32 = 540.;
const TOOLBAR: f32 = 24.;
const TAB_HEIGHT: f32 = 32.;
const LEFT: f32 = 177.;
const RIGHT: f32 = LEFT + 7.;
const ROW: f32 = widgets::ROW_HEIGHT;

// FileTypeManagerImpl.DEFAULT_IGNORED, excluding empty tokens.
const DEFAULT_IGNORED: [&str; 17] = [
    "*.pyc",
    "*.pyo",
    "*.rbc",
    "*.yarb",
    "*~",
    ".DS_Store",
    ".git",
    ".hg",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".svn",
    "CVS",
    "__pycache__",
    "_svn",
    "vssver.scc",
    "vssver2.scc",
];

type Values = BTreeMap<String, Value>;
type Hashbangs = BTreeMap<String, BTreeSet<String>>;
type Rect = (f32, f32, f32, f32);

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Names,
    Hashbangs,
    Ignored,
}

impl List {
    fn suffix(self, suffix: &str) -> String {
        let prefix = match self {
            Self::Names => "name",
            Self::Hashbangs => "hashbang",
            Self::Ignored => "ignore",
        };
        id(&format!("{prefix}-{suffix}"))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Recognized,
    Ignored,
}

#[derive(Clone)]
struct Edit {
    list: List,
    type_id: Option<String>,
    old: Option<String>,
    message: Option<SharedString>,
    confirmation: Option<(String, Vec<(String, String)>)>,
}

struct FileTypesPage {
    registry: Option<Rc<FileTypeRegistry>>,
    keys: RawKeySet,
    register_error: Option<String>,
    saved: Rc<RefCell<Values>>,
    draft: Values,
    tab: Tab,
    selected_type: Option<String>,
    selected_names: Option<String>,
    selected_hashbang: Option<String>,
    selected_ignored: Option<String>,
    editor: Option<Edit>,
    input: Entity<InputState>,
    _input_subscription: Subscription,
    _settings_subscription: Option<SettingsSubscription>,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let registry = init
            .application
            .as_ref()
            .and_then(|app| app.services().get::<FileTypeRegistry>());
        let settings = init
            .application
            .as_ref()
            .map(|app| app.settings_service())
            .or(init.settings.as_ref());
        let keys = RawKeySet::new(PREFIX)
            .value(NAMES, APP, json!({}), FileNameAssociations::validate)
            .value(HASHBANGS, APP, json!({}), validate_hashbangs)
            .value(IGNORED, APP, json!(DEFAULT_IGNORED), validate_ignored);
        let register_error = keys.register(settings).err();
        let mut values = keys.load_all(settings);
        values.insert(IGNORED.to_owned(), normalize_ignored(&values[IGNORED]));
        let saved = Rc::new(RefCell::new(values));
        let settings_subscription = settings.map(|settings| {
            let saved = Rc::clone(&saved);
            let keys = keys.clone();
            settings.subscribe(move |event| {
                if event.scope != APP {
                    return;
                }
                if let Some(spec) = keys.specs().find(|spec| spec.key == event.key) {
                    let value = event
                        .new_value
                        .as_ref()
                        .filter(|value| spec.validate(value).is_ok())
                        .unwrap_or(&spec.default);
                    let value = if spec.field == IGNORED {
                        normalize_ignored(value)
                    } else {
                        value.clone()
                    };
                    saved.borrow_mut().insert(spec.field.clone(), value);
                }
            })
        });
        let input = cx.new(|cx| InputState::new(window, cx));
        let input_subscription = cx.subscribe_in(
            &input,
            window,
            |page: &mut FileTypesPage, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => {
                    if let Some(edit) = page.editor.as_mut() {
                        edit.message = None;
                        edit.confirmation = None;
                        cx.notify();
                    }
                }
                InputEvent::PressEnter { .. } => page.submit(cx),
                _ => {}
            },
        );
        FileTypesPage {
            registry,
            keys,
            register_error,
            saved,
            draft: BTreeMap::new(),
            tab: Tab::Recognized,
            selected_type: None,
            selected_names: None,
            selected_hashbang: None,
            selected_ignored: None,
            editor: None,
            input,
            _input_subscription: input_subscription,
            _settings_subscription: settings_subscription,
        }
    })
}

fn id(suffix: &str) -> String {
    elem_id(PAGE, suffix)
}

fn chinese(cx: &App) -> bool {
    host_application(cx).is_none_or(|app| app.i18n().locale().starts_with("zh"))
}

fn text(cx: &App, key: &str, en: &str, zh: &str) -> SharedString {
    host_application(cx)
        .and_then(|app| {
            app.i18n()
                .text_in_bundle(Some("messages.FileTypesBundle"), key)
        })
        .map_or_else(
            || if chinese(cx) { zh.into() } else { en.into() },
            Into::into,
        )
}

fn validate_ignored(value: &Value) -> Result<(), String> {
    value
        .as_array()
        .filter(|items| {
            items.iter().all(|item| {
                item.as_str().is_some_and(|pattern| {
                    pattern.is_empty() || is_valid_file_name_pattern(pattern)
                })
            })
        })
        .map(|_| ())
        .ok_or_else(|| "无效文件模式".to_owned())
}

fn normalize_ignored(value: &Value) -> Value {
    let names = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|name| !name.is_empty())
        .collect::<BTreeSet<_>>();
    json!(names)
}

fn valid_hashbang(pattern: &str) -> bool {
    !pattern.is_empty()
        && pattern == pattern.trim()
        && !pattern.chars().any(char::is_control)
        && !pattern.starts_with("#!")
}

fn validate_hashbangs(value: &Value) -> Result<(), String> {
    value
        .as_object()
        .filter(|types| {
            types.iter().all(|(id, patterns)| {
                !id.is_empty()
                    && id == id.trim()
                    && id != "unknown"
                    && patterns.as_array().is_some_and(|patterns| {
                        patterns
                            .iter()
                            .all(|item| item.as_str().is_some_and(valid_hashbang))
                    })
            })
        })
        .map(|_| ())
        .ok_or_else(|| "无效 HashBang 模式".to_owned())
}

impl FileTypesPage {
    fn value<T: DeserializeOwned + Default>(&self, field: &str) -> T {
        let saved = self.saved.borrow();
        let value = self.draft.get(field).unwrap_or(&saved[field]);
        T::deserialize(value).unwrap_or_default()
    }

    fn update_value(&mut self, field: &str, value: impl Serialize) {
        let value = to_value(value).expect("file type preferences serialize");
        if self.saved.borrow().get(field) == Some(&value) {
            self.draft.remove(field);
        } else {
            self.draft.insert(field.to_owned(), value);
        }
    }

    fn descriptors(&self) -> Vec<FileTypeDescriptor> {
        let mut types = self
            .registry
            .as_ref()
            .map_or_else(Vec::new, |registry| registry.descriptors());
        types.retain(|descriptor| descriptor.id != "unknown");
        types.sort_by_cached_key(|descriptor| {
            (descriptor.name.to_ascii_lowercase(), descriptor.id.clone())
        });
        types
    }

    fn active_type<'a>(&self, types: &'a [FileTypeDescriptor]) -> Option<&'a str> {
        self.selected_type
            .as_deref()
            .and_then(|id| types.iter().find(|descriptor| descriptor.id == id))
            .or(types.first())
            .map(|descriptor| descriptor.id.as_str())
    }

    fn selected(&self, list: List) -> Option<&str> {
        match list {
            List::Names => self.selected_names.as_deref(),
            List::Hashbangs => self.selected_hashbang.as_deref(),
            List::Ignored => self.selected_ignored.as_deref(),
        }
    }

    fn set_selected(&mut self, list: List, value: Option<String>) {
        *match list {
            List::Names => &mut self.selected_names,
            List::Hashbangs => &mut self.selected_hashbang,
            List::Ignored => &mut self.selected_ignored,
        } = value;
    }

    fn rows(
        &self,
        list: List,
        type_id: Option<&str>,
        types: &[FileTypeDescriptor],
    ) -> BTreeSet<String> {
        match list {
            List::Names => self
                .value::<FileNameAssociations>(NAMES)
                .patterns_by_type(types)
                .remove(type_id.unwrap_or_default())
                .unwrap_or_default(),
            List::Hashbangs => self
                .value::<Hashbangs>(HASHBANGS)
                .remove(type_id.unwrap_or_default())
                .unwrap_or_default(),
            List::Ignored => self.value(IGNORED),
        }
    }

    fn begin(&mut self, list: List, edit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let types = self.descriptors();
        let type_id = self.active_type(&types);
        if list != List::Ignored && type_id.is_none() {
            return;
        }
        let old = if edit {
            let Some(old) = self.selected(list) else {
                return;
            };
            if !self.rows(list, type_id, &types).contains(old) {
                return;
            }
            Some(old.to_owned())
        } else {
            None
        };
        self.input.update(cx, |input, cx| {
            input.set_value(old.as_deref().unwrap_or_default(), window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.editor = Some(Edit {
            list,
            type_id: type_id.map(str::to_owned),
            old,
            message: None,
            confirmation: None,
        });
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.editor = None;
        cx.notify();
    }

    fn remove(&mut self, list: List, cx: &mut Context<Self>) {
        let types = self.descriptors();
        let type_id = self.active_type(&types);
        let Some(value) = self.selected(list) else {
            return;
        };
        let mut rows = self.rows(list, type_id, &types);
        let Some(index) = rows.iter().position(|name| name == value) else {
            return;
        };
        let next = rows
            .iter()
            .nth(index + 1)
            .or_else(|| index.checked_sub(1).and_then(|i| rows.iter().nth(i)))
            .cloned();
        rows.remove(value);
        match list {
            List::Names => {
                let Some(type_id) = type_id else { return };
                let mut associations: FileNameAssociations = self.value(NAMES);
                associations.remove(value.to_owned(), type_id, &types);
                self.update_value(NAMES, associations);
            }
            List::Hashbangs => {
                let Some(type_id) = type_id else { return };
                let mut hashbangs: Hashbangs = self.value(HASHBANGS);
                set_hashbangs(&mut hashbangs, type_id, rows);
                self.update_value(HASHBANGS, hashbangs);
            }
            List::Ignored => self.update_value(IGNORED, rows),
        }
        self.set_selected(list, next);
        cx.notify();
    }

    fn fail(&mut self, message: SharedString, cx: &mut Context<Self>) {
        if let Some(edit) = self.editor.as_mut() {
            edit.message = Some(message);
        }
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.editor.clone() else {
            return;
        };
        let name = self.input.read(cx).value().trim().to_owned();
        let valid = match edit.list {
            List::Names | List::Ignored => is_valid_file_name_pattern(&name),
            List::Hashbangs => valid_hashbang(&name),
        };
        if !valid {
            let message = if edit.list == List::Hashbangs {
                if chinese(cx) {
                    "无效 HashBang 模式"
                } else {
                    "Invalid HashBang pattern"
                }
                .into()
            } else {
                text(
                    cx,
                    "filetype.ignore.error.invalid",
                    "Invalid file pattern",
                    "无效文件模式",
                )
            };
            self.fail(message, cx);
            return;
        }
        let same_matcher = |existing: &str| {
            if edit.list == List::Names {
                existing.eq_ignore_ascii_case(&name)
            } else {
                existing == name
            }
        };
        if edit.old.as_deref().is_some_and(same_matcher) {
            self.cancel(cx);
            return;
        }

        let types = self.descriptors();
        let type_id = edit.type_id.as_deref();
        if edit.list != List::Ignored
            && !types
                .iter()
                .any(|descriptor| Some(descriptor.id.as_str()) == type_id)
        {
            self.fail(
                if chinese(cx) {
                    "文件类型不再可用"
                } else {
                    "This file type is no longer available"
                }
                .into(),
                cx,
            );
            return;
        }
        let mut rows = self.rows(edit.list, type_id, &types);
        if rows.iter().any(|existing| same_matcher(existing)) {
            self.fail(
                text(
                    cx,
                    "filetype.ignore.error.already.exists",
                    "The value already exists",
                    "值已存在",
                ),
                cx,
            );
            return;
        }

        match edit.list {
            List::Names => {
                let Some(type_id) = type_id else { return };
                let mut associations: FileNameAssociations = self.value(NAMES);
                let conflicts: Vec<_> = associations
                    .patterns_by_type(&types)
                    .into_iter()
                    .filter(|(owner, _)| *owner != type_id)
                    .flat_map(|(owner, patterns)| {
                        patterns
                            .into_iter()
                            .filter(move |pattern| same_matcher(pattern))
                            .map(move |pattern| (owner.to_owned(), pattern))
                    })
                    .collect();
                if !self.confirm(&edit, &name, &types, conflicts, cx) {
                    return;
                }
                if let Some(old) = edit.old {
                    associations.remove(old, type_id, &types);
                }
                associations.assign(name.clone(), type_id);
                self.update_value(NAMES, associations);
            }
            List::Hashbangs => {
                let Some(type_id) = type_id else { return };
                let mut hashbangs: Hashbangs = self.value(HASHBANGS);
                let conflicts: Vec<_> = hashbangs
                    .iter()
                    .filter(|(owner, _)| owner.as_str() != type_id)
                    .flat_map(|(owner, patterns)| {
                        patterns
                            .iter()
                            .filter(|pattern| {
                                pattern.contains(&name) || name.contains(pattern.as_str())
                            })
                            .map(move |pattern| (owner.clone(), pattern.clone()))
                    })
                    .collect();
                if !self.confirm(&edit, &name, &types, conflicts.clone(), cx) {
                    return;
                }
                for (owner, pattern) in conflicts {
                    if let Some(patterns) = hashbangs.get_mut(&owner) {
                        patterns.remove(&pattern);
                        if patterns.is_empty() {
                            hashbangs.remove(&owner);
                        }
                    }
                }
                if let Some(old) = edit.old {
                    rows.remove(&old);
                }
                rows.insert(name.clone());
                set_hashbangs(&mut hashbangs, type_id, rows);
                self.update_value(HASHBANGS, hashbangs);
            }
            List::Ignored => {
                if let Some(old) = edit.old {
                    rows.remove(&old);
                }
                rows.insert(name.clone());
                self.update_value(IGNORED, rows);
            }
        }
        self.set_selected(edit.list, Some(name));
        self.cancel(cx);
    }

    fn confirm(
        &mut self,
        edit: &Edit,
        name: &str,
        types: &[FileTypeDescriptor],
        conflicts: Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) -> bool {
        if conflicts.is_empty()
            || edit
                .confirmation
                .as_ref()
                .is_some_and(|(value, pending)| value == name && pending == &conflicts)
        {
            return true;
        }
        let names = conflicts
            .iter()
            .map(|(owner, pattern)| {
                let label = types
                    .iter()
                    .find(|descriptor| descriptor.id == *owner)
                    .map_or(owner.as_str(), |descriptor| descriptor.name.as_str());
                if pattern.eq_ignore_ascii_case(name) {
                    label.to_owned()
                } else {
                    format!("{label} ({pattern})")
                }
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(", ");
        if let Some(edit) = self.editor.as_mut() {
            edit.confirmation = Some((name.to_owned(), conflicts));
            edit.message = Some(
                if chinese(cx) {
                    format!("此模式已由 {names} 注册")
                } else {
                    format!("This pattern is already registered by {names}")
                }
                .into(),
            );
        }
        cx.notify();
        false
    }
}

fn set_hashbangs(hashbangs: &mut Hashbangs, type_id: &str, rows: BTreeSet<String>) {
    if rows.is_empty() {
        hashbangs.remove(type_id);
    } else {
        hashbangs.insert(type_id.to_owned(), rows);
    }
}

impl OwnedPageState for FileTypesPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CONTENT_WIDTH: Option<f32> = Some(WIDTH);

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.editor.iter().map(|_| self.input.clone()).collect()
    }

    fn is_dirty(&self, _cx: &App) -> bool {
        let saved = self.saved.borrow();
        self.draft
            .iter()
            .any(|(field, value)| saved.get(field) != Some(value))
    }

    fn validate(&self, _cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        for (field, value) in &self.draft {
            self.keys
                .spec(field)
                .expect("file type setting")
                .validate(value)?;
        }
        Ok(())
    }

    fn build_updates(&self, _cx: &App) -> Vec<(String, SettingScope, Value)> {
        self.keys.build_updates(&self.draft, &self.saved.borrow())
    }

    fn mark_saved(&mut self, _cx: &App) {
        self.saved.borrow_mut().append(&mut self.draft);
        self.editor = None;
    }

    fn discard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.draft.clear();
        self.cancel(cx);
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let content = match self.tab {
            Tab::Recognized => self.recognized(s, cx),
            Tab::Ignored => self.ignored(s, cx),
        };
        div()
            .id(id("page"))
            .test_support()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .text_size(px(widgets::TEXT_SIZE))
            .line_height(px(widgets::TEXT_LINE_HEIGHT))
            .text_color(s.text)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && page.editor.is_some() {
                    page.cancel(cx);
                    cx.stop_propagation();
                }
            }))
            .child(self.tabs(s, cx))
            .children(content)
            .children(
                self.editor
                    .as_ref()
                    .filter(|edit| edit.list != List::Ignored)
                    .map(|edit| self.dialog(edit, s, cx)),
            )
            .into_any_element()
    }
}

impl FileTypesPage {
    fn tabs(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let tabs = [
            (
                Tab::Recognized,
                "recognized-tab",
                text(
                    cx,
                    "filetype.recognized.group",
                    "Recognized File Types",
                    "识别的文件类型",
                ),
            ),
            (
                Tab::Ignored,
                "ignored-tab",
                text(
                    cx,
                    "filetype.ignore.group",
                    "Ignored Files and Folders",
                    "忽略的文件和文件夹",
                ),
            ),
        ];
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(TAB_HEIGHT))
            .flex()
            .border_b_1()
            .border_color(s.border)
            .children(tabs.into_iter().map(|(tab, suffix, label)| {
                div()
                    .id(id(suffix))
                    .test_support()
                    .aria_label(label.clone())
                    .flex()
                    .items_center()
                    .h_full()
                    .px(px(10.))
                    .cursor_pointer()
                    .when(tab == self.tab, |element| {
                        element.border_b_2().border_color(s.accent)
                    })
                    .when(tab != self.tab, |element| {
                        element.hover(|style| style.bg(s.row_hover_bg))
                    })
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.tab = tab;
                        page.cancel(cx);
                    }))
                    .child(label)
            }))
            .into_any_element()
    }

    fn recognized(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let types = self.descriptors();
        let active = self.active_type(&types);
        let top = TAB_HEIGHT + 8.;
        let names_top = top + 19.;
        let hashbang_top = 366.;
        let right_width = WIDTH - RIGHT;
        let names = self.rows(List::Names, active, &types);
        let hashbangs = self.rows(List::Hashbangs, active, &types);
        let help = if chinese(cx) {
            "这些模式已保存，但不会根据文件内容检测类型。"
        } else {
            "Patterns are saved but aren't used to detect file types from content."
        };
        vec![
            self.types_list(&types, active, (0., top, LEFT, HEIGHT - top), s, cx),
            widgets::group_title(
                id("name-title"),
                text(
                    cx,
                    "filetype.registered.patterns.group",
                    "File name patterns:",
                    "文件名模式:",
                ),
                RIGHT,
                top,
                s,
            ),
            self.pattern_list(
                List::Names,
                active.is_some(),
                names,
                (RIGHT, names_top, right_width, hashbang_top - names_top - 7.),
                s,
                cx,
            ),
            widgets::group_title(
                id("hashbang-title"),
                text(
                    cx,
                    "filetype.hashbang.group",
                    "HashBang patterns:",
                    "HashBang 模式:",
                ),
                RIGHT,
                hashbang_top,
                s,
            ),
            self.pattern_list(
                List::Hashbangs,
                active.is_some(),
                hashbangs,
                (
                    RIGHT,
                    hashbang_top + 19.,
                    right_width,
                    HEIGHT - hashbang_top - 41.,
                ),
                s,
                cx,
            ),
            widgets::secondary_label(
                id("hashbang-help"),
                help,
                RIGHT,
                HEIGHT - 17.,
                right_width,
                15.,
                s,
            ),
        ]
    }

    fn ignored(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let top = TAB_HEIGHT + 8.;
        let help = if chinese(cx) {
            "这些模式已保存，但不会从 IDE 或索引中隐藏文件和文件夹。"
        } else {
            "Patterns are saved but don't hide files and folders from the IDE or index."
        };
        vec![
            self.pattern_list(
                List::Ignored,
                true,
                self.rows(List::Ignored, None, &[]),
                (0., top, WIDTH, HEIGHT - top - 22.),
                s,
                cx,
            ),
            widgets::secondary_label(id("ignore-help"), help, 0., HEIGHT - 17., WIDTH, 15., s),
        ]
    }

    fn types_list(
        &self,
        types: &[FileTypeDescriptor],
        active: Option<&str>,
        (x, y, w, h): Rect,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut counts = BTreeMap::new();
        for descriptor in types {
            *counts.entry(descriptor.name.as_str()).or_insert(0) += 1;
        }
        let rows = types
            .iter()
            .enumerate()
            .map(|(i, descriptor)| {
                let name: SharedString = if counts[descriptor.name.as_str()] > 1 {
                    format!("{} ({})", descriptor.name, descriptor.id).into()
                } else {
                    descriptor.name.clone().into()
                };
                let bytes = descriptor
                    .icon
                    .as_deref()
                    .map(|icon| current_icon(cx, icon));
                let icon = div()
                    .w(px(18.))
                    .h(px(18.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(
                        bytes
                            .filter(|bytes| !bytes.is_empty())
                            .map(|bytes| Icon::default().data(bytes.as_ref()).size(px(16.))),
                    );
                let type_id = descriptor.id.clone();
                widgets::list_row(
                    id(&format!("type-{type_id}")),
                    0.,
                    i as f32 * ROW,
                    w - 2.,
                    ROW,
                    active == Some(type_id.as_str()),
                    true,
                    s,
                    cx.listener({
                        let type_id = type_id.clone();
                        move |page, _, _, cx| {
                            page.selected_type = Some(type_id.clone());
                            page.selected_names = None;
                            page.selected_hashbang = None;
                            cx.notify();
                        }
                    }),
                    vec![
                        div()
                            .pl(px(5.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .min_w_0()
                            .child(icon)
                            .child(row_text(id(&format!("type-label-{type_id}")), name))
                            .into_any_element(),
                    ],
                )
            })
            .collect();
        // Provider file types have no custom type editor or user-owned syntax table.
        let commands = [
            ("type-add", "New File Type", widgets::PLUS_SVG),
            ("type-remove", "Remove File Type", widgets::MINUS_SVG),
            ("type-edit", "Edit File Type", widgets::PENCIL_SVG),
        ];
        let toolbar = widgets::toolbar(
            id("type-toolbar"),
            0.,
            0.,
            w - 2.,
            TOOLBAR,
            s,
            commands
                .into_iter()
                .enumerate()
                .map(|(index, (suffix, label, svg))| {
                    widgets::icon_button(
                        id(suffix),
                        label,
                        svg,
                        index as f32 * TOOLBAR,
                        0.,
                        TOOLBAR,
                        TOOLBAR,
                        14.,
                        false,
                        s,
                        |_, _, _| {},
                    )
                })
                .collect(),
        );
        widgets::table_box(
            id("types"),
            x,
            y,
            w,
            h,
            s,
            vec![
                toolbar,
                scroll_rows(id("type-scroll"), TOOLBAR, types.len(), rows),
            ],
        )
    }

    fn pattern_list(
        &self,
        list: List,
        has_target: bool,
        items: BTreeSet<String>,
        (x, y, w, h): Rect,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inline = self
            .editor
            .as_ref()
            .filter(|edit| edit.list == List::Ignored && list == List::Ignored);
        let selected = self.selected(list);
        let can_edit =
            inline.is_none() && selected.is_some_and(|selected| items.contains(selected));
        let actions = vec![
            widgets::icon_button(
                list.suffix("add"),
                "Add Pattern",
                widgets::PLUS_SVG,
                0.,
                0.,
                TOOLBAR,
                TOOLBAR,
                14.,
                has_target && inline.is_none(),
                s,
                cx.listener(move |page, _, window, cx| page.begin(list, false, window, cx)),
            ),
            widgets::icon_button(
                list.suffix("remove"),
                "Remove Pattern",
                widgets::MINUS_SVG,
                TOOLBAR,
                0.,
                TOOLBAR,
                TOOLBAR,
                14.,
                can_edit,
                s,
                cx.listener(move |page, _, _, cx| page.remove(list, cx)),
            ),
            widgets::icon_button(
                list.suffix("edit"),
                "Edit Pattern",
                widgets::PENCIL_SVG,
                2. * TOOLBAR,
                0.,
                TOOLBAR,
                TOOLBAR,
                14.,
                can_edit,
                s,
                cx.listener(move |page, _, window, cx| page.begin(list, true, window, cx)),
            ),
        ];
        let mut children = vec![widgets::toolbar(
            list.suffix("toolbar"),
            0.,
            0.,
            w - 2.,
            TOOLBAR,
            s,
            actions,
        )];
        let mut top = TOOLBAR;
        if let Some(edit) = inline {
            children.extend(self.inline_editor(edit, w - 2., s, cx));
            top += if edit.message.is_some() { 52. } else { 34. };
        }
        let count = items.len();
        if items.is_empty() && list != List::Ignored {
            children.push(widgets::empty_state_at(
                list.suffix("empty"),
                text(
                    cx,
                    "filetype.settings.no.patterns",
                    "No registered file patterns",
                    "没有注册的文件模式",
                ),
                0.,
                top,
                w - 2.,
                h - top,
                s,
            ));
        } else {
            let rows = items
                .into_iter()
                .enumerate()
                .map(|(index, name)| {
                    let selected = selected == Some(name.as_str());
                    let label: SharedString = if list == List::Hashbangs {
                        format!("#!*{name}*").into()
                    } else {
                        name.clone().into()
                    };
                    widgets::list_row(
                        list.suffix(&format!("row-{name}")),
                        0.,
                        index as f32 * ROW,
                        w - 2.,
                        ROW,
                        selected,
                        inline.is_none(),
                        s,
                        cx.listener({
                            let name = name.clone();
                            move |page, event: &crate::api::kit::ClickEvent, window, cx| {
                                page.set_selected(list, Some(name.clone()));
                                if event.click_count() == 2 {
                                    page.begin(list, true, window, cx);
                                }
                                cx.notify();
                            }
                        }),
                        vec![
                            div()
                                .pl(px(7.))
                                .min_w_0()
                                .child(row_text(list.suffix(&format!("label-{name}")), label))
                                .into_any_element(),
                        ],
                    )
                })
                .collect();
            children.push(scroll_rows(list.suffix("scroll"), top, count, rows));
        }
        widgets::table_box(list.suffix("list"), x, y, w, h, s, children)
    }

    fn inline_editor(
        &self,
        edit: &Edit,
        width: f32,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let y = TOOLBAR + 3.;
        let mut children = vec![
            widgets::input_box(
                id("pattern-input"),
                &self.input,
                "File pattern",
                3.,
                y,
                width - 61.,
                28.,
                true,
                s,
            ),
            widgets::icon_button(
                id("inline-ok"),
                "Save Pattern",
                widgets::CHECK_SVG,
                width - 54.,
                y,
                25.,
                28.,
                14.,
                true,
                s,
                cx.listener(|page, _, _, cx| page.submit(cx)),
            ),
            widgets::icon_button(
                id("inline-cancel"),
                "Cancel",
                widgets::CLOSE_SVG,
                width - 28.,
                y,
                25.,
                28.,
                14.,
                true,
                s,
                cx.listener(|page, _, _, cx| page.cancel(cx)),
            ),
        ];
        if let Some(message) = &edit.message {
            children.push(widgets::label_box(
                id("inline-error"),
                message.clone(),
                4.,
                y + 29.,
                width - 8.,
                16.,
                s,
                s.error,
                widgets::SMALL_TEXT_SIZE,
            ));
        }
        children
    }

    fn dialog(&self, edit: &Edit, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let zh = chinese(cx);
        let hashbang = edit.list == List::Hashbangs;
        let title = match (hashbang, edit.old.is_some(), zh) {
            (false, false, true) => "添加通配符",
            (false, true, true) => "编辑通配符",
            (true, false, true) => "添加 HashBang 模式",
            (true, true, true) => "编辑 HashBang 模式",
            (false, false, false) => "Add Wildcard",
            (false, true, false) => "Edit Wildcard",
            (true, false, false) => "Add HashBang Pattern",
            (true, true, false) => "Edit HashBang Pattern",
        };
        let (en, local) = if hashbang {
            (
                "HashBang substring (e.g. 'sh' for '#!/bin/sh'):",
                "HashBang 子字符串(例如，'sh' 与 Hashbang '#!/bin/sh' 相关联):",
            )
        } else {
            (
                "Enter new wildcard ('*' and '?' allowed):",
                "输入新的通配符(允许 '*' 和 '?'):",
            )
        };
        let ok = match (edit.confirmation.is_some(), hashbang, zh) {
            (true, false, true) => "重新分配通配符",
            (true, false, false) => "Reassign Wildcard",
            (true, true, true) => "重新分配 Hashbang 模式",
            (true, true, false) => "Reassign Hashbang",
            (false, _, true) => "确定",
            (false, _, false) => "OK",
        };
        let (w, h) = (438., 168.);
        let mut children = vec![
            widgets::label_box(
                id("pattern-prompt"),
                if zh { local } else { en },
                16.,
                38.,
                w - 32.,
                18.,
                s,
                s.text,
                widgets::TEXT_SIZE,
            ),
            widgets::input_box(
                id("pattern-input"),
                &self.input,
                "File pattern",
                16.,
                60.,
                w - 32.,
                28.,
                true,
                s,
            ),
        ];
        children.extend(widgets::dialog_footer(
            w,
            h,
            edit.message.as_deref(),
            widgets::DialogButtonSpec::new(id("dialog-ok"), ok, true, true),
            widgets::DialogButtonSpec::new(
                id("dialog-cancel"),
                if zh { "取消" } else { "Cancel" },
                true,
                false,
            ),
            s,
            cx.listener(|page, _, _, cx| page.submit(cx)),
            cx.listener(|page, _, _, cx| page.cancel(cx)),
        ));
        widgets::dialog_shell(
            id("edit-layer"),
            id("edit-dialog"),
            WIDTH,
            HEIGHT,
            (WIDTH - w) / 2.,
            (HEIGHT - h) / 2.,
            w,
            h,
            Some(title),
            s,
            |_, _, _| {},
            children,
        )
    }
}

fn row_text(id: String, label: SharedString) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .aria_label(label.clone())
        .min_w_0()
        .truncate()
        .child(label)
        .into_any_element()
}

fn scroll_rows(id: String, top: f32, count: usize, rows: Vec<AnyElement>) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .absolute()
        .left_0()
        .right_0()
        .top(px(top))
        .bottom_0()
        .overflow_y_scroll()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(ROW * count as f32))
                .children(rows),
        )
        .into_any_element()
}
