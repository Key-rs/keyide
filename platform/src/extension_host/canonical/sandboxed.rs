//! 沙箱原生进程：Windows AppContainer 零能力启动 + 宿主能力代理（P6）。
//!
//! 子进程没有网络/用户文件/子进程令牌能力，只能通过继承的匿名管道向宿主请求清单已授权的
//! 工作区只读、HTTPS GET 与 secrets 操作。包目录只读/执行 ACL 与 Job Object 限制保持不变。
//! 非 Windows 平台在实现对应沙箱前明确拒绝启动，绝不回退非沙箱。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use keyide_plugin_api::native_broker::{REQUEST_HANDLE_ENV, RESPONSE_HANDLE_ENV};
use keyide_plugin_api::{PluginManifest, PluginRuntime};

use super::sandbox_broker::SandboxBroker;
#[cfg(windows)]
use super::sandbox_broker::serve;
use super::{PluginLogEntry, push_log_shared};

#[cfg(windows)]
use std::collections::BTreeMap;
#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::fs::File;
#[cfg(windows)]
use std::mem::size_of;
#[cfg(windows)]
use std::os::windows::io::FromRawHandle;
#[cfg(windows)]
use std::ptr::{null, null_mut};

#[cfg(windows)]
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
    LocalFree, SetHandleInformation, WAIT_OBJECT_0,
};
#[cfg(windows)]
use windows_sys::Win32::Security::Authorization::{
    BuildTrusteeWithSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetSecurityInfo, SE_FILE_OBJECT,
    SetEntriesInAclW,
};
#[cfg(windows)]
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
#[cfg(windows)]
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, FreeSid, InitializeSecurityDescriptor, PSID, SECURITY_ATTRIBUTES,
    SECURITY_CAPABILITIES, SECURITY_DESCRIPTOR, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
    SetFileSecurityW, SetSecurityDescriptorDacl,
};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, READ_CONTROL, WRITE_DAC,
};
#[cfg(windows)]
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};
#[cfg(windows)]
use windows_sys::Win32::System::Pipes::CreatePipe;
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

pub struct SandboxedProcessHandle {
    pub pid: u32,
    project_root: Option<PathBuf>,
    #[cfg(windows)]
    process: HANDLE,
    #[cfg(windows)]
    job: Option<SandboxJob>,
    #[cfg(windows)]
    broker: Option<BrokerThread>,
}

#[cfg(windows)]
struct BrokerThread {
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(windows)]
impl BrokerThread {
    fn join(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(windows)]
impl Drop for BrokerThread {
    fn drop(&mut self) {
        self.join();
    }
}

impl SandboxedProcessHandle {
    pub fn spawn(
        manifest: &PluginManifest,
        package_dir: &Path,
        logs: Arc<Mutex<Vec<PluginLogEntry>>>,
        project_root: Option<PathBuf>,
        broker: SandboxBroker,
    ) -> Result<Self, String> {
        if !matches!(manifest.runtime, PluginRuntime::SandboxedProcess { .. }) {
            return Err("manifest runtime is not sandboxed_process".to_string());
        }
        #[cfg(windows)]
        {
            spawn_windows(manifest, package_dir, logs, project_root, broker)
        }
        #[cfg(not(windows))]
        {
            let _ = (manifest, package_dir, logs, project_root, broker);
            Err("sandboxed_process 当前仅支持 Windows AppContainer".to_string())
        }
    }

    pub fn project_root(&self) -> Option<&Path> {
        self.project_root.as_deref()
    }

    pub fn try_wait(&mut self) -> Option<String> {
        #[cfg(windows)]
        {
            unsafe {
                if WaitForSingleObject(self.process, 0) == WAIT_OBJECT_0 {
                    return Some(exit_reason(self.process));
                }
            }
            None
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    pub fn stop(&mut self) -> String {
        let reason = if let Some(reason) = self.try_wait() {
            reason
        } else {
            #[cfg(windows)]
            {
                if let Some(job) = self.job.as_ref() {
                    let _ = job.terminate();
                }
                unsafe {
                    TerminateProcess(self.process, 1);
                    WaitForSingleObject(self.process, 5000);
                }
                format!("stopped ({})", exit_reason(self.process))
            }
            #[cfg(not(windows))]
            {
                "stopped".to_string()
            }
        };
        #[cfg(windows)]
        if let Some(mut broker) = self.broker.take() {
            broker.join();
        }
        reason
    }
}

impl Drop for SandboxedProcessHandle {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            unsafe {
                if WaitForSingleObject(self.process, 0) != WAIT_OBJECT_0 {
                    if let Some(job) = self.job.as_ref() {
                        let _ = job.terminate();
                    }
                    TerminateProcess(self.process, 1);
                    WaitForSingleObject(self.process, 5000);
                }
            }
            if let Some(mut broker) = self.broker.take() {
                broker.join();
            }
            unsafe {
                CloseHandle(self.process);
            }
        }
    }
}

#[cfg(windows)]
fn exit_reason(process: HANDLE) -> String {
    let mut code = 0u32;
    unsafe {
        if GetExitCodeProcess(process, &mut code) != 0 {
            format!("exit code {code}")
        } else {
            "wait failed: cannot read exit code".to_string()
        }
    }
}

#[cfg(windows)]
struct SandboxJob {
    handle: HANDLE,
}

#[cfg(windows)]
impl SandboxJob {
    fn create() -> Result<Self, String> {
        unsafe {
            let handle = CreateJobObjectW(null(), null());
            if handle.is_null() {
                return Err("cannot create sandbox Job Object".to_string());
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            info.BasicLimitInformation.ActiveProcessLimit = 1;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(handle);
                return Err("cannot configure sandbox Job Object".to_string());
            }
            Ok(Self { handle })
        }
    }

    fn assign(&self, process: HANDLE) -> Result<(), String> {
        let ok = unsafe { AssignProcessToJobObject(self.handle, process) };
        if ok == 0 {
            Err("cannot assign sandbox process to Job Object".to_string())
        } else {
            Ok(())
        }
    }

    fn terminate(&self) -> Result<(), String> {
        let ok = unsafe { TerminateJobObject(self.handle, 1) };
        if ok == 0 {
            Err("cannot terminate sandbox Job Object".to_string())
        } else {
            Ok(())
        }
    }
}

#[cfg(windows)]
impl Drop for SandboxJob {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

#[cfg(windows)]
struct SidGuard(PSID);

#[cfg(windows)]
impl Drop for SidGuard {
    fn drop(&mut self) {
        unsafe {
            FreeSid(self.0);
        }
    }
}

#[cfg(windows)]
fn appcontainer_name(plugin_id: &str) -> Result<String, String> {
    let sanitized: String = plugin_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .take(44)
        .collect();
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in plugin_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let name = format!("keyide.{sanitized}.{hash:016x}");
    if name.len() >= 64 {
        return Err("AppContainer 名称过长".to_string());
    }
    Ok(name)
}

#[cfg(windows)]
fn wide_text(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn create_or_derive_sid(name: &[u16]) -> Result<SidGuard, String> {
    unsafe {
        let mut sid: PSID = null_mut();
        let hr = CreateAppContainerProfile(
            name.as_ptr(),
            name.as_ptr(),
            name.as_ptr(),
            null(),
            0,
            &mut sid,
        );
        if hr >= 0 {
            if sid.is_null() {
                return Err("CreateAppContainerProfile returned null SID".to_string());
            }
            return Ok(SidGuard(sid));
        }
        if hr as u32 == (0x8007_0000u32 | ERROR_ALREADY_EXISTS) {
            let derive = DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid);
            if derive >= 0 && !sid.is_null() {
                return Ok(SidGuard(sid));
            }
            return Err(format!(
                "DeriveAppContainerSidFromAppContainerName failed: 0x{:08x}",
                derive as u32
            ));
        }
        Err(format!(
            "CreateAppContainerProfile failed: 0x{:08x}",
            hr as u32
        ))
    }
}

#[cfg(windows)]
fn wide_path(path: &Path) -> Result<Vec<u16>, String> {
    let text = path.to_string_lossy();
    if text.contains('\0') {
        return Err("path contains NUL".to_string());
    }
    Ok(text.encode_utf16().chain(std::iter::once(0)).collect())
}

#[cfg(windows)]
fn grant_package_access(root: &Path, sid: PSID) -> Result<(), String> {
    if !root.is_dir() {
        return Err(format!(
            "package directory {} does not exist",
            root.display()
        ));
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let is_dir = path.is_dir();
        grant_single_path(&path, sid, is_dir)?;
        if is_dir && let Ok(entries) = std::fs::read_dir(&path) {
            for entry in entries.flatten() {
                stack.push(entry.path());
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn grant_single_path(path: &Path, sid: PSID, is_dir: bool) -> Result<(), String> {
    modify_acl(path, sid, FILE_GENERIC_READ | FILE_GENERIC_EXECUTE, is_dir)
}

#[cfg(windows)]
fn modify_acl(path: &Path, sid: PSID, permissions: u32, is_dir: bool) -> Result<(), String> {
    let path_w = wide_path(path)?;
    unsafe {
        let handle = CreateFileW(
            path_w.as_ptr(),
            READ_CONTROL | WRITE_DAC,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return Err(format!(
                "CreateFileW {} for ACL failed: {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }
        let mut old_dacl: *mut windows_sys::Win32::Security::ACL = null_mut();
        let mut sd: windows_sys::Win32::Security::PSECURITY_DESCRIPTOR = null_mut();
        let error = GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut old_dacl,
            null_mut(),
            &mut sd,
        );
        if error != 0 {
            CloseHandle(handle);
            return Err(format!(
                "GetSecurityInfo {} failed: {error}",
                path.display()
            ));
        }
        let mut trustee: windows_sys::Win32::Security::Authorization::TRUSTEE_W =
            std::mem::zeroed();
        BuildTrusteeWithSidW(&mut trustee, sid);
        let explicit = EXPLICIT_ACCESS_W {
            grfAccessPermissions: permissions,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: if is_dir {
                SUB_CONTAINERS_AND_OBJECTS_INHERIT
            } else {
                0
            },
            Trustee: trustee,
        };
        let mut new_dacl: *mut windows_sys::Win32::Security::ACL = null_mut();
        let acl_error = SetEntriesInAclW(1, &explicit, old_dacl, &mut new_dacl);
        if acl_error != 0 {
            LocalFree(sd as _);
            CloseHandle(handle);
            return Err(format!(
                "SetEntriesInAclW {} failed: {acl_error}",
                path.display()
            ));
        }
        let mut security_descriptor: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let initialized = InitializeSecurityDescriptor(
            &mut security_descriptor as *mut _
                as windows_sys::Win32::Security::PSECURITY_DESCRIPTOR,
            1,
        );
        let dacl_set = if initialized != 0 {
            SetSecurityDescriptorDacl(
                &mut security_descriptor as *mut _
                    as windows_sys::Win32::Security::PSECURITY_DESCRIPTOR,
                1,
                new_dacl,
                0,
            )
        } else {
            0
        };
        let set_ok = if dacl_set != 0 {
            SetFileSecurityW(
                path_w.as_ptr(),
                DACL_SECURITY_INFORMATION,
                &security_descriptor as *const _
                    as windows_sys::Win32::Security::PSECURITY_DESCRIPTOR,
            )
        } else {
            0
        };
        let last_error = std::io::Error::last_os_error();
        LocalFree(new_dacl as _);
        LocalFree(sd as _);
        CloseHandle(handle);
        if set_ok == 0 {
            return Err(format!(
                "SetFileSecurityW {} failed: {last_error}",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn quote_windows_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    if !arg.chars().any(|ch| matches!(ch, ' ' | '\t' | '"')) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => {
                backslashes += 1;
                out.push('\\');
            }
            '"' => {
                out.push_str(&"\\".repeat(backslashes));
                out.push_str("\\\"");
                backslashes = 0;
            }
            other => {
                out.push(other);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes));
    out.push('"');
    out
}

#[cfg(windows)]
fn sandbox_env(
    manifest_env: &BTreeMap<String, String>,
    request_handle: HANDLE,
    response_handle: HANDLE,
) -> Vec<u16> {
    let mut env = BTreeMap::new();
    for key in [
        "PATH",
        "PATHEXT",
        "SYSTEMROOT",
        "WINDIR",
        "COMSPEC",
        "LOCALAPPDATA",
    ] {
        if let Ok(value) = std::env::var(key)
            && !value.is_empty()
        {
            env.insert(key.to_string(), value);
        }
    }
    for key in ["SYSTEMROOT", "WINDIR"] {
        if !env.contains_key(key) {
            env.insert(key.to_string(), r"C:\Windows".to_string());
        }
    }
    if !env.contains_key("LOCALAPPDATA")
        && let Ok(profile) = std::env::var("USERPROFILE")
    {
        env.insert(
            "LOCALAPPDATA".to_string(),
            Path::new(&profile)
                .join("AppData")
                .join("Local")
                .to_string_lossy()
                .into_owned(),
        );
    }
    for (key, value) in manifest_env {
        env.insert(key.clone(), value.clone());
    }
    // 宿主最后写入，覆盖清单中可能出现的同名变量；句柄由父进程继承并列入 HANDLE_LIST。
    env.insert(
        REQUEST_HANDLE_ENV.to_string(),
        (request_handle as usize).to_string(),
    );
    env.insert(
        RESPONSE_HANDLE_ENV.to_string(),
        (response_handle as usize).to_string(),
    );
    let mut block = Vec::new();
    for (key, value) in env {
        block.extend(format!("{key}={value}").encode_utf16());
        block.push(0);
    }
    block.push(0);
    block
}

#[cfg(windows)]
fn create_inheritable_pipe() -> Result<(HANDLE, HANDLE), String> {
    unsafe {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: null_mut(),
            bInheritHandle: 1,
        };
        let mut read: HANDLE = null_mut();
        let mut write: HANDLE = null_mut();
        if CreatePipe(&mut read, &mut write, &attributes, 0) == 0 {
            return Err("cannot create sandbox pipe".to_string());
        }
        // The parent side read handle must not be inherited by the child.
        SetHandleInformation(read, HANDLE_FLAG_INHERIT, 0);
        Ok((read, write))
    }
}
#[cfg(windows)]
unsafe fn close_handles(handles: &[HANDLE]) {
    for &handle in handles {
        if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(handle);
            }
        }
    }
}

#[cfg(windows)]
struct PipeSet {
    stdin_read: HANDLE,
    stdin_write: HANDLE,
    stdout_read: HANDLE,
    stdout_write: HANDLE,
    stderr_read: HANDLE,
    stderr_write: HANDLE,
    request_read: HANDLE,
    request_write: HANDLE,
    response_read: HANDLE,
    response_write: HANDLE,
}

#[cfg(windows)]
impl PipeSet {
    fn create() -> Result<Self, String> {
        let (stdin_read, stdin_write) = create_inheritable_pipe()?;
        let (stdout_read, stdout_write) = match create_inheritable_pipe() {
            Ok(pair) => pair,
            Err(error) => {
                unsafe { close_handles(&[stdin_read, stdin_write]) };
                return Err(error);
            }
        };
        let (stderr_read, stderr_write) = match create_inheritable_pipe() {
            Ok(pair) => pair,
            Err(error) => {
                unsafe { close_handles(&[stdin_read, stdin_write, stdout_read, stdout_write]) };
                return Err(error);
            }
        };
        let (request_read, request_write) = match create_inheritable_pipe() {
            Ok(pair) => pair,
            Err(error) => {
                unsafe {
                    close_handles(&[
                        stdin_read,
                        stdin_write,
                        stdout_read,
                        stdout_write,
                        stderr_read,
                        stderr_write,
                    ]);
                }
                return Err(error);
            }
        };
        let (response_read, response_write) = match create_inheritable_pipe() {
            Ok(pair) => pair,
            Err(error) => {
                unsafe {
                    close_handles(&[
                        stdin_read,
                        stdin_write,
                        stdout_read,
                        stdout_write,
                        stderr_read,
                        stderr_write,
                        request_read,
                        request_write,
                    ]);
                }
                return Err(error);
            }
        };
        Ok(Self {
            stdin_read,
            stdin_write,
            stdout_read,
            stdout_write,
            stderr_read,
            stderr_write,
            request_read,
            request_write,
            response_read,
            response_write,
        })
    }

    unsafe fn close_all(&self) {
        unsafe {
            close_handles(&[
                self.stdin_read,
                self.stdin_write,
                self.stdout_read,
                self.stdout_write,
                self.stderr_read,
                self.stderr_write,
                self.request_read,
                self.request_write,
                self.response_read,
                self.response_write,
            ]);
        }
    }

    unsafe fn close_child_ends_and_stdin(&self) {
        unsafe {
            close_handles(&[
                self.stdin_read,
                self.stdin_write,
                self.stdout_write,
                self.stderr_write,
                self.request_write,
                self.response_read,
            ]);
        }
    }

    unsafe fn close_parent_ends(&self) {
        unsafe {
            close_handles(&[
                self.stdout_read,
                self.stderr_read,
                self.request_read,
                self.response_write,
            ]);
        }
    }
}

#[cfg(windows)]
fn spawn_windows(
    manifest: &PluginManifest,
    package_dir: &Path,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
    project_root: Option<PathBuf>,
    broker: SandboxBroker,
) -> Result<SandboxedProcessHandle, String> {
    let PluginRuntime::SandboxedProcess {
        program,
        args,
        env,
        working_directory,
    } = &manifest.runtime
    else {
        return Err("manifest runtime is not sandboxed_process".to_string());
    };
    if !(program.starts_with("./") || program.starts_with(".\\")) {
        return Err("sandboxed_process 需要包内 ./ 相对 program".to_string());
    }
    let executable = super::trusted::resolve_program(package_dir, program)?;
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
    let package_canonical = package_dir
        .canonicalize()
        .map_err(|error| format!("cannot resolve package directory: {error}"))?;
    let executable_wide = wide_path(&executable)?;
    let cwd_wide = wide_path(&cwd)?;
    let app_name = appcontainer_name(&manifest.id)?;
    let name = wide_text(&app_name);
    let sid = create_or_derive_sid(&name)?;
    grant_package_access(&package_canonical, sid.0)?;

    let command_line_text = std::iter::once(quote_windows_arg(&executable.to_string_lossy()))
        .chain(args.iter().map(|arg| quote_windows_arg(arg)))
        .collect::<Vec<_>>()
        .join(" ");
    let mut command_line: Vec<u16> = command_line_text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let pipes = PipeSet::create()?;
    unsafe {
        SetHandleInformation(pipes.stdin_read, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        SetHandleInformation(pipes.stdin_write, HANDLE_FLAG_INHERIT, 0);
        SetHandleInformation(pipes.stdout_write, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        SetHandleInformation(pipes.stderr_write, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        SetHandleInformation(pipes.request_read, HANDLE_FLAG_INHERIT, 0);
        SetHandleInformation(
            pipes.request_write,
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        );
        SetHandleInformation(
            pipes.response_read,
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        );
        SetHandleInformation(pipes.response_write, HANDLE_FLAG_INHERIT, 0);
    }
    let env_block = sandbox_env(env, pipes.request_write, pipes.response_read);

    let mut capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: sid.0,
        Capabilities: null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };

    let spawn_result = (|| -> Result<(HANDLE, HANDLE, u32), String> {
        unsafe {
            let mut attr_size = 0usize;
            InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut attr_size);
            if attr_size == 0 {
                return Err("cannot size sandbox attribute list".to_string());
            }
            let words = attr_size.div_ceil(size_of::<usize>());
            let mut attr_storage = vec![0usize; words];
            let attr_list = attr_storage.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
            if InitializeProcThreadAttributeList(attr_list, 2, 0, &mut attr_size) == 0 {
                return Err("cannot initialize sandbox attribute list".to_string());
            }
            let updated = UpdateProcThreadAttribute(
                attr_list,
                0,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                &mut capabilities as *mut _ as *const c_void,
                size_of::<SECURITY_CAPABILITIES>(),
                null_mut(),
                null_mut(),
            );
            if updated == 0 {
                DeleteProcThreadAttributeList(attr_list);
                return Err("cannot attach AppContainer capabilities".to_string());
            }
            let inherited_handles = [
                pipes.stdin_read,
                pipes.stdout_write,
                pipes.stderr_write,
                pipes.request_write,
                pipes.response_read,
            ];
            let handles_updated = UpdateProcThreadAttribute(
                attr_list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                inherited_handles.as_ptr() as *const c_void,
                size_of::<[HANDLE; 5]>(),
                null_mut(),
                null_mut(),
            );
            if handles_updated == 0 {
                DeleteProcThreadAttributeList(attr_list);
                return Err("cannot attach sandbox handle list".to_string());
            }
            let mut startup: STARTUPINFOEXW = std::mem::zeroed();
            startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.StartupInfo.hStdInput = pipes.stdin_read;
            startup.StartupInfo.hStdOutput = pipes.stdout_write;
            startup.StartupInfo.hStdError = pipes.stderr_write;
            startup.lpAttributeList = attr_list;
            let mut info: PROCESS_INFORMATION = std::mem::zeroed();
            let flags = EXTENDED_STARTUPINFO_PRESENT
                | CREATE_NO_WINDOW
                | CREATE_UNICODE_ENVIRONMENT
                | CREATE_SUSPENDED;
            let created = CreateProcessW(
                executable_wide.as_ptr(),
                command_line.as_mut_ptr(),
                null(),
                null(),
                1,
                flags,
                env_block.as_ptr() as *const c_void,
                cwd_wide.as_ptr(),
                &startup.StartupInfo,
                &mut info,
            );
            DeleteProcThreadAttributeList(attr_list);
            if created == 0 {
                return Err(format!(
                    "CreateProcessW sandboxed process failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok((info.hProcess, info.hThread, info.dwProcessId))
        }
    })();

    let (process, thread, pid) = match spawn_result {
        Ok(value) => value,
        Err(error) => {
            unsafe { pipes.close_all() };
            return Err(error);
        }
    };
    unsafe { pipes.close_child_ends_and_stdin() };
    let job = match SandboxJob::create().and_then(|job| {
        job.assign(process)?;
        Ok(job)
    }) {
        Ok(job) => Some(job),
        Err(error) => {
            unsafe {
                TerminateProcess(process, 1);
                WaitForSingleObject(process, 5000);
                CloseHandle(thread);
                CloseHandle(process);
                pipes.close_parent_ends();
            }
            return Err(error);
        }
    };
    unsafe {
        ResumeThread(thread);
        CloseHandle(thread);
    }

    let mut request_file = unsafe { File::from_raw_handle(pipes.request_read as _) };
    let mut response_file = unsafe { File::from_raw_handle(pipes.response_write as _) };
    let broker_thread = match std::thread::Builder::new()
        .name(format!("keyide-sandbox-broker-{pid}"))
        .spawn(move || {
            serve(&mut request_file, &mut response_file, broker);
        }) {
        Ok(thread) => thread,
        Err(error) => {
            unsafe {
                if let Some(job) = job.as_ref() {
                    let _ = job.terminate();
                }
                TerminateProcess(process, 1);
                WaitForSingleObject(process, 5000);
                CloseHandle(process);
                close_handles(&[pipes.stdout_read, pipes.stderr_read]);
            }
            return Err(format!("cannot start sandbox broker thread: {error}"));
        }
    };

    let stdout = unsafe { File::from_raw_handle(pipes.stdout_read as _) };
    let stderr = unsafe { File::from_raw_handle(pipes.stderr_read as _) };
    push_log_shared(
        &logs,
        PluginLogEntry {
            level: "info".to_string(),
            message: format!(
                "started sandboxed AppContainer process pid={pid}: {program} {}",
                args.join(" ")
            ),
        },
    );
    super::trusted::spawn_reader("stdout", stdout, logs.clone());
    super::trusted::spawn_reader("stderr", stderr, logs);
    Ok(SandboxedProcessHandle {
        pid,
        project_root,
        process,
        job,
        broker: Some(BrokerThread {
            thread: Some(broker_thread),
        }),
    })
}
