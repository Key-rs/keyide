//! Cargo run configuration type and runner.
//!
//! The persisted configuration keeps workspace selection (package/binary) in
//! `RunConfiguration::options`, while `args` are program arguments appended after `--`.
//! The runner resolves the selected Rust toolchain and invokes Cargo directly.

use std::path::Path;
use std::sync::Arc;

use keyide_platform::execution::PreparedProgram;
use keyide_platform::execution::{
    ConfigurationFactory, ConfigurationFactoryContext, ConfigurationTemplate, ProcessConfig,
    ProgramRunner, RunConfiguration, RunContext, RunError,
};

use super::toolchain;

pub const CARGO_CONFIGURATION_TYPE: &str = "cargo";
pub const OPTION_PACKAGE: &str = "cargo.package";
pub const OPTION_BIN: &str = "cargo.bin";
pub const OPTION_MANIFEST: &str = "cargo.manifest";
pub const OPTION_TOOLCHAIN: &str = "cargo.toolchain";

pub struct CargoConfigurationFactory;

impl ConfigurationFactory for CargoConfigurationFactory {
    fn templates(&self, _context: &ConfigurationFactoryContext) -> Vec<ConfigurationTemplate> {
        // Cargo targets are discovered from the imported workspace in the configuration editor.
        Vec::new()
    }

    fn validate(
        &self,
        configuration: &RunConfiguration,
        _context: &ConfigurationFactoryContext,
    ) -> Result<(), String> {
        if configuration.name.trim().is_empty() {
            return Err(format!("运行配置 {} 名称不能为空", configuration.id));
        }
        for (key, label) in [
            (OPTION_PACKAGE, "Cargo 包"),
            (OPTION_BIN, "Cargo 二进制目标"),
            (OPTION_MANIFEST, "Cargo 清单"),
        ] {
            if configuration
                .option(key)
                .is_none_or(|value| value.trim().is_empty())
            {
                return Err(format!("运行配置 {} 缺少{label}", configuration.id));
            }
        }
        let manifest = configuration.option(OPTION_MANIFEST).unwrap_or_default();
        if !Path::new(manifest).is_file() {
            return Err(format!(
                "运行配置 {} 的 Cargo 清单不存在：{manifest}",
                configuration.id
            ));
        }
        Ok(())
    }
}

pub struct CargoProgramRunner;

impl ProgramRunner for CargoProgramRunner {
    fn id(&self) -> &'static str {
        "cargo"
    }

    fn can_run(&self, configuration: &RunConfiguration) -> bool {
        configuration.configuration_type() == CARGO_CONFIGURATION_TYPE
    }

    fn prepare(
        &self,
        context: &RunContext,
        configuration: &RunConfiguration,
    ) -> Result<PreparedProgram, RunError> {
        let manifest = configuration
            .option(OPTION_MANIFEST)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| RunError::Runner {
                runner: self.id().into(),
                message: "缺少 Cargo 清单".into(),
            })?;
        let package = configuration
            .option(OPTION_PACKAGE)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| RunError::Runner {
                runner: self.id().into(),
                message: "缺少 Cargo 包".into(),
            })?;
        let bin = configuration
            .option(OPTION_BIN)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| RunError::Runner {
                runner: self.id().into(),
                message: "缺少 Cargo 二进制目标".into(),
            })?;
        let manifest_path = Path::new(manifest);
        let manifest_dir = manifest_path.parent().unwrap_or(&context.project_root);
        let mut env = configuration.env.clone();
        if let Some(toolchain) = configuration
            .option(OPTION_TOOLCHAIN)
            .filter(|value| !value.trim().is_empty())
        {
            env.retain(|(key, _)| key != "RUSTUP_TOOLCHAIN");
            env.push(("RUSTUP_TOOLCHAIN".into(), toolchain.trim().into()));
        }
        let fallback = if configuration.program.trim().is_empty() {
            "cargo"
        } else {
            configuration.program.as_str()
        };
        let resolved = toolchain::resolve(manifest_dir, &env, fallback).map_err(|message| {
            RunError::Runner {
                runner: self.id().into(),
                message,
            }
        })?;
        let mut args = vec![
            "run".into(),
            "--manifest-path".into(),
            manifest.to_string(),
            "-p".into(),
            package.to_string(),
            "--bin".into(),
            bin.to_string(),
        ];
        if !configuration.args.is_empty() {
            args.push("--".into());
            args.extend(configuration.args.iter().cloned());
        }
        let mut process = ProcessConfig::from_run_configuration(configuration);
        process.program = resolved.cargo;
        process.args = args;
        process.env = resolved.env;
        if process.working_directory.is_none() {
            process.working_directory = Some(context.project_root.clone());
        }
        Ok(PreparedProgram {
            runner_id: self.id().into(),
            process,
        })
    }
}

pub(crate) fn register(
    application: &keyide_platform::application::Application,
) -> Result<(), String> {
    application
        .extensions()
        .register(
            &keyide_platform::execution::RUN_CONFIGURATION_TYPE_EP,
            super::RUST_PACK_PLUGIN_ID,
            200,
            keyide_platform::execution::ConfigurationType::new(
                CARGO_CONFIGURATION_TYPE,
                "Cargo",
                Arc::new(CargoConfigurationFactory),
            ),
        )
        .map_err(|error| error.to_string())?;
    application
        .extensions()
        .register(
            &keyide_platform::execution::PROGRAM_RUNNER_EP,
            super::RUST_PACK_PLUGIN_ID,
            -100,
            keyide_platform::execution::ProgramRunnerContribution::new(Arc::new(
                CargoProgramRunner,
            )),
        )
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_config(root: &std::path::Path, manifest: &std::path::Path) -> RunConfiguration {
        RunConfiguration::new("cargo:demo", "demo", "cargo")
            .with_type_id(CARGO_CONFIGURATION_TYPE)
            .with_option(OPTION_PACKAGE, "demo")
            .with_option(OPTION_BIN, "demo")
            .with_option(OPTION_MANIFEST, manifest.to_string_lossy())
            .with_args(["with space", "--flag"])
            .with_env([("USER_SET", "1")])
            .with_working_directory(root)
    }

    #[test]
    fn factory_requires_workspace_target_and_manifest() {
        let root = std::env::temp_dir().join(format!("keyide-cargo-config-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let manifest = root.join("Cargo.toml");
        std::fs::write(&manifest, "[package]\nname = \"demo\"\n").unwrap();
        let context = ConfigurationFactoryContext::new(&root, "demo");
        let valid = fixture_config(&root, &manifest);
        assert_eq!(CargoConfigurationFactory.validate(&valid, &context), Ok(()));
        let mut missing_bin = valid.clone();
        missing_bin.options.remove(OPTION_BIN);
        assert!(
            CargoConfigurationFactory
                .validate(&missing_bin, &context)
                .is_err()
        );
        let mut missing_manifest = valid;
        missing_manifest.options.insert(
            OPTION_MANIFEST.into(),
            root.join("missing.toml").to_string_lossy().into(),
        );
        assert!(
            CargoConfigurationFactory
                .validate(&missing_manifest, &context)
                .is_err()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn runner_keeps_spaces_and_program_args_after_cargo_separator() {
        let root = std::env::temp_dir().join(format!("keyide-cargo-runner-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let manifest = root.join("Cargo.toml");
        std::fs::write(&manifest, "[package]\nname = \"demo\"\n").unwrap();
        let config = fixture_config(&root, &manifest);
        let context = RunContext {
            project_root: root.clone(),
            project_name: "demo".into(),
            configuration: config.clone(),
        };
        let prepared = CargoProgramRunner
            .prepare(&context, &config)
            .expect("prepare");
        assert_eq!(prepared.runner_id, "cargo");
        assert_eq!(
            &prepared.process.args[..7],
            [
                "run",
                "--manifest-path",
                manifest.to_string_lossy().as_ref(),
                "-p",
                "demo",
                "--bin",
                "demo"
            ]
        );
        assert_eq!(&prepared.process.args[7..], ["--", "with space", "--flag"]);
        assert!(
            prepared
                .process
                .env
                .contains(&("USER_SET".into(), "1".into()))
        );

        let mut bad_toolchain = fixture_config(&root, &manifest);
        bad_toolchain = bad_toolchain.with_option(OPTION_TOOLCHAIN, "keyide-missing-toolchain");
        assert!(matches!(
            CargoProgramRunner.prepare(
                &RunContext { configuration: bad_toolchain.clone(), ..context },
                &bad_toolchain,
            ),
            Err(RunError::Runner { message, .. }) if message.contains("keyide-missing-toolchain")
        ));
        let _ = std::fs::remove_dir_all(root);
    }
}
