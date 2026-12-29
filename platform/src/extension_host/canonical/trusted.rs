//! 受信任进程插件：显式安装授权后才启动；捕获 stdout/stderr 与退出原因。

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use keyide_plugin_api::{PluginManifest, PluginRuntime};

use super::{PluginLogEntry, push_log_shared};

pub struct TrustedProcessHandle {
    child: Child,
    pub pid: u32,
}

impl TrustedProcessHandle {
    pub fn spawn(
        manifest: &PluginManifest,
        package_dir: &Path,
        logs: Arc<Mutex<Vec<PluginLogEntry>>>,
    ) -> Result<Self, String> {
        let PluginRuntime::TrustedProcess {
            program,
            args,
            env,
            working_directory,
        } = &manifest.runtime
        else {
            return Err("manifest runtime is not trusted_process".to_string());
        };
        let executable = resolve_program(package_dir, program)?;
        let cwd = match working_directory.as_deref() {
            Some(relative) if relative != "." => package_dir.join(relative),
            _ => package_dir.to_path_buf(),
        };
        if !cwd.is_dir() {
            return Err(format!(
                "working directory {} does not exist",
                cwd.display()
            ));
        }
        let mut command = Command::new(&executable);
        command
            .args(args)
            .envs(env.iter())
            .current_dir(&cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| {
            format!(
                "cannot start trusted process {}: {error}",
                executable.display()
            )
        })?;
        let pid = child.id();
        push_log_shared(
            &logs,
            PluginLogEntry {
                level: "info".to_string(),
                message: format!(
                    "started trusted process pid={pid}: {} {}",
                    program,
                    args.join(" ")
                ),
            },
        );
        if let Some(stdout) = child.stdout.take() {
            spawn_reader("stdout", stdout, logs.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_reader("stderr", stderr, logs);
        }
        Ok(Self { child, pid })
    }

    /// 非阻塞探测退出；返回 `Some("exit code ...")` 时进程已结束。
    pub fn try_wait(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(if let Some(code) = status.code() {
                format!("exit code {code}")
            } else {
                "terminated by signal".to_string()
            }),
            Ok(None) => None,
            Err(error) => Some(format!("wait failed: {error}")),
        }
    }

    pub fn stop(&mut self) -> String {
        if let Some(reason) = self.try_wait() {
            return reason;
        }
        let _ = self.child.kill();
        match self.child.wait() {
            Ok(status) => format!(
                "stopped ({})",
                status.code().map_or_else(
                    || "terminated".to_string(),
                    |code| format!("exit code {code}")
                )
            ),
            Err(error) => format!("stopped (wait failed: {error})"),
        }
    }
}

impl Drop for TrustedProcessHandle {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn resolve_program(package_dir: &Path, program: &str) -> Result<std::path::PathBuf, String> {
    if let Some(relative) = program
        .strip_prefix("./")
        .or_else(|| program.strip_prefix(".\\"))
    {
        let path = package_dir.join(relative);
        if !path.is_file() {
            return Err(format!(
                "trusted process program {} does not exist in package",
                path.display()
            ));
        }
        Ok(path)
    } else {
        Ok(std::path::PathBuf::from(program))
    }
}

fn spawn_reader<R: std::io::Read + Send + 'static>(
    stream: &'static str,
    reader: R,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
) {
    std::thread::spawn(move || {
        let reader = BufReader::new(reader);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            push_log_shared(
                &logs,
                PluginLogEntry {
                    level: if stream == "stderr" {
                        "error".to_string()
                    } else {
                        "info".to_string()
                    },
                    message: format!("[{stream}] {line}"),
                },
            );
        }
    });
}
