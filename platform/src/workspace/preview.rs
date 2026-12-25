//! Reload policy for browser and embedded preview providers. A subscription belongs to one open preview.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::Project;
use crate::bus::Subscription;
use crate::document::{DocumentEvent, DocumentEventKind};
use crate::settings::{SettingKey, SettingScope, SettingsError, SettingsService};

pub const PREFIX: &str = crate::product_settings_key_prefix!("tools.web-browsers.live-preview");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReloadMode {
    Disabled,
    #[default]
    OnSave,
    OnChange,
}

impl ReloadMode {
    pub const IDS: &'static [&'static str] = &["disabled", "on_save", "on_change"];
    pub const DEFAULT_ID: &'static str = "on_save";

    fn accepts(self, kind: &DocumentEventKind) -> bool {
        matches!(
            (self, kind),
            (
                Self::OnSave,
                DocumentEventKind::Saved | DocumentEventKind::Reloaded
            ) | (
                Self::OnChange,
                DocumentEventKind::Changed | DocumentEventKind::Reloaded
            )
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewSurface {
    Browser,
    Embedded,
}

impl PreviewSurface {
    pub const fn field(self) -> &'static str {
        match self {
            Self::Browser => "browser_reload",
            Self::Embedded => "preview_reload",
        }
    }

    fn setting(self) -> SettingKey<ReloadMode> {
        SettingKey::new(
            format!("{PREFIX}.{}", self.field()),
            "core",
            SettingScope::Application,
            ReloadMode::OnSave,
        )
    }

    pub fn reload_mode(self, settings: &SettingsService) -> ReloadMode {
        settings
            .get_raw_in(self.setting().key(), SettingScope::Application)
            .ok()
            .flatten()
            .and_then(|value| ReloadMode::deserialize(value).ok())
            .unwrap_or_default()
    }
}

/// Dropping this handle stops both document and preference notifications.
pub struct PreviewReloadSubscription {
    _settings: Subscription,
    _document: Subscription,
}

/// Subscribes a preview backend to changes of the exact file it displays in that project.
/// The renderer decides how to refresh. No network service or renderer is created by the policy.
pub fn subscribe_reload(
    project: &Project,
    path: PathBuf,
    surface: PreviewSurface,
    handler: impl Fn(&DocumentEvent) + 'static,
) -> Result<PreviewReloadSubscription, SettingsError> {
    let settings = project.application().settings_service();
    let key = surface.setting();
    if !settings.is_registered(key.key()) {
        settings.register(&key)?;
    }
    let mode = Rc::new(Cell::new(surface.reload_mode(settings)));
    let observed_mode = Rc::clone(&mode);
    let key = key.key().to_owned();
    let settings = settings.subscribe(move |event| {
        if event.scope == SettingScope::Application && event.key == key {
            let next = event
                .new_value
                .as_ref()
                .and_then(|value| ReloadMode::deserialize(value).ok())
                .unwrap_or_default();
            observed_mode.set(next);
        }
    });
    let document = project.documents().subscribe(move |event| {
        if event.path == path && mode.get().accepts(&event.kind) {
            handler(event);
        }
    });
    Ok(PreviewReloadSubscription {
        _settings: settings,
        _document: document,
    })
}
