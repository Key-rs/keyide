//! 插件审计日志与持久化日志的轻量追加/轮转工具。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const AUDIT_LOG_FILE: &str = "audit.log";
const MAX_AUDIT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PLUGIN_LOG_BYTES: u64 = 1024 * 1024;

fn env_limit(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value >= 1024)
        .unwrap_or(default)
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn rotate_if_needed(path: &Path, max_bytes: u64) {
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    if metadata.len() <= max_bytes {
        return;
    }
    let rotated = PathBuf::from(format!("{}.1", path.display()));
    let _ = fs::remove_file(&rotated);
    let _ = fs::rename(path, &rotated);
}

fn append_line(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let is_audit = path.file_name().and_then(|n| n.to_str()) == Some(AUDIT_LOG_FILE);
    rotate_if_needed(
        path,
        if is_audit {
            env_limit("KEYIDE_PLUGIN_AUDIT_MAX_BYTES", MAX_AUDIT_BYTES)
        } else {
            env_limit("KEYIDE_PLUGIN_LOG_MAX_BYTES", MAX_PLUGIN_LOG_BYTES)
        },
    );
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

pub(crate) fn append_audit(path: &Path, event: &str, plugin_id: Option<&str>, detail: &str) {
    let record = serde_json::json!({
        "timestampMs": now_millis(),
        "event": event,
        "pluginId": plugin_id,
        "detail": detail,
    });
    append_line(path, &record.to_string());
}

pub(crate) fn append_plugin_log(path: &Path, level: &str, message: &str) {
    let line = format!("[{}] [{level}] {message}", now_millis());
    append_line(path, &line);
}
