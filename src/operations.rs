//! 产品安全与运维服务整合（INF-P2.3）：凭据后端、遥测开关、更新器设置/检查与崩溃摘要。

use std::sync::Arc;

use keyide_platform::Application;
use keyide_platform::crash::{CrashReport, recent_crashes};
use keyide_platform::credentials::{
    CredentialStore, EncryptedFileCredentialStore, SystemCredentialStore,
};
use keyide_platform::notifications::{GENERAL_GROUP, NotificationRequest, NotificationSeverity};
use keyide_platform::remote::{self, RemoteTarget};
use keyide_platform::updater::{UPDATES_FEED_FILE, UpdateChannel, UpdateState};

use crate::settings_schema::{
    CredentialBackendKind, SecuritySettings, TelemetrySettings, security_settings_key,
    telemetry_settings_key, updater_settings_key,
};

pub const CREDENTIAL_VAULT_FILE: &str = "credentials.vault.json";

/// bootstrap 末尾同步安全/遥测/更新器设置并执行启动检查。
pub fn install(application: &Application) {
    application
        .updater()
        .set_current_version(env!("CARGO_PKG_VERSION"));
    application
        .updater()
        .set_feed_path(application.config_dir().join(UPDATES_FEED_FILE));

    let security = application
        .settings_service()
        .get(&security_settings_key())
        .unwrap_or_else(|error| {
            crate::debug_log::error(format!("读取安全设置失败，使用默认凭据后端: {error}"));
            SecuritySettings::default()
        });
    install_credential_store(application, security.credential_backend);

    let telemetry = application
        .settings_service()
        .get(&telemetry_settings_key())
        .unwrap_or_else(|error| {
            crate::debug_log::error(format!("读取遥测设置失败，保持默认关闭: {error}"));
            TelemetrySettings::default()
        });
    application.telemetry().set_enabled(telemetry.enabled);
    application.telemetry().record("app.started");

    let updater = application
        .settings_service()
        .get(&updater_settings_key())
        .unwrap_or_else(|error| {
            crate::debug_log::error(format!("读取更新器设置失败，使用默认设置: {error}"));
            keyide_platform::updater::UpdateSettings::default()
        });
    application.updater().apply_settings(updater.clone());
    if updater.check_on_startup {
        let _ = check_for_updates(application);
    }
}

fn install_credential_store(application: &Application, kind: CredentialBackendKind) {
    let store: Arc<dyn CredentialStore> = match kind {
        CredentialBackendKind::System => Arc::new(SystemCredentialStore::new()),
        CredentialBackendKind::EncryptedFile => Arc::new(EncryptedFileCredentialStore::new(
            application.config_dir().join(CREDENTIAL_VAULT_FILE),
        )),
    };
    application.set_credential_store(store);
}

pub fn credential_backend(application: &Application) -> CredentialBackendKind {
    application
        .settings_service()
        .get(&security_settings_key())
        .map(|settings| settings.credential_backend)
        .unwrap_or_default()
}

pub fn set_credential_backend(
    application: &Application,
    kind: CredentialBackendKind,
) -> Result<(), String> {
    let settings = SecuritySettings {
        credential_backend: kind,
    };
    application
        .settings_service()
        .set(&security_settings_key(), settings)
        .map_err(|error| error.to_string())?;
    install_credential_store(application, kind);
    let _ = application
        .logs()
        .info("security", format!("凭据存储后端切换为 {}", kind.label()));
    Ok(())
}

pub fn set_telemetry_enabled(application: &Application, enabled: bool) -> Result<(), String> {
    application
        .settings_service()
        .set(&telemetry_settings_key(), TelemetrySettings { enabled })
        .map_err(|error| error.to_string())?;
    application.telemetry().set_enabled(enabled);
    let _ = application.logs().info(
        "telemetry",
        format!("遥测已{}", if enabled { "开启" } else { "关闭" }),
    );
    Ok(())
}

pub fn set_update_channel(application: &Application, channel: UpdateChannel) -> Result<(), String> {
    let mut settings = application.updater().settings();
    settings.channel = channel;
    application
        .settings_service()
        .set(&updater_settings_key(), settings.clone())
        .map_err(|error| error.to_string())?;
    application.updater().apply_settings(settings);
    Ok(())
}

pub fn set_silent_updates(application: &Application, silent: bool) -> Result<(), String> {
    let mut settings = application.updater().settings();
    settings.silent_updates = silent;
    application
        .settings_service()
        .set(&updater_settings_key(), settings.clone())
        .map_err(|error| error.to_string())?;
    application.updater().apply_settings(settings);
    Ok(())
}

/// 立即检查本地更新源并驱动通知/日志/遥测：静默开关开启时只暂存不通知用户。
pub fn check_for_updates(application: &Application) -> UpdateState {
    let state = application.updater().check_now();
    match &state {
        UpdateState::Available {
            version,
            channel,
            notes,
        } => {
            let _ = application.logs().info(
                "updater",
                format!("发现更新 {version}（{}）", channel.label()),
            );
            let content = if notes.trim().is_empty() {
                format!("当前已安装版本可更新到 {version}（{}）", channel.label())
            } else {
                format!("{version}（{}）：{notes}", channel.label())
            };
            let request = NotificationRequest::new(GENERAL_GROUP, "发现更新", content)
                .with_severity(NotificationSeverity::Info)
                .with_dedupe_key(format!("updater.available.{version}"));
            let _ = application.notifications().publish(request);
            let _ = application.telemetry().record("updater.update_available");
        }
        UpdateState::SilentStaged {
            version, channel, ..
        } => {
            let _ = application.logs().info(
                "updater",
                format!("更新 {version}（{}）已静默暂存", channel.label()),
            );
            let _ = application
                .telemetry()
                .record("updater.update_staged_silent");
        }
        UpdateState::Failed { message } => {
            crate::debug_log::error(format!("检查更新失败: {message}"));
            let _ = application.telemetry().record("updater.check_failed");
        }
        UpdateState::UpToDate { .. } | UpdateState::Idle => {}
    }
    state
}

/// 设置页「崩溃上报」摘要：最近崩溃条数（最多展示 5 条）与最新一条。
pub fn recent_crash_summary(application: &Application) -> (usize, Option<CrashReport>) {
    let crashes = recent_crashes(&application.config_dir().join("crashes"), 5);
    let count = crashes.len();
    (count, crashes.into_iter().next())
}

/// 设置页「远程开发」摘要：已注册提供者数与暴露目标。
pub fn remote_summary(application: &Application) -> (usize, Vec<RemoteTarget>) {
    (
        remote::providers(application).len(),
        remote::targets(application),
    )
}
