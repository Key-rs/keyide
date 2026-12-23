//! 设置窗口「JSON 架构映射」页（`language.json-schema`）。
//!
//! 依据 `.scratch/specs/language-json-schema.md` 与本机 IDEA Community OSS
//! `JsonSchemaMappingsConfigurable`：
//! - Project 作用域 `idea.settings.language.json-schema.mappings`（JSON 数组）真实持久化；
//! - Master-Details：左侧映射树（+ / −、空态「没有要显示的内容」），右侧空态/详情
//!   （名称、架构文件或 URL、版本下拉 5 项、模式表格与说明）；
//! - 校验：空路径、无效 URL、文件不存在、空名称、重名；失败不写盘、保留草稿；
//! - 运行时 JSON Schema 校验/下载未接线，不伪造相关控件或结果。

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::api::design::Settings;
use crate::api::kit::component::input::{Input, InputEvent, InputState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity,
    InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, px,
};
use crate::api::settings::ui::controls;
use keyide_platform::application::Project;
use keyide_platform::serde_json::{Value, json};
use keyide_platform::settings::{SettingScope, SettingsService};

use super::SettingsPagesHost;
use super::registry::{PageInitContext, SettingsPageModule};
use super::widgets::{self, CONTROL_HEIGHT, ROW_HEIGHT, TEXT_LINE_HEIGHT, TEXT_SIZE};

const PAGE_ID: &str = "language.json-schema";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("language.json-schema");

fn key() -> String {
    format!("{PREFIX}.mappings")
}

const VERSION_VALUES: &[&str] = &[
    "SCHEMA_4",
    "SCHEMA_6",
    "SCHEMA_7",
    "SCHEMA_2019_09",
    "SCHEMA_2020_12",
];
const KINDS: &[&str] = &["File", "Pattern", "Directory"];

const EMPTY_TREE: &str = "没有要显示的内容";
const EMPTY_DETAIL: &str = "请添加 JSON 架构文件并配置其用法";
const EMPTY_DETAIL_NO_SELECTION: &str = "选择要查看的 JSON 架构";
const LABEL_NAME: &str = "名称:";
const LABEL_SCHEMA: &str = "架构文件或 URL:";
const LABEL_VERSION: &str = "架构版本:";
const HINT_PATTERNS: &str = "相对于项目根的文件或目录的路径，或文件名模式，例如 *.config.json";
const NAME_REQUIRED: &str = "名称不能为空";
const EMPTY_PATTERNS: &str = "未定义架构映射";

fn version_label(value: &str) -> &'static str {
    match value {
        "SCHEMA_4" => "JSON 架构 4",
        "SCHEMA_6" => "JSON 架构 6",
        "SCHEMA_7" => "JSON 架构 7",
        "SCHEMA_2019_09" => "JSON 架构 2019.09",
        "SCHEMA_2020_12" => "JSON 架构 2020.12",
        _ => "未知",
    }
}

fn kind_prefix(kind: &str) -> &'static str {
    match kind {
        "Pattern" => "文件路径模式: ",
        "Directory" => "目录: ",
        _ => "文件: ",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PatternItem {
    path: String,
    kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Mapping {
    name: String,
    generated_name: Option<String>,
    schema_path: String,
    schema_version: String,
    application_defined: bool,
    patterns: Vec<PatternItem>,
}

impl Mapping {
    fn new(name: String) -> Self {
        Self {
            generated_name: Some(name.clone()),
            name,
            schema_path: String::new(),
            schema_version: "SCHEMA_4".to_string(),
            application_defined: false,
            patterns: Vec::new(),
        }
    }

    fn to_value(&self) -> Value {
        let patterns: Vec<Value> = self
            .patterns
            .iter()
            .filter(|item| item.kind == "Directory" || !item.path.is_empty())
            .map(|item| json!({"path": item.path, "kind": item.kind}))
            .collect();
        json!({
            "name": self.name,
            "generated_name": self.generated_name,
            "schema_path": self.schema_path,
            "schema_version": self.schema_version,
            "application_defined": self.application_defined,
            "patterns": patterns,
        })
    }

    fn from_value(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let name = object.get("name")?.as_str()?.to_string();
        let schema_path = object
            .get("schema_path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let schema_version = object
            .get("schema_version")
            .and_then(Value::as_str)
            .filter(|value| VERSION_VALUES.contains(value))
            .unwrap_or("SCHEMA_4")
            .to_string();
        let application_defined = object
            .get("application_defined")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let generated_name = match object.get("generated_name") {
            Some(Value::String(text)) => Some(text.clone()),
            _ => None,
        };
        let patterns = object
            .get("patterns")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let obj = item.as_object()?;
                        let path = obj.get("path")?.as_str()?.to_string();
                        let kind = obj
                            .get("kind")
                            .and_then(Value::as_str)
                            .filter(|kind| KINDS.contains(kind))
                            .unwrap_or("File")
                            .to_string();
                        Some(PatternItem { path, kind })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Some(Self {
            name,
            generated_name,
            schema_path,
            schema_version,
            application_defined,
            patterns,
        })
    }

    fn canonical(&self) -> Value {
        let mut value = self.to_value();
        if let Some(object) = value.as_object_mut() {
            object.remove("generated_name");
        }
        value
    }
}

fn sort_mappings(mappings: &mut [Mapping]) {
    mappings.sort_by(|a, b| {
        a.application_defined
            .cmp(&b.application_defined)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

fn sort_patterns(patterns: &mut [PatternItem]) {
    fn rank(kind: &str) -> u8 {
        match kind {
            "Pattern" => 0,
            "Directory" => 1,
            _ => 2,
        }
    }
    patterns.sort_by(|a, b| {
        rank(&a.kind)
            .cmp(&rank(&b.kind))
            .then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    });
}

fn validate_mappings_storage(value: &Value) -> Result<(), String> {
    let Some(items) = value.as_array() else {
        return Err("映射必须是数组".to_string());
    };
    for item in items {
        let Some(object) = item.as_object() else {
            return Err("映射元素必须是对象".to_string());
        };
        let Some(_name) = object.get("name").and_then(Value::as_str) else {
            return Err("映射缺少字符串 name".to_string());
        };
        if let Some(path) = object.get("schema_path")
            && !path.is_string()
        {
            return Err("映射 schema_path 必须是字符串".to_string());
        }
        match object.get("schema_version") {
            Some(Value::String(version)) if VERSION_VALUES.contains(&version.as_str()) => {}
            Some(_) | None => return Err("映射 schema_version 无效".to_string()),
        }
        if let Some(defined) = object.get("application_defined")
            && !defined.is_boolean()
        {
            return Err("映射 application_defined 必须是布尔值".to_string());
        }
        if let Some(generated) = object.get("generated_name")
            && !generated.is_string()
            && !generated.is_null()
        {
            return Err("映射 generated_name 必须是字符串或 null".to_string());
        }
        if let Some(patterns) = object.get("patterns") {
            let Some(items) = patterns.as_array() else {
                return Err("映射 patterns 必须是数组".to_string());
            };
            for pattern in items {
                let Some(pobj) = pattern.as_object() else {
                    return Err("映射 pattern 必须是对象".to_string());
                };
                if !pobj.get("path").is_some_and(Value::is_string) {
                    return Err("映射 pattern path 必须是字符串".to_string());
                }
                match pobj.get("kind").and_then(Value::as_str) {
                    Some(kind) if KINDS.contains(&kind) => {}
                    _ => return Err("映射 pattern kind 无效".to_string()),
                }
            }
        }
    }
    Ok(())
}

fn normalize_schema_path(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    let mut normalized = trimmed.replace('\\', "/");
    while normalized.len() > 1 && normalized.ends_with('/') {
        normalized.pop();
    }
    normalized
}

fn name_from_path(path: &str, mappings: &[Mapping], selected: usize) -> Option<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let last = trimmed.rsplit(['/', '\\']).next()?;
    let stem = last.rsplit_once('.').map(|(left, _)| left).unwrap_or(last);
    if stem.is_empty() {
        return None;
    }
    let mut candidate = stem.to_string();
    let mut suffix = 2usize;
    while mappings
        .iter()
        .enumerate()
        .any(|(index, mapping)| index != selected && mapping.name == candidate)
    {
        candidate = format!("{stem} {suffix}");
        suffix += 1;
    }
    Some(candidate)
}

fn is_http_path(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

fn valid_url(text: &str) -> bool {
    let Some((_, rest)) = text.split_once("://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    !host.is_empty() && !text.chars().any(char::is_whitespace)
}

fn exists_in_project(project: Option<&Project>, path_text: &str) -> bool {
    let path = Path::new(path_text);
    let resolved: PathBuf = if path.is_absolute() {
        path.to_path_buf()
    } else if let Some(root) = project.and_then(Project::root) {
        root.join(path)
    } else {
        return path.exists();
    };
    if let Some(project) = project {
        project
            .vfs()
            .stat(&resolved)
            .map(|file| file.is_file())
            .unwrap_or(false)
    } else {
        resolved.is_file()
    }
}

struct InnerState {
    mappings: Vec<Mapping>,
    baseline: Vec<Mapping>,
    selected: Option<usize>,
    selected_pattern: Option<usize>,
    version_menu_open: bool,
    kind_menu_open: bool,
    settings: Option<SettingsService>,
    project: Option<Project>,
    window: Option<AnyWindowHandle>,
    name_mirror: String,
    syncing: bool,
}

impl InnerState {
    fn load(&mut self) {
        let loaded = self
            .settings
            .as_ref()
            .and_then(|settings| settings.get_raw(&key()).ok())
            .filter(|value| validate_mappings_storage(value).is_ok())
            .unwrap_or_else(|| json!([]));
        let mut mappings: Vec<Mapping> = loaded
            .as_array()
            .map(|items| items.iter().filter_map(Mapping::from_value).collect())
            .unwrap_or_default();
        for mapping in &mut mappings {
            mapping.schema_path = normalize_schema_path(&mapping.schema_path);
            sort_patterns(&mut mapping.patterns);
        }
        sort_mappings(&mut mappings);
        self.mappings = mappings.clone();
        self.baseline = mappings;
        self.selected = (!self.mappings.is_empty()).then_some(0);
        self.selected_pattern = None;
        self.version_menu_open = false;
        self.kind_menu_open = false;
    }

    fn is_dirty(&self) -> bool {
        self.mappings
            .iter()
            .map(Mapping::canonical)
            .collect::<Vec<_>>()
            != self
                .baseline
                .iter()
                .map(Mapping::canonical)
                .collect::<Vec<_>>()
    }

    fn unique_name(&self, base: &str) -> String {
        let base = base.trim();
        let prefix = format!("{base} ");
        let mut max = if self.mappings.iter().any(|m| m.name == base) {
            1usize
        } else {
            0
        };
        for mapping in &self.mappings {
            if mapping.name == base {
                continue;
            }
            if let Some(rest) = mapping.name.strip_prefix(&prefix)
                && let Ok(number) = rest.parse::<usize>()
            {
                max = max.max(number);
            }
        }
        if max == 0 {
            base.to_string()
        } else {
            format!("{base} {}", max + 1)
        }
    }

    fn add_mapping(&mut self) -> Option<usize> {
        let name = self.unique_name("新建架构");
        self.mappings.push(Mapping::new(name));
        sort_mappings(&mut self.mappings);
        let selected = self.mappings.len() - 1;
        self.selected = Some(selected);
        self.selected_pattern = None;
        Some(selected)
    }

    fn remove_selected(&mut self) {
        let Some(index) = self.selected else {
            return;
        };
        if index >= self.mappings.len() {
            return;
        }
        self.mappings.remove(index);
        self.selected = if self.mappings.is_empty() {
            None
        } else {
            Some(index.min(self.mappings.len() - 1))
        };
        self.selected_pattern = None;
    }

    fn selected_mapping(&self) -> Option<&Mapping> {
        self.selected.and_then(|index| self.mappings.get(index))
    }

    fn selected_mapping_mut(&mut self) -> Option<&mut Mapping> {
        let index = self.selected?;
        self.mappings.get_mut(index)
    }

    fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        for mapping in &self.mappings {
            let path = normalize_schema_path(&mapping.schema_path);
            if mapping.name.trim().is_empty() {
                return Err("架构名称为空".to_string());
            }
            if !seen.insert(mapping.name.clone()) {
                return Err(format!("重复的架构名称: '{}'", mapping.name));
            }
            if path.trim().is_empty() {
                return Err(format!("{}: 架构路径为空", mapping.name));
            }
            if is_http_path(&path) {
                if !valid_url(&path) {
                    return Err(format!("{}: 无效架构 URL", mapping.name));
                }
            } else if !exists_in_project(self.project.as_ref(), &path) {
                return Err(format!("{}: 架构文件不存在", mapping.name));
            }
        }
        Ok(())
    }

    fn updates(&self) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty() {
            return Vec::new();
        }
        let mut mappings = self.mappings.clone();
        for mapping in &mut mappings {
            mapping.schema_path = normalize_schema_path(&mapping.schema_path);
            sort_patterns(&mut mapping.patterns);
        }
        sort_mappings(&mut mappings);
        let value = Value::Array(mappings.iter().map(Mapping::to_value).collect());
        vec![(key().to_string(), SettingScope::Project, value)]
    }

    fn mark_saved(&mut self) {
        for mapping in &mut self.mappings {
            mapping.schema_path = normalize_schema_path(&mapping.schema_path);
            sort_patterns(&mut mapping.patterns);
        }
        sort_mappings(&mut self.mappings);
        self.baseline = self.mappings.clone();
    }
}

fn sync_selected_inputs(
    state: &Rc<RefCell<InnerState>>,
    name_input: &Entity<InputState>,
    path_input: &Entity<InputState>,
    pattern_input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) {
    let (name, path, pattern) = {
        let s = state.borrow();
        let name = s
            .selected_mapping()
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let path = s
            .selected_mapping()
            .map(|m| m.schema_path.clone())
            .unwrap_or_default();
        let pattern = s
            .selected_mapping()
            .and_then(|m| s.selected_pattern.and_then(|idx| m.patterns.get(idx)))
            .map(|item| item.path.clone())
            .unwrap_or_default();
        (name, path, pattern)
    };
    state.borrow_mut().syncing = true;
    state.borrow_mut().name_mirror = name.clone();
    name_input.update(cx, |input, cx| input.set_value(name, window, cx));
    path_input.update(cx, |input, cx| input.set_value(path, window, cx));
    pattern_input.update(cx, |input, cx| input.set_value(pattern, window, cx));
    state.borrow_mut().syncing = false;
}

pub(super) struct JsonSchemaPageModule {
    state: Rc<RefCell<InnerState>>,
    name_input: Entity<InputState>,
    path_input: Entity<InputState>,
    pattern_input: Entity<InputState>,
    _subscriptions: Vec<crate::api::kit::Subscription>,
}

fn list_row_for_index(index: usize) -> String {
    format!("settings-json-schema-row-{index}")
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: PageInitContext,
) -> JsonSchemaPageModule {
    let _ = init.settings.as_ref().map(|settings| {
        let _ = settings.register_raw(
            key(),
            super::generic::STORAGE_PREFIX,
            SettingScope::Project,
            json!([]),
            validate_mappings_storage,
        );
    });
    let name_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
    let path_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
    let pattern_input = cx.new(|cx| InputState::new(window, cx).default_value(""));
    let state = Rc::new(RefCell::new(InnerState {
        mappings: Vec::new(),
        baseline: Vec::new(),
        selected: None,
        selected_pattern: None,
        version_menu_open: false,
        kind_menu_open: false,
        settings: init.settings,
        project: init.project,
        window: Some(window.window_handle()),
        name_mirror: String::new(),
        syncing: false,
    }));
    state.borrow_mut().load();
    sync_selected_inputs(&state, &name_input, &path_input, &pattern_input, window, cx);
    let mut subscriptions = Vec::new();
    {
        let state = Rc::clone(&state);
        let input = name_input.clone();
        subscriptions.push(
            cx.subscribe(&name_input, move |_host, _, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let mut s = state.borrow_mut();
                if s.syncing {
                    return;
                }
                let text = input.read(cx).value().to_string();
                if let Some(mapping) = s.selected_mapping_mut() {
                    mapping.name = text.trim().to_string();
                }
                cx.notify();
            }),
        );
    }
    {
        let state = Rc::clone(&state);
        let input = path_input.clone();
        let name_input = name_input.clone();
        subscriptions.push(
            cx.subscribe(&path_input, move |_host, _, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let text = input.read(cx).value().to_string();
                let mut renamed = None;
                {
                    let mut s = state.borrow_mut();
                    if s.syncing {
                        return;
                    }
                    let normalized = normalize_schema_path(&text);
                    let selected = s.selected;
                    if let Some(mapping) = s.selected_mapping_mut() {
                        mapping.schema_path = normalized.clone();
                    }
                    if let Some(index) = selected {
                        let generated = s.mappings.get(index).is_some_and(|mapping| {
                            mapping.generated_name.as_deref() == Some(mapping.name.as_str())
                        });
                        if generated
                            && let Some(new_name) = name_from_path(&normalized, &s.mappings, index)
                            && s.mappings[index].name != new_name
                        {
                            s.mappings[index].name = new_name.clone();
                            renamed = Some(new_name);
                        }
                    }
                }
                if let Some(name) = renamed
                    && let Some(handle) = state.borrow().window
                {
                    let _ = cx.update_window(handle, |_, window, cx| {
                        state.borrow_mut().syncing = true;
                        name_input.update(cx, |input, cx| input.set_value(name, window, cx));
                        state.borrow_mut().syncing = false;
                    });
                }
                cx.notify();
            }),
        );
    }
    {
        let state = Rc::clone(&state);
        let input = pattern_input.clone();
        subscriptions.push(cx.subscribe(
            &pattern_input,
            move |_host, _, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let mut s = state.borrow_mut();
                if s.syncing {
                    return;
                }
                let text = input.read(cx).value().to_string();
                let selected_pattern = s.selected_pattern;
                if let Some(mapping) = s.selected_mapping_mut()
                    && let Some(index) = selected_pattern
                    && let Some(pattern) = mapping.patterns.get_mut(index)
                {
                    pattern.path = normalize_schema_path(&text);
                }
                cx.notify();
            },
        ));
    }
    JsonSchemaPageModule {
        state,
        name_input,
        path_input,
        pattern_input,
        _subscriptions: subscriptions,
    }
}

impl JsonSchemaPageModule {
    fn sync_inputs(&self, cx: &App) {
        let name = self.name_input.read(cx).value().to_string();
        let path = self.path_input.read(cx).value().to_string();
        let pattern = self.pattern_input.read(cx).value().to_string();
        let mut s = self.state.borrow_mut();
        let selected_pattern = s.selected_pattern;
        let selected = s.selected;
        let name_changed = name != s.name_mirror;
        if name_changed {
            s.name_mirror = name.clone();
        }
        let new_path = normalize_schema_path(&path);
        let mut rename_to = None;
        if let Some(mapping) = s.selected_mapping_mut() {
            if name_changed {
                mapping.name = name.trim().to_string();
            }
            let generated = mapping.generated_name.as_deref() == Some(mapping.name.as_str());
            let path_changed = new_path != mapping.schema_path;
            mapping.schema_path = new_path.clone();
            if generated && path_changed {
                rename_to = Some(new_path.clone());
            }
            if let Some(index) = selected_pattern
                && let Some(item) = mapping.patterns.get_mut(index)
            {
                item.path = normalize_schema_path(&pattern);
            }
        }
        if let (Some(index), Some(path)) = (selected, rename_to)
            && let Some(new_name) = name_from_path(&path, &s.mappings, index)
            && let Some(mapping) = s.mappings.get_mut(index)
        {
            mapping.name = new_name;
        }
    }
}

impl SettingsPageModule<SettingsPagesHost> for JsonSchemaPageModule {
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
        vec![
            self.name_input.clone(),
            self.path_input.clone(),
            self.pattern_input.clone(),
        ]
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, cx: &App) -> bool {
        self.sync_inputs(cx);
        self.state.borrow().is_dirty()
    }

    fn validate(&self, _host: &SettingsPagesHost, cx: &App) -> Result<(), String> {
        self.sync_inputs(cx);
        self.state.borrow().validate()
    }

    fn build_updates(
        &self,
        _host: &SettingsPagesHost,
        cx: &App,
    ) -> Vec<(String, SettingScope, Value)> {
        self.sync_inputs(cx);
        self.state.borrow().updates()
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, _cx: &mut Context<SettingsPagesHost>) {
        self.state.borrow_mut().mark_saved();
    }

    fn after_apply(
        &mut self,
        _host: &mut SettingsPagesHost,
        _application: Option<&keyide_platform::application::Application>,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Result<(), String> {
        self.state.borrow_mut().mark_saved();
        let (name, handle) = {
            let s = self.state.borrow();
            (
                s.selected_mapping()
                    .map(|mapping| mapping.name.clone())
                    .unwrap_or_default(),
                s.window,
            )
        };
        if let Some(handle) = handle {
            let state = Rc::clone(&self.state);
            let name_input = self.name_input.clone();
            let _ = cx.update_window(handle, |_, window, cx| {
                state.borrow_mut().syncing = true;
                state.borrow_mut().name_mirror = name.clone();
                name_input.update(cx, |input, cx| input.set_value(name, window, cx));
                state.borrow_mut().syncing = false;
            });
        }
        Ok(())
    }

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.state.borrow_mut().load();
        let (name, path) = {
            let s = self.state.borrow();
            (
                s.selected_mapping()
                    .map(|m| m.name.clone())
                    .unwrap_or_default(),
                s.selected_mapping()
                    .map(|m| m.schema_path.clone())
                    .unwrap_or_default(),
            )
        };
        self.state.borrow_mut().syncing = true;
        self.name_input
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.path_input
            .update(cx, |input, cx| input.set_value(path, window, cx));
        self.pattern_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.state.borrow_mut().syncing = false;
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
        let add_state = Rc::clone(&self.state);
        let add_weak = weak.clone();
        let add_name = self.name_input.clone();
        let add_path = self.path_input.clone();
        let add_pattern = self.pattern_input.clone();
        let add_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            add_state.borrow_mut().add_mapping();
            sync_selected_inputs(&add_state, &add_name, &add_path, &add_pattern, window, cx);
            let _ = add_weak.update(cx, |_, cx| cx.notify());
        };
        let remove_state = Rc::clone(&self.state);
        let remove_weak = weak.clone();
        let remove_name = self.name_input.clone();
        let remove_path = self.path_input.clone();
        let remove_pattern = self.pattern_input.clone();
        let remove_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            remove_state.borrow_mut().remove_selected();
            sync_selected_inputs(
                &remove_state,
                &remove_name,
                &remove_path,
                &remove_pattern,
                window,
                cx,
            );
            let _ = remove_weak.update(cx, |_, cx| cx.notify());
        };

        let mappings = self.state.borrow().mappings.clone();
        let selected = self.state.borrow().selected;
        let selected_mapping = selected.and_then(|index| mappings.get(index)).cloned();
        let selected_pattern = self.state.borrow().selected_pattern;
        let version_menu_open = self.state.borrow().version_menu_open;
        let kind_menu_open = self.state.borrow().kind_menu_open;

        // Master toolbar + tree
        let add_button = widgets::icon_button(
            "settings-json-schema-add",
            "添加",
            widgets::PLUS_SVG,
            0.,
            0.,
            24.,
            24.,
            13.,
            true,
            style,
            add_click,
        );
        let remove_button = widgets::icon_button(
            "settings-json-schema-remove",
            "删除",
            widgets::MINUS_SVG,
            26.,
            0.,
            24.,
            24.,
            13.,
            selected.is_some(),
            style,
            remove_click,
        );
        let left_toolbar = widgets::toolbar(
            "settings-json-schema-toolbar",
            0.,
            0.,
            124.,
            25.,
            style,
            vec![add_button, remove_button],
        );
        let mut master_children = vec![left_toolbar];
        if mappings.is_empty() {
            master_children.push(widgets::empty_state_at(
                "settings-json-schema-tree-empty",
                EMPTY_TREE,
                0.,
                25.,
                124.,
                515.,
                style,
            ));
        } else {
            for (index, mapping) in mappings.iter().enumerate() {
                let row_state = Rc::clone(&self.state);
                let row_weak = weak.clone();
                let row_name = self.name_input.clone();
                let row_path = self.path_input.clone();
                let row_pattern = self.pattern_input.clone();
                let idx = index;
                let row = widgets::list_row(
                    list_row_for_index(index),
                    0.,
                    25. + ROW_HEIGHT * index as f32,
                    124.,
                    ROW_HEIGHT,
                    selected == Some(index),
                    true,
                    style,
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        {
                            let mut s = row_state.borrow_mut();
                            s.selected = Some(idx);
                            s.selected_pattern = None;
                            s.version_menu_open = false;
                            s.kind_menu_open = false;
                        }
                        sync_selected_inputs(
                            &row_state,
                            &row_name,
                            &row_path,
                            &row_pattern,
                            window,
                            cx,
                        );
                        let _ = row_weak.update(cx, |_, cx| cx.notify());
                    },
                    vec![
                        div()
                            .pl(px(6.))
                            .text_size(px(TEXT_SIZE))
                            .line_height(px(TEXT_LINE_HEIGHT))
                            .text_color(style.text)
                            .whitespace_nowrap()
                            .child(mapping.name.clone())
                            .into_any_element(),
                    ],
                );
                master_children.push(row);
            }
        }
        let right = if mappings.is_empty() {
            div()
                .id("settings-json-schema-detail-empty")
                .aria_label(EMPTY_DETAIL)
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(471.))
                .h(px(540.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(TEXT_SIZE))
                .line_height(px(TEXT_LINE_HEIGHT))
                .text_color(style.text)
                .child(EMPTY_DETAIL)
                .into_any_element()
        } else if let Some(mapping) = selected_mapping {
            let name_error = if mapping.name.trim().is_empty() {
                Some(NAME_REQUIRED)
            } else {
                None
            };
            let name_field = Input::new(&self.name_input)
                .aria_label("名称")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(9.))
                .rounded(px(4.))
                .bg(style.input_bg)
                .border_color(style.input_border)
                .text_color(style.text)
                .text_size(px(TEXT_SIZE));
            let name_field = crate::api::kit::Styled::h(name_field, px(CONTROL_HEIGHT));
            let path_field = Input::new(&self.path_input)
                .aria_label("架构文件或 URL")
                .cleanable(false)
                .focus_bordered(false)
                .w_full()
                .px(px(9.))
                .rounded(px(4.))
                .bg(style.input_bg)
                .border_color(style.input_border)
                .text_color(style.text)
                .text_size(px(TEXT_SIZE));
            let path_field = crate::api::kit::Styled::h(path_field, px(CONTROL_HEIGHT));

            let version_state = Rc::clone(&self.state);
            let version_weak = weak.clone();
            let version_click = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                version_state.borrow_mut().version_menu_open = true;
                let _ = version_weak.update(cx, |_, cx| cx.notify());
            };
            let version_label_now = version_label(&mapping.schema_version);
            let mut detail = div()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(471.))
                .h(px(540.))
                .child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .top(px(10.))
                        .w(px(90.))
                        .h(px(CONTROL_HEIGHT))
                        .flex()
                        .items_center()
                        .text_size(px(TEXT_SIZE))
                        .line_height(px(TEXT_LINE_HEIGHT))
                        .text_color(style.text)
                        .child(LABEL_NAME),
                )
                .child(
                    div()
                        .id("settings-json-schema-name-input-wrap")
                        .test_support()
                        .absolute()
                        .left(px(100.))
                        .top(px(10.))
                        .w(px(350.))
                        .h(px(CONTROL_HEIGHT))
                        .child(name_field),
                );
            if let Some(error) = name_error {
                detail = detail.child(
                    div()
                        .id("settings-json-schema-name-error")
                        .aria_label(error)
                        .test_support()
                        .absolute()
                        .left(px(100.))
                        .top(px(40.))
                        .text_size(px(12.))
                        .line_height(px(15.))
                        .text_color(style.error)
                        .child(error),
                );
            }
            detail = detail
                .child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .top(px(62.))
                        .w(px(120.))
                        .h(px(CONTROL_HEIGHT))
                        .flex()
                        .items_center()
                        .text_size(px(TEXT_SIZE))
                        .line_height(px(TEXT_LINE_HEIGHT))
                        .text_color(style.text)
                        .child(LABEL_SCHEMA),
                )
                .child(
                    div()
                        .id("settings-json-schema-path-input-wrap")
                        .test_support()
                        .absolute()
                        .left(px(135.))
                        .top(px(62.))
                        .w(px(315.))
                        .h(px(CONTROL_HEIGHT))
                        .child(path_field),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .top(px(104.))
                        .w(px(90.))
                        .h(px(CONTROL_HEIGHT))
                        .flex()
                        .items_center()
                        .text_size(px(TEXT_SIZE))
                        .line_height(px(TEXT_LINE_HEIGHT))
                        .text_color(style.text)
                        .child(LABEL_VERSION),
                )
                .child(
                    div()
                        .id("settings-json-schema-version-combo")
                        .aria_label(version_label_now)
                        .test_support()
                        .absolute()
                        .left(px(100.))
                        .top(px(104.))
                        .w(px(200.))
                        .h(px(CONTROL_HEIGHT))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(style.input_border)
                        .bg(style.input_bg)
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(9.))
                        .cursor_pointer()
                        .on_click(version_click)
                        .child(
                            div()
                                .text_size(px(TEXT_SIZE))
                                .text_color(style.text)
                                .child(version_label_now),
                        )
                        .child(div().child(controls::external_link_arrow(style.scope_icon))),
                );
            // Patterns section
            let patterns = mapping.patterns.clone();
            let mut patterns_panel = vec![
                div()
                    .absolute()
                    .left(px(10.))
                    .top(px(146.))
                    .text_size(px(TEXT_SIZE))
                    .line_height(px(TEXT_LINE_HEIGHT))
                    .text_color(style.text)
                    .child("映射:")
                    .into_any_element(),
                widgets::icon_button(
                    "settings-json-schema-pattern-add",
                    "添加映射",
                    widgets::PLUS_SVG,
                    100.,
                    142.,
                    24.,
                    24.,
                    13.,
                    true,
                    style,
                    {
                        let state = Rc::clone(&self.state);
                        let weak = weak.clone();
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            state.borrow_mut().kind_menu_open = true;
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }
                    },
                ),
                widgets::icon_button(
                    "settings-json-schema-pattern-remove",
                    "移除映射",
                    widgets::MINUS_SVG,
                    126.,
                    142.,
                    24.,
                    24.,
                    13.,
                    selected_pattern.is_some(),
                    style,
                    {
                        let state = Rc::clone(&self.state);
                        let weak = weak.clone();
                        let sync_name = self.name_input.clone();
                        let sync_path = self.path_input.clone();
                        let sync_pattern = self.pattern_input.clone();
                        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                            {
                                let mut s = state.borrow_mut();
                                let selected_pattern = s.selected_pattern;
                                if let Some(mapping) = s.selected_mapping_mut()
                                    && let Some(pattern) = selected_pattern
                                    && pattern < mapping.patterns.len()
                                {
                                    mapping.patterns.remove(pattern);
                                }
                                s.selected_pattern = None;
                            }
                            sync_selected_inputs(
                                &state,
                                &sync_name,
                                &sync_path,
                                &sync_pattern,
                                window,
                                cx,
                            );
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }
                    },
                ),
            ];
            if patterns.is_empty() {
                patterns_panel.push(widgets::empty_state_at(
                    "settings-json-schema-patterns-empty",
                    EMPTY_PATTERNS,
                    10.,
                    170.,
                    450.,
                    120.,
                    style,
                ));
            } else {
                for (index, item) in patterns.iter().enumerate() {
                    let prefix = kind_prefix(&item.kind);
                    let display_path = if item.kind == "Directory" && item.path.is_empty() {
                        "[项目目录]".to_string()
                    } else {
                        item.path.clone()
                    };
                    let label = format!("{prefix}{display_path}");
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    let sync_name = self.name_input.clone();
                    let sync_path = self.path_input.clone();
                    let sync_pattern = self.pattern_input.clone();
                    let idx = index;
                    let row = widgets::list_row(
                        format!("settings-json-schema-pattern-row-{index}"),
                        10.,
                        170. + ROW_HEIGHT * index as f32,
                        450.,
                        ROW_HEIGHT,
                        selected_pattern == Some(index),
                        true,
                        style,
                        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                            state.borrow_mut().selected_pattern = Some(idx);
                            sync_selected_inputs(
                                &state,
                                &sync_name,
                                &sync_path,
                                &sync_pattern,
                                window,
                                cx,
                            );
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        },
                        vec![
                            div()
                                .pl(px(4.))
                                .text_size(px(TEXT_SIZE))
                                .line_height(px(TEXT_LINE_HEIGHT))
                                .text_color(style.text)
                                .whitespace_nowrap()
                                .child(label)
                                .into_any_element(),
                        ],
                    );
                    patterns_panel.push(row);
                }
                let has_pattern = selected_pattern.is_some();
                let pattern_field = Input::new(&self.pattern_input)
                    .aria_label("映射路径")
                    .cleanable(false)
                    .focus_bordered(false)
                    .w_full()
                    .px(px(8.))
                    .rounded(px(4.))
                    .bg(style.input_bg)
                    .border_color(style.input_border)
                    .text_color(style.text)
                    .text_size(px(TEXT_SIZE));
                let pattern_field = crate::api::kit::Styled::h(pattern_field, px(CONTROL_HEIGHT));
                patterns_panel.push(
                    div()
                        .id("settings-json-schema-pattern-input-wrap")
                        .test_support()
                        .absolute()
                        .left(px(10.))
                        .top(px(170. + ROW_HEIGHT * patterns.len() as f32 + 6.))
                        .w(px(450.))
                        .h(px(CONTROL_HEIGHT))
                        .when(!has_pattern, |this| this.opacity(0.5))
                        .child(pattern_field)
                        .into_any_element(),
                );
            }
            patterns_panel.push(
                div()
                    .absolute()
                    .left(px(10.))
                    .top(px(360.))
                    .w(px(450.))
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(style.text_secondary)
                    .child(HINT_PATTERNS)
                    .into_any_element(),
            );
            for element in patterns_panel {
                detail = detail.child(element);
            }
            if version_menu_open {
                let mut menu_children = Vec::new();
                for (i, value) in VERSION_VALUES.iter().enumerate() {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    let selected_value = mapping.schema_version == *value;
                    let value = *value;
                    let element = div()
                        .id(format!("settings-json-schema-version-{value}"))
                        .aria_label(version_label(value))
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(ROW_HEIGHT * i as f32))
                        .w(px(200.))
                        .h(px(ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .rounded(px(3.))
                        .when(selected_value, |this| this.bg(style.row_selected_bg))
                        .when(!selected_value, |this| {
                            this.hover(|hover| hover.bg(style.row_hover_bg))
                        })
                        .cursor_pointer()
                        .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            {
                                let mut s = state.borrow_mut();
                                if let Some(m) = s.selected_mapping_mut() {
                                    m.schema_version = value.to_string();
                                }
                                s.version_menu_open = false;
                            }
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        })
                        .text_size(px(TEXT_SIZE))
                        .line_height(px(TEXT_LINE_HEIGHT))
                        .text_color(style.text)
                        .child(version_label(value));
                    menu_children.push(element.into_any_element());
                }
                detail = detail.child(
                    div()
                        .id("settings-json-schema-version-menu")
                        .test_support()
                        .absolute()
                        .left(px(100.))
                        .top(px(104. + CONTROL_HEIGHT))
                        .w(px(200.))
                        .h(px(ROW_HEIGHT * VERSION_VALUES.len() as f32))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(style.menu_border)
                        .bg(style.menu_bg)
                        .occlude()
                        .children(menu_children),
                );
            }
            if kind_menu_open {
                let labels = [
                    ("File", "添加文件"),
                    ("Pattern", "添加文件路径模式"),
                    ("Directory", "添加目录"),
                ];
                let mut menu_children = Vec::new();
                for (i, (kind, label)) in labels.iter().enumerate() {
                    let state = Rc::clone(&self.state);
                    let weak = weak.clone();
                    let sync_name = self.name_input.clone();
                    let sync_path = self.path_input.clone();
                    let sync_pattern = self.pattern_input.clone();
                    let kind = kind.to_string();
                    let element = div()
                        .id(format!("settings-json-schema-kind-{}", kind.to_lowercase()))
                        .aria_label(*label)
                        .test_support()
                        .absolute()
                        .left(px(0.))
                        .top(px(ROW_HEIGHT * i as f32))
                        .w(px(220.))
                        .h(px(ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .hover(|hover| hover.bg(style.row_hover_bg))
                        .cursor_pointer()
                        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                            {
                                let mut s = state.borrow_mut();
                                if let Some(mapping) = s.selected_mapping_mut() {
                                    mapping.patterns.push(PatternItem {
                                        path: String::new(),
                                        kind: kind.clone(),
                                    });
                                    s.selected_pattern = Some(mapping.patterns.len() - 1);
                                }
                                s.kind_menu_open = false;
                            }
                            sync_selected_inputs(
                                &state,
                                &sync_name,
                                &sync_path,
                                &sync_pattern,
                                window,
                                cx,
                            );
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        })
                        .text_size(px(TEXT_SIZE))
                        .line_height(px(TEXT_LINE_HEIGHT))
                        .text_color(style.text)
                        .child(*label);
                    menu_children.push(element.into_any_element());
                }
                detail = detail.child(
                    div()
                        .id("settings-json-schema-kind-menu")
                        .test_support()
                        .absolute()
                        .left(px(100.))
                        .top(px(170.))
                        .w(px(220.))
                        .h(px(ROW_HEIGHT * 3.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(style.menu_border)
                        .bg(style.menu_bg)
                        .occlude()
                        .children(menu_children),
                );
            }
            detail.into_any_element()
        } else {
            div()
                .id("settings-json-schema-detail-no-selection")
                .aria_label(EMPTY_DETAIL_NO_SELECTION)
                .test_support()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(471.))
                .h(px(540.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(TEXT_SIZE))
                .line_height(px(TEXT_LINE_HEIGHT))
                .text_color(style.text)
                .child(EMPTY_DETAIL_NO_SELECTION)
                .into_any_element()
        };
        div()
            .id("settings-json-schema-page")
            .aria_label(node.title.clone())
            .test_support()
            .relative()
            .w(px(596.))
            .h(px(540.))
            .child(
                div()
                    .id("settings-json-schema-master")
                    .test_support()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(124.))
                    .h(px(540.))
                    .children(master_children),
            )
            .child(
                div()
                    .id("settings-json-schema-divider")
                    .test_support()
                    .absolute()
                    .left(px(124.))
                    .top(px(0.))
                    .w(px(1.))
                    .h(px(540.))
                    .bg(style.border),
            )
            .child(
                div()
                    .id("settings-json-schema-detail")
                    .test_support()
                    .absolute()
                    .left(px(125.))
                    .top(px(0.))
                    .w(px(471.))
                    .h(px(540.))
                    .child(right),
            )
            .into_any_element()
    }

    fn debug_input(&self, _host: &SettingsPagesHost, field: &str) -> Option<Entity<InputState>> {
        match field {
            "name" | "name_input" => Some(self.name_input.clone()),
            "path" | "schema_path" | "schema" => Some(self.path_input.clone()),
            "pattern" | "pattern_path" | "pattern_input" => Some(self.pattern_input.clone()),
            _ => None,
        }
    }

    fn debug_value(&self, _host: &SettingsPagesHost, field: &str) -> Option<String> {
        let state = self.state.borrow();
        match field {
            "selected" => state.selected.map(|index| index.to_string()),
            "len" | "count" => Some(state.mappings.len().to_string()),
            "name" => state.selected_mapping().map(|m| m.name.clone()),
            "schema_path" => state.selected_mapping().map(|m| m.schema_path.clone()),
            "schema_version" => state.selected_mapping().map(|m| m.schema_version.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_validation_and_unique_names_match_idea_rules() {
        assert!(validate_mappings_storage(&json!([])).is_ok());
        assert!(validate_mappings_storage(&json!({})).is_err());
        assert!(
            validate_mappings_storage(&json!([{"name": "a", "schema_version": "SCHEMA_4"}]))
                .is_ok()
        );
        assert!(
            validate_mappings_storage(&json!([{"name": "a", "schema_version": "bogus"}])).is_err()
        );
        let mut state = InnerState {
            mappings: vec![Mapping::new("新建架构".into())],
            baseline: Vec::new(),
            selected: None,
            selected_pattern: None,
            version_menu_open: false,
            kind_menu_open: false,
            settings: None,
            project: None,
            window: None,
            name_mirror: String::new(),
            syncing: false,
        };
        assert_eq!(state.unique_name("新建架构"), "新建架构 2");
        state.mappings.push(Mapping::new("新建架构 2".into()));
        assert_eq!(state.unique_name("新建架构"), "新建架构 3");
    }

    #[test]
    fn path_normalization_and_validation() {
        assert_eq!(normalize_schema_path(" a\\b\\ "), "a/b");
        assert_eq!(normalize_schema_path("http://x/y"), "http://x/y");
        assert!(valid_url("http://example.com/schema.json"));
        assert!(!valid_url("http://"));
        assert!(!valid_url("http://exa mple.com"));
    }
}
