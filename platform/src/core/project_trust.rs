//! Workspace trust is local application policy, never a project setting.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde_json::{Value, json};

use crate::application::Application;
use crate::settings::{
    LEGACY_PRODUCT_SETTINGS_PREFIX, SettingScope, SettingsError, SettingsService, SettingsStore,
    SettingsSubscription,
};

pub const TRUSTED_LOCATIONS_KEY: &str =
    crate::product_settings_key_prefix!("trusted-locations.trusted_paths");
pub const TRUSTED_PROJECTS_KEY: &str =
    crate::product_settings_key_prefix!("trusted-locations.explicit_trusted_paths");
const RESTRICTED_PROJECTS_KEY: &str = "security.restricted-projects";
const KEYS: [&str; 3] = [
    TRUSTED_LOCATIONS_KEY,
    TRUSTED_PROJECTS_KEY,
    RESTRICTED_PROJECTS_KEY,
];

#[derive(Default)]
struct Rules {
    locations: Vec<PathBuf>,
    trusted: Vec<PathBuf>,
    restricted: Vec<PathBuf>,
}

struct WorkspaceTrust {
    settings: SettingsService,
    store: SettingsStore,
    rules: RefCell<Option<Rules>>,
    _subscription: SettingsSubscription,
}

impl WorkspaceTrust {
    fn read_paths(&self, key: &str) -> Result<Vec<String>, SettingsError> {
        let path = self.store.path_for(key)?;
        if let Ok(metadata) = path.symlink_metadata() {
            let resolved = path.canonicalize().ok();
            let parent = self.store.root().canonicalize().ok();
            if !metadata.is_file()
                || resolved.as_deref().and_then(Path::parent) != parent.as_deref()
                || resolved.as_deref().and_then(Path::file_name) != path.file_name()
            {
                return Err(invalid(
                    "Trust settings must be regular files in the application data directory.",
                ));
            }
        }
        let value = self.settings.get_raw_in(key, SettingScope::Application)?;
        value.map_or_else(
            || Ok(Vec::new()),
            |value| serde_json::from_value(value).map_err(|error| invalid(error.to_string())),
        )
    }

    fn refresh(&self) {
        let rules = (|| {
            let paths = |key| {
                self.read_paths(key).map(|paths| {
                    paths
                        .iter()
                        .filter_map(|path| canonical_directory(Path::new(path)))
                        .collect()
                })
            };
            Ok::<_, SettingsError>(Rules {
                locations: paths(TRUSTED_LOCATIONS_KEY)?,
                trusted: paths(TRUSTED_PROJECTS_KEY)?,
                restricted: paths(RESTRICTED_PROJECTS_KEY)?,
            })
        })();
        *self.rules.borrow_mut() = rules.ok();
    }
}

/// Permission for project-owned processes. Rootless windows do not supply a project to tools.
#[derive(Clone)]
pub struct ProjectTrust {
    root: Option<PathBuf>,
    policy: Rc<WorkspaceTrust>,
}

impl ProjectTrust {
    pub(crate) fn new(application: &Application, root: Option<&Path>) -> Self {
        let policy = application
            .services()
            .get::<WorkspaceTrust>()
            .expect("workspace trust policy");
        Self {
            root: root.map(Path::to_path_buf),
            policy,
        }
    }

    pub fn is_trusted(&self) -> bool {
        let Some(root) = &self.root else { return true };
        let rules = self.policy.rules.borrow();
        let Some(rules) = rules.as_ref() else {
            return false;
        };
        if rules.trusted.is_empty() && rules.locations.is_empty() {
            return false;
        }
        let Some(root) = canonical_directory(root) else {
            return false;
        };
        !rules.restricted.contains(&root)
            && (rules.trusted.contains(&root)
                || rules
                    .locations
                    .iter()
                    .any(|location| root.starts_with(location)))
            && self.has_private_store(&root)
    }

    pub(crate) fn set_trusted(&self, trusted: bool) -> Result<(), SettingsError> {
        let Some(path) = &self.root else {
            return Ok(());
        };
        let root = canonical_directory(path)
            .ok_or_else(|| invalid("Project folder is no longer available."))?;
        if !self.has_private_store(&root) {
            return Err(invalid(
                "The application settings directory must be outside this project.",
            ));
        }
        let text = path
            .to_str()
            .ok_or_else(|| invalid("The project path is not valid Unicode."))?;
        let (add, remove) = if trusted {
            (TRUSTED_PROJECTS_KEY, RESTRICTED_PROJECTS_KEY)
        } else {
            (RESTRICTED_PROJECTS_KEY, TRUSTED_PROJECTS_KEY)
        };
        let mut include = self.policy.read_paths(add)?;
        let mut exclude = self.policy.read_paths(remove)?;
        let matches =
            |entry: &String| canonical_directory(Path::new(entry)).as_ref() == Some(&root);
        let needs_add = !include.iter().any(matches);
        let before = exclude.len();
        exclude.retain(|entry| !matches(entry));
        self.policy.settings.transaction(|tx| {
            // Persist the denial before removing an explicit grant. A crash must
            // not leave the project trusted through an existing parent rule.
            if needs_add {
                include.push(text.to_owned());
                tx.set_raw(add, SettingScope::Application, json!(include))?;
            }
            if exclude.len() != before {
                tx.set_raw(remove, SettingScope::Application, json!(exclude))?;
            }
            Ok(())
        })
    }

    pub fn subscribe(&self, handler: impl Fn() + 'static) -> SettingsSubscription {
        self.policy.settings.subscribe(move |event| {
            if event.scope == SettingScope::Application && KEYS.contains(&event.key.as_str()) {
                handler();
            }
        })
    }

    fn has_private_store(&self, root: &Path) -> bool {
        let store = self.policy.store.root();
        let Some(data) = store.parent().and_then(resolve_missing) else {
            return false;
        };
        !data.starts_with(root)
            && resolve_missing(store)
                .is_some_and(|resolved| resolved == data.join(super::application::OPTIONS_DIR))
    }
}

// Before the first write, options and even the data directory may not exist.
fn resolve_missing(path: &Path) -> Option<PathBuf> {
    for ancestor in path.ancestors() {
        match ancestor.canonicalize() {
            Ok(base) => return Some(base.join(path.strip_prefix(ancestor).ok()?)),
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    && matches!(ancestor.symlink_metadata(), Err(error) if error.kind() == std::io::ErrorKind::NotFound) =>
                {}
            Err(_) => return None,
        }
    }
    None
}

fn canonical_directory(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let resolved = path.canonicalize().ok()?;
    resolved.is_dir().then_some(resolved)
}

fn invalid(message: impl Into<String>) -> SettingsError {
    SettingsError::Validation {
        key: TRUSTED_PROJECTS_KEY.to_owned(),
        message: message.into(),
    }
}

pub(crate) fn install_application_services(application: &Application) {
    let settings = application.settings_service();
    for key in KEYS {
        settings
            .register_raw(
                key,
                LEGACY_PRODUCT_SETTINGS_PREFIX,
                SettingScope::Application,
                json!([]),
                |value| match value.as_array() {
                    Some(entries) if entries.iter().all(Value::is_string) => Ok(()),
                    _ => Err("Expected a list of directory paths.".to_owned()),
                },
            )
            .expect("register workspace trust settings");
    }
    let policy = Rc::new_cyclic(|weak: &std::rc::Weak<WorkspaceTrust>| {
        let weak = weak.clone();
        let subscription = settings.subscribe(move |event| {
            if event.scope == SettingScope::Application
                && KEYS.contains(&event.key.as_str())
                && let Some(policy) = weak.upgrade()
            {
                policy.refresh();
            }
        });
        WorkspaceTrust {
            settings: settings.clone(),
            store: application.settings().clone(),
            rules: RefCell::new(None),
            _subscription: subscription,
        }
    });
    policy.refresh();
    application.services().register_rc(policy);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_grants_are_shared_by_windows_and_persist_without_trusting_siblings_or_children() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join("projects");
        let project = parent.join("demo");
        let child = project.join("nested");
        let sibling = parent.join("demo-other");
        std::fs::create_dir_all(&child).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        let config = temp.path().join("data");
        let app = Application::new(&config);
        let first = app.open_folder(&project).unwrap();
        let second = app.open_folder(&project.join("..").join("demo")).unwrap();
        assert!(!first.is_trusted());
        first.set_trusted(true).unwrap();
        assert!(second.is_trusted());
        assert!(!app.open_folder(&child).unwrap().is_trusted());
        assert!(!app.open_folder(&sibling).unwrap().is_trusted());
        let restarted = Application::new(&config);
        assert!(restarted.open_folder(&project).unwrap().is_trusted());
    }

    #[test]
    fn revocation_overrides_trusted_location_and_project_settings_cannot_grant_access() {
        let temp = tempfile::tempdir().unwrap();
        let trusted_parent = temp.path().join("trusted");
        let folder = trusted_parent.join("project");
        std::fs::create_dir_all(&folder).unwrap();
        let config = temp.path().join("data");
        let app = Application::new(&config);
        let project = app.open_folder(&folder).unwrap();
        project
            .settings()
            .save_json(TRUSTED_PROJECTS_KEY, &vec![&folder])
            .unwrap();
        assert!(!project.is_trusted());
        app.settings_service()
            .set_raw(
                TRUSTED_LOCATIONS_KEY,
                SettingScope::Application,
                json!([trusted_parent]),
            )
            .unwrap();
        assert!(project.is_trusted());
        project.set_trusted(false).unwrap();
        assert!(!project.is_trusted());
        let restarted = Application::new(&config);
        let reopened = restarted.open_folder(&folder).unwrap();
        assert!(!reopened.is_trusted());
        reopened.set_trusted(true).unwrap();
        assert!(reopened.is_trusted());
    }

    #[cfg(unix)]
    #[test]
    fn linked_application_options_cannot_grant_trust() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("project");
        let config = temp.path().join("data");
        std::fs::create_dir(&project).unwrap();
        std::fs::create_dir(&config).unwrap();
        let injected = SettingsStore::new(&project);
        injected
            .save_json(TRUSTED_PROJECTS_KEY, &vec![&project])
            .unwrap();
        std::os::unix::fs::symlink(&project, config.join("options")).unwrap();
        let app = Application::new(&config);
        let opened = app.open_folder(&project).unwrap();
        assert!(!opened.is_trusted());
        assert!(opened.set_trusted(true).is_err());
    }

    #[test]
    fn project_containing_ide_data_never_controls_its_own_trust() {
        let temp = tempfile::tempdir().unwrap();
        let app = Application::new(temp.path().join("data"));
        let project = app.open_folder(temp.path()).unwrap();
        app.settings_service()
            .set_raw(
                TRUSTED_PROJECTS_KEY,
                SettingScope::Application,
                json!([temp.path()]),
            )
            .unwrap();
        assert!(!project.is_trusted());
        assert!(project.set_trusted(true).is_err());
    }
}
