//! Application-scoped behavior shared by the debugger, editor, and Settings.

use keyide_platform::serde::{Deserialize, Serialize};
use keyide_platform::settings::{SettingKey, SettingScope, SettingsError, SettingsService};

pub(crate) const KEY: &str =
    keyide_platform::product_settings_key_prefix!("build.debugger.general");

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "keyide_platform::serde", rename_all = "snake_case")]
pub(crate) enum BreakpointRemoval {
    #[default]
    LeftClick,
    DragOrMiddleClick,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "keyide_platform::serde", default)]
pub(crate) struct DebuggerPreferences {
    pub show_on_breakpoint: bool,
    pub focus_on_breakpoint: bool,
    pub hide_on_termination: bool,
    pub center_execution_point: bool,
    pub run_to_cursor_gesture: bool,
    pub breakpoint_removal: BreakpointRemoval,
    pub confirm_breakpoint_removal: bool,
}

impl Default for DebuggerPreferences {
    fn default() -> Self {
        Self {
            show_on_breakpoint: true,
            focus_on_breakpoint: true,
            hide_on_termination: false,
            center_execution_point: false,
            run_to_cursor_gesture: true,
            breakpoint_removal: BreakpointRemoval::LeftClick,
            confirm_breakpoint_removal: false,
        }
    }
}

fn key() -> SettingKey<DebuggerPreferences> {
    SettingKey::new(
        KEY,
        "core",
        SettingScope::Application,
        DebuggerPreferences::default(),
    )
}

pub(crate) fn register(service: &SettingsService) -> Result<(), SettingsError> {
    if !service.is_registered(KEY) {
        service.register(&key())?;
    }
    Ok(())
}

pub(crate) fn load(service: &SettingsService) -> DebuggerPreferences {
    service
        .get_in(&key(), SettingScope::Application)
        .ok()
        .flatten()
        .unwrap_or_default()
}
