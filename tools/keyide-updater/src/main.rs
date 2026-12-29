//! Detached KeyIDE update helper.
//!
//! Lifecycle:
//! 1. KeyIDE writes the pending transaction and starts this helper, then exits.
//! 2. The helper waits for the KeyIDE process to terminate.
//! 3. It re-validates the installer path (under `data/cache/updates`) and SHA-256.
//! 4. It runs the NSIS installer silently (`/S /D=<install_root>`) via
//!    `ShellExecuteExW("runas")`, which prompts for UAC if required.
//! 5. It checks the installed marker version, writes `result.json`, and
//!    relaunches `bin\KeyIDE.exe` (new version on success, old on failure).

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sha2::{Digest, Sha256};

const RESULT_INSTALLED: &str = "installed";
const RESULT_FAILED: &str = "failed";
const RESULT_CANCELLED: &str = "cancelled";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    wait_pid: u32,
    install_root: PathBuf,
    installer: PathBuf,
    sha256: String,
    version: String,
    result: PathBuf,
    log: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Prepared {
    request: Request,
    install_root: PathBuf,
    installer: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResultRecord<'a> {
    status: &'a str,
    message: &'a str,
    finished_at_unix: u64,
}

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let request = match parse_args(&args) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("keyide-updater: {message}");
            std::process::exit(2);
        }
    };
    let prepared = match validate(&request) {
        Ok(prepared) => prepared,
        Err(message) => {
            let owned_cache = fs::canonicalize(
                request
                    .install_root
                    .join("data")
                    .join("cache")
                    .join("updates"),
            )
            .ok();
            if let Some(cache_root) = owned_cache {
                if validate_owned_path(&request.result, &cache_root, "结果文件").is_ok() {
                    let _ = write_result(&request.result, RESULT_FAILED, &message);
                }
                if validate_owned_path(&request.log, &cache_root, "日志文件").is_ok() {
                    log(&request.log, &format!("validation failed: {message}"));
                }
            }
            // Relaunch only a verified owned installation so the user is not
            // left without a UI after a failed validation.
            if request
                .install_root
                .join("bin")
                .join("keyide.install")
                .is_file()
            {
                let _ = relaunch_installed(&request.install_root);
            }
            std::process::exit(1);
        }
    };
    log(
        &prepared.request.log,
        &format!(
            "starting update to {}, installer {} (pid {})",
            prepared.request.version,
            prepared.installer.display(),
            prepared.request.wait_pid
        ),
    );
    wait_for_process(prepared.request.wait_pid);

    let status = match run_installer(&prepared) {
        Ok(()) => match installed_version(&prepared.install_root) {
            Ok(installed) if installed == prepared.request.version => {
                log(
                    &prepared.request.log,
                    "installer completed; version confirmed",
                );
                (RESULT_INSTALLED, String::new())
            }
            Ok(installed) => (
                RESULT_FAILED,
                format!(
                    "安装程序已结束，但安装版本为 {}（期望 {}）；安装标记未更新，请手动运行安装包",
                    installed, prepared.request.version
                ),
            ),
            Err(error) => (RESULT_FAILED, format!("无法读取安装后的版本信息：{error}")),
        },
        Err(InstallError::Cancelled) => (
            RESULT_CANCELLED,
            "用户取消了管理员权限请求或安装".to_string(),
        ),
        Err(InstallError::Failed(message)) => (RESULT_FAILED, message),
    };
    if let Err(error) = write_result(&prepared.request.result, status.0, &status.1) {
        log(
            &prepared.request.log,
            &format!("failed to write result: {error}"),
        );
    }
    log(
        &prepared.request.log,
        &format!("update finished: {} {}", status.0, status.1),
    );
    if let Err(error) = relaunch_installed(&prepared.install_root) {
        log(
            &prepared.request.log,
            &format!("failed to relaunch KeyIDE: {error}"),
        );
    }
    std::process::exit(if status.0 == RESULT_INSTALLED { 0 } else { 1 });
}

fn parse_args(args: &[OsString]) -> Result<Request, String> {
    let mut wait_pid = None;
    let mut install_root = None;
    let mut installer = None;
    let mut sha256 = None;
    let mut version = None;
    let mut result = None;
    let mut log_path = None;
    let mut index = 0usize;
    while index < args.len() {
        let flag = args[index].to_string_lossy();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("缺少参数值：{flag}"))?;
        match flag.as_ref() {
            "--wait-pid" => {
                wait_pid = Some(
                    value
                        .to_string_lossy()
                        .parse::<u32>()
                        .map_err(|_| "无效的 --wait-pid".to_string())?,
                );
            }
            "--install-root" => install_root = Some(PathBuf::from(value)),
            "--installer" => installer = Some(PathBuf::from(value)),
            "--sha256" => sha256 = Some(value.to_string_lossy().trim().to_ascii_lowercase()),
            "--version" => version = Some(value.to_string_lossy().trim().to_string()),
            "--result" => result = Some(PathBuf::from(value)),
            "--log" => log_path = Some(PathBuf::from(value)),
            other => return Err(format!("未知参数：{other}")),
        }
        index += 2;
    }
    let wait_pid = wait_pid.ok_or_else(|| "缺少 --wait-pid".to_string())?;
    let install_root = install_root.ok_or_else(|| "缺少 --install-root".to_string())?;
    let installer = installer.ok_or_else(|| "缺少 --installer".to_string())?;
    let sha256 = sha256.ok_or_else(|| "缺少 --sha256".to_string())?;
    let version = version.ok_or_else(|| "缺少 --version".to_string())?;
    let result = result.ok_or_else(|| "缺少 --result".to_string())?;
    let log_path = log_path.ok_or_else(|| "缺少 --log".to_string())?;
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("--sha256 必须是 64 位十六进制字符串".to_string());
    }
    if version.is_empty() {
        return Err("--version 不能为空".to_string());
    }
    Ok(Request {
        wait_pid,
        install_root,
        installer,
        sha256,
        version,
        result,
        log: log_path,
    })
}

fn validate(request: &Request) -> Result<Prepared, String> {
    let install_root = fs::canonicalize(&request.install_root).map_err(|error| {
        format!(
            "安装根目录不可访问 {}：{error}",
            request.install_root.display()
        )
    })?;
    if !install_root.join("bin").join("keyide.install").is_file() {
        return Err(format!(
            "安装目录缺少 bin\\keyide.install：{}",
            install_root.display()
        ));
    }
    if install_root.to_string_lossy().contains('"') {
        return Err("安装路径包含非法字符双引号".to_string());
    }
    let cache_root = fs::canonicalize(install_root.join("data").join("cache").join("updates"))
        .map_err(|error| format!("更新缓存目录不可访问：{error}"))?;
    let installer = fs::canonicalize(&request.installer)
        .map_err(|error| format!("安装包不可访问 {}：{error}", request.installer.display()))?;
    if !installer.starts_with(&cache_root) {
        return Err(format!(
            "拒绝执行缓存目录之外的安装包：{}",
            installer.display()
        ));
    }
    if !installer.is_file() {
        return Err(format!("安装包不是普通文件：{}", installer.display()));
    }
    let actual = sha256_file(&installer).map_err(|error| format!("计算安装包哈希失败：{error}"))?;
    if !actual.eq_ignore_ascii_case(&request.sha256) {
        return Err(format!(
            "安装包 SHA-256 不匹配：期望 {}，实际 {actual}",
            request.sha256
        ));
    }
    validate_owned_path(&request.result, &cache_root, "结果文件")?;
    validate_owned_path(&request.log, &cache_root, "日志文件")?;
    Ok(Prepared {
        request: request.clone(),
        install_root: clean_path(&install_root),
        installer: clean_path(&installer),
    })
}

fn validate_owned_path(path: &Path, cache_root: &Path, label: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("{label}路径缺少父目录：{}", path.display()))?;
    fs::create_dir_all(parent).map_err(|error| format!("创建目录失败 {parent:?}：{error}"))?;
    let parent = fs::canonicalize(parent).map_err(|error| format!("目录不可访问：{error}"))?;
    if !parent.starts_with(cache_root) {
        return Err(format!("{label}必须位于更新缓存目录内：{}", path.display()));
    }
    Ok(())
}

fn clean_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

fn installed_version(install_root: &Path) -> Result<String, io::Error> {
    let text = fs::read_to_string(install_root.join("bin").join("keyide.install"))?;
    Ok(text.trim().to_string())
}

fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        use std::io::Read as _;
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    Ok(out)
}

fn write_result(path: &Path, status: &str, message: &str) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let record = ResultRecord {
        status,
        message,
        finished_at_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
    };
    let bytes = serde_json::to_vec_pretty(&record).map_err(io::Error::other)?;
    let temp = parent.join(format!(
        "{}.{}.tmp",
        path.file_name().and_then(OsStr::to_str).unwrap_or("result"),
        std::process::id()
    ));
    fs::write(&temp, bytes)?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&temp, path)
}

fn log(path: &Path, message: &str) {
    use std::io::Write as _;
    let Some(parent) = path.parent() else {
        return;
    };
    let _ = fs::create_dir_all(parent);
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{now}] {message}");
    }
}

fn relaunch_installed(install_root: &Path) -> io::Result<()> {
    let executable = install_root.join("bin").join("KeyIDE.exe");
    if !executable.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("找不到 {}", executable.display()),
        ));
    }
    std::process::Command::new(&executable)
        .arg("--welcome")
        .current_dir(install_root)
        .spawn()
        .map(drop)
}

#[cfg(windows)]
#[derive(Debug)]
enum InstallError {
    Cancelled,
    Failed(String),
}

#[cfg(windows)]
fn wait_for_process(pid: u32) {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const INFINITE: u32 = 0xFFFF_FFFF;
    // SAFETY: OpenProcess returns a handle owned by us (or null); WaitForSingleObject
    // and CloseHandle are called on that valid handle.
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        if !handle.is_null() {
            WaitForSingleObject(handle, INFINITE);
            CloseHandle(handle);
        }
    }
    // Give the rest of the process tree a brief moment to release file handles.
    std::thread::sleep(std::time::Duration::from_millis(350));
}

#[cfg(windows)]
fn run_installer(prepared: &Prepared) -> Result<(), InstallError> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt as _;

    #[repr(C)]
    struct ShellExecuteInfo {
        cb_size: u32,
        f_mask: u32,
        hwnd: *mut c_void,
        verb: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
        h_inst_app: *mut c_void,
        id_list: *mut c_void,
        class: *const u16,
        hkey_class: *mut c_void,
        hot_key: u32,
        h_icon: *mut c_void,
        h_process: *mut c_void,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteExW(info: *mut ShellExecuteInfo) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn GetExitCodeProcess(handle: *mut c_void, exit_code: *mut u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SEE_MASK_NOASYNC: u32 = 0x0000_0100;
    const SW_HIDE: i32 = 0;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const ERROR_CANCELLED: u32 = 1223;

    let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = prepared
        .installer
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    // NSIS requires /D= to be the last parameter and the path must not be quoted.
    let mut parameters_text = OsString::from("/S /D=");
    parameters_text.push(prepared.install_root.as_os_str());
    let parameters: Vec<u16> = parameters_text.encode_wide().chain(Some(0)).collect();
    let directory: Vec<u16> = prepared
        .install_root
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();

    let mut info = ShellExecuteInfo {
        cb_size: std::mem::size_of::<ShellExecuteInfo>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: std::ptr::null_mut(),
        verb: verb.as_ptr(),
        file: file.as_ptr(),
        parameters: parameters.as_ptr(),
        directory: directory.as_ptr(),
        show: SW_HIDE,
        h_inst_app: std::ptr::null_mut(),
        id_list: std::ptr::null_mut(),
        class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        hot_key: 0,
        h_icon: std::ptr::null_mut(),
        h_process: std::ptr::null_mut(),
    };
    // SAFETY: all pointed-to strings stay alive for the call; ShellExecuteInfo is
    // initialized with cbSize and SEE_MASK_NOCLOSEPROCESS returns h_process.
    let ok = unsafe { ShellExecuteExW(&mut info as *mut ShellExecuteInfo) };
    if ok == 0 {
        let code = unsafe { GetLastError() };
        if code == ERROR_CANCELLED {
            return Err(InstallError::Cancelled);
        }
        return Err(InstallError::Failed(format!(
            "启动安装程序失败（Win32 错误 {code}）"
        )));
    }
    if info.h_process.is_null() {
        return Err(InstallError::Failed(
            "安装程序已启动但没有返回进程句柄".to_string(),
        ));
    }
    // SAFETY: h_process is a valid process handle because SEE_MASK_NOCLOSEPROCESS was set.
    unsafe {
        WaitForSingleObject(info.h_process, INFINITE);
        let mut exit_code = 1u32;
        let got_exit = GetExitCodeProcess(info.h_process, &mut exit_code);
        CloseHandle(info.h_process);
        if got_exit == 0 {
            return Err(InstallError::Failed("读取安装程序退出码失败".to_string()));
        }
        if exit_code != 0 {
            return Err(InstallError::Failed(format!(
                "安装程序退出码为 {exit_code}，安装失败"
            )));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
#[derive(Debug)]
enum InstallError {
    Cancelled,
    Failed(String),
}

#[cfg(not(windows))]
fn wait_for_process(_pid: u32) {}

#[cfg(not(windows))]
fn run_installer(_prepared: &Prepared) -> Result<(), InstallError> {
    Err(InstallError::Failed(
        "KeyIDE 更新程序仅支持 Windows".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fake_install(root: &Path, payload: &[u8]) -> (PathBuf, Request) {
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(root.join("bin").join("keyide.install"), "0.1.0").unwrap();
        let cache = root.join("data").join("cache").join("updates");
        fs::create_dir_all(&cache).unwrap();
        let installer = cache.join("KeyIDE-0.2.0-Setup.exe");
        fs::write(&installer, payload).unwrap();
        let request = Request {
            wait_pid: 0,
            install_root: root.to_path_buf(),
            installer: installer.clone(),
            sha256: sha256_file(&installer).unwrap(),
            version: "0.2.0".to_string(),
            result: cache.join("result.json"),
            log: cache.join("updater.log"),
        };
        (installer, request)
    }

    #[test]
    fn parses_explicit_arguments_and_rejects_unknown_flags() {
        let args: Vec<OsString> = [
            "--wait-pid",
            "123",
            "--install-root",
            "C:\\KeyIDE",
            "--installer",
            "C:\\KeyIDE\\data\\cache\\updates\\setup.exe",
            "--sha256",
            &"a".repeat(64),
            "--version",
            "0.2.0",
            "--result",
            "C:\\KeyIDE\\data\\cache\\updates\\result.json",
            "--log",
            "C:\\KeyIDE\\data\\cache\\updates\\updater.log",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let parsed = parse_args(&args).unwrap();
        assert_eq!(parsed.wait_pid, 123);
        assert_eq!(parsed.version, "0.2.0");
        assert!(parse_args(&args[..2]).is_err());
        let mut bad = args.clone();
        bad.extend([OsString::from("--bogus"), OsString::from("x")]);
        assert!(parse_args(&bad).is_err());
    }

    #[test]
    fn validation_enforces_cache_path_and_sha256() {
        let root = std::env::temp_dir().join(format!(
            "keyide-updater-helper-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let (_installer, request) = write_fake_install(&root, b"installer body");
        assert!(validate(&request).is_ok());

        let mut bad_hash = request.clone();
        bad_hash.sha256 = "0".repeat(64);
        assert!(validate(&bad_hash).unwrap_err().contains("SHA-256"));

        let outside = root.join("outside.exe");
        fs::write(&outside, b"installer body").unwrap();
        let mut bad_path = request.clone();
        bad_path.installer = outside;
        assert!(validate(&bad_path).unwrap_err().contains("缓存目录之外"));

        let missing_marker = request.clone();
        fs::remove_file(root.join("bin").join("keyide.install")).unwrap();
        assert!(validate(&missing_marker).is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn writes_result_json_consumed_by_platform() {
        let dir = std::env::temp_dir().join(format!(
            "keyide-updater-helper-result-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("result.json");
        write_result(&path, RESULT_CANCELLED, "cancelled \"by user\"\nline").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["status"], "cancelled");
        assert_eq!(value["message"], "cancelled \"by user\"\nline");
        assert!(value["finishedAtUnix"].as_u64().unwrap() > 0);
        let _ = fs::remove_dir_all(dir);
    }
}
