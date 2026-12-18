//! DAP 适配器进程：统一走 ProcessService 启动/等待/终止，协议 stdio 走 GPUI dedicated 任务。

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use gpui_kit::{BackgroundExecutor, Task};
use serde_json::Value;

use super::client::{DapClient, DebugEventStream};
use super::types::{DebugAdapterConfig, DebugError};
use crate::execution::{ProcessConfig, ProcessHandle, ProcessService, ProcessStdio};
use crate::json_transport::{read_message, write_message};

pub struct DapServer {
    process: Option<ProcessHandle>,
    client: DapClient,
    _writer: Task<()>,
    _reader: Task<()>,
    _stderr: Task<()>,
}

impl DapServer {
    pub fn spawn(
        executor: &BackgroundExecutor,
        config: &DebugAdapterConfig,
        root: Option<PathBuf>,
    ) -> Result<(Self, DapClient, DebugEventStream), DebugError> {
        let mut process_config = ProcessConfig::new(&config.command)
            .with_args(config.args.clone())
            .with_env(
                config
                    .env
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            )
            .with_stdin(ProcessStdio::Piped)
            .with_stdout(ProcessStdio::Piped)
            .with_stderr(ProcessStdio::Piped)
            .with_line_events(false);
        if let Some(root) = &root {
            process_config = process_config.with_working_directory(root.clone());
        }
        let mut launch = ProcessService::new()
            .spawn(executor, &process_config)
            .map_err(|error| DebugError::Spawn {
                command: config.command.clone(),
                message: error.to_string(),
            })?;
        let stdin = launch.io.stdin.take().ok_or_else(|| DebugError::Spawn {
            command: config.command.clone(),
            message: "子进程缺少 stdin".into(),
        })?;
        let stdout = launch.io.stdout.take().ok_or_else(|| DebugError::Spawn {
            command: config.command.clone(),
            message: "子进程缺少 stdout".into(),
        })?;
        let stderr = launch.io.stderr.take().ok_or_else(|| DebugError::Spawn {
            command: config.command.clone(),
            message: "子进程缺少 stderr".into(),
        })?;
        let process = launch.handle;

        let (outgoing_tx, outgoing_rx) = mpsc::channel::<Value>();
        let (client, events) = DapClient::new(outgoing_tx);

        let writer_client = client.clone();
        let writer = spawn_dedicated(executor, move || async move {
            let mut stdin = stdin;
            while let Ok(message) = outgoing_rx.recv() {
                if write_message(&mut stdin, &message).is_err() {
                    writer_client.mark_closed("写入调试适配器 stdin 失败");
                    break;
                }
            }
        });
        let reader_client = client.clone();
        let reader = spawn_dedicated(executor, move || async move {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_message(&mut reader) {
                    Ok(Some(message)) => reader_client.handle_incoming(message),
                    Ok(None) => {
                        reader_client.mark_closed("调试适配器 stdout 已关闭");
                        break;
                    }
                    Err(error) => {
                        reader_client.mark_closed(format!("调试协议错误: {error}"));
                        break;
                    }
                }
            }
        });
        let stderr_reader = spawn_dedicated(executor, move || async move {
            let reader = BufReader::new(stderr);
            for line in reader.lines() {
                match line {
                    Ok(line) => eprintln!("keyide: DAP stderr: {line}"),
                    Err(_) => break,
                }
            }
        });

        Ok((
            Self {
                process: Some(process),
                client: client.clone(),
                _writer: writer,
                _reader: reader,
                _stderr: stderr_reader,
            },
            client,
            events,
        ))
    }

    pub fn client(&self) -> DapClient {
        self.client.clone()
    }

    pub fn kill(&mut self) {
        if let Some(process) = self.process.take() {
            process.kill();
            let _ = process.wait_timeout(Duration::from_millis(500));
        }
    }
}

impl Drop for DapServer {
    fn drop(&mut self) {
        self.kill();
    }
}

fn spawn_dedicated<F, Fut>(executor: &BackgroundExecutor, make: F) -> Task<Fut::Output>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future + 'static,
    Fut::Output: Send + Sync + 'static,
{
    executor
        .scheduler_executor()
        .spawn_dedicated(move |_| make())
}
