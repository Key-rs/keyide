//! File and Code Templates (`AllFileTemplatesConfigurable`): two independent, staged catalogs.

use std::collections::HashSet;
use std::path::Path;

use crate::api::design::{Settings, current_file_icon, current_file_icon_color, current_mono_font};
use crate::api::host::host_application;
use crate::api::kit::component::Icon;
use crate::api::kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use crate::api::kit::component::scroll::{Scrollbar, ScrollbarMode};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window, div, px, relative,
};
use crate::settings::ui::SettingsPageChrome;
use keyide_platform::serde::{Deserialize, Serialize};
use keyide_platform::serde_json::{Value, json, to_value};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::raw_keys::RawKeySet;
use super::widgets::{self, MenuItem};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost};

const PAGE: &str = "editor.templates";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.templates");
const SCHEME: &str = "scheme";
const COMBO_X: f32 = 70.;
const COMBO_WIDTH: f32 = 192.;

const ADD_CHILD_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.2"><path d="M9 14H3V2h6l3 3v3M8 2v4h4m0 3v6m-3-3h6"/></svg>"##;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scheme {
    Default,
    Project,
}

impl Scheme {
    const ALL: [Self; 2] = [Self::Default, Self::Project];

    fn token(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Project => "project",
        }
    }

    fn field(self) -> &'static str {
        match self {
            Self::Default => "default_templates",
            Self::Project => "project_templates",
        }
    }

    fn scope(self) -> SettingScope {
        match self {
            Self::Default => SettingScope::Application,
            Self::Project => SettingScope::Project,
        }
    }

    fn label(self, zh: bool) -> &'static str {
        match self {
            Self::Default => local(zh, "Default", "默认"),
            Self::Project => local(zh, "Project", "项目"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Files,
    Includes,
    Code,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Files, Self::Includes, Self::Code];

    fn id(self) -> &'static str {
        match self {
            Self::Files => "tab-files",
            Self::Includes => "tab-includes",
            Self::Code => "tab-code",
        }
    }

    fn label(self, zh: bool) -> &'static str {
        match self {
            Self::Files => local(zh, "Files", "文件"),
            Self::Includes => local(zh, "Includes", "Include"),
            Self::Code => local(zh, "Code", "代码"),
        }
    }

    fn description(self, zh: bool) -> &'static str {
        match self {
            Self::Files => local(
                zh,
                "Store the contents and extension of a file template. A file template can also contain child file templates.",
                "保存文件模板的内容和扩展名。文件模板可以包含子文件模板。",
            ),
            Self::Includes => local(
                zh,
                "Store reusable text fragments separately from file templates.",
                "将可重复使用的文本片段与文件模板分开保存。",
            ),
            Self::Code => local(zh, "Code templates", "代码模板"),
        }
    }
}

// IDs are scoped to their catalog and do not change on rename, sort or reopen.
type TemplateId = u64;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", deny_unknown_fields)]
struct Template {
    id: TemplateId,
    name: String,
    extension: String,
    file_name: String,
    text: String,
    reformat: bool,
    live_template_enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    children: Vec<Template>,
}

impl Template {
    fn new(id: TemplateId, name: String) -> Self {
        Self {
            id,
            name,
            extension: "txt".into(),
            file_name: String::new(),
            text: String::new(),
            reformat: true,
            live_template_enabled: false,
            children: Vec::new(),
        }
    }

    fn qualified_name(&self) -> String {
        if self.extension.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.name, self.extension)
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default, deny_unknown_fields)]
struct Catalog {
    last_id: TemplateId,
    files: Vec<Template>,
    includes: Vec<Template>,
    code: Vec<Template>,
}

impl Catalog {
    fn records(&self, tab: Tab) -> &[Template] {
        match tab {
            Tab::Files => &self.files,
            Tab::Includes => &self.includes,
            Tab::Code => &self.code,
        }
    }

    fn records_mut(&mut self, tab: Tab) -> &mut Vec<Template> {
        match tab {
            Tab::Files => &mut self.files,
            Tab::Includes => &mut self.includes,
            Tab::Code => &mut self.code,
        }
    }

    fn records_changed(&self, baseline: &Self) -> bool {
        self.files != baseline.files
            || self.includes != baseline.includes
            || self.code != baseline.code
    }

    fn validate(&self) -> Result<(), CatalogError<'_>> {
        let mut ids = HashSet::new();
        for tab in Tab::ALL {
            let mut names = HashSet::new();
            for parent in self.records(tab) {
                validate_name(parent)?;
                if !names.insert(parent.qualified_name()) {
                    return Err(CatalogError::Duplicate(&parent.name));
                }
                for record in std::iter::once(parent).chain(&parent.children) {
                    if record.id == 0 || record.id > self.last_id || !ids.insert(record.id) {
                        return Err(CatalogError::Identity);
                    }
                    if record.id != parent.id {
                        if tab != Tab::Files
                            || !record.children.is_empty()
                            || !record.name.is_empty()
                        {
                            return Err(CatalogError::Hierarchy);
                        }
                        validate_extension(&record.extension)?;
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum CatalogError<'a> {
    MissingName,
    InvalidName,
    Duplicate(&'a str),
    Identity,
    Hierarchy,
}

impl CatalogError<'_> {
    fn message(self, zh: bool) -> String {
        match self {
            Self::Duplicate(name) if zh => {
                format!("名称为 ‘{name}’ 的模板已存在。请指定其他模板名称")
            }
            Self::Duplicate(name) => format!(
                "Template with name '{name}' already exists. Please specify a different template name"
            ),
            Self::MissingName => local(zh, "Specify a template name", "指定模板名称").into(),
            Self::InvalidName => local(
                zh,
                "Invalid template file name or extension",
                "无效的模板文件名或扩展名",
            )
            .into(),
            Self::Identity => local(zh, "Invalid template identity", "无效的模板标识").into(),
            Self::Hierarchy => local(zh, "Invalid child template", "无效的子文件模板").into(),
        }
    }
}

fn invalid_file_part(text: &str) -> bool {
    text.ends_with([' ', '.'])
        || text.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        || text.chars().any(char::is_control)
}

fn validate_extension(extension: &str) -> Result<(), CatalogError<'static>> {
    if extension.starts_with('.') || invalid_file_part(extension) {
        return Err(CatalogError::InvalidName);
    }
    Ok(())
}

fn validate_name(record: &Template) -> Result<(), CatalogError<'static>> {
    let name = &record.name;
    if name.trim().is_empty() {
        return Err(CatalogError::MissingName);
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let device_suffix = stem.get(..3).is_some_and(|prefix| {
        (prefix.eq_ignore_ascii_case("com") || prefix.eq_ignore_ascii_case("lpt"))
            && matches!(
                &stem[3..],
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
    });
    if invalid_file_part(name)
        || device_suffix
        || ["con", "prn", "aux", "nul"]
            .iter()
            .any(|device| stem.eq_ignore_ascii_case(device))
    {
        return Err(CatalogError::InvalidName);
    }
    validate_extension(&record.extension)
}

fn validate_catalog(value: &Value) -> Result<(), String> {
    let catalog = Catalog::deserialize(value).map_err(|error| error.to_string())?;
    catalog.validate().map_err(|error| error.message(false))
}

fn local(zh: bool, en: &'static str, chinese: &'static str) -> &'static str {
    if zh { chinese } else { en }
}

fn chinese(cx: &App) -> bool {
    host_application(cx).is_none_or(|app| app.i18n().locale().starts_with("zh"))
}

fn id(suffix: &str) -> String {
    elem_id(PAGE, suffix)
}

fn raw_keys(has_project: bool) -> RawKeySet {
    let default = json!(Catalog::default());
    let keys = RawKeySet::new(PREFIX).value(
        Scheme::Default.field(),
        Scheme::Default.scope(),
        default.clone(),
        validate_catalog,
    );
    if has_project {
        keys.value(
            Scheme::Project.field(),
            Scheme::Project.scope(),
            default,
            validate_catalog,
        )
        .choice(
            SCHEME,
            SettingScope::Project,
            "default",
            &["default", "project"],
        )
    } else {
        keys
    }
}

fn load_scoped(keys: &RawKeySet, settings: Option<&SettingsService>, field: &str) -> Option<Value> {
    let spec = keys.spec(field)?;
    settings?.get_raw_in(&spec.key, spec.scope).ok().flatten()
}

fn load_catalog(keys: &RawKeySet, settings: Option<&SettingsService>, scheme: Scheme) -> Catalog {
    let mut catalog: Catalog = load_scoped(keys, settings, scheme.field())
        .and_then(|value| keyide_platform::serde_json::from_value(value).ok())
        .unwrap_or_default();
    for tab in Tab::ALL {
        catalog
            .records_mut(tab)
            .sort_by_cached_key(|record| record.name.to_lowercase());
    }
    catalog
}

fn load_scheme(keys: &RawKeySet, settings: Option<&SettingsService>) -> Scheme {
    match load_scoped(keys, settings, SCHEME)
        .as_ref()
        .and_then(Value::as_str)
    {
        Some("project") => Scheme::Project,
        _ => Scheme::Default,
    }
}

// Cursor identity uses record IDs even though removal needs the row's current position.
fn rows(records: &[Template]) -> impl Iterator<Item = (&Template, bool)> {
    records.iter().flat_map(|parent| {
        std::iter::once((parent, false)).chain(parent.children.iter().map(|child| (child, true)))
    })
}

#[derive(Clone, Copy)]
enum Field {
    Name,
    Extension,
    FileName,
    Body,
}

impl Field {
    const INPUTS: [Self; 3] = [Self::Name, Self::Extension, Self::FileName];

    fn id(self) -> &'static str {
        match self {
            Self::Name => "name-input",
            Self::Extension => "extension-input",
            Self::FileName => "file-name-input",
            Self::Body => "editor-content",
        }
    }

    fn label(self, zh: bool) -> &'static str {
        match self {
            Self::Name => local(zh, "Name:", "名称："),
            Self::Extension => local(zh, "Extension:", "扩展："),
            Self::FileName => local(zh, "File name:", "文件名："),
            Self::Body => local(zh, "Template contents", "模板内容"),
        }
    }

    fn value(self, template: &Template) -> &String {
        match self {
            Self::Name => &template.name,
            Self::Extension => &template.extension,
            Self::FileName => &template.file_name,
            Self::Body => &template.text,
        }
    }

    fn store(self, template: &mut Template, value: &str) {
        let field = match self {
            Self::Name => &mut template.name,
            Self::Extension => &mut template.extension,
            Self::FileName => &mut template.file_name,
            Self::Body => &mut template.text,
        };
        if matches!(self, Self::Body) && value.contains('\r') {
            *field = value.replace("\r\n", "\n").replace('\r', "\n");
        } else if field != value {
            field.clear();
            field.push_str(value);
        }
    }
}

struct TemplatesPage {
    keys: RawKeySet,
    settings: Option<SettingsService>,
    register_error: Option<String>,
    saved: [Catalog; 2],
    drafts: [Catalog; 2],
    saved_scheme: Scheme,
    scheme: Scheme,
    tab: Tab,
    selected: [[Option<TemplateId>; 3]; 2],
    inputs: [Entity<InputState>; 3],
    body: Entity<TextareaState>,
    list_focus: FocusHandle,
    list_scroll: ScrollHandle,
    menu_open: bool,
    action_error: Option<String>,
    _subscriptions: [Subscription; 3],
    _body_subscription: Subscription,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let keys = raw_keys(init.project.is_some());
        let settings = init.settings.clone();
        let register_error = keys.register(settings.as_ref()).err();
        let saved = Scheme::ALL.map(|scheme| load_catalog(&keys, settings.as_ref(), scheme));
        let scheme = load_scheme(&keys, settings.as_ref());
        let first = saved[scheme as usize].files.first();
        let inputs = Field::INPUTS.map(|field| {
            let initial = first.map_or_else(String::new, |template| field.value(template).clone());
            cx.new(|cx| InputState::new(window, cx).default_value(initial))
        });
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(first.map_or_else(String::new, |template| template.text.clone()))
        });
        let body_subscription = cx.subscribe(
            &body,
            |page: &mut TemplatesPage, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = input.read(cx).value();
                    if let Some(template) = page.selected_mut() {
                        Field::Body.store(template, &value);
                    }
                    page.action_error = None;
                    cx.notify();
                }
            },
        );
        let subscriptions = Field::INPUTS.map(|field| {
            cx.subscribe(
                &inputs[field as usize],
                move |page: &mut TemplatesPage, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let value = input.read(cx).value();
                        if let Some(template) = page.selected_mut() {
                            field.store(template, &value);
                        }
                        page.action_error = None;
                        cx.notify();
                    }
                },
            )
        });
        let selected = saved.each_ref().map(|catalog| {
            Tab::ALL.map(|tab| catalog.records(tab).first().map(|record| record.id))
        });
        TemplatesPage {
            keys,
            settings,
            register_error,
            drafts: saved.clone(),
            saved,
            saved_scheme: scheme,
            scheme,
            tab: Tab::Files,
            selected,
            inputs,
            body,
            list_focus: cx.focus_handle(),
            list_scroll: ScrollHandle::new(),
            menu_open: false,
            action_error: None,
            _subscriptions: subscriptions,
            _body_subscription: body_subscription,
        }
    })
}

#[derive(Clone, Copy)]
enum Action {
    Add,
    AddChild,
    Remove,
    Copy,
}

impl Action {
    const ALL: [Self; 4] = [Self::Add, Self::AddChild, Self::Remove, Self::Copy];

    fn id(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::AddChild => "add-child",
            Self::Remove => "remove",
            Self::Copy => "copy",
        }
    }

    fn label(self, zh: bool) -> &'static str {
        match self {
            Self::Add => local(zh, "Create Template", "创建模板"),
            Self::AddChild => local(zh, "Create Child Template File", "创建子模板文件"),
            Self::Remove => local(zh, "Remove Template", "移除模板"),
            Self::Copy => local(zh, "Copy Template", "复制模板"),
        }
    }

    fn svg(self) -> &'static [u8] {
        match self {
            Self::Add => widgets::PLUS_SVG,
            Self::AddChild => ADD_CHILD_SVG,
            Self::Remove => widgets::MINUS_SVG,
            Self::Copy => widgets::COPY_SVG,
        }
    }
}

impl TemplatesPage {
    fn catalog(&self) -> &Catalog {
        &self.drafts[self.scheme as usize]
    }

    fn cursor(&self) -> Option<TemplateId> {
        self.selected[self.scheme as usize][self.tab as usize]
    }

    fn selected(&self) -> Option<(&Template, bool)> {
        let id = self.cursor()?;
        rows(self.catalog().records(self.tab)).find(|(record, _)| record.id == id)
    }

    fn selected_mut(&mut self) -> Option<&mut Template> {
        let id = self.cursor()?;
        self.drafts[self.scheme as usize]
            .records_mut(self.tab)
            .iter_mut()
            .find_map(|parent| {
                if parent.id == id {
                    Some(parent)
                } else {
                    parent.children.iter_mut().find(|child| child.id == id)
                }
            })
    }

    fn sync_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.selected().map(|(template, _)| template);
        for field in Field::INPUTS {
            let entity = &self.inputs[field as usize];
            let current = entity.read(cx).value();
            let value = next.map_or("", |template| field.value(template).as_str());
            if current.as_ref() != value {
                entity.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
        let body_value = next.map_or("", |template| template.text.as_str());
        if self.body.read(cx).value().as_ref() != body_value {
            self.body
                .update(cx, |input, cx| input.set_value(body_value, window, cx));
        }
        self.action_error = None;
        cx.notify();
    }

    fn can_leave(&mut self, cx: &mut Context<Self>) -> bool {
        let result = match self.selected() {
            Some((record, true)) => validate_extension(&record.extension),
            Some((record, false)) => validate_name(record),
            None => Ok(()),
        };
        if let Err(error) = result {
            self.action_error = Some(error.message(chinese(cx)));
            cx.notify();
        }
        result.is_ok()
    }

    fn tab_enabled(&self, tab: Tab) -> bool {
        tab != Tab::Code || !self.catalog().code.is_empty()
    }

    fn switch_scheme(&mut self, scheme: Scheme, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_open = false;
        if self.scheme != scheme && self.can_leave(cx) {
            self.scheme = scheme;
            if !self.tab_enabled(self.tab) {
                self.tab = Tab::Files;
            }
            self.list_scroll = ScrollHandle::new();
            self.sync_selection(window, cx);
        }
        cx.notify();
    }

    fn switch_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != tab && self.tab_enabled(tab) && self.can_leave(cx) {
            self.tab = tab;
            self.list_scroll = ScrollHandle::new();
            self.sync_selection(window, cx);
            self.list_focus.focus(window, cx);
        }
    }

    fn select(&mut self, id: TemplateId, window: &mut Window, cx: &mut Context<Self>) {
        if self.cursor() != Some(id) && self.can_leave(cx) {
            self.selected[self.scheme as usize][self.tab as usize] = Some(id);
            self.sync_selection(window, cx);
        }
        self.list_focus.focus(window, cx);
    }

    fn enabled(&self, action: Action) -> bool {
        let selected = self.selected();
        match action {
            Action::Add => self.tab != Tab::Code,
            Action::AddChild => self.tab == Tab::Files && selected.is_some_and(|(_, child)| !child),
            Action::Remove | Action::Copy => self.tab != Tab::Code && selected.is_some(),
        }
    }

    fn perform(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if !self.enabled(action) || (!matches!(action, Action::Remove) && !self.can_leave(cx)) {
            return;
        }
        let selected = self.cursor();
        let zh = chinese(cx);
        let catalog = &mut self.drafts[self.scheme as usize];
        let records = catalog.records(self.tab);
        let (new_id, child) = match action {
            Action::Remove => {
                let row = rows(records)
                    .position(|(record, _)| Some(record.id) == selected)
                    .expect("selected row");
                let records = catalog.records_mut(self.tab);
                if let Some(index) = records
                    .iter()
                    .position(|record| Some(record.id) == selected)
                {
                    records.remove(index);
                } else {
                    for parent in &mut *records {
                        if let Some(index) = parent
                            .children
                            .iter()
                            .position(|record| Some(record.id) == selected)
                        {
                            parent.children.remove(index);
                            break;
                        }
                    }
                }
                let count = rows(records).count();
                let next = rows(records)
                    .nth(row.min(count.saturating_sub(1)))
                    .map(|(record, _)| record.id);
                self.selected[self.scheme as usize][self.tab as usize] = next;
                self.sync_selection(window, cx);
                return;
            }
            Action::Add | Action::AddChild | Action::Copy => {
                let source = if matches!(action, Action::Copy) {
                    rows(records).find(|(record, _)| Some(record.id) == selected)
                } else {
                    None
                };
                let child =
                    matches!(action, Action::AddChild) || source.is_some_and(|(_, child)| child);
                let extra_ids = source.map_or(0, |(record, _)| record.children.len() as u64);
                let Some(last) = catalog.last_id.checked_add(1 + extra_ids) else {
                    self.action_error = Some(
                        local(
                            zh,
                            "No template IDs remain in this scheme",
                            "此方案没有可用的模板标识",
                        )
                        .into(),
                    );
                    cx.notify();
                    return;
                };
                let new_id = catalog.last_id + 1;
                let name = if child {
                    String::new()
                } else {
                    unique_name(records, |n| match (source, n) {
                        (Some((record, _)), 0) if zh => format!("复制 {}", record.name),
                        (Some((record, _)), n) if zh => format!("复制 {n} 个 {}", record.name),
                        (Some((record, _)), 0) => format!("Copy of {}", record.name),
                        (Some((record, _)), n) => format!("Copy {n} of {}", record.name),
                        (None, 0) => local(zh, "Unnamed", "未命名").into(),
                        (None, n) => format!("{} ({n})", local(zh, "Unnamed", "未命名")),
                    })
                };
                let record = if let Some((source, _)) = source {
                    let mut record = source.clone();
                    record.id = new_id;
                    record.name = name;
                    for (offset, child) in record.children.iter_mut().enumerate() {
                        child.id = new_id + 1 + offset as u64;
                    }
                    record
                } else {
                    Template::new(new_id, name)
                };
                catalog.last_id = last;
                let records = catalog.records_mut(self.tab);
                if child {
                    let parent = records
                        .iter_mut()
                        .find(|parent| {
                            Some(parent.id) == selected
                                || parent
                                    .children
                                    .iter()
                                    .any(|child| Some(child.id) == selected)
                        })
                        .expect("child action has a parent");
                    parent.children.push(record);
                } else {
                    records.push(record);
                }
                (new_id, child)
            }
        };
        self.selected[self.scheme as usize][self.tab as usize] = Some(new_id);
        self.sync_selection(window, cx);
        let field = if child { Field::FileName } else { Field::Name };
        self.inputs[field as usize].update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }
}

fn unique_name(records: &[Template], candidate: impl Fn(usize) -> String) -> String {
    let mut n = 0;
    loop {
        let name = candidate(n);
        if !records.iter().any(|record| record.name == name) {
            return name;
        }
        n += 1;
    }
}

impl OwnedPageState for TemplatesPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CUSTOM_CHROME: bool = true;
    const RELOAD_ON_SETTINGS_CHANGE: bool = true;

    fn chrome(&self, _: &Settings, _: &mut Context<Self>) -> SettingsPageChrome {
        SettingsPageChrome {
            toolbar: None,
            owns_scrolling: true,
        }
    }

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.inputs.to_vec()
    }

    fn is_dirty(&self, _: &App) -> bool {
        self.scheme != self.saved_scheme
            || self
                .drafts
                .iter()
                .zip(&self.saved)
                .any(|(draft, saved)| draft.records_changed(saved))
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        for scheme in Scheme::ALL {
            if let Err(error) = self.drafts[scheme as usize].validate() {
                let zh = chinese(cx);
                return Err(format!("{}: {}", scheme.label(zh), error.message(zh)));
            }
        }
        Ok(())
    }

    fn build_updates(&self, _: &App) -> Vec<(String, SettingScope, Value)> {
        let mut updates = Vec::new();
        for scheme in Scheme::ALL {
            let draft = &self.drafts[scheme as usize];
            if draft.records_changed(&self.saved[scheme as usize]) {
                let spec = self
                    .keys
                    .spec(scheme.field())
                    .expect("changed scheme is available");
                let value = to_value(draft).expect("template catalog is JSON-serializable");
                updates.push((spec.key.clone(), spec.scope, value));
            }
        }
        if self.scheme != self.saved_scheme {
            let spec = self.keys.spec(SCHEME).expect("project scheme is available");
            updates.push((spec.key.clone(), spec.scope, self.scheme.token().into()));
        }
        updates
    }

    fn mark_saved(&mut self, _: &App) {
        for (saved, draft) in self.saved.iter_mut().zip(&self.drafts) {
            if draft.records_changed(saved) {
                saved.clone_from(draft);
            }
        }
        self.saved_scheme = self.scheme;
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.saved =
            Scheme::ALL.map(|scheme| load_catalog(&self.keys, self.settings.as_ref(), scheme));
        self.drafts.clone_from(&self.saved);
        self.saved_scheme = load_scheme(&self.keys, self.settings.as_ref());
        self.scheme = self.saved_scheme;
        self.menu_open = false;
        for scheme in Scheme::ALL {
            for tab in Tab::ALL {
                let records = self.drafts[scheme as usize].records(tab);
                let selected = &mut self.selected[scheme as usize][tab as usize];
                if !rows(records).any(|(record, _)| Some(record.id) == *selected) {
                    *selected = records.first().map(|record| record.id);
                }
            }
        }
        if !self.tab_enabled(self.tab) {
            self.tab = Tab::Files;
        }
        self.sync_selection(window, cx);
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let zh = chinese(cx);
        div()
            .id(id("page"))
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(13.))
            .text_color(style.text)
            .child(self.scheme_bar(style, zh, cx))
            .child(self.tabs(style, zh, cx))
            .child(
                div()
                    .id(id("splitter"))
                    .test_support()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .px(px(10.))
                    .py(px(10.))
                    .gap(px(10.))
                    .child(self.list(style, zh, cx))
                    .child(self.details(style, zh, cx)),
            )
            .when(self.menu_open, |root| {
                root.children(self.scheme_menu(style, zh, cx))
            })
            .into_any_element()
    }
}

impl TemplatesPage {
    fn scheme_bar(&self, s: &Settings, zh: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(id("scheme-row"))
            .test_support()
            .relative()
            .flex_none()
            .h(px(38.))
            .child(widgets::label_box(
                id("scheme-label"),
                local(zh, "Scheme:", "方案:"),
                10.,
                5.,
                45.,
                28.,
                s,
                s.text,
                13.,
            ))
            .child(widgets::combo_at(
                id("scheme-combo"),
                self.scheme.label(zh),
                None,
                COMBO_X,
                5.,
                COMBO_WIDTH,
                self.keys.spec(SCHEME).is_some(),
                s,
                cx.listener(|page, _, _, cx| {
                    page.menu_open = !page.menu_open;
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .right(px(10.))
                    .bottom_0()
                    .h(px(1.))
                    .bg(s.border),
            )
            .into_any_element()
    }

    fn scheme_menu(&self, s: &Settings, zh: bool, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let close = div()
            .id(id("scheme-dismiss"))
            .test_support()
            .absolute()
            .size_full()
            .occlude()
            .on_click(cx.listener(|page, _, _, cx| {
                page.menu_open = false;
                cx.notify();
            }));
        let items = Scheme::ALL
            .into_iter()
            .map(|scheme| MenuItem {
                id: id(&format!("scheme-{}", scheme.token())),
                label: scheme.label(zh).into(),
                selected: scheme == self.scheme,
            })
            .collect();
        [
            close.into_any_element(),
            widgets::popup_menu(id("scheme-menu"), items, COMBO_X, 33., COMBO_WIDTH, s, {
                let weak = cx.weak_entity();
                move |index, window, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.switch_scheme(Scheme::ALL[index], window, cx)
                    });
                }
            }),
        ]
    }

    fn tabs(&self, s: &Settings, zh: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(id("tabs"))
            .test_support()
            .flex()
            .flex_none()
            .h(px(38.))
            .pl(px(14.))
            .pt(px(6.))
            .items_center()
            .gap(px(5.))
            .children(Tab::ALL.map(|tab| {
                let enabled = self.tab_enabled(tab);
                let selected = self.tab == tab;
                div()
                    .id(id(tab.id()))
                    .test_support()
                    .aria_label(tab.label(zh))
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .px(px(8.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if selected {
                        s.input_border
                    } else {
                        Hsla::transparent_black()
                    })
                    .text_color(if enabled { s.text } else { s.text_disabled })
                    .when(selected, |tab_element| tab_element.bg(s.row_hover_bg))
                    .when(enabled, |tab_element| {
                        tab_element
                            .cursor_pointer()
                            .hover(|style| style.bg(s.row_hover_bg))
                            .on_click(cx.listener(move |page, _, window, cx| {
                                page.switch_tab(tab, window, cx)
                            }))
                    })
                    .child(tab.label(zh))
            }))
            .into_any_element()
    }

    fn list(&self, s: &Settings, zh: bool, cx: &mut Context<Self>) -> AnyElement {
        let toolbar = div()
            .id(id("toolbar"))
            .test_support()
            .relative()
            .h(px(25.))
            .flex_none()
            .border_b_1()
            .border_color(s.border)
            .children(Action::ALL.into_iter().enumerate().map(|(index, action)| {
                widgets::icon_button(
                    id(action.id()),
                    action.label(zh),
                    action.svg(),
                    1. + 26. * index as f32,
                    0.,
                    24.,
                    24.,
                    16.,
                    self.enabled(action),
                    s,
                    cx.listener(move |page, _, window, cx| page.perform(action, window, cx)),
                )
            }));
        div()
            .id(id("left"))
            .test_support()
            .w(relative(0.285))
            .min_w(px(122.))
            .flex_none()
            .flex()
            .flex_col()
            .border_1()
            .border_color(s.border)
            .child(toolbar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id(id("list"))
                            .test_support()
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.list_scroll)
                            .track_focus(&self.list_focus)
                            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                                let action = match event.keystroke.key.as_str() {
                                    "insert" => Action::Add,
                                    "delete" => Action::Remove,
                                    _ => return,
                                };
                                if page.enabled(action) {
                                    page.perform(action, window, cx);
                                    cx.stop_propagation();
                                }
                            }))
                            .children(
                                rows(self.catalog().records(self.tab))
                                    .map(|(record, child)| self.row(record, child, s, zh, cx)),
                            ),
                    )
                    .child(
                        Scrollbar::vertical(&self.list_scroll)
                            .mode(ScrollbarMode::Always)
                            .viewport_from_layout(),
                    ),
            )
            .into_any_element()
    }

    fn row(
        &self,
        record: &Template,
        child: bool,
        s: &Settings,
        zh: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let record_id = record.id;
        let selected = self.cursor() == Some(record_id);
        let name = if !child {
            record.name.as_str()
        } else if record.file_name.is_empty() {
            local(zh, "<empty file name>", "<空文件名>")
        } else {
            &record.file_name
        };
        let label = SharedString::from(name.to_owned());
        let qualified = record.qualified_name();
        let path = Path::new(&qualified);
        let icon = Icon::default()
            .data(&current_file_icon(cx, path))
            .size(px(16.));
        let icon = if let Some(color) = current_file_icon_color(cx, path) {
            icon.text_color(color)
        } else {
            icon
        };
        div()
            .id(id(&format!("row-{}-{record_id}", self.scheme.token())))
            .test_support()
            .aria_label(label.clone())
            .h(px(widgets::ROW_HEIGHT))
            .w_full()
            .flex()
            .items_center()
            .gap(px(5.))
            .pl(px(if child { 26. } else { 6. }))
            .pr(px(7.))
            .when(selected, |row| row.bg(s.row_selected_bg))
            .when(!selected, |row| row.hover(|style| style.bg(s.row_hover_bg)))
            .on_click(cx.listener(move |page, _, window, cx| page.select(record_id, window, cx)))
            .child(icon)
            // All records here are custom, the same state as JBColor.BLUE in FileTemplateTab.
            .child(
                div()
                    .truncate()
                    .text_color(if selected { s.text } else { s.link })
                    .child(label),
            )
            .into_any_element()
    }

    fn details(&self, s: &Settings, zh: bool, cx: &mut Context<Self>) -> AnyElement {
        let content = match self.selected() {
            Some((record, child)) => self.template_editor(record, child, s, zh, cx),
            None => {
                let title = local(
                    zh,
                    "No custom templates in this tab",
                    "此标签页没有自定义模板",
                );
                div()
                    .id(id("empty"))
                    .test_support()
                    .aria_label(title)
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .pt(px(4.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().text_color(s.text_secondary).child(local(
                        zh,
                        "Use + (Create Template) to add a definition to the current scheme.",
                        "使用 +（创建模板）将模板定义添加到当前方案。",
                    )))
                    .into_any_element()
            }
        };
        div()
            .id(id("editor"))
            .test_support()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(5.))
            .pt(px(4.))
            .child(content)
            .when_some(self.action_error.as_ref(), |editor, error| {
                editor.child(
                    div()
                        .id(id("error"))
                        .test_support()
                        .aria_label(error.clone())
                        .flex_none()
                        .text_color(s.error)
                        .child(error.clone()),
                )
            })
            .child(
                div()
                    .id(id("description"))
                    .test_support()
                    .flex_none()
                    .h(relative(0.38))
                    .min_h(px(72.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(local(zh, "Description:", "描述:"))
                    .child(
                        div()
                            .id(id("description-text"))
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .border_1()
                            .border_color(s.border)
                            .p(px(10.))
                            .child(self.tab.description(zh))
                            .child(div().mt(px(8.)).text_color(s.text_secondary).child(local(
                                zh,
                                "This page saves definitions only. File creation, template expressions, formatting and Live Template expansion are not applied.",
                                "此页面仅保存模板定义，不创建文件，也不执行模板表达式、代码格式化或实时模板展开。",
                            ))),
                    ),
            )
            .into_any_element()
    }

    fn template_editor(
        &self,
        record: &Template,
        child: bool,
        s: &Settings,
        zh: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mono = current_mono_font(cx);
        let field = |field: Field| {
            let label = field.label(zh);
            let input = Input::new(&self.inputs[field as usize])
                .aria_label(label)
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .bg(s.input_bg)
                .border_color(s.input_border)
                .text_color(s.text)
                .text_size(px(13.));
            let input = if matches!(field, Field::FileName) {
                input.font_family(mono.clone())
            } else {
                input
            };
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .flex_1()
                .min_w_0()
                .child(div().flex_none().child(label))
                .child(
                    div()
                        .id(id(field.id()))
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .child(input),
                )
        };
        let reformat = widgets::checkbox_row(
            id("checkbox-reformat"),
            local(zh, "Reformat according to style", "按照样式重新设置格式"),
            0.,
            3.,
            record.reformat,
            self.tab == Tab::Files,
            s,
            cx.listener(|page, _: &ClickEvent, _, cx| {
                if let Some(record) = page.selected_mut() {
                    record.reformat = !record.reformat;
                }
                cx.notify();
            }),
        );
        let live = widgets::checkbox_row(
            id("checkbox-live"),
            local(zh, "Enable Live Templates", "启用实时模板"),
            0.,
            3.,
            record.live_template_enabled,
            true,
            s,
            cx.listener(|page, _: &ClickEvent, _, cx| {
                if let Some(record) = page.selected_mut() {
                    record.live_template_enabled = !record.live_template_enabled;
                }
                cx.notify();
            }),
        );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(5.))
            .when(self.tab != Tab::Code, |editor| {
                editor
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(8.))
                            .when(!child, |row| row.child(field(Field::Name)))
                            .child(
                                div()
                                    .when(!child, |part| part.w(px(122.)))
                                    .when(child, |part| part.flex_1())
                                    .child(field(Field::Extension)),
                            ),
                    )
                    .child(div().flex().flex_none().child(field(Field::FileName)))
            })
            .child(
                div()
                    .id(id(Field::Body.id()))
                    .test_support()
                    .min_h_0()
                    .flex_1()
                    .overflow_hidden()
                    .child(
                        Textarea::new(&self.body)
                            .aria_label(Field::Body.label(zh))
                            .size_full()
                            .font_family(mono)
                            .rounded(px(0.))
                            .bg(s.content_bg)
                            .border_color(s.border)
                            .text_color(s.text)
                            .text_size(px(13.)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h(px(24.))
                    .child(div().relative().w(relative(0.53)).child(reformat))
                    .child(div().relative().flex_1().child(live)),
            )
            .into_any_element()
    }
}
