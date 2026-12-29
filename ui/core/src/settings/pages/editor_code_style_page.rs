//! Code Style (preferences.sourceCode): the two tabs edit the selected scheme, not the page scope.

use std::collections::BTreeMap;

use crate::api::kit::component::Icon;
use crate::api::kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use crate::api::kit::prelude::FluentBuilder as _;
use crate::api::kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity, FontWeight,
    InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    px,
};
use crate::api::settings::ui::controls;
use crate::design::{Settings, current_header};
use keyide_platform::regex_support::Regex;
use keyide_platform::serde::{Deserialize, Serialize};
use keyide_platform::serde_json::{Value, from_value, json};
use keyide_platform::settings::{SettingScope, SettingsService, SettingsSubscription};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::raw_keys::RawKeySet;
use super::widgets::{self, DialogButtonSpec, MenuItem};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost};

const PAGE: &str = "editor.code-style";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.code-style");
const DEFAULT_SCHEME: &str = "default_scheme";
const PROJECT_SCHEME: &str = "project_scheme";
const IDE_SCHEMES: &str = "ide_schemes";
const CONFIG: &str = "code_style_config";
const DEFAULT_NAME: &str = "Default";
const APPLICATION: SettingScope = SettingScope::Application;
const PROJECT: SettingScope = SettingScope::Project;
const MAX_COLUMN: u16 = 1000;
pub(crate) const DEFAULT_RIGHT_MARGIN: u16 = 120;
const WIDTH: f32 = 596.;
const HEIGHT: f32 = 540.;
const SCHEME_X: f32 = 51.;
const SCHEME_WIDTH: f32 = 194.;
const COLUMN_X: f32 = 90.;
const WARNING_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#000" fill-rule="evenodd" d="M6.7 2.5a1.5 1.5 0 0 1 2.6 0l5.5 10a1.4 1.4 0 0 1-1.2 2H2.4a1.4 1.4 0 0 1-1.2-2zm.55 3v4h1.5v-4zm0 5.25v1.5h1.5v-1.5z"/></svg>"##;

const PATTERNS: usize = 0;
const OFF: usize = 1;
const ON: usize = 2;
const MARGIN: usize = 3;
const GUIDES: usize = 4;
type Texts = [SharedString; 5];
type Values = BTreeMap<String, Value>;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde")]
enum Separator {
    #[serde(rename = "\n")]
    Unix,
    #[serde(rename = "\r\n")]
    Windows,
    #[serde(rename = "\r")]
    ClassicMac,
}

const SEPARATORS: [(&str, &str, Option<Separator>); 4] = [
    ("system", "取决于系统", None),
    ("unix", r"Unix 和 macOS (\n)", Some(Separator::Unix)),
    ("windows", r"Windows (\r\n)", Some(Separator::Windows)),
    (
        "classic-mac",
        r"Classic Mac OS (\r)",
        Some(Separator::ClassicMac),
    ),
];

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
struct Options {
    do_not_format: Vec<String>,
    formatter_tags_enabled: bool,
    formatter_off_tag: String,
    formatter_on_tag: String,
    formatter_tags_accept_regexp: bool,
    autodetect_indents: bool,
    line_separator: Option<Separator>,
    right_margin: u16,
    visual_guides: Vec<u16>,
    wrap_when_typing_reaches_right_margin: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            do_not_format: Vec::new(),
            formatter_tags_enabled: true,
            formatter_off_tag: "@formatter:off".into(),
            formatter_on_tag: "@formatter:on".into(),
            formatter_tags_accept_regexp: false,
            autodetect_indents: true,
            line_separator: None,
            right_margin: DEFAULT_RIGHT_MARGIN,
            visual_guides: Vec::new(),
            wrap_when_typing_reaches_right_margin: false,
        }
    }
}

impl Options {
    fn validate(&self) -> Result<(), String> {
        if self.right_margin > MAX_COLUMN {
            return Err(column_error(&self.right_margin.to_string()));
        }
        if let Some(invalid) = self.visual_guides.iter().find(|&&guide| guide > MAX_COLUMN) {
            return Err(column_error(&invalid.to_string()));
        }
        self.validate_markers()
    }

    fn validate_markers(&self) -> Result<(), String> {
        if self.formatter_tags_enabled && self.formatter_tags_accept_regexp {
            for (label, marker) in [
                ("关", &self.formatter_off_tag),
                ("开", &self.formatter_on_tag),
            ] {
                if Regex::new(marker).is_err() {
                    return Err(format!("{label}: 无效的正则表达式"));
                }
            }
        }
        Ok(())
    }

    fn texts(&self) -> Texts {
        [
            self.do_not_format.join(";").into(),
            self.formatter_off_tag.clone().into(),
            self.formatter_on_tag.clone().into(),
            self.right_margin.to_string().into(),
            self.visual_guides
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(", ")
                .into(),
        ]
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Scheme {
    Project,
    Default,
    Named(String),
}

impl Scheme {
    fn label(&self) -> &str {
        match self {
            Self::Project => "项目",
            Self::Default => "默认",
            Self::Named(name) => name,
        }
    }

    fn suffix(&self) -> &str {
        if *self == Self::Project {
            "项目"
        } else {
            "IDE"
        }
    }

    fn item_id(&self) -> String {
        match self {
            Self::Project => id("scheme-project"),
            Self::Default => id("scheme-default"),
            Self::Named(name) => id(&format!("scheme-ide-{name}")),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "keyide_platform::serde", default)]
struct Config {
    use_per_project_settings: bool,
    preferred_project_code_style: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            use_per_project_settings: false,
            preferred_project_code_style: DEFAULT_NAME.into(),
        }
    }
}

fn raw_keys() -> RawKeySet {
    RawKeySet::new(PREFIX)
        .value(
            DEFAULT_SCHEME,
            APPLICATION,
            json!(Options::default()),
            validate_options,
        )
        .value(
            PROJECT_SCHEME,
            PROJECT,
            json!(Options::default()),
            validate_options,
        )
        .value(IDE_SCHEMES, APPLICATION, json!({}), |value| {
            let schemes = value.as_object().ok_or("需要方案对象")?;
            for (name, options) in schemes {
                if name.trim().is_empty() || name == DEFAULT_NAME {
                    return Err("无效的 IDE 方案名称".into());
                }
                validate_options(options)?;
            }
            Ok(())
        })
        .value(CONFIG, PROJECT, json!(Config::default()), |value| {
            if !value.is_object() {
                return Err("需要配置对象".into());
            }
            let config: Config = from_value(value.clone()).map_err(|error| error.to_string())?;
            if config.preferred_project_code_style.trim().is_empty() {
                return Err("名称不得为空".into());
            }
            Ok(())
        })
}

fn validate_options(value: &Value) -> Result<(), String> {
    if !value.is_object() {
        return Err("需要方案对象".into());
    }
    let options: Options = from_value(value.clone()).map_err(|error| error.to_string())?;
    options.validate()
}

struct Saved {
    schemes: BTreeMap<Scheme, Options>,
    config: Config,
}

impl Saved {
    fn load(keys: &RawKeySet, service: Option<&SettingsService>) -> Self {
        // Do not use the merged effective value: a key in another layer must never replace a scheme.
        let read = |field: &str| {
            let spec = keys.spec(field).expect("registered code style field");
            service
                .and_then(|service| service.get_raw_in(&spec.key, spec.scope).ok().flatten())
                .unwrap_or_else(|| spec.default.clone())
        };
        let read_options = |field| from_value(read(field)).unwrap_or_default();
        let mut schemes = BTreeMap::from([
            (Scheme::Default, read_options(DEFAULT_SCHEME)),
            (Scheme::Project, read_options(PROJECT_SCHEME)),
        ]);
        let named: BTreeMap<String, Options> = from_value(read(IDE_SCHEMES)).unwrap_or_default();
        schemes.extend(
            named
                .into_iter()
                .map(|(name, options)| (Scheme::Named(name), options)),
        );
        for options in schemes.values_mut() {
            options.do_not_format.sort_unstable();
        }
        Self {
            schemes,
            config: from_value(read(CONFIG)).unwrap_or_default(),
        }
    }

    fn selected(&self, has_project: bool) -> Scheme {
        if has_project && self.config.use_per_project_settings {
            return Scheme::Project;
        }
        if self.config.preferred_project_code_style != DEFAULT_NAME {
            let preferred = Scheme::Named(self.config.preferred_project_code_style.clone());
            if self.schemes.contains_key(&preferred) {
                return preferred;
            }
        }
        Scheme::Default
    }

    fn values(&self) -> Values {
        let named: BTreeMap<_, _> = self
            .schemes
            .iter()
            .filter_map(|(scheme, options)| match scheme {
                Scheme::Named(name) => Some((name, options)),
                _ => None,
            })
            .collect();
        BTreeMap::from([
            (DEFAULT_SCHEME.into(), json!(self.schemes[&Scheme::Default])),
            (PROJECT_SCHEME.into(), json!(self.schemes[&Scheme::Project])),
            (IDE_SCHEMES.into(), json!(named)),
            (CONFIG.into(), json!(self.config)),
        ])
    }

    fn drafts(&self) -> BTreeMap<Scheme, Draft> {
        self.schemes
            .iter()
            .map(|(scheme, options)| (scheme.clone(), Draft::from(options.clone())))
            .collect()
    }
}

fn setting_field(key: &str) -> Option<&str> {
    key.strip_prefix(PREFIX)?.strip_prefix('.')
}

pub(crate) fn affects_editor_columns(key: &str) -> bool {
    matches!(
        setting_field(key),
        Some(DEFAULT_SCHEME | PROJECT_SCHEME | IDE_SCHEMES | CONFIG)
    )
}

/// Load the same saved scheme as the settings page, then keep the workbench
/// up to date from this project's store, not the shared bus's event payload.
pub(crate) fn observe_editor_columns(
    service: &SettingsService,
    has_project: bool,
    update: impl Fn(u16, Vec<u16>) + 'static,
) -> Result<SettingsSubscription, String> {
    let keys = raw_keys();
    keys.register(Some(service))?;
    let scoped = service.clone();
    let update = move || {
        let mut saved = Saved::load(&keys, Some(&scoped));
        let scheme = saved.selected(has_project);
        let options = saved
            .schemes
            .remove(&scheme)
            .expect("selected scheme exists");
        update(options.right_margin, options.visual_guides);
    };
    update();
    // Application and project services share a bus. Project events can
    // concern another window, so resolution always uses our scoped store.
    Ok(service.subscribe(move |event| {
        let scope = match setting_field(&event.key) {
            Some(DEFAULT_SCHEME | IDE_SCHEMES) => APPLICATION,
            Some(PROJECT_SCHEME | CONFIG) if has_project => PROJECT,
            _ => return,
        };
        if event.scope == scope {
            update();
        }
    }))
}

fn column_error(text: &str) -> String {
    format!("值 '{text}' 超出范围 0..{MAX_COLUMN}")
}

fn column(text: &str) -> Result<u16, String> {
    text.trim()
        .parse::<u16>()
        .ok()
        .filter(|number| *number <= MAX_COLUMN)
        .ok_or_else(|| column_error(text))
}

fn guides(text: &str) -> Result<Vec<u16>, String> {
    if text.trim().is_empty() {
        Ok(Vec::new())
    } else {
        text.split(',').map(column).collect()
    }
}

fn patterns(text: &str) -> Vec<&str> {
    let mut result: Vec<_> = text
        .split(';')
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty())
        .collect();
    result.sort_unstable();
    result
}

struct Draft {
    options: Options,
    text: Texts,
    accept_regexp: bool,
}

impl From<Options> for Draft {
    fn from(options: Options) -> Self {
        Self {
            text: options.texts(),
            accept_regexp: options.formatter_tags_accept_regexp,
            options,
        }
    }
}

impl Draft {
    fn resolve(&self, text: &Texts) -> Result<Options, String> {
        let enabled = self.options.formatter_tags_enabled;
        // Empty text keeps the old marker; whitespace remains a literal marker.
        let marker = |index: usize, fallback: &str| {
            if enabled && !text[index].is_empty() {
                text[index].to_string()
            } else {
                fallback.to_owned()
            }
        };
        Ok(Options {
            right_margin: column(&text[MARGIN])?,
            visual_guides: guides(&text[GUIDES])?,
            do_not_format: patterns(&text[PATTERNS])
                .into_iter()
                .map(str::to_owned)
                .collect(),
            formatter_tags_enabled: enabled,
            formatter_off_tag: marker(OFF, &self.options.formatter_off_tag),
            formatter_on_tag: marker(ON, &self.options.formatter_on_tag),
            formatter_tags_accept_regexp: if enabled {
                self.accept_regexp
            } else {
                self.options.formatter_tags_accept_regexp
            },
            autodetect_indents: self.options.autodetect_indents,
            line_separator: self.options.line_separator,
            wrap_when_typing_reaches_right_margin: self
                .options
                .wrap_when_typing_reaches_right_margin,
        })
    }

    fn changed_from(&self, options: &Options, text: &Texts) -> bool {
        let enabled = self.options.formatter_tags_enabled;
        let markers_changed = if enabled {
            self.accept_regexp != options.formatter_tags_accept_regexp
                || text[OFF].as_ref() != options.formatter_off_tag.as_str()
                || text[ON].as_ref() != options.formatter_on_tag.as_str()
        } else {
            // Disabled marker inputs are ignored, but a copied scheme includes its stored markers.
            self.options.formatter_tags_accept_regexp != options.formatter_tags_accept_regexp
                || self.options.formatter_off_tag != options.formatter_off_tag
                || self.options.formatter_on_tag != options.formatter_on_tag
        };
        enabled != options.formatter_tags_enabled
            || markers_changed
            || self.options.autodetect_indents != options.autodetect_indents
            || self.options.line_separator != options.line_separator
            || self.options.wrap_when_typing_reaches_right_margin
                != options.wrap_when_typing_reaches_right_margin
            || column(&text[MARGIN]) != Ok(options.right_margin)
            || guides(&text[GUIDES]).as_deref() != Ok(options.visual_guides.as_slice())
            || patterns(&text[PATTERNS])
                .into_iter()
                .ne(options.do_not_format.iter().map(String::as_str))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Formatter,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Scheme,
    LineSeparator,
    Actions,
}

#[derive(Clone, Copy)]
enum SchemeAction {
    CopyToProject,
    CopyToIde,
    Duplicate,
    Rename,
    Restore,
    Delete,
}

impl SchemeAction {
    fn menu_item(self) -> (&'static str, &'static str) {
        match self {
            Self::CopyToProject => ("copy-to-project", "复制项目..."),
            Self::CopyToIde => ("copy-to-ide", "复制到 IDE…"),
            Self::Duplicate => ("duplicate", "复制…"),
            Self::Rename => ("rename", "重命名…"),
            Self::Restore => ("restore-defaults", "恢复默认设置"),
            Self::Delete => ("delete", "删除…"),
        }
    }

    fn needs_name(self) -> bool {
        matches!(self, Self::CopyToIde | Self::Duplicate | Self::Rename)
    }

    fn title(self) -> &'static str {
        match self {
            Self::CopyToProject => "将设置复制到项目",
            Self::CopyToIde => "复制到 IDE",
            Self::Duplicate => "复制方案",
            Self::Rename => "重命名方案",
            Self::Restore => "恢复默认设置",
            Self::Delete => "删除方案",
        }
    }
}

struct CodeStylePage {
    keys: RawKeySet,
    settings: Option<SettingsService>,
    register_error: Option<String>,
    has_project: bool,
    window: AnyWindowHandle,
    saved: Saved,
    drafts: BTreeMap<Scheme, Draft>,
    scheme: Scheme,
    config: Config,
    tab: Tab,
    menu: Option<Menu>,
    action: Option<SchemeAction>,
    action_error: Option<String>,
    expanded: bool,
    inputs: [Entity<InputState>; 5],
    expanded_input: Entity<TextareaState>,
    name_input: Entity<InputState>,
    // Apply cannot access the window from its transaction callback. Until inputs can be
    // reconciled, distinguish the on-screen pre-Apply text from subsequent user edits.
    saved_input_text: Option<Texts>,
    _subscriptions: Vec<Subscription>,
}

pub(super) fn init_page(
    window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    OwnedPage::new(cx, |cx| {
        let keys = raw_keys();
        let settings = init.settings.clone();
        let register_error = keys.register(settings.as_ref()).err();
        let saved = Saved::load(&keys, settings.as_ref());
        let has_project = init.project.is_some();
        let scheme = saved.selected(has_project);
        let drafts = saved.drafts();
        let inputs = drafts[&scheme]
            .text
            .clone()
            .map(|text| cx.new(|cx| InputState::new(window, cx).default_value(text)));
        let name_input = cx.new(|cx| InputState::new(window, cx));
        let expanded_input = cx.new(|cx| TextareaState::new(window, cx).rows(4));
        let mut subscriptions: Vec<_> = inputs
            .iter()
            .map(|input| {
                cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
            })
            .collect();
        subscriptions.push(cx.subscribe_in(
            &name_input,
            window,
            |page: &mut CodeStylePage, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    page.action_error = None;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    page.finish_action(window, cx);
                    cx.notify();
                }
                _ => {}
            },
        ));
        subscriptions.push(
            cx.subscribe(&expanded_input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        );
        CodeStylePage {
            keys,
            settings,
            register_error,
            has_project,
            window: window.window_handle(),
            config: saved.config.clone(),
            saved,
            drafts,
            scheme,
            tab: Tab::General,
            menu: None,
            action: None,
            action_error: None,
            expanded: false,
            inputs,
            expanded_input,
            name_input,
            saved_input_text: None,
            _subscriptions: subscriptions,
        }
    })
}

fn id(suffix: &str) -> String {
    elem_id(PAGE, suffix)
}

impl CodeStylePage {
    fn active(&self) -> &Draft {
        &self.drafts[&self.scheme]
    }

    fn active_mut(&mut self) -> &mut Draft {
        self.drafts
            .get_mut(&self.scheme)
            .expect("selected scheme exists")
    }

    fn input_texts(&self, cx: &App) -> Texts {
        let mut text = self.inputs.each_ref().map(|input| input.read(cx).value());
        if self.expanded {
            text[PATTERNS] = self
                .expanded_input
                .read(cx)
                .value()
                .replace('\n', ";")
                .into();
        }
        text
    }

    fn texts(&self, cx: &App) -> Texts {
        let mut text = self.input_texts(cx);
        if let Some(old) = &self.saved_input_text {
            for (index, field) in text.iter_mut().enumerate() {
                if *field == old[index] {
                    *field = self.active().text[index].clone();
                }
            }
        }
        text
    }

    fn show_texts(&mut self, text: Texts, window: &mut Window, cx: &mut Context<Self>) {
        self.saved_input_text = None;
        for (input, text) in self.inputs.iter().zip(&text) {
            if input.read(cx).value() != *text {
                input.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
            }
        }
        if self.expanded {
            let expanded = text[PATTERNS].replace(';', "\n");
            if self.expanded_input.read(cx).value().as_ref() != expanded.as_str() {
                self.expanded_input
                    .update(cx, |input, cx| input.set_value(expanded, window, cx));
            }
        }
    }

    fn change_scheme(&mut self, scheme: Scheme, window: &mut Window, cx: &mut Context<Self>) {
        self.active_mut().text = self.texts(cx);
        self.select_scheme(scheme, window, cx);
    }

    fn select_scheme(&mut self, scheme: Scheme, window: &mut Window, cx: &mut Context<Self>) {
        self.config.use_per_project_settings = scheme == Scheme::Project;
        match &scheme {
            Scheme::Default => self.config.preferred_project_code_style = DEFAULT_NAME.into(),
            Scheme::Named(name) => self.config.preferred_project_code_style.clone_from(name),
            Scheme::Project => {}
        }
        self.scheme = scheme;
        self.show_texts(self.active().text.clone(), window, cx);
    }

    fn toggle_expanded(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.texts(cx);
        self.expanded = !self.expanded;
        self.show_texts(text, window, cx);
        if self.expanded {
            self.expanded_input
                .update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.inputs[PATTERNS].update(cx, |input, cx| input.focus(window, cx));
        }
    }

    fn resolve(&self, cx: &App) -> Result<Saved, String> {
        let active_text = self.texts(cx);
        let schemes = self
            .drafts
            .iter()
            .map(|(scheme, draft)| {
                draft
                    .resolve(if *scheme == self.scheme {
                        &active_text
                    } else {
                        &draft.text
                    })
                    .map(|options| (scheme.clone(), options))
                    .map_err(|error| format!("{} ({}): {error}", scheme.label(), scheme.suffix()))
            })
            .collect::<Result<_, _>>()?;
        Ok(Saved {
            schemes,
            config: self.config.clone(),
        })
    }

    fn actions(&self, cx: &App) -> Vec<SchemeAction> {
        let mut actions = Vec::new();
        match self.scheme {
            Scheme::Project => actions.push(SchemeAction::CopyToIde),
            Scheme::Default | Scheme::Named(_) => {
                if self.has_project {
                    actions.push(SchemeAction::CopyToProject);
                }
                actions.push(SchemeAction::Duplicate);
            }
        }
        match self.scheme {
            Scheme::Default
                if self
                    .active()
                    .changed_from(&Options::default(), &self.texts(cx)) =>
            {
                actions.push(SchemeAction::Restore);
            }
            Scheme::Named(_) => actions.extend([SchemeAction::Rename, SchemeAction::Delete]),
            _ => {}
        }
        actions
    }

    fn start_action(&mut self, action: SchemeAction, window: &mut Window, cx: &mut Context<Self>) {
        self.action_error = None;
        self.action = Some(action);
        if action.needs_name() {
            let initial = match (action, &self.scheme) {
                (SchemeAction::Rename, Scheme::Named(name)) => name.clone(),
                _ => String::new(),
            };
            self.name_input.update(cx, |input, cx| {
                input.set_value(initial, window, cx);
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        }
    }

    fn proposed_name(&self, action: SchemeAction, cx: &App) -> Result<String, &'static str> {
        let typed = self.name_input.read(cx).value();
        let name = typed.trim();
        if name.is_empty() {
            return Err("名称不得为空");
        }
        if name == DEFAULT_NAME
            || self.drafts.keys().any(|scheme| {
                matches!(scheme, Scheme::Named(existing) if existing == name)
                    && !(matches!(action, SchemeAction::Rename) && *scheme == self.scheme)
            })
        {
            return Err("名称已被使用。请更改为唯一名称。");
        }
        Ok(name.to_owned())
    }

    fn finish_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.action else { return };
        let destination = match action {
            SchemeAction::CopyToProject => Scheme::Project,
            SchemeAction::Restore | SchemeAction::Delete => Scheme::Default,
            _ => match self.proposed_name(action, cx) {
                Ok(name) => Scheme::Named(name),
                Err(error) => {
                    self.action_error = Some(error.into());
                    return;
                }
            },
        };
        self.active_mut().text = self.texts(cx);
        let source = self.scheme.clone();
        match action {
            SchemeAction::CopyToProject | SchemeAction::CopyToIde | SchemeAction::Duplicate => {
                let draft = self.active();
                let options = match draft.resolve(&draft.text) {
                    Ok(options) => options,
                    Err(error) => {
                        self.action_error = Some(error);
                        return;
                    }
                };
                self.drafts
                    .insert(destination.clone(), Draft::from(options));
            }
            SchemeAction::Rename => {
                let draft = self.drafts.remove(&source).expect("selected scheme exists");
                self.drafts.insert(destination.clone(), draft);
            }
            SchemeAction::Restore => {
                self.drafts
                    .insert(Scheme::Default, Draft::from(Options::default()));
            }
            SchemeAction::Delete => {
                self.drafts.remove(&source);
            }
        }
        self.select_scheme(destination, window, cx);
        self.action = None;
        self.action_error = None;
    }
}

impl OwnedPageState for CodeStylePage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        self.inputs
            .iter()
            .chain([&self.name_input])
            .cloned()
            .collect()
    }

    fn is_dirty(&self, cx: &App) -> bool {
        if self.config != self.saved.config || self.drafts.len() != self.saved.schemes.len() {
            return true;
        }
        let active_text = self.texts(cx);
        self.drafts.iter().any(|(scheme, draft)| {
            self.saved.schemes.get(scheme).is_none_or(|options| {
                draft.changed_from(
                    options,
                    if *scheme == self.scheme {
                        &active_text
                    } else {
                        &draft.text
                    },
                )
            })
        })
    }

    fn validate(&self, cx: &App) -> Result<(), String> {
        if let Some(error) = &self.register_error {
            return Err(error.clone());
        }
        if self.is_dirty(cx) {
            for (scheme, options) in self.resolve(cx)?.schemes {
                options.validate_markers().map_err(|error| {
                    format!("{} ({}): {error}", scheme.label(), scheme.suffix())
                })?;
            }
        }
        Ok(())
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty(cx) {
            return Vec::new();
        }
        self.resolve(cx).map_or_else(
            |_| Vec::new(),
            |saved| {
                self.keys
                    .build_updates(&saved.values(), &self.saved.values())
            },
        )
    }

    fn mark_saved(&mut self, cx: &App) {
        if self.is_dirty(cx)
            && let Ok(saved) = self.resolve(cx)
        {
            let input = self.input_texts(cx);
            self.drafts = saved.drafts();
            self.saved_input_text = (input != self.active().text).then_some(input);
            self.saved = saved;
        }
    }

    fn after_apply(
        &mut self,
        _: Option<&keyide_platform::application::Application>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.mark_saved(cx);
        if self.saved_input_text.is_some() {
            let window = self.window;
            cx.spawn(async move |state, cx| {
                let _ = cx.update_window(window, |_, window, cx| {
                    let _ = state.update(cx, |page, cx| {
                        if page.saved_input_text.is_some() {
                            let text = page.texts(cx);
                            page.show_texts(text, window, cx);
                            cx.notify();
                        }
                    });
                });
            })
            .detach();
        }
        Ok(())
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.saved = Saved::load(&self.keys, self.settings.as_ref());
        self.scheme = self.saved.selected(self.has_project);
        self.config = self.saved.config.clone();
        self.drafts = self.saved.drafts();
        self.menu = None;
        self.action = None;
        self.action_error = None;
        self.expanded = false;
        self.show_texts(self.active().text.clone(), window, cx);
        cx.notify();
    }

    fn render(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let indent_warning = self.active().options.autodetect_indents;
        let tabs_top = if indent_warning { 80. } else { 44. };
        let panel_top = tabs_top + 51.;
        div()
            .id(id("page"))
            .test_support()
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .child(self.scheme_bar(s, cx))
            .when(indent_warning, |root| root.child(self.warning(s, cx)))
            .child(self.tabs(tabs_top, s, cx))
            .child(match self.tab {
                Tab::General => self.general(panel_top, s, cx),
                Tab::Formatter => self.formatter(panel_top, s, cx),
            })
            .when_some(self.menu, |root, menu| {
                root.child(self.render_menu(menu, panel_top, s, cx))
            })
            .when_some(self.action, |root, action| {
                root.child(self.render_dialog(action, s, cx))
            })
            .into_any_element()
    }
}

impl CodeStylePage {
    fn scheme_bar(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let named = matches!(self.scheme, Scheme::Named(_));
        div()
            .absolute()
            .top_0()
            .left_0()
            .h(px(28.))
            .flex()
            .items_center()
            .child(div().w(px(SCHEME_X)).child(controls::label("方案:", s)))
            .child(
                div()
                    .when(!named, |combo| combo.font_weight(FontWeight::BOLD))
                    .child(controls::combo_box(
                        id("scheme-combo"),
                        self.scheme.label().to_owned(),
                        Some(self.scheme.suffix().into()),
                        SCHEME_WIDTH,
                        true,
                        s,
                        cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Scheme, cx)),
                    )),
            )
            .child(
                div()
                    .id(id("scheme-actions"))
                    .test_support()
                    .aria_label("方案操作")
                    .ml(px(4.))
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|style| style.bg(s.row_hover_bg))
                    .on_click(cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Actions, cx)))
                    .child(controls::actions_gear_icon(s.icon)),
            )
            .into_any_element()
    }

    fn warning(&self, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(id("warning"))
            .test_support()
            .absolute()
            .top(px(45.))
            .left_0()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                Icon::default()
                    .data(WARNING_SVG)
                    .size(px(16.))
                    .text_color(widgets::hsla(0xF2C55C)),
            )
            .child(controls::label("设置可能被 缩进检测 重写", s))
            .child(
                div()
                    .id(id("warning-disable"))
                    .test_support()
                    .aria_label("禁用")
                    .text_size(px(widgets::TEXT_SIZE))
                    .text_color(s.link)
                    .cursor_pointer()
                    .hover(|style| style.text_color(s.link_hover))
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.active_mut().options.autodetect_indents = false;
                        cx.notify();
                    }))
                    .child("禁用"),
            )
            .into_any_element()
    }

    fn tabs(&self, top: f32, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let selection =
            current_header(cx).map_or(s.row_selected_bg, |header| header.tab_selected_bg_focused);
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(top))
            .h(px(35.))
            .border_b_1()
            .border_color(s.border)
            .flex()
            .gap(px(5.))
            .children(
                [
                    (Tab::General, "tab-general", "常规", 60.),
                    (Tab::Formatter, "tab-formatter", "格式化程序", 75.),
                ]
                .map(|(tab, field, label, width)| {
                    let selected = self.tab == tab;
                    div()
                        .id(id(field))
                        .test_support()
                        .aria_label(label)
                        .w(px(width))
                        .h(px(28.))
                        .rounded(px(5.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(selected, |button| {
                            button
                                .bg(selection)
                                .border_1()
                                .border_color(s.row_selected_border)
                        })
                        .when(!selected, |button| {
                            button.hover(|style| style.bg(s.row_hover_bg))
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.tab = tab;
                            page.menu = None;
                            cx.notify();
                        }))
                        .child(controls::label(label, s))
                }),
            )
            .into_any_element()
    }

    fn general(&self, top: f32, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let options = &self.active().options;
        let separator_label = SEPARATORS
            .iter()
            .find(|(_, _, value)| *value == options.line_separator)
            .map_or(SEPARATORS[0].1, |(_, label, _)| *label);
        let label = |field, text, y| {
            widgets::label_box(id(field), text, 0., y, COLUMN_X - 7., 28., s, s.text, 13.)
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(top))
            .h(px(188.))
            .child(label("line-separator-label", "行分隔符:", 0.))
            .child(widgets::combo_at(
                id("line-separator"),
                separator_label,
                None,
                COLUMN_X,
                0.,
                194.,
                true,
                s,
                cx.listener(|page, _, _, cx| page.toggle_menu(Menu::LineSeparator, cx)),
            ))
            .child(widgets::secondary_label(
                id("line-separator-hint"),
                "已应用到新文件",
                COLUMN_X,
                32.,
                220.,
                15.,
                s,
            ))
            .child(label("right-margin-label", "强制换行位置:", 59.))
            .child(
                div()
                    .absolute()
                    .left(px(COLUMN_X))
                    .top(px(59.))
                    .w(px(60.))
                    .child(field_input(
                        &self.inputs[MARGIN],
                        "right-margin",
                        "强制换行位置",
                        true,
                        s,
                    )),
            )
            .child(widgets::label_box(
                id("right-margin-unit"),
                "列",
                COLUMN_X + 67.,
                59.,
                20.,
                28.,
                s,
                s.text,
                13.,
            ))
            .child(widgets::checkbox_row(
                id("wrap-on-typing"),
                "键入时换行",
                COLUMN_X + 97.,
                65.,
                options.wrap_when_typing_reaches_right_margin,
                true,
                s,
                cx.listener(|page, _, _, cx| {
                    let wrap = &mut page
                        .active_mut()
                        .options
                        .wrap_when_typing_reaches_right_margin;
                    *wrap = !*wrap;
                    cx.notify();
                }),
            ))
            .child(label("visual-guides-label", "视觉参考线:", 99.))
            .child(
                div()
                    .absolute()
                    .left(px(COLUMN_X))
                    .top(px(99.))
                    .w(px(194.))
                    .child(field_input(
                        &self.inputs[GUIDES],
                        "visual-guides",
                        "视觉参考线",
                        true,
                        s,
                    )),
            )
            .child(widgets::label_box(
                id("visual-guides-unit"),
                "列",
                COLUMN_X + 201.,
                99.,
                20.,
                28.,
                s,
                s.text,
                13.,
            ))
            .child(widgets::secondary_label(
                id("visual-guides-hint"),
                "指定一条参考线(80)或多条(80、120)",
                COLUMN_X,
                132.,
                330.,
                15.,
                s,
            ))
            .child(widgets::checkbox_row(
                id("autodetect-indents"),
                "检测并使用现有的文件缩进进行编辑",
                0.,
                164.,
                options.autodetect_indents,
                true,
                s,
                cx.listener(|page, _, _, cx| {
                    let detect = &mut page.active_mut().options.autodetect_indents;
                    *detect = !*detect;
                    cx.notify();
                }),
            ))
            .into_any_element()
    }

    fn formatter(&self, top: f32, s: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let enabled = self.active().options.formatter_tags_enabled;
        let extra = if self.expanded { 78. } else { 0. };
        let expand = div()
            .id(id("patterns-expand"))
            .test_support()
            .aria_label(if self.expanded {
                "收起模式编辑器"
            } else {
                "展开模式编辑器"
            })
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(cx.listener(|page, _, window, cx| page.toggle_expanded(window, cx)))
            .child(controls::expand_arrows(s.icon));
        let editor = if self.expanded {
            div()
                .relative()
                .child(
                    div().id(id("patterns-multiline")).test_support().child(
                        Textarea::new(&self.expanded_input)
                            .aria_label("每行一个文件名模式")
                            .h(px(106.))
                            .w_full()
                            .bg(s.input_bg)
                            .border_color(s.input_border)
                            .text_color(s.text)
                            .text_size(px(13.)),
                    ),
                )
                .child(div().absolute().top(px(4.)).right(px(7.)).child(expand))
                .into_any_element()
        } else {
            field_input(&self.inputs[PATTERNS], "patterns", "不设置格式", true, s)
                .suffix(expand)
                .into_any_element()
        };
        let marker_color = if enabled { s.text } else { s.text_disabled };
        let marker = |field, text, index, y| {
            div()
                .absolute()
                .left(px(24.))
                .top(px(y + extra))
                .flex()
                .items_center()
                .gap(px(7.))
                .child(
                    div()
                        .w(px(20.))
                        .text_size(px(13.))
                        .text_color(marker_color)
                        .child(text),
                )
                .child(div().w(px(198.)).child(field_input(
                    &self.inputs[index],
                    field,
                    text,
                    enabled,
                    s,
                )))
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(top))
            .h(px(205. + extra))
            .child(widgets::label_box(
                id("do-not-format-label"),
                "不设置格式:",
                0.,
                0.,
                COLUMN_X - 7.,
                28.,
                s,
                s.text,
                13.,
            ))
            .child(
                div()
                    .absolute()
                    .left(px(COLUMN_X))
                    .right_0()
                    .top_0()
                    .child(editor),
            )
            .child(
                div()
                    .absolute()
                    .left(px(COLUMN_X))
                    .top(px(34. + extra))
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .text_color(s.text_secondary)
                    .child("使用 ")
                    .child(
                        div()
                            .id(id("patterns-hint-link"))
                            .test_support()
                            .aria_label("glob 模式")
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .text_color(s.link)
                            .cursor_pointer()
                            .hover(|style| style.text_color(s.link_hover))
                            .on_click(|_, _, cx| {
                                cx.open_url("https://en.wikipedia.org/wiki/Glob_(programming)")
                            })
                            .child("glob 模式")
                            .child(controls::external_link_arrow(s.icon)),
                    )
                    .child("指定文件名模式和目录"),
            )
            .child(widgets::checkbox_row(
                id("tags-enabled"),
                "在代码注释中使用标记打开/关闭格式化程序",
                0.,
                71. + extra,
                enabled,
                true,
                s,
                cx.listener(|page, _, _, cx| {
                    let enabled = &mut page.active_mut().options.formatter_tags_enabled;
                    *enabled = !*enabled;
                    cx.notify();
                }),
            ))
            .child(marker("off-input", "关:", OFF, 100.))
            .child(marker("on-input", "开:", ON, 140.))
            .child(widgets::checkbox_row(
                id("regex-accept"),
                "在格式化程序标记中启用正则表达式",
                24.,
                180. + extra,
                self.active().accept_regexp,
                enabled,
                s,
                cx.listener(|page, _, _, cx| {
                    let accept = &mut page.active_mut().accept_regexp;
                    *accept = !*accept;
                    cx.notify();
                }),
            ))
            .into_any_element()
    }

    fn toggle_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = (self.menu != Some(menu)).then_some(menu);
        cx.notify();
    }

    fn render_menu(
        &self,
        menu: Menu,
        panel_top: f32,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let popup_id = id("menu");
        let popup = match menu {
            Menu::Scheme => {
                let mut schemes: Vec<_> = self
                    .drafts
                    .keys()
                    .filter(|&scheme| self.has_project || *scheme != Scheme::Project)
                    .cloned()
                    .collect();
                schemes.sort_by(|left, right| match (left, right) {
                    (Scheme::Named(l), Scheme::Named(r)) => {
                        l.to_lowercase().cmp(&r.to_lowercase()).then(l.cmp(r))
                    }
                    _ => left.cmp(right),
                });
                let items = schemes
                    .iter()
                    .map(|scheme| MenuItem {
                        id: scheme.item_id(),
                        label: format!("{}  {}", scheme.label(), scheme.suffix()),
                        selected: *scheme == self.scheme,
                    })
                    .collect();
                let weak = cx.weak_entity();
                widgets::popup_menu(
                    popup_id,
                    items,
                    SCHEME_X,
                    28.,
                    SCHEME_WIDTH,
                    s,
                    move |i, window, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            if schemes[i] != page.scheme {
                                page.change_scheme(schemes[i].clone(), window, cx);
                            }
                            page.menu = None;
                            cx.notify();
                        });
                    },
                )
            }
            Menu::LineSeparator => {
                let items = SEPARATORS
                    .iter()
                    .map(|(field, label, value)| MenuItem {
                        id: id(&format!("line-separator-{field}")),
                        label: (*label).into(),
                        selected: *value == self.active().options.line_separator,
                    })
                    .collect();
                let weak = cx.weak_entity();
                widgets::popup_menu(
                    popup_id,
                    items,
                    COLUMN_X,
                    panel_top + 28.,
                    194.,
                    s,
                    move |i, _, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.active_mut().options.line_separator = SEPARATORS[i].2;
                            page.menu = None;
                            cx.notify();
                        });
                    },
                )
            }
            Menu::Actions => {
                let actions = self.actions(cx);
                let items = actions
                    .iter()
                    .map(|action| {
                        let (field, label) = action.menu_item();
                        MenuItem {
                            id: id(field),
                            label: label.into(),
                            selected: false,
                        }
                    })
                    .collect();
                let weak = cx.weak_entity();
                widgets::popup_menu(
                    popup_id,
                    items,
                    SCHEME_X + SCHEME_WIDTH + 4.,
                    28.,
                    154.,
                    s,
                    move |i, window, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.menu = None;
                            page.start_action(actions[i], window, cx);
                            cx.notify();
                        });
                    },
                )
            }
        };
        div()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .left_0()
            .child(widgets::popup_backdrop(
                id("menu-backdrop"),
                WIDTH,
                HEIGHT,
                cx.listener(|page, _, _, cx| {
                    page.menu = None;
                    cx.notify();
                }),
            ))
            .child(popup)
            .into_any_element()
    }

    fn render_dialog(
        &self,
        action: SchemeAction,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut contents = Vec::new();
        if action.needs_name() {
            contents.push(
                div()
                    .absolute()
                    .left(px(16.))
                    .right(px(16.))
                    .top(px(43.))
                    .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                        if event.keystroke.key == "escape" {
                            page.action = None;
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .child(field_input(
                        &self.name_input,
                        "scheme-name",
                        "方案名称",
                        true,
                        s,
                    ))
                    .into_any_element(),
            );
        } else {
            let message = match action {
                SchemeAction::CopyToProject => {
                    format!("使用 {} 的值覆盖项目设置?", self.scheme.label())
                }
                SchemeAction::Restore => {
                    "将所有代码样式设置更改为默认值? 您对方案进行的更改将丢失。".into()
                }
                SchemeAction::Delete => format!("是否要删除“{}”方案?", self.scheme.label()),
                _ => unreachable!(),
            };
            contents.push(widgets::comment_block(
                id("action-message"),
                message,
                16.,
                45.,
                388.,
                38.,
                s,
            ));
        }
        let error = self.action_error.as_deref().or_else(|| {
            if action.needs_name() && !self.name_input.read(cx).value().trim().is_empty() {
                self.proposed_name(action, cx).err()
            } else {
                None
            }
        });
        let ok = match action {
            SchemeAction::Delete => "删除",
            SchemeAction::Restore => "还原",
            _ => "确定",
        };
        contents.extend(widgets::dialog_footer(
            420.,
            146.,
            error,
            DialogButtonSpec::new(id("action-ok"), ok, true, true),
            DialogButtonSpec::new(id("action-cancel"), "取消", true, false),
            s,
            cx.listener(|page, _, window, cx| {
                page.finish_action(window, cx);
                cx.notify();
            }),
            cx.listener(|page, _, _, cx| {
                page.action = None;
                cx.notify();
            }),
        ));
        widgets::dialog_shell(
            id("dialog-layer"),
            id("scheme-dialog"),
            WIDTH,
            HEIGHT,
            (WIDTH - 420.) / 2.,
            112.,
            420.,
            146.,
            Some(action.title()),
            s,
            cx.listener(|page, _: &ClickEvent, _, cx| {
                page.action = None;
                cx.notify();
            }),
            contents,
        )
    }
}

fn field_input(
    input: &Entity<InputState>,
    field: &str,
    label: &str,
    enabled: bool,
    s: &Settings,
) -> Input {
    Input::new(input)
        .id(id(field))
        .accessibility_id(id(field))
        .aria_label(label.to_owned())
        .cleanable(false)
        .focus_bordered(false)
        .disabled(!enabled)
        .w_full()
        .px(px(8.))
        .rounded(px(4.))
        .bg(s.input_bg)
        .border_color(if enabled {
            s.input_border
        } else {
            s.menu_border
        })
        .text_color(if enabled { s.text } else { s.text_disabled })
        .text_size(px(13.))
        .h(px(28.))
}
