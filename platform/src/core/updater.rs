//! Update service: signed manifest v1 (GitHub Releases/Pages), channel
//! selection, verified background download and a detached Windows helper for
//! applying the NSIS installer after KeyIDE exits.
//!
//! The service is `Send + Sync`; blocking work can run on the GPUI background
//! executor while the settings page polls [`UpdaterService::state`].

mod manifest;
mod transport;
mod verify;

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::application::Application;

pub use manifest::{
    CURRENT_PLATFORM, ManifestError, ReleaseVersion, SignatureError,
    UPDATE_MANIFEST_SCHEMA_VERSION, UpdateInstaller, UpdateManifest, UpdateRelease,
    decode_public_key, display_version, verify_manifest_signature,
};
pub use transport::DEFAULT_ALLOWED_DOWNLOAD_HOSTS;
pub use verify::AuthenticodeError;

use transport::{InstallerDownload, TransportError};

pub const UPDATES_FEED_FILE: &str = "updates/feed.json";
pub const UPDATES_CACHE_DIR: &str = "cache/updates";
const LAST_CHECK_FILE: &str = "last-check.json";
const PENDING_FILE: &str = "pending.json";
const RESULT_FILE: &str = "result.json";
const STARTUP_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

const ENV_MANIFEST_URL: &str = "KEYIDE_UPDATE_MANIFEST_URL";
const ENV_PUBLIC_KEY: &str = "KEYIDE_UPDATE_PUBLIC_KEY";
const ENV_DOWNLOAD_HOSTS: &str = "KEYIDE_UPDATE_DOWNLOAD_HOSTS";
const ENV_REQUIRE_AUTHENTICODE: &str = "KEYIDE_UPDATE_REQUIRE_AUTHENTICODE";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
    Nightly,
}

impl UpdateChannel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "稳定版",
            Self::Beta => "测试版",
            Self::Nightly => "每夜版",
        }
    }

    /// 当前用户频道是否接受该发布频道（稳定版只收稳定版，测试版含稳定/测试，每夜版全收）。
    pub fn accepts(self, release: Self) -> bool {
        match self {
            Self::Stable => release == Self::Stable,
            Self::Beta => matches!(release, Self::Stable | Self::Beta),
            Self::Nightly => true,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Stable => Self::Beta,
            Self::Beta => Self::Nightly,
            Self::Nightly => Self::Stable,
        }
    }
}

fn default_check_on_startup() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateSettings {
    #[serde(default)]
    pub channel: UpdateChannel,
    /// 自动下载并校验更新。保留旧字段名以兼容已有设置文件；不再表示“假暂存”。
    #[serde(default)]
    pub silent_updates: bool,
    #[serde(default = "default_check_on_startup")]
    pub check_on_startup: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            channel: UpdateChannel::Stable,
            silent_updates: false,
            check_on_startup: default_check_on_startup(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateSource {
    Url(String),
    File(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateStage {
    Check,
    Download,
    Verify,
    Install,
}

impl UpdateStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Check => "检查",
            Self::Download => "下载",
            Self::Verify => "校验",
            Self::Install => "安装",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate {
        current_version: String,
    },
    Available {
        version: String,
        channel: UpdateChannel,
        notes: String,
        #[serde(default)]
        notes_url: Option<String>,
        #[serde(default)]
        size: u64,
        #[serde(default)]
        published_at: String,
    },
    Downloading {
        version: String,
        channel: UpdateChannel,
        downloaded: u64,
        total: Option<u64>,
    },
    ReadyToInstall {
        version: String,
        channel: UpdateChannel,
        notes: String,
        installer_path: String,
        size: u64,
    },
    Installing {
        version: String,
    },
    Failed {
        stage: UpdateStage,
        message: String,
    },
}

impl UpdateState {
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "空闲".to_string(),
            Self::Checking => "正在检查更新…".to_string(),
            Self::UpToDate { current_version } => {
                format!("已是最新（{}）", display_version(current_version))
            }
            Self::Available { version, size, .. } => {
                let version = display_version(version);
                if *size > 0 {
                    format!("发现更新 {version}（{:.1} MB）", *size as f64 / 1_048_576.0)
                } else {
                    format!("发现更新 {version}")
                }
            }
            Self::Downloading {
                version,
                downloaded,
                total,
                ..
            } => {
                let version = display_version(version);
                match total.filter(|total| *total > 0) {
                    Some(total) => {
                        let percent = (*downloaded as f64 / total as f64 * 100.0).clamp(0.0, 100.0);
                        format!("正在下载 {version}（{:.0}%）", percent)
                    }
                    None => format!(
                        "正在下载 {version}（{:.1} MB）",
                        *downloaded as f64 / 1_048_576.0
                    ),
                }
            }
            Self::ReadyToInstall { version, .. } => {
                format!("更新 {} 已就绪，可安装并重启", display_version(version))
            }
            Self::Installing { version } => format!("正在安装 {}…", display_version(version)),
            Self::Failed { stage, message } => format!("{}失败：{message}", stage.label()),
        }
    }

    pub fn available_version(&self) -> Option<&str> {
        match self {
            Self::Available { version, .. }
            | Self::Downloading { version, .. }
            | Self::ReadyToInstall { version, .. }
            | Self::Installing { version } => Some(version),
            _ => None,
        }
    }

    pub fn ready_version(&self) -> Option<&str> {
        match self {
            Self::ReadyToInstall { version, .. } => Some(version),
            _ => None,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    NotConfigured,
    Check(String),
    Download(String),
    Verify(String),
    Install(String),
}

impl UpdateError {
    pub fn stage(&self) -> UpdateStage {
        match self {
            Self::NotConfigured | Self::Check(_) => UpdateStage::Check,
            Self::Download(_) => UpdateStage::Download,
            Self::Verify(_) => UpdateStage::Verify,
            Self::Install(_) => UpdateStage::Install,
        }
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotConfigured => write!(
                f,
                "未配置更新源（发行版需要在构建时设置 KEYIDE_UPDATE_MANIFEST_URL）"
            ),
            Self::Check(message) => write!(f, "{message}"),
            Self::Download(message) => write!(f, "{message}"),
            Self::Verify(message) => write!(f, "{message}"),
            Self::Install(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for UpdateError {}

impl From<TransportError> for UpdateError {
    fn from(error: TransportError) -> Self {
        if error.is_integrity() {
            Self::Verify(error.to_string())
        } else {
            Self::Download(error.to_string())
        }
    }
}

impl From<ManifestError> for UpdateError {
    fn from(error: ManifestError) -> Self {
        Self::Check(error.to_string())
    }
}

impl From<SignatureError> for UpdateError {
    fn from(error: SignatureError) -> Self {
        Self::Verify(error.to_string())
    }
}

impl From<AuthenticodeError> for UpdateError {
    fn from(error: AuthenticodeError) -> Self {
        Self::Verify(error.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingUpdate {
    from_version: String,
    to_version: String,
    channel: UpdateChannel,
    notes: String,
    installer_path: PathBuf,
    sha256: String,
    size: u64,
    created_at_unix: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateResultStatus {
    Installed,
    Failed,
    Cancelled,
}

impl UpdateResultStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Installed => "已安装",
            Self::Failed => "安装失败",
            Self::Cancelled => "已取消",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateResultRecord {
    #[serde(default)]
    status: Option<UpdateResultStatus>,
    #[serde(default)]
    message: String,
    #[serde(default)]
    finished_at_unix: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
    pub from_version: String,
    pub to_version: String,
    pub channel: UpdateChannel,
    pub notes: String,
    pub status: UpdateResultStatus,
    pub message: String,
    pub finished_at_unix: u64,
}

impl UpdateResult {
    pub fn label(&self) -> String {
        let version = display_version(&self.to_version);
        match self.status {
            UpdateResultStatus::Installed => {
                format!("已更新到 {version}（{}）", self.channel.label())
            }
            UpdateResultStatus::Failed => format!("更新到 {version} 失败：{}", self.message),
            UpdateResultStatus::Cancelled => format!("更新到 {version} 已取消"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallPlan {
    pub helper_path: PathBuf,
    pub args: Vec<OsString>,
    pub version: String,
    pub pending_path: PathBuf,
    pub result_path: PathBuf,
}

struct UpdaterShared {
    current_version: String,
    settings: UpdateSettings,
    source: Option<UpdateSource>,
    public_keys: Vec<Vec<u8>>,
    allowed_hosts: Vec<String>,
    allow_file_sources: bool,
    require_authenticode: bool,
    cache_dir: PathBuf,
    install_root: Option<PathBuf>,
    helper_path: Option<PathBuf>,
    config_error: Option<String>,
    state: UpdateState,
    pending_release: Option<UpdateRelease>,
    downloaded_installer: Option<PathBuf>,
    downloading: bool,
    last_checked_unix: Option<u64>,
    last_update_result: Option<UpdateResult>,
}

/// 应用级更新器服务（`Application::updater()`）。克隆共享同一状态。
#[derive(Clone)]
pub struct UpdaterService {
    inner: Arc<Mutex<UpdaterShared>>,
}

impl Default for UpdaterService {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for UpdaterService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.lock();
        f.debug_struct("UpdaterService")
            .field("current_version", &state.current_version)
            .field("state", &state.state)
            .field("source", &state.source)
            .finish()
    }
}

impl UpdaterService {
    pub fn new() -> Self {
        Self::base(std::env::temp_dir().join("keyide-updates"), None)
    }

    /// Production/default application constructor. Reads build-time env
    /// defaults and runtime overrides for manifest URL, public key and hosts.
    pub fn from_environment(config_dir: &Path) -> Self {
        let cache_dir = config_dir.join(UPDATES_CACHE_DIR);
        // Auto-install is only valid when the app uses its own installed
        // `data/` directory; dev/custom-config runs can still download.
        let install_root =
            crate::paths::install_root().filter(|root| config_dir == root.join("data"));
        let helper_path = install_root
            .as_ref()
            .map(|root| root.join("bin").join("KeyIDE-updater.exe"));
        let service = Self::base(cache_dir, install_root);
        {
            let mut shared = service.lock();
            shared.helper_path = helper_path;
            let allow_file = shared.allow_file_sources;

            let compiled_url = option_env!("KEYIDE_UPDATE_MANIFEST_URL");
            let raw_url = env_or_compiled(ENV_MANIFEST_URL, compiled_url);
            if let Some(raw) = raw_url {
                match parse_manifest_source(&raw, allow_file) {
                    Ok(source) => {
                        if let UpdateSource::Url(url) = &source
                            && let Ok(parsed) = url::Url::parse(url)
                            && let Some(host) = parsed.host_str()
                        {
                            add_host(&mut shared.allowed_hosts, host);
                        }
                        shared.source = Some(source);
                    }
                    Err(message) => shared.config_error = Some(message),
                }
            }

            let compiled_keys = option_env!("KEYIDE_UPDATE_PUBLIC_KEY");
            if let Some(raw) = env_or_compiled(ENV_PUBLIC_KEY, compiled_keys) {
                match parse_public_keys(&raw) {
                    Ok(keys) => shared.public_keys = keys,
                    Err(error) => shared.config_error = Some(error.to_string()),
                }
            }

            let compiled_hosts = option_env!("KEYIDE_UPDATE_DOWNLOAD_HOSTS");
            if let Some(raw) = env_or_compiled(ENV_DOWNLOAD_HOSTS, compiled_hosts) {
                for host in raw
                    .split([',', ';', ' ', '\n', '\r', '\t'])
                    .map(str::trim)
                    .filter(|host| !host.is_empty())
                {
                    add_host(&mut shared.allowed_hosts, host);
                }
            }

            let compiled_authenticode = option_env!("KEYIDE_UPDATE_REQUIRE_AUTHENTICODE");
            if let Some(raw) = env_or_compiled(ENV_REQUIRE_AUTHENTICODE, compiled_authenticode) {
                shared.require_authenticode = matches!(
                    raw.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                );
            }
            shared.last_checked_unix = read_last_check(&shared.cache_dir);
        }
        service
    }

    /// Test/local constructor: file feed configured via `set_feed_path`.
    pub fn with_feed_path(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let cache_dir = path
            .parent()
            .map(|parent| parent.join("cache").join("updates"))
            .unwrap_or_else(|| std::env::temp_dir().join("keyide-updates"));
        let service = Self::base(cache_dir, None);
        service.set_feed_path(path);
        service
    }

    fn base(cache_dir: PathBuf, install_root: Option<PathBuf>) -> Self {
        let mut allowed_hosts: Vec<String> = DEFAULT_ALLOWED_DOWNLOAD_HOSTS
            .iter()
            .map(|host| (*host).to_string())
            .collect();
        add_host(&mut allowed_hosts, "raw.githubusercontent.com");
        Self {
            inner: Arc::new(Mutex::new(UpdaterShared {
                current_version: env!("CARGO_PKG_VERSION").to_string(),
                settings: UpdateSettings::default(),
                source: None,
                public_keys: Vec::new(),
                allowed_hosts,
                allow_file_sources: cfg!(debug_assertions),
                require_authenticode: false,
                cache_dir,
                install_root,
                helper_path: None,
                config_error: None,
                state: UpdateState::Idle,
                pending_release: None,
                downloaded_installer: None,
                downloading: false,
                last_checked_unix: None,
                last_update_result: None,
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, UpdaterShared> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    pub fn set_current_version(&self, version: impl Into<String>) {
        self.lock().current_version = version.into();
    }

    pub fn current_version(&self) -> String {
        self.lock().current_version.clone()
    }

    pub fn set_feed_path(&self, path: impl Into<PathBuf>) {
        let mut shared = self.lock();
        shared.source = Some(UpdateSource::File(path.into()));
        shared.config_error = None;
    }

    pub fn set_manifest_url(&self, url: impl Into<String>) {
        let mut shared = self.lock();
        let url = url.into();
        if let Ok(parsed) = url::Url::parse(&url)
            && let Some(host) = parsed.host_str()
        {
            add_host(&mut shared.allowed_hosts, host);
        }
        shared.source = Some(UpdateSource::Url(url));
        shared.config_error = None;
    }

    pub fn feed_path(&self) -> Option<PathBuf> {
        match self.lock().source.clone() {
            Some(UpdateSource::File(path)) => Some(path),
            _ => None,
        }
    }

    pub fn set_cache_dir(&self, path: impl Into<PathBuf>) {
        self.lock().cache_dir = path.into();
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.lock().cache_dir.clone()
    }

    pub fn set_install_root(&self, root: Option<PathBuf>) {
        let mut shared = self.lock();
        shared.helper_path = root
            .as_ref()
            .map(|root| root.join("bin").join("KeyIDE-updater.exe"));
        shared.install_root = root;
    }

    pub fn set_helper_path(&self, path: Option<PathBuf>) {
        self.lock().helper_path = path;
    }

    pub fn set_allow_file_sources(&self, allow: bool) {
        self.lock().allow_file_sources = allow;
    }

    pub fn set_require_authenticode(&self, require: bool) {
        self.lock().require_authenticode = require;
    }

    pub fn set_allowed_download_hosts(&self, hosts: Vec<String>) {
        let mut shared = self.lock();
        shared.allowed_hosts.clear();
        for host in hosts {
            add_host(&mut shared.allowed_hosts, &host);
        }
    }

    pub fn add_allowed_download_host(&self, host: &str) {
        add_host(&mut self.lock().allowed_hosts, host);
    }

    pub fn set_public_keys(&self, keys: &[String]) -> Result<(), String> {
        let parsed = parse_public_keys(&keys.join(",")).map_err(|error| error.to_string())?;
        self.lock().public_keys = parsed;
        Ok(())
    }

    pub fn settings(&self) -> UpdateSettings {
        self.lock().settings.clone()
    }

    pub fn apply_settings(&self, settings: UpdateSettings) {
        self.lock().settings = settings;
    }

    pub fn set_channel(&self, channel: UpdateChannel) {
        self.lock().settings.channel = channel;
    }

    pub fn set_silent_updates(&self, silent: bool) {
        self.lock().settings.silent_updates = silent;
    }

    pub fn is_configured(&self) -> bool {
        let shared = self.lock();
        shared.source.is_some() && shared.config_error.is_none()
    }

    pub fn config_error(&self) -> Option<String> {
        self.lock().config_error.clone()
    }

    pub fn state(&self) -> UpdateState {
        self.lock().state.clone()
    }

    pub fn last_checked_unix(&self) -> Option<u64> {
        self.lock().last_checked_unix
    }

    pub fn last_update_result(&self) -> Option<UpdateResult> {
        self.lock().last_update_result.clone()
    }

    /// Force-check the manifest, verify its signature and select a newer
    /// release. Does not download unless [`Self::download_now`] is called.
    pub fn check_now(&self) -> UpdateState {
        self.set_state(UpdateState::Checking);
        match self.check_internal() {
            Ok(state) => {
                if !matches!(state, UpdateState::Failed { .. }) {
                    self.record_check_time();
                }
                self.set_state(state.clone());
                state
            }
            Err(error) => {
                let state = UpdateState::Failed {
                    stage: error.stage(),
                    message: error.to_string(),
                };
                self.set_state(state.clone());
                state
            }
        }
    }

    /// Check, then automatically download when `silent_updates` is enabled.
    pub fn check_and_download(&self) -> UpdateState {
        let state = self.check_now();
        if matches!(state, UpdateState::Available { .. }) && self.settings().silent_updates {
            self.download_now()
        } else {
            state
        }
    }

    /// Startup check with a 24h throttle; failures are returned as state and
    /// never block startup.
    pub fn check_on_startup(&self) -> UpdateState {
        if !self.should_check_on_startup() {
            return self.state();
        }
        self.check_and_download()
    }

    fn should_check_on_startup(&self) -> bool {
        let last = self.lock().last_checked_unix;
        match last {
            Some(last) => now_unix().saturating_sub(last) >= STARTUP_CHECK_INTERVAL_SECS,
            None => true,
        }
    }

    fn check_internal(&self) -> Result<UpdateState, UpdateError> {
        let (
            current,
            settings,
            source,
            public_keys,
            allowed_hosts,
            allow_file_sources,
            cache_dir,
            config_error,
        ) = {
            let shared = self.lock();
            (
                shared.current_version.clone(),
                shared.settings.clone(),
                shared.source.clone(),
                shared.public_keys.clone(),
                shared.allowed_hosts.clone(),
                shared.allow_file_sources,
                shared.cache_dir.clone(),
                shared.config_error.clone(),
            )
        };
        if let Some(message) = config_error {
            return Err(UpdateError::Check(message));
        }
        let Some(source) = source else {
            return Err(UpdateError::NotConfigured);
        };
        let signature_required = !public_keys.is_empty() || !cfg!(debug_assertions);
        let (manifest_bytes, signature) = transport::fetch_manifest(
            &source,
            &allowed_hosts,
            allow_file_sources,
            signature_required,
        )
        .map_err(|error| UpdateError::Check(error.to_string()))?;
        if signature_required {
            let signature = signature.ok_or(UpdateError::Verify(
                "更新清单缺少 detached .sig 签名文件".to_string(),
            ))?;
            verify_manifest_signature(&manifest_bytes, &signature, &public_keys)?;
        }
        let text = String::from_utf8(manifest_bytes)
            .map_err(|error| UpdateError::Check(format!("更新清单不是有效 UTF-8：{error}")))?;
        let manifest: UpdateManifest = serde_json::from_str(&text)
            .map_err(|error| UpdateError::Check(format!("解析更新清单失败：{error}")))?;
        let selected = manifest
            .select_release(&current, settings.channel)
            .map_err(|error| UpdateError::Check(error.to_string()))?;
        let Some(release) = selected else {
            {
                let mut shared = self.lock();
                shared.pending_release = None;
                shared.downloaded_installer = None;
            }
            return Ok(UpdateState::UpToDate {
                current_version: current,
            });
        };
        if let Some(path) = cached_installer(&release, &cache_dir) {
            self.lock().pending_release = Some(release.clone());
            self.lock().downloaded_installer = Some(path.clone());
            return Ok(UpdateState::ReadyToInstall {
                version: release.version.clone(),
                channel: release.channel,
                notes: release.notes.clone(),
                installer_path: path.to_string_lossy().into_owned(),
                size: release.installer.size,
            });
        }
        self.lock().pending_release = Some(release.clone());
        self.lock().downloaded_installer = None;
        Ok(UpdateState::Available {
            version: release.version,
            channel: release.channel,
            notes: release.notes,
            notes_url: release.notes_url,
            size: release.installer.size,
            published_at: release.published_at,
        })
    }

    /// Download and verify the selected release, reusing a verified cached
    /// installer when possible.
    pub fn download_now(&self) -> UpdateState {
        {
            let mut shared = self.lock();
            if shared.downloading {
                return shared.state.clone();
            }
            if matches!(shared.state, UpdateState::ReadyToInstall { .. }) {
                return shared.state.clone();
            }
            shared.downloading = true;
        }
        let result = self.download_internal();
        let mut shared = self.lock();
        shared.downloading = false;
        match result {
            Ok(state) => {
                shared.state = state.clone();
                state
            }
            Err(error) => {
                let state = UpdateState::Failed {
                    stage: error.stage(),
                    message: error.to_string(),
                };
                shared.state = state.clone();
                state
            }
        }
    }

    fn download_internal(&self) -> Result<UpdateState, UpdateError> {
        let (release, cache_dir, allowed_hosts, allow_file_sources, require_authenticode) = {
            let shared = self.lock();
            let Some(release) = shared.pending_release.clone() else {
                return Err(UpdateError::Download(
                    "没有可下载的更新，请先检查更新".to_string(),
                ));
            };
            (
                release,
                shared.cache_dir.clone(),
                shared.allowed_hosts.clone(),
                shared.allow_file_sources,
                shared.require_authenticode,
            )
        };
        let total = Some(release.installer.size);
        self.set_state(UpdateState::Downloading {
            version: release.version.clone(),
            channel: release.channel,
            downloaded: 0,
            total,
        });
        let fallback_name = format!("KeyIDE-{}-Setup.exe", release.version);
        let file_name = transport::file_name_from_url(
            release
                .installer
                .urls
                .first()
                .map(String::as_str)
                .unwrap_or_default(),
            &fallback_name,
        );
        let dest_dir = cache_dir.join(sanitize_version_dir(&release.version));
        let expected_sha256 = release.installer.sha256.trim().to_ascii_lowercase();
        let progress_service = self.clone();
        let progress_version = release.version.clone();
        let progress_channel = release.channel;
        let progress = move |downloaded: u64, total: Option<u64>| {
            let mut shared = progress_service.lock();
            if matches!(
                &shared.state,
                UpdateState::Downloading { version, .. } if version == &progress_version
            ) {
                shared.state = UpdateState::Downloading {
                    version: progress_version.clone(),
                    channel: progress_channel,
                    downloaded,
                    total,
                };
            }
        };
        let installer = transport::download_installer(&InstallerDownload {
            urls: &release.installer.urls,
            allowed_hosts: &allowed_hosts,
            allow_file_sources,
            dest_dir: &dest_dir,
            file_name: &file_name,
            expected_size: release.installer.size,
            expected_sha256: &expected_sha256,
            progress: &progress,
        })
        .map_err(|error| {
            if error.is_integrity() {
                UpdateError::Verify(error.to_string())
            } else {
                UpdateError::Download(error.to_string())
            }
        })?;
        if require_authenticode {
            verify::verify_authenticode(&installer)?;
        }
        let state = UpdateState::ReadyToInstall {
            version: release.version.clone(),
            channel: release.channel,
            notes: release.notes.clone(),
            installer_path: installer.to_string_lossy().into_owned(),
            size: release.installer.size,
        };
        self.lock().downloaded_installer = Some(installer);
        Ok(state)
    }

    /// Validate the ready installer and write the pending journal without
    /// spawning the helper. Used by tests and diagnostics.
    pub fn prepare_install(&self) -> Result<InstallPlan, UpdateError> {
        self.build_install_plan(true)
    }

    /// Write the pending journal and launch the detached helper. The caller is
    /// responsible for saving documents and quitting the app afterwards.
    pub fn launch_install(&self) -> Result<InstallPlan, UpdateError> {
        let plan = self.build_install_plan(true)?;
        // The installer replaces bin\KeyIDE-updater.exe; launch a copy in the
        // data cache so Windows does not lock the installed helper file.
        let cache_dir = plan
            .pending_path
            .parent()
            .ok_or_else(|| UpdateError::Install("更新缓存目录无效".to_string()))?;
        let staged_helper = cache_dir.join(format!(
            "KeyIDE-updater-{}.exe",
            sanitize_version_dir(&plan.version)
        ));
        if staged_helper.exists() {
            let _ = std::fs::remove_file(&staged_helper);
        }
        if let Err(error) = std::fs::copy(&plan.helper_path, &staged_helper) {
            let _ = std::fs::remove_file(&plan.pending_path);
            return Err(UpdateError::Install(format!(
                "无法暂存更新程序到 {}：{error}",
                staged_helper.display()
            )));
        }
        let mut command = Command::new(&staged_helper);
        command
            .args(&plan.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Err(error) = command.spawn() {
            let _ = std::fs::remove_file(&plan.pending_path);
            return Err(UpdateError::Install(format!(
                "无法启动更新程序 {}：{error}",
                staged_helper.display()
            )));
        }
        self.set_state(UpdateState::Installing {
            version: plan.version.clone(),
        });
        Ok(plan)
    }

    fn build_install_plan(&self, write_pending: bool) -> Result<InstallPlan, UpdateError> {
        let (state, root, helper_override, installer, release, cache_dir, current_version) = {
            let shared = self.lock();
            (
                shared.state.clone(),
                shared.install_root.clone(),
                shared.helper_path.clone(),
                shared.downloaded_installer.clone(),
                shared.pending_release.clone(),
                shared.cache_dir.clone(),
                shared.current_version.clone(),
            )
        };
        let UpdateState::ReadyToInstall {
            version,
            channel,
            notes,
            ..
        } = state
        else {
            return Err(UpdateError::Install(
                "没有已下载并校验完成的更新".to_string(),
            ));
        };
        let root = root.ok_or_else(|| {
            UpdateError::Install(
                "当前不是安装版 KeyIDE，无法自动安装；请手动运行下载的安装包".to_string(),
            )
        })?;
        if !root.join("bin").join("keyide.install").is_file() {
            return Err(UpdateError::Install(format!(
                "安装目录缺少 keyide.install 标记：{}",
                root.display()
            )));
        }
        let installer =
            installer.ok_or_else(|| UpdateError::Install("缺少已下载的安装包路径".to_string()))?;
        let release =
            release.ok_or_else(|| UpdateError::Install("缺少已选择的更新元数据".to_string()))?;
        if release.version != version {
            return Err(UpdateError::Install(
                "更新元数据版本与就绪版本不一致".to_string(),
            ));
        }
        let cache_canonical = ensure_dir(&cache_dir)
            .and_then(|_| std::fs::canonicalize(&cache_dir))
            .map_err(|error| {
                UpdateError::Install(format!(
                    "无法访问更新缓存目录 {}：{error}",
                    cache_dir.display()
                ))
            })?;
        let installer_canonical = std::fs::canonicalize(&installer).map_err(|error| {
            UpdateError::Install(format!("无法访问安装包 {}：{error}", installer.display()))
        })?;
        if !installer_canonical.starts_with(&cache_canonical) {
            return Err(UpdateError::Install(
                "安装包不在更新缓存目录内，拒绝执行".to_string(),
            ));
        }
        let metadata = std::fs::metadata(&installer_canonical)
            .map_err(|error| UpdateError::Install(format!("无法读取安装包信息：{error}")))?;
        if metadata.len() != release.installer.size {
            return Err(UpdateError::Verify(format!(
                "安装包大小不匹配：期望 {}，实际 {}",
                release.installer.size,
                metadata.len()
            )));
        }
        let expected_sha = release.installer.sha256.trim().to_ascii_lowercase();
        let actual_sha = transport::sha256_file(&installer_canonical)
            .map_err(|error| UpdateError::Verify(error.to_string()))?;
        if !actual_sha.eq_ignore_ascii_case(&expected_sha) {
            return Err(UpdateError::Verify(
                "安装包 SHA-256 校验失败，拒绝安装".to_string(),
            ));
        }
        let helper_path =
            helper_override.unwrap_or_else(|| root.join("bin").join("KeyIDE-updater.exe"));
        if !helper_path.is_file() {
            return Err(UpdateError::Install(format!(
                "找不到更新辅助程序 {}，请重新安装包含更新程序的版本",
                helper_path.display()
            )));
        }
        let installer_path = clean_path(&installer_canonical);
        let pending_path = cache_dir.join(PENDING_FILE);
        let result_path = cache_dir.join(RESULT_FILE);
        let log_path = cache_dir.join("updater.log");
        if write_pending {
            let pending = PendingUpdate {
                from_version: current_version,
                to_version: version.clone(),
                channel,
                notes,
                installer_path: installer_path.clone(),
                sha256: expected_sha.clone(),
                size: release.installer.size,
                created_at_unix: now_unix(),
            };
            write_json_atomic(&pending_path, &pending)
                .map_err(|error| UpdateError::Install(format!("写入更新事务失败：{error}")))?;
        }
        let args: Vec<OsString> = vec![
            "--wait-pid".into(),
            std::process::id().to_string().into(),
            "--install-root".into(),
            root.into_os_string(),
            "--installer".into(),
            installer_path.into_os_string(),
            "--sha256".into(),
            expected_sha.into(),
            "--version".into(),
            version.clone().into(),
            "--result".into(),
            result_path.clone().into_os_string(),
            "--log".into(),
            log_path.into_os_string(),
        ];
        Ok(InstallPlan {
            helper_path,
            args,
            version,
            pending_path,
            result_path,
        })
    }

    /// Reconcile a pending update transaction after startup. Consumes
    /// `pending.json`/`result.json`, stores the outcome and returns it.
    pub fn reconcile_startup(&self) -> Option<UpdateResult> {
        let cache_dir = self.lock().cache_dir.clone();
        let current_version = self.lock().current_version.clone();
        let pending_path = cache_dir.join(PENDING_FILE);
        let result_path = cache_dir.join(RESULT_FILE);
        let pending: Option<PendingUpdate> = read_json_if_exists(&pending_path);
        let result_record: Option<UpdateResultRecord> = read_json_if_exists(&result_path);
        if pending.is_none() && result_record.is_none() {
            return None;
        }
        let now = now_unix();
        let outcome = match pending {
            Some(pending) if pending.to_version == current_version => UpdateResult {
                from_version: pending.from_version,
                to_version: pending.to_version,
                channel: pending.channel,
                notes: pending.notes,
                status: UpdateResultStatus::Installed,
                message: String::new(),
                finished_at_unix: result_record
                    .as_ref()
                    .map(|record| record.finished_at_unix)
                    .filter(|value| *value > 0)
                    .unwrap_or(now),
            },
            Some(pending) => {
                let (status, message) = match result_record {
                    Some(record) => (
                        record.status.unwrap_or(UpdateResultStatus::Failed),
                        record.message,
                    ),
                    None => (
                        UpdateResultStatus::Failed,
                        format!(
                            "更新程序未完成，当前仍为 {}（目标 {}）",
                            current_version, pending.to_version
                        ),
                    ),
                };
                UpdateResult {
                    from_version: pending.from_version,
                    to_version: pending.to_version,
                    channel: pending.channel,
                    notes: pending.notes,
                    status,
                    message,
                    finished_at_unix: now,
                }
            }
            None => {
                let record = result_record.unwrap_or_default();
                UpdateResult {
                    from_version: String::new(),
                    to_version: current_version.clone(),
                    channel: UpdateChannel::default(),
                    notes: String::new(),
                    status: record.status.unwrap_or(UpdateResultStatus::Failed),
                    message: record.message,
                    finished_at_unix: if record.finished_at_unix > 0 {
                        record.finished_at_unix
                    } else {
                        now
                    },
                }
            }
        };
        let _ = std::fs::remove_file(&pending_path);
        let _ = std::fs::remove_file(&result_path);
        let mut shared = self.lock();
        shared.last_update_result = Some(outcome.clone());
        if outcome.status != UpdateResultStatus::Installed {
            shared.state = UpdateState::Failed {
                stage: UpdateStage::Install,
                message: if outcome.message.is_empty() {
                    outcome.label()
                } else {
                    outcome.message.clone()
                },
            };
        }
        Some(outcome)
    }

    fn set_state(&self, state: UpdateState) {
        self.lock().state = state;
    }

    fn record_check_time(&self) {
        let now = now_unix();
        let (cache_dir, should_write) = {
            let mut shared = self.lock();
            shared.last_checked_unix = Some(now);
            (shared.cache_dir.clone(), true)
        };
        if !should_write {
            return;
        }
        if let Err(error) = ensure_dir(&cache_dir) {
            eprintln!("写入更新检查时间失败：{error}");
            return;
        }
        let path = cache_dir.join(LAST_CHECK_FILE);
        let value = serde_json::json!({"checkedAtUnix": now});
        if let Err(error) = write_json_atomic(&path, &value) {
            eprintln!("写入 {} 失败：{error}", path.display());
        }
    }
}

impl Application {
    /// 应用级更新器服务。
    pub fn updater(&self) -> std::rc::Rc<UpdaterService> {
        self.services()
            .get::<UpdaterService>()
            .expect("UpdaterService 在 Application::new 中注册")
    }
}

pub(crate) fn install_application_services(application: &Application) {
    application
        .services()
        .register(UpdaterService::from_environment(application.config_dir()));
}

fn env_or_compiled(name: &str, compiled: Option<&str>) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            compiled
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
}

fn parse_manifest_source(raw: &str, allow_file_sources: bool) -> Result<UpdateSource, String> {
    let raw = raw.trim();
    if let Ok(url) = url::Url::parse(raw) {
        match url.scheme() {
            "https" => return Ok(UpdateSource::Url(raw.to_string())),
            "file" => {
                if !allow_file_sources {
                    return Err("发行版不允许 file:// 更新源".to_string());
                }
                let path = url
                    .to_file_path()
                    .map_err(|_| format!("file:// 地址无效：{raw}"))?;
                return Ok(UpdateSource::File(path));
            }
            other => {
                return Err(format!("不支持的更新源协议 {other}（只允许 https）"));
            }
        }
    }
    if allow_file_sources {
        return Ok(UpdateSource::File(PathBuf::from(raw)));
    }
    Err(format!("更新源地址无效：{raw}"))
}

fn parse_public_keys(raw: &str) -> Result<Vec<Vec<u8>>, SignatureError> {
    let mut keys = Vec::new();
    for part in raw
        .split([',', ';', '\n', '\r', '\t'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        keys.push(decode_public_key(part)?);
    }
    if keys.is_empty() {
        return Err(SignatureError::MissingPublicKey);
    }
    Ok(keys)
}

fn add_host(hosts: &mut Vec<String>, host: &str) {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if !host.is_empty() && !hosts.iter().any(|existing| existing == &host) {
        hosts.push(host);
    }
}

fn cached_installer(release: &UpdateRelease, cache_dir: &Path) -> Option<PathBuf> {
    let fallback_name = format!("KeyIDE-{}-Setup.exe", release.version);
    let file_name = transport::file_name_from_url(
        release
            .installer
            .urls
            .first()
            .map(String::as_str)
            .unwrap_or_default(),
        &fallback_name,
    );
    let path = cache_dir
        .join(sanitize_version_dir(&release.version))
        .join(file_name);
    let metadata = std::fs::metadata(&path).ok()?;
    if metadata.len() != release.installer.size {
        return None;
    }
    let actual = transport::sha256_file(&path).ok()?;
    actual
        .eq_ignore_ascii_case(release.installer.sha256.trim())
        .then_some(path)
}

/// `canonicalize()` on Windows returns verbatim `\\?\C:\...` paths. Strip the
/// prefix before handing paths to NSIS (`/D=`) and ShellExecute.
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

fn sanitize_version_dir(version: &str) -> String {
    let mut out = String::new();
    for ch in version.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '+') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "update".to_string()
    } else {
        out
    }
}

fn ensure_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn read_last_check(cache_dir: &Path) -> Option<u64> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct LastCheck {
        checked_at_unix: u64,
    }
    let path = cache_dir.join(LAST_CHECK_FILE);
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<LastCheck>(&text)
        .ok()
        .map(|value| value.checked_at_unix)
}

fn read_json_if_exists<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str::<T>(&text) {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!("解析 {} 失败：{error}", path.display());
            None
        }
    }
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("update");
    let temp = parent.join(format!("{file_name}.{}.tmp", std::process::id()));
    std::fs::write(&temp, bytes)?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use ring::signature::KeyPair as _;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "keyide-updater-{}-{tag}-{}",
            std::process::id(),
            NEXT_TEST.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn keypair() -> (ring::signature::Ed25519KeyPair, Vec<u8>) {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let public = pair.public_key().as_ref().to_vec();
        (pair, public)
    }

    fn signed_manifest(
        dir: &Path,
        pair: &ring::signature::Ed25519KeyPair,
        installer: &Path,
        version: &str,
        channel: UpdateChannel,
    ) -> PathBuf {
        let bytes = fs::read(installer).unwrap();
        use sha2::Digest as _;
        let sha = sha2::Sha256::digest(&bytes);
        let sha_hex: String = sha.iter().map(|byte| format!("{byte:02x}")).collect();
        let manifest = UpdateManifest {
            schema_version: UPDATE_MANIFEST_SCHEMA_VERSION,
            platform: CURRENT_PLATFORM.to_string(),
            release: UpdateRelease {
                version: version.to_string(),
                channel,
                published_at: "2026-12-29T00:00:00Z".to_string(),
                min_supported_version: None,
                notes: "test release notes".to_string(),
                notes_url: None,
                installer: UpdateInstaller {
                    urls: vec![format!(
                        "file:///{}",
                        installer.to_string_lossy().replace('\\', "/")
                    )],
                    size: bytes.len() as u64,
                    sha256: sha_hex,
                },
            },
        };
        let manifest_path = dir.join("stable.json");
        let raw = serde_json::to_vec_pretty(&manifest).unwrap();
        fs::write(&manifest_path, &raw).unwrap();
        let signature = pair.sign(&raw);
        fs::write(
            dir.join("stable.json.sig"),
            base64::engine::general_purpose::STANDARD.encode(signature.as_ref()),
        )
        .unwrap();
        manifest_path
    }

    fn test_service(dir: &Path, current: &str) -> UpdaterService {
        let service = UpdaterService::with_feed_path(dir.join("stable.json"));
        service.set_current_version(current);
        service.set_cache_dir(dir.join("cache/updates"));
        service.set_allow_file_sources(true);
        service
    }

    #[test]
    fn signed_manifest_check_download_and_prepare_install_flow() {
        let dir = temp_dir("flow");
        let (pair, public) = keypair();
        let installer_bytes = b"fake setup installer payload";
        let installer = dir.join("KeyIDE-0.2.0-windows-x64-Setup.exe");
        fs::write(&installer, installer_bytes).unwrap();
        let manifest_path =
            signed_manifest(&dir, &pair, &installer, "0.2.0", UpdateChannel::Stable);
        let service = test_service(&dir, "0.1.0");
        service
            .set_public_keys(&[base64::engine::general_purpose::STANDARD.encode(&public)])
            .unwrap();
        assert_eq!(service.feed_path(), Some(manifest_path));
        let available = service.check_now();
        assert!(
            matches!(&available, UpdateState::Available { version, size, .. } if version == "0.2.0" && *size == installer_bytes.len() as u64),
            "{available:?}"
        );
        let ready = service.download_now();
        let UpdateState::ReadyToInstall {
            version,
            installer_path,
            ..
        } = &ready
        else {
            panic!("expected ReadyToInstall, got {ready:?}");
        };
        assert_eq!(version, "0.2.0");
        assert!(Path::new(installer_path).is_file());

        // Install plan validation (test root + helper + marker).
        let root = dir.join("install");
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(root.join("bin/keyide.install"), "").unwrap();
        let helper = root.join("bin/KeyIDE-updater.exe");
        fs::write(&helper, b"helper").unwrap();
        service.set_install_root(Some(root.clone()));
        let plan = service.prepare_install().expect("plan");
        assert_eq!(plan.version, "0.2.0");
        assert!(plan.pending_path.is_file());
        let args: Vec<String> = plan
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.windows(2).any(|pair| pair == ["--version", "0.2.0"]));
        assert!(args.windows(2).any(|pair| pair[0] == "--wait-pid"));

        // Simulate helper failure result; reconcile consumes journal and reports failure.
        let result = UpdateResultRecord {
            status: Some(UpdateResultStatus::Failed),
            message: "user cancelled UAC".to_string(),
            finished_at_unix: 42,
        };
        write_json_atomic(&plan.result_path, &result).unwrap();
        let reconciled = service.reconcile_startup().expect("result");
        assert_eq!(reconciled.status, UpdateResultStatus::Failed);
        assert_eq!(reconciled.to_version, "0.2.0");
        assert!(!plan.pending_path.exists());
        assert!(!plan.result_path.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_tampered_signature_and_wrong_hash() {
        let dir = temp_dir("tamper");
        let (pair, public) = keypair();
        let installer = dir.join("KeyIDE-0.2.0-Setup.exe");
        fs::write(&installer, b"payload").unwrap();
        signed_manifest(&dir, &pair, &installer, "0.2.0", UpdateChannel::Stable);
        let service = test_service(&dir, "0.1.0");
        service
            .set_public_keys(&[base64::engine::general_purpose::STANDARD.encode(&public)])
            .unwrap();
        // Tamper with the manifest after signing.
        let manifest_path = dir.join("stable.json");
        let mut raw = fs::read_to_string(&manifest_path).unwrap();
        raw = raw.replace("test release notes", "tampered notes");
        fs::write(&manifest_path, raw).unwrap();
        let state = service.check_now();
        assert!(
            matches!(
                state,
                UpdateState::Failed {
                    stage: UpdateStage::Verify,
                    ..
                }
            ),
            "{state:?}"
        );

        // Re-sign valid manifest, then corrupt the installer bytes to hit hash verification.
        signed_manifest(&dir, &pair, &installer, "0.2.0", UpdateChannel::Stable);
        let dir_for_installer = dir.clone();
        drop(installer);
        let installer_path = dir_for_installer.join("KeyIDE-0.2.0-Setup.exe");
        // Corrupt after manifest was generated.
        fs::write(&installer_path, b"other payload").unwrap();
        let available = service.check_now();
        assert!(
            matches!(available, UpdateState::Available { .. }),
            "{available:?}"
        );
        let failed = service.download_now();
        assert!(
            matches!(
                failed,
                UpdateState::Failed {
                    stage: UpdateStage::Verify,
                    ..
                }
            ),
            "{failed:?}"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn channels_and_startup_throttle_are_respected() {
        let dir = temp_dir("channels");
        let (pair, public) = keypair();
        let installer = dir.join("KeyIDE-0.2.0-beta.1-Setup.exe");
        fs::write(&installer, b"beta payload").unwrap();
        signed_manifest(&dir, &pair, &installer, "0.2.0-beta.1", UpdateChannel::Beta);
        let service = test_service(&dir, "0.2.0-beta.1");
        service
            .set_public_keys(&[base64::engine::general_purpose::STANDARD.encode(&public)])
            .unwrap();
        service.set_channel(UpdateChannel::Stable);
        let state = service.check_now();
        assert!(
            matches!(
                state,
                UpdateState::Failed {
                    stage: UpdateStage::Check,
                    ..
                }
            ),
            "{state:?}"
        );
        // beta accepts beta and sees same version as up to date
        service.set_channel(UpdateChannel::Beta);
        assert!(matches!(service.check_now(), UpdateState::UpToDate { .. }));
        // Startup throttle uses persisted last-check timestamp.
        service.set_current_version("0.1.0");
        assert!(matches!(
            service.check_on_startup(),
            UpdateState::UpToDate { .. }
        ));
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn canonical_windows_paths_strip_verbatim_prefix() {
        assert_eq!(
            clean_path(Path::new(r"\\?\C:\Program Files\KeyIDE")),
            PathBuf::from(r"C:\Program Files\KeyIDE")
        );
        assert_eq!(
            clean_path(Path::new(r"\\?\UNC\server\share\KeyIDE")),
            PathBuf::from(r"\\server\share\KeyIDE")
        );
    }

    #[test]
    fn update_settings_round_trip_with_defaults() {
        let settings = UpdateSettings::default();
        assert_eq!(settings.channel, UpdateChannel::Stable);
        assert!(!settings.silent_updates);
        assert!(settings.check_on_startup);
        let parsed: UpdateSettings =
            serde_json::from_str(r#"{"channel":"beta","silent_updates":true}"#).unwrap();
        assert_eq!(parsed.channel, UpdateChannel::Beta);
        assert!(parsed.silent_updates);
        assert!(parsed.check_on_startup);
        let json = serde_json::to_value(&parsed).unwrap();
        assert_eq!(json["channel"], "beta");
    }
}
