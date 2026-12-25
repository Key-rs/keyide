use gpui_kit::Context;
use keyide_platform::Project;
use keyide_platform::execution::{RunConfiguration, RunConfigurationList};
use keyide_platform::settings::{
    LEGACY_PRODUCT_SETTINGS_PREFIX, SettingKey, SettingScope, SettingsService, SettingsSubscription,
};

use super::RunRuntime;

#[derive(Clone, Copy)]
pub(crate) enum RunWidgetOption {
    MoveNewOnTop,
    UpdateMainBySelected,
}

impl RunWidgetOption {
    pub(crate) const ALL: [Self; 2] = [Self::MoveNewOnTop, Self::UpdateMainBySelected];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::MoveNewOnTop => {
                keyide_platform::product_settings_key_prefix!("build.run-widget.move_new_on_top")
            }
            Self::UpdateMainBySelected => keyide_platform::product_settings_key_prefix!(
                "build.run-widget.update_main_by_selected"
            ),
        }
    }

    fn setting(self) -> SettingKey<bool> {
        SettingKey::new(
            self.key(),
            LEGACY_PRODUCT_SETTINGS_PREFIX,
            SettingScope::Project,
            true,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunWidgetPreferences([bool; 2]);

impl Default for RunWidgetPreferences {
    fn default() -> Self {
        Self([true; 2])
    }
}

impl RunWidgetPreferences {
    pub(crate) fn load(settings: &SettingsService) -> Self {
        Self(RunWidgetOption::ALL.map(|option| {
            if !settings.is_registered(option.key()) {
                let _ = settings.register(&option.setting());
            }
            settings
                .get_raw_in(option.key(), SettingScope::Project)
                .ok()
                .flatten()
                .and_then(|value| value.as_bool())
                .unwrap_or(true)
        }))
    }

    pub(crate) fn get(self, option: RunWidgetOption) -> bool {
        self.0[option as usize]
    }

    pub(crate) fn toggle(&mut self, option: RunWidgetOption) {
        self.0[option as usize] = !self.get(option);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunWidgetProcessKind {
    Run,
    Debug,
}

pub(crate) struct RunWidgetProcess {
    pub(crate) kind: RunWidgetProcessKind,
    configuration_id: String,
    pub(crate) name: String,
    pub(crate) active: bool,
}

/// The main slot may differ from RunManager's selection. The other slots correspond
/// to the workbench's Run console and Debug session, not to configuration history.
#[derive(Default)]
pub(super) struct RunWidget {
    project: Option<Project>,
    preferences: RunWidgetPreferences,
    main: Option<String>,
    primary_process: Option<RunWidgetProcessKind>,
    processes: Vec<RunWidgetProcess>,
    _settings: Option<SettingsSubscription>,
}

impl RunWidget {
    pub(super) fn bind(
        project: &Project,
        list: &RunConfigurationList,
        cx: &mut Context<RunRuntime>,
    ) -> Self {
        let settings = project.settings_service();
        let id = project.id();
        let weak = cx.weak_entity();
        let asynchronous = cx.to_async();
        let foreground = cx.foreground_executor().clone();
        let subscription = settings.subscribe(move |event| {
            let configurations_changed = event.key == super::RUN_CONFIGURATIONS_KEY;
            if event.scope != SettingScope::Project
                || (!configurations_changed
                    && !RunWidgetOption::ALL
                        .iter()
                        .any(|option| option.key() == event.key))
            {
                return;
            }
            let weak = weak.clone();
            let mut asynchronous = asynchronous.clone();
            foreground
                .spawn(async move {
                    let _ = weak.update(&mut asynchronous, |run, cx| {
                        let Some(project) = run
                            .widget
                            .project
                            .as_ref()
                            .filter(|project| project.id() == id)
                        else {
                            return;
                        };
                        // Project stores share a change bus; only read the bound store.
                        if configurations_changed {
                            if let Some(manager) = &run.manager
                                && let Ok(list) = manager.reload()
                                && list != run.configurations
                            {
                                run.install_configurations(list);
                                cx.notify();
                            }
                            return;
                        }
                        let preferences = RunWidgetPreferences::load(project.settings_service());
                        if preferences != run.widget.preferences {
                            let follow = RunWidgetOption::UpdateMainBySelected;
                            let follow_enabled =
                                preferences.get(follow) && !run.widget.preferences.get(follow);
                            run.widget.preferences = preferences;
                            run.widget
                                .selection_changed(&run.configurations, follow_enabled);
                            cx.notify();
                        }
                    });
                })
                .detach();
        });
        let mut widget = Self {
            project: Some(project.clone()),
            preferences: RunWidgetPreferences::load(settings),
            _settings: Some(subscription),
            ..Self::default()
        };
        widget.selection_changed(list, true);
        widget
    }

    pub(super) fn main<'a>(&self, list: &'a RunConfigurationList) -> Option<&'a RunConfiguration> {
        self.main.as_deref().and_then(|id| list.find(id))
    }

    pub(super) fn selection_changed(
        &mut self,
        list: &RunConfigurationList,
        selected_changed: bool,
    ) {
        let follows_selection = self.preferences.get(RunWidgetOption::UpdateMainBySelected);
        if self.main(list).is_some() && !(selected_changed && follows_selection) {
            return;
        }
        let selected = list.active_configuration().map(|config| config.id.as_str());
        if self.main.as_deref() == selected {
            return;
        }
        if let Some(process) = selected.and_then(|id| {
            self.processes
                .iter()
                .find(|process| process.active && process.configuration_id == id)
        }) {
            self.promote(process.kind);
        } else {
            self.main = selected.map(str::to_owned);
            self.primary_process = None;
        }
    }

    pub(super) fn started(&mut self, kind: RunWidgetProcessKind, config: &RunConfiguration) {
        let entry = RunWidgetProcess {
            kind,
            configuration_id: config.id.clone(),
            name: config.name.clone(),
            active: true,
        };
        let new_slot = if let Some(process) = self
            .processes
            .iter_mut()
            .find(|process| process.kind == kind)
        {
            let new_slot = process.configuration_id != config.id;
            *process = entry;
            new_slot
        } else {
            self.processes.push(entry);
            true
        };
        let matches_main = self.main.as_deref() == Some(config.id.as_str());
        if !matches_main && self.primary_process == Some(kind) {
            self.primary_process = None;
        }
        if (matches_main && self.primary_process.is_none())
            || (new_slot && self.preferences.get(RunWidgetOption::MoveNewOnTop))
        {
            self.promote(kind);
        }
    }

    pub(super) fn promote(&mut self, kind: RunWidgetProcessKind) -> bool {
        let Some(index) = self
            .processes
            .iter()
            .position(|process| process.kind == kind)
        else {
            return false;
        };
        let id = &self.processes[index].configuration_id;
        if self.main.as_deref() != Some(id.as_str()) {
            self.main = Some(id.clone());
        }
        self.primary_process = self.processes[index].active.then_some(kind);
        self.processes.swap(0, index);
        true
    }

    pub(super) fn clear_process(&mut self, kind: RunWidgetProcessKind) {
        self.processes.retain(|process| process.kind != kind);
        if self.primary_process == Some(kind) {
            self.primary_process = None;
        }
    }

    pub(super) fn ended(&mut self, kind: RunWidgetProcessKind) -> bool {
        let Some(process) = self
            .processes
            .iter_mut()
            .find(|process| process.kind == kind && process.active)
        else {
            return false;
        };
        process.active = false;
        if self.primary_process == Some(kind) {
            self.primary_process = None;
        }
        true
    }

    pub(super) fn primary_process(&self) -> Option<&RunWidgetProcess> {
        self.primary_process
            .and_then(|kind| self.processes.iter().find(|process| process.kind == kind))
    }

    pub(super) fn processes(&self) -> &[RunWidgetProcess] {
        &self.processes
    }
}
