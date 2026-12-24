use crate::api::design::Settings;
use crate::api::kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, TestSupportExt as _, Window, div, px,
};
use crate::settings::ui::SettingsPageChrome;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsService};

use super::form::elem_id;
use super::owned_page::{OwnedPage, OwnedPageState};
use super::raw_keys::{RawKeySet, RawKeySpec};
use super::{PageInitContext, SettingsPageModule, SettingsPagesHost, tr_bundle, widgets};

const PAGE: &str = "editor.general.gutter-icons";
const PREFIX: &str = keyide_platform::product_settings_key_prefix!("editor.general.gutter-icons");
const SHOW: &str = "show_gutter_icons";
const LABEL_KEY: &str = "checkbox.show.gutter.icons";

struct GutterIconsPage {
    settings: Option<SettingsService>,
    keys: RawKeySet,
    register_error: Option<String>,
    saved: bool,
    draft: bool,
}

pub(super) fn init_page(
    _window: &mut Window,
    cx: &mut Context<SettingsPagesHost>,
    init: &PageInitContext,
) -> impl SettingsPageModule<SettingsPagesHost> {
    let settings = init.settings.clone();
    let keys = RawKeySet::new(PREFIX).bool(SHOW, SettingScope::Application, true);
    let register_error = keys.register(settings.as_ref()).err();
    let saved = load_show(&keys, settings.as_ref());
    OwnedPage::new(cx, |_| GutterIconsPage {
        settings,
        keys,
        register_error,
        saved,
        draft: saved,
    })
}

fn show_key(keys: &RawKeySet) -> &RawKeySpec {
    keys.spec(SHOW).expect("gutter visibility key is declared")
}

fn load_show(keys: &RawKeySet, settings: Option<&SettingsService>) -> bool {
    let spec = show_key(keys);
    // Application settings must not inherit project or workspace overrides.
    settings
        .and_then(|settings| settings.get_raw_in(&spec.key, spec.scope).ok().flatten())
        .as_ref()
        .unwrap_or(&spec.default)
        .as_bool()
        .expect("gutter visibility is a boolean")
}

impl OwnedPageState for GutterIconsPage {
    const PAGE_ID: &'static str = PAGE;
    const KEY_PREFIX: &'static str = PREFIX;
    const CUSTOM_CHROME: bool = true;

    fn chrome(&self, _: &Settings, _: &mut Context<Self>) -> SettingsPageChrome {
        SettingsPageChrome {
            toolbar: None,
            owns_scrolling: true,
        }
    }

    fn is_dirty(&self, _: &App) -> bool {
        self.draft != self.saved
    }

    fn validate(&self, _: &App) -> Result<(), String> {
        self.register_error.clone().map_or(Ok(()), Err)
    }

    fn build_updates(&self, cx: &App) -> Vec<(String, SettingScope, Value)> {
        if !self.is_dirty(cx) {
            return Vec::new();
        }
        let key = show_key(&self.keys);
        vec![(key.key.clone(), key.scope, Value::Bool(self.draft))]
    }

    fn mark_saved(&mut self, _: &App) {
        self.saved = self.draft;
    }

    fn discard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.saved = load_show(&self.keys, self.settings.as_ref());
        self.draft = self.saved;
        cx.notify();
    }

    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let message = tr_bundle(cx, "messages.ApplicationBundle", LABEL_KEY);
        let label = if message.as_ref() == LABEL_KEY {
            "Show gutter icons".to_owned()
        } else {
            message.replace('&', "")
        };
        div()
            .id(elem_id(PAGE, "page"))
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .mx(px(16.))
            .mt(px(9.))
            .mb(px(16.))
            .child(widgets::checkbox_row(
                elem_id(PAGE, SHOW),
                label,
                0.,
                0.,
                self.draft,
                true,
                style,
                cx.listener(|page, _, _, cx| {
                    page.draft = !page.draft;
                    cx.notify();
                }),
            ))
            // The renderer does not supply configurable marker descriptors. The
            // list stays blank, as it does in the reference with no providers.
            .child(
                div()
                    .id(elem_id(PAGE, "list"))
                    .test_support()
                    .absolute()
                    .top(px(22.))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .border_1()
                    .border_color(style.border),
            )
            .into_any_element()
    }
}
