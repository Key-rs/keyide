//! Extension Host 真实子进程承载（INF-P2.2a）：统一走 `ProcessService` 原始 stdio 管道，
//! JSON-RPC 读写与 stderr 日志跑在注入运行时的 dedicated 任务上（D-P3）。
//!
//! 进程崩溃/退出/协议损坏时只关闭本连接并失败待响应请求，不 panic、不拖垮主进程；
//! 上层服务可读取 `HostEvent::Closed` 并记录状态/重启。

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::Value;

use crate::execution::{ProcessConfig, ProcessHandle, ProcessService, ProcessStdio};
use crate::extension_host::client::{ExtensionHostClient, HostError, HostEventStream};
use crate::extension_host::manifest::RuntimeHostEntry;
use crate::extension_host::protocol::{HostLogLevel, METHOD_SHUTDOWN};
use crate::json_transport::{read_message, write_message};
use crate::runtime::{Runtime, RuntimeTask};

/// 一个运行中的 Extension Host 子进程及其 IO 任务；Drop 时结束进程并关闭客户端。
pub struct ExtensionHostProcess {
    client: ExtensionHostClient,
    process: Option<ProcessHandle>,
    _writer: Option<RuntimeTask>,
    _reader: Option<RuntimeTask>,
    _stderr: Option<RuntimeTask>,
    _process_events: Option<RuntimeTask>,
}

/// 宿主进程最小环境白名单：只传递运行系统/动态库与基础终端所需变量，
/// 不透传用户凭据/密钥等父进程环境；清单 `entry.env` 可在其上显式补充。
const HOST_ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
    "HOME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "LANG",
    "LC_ALL",
    "TERM",
];

fn minimal_host_env(entry: &RuntimeHostEntry) -> Vec<(String, String)> {
    let mut env: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for key in HOST_ENV_ALLOWLIST {
        let Some(value) = std::env::var_os(key) else {
            continue;
        };
        if let Some(value) = value.to_str() {
            env.insert((*key).to_string(), value.to_string());
        }
    }
    for (key, value) in &entry.env {
        env.insert(key.clone(), value.clone());
    }
    env.into_iter().collect()
}

impl ExtensionHostProcess {
    /// 启动宿主进程并接通 JSON-RPC stdio framing。`working_directory` 覆盖清单条目里的目录。
    ///
    /// 进程使用最小环境白名单 + 清单显式 `env`、显式工作目录与独立进程组/进程树管理；
    /// 这是稳定性隔离边界，不等同于 OS 级/Wasm 强沙箱。
    pub fn spawn(
        runtime: &Runtime,
        entry: &RuntimeHostEntry,
        working_directory: Option<&Path>,
    ) -> Result<(Self, HostEventStream), HostError> {
        let mut config = ProcessConfig::new(entry.program.clone())
            .with_args(entry.args.clone())
            .with_clear_env()
            .with_env(minimal_host_env(entry))
            .with_stdin(ProcessStdio::Piped)
            .with_stdout(ProcessStdio::Piped)
            .with_stderr(ProcessStdio::Piped)
            .with_line_events(false);
        if let Some(directory) = working_directory {
            config = config.with_working_directory(directory.to_path_buf());
        } else if let Some(directory) = &entry.working_directory {
            config = config.with_working_directory(directory.clone());
        } else if let Ok(directory) = std::env::current_dir() {
            config = config.with_working_directory(directory);
        }
        let mut launch = ProcessService::new()
            .spawn(runtime, &config)
            .map_err(|error| HostError::Spawn(format!("{}: {error}", entry.program)))?;
        let stdin = launch
            .io
            .stdin
            .take()
            .ok_or_else(|| HostError::Spawn("宿主进程缺少 stdin 管道".into()))?;
        let stdout = launch
            .io
            .stdout
            .take()
            .ok_or_else(|| HostError::Spawn("宿主进程缺少 stdout 管道".into()))?;
        let stderr = launch
            .io
            .stderr
            .take()
            .ok_or_else(|| HostError::Spawn("宿主进程缺少 stderr 管道".into()))?;
        let process = launch.handle;
        let mut process_events = launch.events;
        let (outgoing_tx, outgoing_rx) = mpsc::channel::<Value>();
        let (client, events) = ExtensionHostClient::new(outgoing_tx);

        let writer_client = client.clone();
        let writer = runtime.spawn_dedicated(move || async move {
            let mut stdin = stdin;
            while let Ok(value) = outgoing_rx.recv() {
                if let Err(error) = write_message(&mut stdin, &value) {
                    writer_client.mark_closed(format!("写入 Extension Host stdin 失败: {error}"));
                    break;
                }
            }
        });

        let reader_client = client.clone();
        let reader = runtime.spawn_dedicated(move || async move {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_message(&mut reader) {
                    Ok(Some(value)) => reader_client.handle_incoming(value),
                    Ok(None) => {
                        reader_client.mark_closed("Extension Host stdout 已关闭");
                        break;
                    }
                    Err(error) => {
                        reader_client.mark_closed(format!("Extension Host 协议错误: {error}"));
                        break;
                    }
                }
            }
        });

        let stderr_client = client.clone();
        let stderr_task = runtime.spawn_dedicated(move || async move {
            let mut stderr = BufReader::new(stderr);
            let mut line = String::new();
            while stderr.read_line(&mut line).unwrap_or(0) > 0 {
                let text = line.trim_end().to_string();
                if !text.is_empty() {
                    stderr_client.push_log(HostLogLevel::Info, format!("stderr: {text}"));
                }
                line.clear();
            }
        });

        let exit_client = client.clone();
        let process_event_task = runtime.spawn_dedicated(move || async move {
            while let Some(event) = process_events.next().await {
                if let crate::execution::ProcessEvent::Exited { code, reason } = event {
                    exit_client.mark_closed(format!(
                        "Extension Host 进程退出（code={code:?}, reason={reason:?}）"
                    ));
                    break;
                }
            }
        });

        Ok((
            Self {
                client,
                process: Some(process),
                _writer: Some(writer),
                _reader: Some(reader),
                _stderr: Some(stderr_task),
                _process_events: Some(process_event_task),
            },
            events,
        ))
    }

    pub fn client(&self) -> ExtensionHostClient {
        self.client.clone()
    }

    /// 发送关闭通知并终止宿主进程（幂等）。
    pub fn shutdown(&mut self) {
        if self.process.is_some() {
            let _ = self.client.notify(METHOD_SHUTDOWN, Value::Null);
        }
        if let Some(process) = self.process.take() {
            process.stop();
            let _ = process.wait_timeout(Duration::from_millis(300));
            process.kill();
        }
        self._reader.take();
        self._writer.take();
        self._stderr.take();
        self._process_events.take();
        self.client.mark_closed("Extension Host 已停止");
    }
}

impl Drop for ExtensionHostProcess {
    fn drop(&mut self) {
        self.shutdown();
    }
}
