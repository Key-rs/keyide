//! Extension Host 权限策略与反向能力代理（INF-P2.2c / PLG-2）。
//!
//! `HostSandboxPolicy` 是宿主能力请求的统一裁决中心：清单权限可写旧式枚举字符串，也可带
//! 结构化 `constraints`（进程/文件系统/网络/命令/语言范围）。未声明能力或超出约束范围时
//! 返回 JSON-RPC `-32003` 权限拒绝；策略由 `ExtensionHostService::sandbox_policy` 从已登记
//! 描述符构建并安装到客户端读线程。
//!
//! 说明：当前边界是进程隔离与能力裁决（稳定性边界），不等同于 OS/Wasm 级强安全沙箱。

use std::path::Path;

use serde_json::{Value, json};

use crate::extension_host::client::ExtensionHostClient;
use crate::extension_host::manifest::{RuntimePermission, RuntimePermissionGrant};
use crate::extension_host::protocol::{
    INVALID_PARAMS, METHOD_HOST_REQUEST_PERMISSION, PERMISSION_DENIED, RpcError,
};

/// 宿主可经反向请求申请的能力权限（贡献类权限在握手校验时单独检查）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostCapability {
    ProcessSpawn,
    Network,
    FileSystem,
}

impl HostCapability {
    pub fn permission(self) -> RuntimePermission {
        match self {
            Self::ProcessSpawn => RuntimePermission::ProcessSpawn,
            Self::Network => RuntimePermission::Network,
            Self::FileSystem => RuntimePermission::FileSystem,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ProcessSpawn => "processSpawn",
            Self::Network => "network",
            Self::FileSystem => "fileSystem",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "processspawn" | "process_spawn" | "process" | "process.exec" => {
                Some(Self::ProcessSpawn)
            }
            "network" | "network.http" | "http" => Some(Self::Network),
            "filesystem" | "file_system" | "fs" => Some(Self::FileSystem),
            _ => None,
        }
    }
}

/// 单个运行时宿主的权限边界：声明集合即白名单，可选约束进一步收窄到具体程序/目录/主机。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostSandboxPolicy {
    plugin_id: String,
    grants: Vec<RuntimePermissionGrant>,
}

impl HostSandboxPolicy {
    pub fn new(
        plugin_id: impl Into<String>,
        permissions: impl IntoIterator<Item = impl Into<RuntimePermissionGrant>>,
    ) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            grants: permissions.into_iter().map(Into::into).collect(),
        }
    }

    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    pub fn grants(&self) -> &[RuntimePermissionGrant] {
        &self.grants
    }

    /// 粗粒度能力授予检查（不校验具体请求约束，供策略展示/兼容使用）。
    pub fn allows(&self, permission: RuntimePermission) -> bool {
        self.grants
            .iter()
            .any(|grant| grant.permission == permission)
    }

    pub fn allows_capability(&self, capability: HostCapability) -> bool {
        self.allows(capability.permission())
    }

    pub fn allows_command_id(&self, id: &str) -> bool {
        self.grants
            .iter()
            .filter(|grant| grant.permission == RuntimePermission::Command)
            .any(|grant| grant.allows_id(id))
    }

    pub fn allows_language_id(&self, id: &str) -> bool {
        self.grants
            .iter()
            .filter(|grant| grant.permission == RuntimePermission::Language)
            .any(|grant| grant.allows_id(id))
    }

    /// 校验能力权限种类；未声明时返回 `-32003` 权限拒绝错误（附带插件/能力/操作说明）。
    pub fn require_capability(
        &self,
        capability: HostCapability,
        operation: &str,
    ) -> Result<(), RpcError> {
        if self.allows_capability(capability) {
            return Ok(());
        }
        Err(RpcError::server_error(
            PERMISSION_DENIED,
            format!(
                "插件 {} 未声明 {} 权限，拒绝能力请求（{operation}）",
                self.plugin_id,
                capability.name()
            ),
        ))
    }

    fn matching_grant(
        &self,
        capability: HostCapability,
        params: &Value,
    ) -> Result<RuntimePermissionGrant, RpcError> {
        let operation = params
            .get("operation")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        self.require_capability(capability, operation)?;
        let grants: Vec<&RuntimePermissionGrant> = self
            .grants
            .iter()
            .filter(|grant| grant.permission == capability.permission())
            .collect();
        if grants.iter().any(|grant| grant.constraints.is_none()) {
            return Ok(grants
                .iter()
                .find(|grant| grant.constraints.is_none())
                .map(|grant| (*grant).clone())
                .expect("unconstrained grant"));
        }
        if let Some(grant) = grants
            .iter()
            .find(|grant| grant_allows_request(grant, capability, params))
        {
            return Ok((*grant).clone());
        }
        Err(RpcError::server_error(
            PERMISSION_DENIED,
            format!(
                "插件 {} 的 {} 能力请求超出权限约束（{operation}）",
                self.plugin_id,
                capability.name()
            ),
        ))
    }

    /// 安装到客户端：客户端读线程收到宿主反向请求时同步按本策略裁决并回复。
    pub fn install_on(&self, client: &ExtensionHostClient) {
        let policy = self.clone();
        client.set_request_handler(move |method, params| policy.handle_request(method, params));
    }

    /// 处理宿主反向请求：`host/requestPermission` 申请 processSpawn/network/fileSystem 能力。
    pub fn handle_request(&self, method: &str, params: &Value) -> Result<Value, RpcError> {
        if method != METHOD_HOST_REQUEST_PERMISSION {
            return Err(RpcError::method_not_found(method));
        }
        let permission_name = params
            .get("permission")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| RpcError::new(INVALID_PARAMS, "缺少非空的 permission 字段"))?;
        let capability = HostCapability::parse(permission_name).ok_or_else(|| {
            RpcError::new(INVALID_PARAMS, format!("未知能力权限: {permission_name}"))
        })?;
        let operation = params
            .get("operation")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let resource = params
            .get("resource")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let grant = self.matching_grant(capability, params)?;
        Ok(json!({
            "granted": true,
            "plugin": self.plugin_id,
            "permission": capability.name(),
            "operation": operation,
            "resource": resource,
            "constrained": grant.constraints.is_some(),
        }))
    }
}

fn grant_allows_request(
    grant: &RuntimePermissionGrant,
    capability: HostCapability,
    params: &Value,
) -> bool {
    let Some(constraints) = &grant.constraints else {
        return true;
    };
    match capability {
        HostCapability::ProcessSpawn => {
            let program = params
                .get("program")
                .and_then(Value::as_str)
                .or_else(|| params.get("resource").and_then(Value::as_str))
                .unwrap_or("")
                .trim();
            let allowed_program = constraints.program.as_deref().unwrap_or("").trim();
            if allowed_program.is_empty() || program != allowed_program {
                return false;
            }
            if let Some(allowed_args) = &constraints.args {
                let requested_args: Vec<String> = params
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if &requested_args != allowed_args {
                    return false;
                }
            }
            true
        }
        HostCapability::FileSystem => {
            let resource = params
                .get("resource")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if resource.is_empty() {
                return false;
            }
            let roots = constraints.roots.as_deref().unwrap_or(&[]);
            if !roots.iter().any(|root| path_within_root(resource, root)) {
                return false;
            }
            let operation = params
                .get("operation")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let wants_write = matches!(
                operation.as_str(),
                "write" | "create" | "delete" | "remove" | "append" | "rename" | "mkdir"
            );
            let wants_read = operation.is_empty()
                || matches!(
                    operation.as_str(),
                    "read" | "open" | "stat" | "list" | "exists" | "metadata"
                );
            if wants_write {
                constraints.write == Some(true)
            } else if wants_read {
                constraints.read == Some(true)
            } else {
                false
            }
        }
        HostCapability::Network => {
            let host = request_host(params);
            let Some(host) = host else {
                return false;
            };
            constraints
                .hosts
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .any(|pattern| host_matches(pattern, &host))
        }
    }
}

fn path_within_root(resource: &str, root: &str) -> bool {
    let normalize = |text: &str| {
        let normalized = text.trim().replace('\\', "/");
        let mut normalized = normalized.trim_end_matches('/').to_string();
        if normalized.is_empty() {
            normalized.push('/');
        }
        if cfg!(windows) {
            normalized.to_ascii_lowercase()
        } else {
            normalized
        }
    };
    let resource = normalize(resource);
    let root = normalize(root);
    if root.is_empty() {
        return false;
    }
    if resource == root {
        return true;
    }
    let prefix = format!("{root}/");
    resource.starts_with(&prefix) || Path::new(&resource).starts_with(Path::new(&root))
}

fn request_host(params: &Value) -> Option<String> {
    if let Some(host) = params
        .get("host")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|host| !host.is_empty())
    {
        return Some(host.to_ascii_lowercase());
    }
    let resource = params
        .get("resource")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|resource| !resource.is_empty())?;
    let after_scheme = resource
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(resource);
    let authority = after_scheme.split('/').next().unwrap_or(after_scheme);
    let host = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host).trim();
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn host_matches(pattern: &str, host: &str) -> bool {
    let pattern = pattern.trim().to_ascii_lowercase();
    let host = host.trim().to_ascii_lowercase();
    if pattern.is_empty() {
        return false;
    }
    if let Some(suffix) = pattern.strip_prefix("*.") {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    pattern == host
}
