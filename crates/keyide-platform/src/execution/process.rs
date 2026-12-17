//! 子进程管理：spawn 真实进程，stdout/stderr/退出等待走 GPUI dedicated 任务。

use std::fmt;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc as futures_mpsc;
use gpui_kit::{BackgroundExecutor, Task};

use super::config::RunConfiguration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessEvent {
    Stdout(String),
    Stderr(String),
    Exited { code: Option<i32> },
}

pub struct ProcessEventStream {
    receiver: futures_mpsc::UnboundedReceiver<ProcessEvent>,
}

impl ProcessEventStream {
    pub async fn next(&mut self) -> Option<ProcessEvent> {
        self.receiver.next().await
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessError {
    Spawn { program: String, message: String },
}

impl fmt::Display for ProcessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn { program, message } => {
                write!(f, "无法启动进程 `{program}`: {message}")
            }
        }
    }
}

impl std::error::Error for ProcessError {}

/// 运行中的子进程句柄；Drop 时 kill 子进程并取消 IO 任务。
pub struct ProcessHandle {
    pid: u32,
    child: Arc<Mutex<Child>>,
    _tasks: Vec<Task<()>>,
}

impl ProcessHandle {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// 结束子进程（已退出时忽略错误）；等待任务仍会发 `Exited` 事件。
    pub fn kill(&self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        self.kill();
    }
}

/// 启动真实进程并返回句柄与事件流。所有输出先于 `Exited` 入队。
pub fn spawn_process(
    executor: &BackgroundExecutor,
    config: &RunConfiguration,
) -> Result<(ProcessHandle, ProcessEventStream), ProcessError> {
    let mut command = Command::new(&config.program);
    command
        .args(&config.args)
        .envs(config.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = &config.working_directory {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|err| ProcessError::Spawn {
        program: config.program.clone(),
        message: err.to_string(),
    })?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let child = Arc::new(Mutex::new(child));
    let (tx, rx) = futures_mpsc::unbounded();

    let (stdout_done_tx, stdout_done_rx) = mpsc::channel();
    let (stderr_done_tx, stderr_done_rx) = mpsc::channel();
    let mut tasks = Vec::new();
    if let Some(stdout) = stdout {
        let tx = tx.clone();
        tasks.push(spawn_dedicated(executor, move || async move {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(line) => {
                        if tx.unbounded_send(ProcessEvent::Stdout(line)).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = stdout_done_tx.send(());
        }));
    } else {
        let _ = stdout_done_tx.send(());
    }
    if let Some(stderr) = stderr {
        let tx = tx.clone();
        tasks.push(spawn_dedicated(executor, move || async move {
            let reader = BufReader::new(stderr);
            for line in reader.lines() {
                match line {
                    Ok(line) => {
                        if tx.unbounded_send(ProcessEvent::Stderr(line)).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = stderr_done_tx.send(());
        }));
    } else {
        let _ = stderr_done_tx.send(());
    }

    let wait_child = child.clone();
    tasks.push(spawn_dedicated(executor, move || async move {
        let status = loop {
            let result = match wait_child.lock() {
                Ok(mut child) => child.try_wait(),
                Err(_) => break None,
            };
            match result {
                Ok(Some(status)) => break status.code(),
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => break None,
            }
        };
        // 等读取任务收尾，保证输出事件先于 Exited 入队；最多等 2 秒防泄漏管道。
        let _ = stdout_done_rx.recv_timeout(Duration::from_secs(2));
        let _ = stderr_done_rx.recv_timeout(Duration::from_secs(2));
        let _ = tx.unbounded_send(ProcessEvent::Exited { code: status });
    }));

    Ok((
        ProcessHandle {
            pid,
            child,
            _tasks: tasks,
        },
        ProcessEventStream { receiver: rx },
    ))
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
