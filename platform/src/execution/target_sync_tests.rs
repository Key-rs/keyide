use std::path::PathBuf;

use crate::application::Application;
use crate::execution::*;

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("keyide-run-sync-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create fixture");
    root
}

#[test]
fn target_selection_only_follows_auto_configs_and_macros_expand_options() {
    let fixture = temp_root("follow");
    let root = fixture.join("project");
    std::fs::create_dir_all(&root).unwrap();
    let app = Application::new(fixture.join("config"));
    declare_extensions(&app).expect("declare execution extensions");
    let project = app.open_folder(&root).expect("open project");
    project.set_trusted(true).expect("trust fixture");
    let manager = project.run_manager();

    let auto = |id: &str, target: &str| {
        RunConfiguration::new(id, id, "cargo")
            .with_option("keyide.auto", "true")
            .with_option("keyide.target", target)
    };
    manager
        .add(auto("auto-app", "cargo:app"))
        .expect("add app auto config");
    manager
        .add(auto("auto-core", "cargo:core"))
        .expect("add core auto config");
    manager
        .add(RunConfiguration::new("manual", "Manual", "echo"))
        .expect("add manual config");

    // A project with no explicit selection follows its first matching auto target.
    let mut list = manager.configurations();
    list.active = None;
    manager.save(list).unwrap();
    assert!(manager.follow_selected_target(Some("cargo:core")).unwrap());
    assert_eq!(
        manager.active_configuration().map(|config| config.id),
        Some("auto-core".into())
    );

    // Explicit user selection becomes sticky, even if the selected config was auto before.
    manager.select_manually("auto-core").unwrap();
    assert_eq!(
        manager.find("auto-core").unwrap().option("keyide.auto"),
        None
    );
    assert!(!manager.follow_selected_target(Some("cargo:app")).unwrap());
    assert_eq!(
        manager.active_configuration().map(|config| config.id),
        Some("auto-core".into())
    );

    // A manually created config is never replaced by target switching.
    manager.set_active("manual").unwrap();
    assert!(!manager.follow_selected_target(Some("cargo:app")).unwrap());
    assert_eq!(
        manager.active_configuration().map(|config| config.id),
        Some("manual".into())
    );

    let expanded = expand_configuration(
        &RunConfiguration::new("x", "x", "$PROJECT_DIR$/bin")
            .with_option("cargo.manifest", "$PROJECT_DIR$/Cargo.toml"),
        &MacroContext::for_project(&root, "project"),
    );
    assert_eq!(expanded.program, format!("{}/bin", root.display()));
    assert_eq!(
        expanded.option("cargo.manifest"),
        Some(format!("{}/Cargo.toml", root.display()).as_str())
    );
    let _ = std::fs::remove_dir_all(&fixture);
}
