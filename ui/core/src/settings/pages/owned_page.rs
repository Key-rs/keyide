//! Connects a self-contained GPUI page to the settings window lifecycle.

use crate::api::kit::component::input::InputState;
use crate::api::kit::{
    AnyElement, App, AppContext as _, Context, Entity, Subscription, WeakEntity, Window,
};
use crate::design::Settings;
use crate::settings::ui::tree::TreeNode;
use crate::settings::ui::{SettingsPageChrome, SettingsView};
use keyide_platform::application::Application;
use keyide_platform::serde_json::Value;
use keyide_platform::settings::{SettingScope, SettingsChanged};

use super::{SettingsPageModule, SettingsPagesHost};

type Updates = Vec<(String, SettingScope, Value)>;

pub(super) trait OwnedPageState: Sized + 'static {
    const PAGE_ID: &'static str;
    const FACTORY_KEY: &'static str = Self::PAGE_ID;
    const KEY_PREFIX: &'static str;
    const CONTENT_WIDTH: Option<f32> = None;
    const CUSTOM_CHROME: bool = false;
    const RELOAD_ON_SETTINGS_CHANGE: bool = false;

    fn chrome(&self, _style: &Settings, _cx: &mut Context<Self>) -> SettingsPageChrome {
        SettingsPageChrome::default()
    }

    fn input_entities(&self) -> Vec<Entity<InputState>> {
        Vec::new()
    }
    fn is_dirty(&self, cx: &App) -> bool;
    fn validate(&self, _cx: &App) -> Result<(), String> {
        Ok(())
    }
    fn build_updates(&self, cx: &App) -> Updates;
    fn mark_saved(&mut self, cx: &App);
    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn after_apply(
        &mut self,
        _application: Option<&Application>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.mark_saved(cx);
        Ok(())
    }
    fn render(&self, style: &Settings, cx: &mut Context<Self>) -> AnyElement;
}

pub(super) struct OwnedPage<S> {
    state: Entity<S>,
    _notify_host: Subscription,
}

impl<S: OwnedPageState> OwnedPage<S> {
    pub(super) fn new(
        cx: &mut Context<SettingsPagesHost>,
        build: impl FnOnce(&mut Context<S>) -> S,
    ) -> Self {
        let state = cx.new(build);
        let notify_host = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            _notify_host: notify_host,
        }
    }

    pub(super) fn state(&self) -> &Entity<S> {
        &self.state
    }
}

impl<S: OwnedPageState> SettingsPageModule<SettingsPagesHost> for OwnedPage<S> {
    fn page_id(&self) -> &'static str {
        S::PAGE_ID
    }

    fn factory_key(&self) -> &'static str {
        S::FACTORY_KEY
    }

    fn key_prefix(&self) -> &'static str {
        S::KEY_PREFIX
    }

    fn content_width(&self) -> Option<f32> {
        S::CONTENT_WIDTH
    }

    fn chrome(&self, style: &Settings, cx: &mut Context<SettingsPagesHost>) -> SettingsPageChrome {
        if S::CUSTOM_CHROME {
            self.state.update(cx, |state, cx| state.chrome(style, cx))
        } else {
            SettingsPageChrome::default()
        }
    }

    fn input_entities(&self, _host: &SettingsPagesHost, cx: &App) -> Vec<Entity<InputState>> {
        self.state.read(cx).input_entities()
    }

    fn is_dirty(&self, _host: &SettingsPagesHost, cx: &App) -> bool {
        self.state.read(cx).is_dirty(cx)
    }

    fn validate(&self, _host: &SettingsPagesHost, cx: &App) -> Result<(), String> {
        self.state.read(cx).validate(cx)
    }

    fn build_updates(&self, _host: &SettingsPagesHost, cx: &App) -> Updates {
        self.state.read(cx).build_updates(cx)
    }

    fn mark_saved(&mut self, _host: &mut SettingsPagesHost, cx: &mut Context<SettingsPagesHost>) {
        self.state.update(cx, |state, cx| state.mark_saved(cx));
    }

    fn discard(
        &mut self,
        _host: &mut SettingsPagesHost,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
    ) {
        self.state.update(cx, |state, cx| state.discard(window, cx));
    }

    fn on_settings_changed(
        &mut self,
        _host: &mut SettingsPagesHost,
        window: &mut Window,
        cx: &mut Context<SettingsPagesHost>,
        events: &[SettingsChanged],
    ) {
        if S::RELOAD_ON_SETTINGS_CHANGE
            && events.iter().any(|event| self.owns_key(&event.key))
            && !self.state.read(cx).is_dirty(cx)
        {
            self.state.update(cx, |page, cx| page.discard(window, cx));
        }
    }

    fn after_apply(
        &mut self,
        _host: &mut SettingsPagesHost,
        application: Option<&Application>,
        cx: &mut Context<SettingsPagesHost>,
    ) -> Result<(), String> {
        self.state
            .update(cx, |state, cx| state.after_apply(application, cx))
    }

    fn render(
        &self,
        _host: &SettingsPagesHost,
        _node: &TreeNode,
        style: &Settings,
        cx: &mut Context<SettingsPagesHost>,
    ) -> AnyElement {
        self.state.update(cx, |state, cx| state.render(style, cx))
    }
}

pub(super) fn show_message<T: 'static>(
    view: &WeakEntity<SettingsView>,
    message: &str,
    cx: &mut Context<T>,
) {
    let _ = view.update(cx, |view, cx| {
        view.set_message(Some(message.to_owned()), false);
        cx.notify();
    });
    cx.notify();
}
