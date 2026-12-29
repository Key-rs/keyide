//! 产品安全与运维服务整合（INF-P2.3）：凭据后端、遥测开关、更新器设置/检查与崩溃摘要。

use std::sync::Arc;

use gpui_kit::App;
use keyide_platform::Application;
use keyide_platform::crash::{CrashReport, recent_crashes};
use keyide_platform::credentials::{
    CredentialStore, EncryptedFileCredentialStore, SystemCredentialStore,
};
use keyide_platform::dialogs::DialogRequest;
use keyide_platform::notifications::{GENERAL_GROUP, NotificationRequest, NotificationSeverity};
use keyide_platform::remote::{self, RemoteTarget};
use keyide_platform::updater::{
    UpdateChannel, UpdateResult, UpdateResultStatus, UpdateStage, UpdateState,
};

use crate::settings::schema::{
    CredentialBackendKind, SecuritySettings, TelemetrySettings, security_settings_key,
    telemetry_settings_key, updater_settings_key,
};

pub const CREDENTIAL_VAULT_FILE: &str = "credentials.vault.json";
pub const CHECK_IDE_UPDATES_KEY: &str =
    keyide_platform::product_settings_key_prefix!("system-settings.updates.check_ide_updates");
pub const SHOW_WHATS_NEW_KEY: &str =
    keyide_platform::product_settings_key_prefix!("system-settings.updates.show_whats_new");

/// bootstrap 末尾同步安全/遥测/更新器设置并触发后台启动检查。
pub fn install(cx: &mut App, application: &Application) {
    application
        .updater()
        .set_current_version(env!("CARGO_PKG_VERSION"));

    let security = application
        .settings_service()
        .get(&security_settings_key())
        .unwrap_or_else(|error| {
            eprintln!("读取安全设置失败，使用默认凭据后端: {error}");
            SecuritySettings::default()
        });
    install_credential_store(application, security.credential_backend);

    let telemetry = application
        .settings_service()
        .get(&telemetry_settings_key())
        .unwrap_or_else(|error| {
            eprintln!("读取遥测设置失败，保持默认关闭: {error}");
            TelemetrySettings::default()
        });
    application.telemetry().set_enabled(telemetry.enabled);
    application.telemetry().record("app.started");

    let mut updater = application
        .settings_service()
        .get(&updater_settings_key())
        .unwrap_or_else(|error| {
            eprintln!("读取更新器设置失败，使用默认设置: {error}");
            keyide_platform::updater::UpdateSettings::default()
        });
    // 设置→更新页的 “检查 IDE 更新” 是 check_on_startup 的界面键；若已持久化则以其为准。
    if let Ok(value) = application
        .settings_service()
        .get_raw(CHECK_IDE_UPDATES_KEY)
        && let Some(enabled) = value.as_bool()
    {
        updater.check_on_startup = enabled;
    }
    application.updater().apply_settings(updater.clone());

    if let Some(result) = application.updater().reconcile_startup() {
        handle_update_result(application, &result);
    }
    if updater.check_on_startup && application.updater().is_configured() {
        spawn_background_check(cx, application.clone(), true);
    }
}

/// 在应用前台上下文中启动一次后台更新检查。
/// `startup=true` 使用 24 小时节流；手动检查/菜单动作传 `false` 强制请求。
pub fn spawn_background_check(cx: &mut App, application: Application, startup: bool) {
    let updater = (*application.updater()).clone();
    let worker = updater.clone();
    cx.spawn(async move |cx| {
        let state = cx
            .background_executor()
            .spawn(async move {
                if startup {
                    worker.check_on_startup()
                } else {
                    worker.check_and_download()
                }
            })
            .await;
        handle_update_state(&application, &state);
    })
    .detach();
}

/// 设置页/命令动作共用的后台检查入口（不阻塞 UI 线程）。
pub fn check_for_updates_in_background(cx: &mut App, application: &Application) {
    if !application.updater().is_configured() {
        // No network I/O needed: surface the missing source through the normal
        // state machine so an already-open/just-opened settings page shows it.
        let state = application.updater().check_now();
        handle_update_state(application, &state);
        return;
    }
    spawn_background_check(cx, application.clone(), false);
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

fn persist_updater_settings(
    application: &Application,
    settings: &keyide_platform::updater::UpdateSettings,
) -> Result<(), String> {
    application
        .settings_service()
        .set(&updater_settings_key(), settings.clone())
        .map_err(|error| error.to_string())?;
    application.updater().apply_settings(settings.clone());
    Ok(())
}

pub fn set_update_channel(application: &Application, channel: UpdateChannel) -> Result<(), String> {
    let mut settings = application.updater().settings();
    settings.channel = channel;
    persist_updater_settings(application, &settings)
}

pub fn set_silent_updates(application: &Application, silent: bool) -> Result<(), String> {
    let mut settings = application.updater().settings();
    settings.silent_updates = silent;
    persist_updater_settings(application, &settings)
}

pub fn set_check_on_startup(application: &Application, enabled: bool) -> Result<(), String> {
    let mut settings = application.updater().settings();
    settings.check_on_startup = enabled;
    persist_updater_settings(application, &settings)
}

/// 立即检查（阻塞；CLI/测试/旧调用点使用）。UI 应使用
/// [`check_for_updates_in_background`]。
pub fn check_for_updates(application: &Application) -> UpdateState {
    let state = application.updater().check_and_download();
    handle_update_state(application, &state);
    state
}

/// 将更新状态映射到日志、通知和遥测；在 UI 前台或同步调用点执行。
pub fn handle_update_state(application: &Application, state: &UpdateState) {
    match state {
        UpdateState::Available {
            version,
            channel,
            notes,
            ..
        } => {
            let _ = application.logs().info(
                "updater",
                format!("发现更新 {version}（{}）", channel.label()),
            );
            publish_update_notification(
                application,
                "发现更新",
                version,
                channel,
                notes,
                format!("updater.available.{version}"),
            );
            let _ = application.telemetry().record("updater.update_available");
        }
        UpdateState::ReadyToInstall {
            version,
            channel,
            notes,
            ..
        } => {
            let _ = application.logs().info(
                "updater",
                format!("更新 {version}（{}）已下载并校验完成", channel.label()),
            );
            publish_update_notification(
                application,
                "更新已就绪",
                version,
                channel,
                notes,
                format!("updater.ready.{version}"),
            );
            let _ = application.telemetry().record("updater.update_ready");
            if application.updater().settings().silent_updates {
                let _ = application
                    .telemetry()
                    .record("updater.update_staged_silent");
            }
        }
        UpdateState::Failed { stage, message } => {
            let _ = application
                .logs()
                .error("updater", format!("{}失败: {message}", stage.label()));
            let event = match stage {
                UpdateStage::Check => "updater.check_failed",
                UpdateStage::Download => "updater.download_failed",
                UpdateStage::Verify => "updater.verify_failed",
                UpdateStage::Install => "updater.install_failed",
            };
            let _ = application.telemetry().record(event);
        }
        UpdateState::UpToDate { current_version } => {
            let _ = application
                .logs()
                .info("updater", format!("当前已是最新版本 {current_version}"));
        }
        UpdateState::Idle
        | UpdateState::Checking
        | UpdateState::Downloading { .. }
        | UpdateState::Installing { .. } => {}
    }
}

fn publish_update_notification(
    application: &Application,
    title: &str,
    version: &str,
    channel: &UpdateChannel,
    notes: &str,
    dedupe_key: String,
) {
    let content = if notes.trim().is_empty() {
        format!("当前已安装版本可更新到 {version}（{}）", channel.label())
    } else {
        format!("{version}（{}）：{notes}", channel.label())
    };
    let request = NotificationRequest::new(GENERAL_GROUP, title, content)
        .with_severity(NotificationSeverity::Info)
        .with_dedupe_key(dedupe_key);
    let _ = application.notifications().publish(request);
}

/// 启动时消费更新事务结果：记录结果，并在“更新后在编辑器中显示新功能”开启时
/// 用通知展示发布说明。
pub fn handle_update_result(application: &Application, result: &UpdateResult) {
    match result.status {
        UpdateResultStatus::Installed => {
            let _ = application.logs().info(
                "updater",
                format!(
                    "已更新到 {}（{}）",
                    result.to_version,
                    result.channel.label()
                ),
            );
            let _ = application.telemetry().record("updater.installed");
            let show_notes = application
                .settings_service()
                .get_raw(SHOW_WHATS_NEW_KEY)
                .ok()
                .and_then(|value| value.as_bool())
                .unwrap_or(true);
            if show_notes {
                let content = if result.notes.trim().is_empty() {
                    format!("KeyIDE 已更新到 {}", result.to_version)
                } else {
                    format!(
                        "KeyIDE 已更新到 {}：\n{}",
                        result.to_version,
                        result.notes.trim()
                    )
                };
                let request = NotificationRequest::new(GENERAL_GROUP, "更新完成", content)
                    .with_severity(NotificationSeverity::Info)
                    .with_dedupe_key(format!("updater.installed.{}", result.to_version));
                let _ = application.notifications().publish(request);
            }
        }
        UpdateResultStatus::Failed | UpdateResultStatus::Cancelled => {
            let _ = application.logs().error(
                "updater",
                format!("更新到 {} 未完成: {}", result.to_version, result.message),
            );
            let message = if result.message.trim().is_empty() {
                result.label()
            } else {
                result.message.clone()
            };
            let request = NotificationRequest::new(GENERAL_GROUP, "更新未完成", message)
                .with_severity(NotificationSeverity::Error);
            let _ = application.notifications().publish(request);
            let _ = application.telemetry().record("updater.install_failed");
        }
    }
}

fn notify_update_error(application: &Application, message: String) {
    let request = NotificationRequest::new(GENERAL_GROUP, "无法安装更新", message)
        .with_severity(NotificationSeverity::Error);
    let _ = application.notifications().publish(request);
}

fn save_all_documents(cx: &mut App) -> Result<(), String> {
    let runtimes = crate::runtime::workspace::runtimes(cx);
    for runtime in runtimes {
        let project = runtime.read(cx).project();
        if !project.documents().has_unsaved_changes() {
            continue;
        }
        let vfs = project.vfs().clone();
        let session = runtime.read(cx).session.clone();
        let results = session
            .editor()
            .update(cx, |session, cx| session.save_all(&vfs, cx));
        let failures: Vec<String> = results.into_iter().filter_map(Result::err).collect();
        if !failures.is_empty() {
            return Err(format!("保存未保存文件失败：{}", failures.join("；")));
        }
    }
    Ok(())
}

/// 打开“安装并重启”确认框；确认后保存所有文档、启动更新 helper 并退出。
pub fn request_install_and_restart(cx: &mut App) {
    let Some(application) = crate::host::host_application(cx) else {
        return;
    };
    let Some(version) = application
        .updater()
        .state()
        .ready_version()
        .map(str::to_string)
    else {
        notify_update_error(
            &application,
            "没有已就绪的更新，请先检查并下载更新。".to_string(),
        );
        return;
    };
    let message = format!(
        "将安装 KeyIDE {version} 并重启。\n\n所有未保存的文件会先自动保存；安装程序可能会请求管理员权限。是否继续？"
    );
    crate::api::dialogs::open_confirm(
        cx,
        DialogRequest::confirm("安装更新", message, "安装并重启", "取消"),
        move |cx| match save_all_documents(cx) {
            Ok(()) => {
                let Some(application) = crate::host::host_application(cx) else {
                    return;
                };
                match application.updater().launch_install() {
                    Ok(_) => cx.quit(),
                    Err(error) => notify_update_error(&application, error.to_string()),
                }
            }
            Err(message) => {
                if let Some(application) = crate::host::host_application(cx) {
                    notify_update_error(&application, message);
                }
            }
        },
    );
}

/// 设置页「崩溃上报」摘要：最近崩溃条数（最多展示 5 条）与最新一条。
pub fn recent_crash_summary(application: &Application) -> (usize, Option<CrashReport>) {
    let crashes = recent_crashes(&application.crash_reports_dir(), 5);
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
