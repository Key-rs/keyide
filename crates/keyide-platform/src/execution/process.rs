//! 统一进程服务（INF-P0.5b）：启动/停止/强杀/超时/环境/工作目录/stdio/编码/事件流/退出原因。
//!
//! 进程 IO 读取与阻塞等待全部跑在 GPUI dedicated 任务上（D-P3），等待线程阻塞在
//! `Child::wait`，不再使用 `sleep` 轮询；终止/超时通过共享控制状态向进程树发送平台终止请求。
//! 同步捕获入口（`run_capture`）用于 Test/CMake 等阻塞 trait，取消与超时同样走共享控制状态。

use std::fmt;
use std::io::{BufRead, BufReader, ErrorKind, Read as _};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio as StdStdio};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc as futures_mpsc;
use gpui_kit::{BackgroundExecutor, Task};

use super::config::RunConfiguration;
use crate::tasks::{CancelRegistration, CancelToken};

const READER_DRAIN_TIMEOUT: Duration = Duration::from_millis(250);
const CAPTURE_READER_TIMEOUT: Duration = Duration::from_secs(1);

/// 标准流模式：Null（关闭）/ Piped（管道）/ Inherit（继承父进程）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProcessStdio {
    #[default]
    Null,
    Piped,
    Inherit,
}

/// 输出文本解码方式（按行读取后逐行解码）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProcessEncoding {
    #[default]
    Utf8,
    Latin1,
}

impl ProcessEncoding {
    fn decode(&self, bytes: &[u8]) -> String {
        match self {
            Self::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Self::Latin1 => bytes.iter().map(|byte| *byte as char).collect(),
        }
    }
}

/// 进程配置：启动命令、环境、工作目录、stdio、编码与超时。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessConfig {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub working_directory: Option<PathBuf>,
    pub stdin: ProcessStdio,
    pub stdout: ProcessStdio,
    pub stderr: ProcessStdio,
    /// true 时 stdout/stderr 管道由 ProcessService 按行读取并发送事件；false 时原始管道在 `ProcessIo` 中返回。
    pub line_events: bool,
    pub encoding: ProcessEncoding,
    pub timeout: Option<Duration>,
}

impl ProcessConfig {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            working_directory: None,
            stdin: ProcessStdio::Null,
            stdout: ProcessStdio::Piped,
            stderr: ProcessStdio::Piped,
            line_events: true,
            encoding: ProcessEncoding::Utf8,
            timeout: None,
        }
    }

    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_env(
        mut self,
        env: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        self.env = env
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect();
        self
    }

    pub fn with_working_directory(mut self, dir: impl Into<PathBuf>) -> Self {
        self.working_directory = Some(dir.into());
        self
    }

    pub fn with_stdin(mut self, mode: ProcessStdio) -> Self {
        self.stdin = mode;
        self
    }

    pub fn with_stdout(mut self, mode: ProcessStdio) -> Self {
        self.stdout = mode;
        self
    }

    pub fn with_stderr(mut self, mode: ProcessStdio) -> Self {
        self.stderr = mode;
        self
    }

    pub fn with_line_events(mut self, line_events: bool) -> Self {
        self.line_events = line_events;
        self
    }

    pub fn with_encoding(mut self, encoding: ProcessEncoding) -> Self {
        self.encoding = encoding;
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    pub fn from_run_configuration(config: &RunConfiguration) -> Self {
        let mut native = Self::new(config.program.clone())
            .with_args(config.args.clone())
            .with_env(
                config
                    .env
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            );
        native.working_directory = config.working_directory.clone();
        native
    }
}

impl From<&RunConfiguration> for ProcessConfig {
    fn from(config: &RunConfiguration) -> Self {
        Self::from_run_configuration(config)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessExitReason {
    Exited,
    Stopped,
    Killed,
    Timeout,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessExit {
    pub code: Option<i32>,
    pub reason: ProcessExitReason,
}

impl ProcessExit {
    pub fn success(&self) -> bool {
        self.code == Some(0) && self.reason == ProcessExitReason::Exited
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessEvent {
    Stdout(String),
    Stderr(String),
    Exited {
        code: Option<i32>,
        reason: ProcessExitReason,
    },
}

pub struct ProcessEventStream {
    receiver: futures_mpsc::UnboundedReceiver<ProcessEvent>,
}

impl ProcessEventStream {
    pub async fn next(&mut self) -> Option<ProcessEvent> {
        self.receiver.next().await
    }

    /// 测试/假进程构造：按顺序回放给定事件后结束。
    #[cfg(any(test, feature = "test-support"))]
    pub fn from_events(events: impl IntoIterator<Item = ProcessEvent>) -> Self {
        let (sender, receiver) = futures_mpsc::unbounded();
        for event in events {
            let _ = sender.unbounded_send(event);
        }
        Self { receiver }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProcessError {
    NotFound { program: String },
    Spawn { program: String, message: String },
    Cancelled,
}

impl ProcessError {
    pub fn program(&self) -> Option<&str> {
        match self {
            Self::NotFound { program } | Self::Spawn { program, .. } => Some(program),
            Self::Cancelled => None,
        }
    }
}

impl fmt::Display for ProcessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { program } => write!(f, "未找到程序 `{program}`"),
            Self::Spawn { program, message } => {
                write!(f, "无法启动进程 `{program}`: {message}")
            }
            Self::Cancelled => f.write_str("进程执行已取消"),
        }
    }
}

impl std::error::Error for ProcessError {}

/// 原始 stdio 管道（`line_events = false` 时由调用方接管，供 LSP/DAP 等协议使用）。
pub struct ProcessIo {
    pub stdin: Option<ChildStdin>,
    pub stdout: Option<ChildStdout>,
    pub stderr: Option<ChildStderr>,
}

impl ProcessIo {
    fn empty() -> Self {
        Self {
            stdin: None,
            stdout: None,
            stderr: None,
        }
    }
}

pub struct ProcessLaunch {
    pub handle: ProcessHandle,
    pub events: ProcessEventStream,
    pub io: ProcessIo,
}

/// 完整捕获的进程结果（测试 runner / 构建工具等阻塞调用方复用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessOutput {
    pub code: Option<i32>,
    pub reason: ProcessExitReason,
    pub stdout: String,
    pub stderr: String,
}

impl ProcessOutput {
    pub fn success(&self) -> bool {
        self.code == Some(0) && self.reason == ProcessExitReason::Exited
    }
}

struct ControlState {
    process_exited: bool,
    finished: bool,
    termination_reason: Option<ProcessExitReason>,
    exit: Option<ProcessExit>,
}

struct ProcessControl {
    pid: u32,
    tree: ProcessTree,
    state: Mutex<ControlState>,
    exited: Condvar,
}

impl ProcessControl {
    fn new(pid: u32, tree: ProcessTree) -> Self {
        Self {
            pid,
            tree,
            state: Mutex::new(ControlState {
                process_exited: false,
                finished: false,
                termination_reason: None,
                exit: None,
            }),
            exited: Condvar::new(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, ControlState> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// 子进程已由 `wait` 回收，但输出事件仍在收尾；此时不能再把自然退出标记为停止/强杀。
    fn mark_process_exited(&self) {
        self.state().process_exited = true;
    }

    fn request_termination(&self, reason: ProcessExitReason) -> bool {
        let force = matches!(
            reason,
            ProcessExitReason::Killed | ProcessExitReason::Timeout | ProcessExitReason::Cancelled
        );
        let mut state = self.state();
        if state.finished || state.process_exited {
            return false;
        }
        match state.termination_reason {
            None => state.termination_reason = Some(reason),
            // 先优雅停止（Unix SIGTERM）后等待超时，允许升级为强杀。
            Some(ProcessExitReason::Stopped) if force => state.termination_reason = Some(reason),
            Some(_) => return false,
        }
        self.tree.terminate(self.pid, force);
        true
    }

    fn finish(&self, code: Option<i32>) -> ProcessExit {
        let mut state = self.state();
        let reason = state
            .termination_reason
            .unwrap_or(ProcessExitReason::Exited);
        let exit = ProcessExit { code, reason };
        state.finished = true;
        state.exit = Some(exit.clone());
        self.exited.notify_all();
        exit
    }

    fn exit(&self) -> Option<ProcessExit> {
        self.state().exit.clone()
    }

    fn wait_timeout(&self, timeout: Duration) -> Option<ProcessExit> {
        let state = self.state();
        if state.exit.is_some() {
            return state.exit.clone();
        }
        let (state, _) = self
            .exited
            .wait_timeout_while(state, timeout, |state| state.exit.is_none())
            .unwrap_or_else(|poison| poison.into_inner());
        state.exit.clone()
    }

    fn wait(&self) -> ProcessExit {
        let mut state = self.state();
        while state.exit.is_none() {
            state = self
                .exited
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
        state.exit.clone().expect("退出状态已写入")
    }
}

/// 运行中的子进程句柄；Drop 时终止进程树并等待回收。
pub struct ProcessHandle {
    control: Arc<ProcessControl>,
    _tasks: Vec<Task<()>>,
    _cancel: Option<CancelRegistration>,
}

impl ProcessHandle {
    pub fn pid(&self) -> u32 {
        self.control.pid
    }

    /// 挂接取消令牌：令牌取消时立即以 `Cancelled` 原因终止进程树。
    pub fn cancel_on(&mut self, cancel: &CancelToken) -> &mut Self {
        let control = Arc::downgrade(&self.control);
        self._cancel = Some(cancel.on_cancel(move || {
            if let Some(control) = control.upgrade() {
                control.request_termination(ProcessExitReason::Cancelled);
            }
        }));
        self
    }

    /// 请求优雅停止（Unix 发 SIGTERM 给进程组；Windows 结束 Job）；已退出返回 false。
    pub fn stop(&self) -> bool {
        self.control.request_termination(ProcessExitReason::Stopped)
    }

    /// 强杀进程树（Unix SIGKILL；Windows 结束 Job）；已退出返回 false。
    pub fn kill(&self) -> bool {
        self.control.request_termination(ProcessExitReason::Killed)
    }

    pub fn exit(&self) -> Option<ProcessExit> {
        self.control.exit()
    }

    pub fn exit_reason(&self) -> Option<ProcessExitReason> {
        self.control.exit().map(|exit| exit.reason)
    }

    /// 阻塞等待退出（Condvar 通知，无轮询）。
    pub fn wait(&self) -> ProcessExit {
        self.control.wait()
    }

    /// 带超时阻塞等待退出（Condvar 通知，无轮询）。
    pub fn wait_timeout(&self, timeout: Duration) -> Option<ProcessExit> {
        self.control.wait_timeout(timeout)
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        self.control.request_termination(ProcessExitReason::Killed);
        let _ = self.control.wait_timeout(Duration::from_secs(1));
    }
}

/// 统一进程服务；调用方共享同一套 spawn/终止/超时/编码/事件契约。
#[derive(Clone, Debug, Default)]
pub struct ProcessService;

impl ProcessService {
    pub fn new() -> Self {
        Self
    }

    /// 启动进程并返回句柄、事件流与（line_events=false 时）原始管道。
    pub fn spawn(
        &self,
        executor: &BackgroundExecutor,
        config: &ProcessConfig,
    ) -> Result<ProcessLaunch, ProcessError> {
        let (mut child, control) = spawn_child(config, false)?;
        let (tx, rx) = futures_mpsc::unbounded();
        let mut tasks = Vec::new();
        let mut io = ProcessIo::empty();

        let (stdout_done_tx, stdout_done_rx) = mpsc::channel();
        let (stderr_done_tx, stderr_done_rx) = mpsc::channel();

        if config.line_events {
            if let Some(stdout) = child.stdout.take() {
                let tx = tx.clone();
                let encoding = config.encoding;
                tasks.push(spawn_dedicated(executor, move || async move {
                    read_lines(stdout, tx, encoding, false);
                    let _ = stdout_done_tx.send(());
                }));
            } else {
                let _ = stdout_done_tx.send(());
            }
            if let Some(stderr) = child.stderr.take() {
                let tx = tx.clone();
                let encoding = config.encoding;
                tasks.push(spawn_dedicated(executor, move || async move {
                    read_lines(stderr, tx, encoding, true);
                    let _ = stderr_done_tx.send(());
                }));
            } else {
                let _ = stderr_done_tx.send(());
            }
            io.stdin = child.stdin.take();
        } else {
            io.stdin = child.stdin.take();
            io.stdout = child.stdout.take();
            io.stderr = child.stderr.take();
            let _ = stdout_done_tx.send(());
            let _ = stderr_done_tx.send(());
        }

        let wait_control = Arc::clone(&control);
        let line_events = config.line_events;
        tasks.push(spawn_dedicated(executor, move || async move {
            let mut child = child;
            let status = child.wait();
            let code = status.ok().and_then(|status| status.code());
            wait_control.mark_process_exited();
            if line_events {
                let _ = stdout_done_rx.recv_timeout(READER_DRAIN_TIMEOUT);
                let _ = stderr_done_rx.recv_timeout(READER_DRAIN_TIMEOUT);
            }
            let exit = wait_control.finish(code);
            let _ = tx.unbounded_send(ProcessEvent::Exited {
                code: exit.code,
                reason: exit.reason,
            });
        }));

        if let Some(timeout) = config.timeout {
            let timeout_control = Arc::clone(&control);
            // 超时看门狗阻塞在 Condvar 上（进程退出会提前唤醒），不是 sleep 轮询。
            let _ = std::thread::Builder::new()
                .name("keyide-process-timeout".into())
                .spawn(move || {
                    if timeout_control.wait_timeout(timeout).is_none() {
                        timeout_control.request_termination(ProcessExitReason::Timeout);
                    }
                });
        }

        Ok(ProcessLaunch {
            handle: ProcessHandle {
                control,
                _tasks: tasks,
                _cancel: None,
            },
            events: ProcessEventStream { receiver: rx },
            io,
        })
    }

    /// 启动并挂接取消令牌；预取消直接返回 `Cancelled`，运行中取消立即终止进程树。
    pub fn spawn_with_cancel(
        &self,
        executor: &BackgroundExecutor,
        config: &ProcessConfig,
        cancel: &CancelToken,
    ) -> Result<ProcessLaunch, ProcessError> {
        if cancel.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let mut launch = self.spawn(executor, config)?;
        launch.handle.cancel_on(cancel);
        Ok(launch)
    }

    /// 阻塞捕获完整 stdout/stderr 与退出码（用于测试 runner / CMake 等后台调用方）。
    ///
    /// 取消令牌会在取消时立即终止进程树并返回 [`ProcessError::Cancelled`]；超时按
    /// [`ProcessConfig::timeout`] 终止进程并在 [`ProcessOutput::reason`] 报告 `Timeout`。
    pub fn run_capture(
        &self,
        config: &ProcessConfig,
        cancel: &CancelToken,
    ) -> Result<ProcessOutput, ProcessError> {
        if cancel.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let (mut child, control) = spawn_child(config, true)?;
        let (stdout_tx, stdout_rx) = mpsc::channel();
        let stdout_thread = child.stdout.take().map(|mut stdout| {
            std::thread::spawn(move || {
                let mut buffer = Vec::new();
                let _ = stdout.read_to_end(&mut buffer);
                let _ = stdout_tx.send(buffer);
            })
        });
        let (stderr_tx, stderr_rx) = mpsc::channel();
        let stderr_thread = child.stderr.take().map(|mut stderr| {
            std::thread::spawn(move || {
                let mut buffer = Vec::new();
                let _ = stderr.read_to_end(&mut buffer);
                let _ = stderr_tx.send(buffer);
            })
        });

        let timeout_thread = config.timeout.map(|timeout| {
            let control = Arc::clone(&control);
            std::thread::spawn(move || {
                if control.wait_timeout(timeout).is_none() {
                    control.request_termination(ProcessExitReason::Timeout);
                }
            })
        });
        let cancel_guard = {
            let control = Arc::clone(&control);
            cancel.on_cancel(move || {
                control.request_termination(ProcessExitReason::Cancelled);
            })
        };

        let status = child.wait();
        let code = status.ok().and_then(|status| status.code());
        control.mark_process_exited();
        let exit = control.finish(code);
        if let Some(thread) = timeout_thread {
            let _ = thread.join();
        }
        drop(cancel_guard);

        let stdout = collect_capture_stream(stdout_rx, stdout_thread);
        let stderr = collect_capture_stream(stderr_rx, stderr_thread);
        if cancel.is_cancelled() || exit.reason == ProcessExitReason::Cancelled {
            return Err(ProcessError::Cancelled);
        }
        Ok(ProcessOutput {
            code: exit.code,
            reason: exit.reason,
            stdout: config.encoding.decode(&stdout),
            stderr: config.encoding.decode(&stderr),
        })
    }
}

/// 兼容旧入口：按行事件模式启动进程。
pub fn spawn_process(
    executor: &BackgroundExecutor,
    config: &RunConfiguration,
) -> Result<(ProcessHandle, ProcessEventStream), ProcessError> {
    let launch = ProcessService::new().spawn(executor, &ProcessConfig::from(config))?;
    let ProcessLaunch { handle, events, .. } = launch;
    Ok((handle, events))
}

fn spawn_child(
    config: &ProcessConfig,
    capture: bool,
) -> Result<(Child, Arc<ProcessControl>), ProcessError> {
    let mut command = Command::new(&config.program);
    let stdin_mode = if capture {
        ProcessStdio::Null
    } else {
        config.stdin
    };
    let stdout_mode = if capture {
        ProcessStdio::Piped
    } else {
        config.stdout
    };
    let stderr_mode = if capture {
        ProcessStdio::Piped
    } else {
        config.stderr
    };
    command
        .args(&config.args)
        .envs(
            config
                .env
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str())),
        )
        .stdin(stdio_mode(stdin_mode))
        .stdout(stdio_mode(stdout_mode))
        .stderr(stdio_mode(stderr_mode));
    if let Some(dir) = &config.working_directory {
        command.current_dir(dir);
    }
    apply_no_window(&mut command);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    let child = command
        .spawn()
        .map_err(|error| spawn_error(config, error))?;
    let pid = child.id();
    let tree = ProcessTree::attach(&child);
    Ok((child, Arc::new(ProcessControl::new(pid, tree))))
}

fn collect_capture_stream(
    receiver: mpsc::Receiver<Vec<u8>>,
    handle: Option<std::thread::JoinHandle<()>>,
) -> Vec<u8> {
    match receiver.recv_timeout(CAPTURE_READER_TIMEOUT) {
        Ok(buffer) => {
            if let Some(handle) = handle {
                let _ = handle.join();
            }
            buffer
        }
        Err(_) => Vec::new(),
    }
}

fn stdio_mode(mode: ProcessStdio) -> StdStdio {
    match mode {
        ProcessStdio::Null => StdStdio::null(),
        ProcessStdio::Piped => StdStdio::piped(),
        ProcessStdio::Inherit => StdStdio::inherit(),
    }
}

fn spawn_error(config: &ProcessConfig, error: std::io::Error) -> ProcessError {
    if error.kind() == ErrorKind::NotFound {
        ProcessError::NotFound {
            program: config.program.clone(),
        }
    } else {
        ProcessError::Spawn {
            program: config.program.clone(),
            message: error.to_string(),
        }
    }
}

fn read_lines<R: std::io::Read>(
    pipe: R,
    tx: futures_mpsc::UnboundedSender<ProcessEvent>,
    encoding: ProcessEncoding,
    stderr: bool,
) {
    let mut reader = BufReader::new(pipe);
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = decode_line(&buffer, encoding);
                let event = if stderr {
                    ProcessEvent::Stderr(line)
                } else {
                    ProcessEvent::Stdout(line)
                };
                if tx.unbounded_send(event).is_err() {
                    break;
                }
            }
        }
    }
}

fn decode_line(bytes: &[u8], encoding: ProcessEncoding) -> String {
    let mut end = bytes.len();
    if end > 0 && bytes[end - 1] == b'\n' {
        end -= 1;
        if end > 0 && bytes[end - 1] == b'\r' {
            end -= 1;
        }
    }
    encoding.decode(&bytes[..end])
}

fn apply_no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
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

/// 进程树控制：Windows 用 Job Object 连同子进程一起终止；Unix 用进程组信号。
struct ProcessTree {
    #[cfg(windows)]
    job: usize,
}

impl ProcessTree {
    #[cfg(windows)]
    fn attach(child: &Child) -> Self {
        Self {
            job: win32::attach_job(child),
        }
    }

    #[cfg(not(windows))]
    fn attach(_child: &Child) -> Self {
        Self {}
    }

    #[cfg(windows)]
    fn terminate(&self, pid: u32, _force: bool) {
        win32::terminate_job_or_process(self.job, pid, 1);
    }

    #[cfg(unix)]
    fn terminate(&self, pid: u32, force: bool) {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        let signal = if force { 9 } else { 15 };
        let group = -(pid as i32);
        let result = unsafe { kill(group, signal) };
        if result != 0 {
            unsafe {
                kill(pid as i32, signal);
            }
        }
    }

    #[cfg(not(any(windows, unix)))]
    fn terminate(&self, _pid: u32, _force: bool) {}
}

#[cfg(windows)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        win32::close_job(self.job);
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle as _;
    use std::process::Child;

    const PROCESS_TERMINATE: u32 = 0x0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> *mut c_void;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn TerminateJobObject(job: *mut c_void, exit_code: u32) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn TerminateProcess(process: *mut c_void, exit_code: u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    pub(super) fn attach_job(child: &Child) -> usize {
        unsafe {
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job.is_null() {
                return 0;
            }
            let process = child.as_raw_handle();
            if AssignProcessToJobObject(job, process) == 0 {
                CloseHandle(job);
                return 0;
            }
            job as usize
        }
    }

    pub(super) fn terminate_job_or_process(job: usize, pid: u32, exit_code: u32) {
        unsafe {
            let mut terminated = false;
            if job != 0 {
                terminated = TerminateJobObject(job as *mut c_void, exit_code) != 0;
            }
            if !terminated {
                let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if !handle.is_null() {
                    TerminateProcess(handle, exit_code);
                    CloseHandle(handle);
                }
            }
        }
    }

    pub(super) fn close_job(job: usize) {
        if job != 0 {
            unsafe {
                CloseHandle(job as *mut c_void);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_decoder_handles_utf8_crlf_and_latin1() {
        assert_eq!(
            decode_line("héllo\r\n".as_bytes(), ProcessEncoding::Utf8),
            "héllo"
        );
        assert_eq!(
            decode_line(&[b'c', b'a', b'f', 0xe9, b'\n'], ProcessEncoding::Latin1),
            "café"
        );
        assert_eq!(
            decode_line(&[0xff, 0xfe], ProcessEncoding::Utf8),
            "\u{fffd}\u{fffd}"
        );
    }
}
