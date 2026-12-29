//! 语言/服务器配置描述符：`FileType` → 语言 → 语法 id 与 LSP 服务器命令。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::file_types::FileTypeId;
use crate::vfs::FileType;

/// 语言服务器启动配置；命令/参数/环境可由插件贡献、设置覆盖或
/// `KEYIDE_LANGUAGE_SERVER_<ID>` 环境变量覆盖。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageServerConfig {
    /// 服务器槽位 id；空字符串由语言描述符推导（主服务器取语言 id，额外服务器取 `<语言>#<序号>`）。
    pub id: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub enabled: bool,
    /// 仅当工程已激活这些 Facet kind 时才允许启动该服务器；空表示无工程门控。
    pub required_facets: Vec<String>,
}

impl LanguageServerConfig {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            id: String::new(),
            command: command.into(),
            args: Vec::new(),
            env: Vec::new(),
            enabled: true,
            required_facets: Vec::new(),
        }
    }

    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = id.into();
        self
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// 要求工程先激活指定 Facet；可多次调用追加约束。
    pub fn requiring_facet(mut self, facet: impl Into<String>) -> Self {
        let facet = facet.into();
        if !facet.trim().is_empty() && !self.required_facets.contains(&facet) {
            self.required_facets.push(facet);
        }
        self
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

/// 单层服务器覆盖（应用级或工程级设置）：未设置的字段继承低层/描述符默认值。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

impl LanguageServerOverride {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
            && self.command.is_none()
            && self.args.is_none()
            && self.env.is_empty()
    }

    /// 把本层覆盖应用到启动配置；环境变量按键合并（同键本层覆盖）。
    pub fn apply_to(&self, config: &mut LanguageServerConfig) {
        if let Some(enabled) = self.enabled {
            config.enabled = enabled;
        }
        if let Some(command) = &self.command {
            config.command = command.clone();
        }
        if let Some(args) = &self.args {
            config.args = args.clone();
        }
        for (key, value) in &self.env {
            config.env.retain(|(existing, _)| existing != key);
            config.env.push((key.clone(), value.clone()));
        }
    }
}

/// 按服务器槽位 id 索引的覆盖表（`language.servers` typed setting 的值）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerSettings {
    #[serde(default)]
    pub servers: BTreeMap<String, LanguageServerOverride>,
}

impl LanguageServerSettings {
    pub fn merged(base: &Self, overlay: &Self) -> Self {
        let mut servers = base.servers.clone();
        for (id, override_value) in &overlay.servers {
            let merged = match servers.get(id) {
                Some(existing) => merge_language_server_overrides(existing, override_value),
                None => override_value.clone(),
            };
            if merged.is_empty() {
                servers.remove(id);
            } else {
                servers.insert(id.clone(), merged);
            }
        }
        Self { servers }
    }
}

/// 合并同一服务器槽位的低层与高层覆盖。
pub fn merge_language_server_overrides(
    base: &LanguageServerOverride,
    overlay: &LanguageServerOverride,
) -> LanguageServerOverride {
    let mut env = base.env.clone();
    env.extend(overlay.env.clone());
    LanguageServerOverride {
        enabled: overlay.enabled.or(base.enabled),
        command: overlay.command.clone().or_else(|| base.command.clone()),
        args: overlay.args.clone().or_else(|| base.args.clone()),
        env,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageDescriptor {
    pub id: String,
    pub name: String,
    pub file_types: Vec<FileType>,
    /// 可扩展 FileTypeRegistry 的类型 id（可含插件自定义类型）。
    pub file_type_ids: Vec<FileTypeId>,
    /// 对应已注册语法提供者的语法 id；`None` 表示仅纯文本（无高亮/折叠/大纲）。
    pub syntax_language: Option<String>,
    /// 主语言服务器（槽位 id 默认取语言 id）。
    pub server: Option<LanguageServerConfig>,
    /// 同一语言可同时运行多个服务器（语言注入/多服务器）；槽位 id 必须显式设置或按序号推导。
    pub extra_servers: Vec<LanguageServerConfig>,
}

impl LanguageDescriptor {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        file_types: impl IntoIterator<Item = FileType>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            file_types: file_types.into_iter().collect(),
            file_type_ids: Vec::new(),
            syntax_language: None,
            server: None,
            extra_servers: Vec::new(),
        }
    }

    pub fn with_file_type_ids(
        mut self,
        file_type_ids: impl IntoIterator<Item = impl Into<FileTypeId>>,
    ) -> Self {
        self.file_type_ids = file_type_ids.into_iter().map(Into::into).collect();
        self
    }

    pub fn all_file_type_ids(&self) -> Vec<FileTypeId> {
        let mut ids: Vec<FileTypeId> = self
            .file_types
            .iter()
            .map(|file_type| FileTypeId::new(file_type.id()))
            .collect();
        for id in &self.file_type_ids {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        ids
    }

    pub(crate) fn matches_file_type_id(&self, file_type_id: &str) -> bool {
        self.file_types
            .iter()
            .any(|file_type| file_type.id() == file_type_id)
            || self
                .file_type_ids
                .iter()
                .any(|id| id.as_str() == file_type_id)
    }

    pub fn with_syntax(mut self, syntax_language: impl Into<String>) -> Self {
        self.syntax_language = Some(syntax_language.into());
        self
    }

    pub fn with_server(mut self, server: LanguageServerConfig) -> Self {
        self.server = Some(server);
        self
    }

    pub fn with_extra_server(mut self, server: LanguageServerConfig) -> Self {
        self.extra_servers.push(server);
        self
    }

    pub fn has_servers(&self) -> bool {
        self.server.is_some() || !self.extra_servers.is_empty()
    }

    /// 列出本语言的服务器槽位 `(server_id, config)`；主服务器和额外服务器都可带显式 id。
    pub fn server_configs(&self) -> Vec<(String, LanguageServerConfig)> {
        let mut out: Vec<(String, LanguageServerConfig)> = Vec::new();
        if let Some(primary) = &self.server {
            let id = primary.id.trim();
            let id = if id.is_empty() {
                self.id.clone()
            } else {
                id.to_string()
            };
            out.push((id, primary.clone()));
        }
        for (index, server) in self.extra_servers.iter().enumerate() {
            let raw = server.id.trim();
            let base_id = if raw.is_empty() {
                format!("{}#{}", self.id, index + 1)
            } else {
                raw.to_string()
            };
            let mut id = base_id.clone();
            let mut suffix = index + 1;
            while out.iter().any(|(existing, _)| existing == &id) {
                id = format!("{base_id}#{suffix}");
                suffix += 1;
            }
            out.push((id, server.clone()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_override_layers_merge_fields_and_environment() {
        let mut base = LanguageServerConfig::new("alpha-lsp")
            .arg("--default")
            .env("BASE", "1");
        let app = LanguageServerOverride {
            command: Some("app-analyzer".into()),
            args: Some(vec!["--app".into()]),
            env: BTreeMap::from([("APP".into(), "1".into()), ("BASE".into(), "2".into())]),
            enabled: None,
        };
        let project = LanguageServerOverride {
            enabled: Some(false),
            command: None,
            args: Some(vec!["--project".into()]),
            env: BTreeMap::from([("PROJECT".into(), "yes".into())]),
        };
        app.apply_to(&mut base);
        project.apply_to(&mut base);
        assert_eq!(base.command, "app-analyzer");
        assert_eq!(base.args, vec!["--project".to_string()]);
        assert!(!base.enabled);
        assert_eq!(
            base.env,
            vec![
                ("APP".to_string(), "1".to_string()),
                ("BASE".to_string(), "2".to_string()),
                ("PROJECT".to_string(), "yes".to_string()),
            ]
        );

        let merged = LanguageServerSettings::merged(
            &LanguageServerSettings {
                servers: BTreeMap::from([("rust".into(), app)]),
            },
            &LanguageServerSettings {
                servers: BTreeMap::from([("rust".into(), project)]),
            },
        );
        let rust = merged.servers.get("rust").expect("rust override");
        assert_eq!(rust.command.as_deref(), Some("app-analyzer"));
        assert_eq!(rust.args, Some(vec!["--project".to_string()]));
        assert_eq!(rust.enabled, Some(false));
        assert_eq!(rust.env.get("BASE").map(String::as_str), Some("2"));
        assert_eq!(rust.env.get("PROJECT").map(String::as_str), Some("yes"));
    }

    #[test]
    fn descriptor_lists_primary_and_extra_server_slots_with_stable_ids() {
        let descriptor = LanguageDescriptor::new("alpha", "Alpha", [FileType::new("alpha")])
            .with_server(LanguageServerConfig::new("alpha-lsp"))
            .with_extra_server(
                LanguageServerConfig::new("alpha-aux")
                    .with_id("alpha-aux")
                    .arg("--stdio"),
            )
            .with_extra_server(LanguageServerConfig::new("third"));
        let slots = descriptor.server_configs();
        assert_eq!(slots.len(), 3);
        assert_eq!(slots[0].0, "alpha");
        assert_eq!(slots[0].1.command, "alpha-lsp");
        assert_eq!(slots[1].0, "alpha-aux");
        assert_eq!(slots[1].1.command, "alpha-aux");
        assert_eq!(slots[2].0, "alpha#2");
        assert_eq!(slots[2].1.command, "third");
        assert!(descriptor.has_servers());
        assert!(!LanguageDescriptor::new("plain", "Plain", [FileType::new("plain")]).has_servers());
    }
}
