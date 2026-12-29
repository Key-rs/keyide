//! Wasm 工作进程隔离：组件在独立子进程中执行，宿主调用经本地回环连接回父进程裁决。
//!
//! 父进程为每个插件维护一个可复用的工作进程；组件编译缓存只存在于工作进程内，
//! 取消、超时或工作进程崩溃时直接终止子进程，下一个命令重新拉起。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use keyide_plugin_api::PluginManifest;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::credentials::CredentialStore;
use crate::extension_host::wasm_host::{
    self, DirectHostBridge, WasmExecution, WasmHostBridge, WasmLogEntry,
};

const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
const WORKER_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const WORKER_HELLO_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_WASM_LOGS_PER_EXECUTION: usize = 512;
const WORKER_TOKEN_ENV: &str = "KEYIDE_PLUGIN_WORKER_TOKEN";
const WORKER_BINARY_ENV: &str = "KEYIDE_PLUGIN_WORKER";
const WORKER_IDLE_ENV: &str = "KEYIDE_WASM_WORKER_IDLE_MS";
const DEFAULT_WORKER_IDLE_SECS: u64 = 60;

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum WorkerCommand {
    Execute {
        command: String,
        component_path: String,
    },
    Shutdown,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum WorkerEvent {
    Hello {
        token: String,
    },
    Log {
        level: String,
        message: String,
    },
    HostCall {
        id: u64,
        call: HostCall,
    },
    Completed {
        result: Result<String, String>,
        fuel_consumed: Option<u64>,
    },
    Fatal {
        error: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum HostCall {
    ReadFile { path: String },
    HttpGet { url: String },
    GetSecret { key: String },
    SetSecret { key: String, value: String },
    DeleteSecret { key: String },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum WorkerReply {
    HostResult {
        id: u64,
        result: Result<String, String>,
    },
}

fn write_frame<T: Serialize>(stream: &mut TcpStream, value: &T) -> Result<(), String> {
    let payload =
        serde_json::to_vec(value).map_err(|error| format!("worker frame encode: {error}"))?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(format!("worker frame too large: {} bytes", payload.len()));
    }
    let len = u32::try_from(payload.len()).map_err(|_| "worker frame exceeds 4 GiB".to_string())?;
    stream
        .write_all(&len.to_be_bytes())
        .and_then(|()| stream.write_all(&payload))
        .and_then(|()| stream.flush())
        .map_err(|error| format!("worker transport write failed: {error}"))
}

fn read_frame<T: DeserializeOwned>(stream: &mut TcpStream) -> Result<T, String> {
    let mut header = [0u8; 4];
    stream
        .read_exact(&mut header)
        .map_err(|error| format!("worker transport read failed: {error}"))?;
    let len = u32::from_be_bytes(header) as usize;
    if len == 0 || len > MAX_FRAME_BYTES {
        return Err(format!("invalid worker frame length: {len}"));
    }
    let mut payload = vec![0u8; len];
    stream
        .read_exact(&mut payload)
        .map_err(|error| format!("worker transport read failed: {error}"))?;
    serde_json::from_slice(&payload).map_err(|error| format!("worker frame decode: {error}"))
}

pub(crate) struct WorkerJob {
    pub command: String,
    pub component_path: PathBuf,
    pub manifest: PluginManifest,
    pub project_root: Option<PathBuf>,
    pub plugin_id: String,
    pub audit_path: Option<PathBuf>,
    pub credential_store: Option<Arc<dyn CredentialStore>>,
    pub cancel: Arc<AtomicBool>,
    pub reply: mpsc::Sender<Result<WasmExecution, String>>,
}

pub(crate) struct WasmWorkerHandle {
    sender: mpsc::Sender<WorkerJob>,
    child: Arc<std::sync::Mutex<Option<Child>>>,
    alive: Arc<AtomicBool>,
}

impl WasmWorkerHandle {
    pub(crate) fn spawn(binary: PathBuf) -> Result<Self, String> {
        let (sender, receiver) = mpsc::channel::<WorkerJob>();
        let child = Arc::new(std::sync::Mutex::new(None));
        let alive = Arc::new(AtomicBool::new(true));
        let thread_child = child.clone();
        let thread_alive = alive.clone();
        std::thread::Builder::new()
            .name("keyide-wasm-worker".to_string())
            .spawn(move || worker_thread(binary, receiver, thread_child, thread_alive))
            .map_err(|error| format!("无法启动 Wasm 工作进程线程: {error}"))?;
        Ok(Self {
            sender,
            child,
            alive,
        })
    }

    pub(crate) fn send(&self, job: WorkerJob) -> Result<(), String> {
        self.sender
            .send(job)
            .map_err(|_| "Wasm 工作进程已退出".to_string())
    }

    pub(crate) fn is_alive(&self) -> bool {
        if !self.alive.load(Ordering::SeqCst) {
            return false;
        }
        if let Ok(mut guard) = self.child.lock()
            && let Some(child) = guard.as_mut()
            && let Ok(Some(_)) = child.try_wait()
        {
            return false;
        }
        true
    }

    pub(crate) fn pid(&self) -> Option<u32> {
        let mut guard = self.child.lock().ok()?;
        let child = guard.as_mut()?;
        if let Ok(Some(_)) = child.try_wait() {
            return None;
        }
        Some(child.id())
    }

    pub(crate) fn kill(&self) {
        if let Ok(mut guard) = self.child.lock()
            && let Some(child) = guard.as_mut()
        {
            let _ = child.kill();
        }
    }
}

impl Drop for WasmWorkerHandle {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        self.kill();
    }
}

fn kill_child(child: &Arc<std::sync::Mutex<Option<Child>>>) {
    if let Ok(mut guard) = child.lock()
        && let Some(child) = guard.as_mut()
    {
        let _ = child.kill();
    }
}

fn child_exit_status(child: &Arc<std::sync::Mutex<Option<Child>>>) -> Option<String> {
    let mut guard = child.lock().ok()?;
    let process = guard.as_mut()?;
    match process.try_wait() {
        Ok(Some(status)) => Some(format!("Wasm 工作进程提前退出: {status}")),
        _ => None,
    }
}

fn cancelled_execution(logs: Vec<WasmLogEntry>) -> WasmExecution {
    WasmExecution {
        result: Err("wasm execution cancelled".to_string()),
        logs,
        fuel_consumed: None,
    }
}

fn worker_thread(
    binary: PathBuf,
    receiver: mpsc::Receiver<WorkerJob>,
    child: Arc<std::sync::Mutex<Option<Child>>>,
    alive: Arc<AtomicBool>,
) {
    let mut session: Option<WorkerSession> = None;
    let idle_timeout = worker_idle_timeout();
    loop {
        let job = match receiver.recv_timeout(idle_timeout) {
            Ok(job) => job,
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if job.cancel.load(Ordering::SeqCst) {
            alive.store(false, Ordering::SeqCst);
            let _ = job.reply.send(Ok(cancelled_execution(Vec::new())));
            break;
        }
        if session.is_none() {
            match WorkerSession::start(&binary, &child, &job.cancel) {
                Ok(started) => session = Some(started),
                Err(StartError::Cancelled) => {
                    alive.store(false, Ordering::SeqCst);
                    let _ = job.reply.send(Ok(cancelled_execution(Vec::new())));
                    break;
                }
                Err(StartError::Failed(error)) => {
                    alive.store(false, Ordering::SeqCst);
                    let _ = job.reply.send(Err(error));
                    break;
                }
            }
        }
        let Some(current) = session.as_mut() else {
            alive.store(false, Ordering::SeqCst);
            let _ = job.reply.send(Err("Wasm 工作进程不可用".to_string()));
            break;
        };
        let (result, healthy) = current.execute(&job);
        if !healthy {
            alive.store(false, Ordering::SeqCst);
            let _ = job.reply.send(result);
            break;
        }
        let _ = job.reply.send(result);
    }
    if let Ok(mut guard) = child.lock()
        && let Some(mut process) = guard.take()
    {
        let _ = process.kill();
        let _ = process.wait();
    }
    alive.store(false, Ordering::SeqCst);
}

fn worker_idle_timeout() -> Duration {
    std::env::var(WORKER_IDLE_ENV)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(|millis| Duration::from_millis(millis.clamp(10, 300_000)))
        .unwrap_or_else(|| Duration::from_secs(DEFAULT_WORKER_IDLE_SECS))
}

enum StartError {
    Cancelled,
    Failed(String),
}

struct WorkerSession {
    stream: TcpStream,
}

impl WorkerSession {
    fn start(
        binary: &Path,
        child: &Arc<std::sync::Mutex<Option<Child>>>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Self, StartError> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|error| {
            StartError::Failed(format!("无法绑定 Wasm 工作进程回环端口: {error}"))
        })?;
        listener
            .set_nonblocking(true)
            .map_err(|error| StartError::Failed(format!("无法配置 Wasm 工作进程监听: {error}")))?;
        let address = listener.local_addr().map_err(|error| {
            StartError::Failed(format!("无法读取 Wasm 工作进程监听地址: {error}"))
        })?;
        let token = generate_token().map_err(StartError::Failed)?;
        let mut command = Command::new(binary);
        command
            .arg("--connect")
            .arg(address.to_string())
            .env_clear()
            .envs(worker_environment(&token))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let process = command.spawn().map_err(|error| {
            StartError::Failed(format!(
                "无法启动 Wasm 工作进程 {}: {error}",
                binary.display()
            ))
        })?;
        if let Ok(mut guard) = child.lock() {
            *guard = Some(process);
        }
        let deadline = Instant::now() + WORKER_CONNECT_TIMEOUT;
        let mut stream = loop {
            if cancel.load(Ordering::SeqCst) {
                kill_child(child);
                return Err(StartError::Cancelled);
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).map_err(|error| {
                        StartError::Failed(format!("无法配置 Wasm 工作进程连接: {error}"))
                    })?;
                    stream.set_nodelay(true).map_err(|error| {
                        StartError::Failed(format!("无法配置 Wasm 工作进程连接: {error}"))
                    })?;
                    break stream;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if let Some(status) = child_exit_status(child) {
                        kill_child(child);
                        return Err(StartError::Failed(status));
                    }
                    if Instant::now() >= deadline {
                        kill_child(child);
                        return Err(StartError::Failed("Wasm 工作进程连接超时".to_string()));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => {
                    kill_child(child);
                    return Err(StartError::Failed(format!(
                        "Wasm 工作进程连接失败: {error}"
                    )));
                }
            }
        };
        stream
            .set_read_timeout(Some(WORKER_HELLO_TIMEOUT))
            .map_err(|error| StartError::Failed(format!("无法配置 Wasm 握手超时: {error}")))?;
        let hello = read_frame::<WorkerEvent>(&mut stream).map_err(|error| {
            kill_child(child);
            StartError::Failed(format!("Wasm 工作进程握手失败: {error}"))
        })?;
        match hello {
            WorkerEvent::Hello { token: received } if received == token => {}
            _ => {
                kill_child(child);
                return Err(StartError::Failed(
                    "Wasm 工作进程握手令牌不匹配".to_string(),
                ));
            }
        }
        stream
            .set_read_timeout(None)
            .map_err(|error| StartError::Failed(format!("无法清除 Wasm 握手超时: {error}")))?;
        Ok(Self { stream })
    }

    fn execute(&mut self, job: &WorkerJob) -> (Result<WasmExecution, String>, bool) {
        if job.cancel.load(Ordering::SeqCst) {
            return (Ok(cancelled_execution(Vec::new())), false);
        }
        let command = WorkerCommand::Execute {
            command: job.command.clone(),
            component_path: job.component_path.to_string_lossy().into_owned(),
        };
        if let Err(error) = write_frame(&mut self.stream, &command) {
            return (
                self.transport_error(error, job.cancel.as_ref(), Vec::new()),
                false,
            );
        }
        let bridge = DirectHostBridge::new(job.manifest.clone(), job.project_root.clone())
            .with_audit(job.plugin_id.clone(), job.audit_path.clone())
            .with_credentials(job.credential_store.clone());
        let mut logs = Vec::new();
        loop {
            match read_frame::<WorkerEvent>(&mut self.stream) {
                Ok(WorkerEvent::Log { level, message }) => {
                    if logs.len() < MAX_WASM_LOGS_PER_EXECUTION {
                        logs.push(WasmLogEntry { level, message });
                    }
                }
                Ok(WorkerEvent::HostCall { id, call }) => {
                    let result = match call {
                        HostCall::ReadFile { path } => bridge.read_workspace_file(&path),
                        HostCall::HttpGet { url } => {
                            fetch_url_cancellable(bridge.clone(), url, job.cancel.clone())
                        }
                        HostCall::GetSecret { key } => bridge.get_secret(&key).and_then(|value| {
                            serde_json::to_string(&value)
                                .map_err(|error| format!("secret encode failed: {error}"))
                        }),
                        HostCall::SetSecret { key, value } => {
                            bridge.set_secret(&key, &value).map(|flag| flag.to_string())
                        }
                        HostCall::DeleteSecret { key } => {
                            bridge.delete_secret(&key).map(|flag| flag.to_string())
                        }
                    };
                    if job.cancel.load(Ordering::SeqCst)
                        && result
                            .as_ref()
                            .is_err_and(|error| error == "wasm execution cancelled")
                    {
                        return (Ok(cancelled_execution(logs)), false);
                    }
                    if let Err(error) =
                        write_frame(&mut self.stream, &WorkerReply::HostResult { id, result })
                    {
                        return (
                            self.transport_error(error, job.cancel.as_ref(), logs),
                            false,
                        );
                    }
                }
                Ok(WorkerEvent::Completed {
                    result,
                    fuel_consumed,
                }) => {
                    return (
                        Ok(WasmExecution {
                            result,
                            logs,
                            fuel_consumed,
                        }),
                        true,
                    );
                }
                Ok(WorkerEvent::Fatal { error }) => return (Err(error), true),
                Ok(WorkerEvent::Hello { .. }) => {
                    return (Err("Wasm 工作进程协议错误: 重复握手".to_string()), false);
                }
                Err(error) => {
                    return (
                        self.transport_error(error, job.cancel.as_ref(), logs),
                        false,
                    );
                }
            }
        }
    }

    fn transport_error(
        &self,
        error: String,
        cancel: &AtomicBool,
        logs: Vec<WasmLogEntry>,
    ) -> Result<WasmExecution, String> {
        if cancel.load(Ordering::SeqCst) {
            Ok(cancelled_execution(logs))
        } else {
            Err(format!("Wasm 工作进程异常退出: {error}"))
        }
    }
}

fn worker_environment(token: &str) -> Vec<(String, String)> {
    let mut env = Vec::new();
    #[cfg(windows)]
    {
        for key in ["SYSTEMROOT", "WINDIR", "TEMP", "TMP"] {
            if let Ok(value) = std::env::var(key)
                && !value.is_empty()
            {
                env.push((key.to_string(), value));
            }
        }
        if !env
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("SYSTEMROOT"))
        {
            env.push(("SYSTEMROOT".to_string(), r"C:\Windows".to_string()));
        }
        if !env
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("WINDIR"))
        {
            env.push(("WINDIR".to_string(), r"C:\Windows".to_string()));
        }
    }
    env.push((WORKER_TOKEN_ENV.to_string(), token.to_string()));
    env
}

fn fetch_url_cancellable(
    bridge: DirectHostBridge,
    url: String,
    cancel: Arc<AtomicBool>,
) -> Result<String, String> {
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("keyide-wasm-http".to_string())
        .spawn(move || {
            let _ = sender.send(bridge.fetch_url(&url));
        })
        .map_err(|error| format!("无法启动 HTTP 代理线程: {error}"))?;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("wasm execution cancelled".to_string());
        }
        match receiver.recv_timeout(Duration::from_millis(20)) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("HTTP 代理线程意外退出".to_string());
            }
        }
    }
}

fn generate_token() -> Result<String, String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "无法生成 Wasm 工作进程令牌".to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// 解析工作进程可执行文件：环境变量优先，其次与当前程序同目录，再次构建目录。
pub(crate) fn resolve_worker_binary() -> Result<PathBuf, String> {
    if let Ok(configured) = std::env::var(WORKER_BINARY_ENV) {
        let path = PathBuf::from(configured);
        if path.is_file() {
            return Ok(path);
        }
    }
    let name = if cfg!(windows) {
        "keyide-plugin-worker.exe"
    } else {
        "keyide-plugin-worker"
    };
    let mut candidates = Vec::new();
    if let Ok(current) = std::env::current_exe() {
        if let Some(parent) = current.parent() {
            candidates.push(parent.join(name));
        }
        for ancestor in current.ancestors() {
            candidates.push(ancestor.join(name));
            candidates.push(ancestor.join("debug").join(name));
            candidates.push(ancestor.join("release").join(name));
            candidates.push(ancestor.join("target").join("debug").join(name));
            candidates.push(ancestor.join("target").join("release").join(name));
        }
    }
    if let Some(workspace) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
        candidates.push(workspace.join("target").join("debug").join(name));
        candidates.push(workspace.join("target").join("release").join(name));
    }
    candidates
        .into_iter()
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| {
            format!(
                "找不到 Wasm 工作进程 {name}；请将 keyide-plugin-worker 与主程序放在同一目录，或设置 {WORKER_BINARY_ENV}"
            )
        })
}

/// 工作进程入口：连接父进程回环端口并循环执行 `Execute` 命令。
pub fn run_worker_process() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut connect = None;
    while let Some(arg) = args.next() {
        if arg == "--connect" {
            connect = args.next();
        }
    }
    let address = connect.ok_or_else(|| "缺少 --connect 参数".to_string())?;
    let token =
        std::env::var(WORKER_TOKEN_ENV).map_err(|_| format!("缺少环境变量 {WORKER_TOKEN_ENV}"))?;
    let mut stream = TcpStream::connect(&address)
        .map_err(|error| format!("无法连接父进程 {address}: {error}"))?;
    let _ = stream.set_nodelay(true);
    write_frame(&mut stream, &WorkerEvent::Hello { token })?;
    loop {
        let command = match read_frame::<WorkerCommand>(&mut stream) {
            Ok(command) => command,
            Err(error) if error.contains("worker transport read failed") => return Ok(()),
            Err(error) => return Err(error),
        };
        match command {
            WorkerCommand::Execute {
                command,
                component_path,
            } => {
                let reader = stream
                    .try_clone()
                    .map_err(|error| format!("无法克隆工作进程连接: {error}"))?;
                let writer = stream
                    .try_clone()
                    .map_err(|error| format!("无法克隆工作进程连接: {error}"))?;
                let bridge = Box::new(ProxyBridge {
                    writer,
                    reader,
                    next_id: 0,
                    logs_sent: 0,
                });
                let execution = wasm_host::execute_component_with_bridge(
                    Path::new(&component_path),
                    &command,
                    bridge,
                    Arc::new(AtomicBool::new(false)),
                );
                match execution {
                    Ok(execution) => write_frame(
                        &mut stream,
                        &WorkerEvent::Completed {
                            result: execution.result,
                            fuel_consumed: execution.fuel_consumed,
                        },
                    )?,
                    Err(error) => {
                        write_frame(&mut stream, &WorkerEvent::Fatal { error })?;
                    }
                }
            }
            WorkerCommand::Shutdown => return Ok(()),
        }
    }
}

struct ProxyBridge {
    writer: TcpStream,
    reader: TcpStream,
    next_id: u64,
    logs_sent: usize,
}

impl ProxyBridge {
    fn call(&mut self, call: HostCall) -> Result<String, String> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        write_frame(&mut self.writer, &WorkerEvent::HostCall { id, call })
            .map_err(|error| format!("host bridge write failed: {error}"))?;
        loop {
            match read_frame::<WorkerReply>(&mut self.reader)? {
                WorkerReply::HostResult {
                    id: received,
                    result,
                } if received == id => {
                    return result;
                }
                WorkerReply::HostResult { .. } => continue,
            }
        }
    }
}

impl WasmHostBridge for ProxyBridge {
    fn log(&mut self, level: &str, message: &str) {
        if self.logs_sent >= MAX_WASM_LOGS_PER_EXECUTION {
            return;
        }
        self.logs_sent += 1;
        let _ = write_frame(
            &mut self.writer,
            &WorkerEvent::Log {
                level: level.to_string(),
                message: message.to_string(),
            },
        );
    }

    fn read_file(&mut self, path: &str) -> Result<String, String> {
        self.call(HostCall::ReadFile {
            path: path.to_string(),
        })
    }

    fn http_get(&mut self, url: &str) -> Result<String, String> {
        self.call(HostCall::HttpGet {
            url: url.to_string(),
        })
    }

    fn get_secret(&mut self, key: &str) -> Result<Option<String>, String> {
        let encoded = self.call(HostCall::GetSecret {
            key: key.to_string(),
        })?;
        serde_json::from_str(&encoded).map_err(|error| format!("secret decode failed: {error}"))
    }

    fn set_secret(&mut self, key: &str, value: &str) -> Result<bool, String> {
        let encoded = self.call(HostCall::SetSecret {
            key: key.to_string(),
            value: value.to_string(),
        })?;
        encoded
            .parse::<bool>()
            .map_err(|error| format!("secret bool decode failed: {error}"))
    }

    fn delete_secret(&mut self, key: &str) -> Result<bool, String> {
        let encoded = self.call(HostCall::DeleteSecret {
            key: key.to_string(),
        })?;
        encoded
            .parse::<bool>()
            .map_err(|error| format!("secret bool decode failed: {error}"))
    }
}
