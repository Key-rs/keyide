//! 平台更新器（INF-P2.3）：本地更新源检查、频道过滤与静默更新开关。
//!
//! 不内置网络下载/安装（任务边界不做自动更新分发）：更新源为配置目录下的本地
//! `updates/feed.json`，可观测状态（`Idle/UpToDate/Available/SilentStaged/Failed`）
//! 供设置页与产品通知消费。静默开关开启时发现更新只进入 `SilentStaged` 而不提示用户。

use std::cell::RefCell;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::version::Version;

pub const UPDATES_FEED_FILE: &str = "updates/feed.json";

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
}

fn default_check_on_startup() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateSettings {
    #[serde(default)]
    pub channel: UpdateChannel,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateFeedEntry {
    pub version: String,
    #[serde(default)]
    pub channel: UpdateChannel,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateFeed {
    #[serde(default)]
    pub entries: Vec<UpdateFeedEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateState {
    Idle,
    UpToDate {
        current_version: String,
    },
    Available {
        version: String,
        channel: UpdateChannel,
        notes: String,
    },
    SilentStaged {
        version: String,
        channel: UpdateChannel,
        notes: String,
    },
    Failed {
        message: String,
    },
}

impl UpdateState {
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "空闲".to_string(),
            Self::UpToDate { current_version } => format!("已是最新（{current_version}）"),
            Self::Available { version, .. } => format!("发现更新 {version}"),
            Self::SilentStaged { version, .. } => format!("更新已静默暂存 {version}"),
            Self::Failed { message } => format!("检查失败: {message}"),
        }
    }

    pub fn available_version(&self) -> Option<&str> {
        match self {
            Self::Available { version, .. } | Self::SilentStaged { version, .. } => Some(version),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    Feed { path: PathBuf, message: String },
    Version(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Feed { path, message } => {
                write!(f, "读取更新源 {} 失败: {message}", path.display())
            }
            Self::Version(message) => write!(f, "版本号无效: {message}"),
        }
    }
}

impl std::error::Error for UpdateError {}

struct UpdaterState {
    current_version: String,
    settings: UpdateSettings,
    feed_path: Option<PathBuf>,
    state: UpdateState,
}

/// 应用级更新器服务（`Application::updater()`）。
#[derive(Clone)]
pub struct UpdaterService {
    inner: Rc<RefCell<UpdaterState>>,
}

impl Default for UpdaterService {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdaterService {
    pub fn new() -> Self {
        Self::with_optional_feed_path(None)
    }

    pub fn with_feed_path(path: impl Into<PathBuf>) -> Self {
        Self::with_optional_feed_path(Some(path.into()))
    }

    fn with_optional_feed_path(feed_path: Option<PathBuf>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(UpdaterState {
                current_version: env!("CARGO_PKG_VERSION").to_string(),
                settings: UpdateSettings::default(),
                feed_path,
                state: UpdateState::Idle,
            })),
        }
    }

    pub fn set_current_version(&self, version: impl Into<String>) {
        self.inner.borrow_mut().current_version = version.into();
    }

    pub fn current_version(&self) -> String {
        self.inner.borrow().current_version.clone()
    }

    pub fn set_feed_path(&self, path: impl Into<PathBuf>) {
        self.inner.borrow_mut().feed_path = Some(path.into());
    }

    pub fn feed_path(&self) -> Option<PathBuf> {
        self.inner.borrow().feed_path.clone()
    }

    pub fn settings(&self) -> UpdateSettings {
        self.inner.borrow().settings.clone()
    }

    pub fn apply_settings(&self, settings: UpdateSettings) {
        self.inner.borrow_mut().settings = settings;
    }

    pub fn set_channel(&self, channel: UpdateChannel) {
        self.inner.borrow_mut().settings.channel = channel;
    }

    pub fn set_silent_updates(&self, silent: bool) {
        self.inner.borrow_mut().settings.silent_updates = silent;
    }

    pub fn state(&self) -> UpdateState {
        self.inner.borrow().state.clone()
    }

    /// 检查本地更新源：按当前频道选择高于当前版本的最高条目；静默开关决定提示或暂存。
    pub fn check_now(&self) -> UpdateState {
        let (current, settings, feed_path) = {
            let state = self.inner.borrow();
            (
                state.current_version.clone(),
                state.settings.clone(),
                state.feed_path.clone(),
            )
        };
        let next = self.compute_check(&current, &settings, feed_path.as_deref());
        self.inner.borrow_mut().state = next.clone();
        next
    }

    fn compute_check(
        &self,
        current: &str,
        settings: &UpdateSettings,
        feed_path: Option<&Path>,
    ) -> UpdateState {
        let Some(path) = feed_path else {
            return UpdateState::UpToDate {
                current_version: current.to_string(),
            };
        };
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return UpdateState::UpToDate {
                    current_version: current.to_string(),
                };
            }
            Err(error) => {
                return UpdateState::Failed {
                    message: format!("读取 {} 失败: {error}", path.display()),
                };
            }
        };
        let feed: UpdateFeed = match serde_json::from_str(&text) {
            Ok(feed) => feed,
            Err(error) => {
                return UpdateState::Failed {
                    message: format!("解析 {} 失败: {error}", path.display()),
                };
            }
        };
        let current_version = match Version::parse(current) {
            Ok(version) => version,
            Err(error) => {
                return UpdateState::Failed {
                    message: format!("当前版本无效: {error}"),
                };
            }
        };
        let mut best: Option<(Version, UpdateFeedEntry)> = None;
        for entry in feed.entries {
            if !settings.channel.accepts(entry.channel) {
                continue;
            }
            let version = match Version::parse(&entry.version) {
                Ok(version) => version,
                Err(_) => continue,
            };
            if version <= current_version {
                continue;
            }
            if best
                .as_ref()
                .is_none_or(|(best_version, _)| version > *best_version)
            {
                best = Some((version, entry));
            }
        }
        match best {
            None => UpdateState::UpToDate {
                current_version: current.to_string(),
            },
            Some((_, entry)) => {
                if settings.silent_updates {
                    UpdateState::SilentStaged {
                        version: entry.version,
                        channel: entry.channel,
                        notes: entry.notes,
                    }
                } else {
                    UpdateState::Available {
                        version: entry.version,
                        channel: entry.channel,
                        notes: entry.notes,
                    }
                }
            }
        }
    }
}

impl Application {
    /// 应用级更新器服务。
    pub fn updater(&self) -> Rc<UpdaterService> {
        self.services()
            .get::<UpdaterService>()
            .expect("UpdaterService 在 Application::new 中注册")
    }
}

pub(crate) fn install_application_services(application: &crate::application::Application) {
    application
        .services()
        .register(UpdaterService::with_feed_path(
            application.config_dir().join(UPDATES_FEED_FILE),
        ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_feed(tag: &str, text: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("keyide-updater-{}-{tag}.json", std::process::id()));
        std::fs::write(&path, text).expect("写更新源");
        path
    }

    #[test]
    fn missing_or_malformed_feed_is_reported_without_panicking() {
        let service = UpdaterService::with_feed_path(
            std::env::temp_dir().join("keyide-updater-definitely-missing/feed.json"),
        );
        service.set_current_version("1.0.0");
        let state = service.check_now();
        assert!(matches!(
            state,
            UpdateState::UpToDate { ref current_version } if current_version == "1.0.0"
        ));
        assert_eq!(state.label(), "已是最新（1.0.0）");

        let bad = temp_feed("bad", "{");
        let service = UpdaterService::with_feed_path(&bad);
        service.set_current_version("1.0.0");
        let state = service.check_now();
        assert!(matches!(state, UpdateState::Failed { .. }));
        assert!(state.label().contains("检查失败"));
        let _ = std::fs::remove_file(bad);
    }

    #[test]
    fn channel_filter_version_compare_and_silent_switch_control_state() {
        let feed = temp_feed(
            "channels",
            &serde_json::json!({
                "entries": [
                    {"version": "1.1.0", "channel": "stable", "notes": "stable fix"},
                    {"version": "1.2.0", "channel": "beta", "notes": "beta feature"},
                    {"version": "1.3.0", "channel": "nightly", "notes": "nightly build"},
                    {"version": "0.9.0", "channel": "stable", "notes": "older ignored"}
                ]
            })
            .to_string(),
        );
        let service = UpdaterService::with_feed_path(&feed);
        service.set_current_version("1.0.0");

        service.set_channel(UpdateChannel::Stable);
        let state = service.check_now();
        assert!(matches!(
            &state,
            UpdateState::Available { version, channel, notes }
                if version == "1.1.0" && *channel == UpdateChannel::Stable && notes == "stable fix"
        ));
        assert_eq!(state.label(), "发现更新 1.1.0");

        service.set_channel(UpdateChannel::Beta);
        let state = service.check_now();
        assert_eq!(state.available_version(), Some("1.2.0"));

        service.set_channel(UpdateChannel::Nightly);
        service.set_silent_updates(true);
        let state = service.check_now();
        assert!(
            matches!(
                &state,
                UpdateState::SilentStaged { version, channel, .. }
                    if version == "1.3.0" && *channel == UpdateChannel::Nightly
            ),
            "{state:?}"
        );
        assert_eq!(state.label(), "更新已静默暂存 1.3.0");

        service.set_channel(UpdateChannel::Stable);
        service.set_silent_updates(false);
        service.set_current_version("2.0.0");
        assert!(matches!(
            service.check_now(),
            UpdateState::UpToDate { ref current_version } if current_version == "2.0.0"
        ));
        let _ = std::fs::remove_file(feed);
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
