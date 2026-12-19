//! 语言服务器进程生命周期：spawn 子进程、GPUI dedicated 线程做 stdin/stdout/stderr 阻塞 IO。
//!
//! 不创建自管线程池：三条 IO 任务全部跑在 `BackgroundExecutor::dedicated()` 上（D-P3）；
//! writer/reader 阻塞在管道上是有意的——它们独占各自的专用线程。

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use gpui_kit::{BackgroundExecutor, Task};

use crate::execution::{ProcessConfig, ProcessHandle, ProcessService, ProcessStdio};
use crate::language::descriptor::LanguageServerConfig;
use crate::language::lsp::client::LspClient;
use crate::language::lsp::protocol::{read_message, write_message};
use crate::language::lsp::service::LspLanguageService;
use crate::language::types::{
    LanguageClientInfo, LanguageError, LanguageEventStream, WorkspaceFolder,
};

/// 一个运行中的语言服务器进程及其 IO 任务。Drop 时结束进程并取消 IO 任务。
pub struct LspServer {
    client: LspClient,
    process: Option<ProcessHandle>,
    _reader: Option<Task<()>>,
    _writer: Option<Task<()>>,
    _stderr: Option<Task<()>>,
}

impl LspServer {
    /// 启动子进程并发送 `initialize`。返回进程句柄、中性语言服务与事件流。
    pub fn spawn(
        executor: &BackgroundExecutor,
        language_id: &str,
        config: &LanguageServerConfig,
        root: Option<PathBuf>,
        client_info: &LanguageClientInfo,
    ) -> Result<(Self, LspLanguageService, LanguageEventStream), LanguageError> {
        let folders: Vec<WorkspaceFolder> = root.into_iter().map(WorkspaceFolder::new).collect();
        Self::spawn_with_folders(executor, language_id, config, &folders, client_info)
    }

    /// 多根启动：`workspaceFolders` 全部下发，工作目录取首个根。
    pub fn spawn_with_folders(
        executor: &BackgroundExecutor,
        language_id: &str,
        config: &LanguageServerConfig,
        workspace_folders: &[WorkspaceFolder],
        client_info: &LanguageClientInfo,
    ) -> Result<(Self, LspLanguageService, LanguageEventStream), LanguageError> {
        let unavailable = |reason: String| LanguageError::Unavailable {
            language: language_id.to_string(),
            reason,
        };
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
        if let Some(root) = workspace_folders.first() {
            process_config = process_config.with_working_directory(root.path.clone());
        }
        let mut launch = ProcessService::new()
            .spawn(executor, &process_config)
            .map_err(|error| unavailable(error.to_string()))?;
        let stdin = launch
            .io
            .stdin
            .take()
            .ok_or_else(|| unavailable("子进程缺少 stdin".into()))?;
        let stdout = launch
            .io
            .stdout
            .take()
            .ok_or_else(|| unavailable("子进程缺少 stdout".into()))?;
        let stderr = launch
            .io
            .stderr
            .take()
            .ok_or_else(|| unavailable("子进程缺少 stderr".into()))?;
        let process = launch.handle;

        let (outgoing_tx, outgoing_rx) = mpsc::channel();
        let (client, events) = LspClient::new_with_folders(
            language_id,
            workspace_folders.to_vec(),
            outgoing_tx,
            client_info.clone(),
        );
        client.start_initialize();

        let writer_client = client.clone();
        let writer = spawn_dedicated(executor, move || async move {
            let mut stdin = stdin;
            while let Ok(value) = outgoing_rx.recv() {
                if write_message(&mut stdin, &value).is_err() {
                    writer_client.mark_exited("写入语言服务器 stdin 失败");
                    break;
                }
            }
        });

        let reader_client = client.clone();
        let reader = spawn_dedicated(executor, move || async move {
            let mut stdout = BufReader::new(stdout);
            loop {
                match read_message(&mut stdout) {
                    Ok(Some(value)) => reader_client.handle_incoming(value),
                    Ok(None) => {
                        reader_client.mark_exited("服务器 stdout 已关闭");
                        break;
                    }
                    Err(err) => {
                        reader_client.mark_exited(err.to_string());
                        break;
                    }
                }
            }
        });

        let stderr_client = client.clone();
        let stderr_task = spawn_dedicated(executor, move || async move {
            let mut stderr = BufReader::new(stderr);
            let mut line = String::new();
            while stderr.read_line(&mut line).unwrap_or(0) > 0 {
                stderr_client.push_log(line.trim_end().to_string());
                line.clear();
            }
        });

        let service = LspLanguageService::new(client.clone());
        Ok((
            Self {
                client,
                process: Some(process),
                _reader: Some(reader),
                _writer: Some(writer),
                _stderr: Some(stderr_task),
            },
            service,
            events,
        ))
    }

    pub fn client(&self) -> LspClient {
        self.client.clone()
    }

    pub fn logs(&self) -> Vec<String> {
        self.client.logs()
    }

    /// 优雅关停：发 `exit`、结束子进程并等待退出通知；可重复调用。
    pub fn shutdown(&mut self) {
        self.client.begin_shutdown();
        if let Some(process) = self.process.take() {
            process.stop();
            let _ = process.wait_timeout(Duration::from_millis(500));
            process.kill();
        }
        self._reader.take();
        self._writer.take();
        self._stderr.take();
    }
}

impl Drop for LspServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// gpui 0.3.0 的 `BackgroundExecutor` 通过 `scheduler_executor().spawn_dedicated` 暴露
/// GPUI 的专用执行会话（每会话一条 OS 线程，测试后端用确定性调度循环）。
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn spawning_a_missing_server_command_reports_unavailable(cx: &mut TestAppContext) {
        let executor = cx.update(|cx| cx.background_executor().clone());
        let config = LanguageServerConfig::new("keyide-definitely-missing-language-server");
        let result = LspServer::spawn(
            &executor,
            "rust",
            &config,
            None,
            &LanguageClientInfo::new("test-client"),
        );
        match result {
            Err(LanguageError::Unavailable { language, reason }) => {
                assert_eq!(language, "rust");
                assert!(reason.contains("keyide-definitely-missing-language-server"));
            }
            Err(other) => panic!("缺失命令应报 Unavailable，实际 {other:?}"),
            Ok(_) => panic!("缺失命令不该启动成功"),
        }
    }
}
