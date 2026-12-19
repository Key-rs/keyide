//! Extension Host 权限策略与反向能力代理（INF-P2.2c）。
//!
//! 清单声明的能力权限决定反向能力请求是否放行：未声明 `processSpawn`/`network`/`fileSystem`
//! 时宿主通过 `host/requestPermission` 请求能力一律收到 JSON-RPC `-32003` 权限拒绝；
//! 策略由 `ExtensionHostService::sandbox_policy` 从已登记描述符构建并安装到客户端读线程。

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::extension_host::client::ExtensionHostClient;
use crate::extension_host::manifest::RuntimePermission;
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
            "processspawn" | "process_spawn" | "process" => Some(Self::ProcessSpawn),
            "network" => Some(Self::Network),
            "filesystem" | "file_system" | "fs" => Some(Self::FileSystem),
            _ => None,
        }
    }
}

/// 单个运行时宿主的权限边界：声明集合即白名单，未声明的贡献/能力请求一律拒绝。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostSandboxPolicy {
    plugin_id: String,
    permissions: BTreeSet<RuntimePermission>,
}

impl HostSandboxPolicy {
    pub fn new(
        plugin_id: impl Into<String>,
        permissions: impl IntoIterator<Item = RuntimePermission>,
    ) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            permissions: permissions.into_iter().collect(),
        }
    }

    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }

    pub fn allows(&self, permission: RuntimePermission) -> bool {
        self.permissions.contains(&permission)
    }

    pub fn allows_capability(&self, capability: HostCapability) -> bool {
        self.allows(capability.permission())
    }

    /// 校验能力权限；未声明时返回 `-32003` 权限拒绝错误（附带插件/能力/操作说明）。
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

    /// 安装到客户端：客户端读线程收到宿主反向请求时同步按本策略裁决并回复。
    pub fn install_on(&self, client: &ExtensionHostClient) {
        let policy = self.clone();
        client.set_request_handler(move |method, params| policy.handle_request(method, params));
    }

    /// 处理宿主反向请求：`host/requestPermission` 申请 processSpawn/network/fileSystem。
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
        let operation_label = if operation.is_empty() {
            capability.name().to_string()
        } else {
            format!("{}:{operation}", capability.name())
        };
        self.require_capability(capability, &operation_label)?;
        Ok(json!({
            "granted": true,
            "plugin": self.plugin_id,
            "permission": capability.name(),
            "operation": operation,
            "resource": resource,
        }))
    }
}
