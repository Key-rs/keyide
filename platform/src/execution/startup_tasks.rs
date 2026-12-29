//! Project-open tasks are opt-in references to the IDE's private run configuration profile.
//! Neither the task list nor run commands are discovered in the project checkout.

use std::collections::HashSet;
use std::path::Path;

use futures::channel::mpsc;
use futures::stream::FuturesUnordered;
use futures::{FutureExt as _, StreamExt as _};
use serde::{Deserialize, Serialize};

use crate::application::{OPTIONS_DIR, Project, WORKSPACE_DIR, project_data_dir};
use crate::notifications::{NotificationRequest, NotificationSeverity};
use crate::project_trust::ProjectTrust;
use crate::runtime::Runtime;
use crate::settings::{
    LEGACY_PRODUCT_SETTINGS_PREFIX, SettingKey, SettingScope, SettingsError, SettingsService,
};
use crate::tasks::CancelToken;

use super::{
    ProcessEvent, ProcessExitReason, ProcessService, RUN_CONFIGURATIONS_KEY, RunConfiguration,
    RunConfigurationList, RunExecutor, RunManager,
};

pub const LOCAL_TASKS_KEY: &str = crate::product_settings_key_prefix!("tools.startup-tasks.local");

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StartupTask {
    pub id: String,
    pub name: String,
}

impl StartupTask {
    pub fn matches(&self, configuration: &RunConfiguration) -> bool {
        self.id == configuration.id && self.name == configuration.name
    }
}

impl From<&RunConfiguration> for StartupTask {
    fn from(configuration: &RunConfiguration) -> Self {
        Self {
            id: configuration.id.clone(),
            name: configuration.name.clone(),
        }
    }
}

pub(super) fn key() -> SettingKey<Vec<StartupTask>> {
    SettingKey::new(
        LOCAL_TASKS_KEY,
        LEGACY_PRODUCT_SETTINGS_PREFIX,
        SettingScope::Project,
        Vec::<StartupTask>::new(),
    )
    .with_validator(|tasks| {
        let mut ids = HashSet::with_capacity(tasks.len());
        for task in tasks {
            if task.id.trim().is_empty() || task.name.trim().is_empty() {
                return Err("启动任务需要有效的运行配置 ID 和名称".into());
            }
            if !ids.insert(task.id.as_str()) {
                return Err(format!("重复的启动任务 ID: {}", task.id));
            }
        }
        Ok(())
    })
}

pub(super) fn register(settings: &SettingsService) -> Result<(), SettingsError> {
    if !settings.is_registered(LOCAL_TASKS_KEY) {
        settings.register(&key())?;
    }
    Ok(())
}

pub fn load(settings: &SettingsService) -> Result<Vec<StartupTask>, SettingsError> {
    let mut tasks = settings
        .get_in(&key(), SettingScope::Project)?
        .unwrap_or_default();
    sort_tasks(&mut tasks);
    Ok(tasks)
}

pub fn sort_tasks(tasks: &mut [StartupTask]) {
    tasks.sort_by_cached_key(|task| task.name.to_lowercase());
}

/// Validate without invoking a runner or any before-run tasks.
pub fn can_run(manager: &RunManager, configuration: &RunConfiguration) -> bool {
    let root = manager.project_root().unwrap_or_else(|| Path::new(""));
    manager
        .executor()
        .can_run(root, manager.project_name(), configuration)
}

/// Stage renames/removals alongside a run-manager save. Only references that matched the
/// previous private configuration can follow a rename; stale references never opt in again.
pub(super) fn updated_references(
    settings: &SettingsService,
    before: &RunConfigurationList,
    after: &RunConfigurationList,
) -> Option<Vec<StartupTask>> {
    if before.configurations.len() == after.configurations.len()
        && before
            .configurations
            .iter()
            .all(|old| after.find(&old.id).is_some_and(|new| new.name == old.name))
    {
        return None;
    }
    let mut tasks = load(settings).ok()?;
    let mut changed = false;
    tasks.retain_mut(|task| {
        if !before.find(&task.id).is_some_and(|old| task.matches(old)) {
            changed = true;
            return false;
        }
        let Some(updated) = after.find(&task.id) else {
            changed = true;
            return false;
        };
        if task.name != updated.name {
            task.name.clone_from(&updated.name);
            changed = true;
        }
        true
    });
    if changed {
        sort_tasks(&mut tasks);
    }
    changed.then_some(tasks)
}

struct Started;

/// Schedule this project's startup tasks once for its lifetime, independent of any
/// workspace/window run session. `process_runtime` builds a dedicated-thread process runtime.
pub fn launch(
    project: &Project,
    runtime: &Runtime,
    process_runtime: impl FnOnce() -> Runtime + Send + 'static,
) {
    let Some(root) = project.root() else { return };
    if project.is_disposed()
        || !project.is_trusted()
        || project.services().get::<Started>().is_some()
    {
        return;
    }
    project.services().register(Started);
    let settings = project.settings_service();
    let logs = project.application().logs();
    let tasks = match load(settings) {
        Ok(tasks) if tasks.is_empty() => return,
        Ok(tasks) => tasks,
        Err(error) => {
            let _ = logs.warn("startup.tasks", error.to_string());
            return;
        }
    };
    if !has_private_profile(project, root) {
        let _ = logs.warn("startup.tasks", "跳过工程目录内或重定向的启动任务配置");
        return;
    }
    let manager = project.run_manager();
    let notifications = project.application().notifications();
    let zh = project.application().i18n().locale().starts_with("zh");
    let title = if zh {
        "项目启动"
    } else {
        "Project startup"
    };
    let notify = move |severity, message: String| {
        let _ = notifications
            .publish(NotificationRequest::new("general", title, message).with_severity(severity));
    };
    let (selected, missing) = manager.with_configurations(|configurations| {
        let mut selected = Vec::with_capacity(tasks.len());
        let mut missing = Vec::new();
        for task in tasks {
            match configurations
                .find(&task.id)
                .filter(|config| task.matches(config))
            {
                Some(config) => selected.push(config.clone()),
                None => missing.push(task.name),
            }
        }
        (selected, missing)
    });
    for name in missing {
        let message = if zh {
            format!("未找到运行配置“{name}”，已跳过该启动任务。")
        } else {
            format!("Run Configuration '{name}' not found; startup task skipped.")
        };
        notify(NotificationSeverity::Warning, message);
    }
    if selected.is_empty() || !project.is_trusted() {
        return;
    }
    let root = root.to_path_buf();
    let project_name = project.name().to_owned();
    let executor = manager.executor();
    let readiness = project.readiness().clone();
    let runtime = runtime.clone();
    let worker_runtime = runtime.clone();
    let cancel = CancelToken::new();
    let trust = project
        .services()
        .get::<ProjectTrust>()
        .expect("project trust service");
    let weak_trust = std::rc::Rc::downgrade(&trust);
    let revoke_cancel = cancel.clone();
    let trust_subscription = trust.subscribe(move || {
        if weak_trust
            .upgrade()
            .is_some_and(|trust| !trust.is_trusted())
        {
            revoke_cancel.cancel();
        }
    });
    let worker_cancel = cancel.clone();
    let task = runtime.spawn_foreground(async move {
        let _trust_subscription = trust_subscription;
        futures::select_biased! {
            _ = worker_cancel.wait().fuse() => return,
            _ = readiness.wait_until_ready().fuse() => {},
        }
        let (sender, mut receiver) = mpsc::unbounded();
        let _worker = worker_runtime.spawn_dedicated(move || async move {
            if worker_cancel.is_cancelled() {
                return;
            }
            let runtime = process_runtime();
            run_tasks(
                executor,
                &root,
                &project_name,
                selected,
                &runtime,
                &worker_cancel,
                &sender,
            )
            .await;
        });
        while let Some(event) = receiver.next().await {
            match event {
                StartupEvent::Started(name) => {
                    let _ = logs.info("startup.tasks", format!("启动任务“{name}”"));
                }
                StartupEvent::Failed(name, message) => {
                    let _ = logs.warn("startup.tasks", &message);
                    let detail = if zh {
                        format!("无法运行启动任务“{name}”：{message}")
                    } else {
                        format!("Could not run startup task '{name}': {message}")
                    };
                    notify(NotificationSeverity::Error, detail);
                }
            }
        }
    });
    project.disposer().register(move || {
        cancel.cancel();
        drop(task);
    });
}

fn has_private_profile(project: &Project, root: &Path) -> bool {
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let Ok(config) = project.application().config_dir().canonicalize() else {
        return false;
    };
    // Build from the canonical data root, not the canonicalized profile: a
    // symlink anywhere under workspace/options must not change the trusted path.
    let mut expected_profile = project_data_dir(&config, WORKSPACE_DIR, project.id());
    expected_profile.push(OPTIONS_DIR);
    let store = project.settings();
    if expected_profile.starts_with(root)
        || !store
            .root()
            .canonicalize()
            .is_ok_and(|path| path == expected_profile)
    {
        return false;
    }
    for key in [LOCAL_TASKS_KEY, RUN_CONFIGURATIONS_KEY] {
        let Ok(path) = store.path_for(key) else {
            return false;
        };
        match path.canonicalize() {
            Ok(resolved)
                if path.file_name() == resolved.file_name()
                    && resolved.parent() == Some(expected_profile.as_path()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return false,
        }
    }
    true
}

enum StartupEvent {
    Started(String),
    Failed(String, String),
}

async fn run_tasks(
    executor: RunExecutor,
    root: &Path,
    project_name: &str,
    configurations: Vec<RunConfiguration>,
    runtime: &Runtime,
    cancel: &CancelToken,
    sender: &mpsc::UnboundedSender<StartupEvent>,
) {
    let process_service = ProcessService::new();
    let mut processes = FuturesUnordered::new();
    for config in configurations {
        if cancel.is_cancelled() {
            return;
        }
        let launch = executor
            .prepare(root, project_name, &config, cancel)
            .map_err(|error| error.to_string())
            .and_then(|plan| {
                process_service
                    .spawn_with_cancel(runtime, &plan.process, cancel)
                    .map_err(|error| error.to_string())
            });
        match launch {
            Ok(launch) => {
                let _ = sender.unbounded_send(StartupEvent::Started(config.name.clone()));
                processes.push(monitor(launch, config.name));
            }
            Err(message) if !cancel.is_cancelled() => {
                let _ = sender.unbounded_send(StartupEvent::Failed(config.name, message));
            }
            Err(_) => return,
        }
    }
    while let Some(event) = processes.next().await {
        if let Some(event) = event {
            let _ = sender.unbounded_send(event);
        }
    }
}

async fn monitor(launch: super::ProcessLaunch, name: String) -> Option<StartupEvent> {
    let super::ProcessLaunch {
        handle: _handle,
        mut events,
        ..
    } = launch;
    let mut last_error = None;
    while let Some(event) = events.next().await {
        match event {
            ProcessEvent::Stderr(line) if !line.is_empty() => last_error = Some(line),
            ProcessEvent::Exited {
                reason: ProcessExitReason::Cancelled,
                ..
            }
            | ProcessEvent::Exited {
                reason: ProcessExitReason::Exited,
                code: Some(0),
            } => return None,
            ProcessEvent::Exited { reason, code } => {
                let mut message = format!("进程结束：{reason:?} ({code:?})");
                if let Some(line) = last_error {
                    message.push_str(" — ");
                    message.push_str(&line);
                }
                return Some(StartupEvent::Failed(name, message));
            }
            _ => {}
        }
    }
    None
}
