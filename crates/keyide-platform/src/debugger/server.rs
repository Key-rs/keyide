//! DAP 适配器进程：spawn 子进程，stdin/stdout/stderr 阻塞 IO 走 GPUI dedicated 任务。

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

use gpui_kit::{BackgroundExecutor, Task};
use serde_json::Value;

use super::client::{DapClient, DebugEventStream};
use super::types::{DebugAdapterConfig, DebugError};
use crate::json_transport::{read_message, write_message};

pub struct DapServer {
    child: Option<Child>,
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
        let mut command = Command::new(&config.command);
        command
            .args(&config.args)
            .envs(
                config
                    .env
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(root) = root {
            command.current_dir(root);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|error| DebugError::Spawn {
            command: config.command.clone(),
            message: error.to_string(),
        })?;
        let stdin = child.stdin.take().ok_or_else(|| DebugError::Spawn {
            command: config.command.clone(),
            message: "子进程缺少 stdin".into(),
        })?;
        let stdout = child.stdout.take().ok_or_else(|| DebugError::Spawn {
            command: config.command.clone(),
            message: "子进程缺少 stdout".into(),
        })?;
        let stderr = child.stderr.take().ok_or_else(|| DebugError::Spawn {
            command: config.command.clone(),
            message: "子进程缺少 stderr".into(),
        })?;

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
                child: Some(child),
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
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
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
