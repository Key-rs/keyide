//! Application-scoped editor presentation settings consumed by the workbench.

use std::{cell::RefCell, rc::Rc};

use crate::api::kit::{
    App, Font, FontFallbacks, FontFeatures, FontWeight, Global, SharedString, Styled, font, px,
};
use crate::settings::pages::editor_code_style_page::{
    DEFAULT_RIGHT_MARGIN, affects_editor_columns, observe_editor_columns,
};
use crate::settings::schema::{CODE_VISION_AUTHORS_KEY, CODE_VISION_USAGES_KEY};
use keyide_platform::serde::{Deserialize, Serialize};
use keyide_platform::serde_json::{Value, from_value};
use keyide_platform::settings::{
    SettingKey, SettingScope, SettingsError, SettingsService, SettingsSubscription,
};

macro_rules! key {
    ($suffix:literal) => {
        keyide_platform::product_settings_key_prefix!($suffix)
    };
}

pub(crate) const FONT_KEY: &str = key!("editor.font.typography");
const LINE_NUMBERS: &str = key!("editor.general.appearance.show_line_numbers");
const WHITESPACE: &str = key!("editor.general.appearance.show_whitespaces");
const RIGHT_MARGIN: &str = key!("editor.general.appearance.right_margin");
const INDENT_GUIDES: &str = key!("editor.general.appearance.show_indent_guides");
const GUTTER_ICONS: &str = key!("editor.general.gutter-icons.show_gutter_icons");
const SHOW_TAB_ICON: &str = key!("editor.general.tabs.show_file_icon_in_tabs");
const SHOW_TAB_CLOSE: &str = key!("editor.general.tabs.show_close_button");
const TAB_CLOSE_ON_RIGHT: &str = key!("editor.general.tabs.close_tab_button_on_the_right");
const SORT_TABS: &str = key!("editor.general.tabs.sort_tabs_alphabetically");
const CODE_VISION_USAGES: &str = CODE_VISION_USAGES_KEY;
const CODE_VISION_AUTHORS: &str = CODE_VISION_AUTHORS_KEY;
const APP: SettingScope = SettingScope::Application;
const BOOLS: [(&str, bool); 11] = [
    (CODE_VISION_USAGES, true),
    (CODE_VISION_AUTHORS, true),
    (LINE_NUMBERS, true),
    (WHITESPACE, false),
    (RIGHT_MARGIN, true),
    (INDENT_GUIDES, true),
    (GUTTER_ICONS, true),
    (SHOW_TAB_ICON, true),
    (SHOW_TAB_CLOSE, true),
    (TAB_CLOSE_ON_RIGHT, true),
    (SORT_TABS, false),
];

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(crate = "keyide_platform::serde")]
pub(crate) struct EditorFont {
    pub family: String,
    pub fallback: String,
    pub size: f32,
    pub line_spacing: f32,
    pub letter_spacing: f32,
    pub ligatures: bool,
    pub regular_weight: u16,
    pub bold_weight: u16,
}

impl EditorFont {
    pub fn defaults(family: String) -> Self {
        Self {
            family,
            fallback: String::new(),
            size: 13.,
            line_spacing: 1.2,
            letter_spacing: 0.,
            ligatures: false,
            regular_weight: 400,
            bold_weight: 700,
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.family.trim().is_empty()
            || self.fallback == self.family
            || !(4. ..=40.).contains(&self.size)
            || !(0.6..=3.).contains(&self.line_spacing)
            || !(-0.5..=1.).contains(&self.letter_spacing)
            || ![self.regular_weight, self.bold_weight]
                .into_iter()
                .all(|weight| (100..=900).contains(&weight) && weight % 100 == 0)
        {
            return Err("Invalid editor font preferences".to_string());
        }
        Ok(())
    }

    pub fn font(&self, bold: bool) -> Font {
        let mut selected = font(SharedString::from(self.family.clone()));
        selected.weight = FontWeight(f32::from(if bold {
            self.bold_weight
        } else {
            self.regular_weight
        }));
        if !self.ligatures {
            selected.features = FontFeatures::disable_ligatures();
        }
        if !self.fallback.is_empty() {
            selected.fallbacks = Some(FontFallbacks::from_fonts(vec![self.fallback.clone()]));
        }
        selected
    }

    pub fn style<T: Styled>(&self, element: T, bold: bool) -> T {
        element
            .font(self.font(bold))
            .text_size(px(self.size))
            .line_height(px(self.size * self.line_spacing))
    }
}

fn font_key() -> SettingKey<Option<EditorFont>> {
    SettingKey::new(FONT_KEY, "core", APP, None::<EditorFont>)
        .with_validator(|value| value.as_ref().map_or(Ok(()), EditorFont::validate))
}

pub(crate) fn register(service: &SettingsService) -> Result<(), SettingsError> {
    if !service.is_registered(FONT_KEY) {
        service.register(&font_key())?;
    }
    for (key, default) in BOOLS {
        if !service.is_registered(key) {
            service.register_raw(key, "core", APP, Value::Bool(default), |value| {
                value
                    .is_boolean()
                    .then_some(())
                    .ok_or_else(|| "Expected a boolean".into())
            })?;
        }
    }
    Ok(())
}

pub(crate) fn load_font(service: &SettingsService) -> Option<EditorFont> {
    service.get_in(&font_key(), APP).ok().flatten().flatten()
}

fn affects_application_presentation(key: &str) -> bool {
    key == FONT_KEY || BOOLS.iter().any(|(candidate, _)| *candidate == key)
}

pub(crate) fn affects_presentation(key: &str) -> bool {
    affects_application_presentation(key) || affects_editor_columns(key)
}

#[derive(Clone)]
pub(crate) struct AppliedFont {
    pub font: Font,
    pub size: f32,
    pub pitch: f32,
}

impl From<EditorFont> for AppliedFont {
    fn from(setting: EditorFont) -> Self {
        Self {
            font: setting.font(false),
            size: setting.size,
            pitch: setting.size * setting.line_spacing,
        }
    }
}

#[derive(Clone)]
pub(crate) struct EditorPreferences {
    pub font: Option<Rc<AppliedFont>>,
    pub line_numbers: bool,
    pub whitespace: bool,
    pub right_margin: bool,
    pub indent_guides: bool,
    pub gutter_icons: bool,
    pub show_tab_icon: bool,
    pub show_tab_close: bool,
    pub tab_close_on_right: bool,
    pub sort_tabs: bool,
    pub code_vision_usages: bool,
    pub code_vision_authors: bool,
}

impl Default for EditorPreferences {
    fn default() -> Self {
        Self {
            font: None,
            line_numbers: true,
            whitespace: false,
            right_margin: true,
            indent_guides: true,
            gutter_icons: true,
            show_tab_icon: true,
            show_tab_close: true,
            tab_close_on_right: true,
            sort_tabs: false,
            code_vision_usages: true,
            code_vision_authors: true,
        }
    }
}

impl EditorPreferences {
    fn set(&mut self, key: &str, value: Option<&Value>) {
        let flag = value.and_then(Value::as_bool);
        match key {
            FONT_KEY => {
                self.font = value
                    .and_then(|value| from_value::<EditorFont>(value.clone()).ok())
                    .map(|font| Rc::new(font.into()))
            }
            LINE_NUMBERS => self.line_numbers = flag.unwrap_or(true),
            WHITESPACE => self.whitespace = flag.unwrap_or(false),
            RIGHT_MARGIN => self.right_margin = flag.unwrap_or(true),
            INDENT_GUIDES => self.indent_guides = flag.unwrap_or(true),
            GUTTER_ICONS => self.gutter_icons = flag.unwrap_or(true),
            SHOW_TAB_ICON => self.show_tab_icon = flag.unwrap_or(true),
            SHOW_TAB_CLOSE => self.show_tab_close = flag.unwrap_or(true),
            TAB_CLOSE_ON_RIGHT => self.tab_close_on_right = flag.unwrap_or(true),
            SORT_TABS => self.sort_tabs = flag.unwrap_or(false),
            CODE_VISION_USAGES => self.code_vision_usages = flag.unwrap_or(true),
            CODE_VISION_AUTHORS => self.code_vision_authors = flag.unwrap_or(true),
            _ => {}
        }
    }
}

/// Logical editor columns. A coincident right margin and guide draw once.
#[derive(Clone)]
pub(crate) struct GuideColumns {
    visual_guides: Option<Rc<[u16]>>,
    right_margin: Option<u16>,
}

impl Default for GuideColumns {
    fn default() -> Self {
        Self {
            visual_guides: None,
            right_margin: Some(DEFAULT_RIGHT_MARGIN),
        }
    }
}

impl GuideColumns {
    fn new(right_margin: u16, mut visual_guides: Vec<u16>) -> Self {
        visual_guides.retain(|&column| column != 0);
        visual_guides.sort_unstable();
        visual_guides.dedup();
        Self {
            right_margin: (right_margin != 0
                && visual_guides.binary_search(&right_margin).is_err())
            .then_some(right_margin),
            visual_guides: (!visual_guides.is_empty()).then(|| visual_guides.into()),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.visual_guides.is_none() && self.right_margin.is_none()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = u16> + '_ {
        self.visual_guides
            .as_deref()
            .unwrap_or_default()
            .iter()
            .copied()
            .chain(self.right_margin)
    }
}

/// Owned by the editor session bound to the matching settings service.
/// Only the initial bind and settings changes resolve persisted schemes.
#[derive(Default)]
pub(crate) struct GuidePreferences {
    observed: Option<ObservedGuideColumns>,
}

struct ObservedGuideColumns {
    columns: Rc<RefCell<GuideColumns>>,
    _subscription: SettingsSubscription,
}

impl GuidePreferences {
    pub(crate) fn new(service: &SettingsService, has_project: bool) -> Result<Self, String> {
        let columns = Rc::new(RefCell::new(GuideColumns::default()));
        let observed = Rc::clone(&columns);
        let subscription = observe_editor_columns(service, has_project, move |margin, guides| {
            *observed.borrow_mut() = GuideColumns::new(margin, guides);
        })?;
        Ok(Self {
            observed: Some(ObservedGuideColumns {
                columns,
                _subscription: subscription,
            }),
        })
    }

    pub(crate) fn columns(&self, show_guides: bool) -> GuideColumns {
        if !show_guides {
            return GuideColumns {
                visual_guides: None,
                right_margin: None,
            };
        }
        self.observed
            .as_ref()
            .map_or_else(GuideColumns::default, |observed| {
                observed.columns.borrow().clone()
            })
    }
}

struct RuntimePreferences {
    application: keyide_platform::Application,
    values: Rc<RefCell<EditorPreferences>>,
    _subscription: SettingsSubscription,
}

impl Global for RuntimePreferences {}

pub(crate) fn current(cx: &mut App) -> EditorPreferences {
    let Some(application) = crate::host::current_application(cx) else {
        return EditorPreferences::default();
    };
    let service = application.settings_service();
    if let Some(runtime) = cx.try_global::<RuntimePreferences>()
        && std::ptr::eq(runtime.application.settings_service(), service)
    {
        return runtime.values.borrow().clone();
    }
    // SettingsService decodes from disk. Editor rendering uses a subscribed cache instead.
    let mut initial = EditorPreferences {
        font: load_font(service).map(|font| Rc::new(font.into())),
        ..EditorPreferences::default()
    };
    for (key, _) in BOOLS {
        let value = service.get_raw_in(key, APP).ok().flatten();
        initial.set(key, value.as_ref());
    }
    let values = Rc::new(RefCell::new(initial.clone()));
    let observed = Rc::clone(&values);
    let application_settings = service.clone();
    let subscription = service.subscribe(move |event| {
        if event.scope == APP && affects_application_presentation(&event.key) {
            // On reset/import the event can carry an effective or enveloped
            // value, not the persisted value of the application layer.
            let value = application_settings
                .get_raw_in(&event.key, APP)
                .ok()
                .flatten();
            observed.borrow_mut().set(&event.key, value.as_ref());
        }
    });
    cx.set_global(RuntimePreferences {
        application,
        values,
        _subscription: subscription,
    });
    initial
}
