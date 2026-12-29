use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::*;
use crate::application::Application;
use crate::plugin::{Plugin, PluginDescriptor, PluginHost};
use crate::tasks::CancelToken;

fn temp_root(tag: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("keyide-platform-run-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("创建临时工程目录");
    root
}

struct FakeFactory;

impl ConfigurationFactory for FakeFactory {
    fn templates(&self, _context: &ConfigurationFactoryContext) -> Vec<ConfigurationTemplate> {
        vec![
            ConfigurationTemplate::new(
                "fake-template",
                "假运行配置",
                RunConfiguration::new("fake", "假任务", "").with_type_id("fake"),
            )
            .with_description("插件贡献的配置模板"),
        ]
    }

    fn validate(
        &self,
        configuration: &RunConfiguration,
        _context: &ConfigurationFactoryContext,
    ) -> Result<(), String> {
        if configuration.name.trim().is_empty() {
            return Err("假任务名称不能为空".into());
        }
        if configuration.args.iter().any(|arg| arg == "forbidden") {
            return Err("假任务参数不能包含 forbidden".into());
        }
        Ok(())
    }
}

struct FakeRunner {
    log: Arc<Mutex<Vec<String>>>,
}

impl ProgramRunner for FakeRunner {
    fn id(&self) -> &'static str {
        "fake-runner"
    }

    fn can_run(&self, configuration: &RunConfiguration) -> bool {
        configuration.configuration_type() == "fake"
    }

    fn prepare(
        &self,
        context: &RunContext,
        configuration: &RunConfiguration,
    ) -> Result<PreparedProgram, RunError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("runner:{}", configuration.args.join(",")));
        let mut process = ProcessConfig::from(configuration);
        process.program = "fake-program".into();
        process.working_directory = Some(context.project_root.clone());
        Ok(PreparedProgram {
            runner_id: self.id().into(),
            process,
        })
    }
}

struct FakeBeforeRun {
    log: Arc<Mutex<Vec<String>>>,
}

impl BeforeRunTask for FakeBeforeRun {
    fn id(&self) -> &'static str {
        "fake.before"
    }

    fn applies_to(&self, configuration: &RunConfiguration) -> bool {
        configuration.configuration_type() == "fake"
    }

    fn run(
        &self,
        context: &RunContext,
        cancel: &CancelToken,
        output: &mut Vec<ConsoleLine>,
    ) -> Result<(), RunError> {
        if cancel.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        self.log
            .lock()
            .unwrap()
            .push(format!("before:{}", context.configuration.args.join(",")));
        output.push(ConsoleLine {
            stream: OutputStream::System,
            text: "before-run-output".into(),
        });
        Ok(())
    }
}

struct FakePlugin {
    log: Arc<Mutex<Vec<String>>>,
}

impl Plugin for FakePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.run-fake", "Fake Run Type", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute_configuration_type(
            host,
            0,
            ConfigurationType::new("fake", "假任务", Arc::new(FakeFactory)),
        );
        contribute_program_runner(
            host,
            0,
            Arc::new(FakeRunner {
                log: self.log.clone(),
            }),
        );
        contribute_before_run_task(
            host,
            0,
            Arc::new(FakeBeforeRun {
                log: self.log.clone(),
            }),
        );
    }
}

#[test]
fn program_factory_templates_validate_and_expand_macros_in_prepare() {
    let root = temp_root("program");
    let context = ConfigurationFactoryContext::new(&root, "demo");
    let executor = RunExecutor::default();
    let templates = executor.templates(&context);
    assert!(templates.iter().any(|template| {
        template.id == "program"
            && template.type_id == "program"
            && template.configuration.configuration_type() == "program"
    }));
    assert!(executor.configuration_type("missing").is_none());

    let config = RunConfiguration::new("run", "演示", "$PROJECT_DIR$/bin/app")
        .with_args(["$PROJECT_NAME$", "--root=${PROJECT_DIR}"])
        .with_env([("ROOT", "$PROJECT_DIR$"), ("PLAIN", "1")]);
    let plan = executor
        .prepare(&root, "demo", &config, &CancelToken::new())
        .expect("准备运行");
    assert_eq!(plan.runner_id, "local-program");
    assert_eq!(
        plan.configuration.program,
        format!("{}/bin/app", root.display())
    );
    assert_eq!(
        plan.configuration.args,
        vec!["demo".to_string(), format!("--root={}", root.display())]
    );
    assert_eq!(
        plan.configuration.env[0],
        ("ROOT".into(), root.display().to_string())
    );
    assert_eq!(plan.process.program, plan.configuration.program);
    assert_eq!(plan.process.working_directory, Some(root.clone()));

    let empty = RunConfiguration::new("empty", "空程序", "  ");
    assert!(matches!(
        executor.prepare(&root, "demo", &empty, &CancelToken::new()),
        Err(RunError::Invalid(message)) if message.contains("程序不能为空")
    ));
    let unknown = RunConfiguration::new("x", "未知", "x").with_type_id("nope");
    assert_eq!(
        executor.prepare(&root, "demo", &unknown, &CancelToken::new()),
        Err(RunError::UnknownType("nope".into()))
    );
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert_eq!(
        executor.prepare(&root, "demo", &config, &cancelled),
        Err(RunError::Cancelled)
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn plugin_contributions_extend_config_types_runners_and_before_run_tasks() {
    let root = temp_root("plugin");
    let app = Application::new(root.join("config"));
    declare_extensions(&app).expect("声明运行扩展点");
    let log = Arc::new(Mutex::new(Vec::new()));
    let plugin = FakePlugin { log: log.clone() };
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let executor = RunExecutor::from_application(&app);
    assert!(executor.configuration_type("fake").is_some());
    assert!(executor.configuration_type("program").is_some());
    let context = ConfigurationFactoryContext::new(&root, "demo");
    assert!(
        executor
            .templates(&context)
            .iter()
            .any(|template| template.id == "fake-template" && template.type_id == "fake")
    );

    let config = RunConfiguration::new("fake", "假任务", "").with_type_id("fake");
    let plan = executor
        .prepare(&root, "demo", &config, &CancelToken::new())
        .expect("假执行器准备");
    assert_eq!(plan.runner_id, "fake-runner");
    assert_eq!(plan.process.program, "fake-program");
    assert_eq!(plan.before_run_output.len(), 1);
    assert_eq!(plan.before_run_output[0].text, "before-run-output");
    assert_eq!(
        *log.lock().unwrap(),
        vec!["before:".to_string(), "runner:".to_string()]
    );

    let invalid = RunConfiguration::new("bad", "坏任务", "")
        .with_type_id("fake")
        .with_args(["forbidden"]);
    assert!(matches!(
        executor.prepare(&root, "demo", &invalid, &CancelToken::new()),
        Err(RunError::Invalid(message)) if message.contains("forbidden")
    ));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn run_manager_persists_templates_selection_and_resolves_plans() {
    let fixture = temp_root("manager");
    let root = fixture.join("project");
    std::fs::create_dir(&root).unwrap();
    let config_dir = fixture.join("config");
    let app = Application::new(&config_dir);
    declare_extensions(&app).expect("声明运行扩展点");
    let log = Arc::new(Mutex::new(Vec::new()));
    let plugin = FakePlugin { log: log.clone() };
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let project = app.open_folder(&root).expect("打开工程");
    let manager = project.run_manager();
    assert_eq!(
        manager.project_name(),
        root.file_name().unwrap().to_string_lossy()
    );
    let first = manager
        .create_from_template("program")
        .expect("创建模板配置");
    assert_eq!(first.id, "run");
    assert_eq!(first.type_id, "program");
    let second = manager
        .create_from_template("program")
        .expect("再创建模板配置");
    assert_eq!(second.id, "run-2");
    manager.set_active("run-2").expect("切换活动配置");
    assert_eq!(
        manager.active_configuration().map(|config| config.id),
        Some("run-2".to_string())
    );

    let custom = RunConfiguration::new("fake-id", "插件配置", "")
        .with_type_id("fake")
        .with_args(["$PROJECT_NAME$", "forbidden-ok"]);
    let custom = manager.add(custom).expect("添加插件配置");
    assert_eq!(custom.id, "fake-id");
    assert!(
        manager
            .prepare(Some("fake-id"), &CancelToken::new())
            .is_err()
    );
    assert!(
        log.lock().unwrap().is_empty(),
        "restricted projects cannot invoke before-run tasks"
    );
    project.set_trusted(true).unwrap();
    let plan = manager
        .prepare(Some("fake-id"), &CancelToken::new())
        .expect("管理器准备");
    assert_eq!(plan.runner_id, "fake-runner");
    assert!(
        plan.configuration
            .args
            .contains(&"forbidden-ok".to_string())
    );
    assert_eq!(plan.before_run_output[0].text, "before-run-output");

    let reopened = Application::new(&config_dir)
        .open_folder(&root)
        .expect("重新打开工程");
    let reopened_manager = reopened.run_manager();
    let list = reopened_manager.configurations();
    assert_eq!(list.configurations.len(), 3);
    assert_eq!(list.active.as_deref(), Some("run-2"));
    assert!(list.find("fake-id").is_some());
    assert!(reopened_manager.remove("run-2").expect("删除活动配置"));
    assert_eq!(
        reopened_manager.configurations().active.as_deref(),
        Some("run")
    );
    let _ = std::fs::remove_dir_all(&fixture);
}
