//! 远程开发接口边界（INF-P2.3）：只定义中性提供者扩展点与连接模型，不包含传输实现。
//!
//! 远程开发后端由插件或产品包经 [`REMOTE_DEVELOPMENT_EP`] 贡献
//! [`RemoteDevelopmentProvider`]；目标类型由提供者自定义字符串标识。本阶段仅做提供者发现、
//! 目标枚举与连接委托，不建立实际远程通道（PLAN §1.1 边界）。

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::application::Application;
use crate::extensions::{ExtensionArea, ExtensionEntry, ExtensionError, ExtensionPoint};
use crate::plugin::PluginHost;

/// 远程开发后端类型：由提供者定义的稳定字符串 id（平台不内置具体生态枚举）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RemoteKind(String);

impl RemoteKind {
    pub fn new(id: impl Into<String>) -> Self {
        let id = id.into();
        let trimmed = id.trim();
        if trimmed.is_empty() {
            Self("unknown".to_owned())
        } else {
            Self(trimmed.to_owned())
        }
    }

    pub fn unknown() -> Self {
        Self("unknown".to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for RemoteKind {
    fn default() -> Self {
        Self::unknown()
    }
}

impl fmt::Display for RemoteKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for RemoteKind {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for RemoteKind {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

/// 可供连接的一个远程目标。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteTarget {
    pub id: String,
    pub name: String,
    pub kind: RemoteKind,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_root: Option<String>,
    #[serde(default)]
    pub description: String,
}

impl RemoteTarget {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: impl Into<RemoteKind>,
        host: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            host: host.into(),
            workspace_root: None,
            description: String::new(),
        }
    }

    pub fn with_workspace_root(mut self, root: impl Into<String>) -> Self {
        self.workspace_root = Some(root.into());
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
}

/// 连接成功后的远程会话句柄（传输实现由提供者负责）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteConnection {
    pub connection_id: String,
    pub target_id: String,
    pub kind: RemoteKind,
    pub host: String,
    pub workspace_root: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteError {
    UnknownTarget(String),
    UnknownConnection(String),
    Provider(String),
    Unsupported(String),
}

impl fmt::Display for RemoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTarget(id) => write!(f, "未找到远程目标: {id}"),
            Self::UnknownConnection(id) => write!(f, "未找到远程连接: {id}"),
            Self::Provider(message) => write!(f, "远程开发提供者失败: {message}"),
            Self::Unsupported(message) => write!(f, "远程开发传输尚未实现: {message}"),
        }
    }
}

impl std::error::Error for RemoteError {}

/// 远程开发提供者契约：枚举目标、建立连接与断开连接。
pub trait RemoteDevelopmentProvider: Send + Sync {
    fn provider_id(&self) -> &str;
    fn display_name(&self) -> &str;
    fn targets(&self) -> Vec<RemoteTarget>;
    fn connect(&self, target_id: &str) -> Result<RemoteConnection, RemoteError>;
    fn disconnect(&self, connection_id: &str) -> Result<(), RemoteError>;
}

#[derive(Clone)]
pub struct RemoteDevelopmentContribution {
    pub provider: Arc<dyn RemoteDevelopmentProvider>,
}

impl RemoteDevelopmentContribution {
    pub fn new(provider: Arc<dyn RemoteDevelopmentProvider>) -> Self {
        Self { provider }
    }
}

/// 远程开发提供者扩展点（Application 级）。
pub const REMOTE_DEVELOPMENT_EP: ExtensionPoint<RemoteDevelopmentContribution> =
    ExtensionPoint::new("keyide.remote.development", ExtensionArea::Application);

pub fn declare_extensions(application: &Application) -> Result<(), ExtensionError> {
    application.extensions().declare(&REMOTE_DEVELOPMENT_EP)
}

pub fn contribute(host: &mut PluginHost<'_>, contribution: RemoteDevelopmentContribution) {
    host.register_extension(&REMOTE_DEVELOPMENT_EP, 0, contribution);
}

/// 按扩展点顺序返回已注册的远程开发提供者贡献。
pub fn providers(application: &Application) -> Vec<ExtensionEntry<RemoteDevelopmentContribution>> {
    application.extensions().items(&REMOTE_DEVELOPMENT_EP)
}

/// 枚举所有提供者的目标（按目标 id 去重，保留首次出现）。
pub fn targets(application: &Application) -> Vec<RemoteTarget> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for entry in providers(application) {
        for target in entry.value.provider.targets() {
            if seen.insert(target.id.clone()) {
                out.push(target);
            }
        }
    }
    out
}

/// 把连接请求委托给声明了该目标的提供者。
pub fn connect(
    application: &Application,
    target_id: &str,
) -> Result<RemoteConnection, RemoteError> {
    for entry in providers(application) {
        let provider = &entry.value.provider;
        if provider
            .targets()
            .iter()
            .any(|target| target.id == target_id)
        {
            return provider.connect(target_id);
        }
    }
    Err(RemoteError::UnknownTarget(target_id.to_string()))
}

/// 断开连接：依次询问提供者，未知连接由提供者返回 `UnknownConnection` 时继续尝试。
pub fn disconnect(application: &Application, connection_id: &str) -> Result<(), RemoteError> {
    let providers = providers(application);
    if providers.is_empty() {
        return Err(RemoteError::UnknownConnection(connection_id.to_string()));
    }
    for entry in &providers {
        match entry.value.provider.disconnect(connection_id) {
            Ok(()) => return Ok(()),
            Err(RemoteError::UnknownConnection(_)) => continue,
            Err(error) => return Err(error),
        }
    }
    Err(RemoteError::UnknownConnection(connection_id.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeProvider {
        id: &'static str,
        name: &'static str,
        targets: Vec<RemoteTarget>,
        connected: std::sync::Mutex<Vec<String>>,
    }

    impl RemoteDevelopmentProvider for FakeProvider {
        fn provider_id(&self) -> &str {
            self.id
        }

        fn display_name(&self) -> &str {
            self.name
        }

        fn targets(&self) -> Vec<RemoteTarget> {
            self.targets.clone()
        }

        fn connect(&self, target_id: &str) -> Result<RemoteConnection, RemoteError> {
            let Some(target) = self.targets.iter().find(|target| target.id == target_id) else {
                return Err(RemoteError::UnknownTarget(target_id.to_string()));
            };
            self.connected
                .lock()
                .expect("连接锁")
                .push(target_id.to_string());
            Ok(RemoteConnection {
                connection_id: format!("conn-{target_id}"),
                target_id: target.id.clone(),
                kind: target.kind.clone(),
                host: target.host.clone(),
                workspace_root: target
                    .workspace_root
                    .clone()
                    .unwrap_or_else(|| "/workspace".to_string()),
                capabilities: vec!["filesystem".to_string(), "terminal".to_string()],
            })
        }

        fn disconnect(&self, connection_id: &str) -> Result<(), RemoteError> {
            let target_id = connection_id
                .strip_prefix("conn-")
                .ok_or_else(|| RemoteError::UnknownConnection(connection_id.to_string()))?;
            let mut connected = self.connected.lock().expect("连接锁");
            if let Some(index) = connected.iter().position(|id| id == target_id) {
                connected.remove(index);
                Ok(())
            } else {
                Err(RemoteError::UnknownConnection(connection_id.to_string()))
            }
        }
    }

    fn app(tag: &str) -> Application {
        let root = std::env::temp_dir().join(format!("keyide-remote-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Application::new(root)
    }

    #[test]
    fn remote_boundary_without_providers_reports_unknown_and_unsupported() {
        let application = app("empty");
        declare_extensions(&application).expect("声明远程开发 EP");
        assert!(providers(&application).is_empty());
        assert!(targets(&application).is_empty());
        assert_eq!(
            connect(&application, "ssh.demo"),
            Err(RemoteError::UnknownTarget("ssh.demo".into()))
        );
        assert_eq!(
            disconnect(&application, "conn-ssh.demo"),
            Err(RemoteError::UnknownConnection("conn-ssh.demo".into()))
        );
    }

    #[test]
    fn registered_provider_exposes_targets_and_connects() {
        use crate::plugin::PluginId;

        let application = app("provider");
        declare_extensions(&application).expect("声明远程开发 EP");
        let provider = Arc::new(FakeProvider {
            id: "fake.ssh",
            name: "Fake SSH",
            targets: vec![
                RemoteTarget::new("alpha.demo", "Demo Alpha", "alpha", "demo.example")
                    .with_workspace_root("/srv/demo")
                    .with_description("演示远程目标"),
                RemoteTarget::new("beta.demo", "Demo Beta", "beta", "beta://demo"),
            ],
            connected: std::sync::Mutex::new(Vec::new()),
        });
        application
            .extensions()
            .register(
                &REMOTE_DEVELOPMENT_EP,
                PluginId("remote.fake"),
                0,
                RemoteDevelopmentContribution::new(provider),
            )
            .expect("注册远程开发提供者");
        let entries = providers(&application);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].value.provider.provider_id(), "fake.ssh");
        assert_eq!(entries[0].value.provider.display_name(), "Fake SSH");
        let targets = targets(&application);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].id, "alpha.demo");
        assert_eq!(targets[0].kind, RemoteKind::new("alpha"));
        assert_eq!(targets[1].kind, RemoteKind::new("beta"));
        assert_eq!(targets[0].kind.to_string(), "alpha");

        let connection = connect(&application, "alpha.demo").expect("连接远程目标");
        assert_eq!(connection.connection_id, "conn-alpha.demo");
        assert_eq!(connection.host, "demo.example");
        assert_eq!(connection.workspace_root, "/srv/demo");
        assert_eq!(
            connect(&application, "missing"),
            Err(RemoteError::UnknownTarget("missing".into()))
        );
        disconnect(&application, "conn-alpha.demo").expect("断开连接");
        assert_eq!(
            disconnect(&application, "conn-alpha.demo"),
            Err(RemoteError::UnknownConnection("conn-alpha.demo".into()))
        );
    }
}
