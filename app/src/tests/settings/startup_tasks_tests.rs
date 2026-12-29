use super::support::SettingsHarness;
use gpui_kit::TestAppContext;
use keyide_platform::application::{Application, Project};
use keyide_platform::execution::startup_tasks::{self, LOCAL_TASKS_KEY};
use keyide_platform::execution::{RunConfiguration, RunConfigurationList, run_configurations_key};
use keyide_platform::readiness::ReadinessKind;
use keyide_platform::serde_json::json;
use keyide_platform::settings::SettingScope;
use keyide_ui::api::host::host_project;
use keyide_ui::api::runtime::{dedicated_runtime, runtime};

const PAGE: &str = "tools.startup-tasks";

fn command(id: &str, name: &str) -> RunConfiguration {
    #[cfg(windows)]
    let (program, args) = ("cmd", ["/C", "echo ran>>startup-marker.txt"]);
    #[cfg(not(windows))]
    let (program, args) = ("sh", ["-c", "echo ran >>startup-marker.txt"]);
    RunConfiguration::new(id, name, program).with_args(args)
}

#[gpui_kit::test]
fn startup_tasks_page_add_remove_apply_and_reset(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE, 884., 692.);
    assert!(harness.exists(cx, "settings-tools-startup-tasks-empty"));
    harness.click(cx, "settings-tools-startup-tasks-add");
    assert!(!harness.exists(cx, "settings-tools-startup-tasks-add-popup"));
    assert!(!harness.dirty(cx));

    let project = cx.update(|cx| host_project(cx).unwrap());
    let run = project.run_manager();
    run.save(RunConfigurationList {
        configurations: vec![
            command("z", "zebra"),
            command("a", "Alpha"),
            command("no-runner", "Unknown").with_type_id("not-installed"),
        ],
        active: Some("z".into()),
    })
    .unwrap();
    harness.render(cx);
    harness.click(cx, "settings-tools-startup-tasks-add");
    assert_eq!(
        harness
            .label(cx, "settings-tools-startup-tasks-add-item-0")
            .as_deref(),
        Some("Alpha")
    );
    assert_eq!(
        harness
            .label(cx, "settings-tools-startup-tasks-add-item-1")
            .as_deref(),
        Some("zebra")
    );
    assert!(!harness.exists(cx, "settings-tools-startup-tasks-add-item-2"));
    cx.simulate_keystrokes(harness.handle, "end enter");
    harness.render(cx);
    assert!(harness.dirty(cx));
    assert_eq!(harness.raw_project(cx, LOCAL_TASKS_KEY), None);
    harness.click(cx, "settings-tools-startup-tasks-add");
    assert_eq!(
        harness
            .label(cx, "settings-tools-startup-tasks-add-item-0")
            .as_deref(),
        Some("Alpha")
    );
    assert!(!harness.exists(cx, "settings-tools-startup-tasks-add-item-1"));
    harness.click(cx, "settings-tools-startup-tasks-add-item-0");
    assert_eq!(
        harness
            .label(cx, "settings-tools-startup-tasks-row-0")
            .as_deref(),
        Some("Alpha")
    );
    assert_eq!(
        harness
            .label(cx, "settings-tools-startup-tasks-row-1")
            .as_deref(),
        Some("zebra")
    );

    harness.apply(cx);
    let references = json!([{"id":"a","name":"Alpha"}, {"id":"z","name":"zebra"}]);
    assert_eq!(
        harness.raw_project(cx, LOCAL_TASKS_KEY),
        Some(references.clone())
    );
    assert_eq!(harness.raw_application(cx, LOCAL_TASKS_KEY), None);
    assert_eq!(run.active_configuration().unwrap().id, "z");
    assert!(!harness.dirty(cx));
    assert!(
        !project.root().unwrap().join("startup-marker.txt").exists(),
        "Apply must not launch tasks"
    );

    harness.click(cx, "settings-tools-startup-tasks-remove");
    assert_eq!(
        harness
            .label(cx, "settings-tools-startup-tasks-row-0")
            .as_deref(),
        Some("zebra"),
        "Apply keeps the selected row"
    );
    assert!(harness.dirty(cx));
    harness.discard(cx);
    harness.click(cx, "settings-tools-startup-tasks-remove");
    assert_eq!(
        harness
            .label(cx, "settings-tools-startup-tasks-row-0")
            .as_deref(),
        Some("zebra"),
        "Reset selects the first row"
    );
    assert_eq!(harness.raw_project(cx, LOCAL_TASKS_KEY), Some(references));
    harness.click(cx, "settings-tools-startup-tasks-remove");
    harness.apply(cx);
    assert_eq!(harness.raw_project(cx, LOCAL_TASKS_KEY), Some(json!([])));
    assert!(harness.exists(cx, "settings-tools-startup-tasks-empty"));
    harness.finish();
}

#[gpui_kit::test]
fn startup_tasks_follow_run_manager_changes_but_not_stale_references(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE, 884., 692.);
    let project = cx.update(|cx| host_project(cx).unwrap());
    let settings = project.settings_service();
    let run = project.run_manager();
    run.add(command("exists", "Old name")).unwrap();
    run.add(command("other", "Other")).unwrap();
    for invalid in [
        json!({"id":"exists","name":"Old name"}),
        json!([{"id":"","name":"Old name"}]),
        json!([{"id":"exists","name":"Old name","program":"cmd"}]),
        json!([{"id":"exists","name":"Old name"},{"id":"exists","name":"Other"}]),
    ] {
        assert!(
            settings
                .set_raw(LOCAL_TASKS_KEY, SettingScope::Project, invalid)
                .is_err()
        );
    }
    harness.write_raw_project(
        cx,
        LOCAL_TASKS_KEY,
        json!([
            {"id":"exists","name":"Old name"},
            {"id":"other","name":"Not Other"},
            {"id":"missing","name":"Missing"}
        ]),
    );

    let mut list = run.configurations();
    list.find_mut("exists").unwrap().name = "New name".into();
    run.save(list).unwrap();
    let reopened = harness.open_again(cx);
    assert_eq!(
        reopened
            .label(cx, "settings-tools-startup-tasks-row-0")
            .as_deref(),
        Some("New name")
    );
    assert!(!reopened.exists(cx, "settings-tools-startup-tasks-row-1"));
    run.remove("exists").unwrap();
    run.add(command("exists", "New name")).unwrap();
    reopened.discard(cx);
    assert!(
        reopened.exists(cx, "settings-tools-startup-tasks-empty"),
        "an ID reused after delete must not be re-enrolled"
    );
    harness.finish();
}

fn schedule(cx: &mut TestAppContext, project: &Project) {
    cx.update(|cx| {
        let background = cx.background_executor().clone();
        startup_tasks::launch(project, &runtime(cx), move || {
            dedicated_runtime(&background)
        });
    });
}

#[gpui_kit::test]
fn startup_tasks_run_after_readiness_once_per_project_opening(cx: &mut TestAppContext) {
    let harness = SettingsHarness::open(cx, PAGE, 884., 692.);
    let active = cx.update(|cx| host_project(cx).unwrap());
    let root = active.root().unwrap().to_path_buf();
    let app = active.application().clone();
    let marker = root.join("startup-marker.txt");
    let foreground = cx.update(|cx| {
        let foreground = keyide_ui::api::runtime::workspace::run(cx).unwrap();
        foreground.update(cx, |run, cx| run.test_begin_run("Foreground", 29, cx));
        foreground
    });

    active
        .run_manager()
        .add(command("launch", "Launch"))
        .unwrap();
    harness.write_raw_project(
        cx,
        LOCAL_TASKS_KEY,
        json!([{"id":"launch","name":"Launch"}]),
    );
    schedule(cx, &active);
    cx.run_until_parked();
    assert!(
        !marker.exists(),
        "writing settings after project open does not schedule tasks"
    );

    active.dispose();
    let reopened = app.open_folder(&root).unwrap();
    let loading = reopened.readiness().begin(ReadinessKind::Importing);
    schedule(cx, &reopened);
    schedule(cx, &reopened);
    cx.run_until_parked();
    assert!(!marker.exists());
    drop(loading);
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);
    cx.read(|cx| {
        assert!(matches!(
            foreground.read(cx).status(),
            keyide_ui::api::runtime::run::RunStatus::Running { config_name, pid: 29 }
                if config_name == "Foreground"
        ));
    });
    reopened.dispose();
    let again = app.open_folder(&root).unwrap();
    schedule(cx, &again);
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 2);
    again.dispose();
    harness.finish();
}

#[gpui_kit::test]
fn startup_tasks_are_launched_by_initial_workspace_binding(cx: &mut TestAppContext) {
    let base =
        std::env::temp_dir().join(format!("keyide-startup-workspace-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("checkout");
    let config = base.join("private");
    std::fs::create_dir_all(&root).unwrap();
    {
        let app = Application::new(&config);
        let project = app.open_folder(&root).unwrap();
        project
            .run_manager()
            .add(command("launch", "Launch"))
            .unwrap();
        project
            .settings_service()
            .set_raw(
                LOCAL_TASKS_KEY,
                SettingScope::Project,
                json!([{"id":"launch","name":"Launch"}]),
            )
            .unwrap();
        project.dispose();
    }

    cx.update(|cx| {
        crate::app::init_with_folder_in(cx, &root, config, &[]).unwrap();
    });
    cx.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(root.join("startup-marker.txt"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    std::fs::remove_dir_all(&base).ok();
}

#[gpui_kit::test]
fn restored_restricted_workspace_runs_no_startup_task_until_trusted(cx: &mut TestAppContext) {
    let temp = keyide_platform::test_support::TempProject::new("startup-trust");
    let root = temp.root().to_path_buf();
    let config = temp.config_dir().to_path_buf();
    {
        let app = Application::new(&config);
        let project = app.open_folder(&root).unwrap();
        project
            .run_manager()
            .add(command("launch", "Launch"))
            .unwrap();
        project
            .settings_service()
            .set_raw(
                LOCAL_TASKS_KEY,
                SettingScope::Project,
                json!([{"id":"launch","name":"Launch"}]),
            )
            .unwrap();
        crate::app::remember_last_folder(&app, &root);
        project.dispose();
    }
    cx.update(|cx| {
        crate::app::launch_in(
            cx,
            crate::app::Startup::Restore {
                cli_folder: None,
                env_folder: None,
            },
            config.clone(),
            &[],
        )
    });
    cx.run_until_parked();
    let project = cx.read(|cx| host_project(cx).expect("restored workspace"));
    assert!(!project.is_trusted());
    let marker = root.join("startup-marker.txt");
    assert!(!marker.exists());

    cx.update(|_| project.set_trusted(true).unwrap());
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);

    cx.update(|_| project.set_trusted(false).unwrap());
    cx.run_until_parked();
    let reopened = Application::new(&config).open_folder(&root).unwrap();
    assert!(!reopened.is_trusted());
    schedule(cx, &reopened);
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);
    reopened.dispose();
}

#[gpui_kit::test]
fn startup_tasks_only_execute_private_project_configuration(cx: &mut TestAppContext) {
    let base =
        std::env::temp_dir().join(format!("keyide-startup-provenance-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("checkout");
    std::fs::create_dir_all(&root).unwrap();
    let run_key = run_configurations_key();
    let references = json!([{"id":"launch","name":"Launch"}]);
    let app = Application::new(base.join("private"));
    let project = app.open_folder(&root).unwrap();
    project.set_trusted(true).unwrap();
    app.settings_service()
        .set_in(
            &run_key,
            SettingScope::Application,
            RunConfigurationList {
                configurations: vec![command("launch", "Launch")],
                active: None,
            },
        )
        .unwrap();
    project
        .settings_service()
        .set_raw(LOCAL_TASKS_KEY, SettingScope::Project, references.clone())
        .unwrap();
    schedule(cx, &project);
    cx.run_until_parked();
    assert!(
        !root.join("startup-marker.txt").exists(),
        "do not fall back to a different scope for commands"
    );
    project.dispose();

    let app = Application::new(root.join("repository-control"));
    let project = app.open_folder(&root).unwrap();
    project
        .run_manager()
        .add(command("launch", "Launch"))
        .unwrap();
    project
        .settings_service()
        .set_raw(LOCAL_TASKS_KEY, SettingScope::Project, references)
        .unwrap();
    schedule(cx, &project);
    cx.run_until_parked();
    assert!(
        !root.join("startup-marker.txt").exists(),
        "a valid profile backed by checkout files is still untrusted"
    );
    project.dispose();
    std::fs::remove_dir_all(&base).ok();
}
