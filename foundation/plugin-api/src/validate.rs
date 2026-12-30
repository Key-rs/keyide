//! 清单字段校验与宿主兼容性协商。所有问题以稳定的 JSON 路径返回，便于 CLI/IDE 定位。

use std::collections::BTreeSet;

use crate::error::{
    CompatibilityError, ContractViolation, HOST_CONTRACT, HostContract, ManifestError,
};
use crate::manifest::{
    PluginActivation, PluginContributions, PluginDependency, PluginManifest, PluginRuntime,
    PluginSettingContribution, SettingKind,
};
use crate::permission::{PermissionConstraints, PermissionName, PluginPermission};

const MAX_ID_LEN: usize = 128;
const MAX_NAME_LEN: usize = 128;
const MAX_TEXT_LEN: usize = 4096;

/// 校验清单是否满足 v1 契约；不检查宿主 API 版本（由 [`check_compatibility`] 负责）。
pub fn validate_manifest(manifest: &PluginManifest) -> Vec<ContractViolation> {
    let mut out = Vec::new();
    validate_metadata(manifest, &mut out);
    validate_runtime(manifest, &mut out);
    validate_permissions(manifest, &mut out);
    validate_dependencies(manifest, &mut out);
    validate_activation(manifest, &mut out);
    validate_contributions(manifest, &mut out);
    out
}

/// 检查清单声明的格式版本和 API 主版本是否被指定宿主支持。
pub fn check_compatibility(
    manifest: &PluginManifest,
    host: HostContract,
) -> Result<(), CompatibilityError> {
    if manifest.manifest_version != host.manifest_version {
        return Err(CompatibilityError::ManifestVersion {
            declared: manifest.manifest_version,
            supported: host.manifest_version,
        });
    }
    if !host.api_versions.contains(&manifest.api_version) {
        return Err(CompatibilityError::ApiVersion {
            declared: manifest.api_version,
            supported: host.api_versions,
        });
    }
    Ok(())
}

/// 解析并按当前宿主契约校验清单。
pub fn parse_manifest(text: &str) -> Result<PluginManifest, ManifestError> {
    parse_manifest_for_host(text, HOST_CONTRACT)
}

/// 解析并按指定宿主契约校验清单（供编辑器/未来宿主版本测试使用）。
pub fn parse_manifest_for_host(
    text: &str,
    host: HostContract,
) -> Result<PluginManifest, ManifestError> {
    let manifest: PluginManifest =
        serde_json::from_str(text).map_err(|error| ManifestError::Json(error.to_string()))?;
    let violations = validate_manifest(&manifest);
    if !violations.is_empty() {
        return Err(ManifestError::Invalid(violations));
    }
    check_compatibility(&manifest, host)?;
    Ok(manifest)
}

fn push(out: &mut Vec<ContractViolation>, field: &str, message: impl Into<String>) {
    out.push(ContractViolation::new(field, message));
}

fn validate_metadata(manifest: &PluginManifest, out: &mut Vec<ContractViolation>) {
    validate_plugin_id("id", &manifest.id, out);
    validate_text("name", &manifest.name, MAX_NAME_LEN, out);
    validate_text("publisher", &manifest.publisher, MAX_NAME_LEN, out);
    if let Some(license) = &manifest.license
        && license.trim().is_empty()
    {
        push(out, "license", "license 如声明则不能为空");
    }
    if manifest.description.chars().count() > MAX_TEXT_LEN {
        push(
            out,
            "description",
            format!("description 长度不能超过 {MAX_TEXT_LEN} 字符"),
        );
    }
}

fn validate_text(field: &str, value: &str, max: usize, out: &mut Vec<ContractViolation>) {
    if value.trim().is_empty() {
        push(out, field, "不能为空");
    } else if value.chars().count() > max {
        push(out, field, format!("长度不能超过 {max} 字符"));
    }
}

fn validate_plugin_id(field: &str, id: &str, out: &mut Vec<ContractViolation>) {
    if id.is_empty() || id.len() > MAX_ID_LEN {
        push(
            out,
            field,
            format!("必须非空且长度不超过 {MAX_ID_LEN} 字符"),
        );
        return;
    }
    let segments: Vec<&str> = id.split('.').collect();
    if segments.len() < 2 {
        push(
            out,
            field,
            "必须使用反向域名格式，至少包含两段（例如 com.example.todo）",
        );
        return;
    }
    for segment in segments {
        let bytes = segment.as_bytes();
        if bytes.is_empty()
            || !bytes[0].is_ascii_lowercase() && !bytes[0].is_ascii_digit()
            || !bytes.iter().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
            })
        {
            push(
                out,
                field,
                format!("段 `{segment}` 只能由小写字母、数字、`_`、`-` 组成且以字母或数字开头"),
            );
            return;
        }
    }
}

fn validate_contribution_id(field: &str, id: &str, out: &mut Vec<ContractViolation>) {
    if id.is_empty() || id.len() > MAX_ID_LEN {
        push(
            out,
            field,
            format!("必须非空且长度不超过 {MAX_ID_LEN} 字符"),
        );
        return;
    }
    let bytes = id.as_bytes();
    if !(bytes[0].is_ascii_alphanumeric())
        || !bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        push(
            out,
            field,
            "只能由 ASCII 字母、数字、`.`、`_`、`-` 组成且以字母或数字开头",
        );
    }
}

/// 清单内的相对路径：拒绝绝对路径、盘符、`..` 和空路径段。
fn validate_relative_path(field: &str, path: &str, out: &mut Vec<ContractViolation>) {
    if path.trim().is_empty() {
        push(out, field, "路径不能为空");
        return;
    }
    if path.contains('\0') {
        push(out, field, "路径不能包含 NUL");
        return;
    }
    if path.starts_with('/') || path.starts_with('\\') || path.contains(':') {
        push(
            out,
            field,
            "必须是插件包内相对路径，不能是绝对路径或盘符路径",
        );
        return;
    }
    for segment in path.split(['/', '\\']) {
        if segment.is_empty() || segment == ".." {
            push(out, field, "路径不能包含空段或 `..`");
            return;
        }
    }
}

/// 可执行程序：PATH 中的裸命令名，或包内显式 `./` 相对路径。
fn validate_executable(field: &str, program: &str, out: &mut Vec<ContractViolation>) {
    if program.trim().is_empty() {
        push(out, field, "程序名不能为空");
        return;
    }
    if program.starts_with('/')
        || program.starts_with('\\')
        || program.contains(':')
        || program.contains('\0')
    {
        push(out, field, "必须是 PATH 命令名或 `./` 开头的包内相对路径");
        return;
    }
    if program.contains(['/', '\\']) {
        let rest = program
            .strip_prefix("./")
            .or_else(|| program.strip_prefix(".\\"));
        if rest.is_none() {
            push(out, field, "带目录的程序必须写成 `./相对路径`");
            return;
        }
        let rest = rest.unwrap_or_default();
        if rest.is_empty()
            || rest
                .split(['/', '\\'])
                .any(|part| part.is_empty() || part == "..")
        {
            push(out, field, "包内程序路径不能为空且不能包含 `..`");
        }
    }
}

fn is_relative_executable(program: &str) -> bool {
    (program.starts_with("./") || program.starts_with(".\\")) && program.len() > 2
}

fn validate_runtime(manifest: &PluginManifest, out: &mut Vec<ContractViolation>) {
    match &manifest.runtime {
        PluginRuntime::Declarative => {}
        PluginRuntime::Wasm { component } => {
            validate_relative_path("runtime.component", component, out);
        }
        PluginRuntime::TrustedProcess {
            program,
            args,
            env,
            working_directory,
        } => {
            validate_native_process(manifest, program, args, env, working_directory, false, out);
        }
        PluginRuntime::SandboxedProcess {
            program,
            args,
            env,
            working_directory,
        } => {
            validate_native_process(manifest, program, args, env, working_directory, true, out);
            for (index, permission) in manifest.permissions.iter().enumerate() {
                if permission.name == PermissionName::Filesystem
                    && permission
                        .constraints
                        .as_ref()
                        .is_some_and(|constraints| constraints.write == Some(true))
                {
                    push(
                        out,
                        &format!("permissions[{index}]"),
                        "sandboxed_process 仅支持只读 filesystem 权限（write 必须为 false 或省略）",
                    );
                }
            }
        }
    }
}

fn validate_native_process(
    manifest: &PluginManifest,
    program: &str,
    args: &[String],
    env: &std::collections::BTreeMap<String, String>,
    working_directory: &Option<String>,
    require_relative_inside_package: bool,
    out: &mut Vec<ContractViolation>,
) {
    let runtime_name = if require_relative_inside_package {
        "sandboxed_process"
    } else {
        "trusted_process"
    };
    validate_executable("runtime.program", program, out);
    if require_relative_inside_package && !is_relative_executable(program) {
        push(
            out,
            "runtime.program",
            "sandboxed_process 的 program 必须是包内 `./` 相对路径",
        );
    }
    if validate_process_permission(manifest, program, args).is_err() {
        push(
            out,
            "runtime",
            format!("{runtime_name} `{program}` 需要声明匹配 program/args 的 process 权限"),
        );
    }
    if let Some(directory) = working_directory {
        validate_relative_path("runtime.workingDirectory", directory, out);
    }
    if args.iter().any(|arg| arg.contains('\0')) {
        push(out, "runtime.args", "参数不能包含 NUL");
    }
    for key in env.keys() {
        if key.is_empty() || key.contains('=') || key.contains('\0') {
            push(
                out,
                "runtime.env",
                "环境变量名不能为空且不能包含 `=` 或 NUL",
            );
            break;
        }
        if require_relative_inside_package
            && matches!(
                key.as_str(),
                crate::native_broker::REQUEST_HANDLE_ENV
                    | crate::native_broker::RESPONSE_HANDLE_ENV
            )
        {
            push(
                out,
                "runtime.env",
                format!("环境变量 `{key}` 由宿主能力代理保留，不能在清单中覆盖"),
            );
            break;
        }
    }
}

fn validate_permissions(manifest: &PluginManifest, out: &mut Vec<ContractViolation>) {
    for (index, permission) in manifest.permissions.iter().enumerate() {
        let field = format!("permissions[{index}]");
        validate_permission(&field, permission, out);
    }
}

fn validate_permission(
    field: &str,
    permission: &PluginPermission,
    out: &mut Vec<ContractViolation>,
) {
    let name = permission.name.as_str();
    match (&permission.name, &permission.constraints) {
        (PermissionName::Commands | PermissionName::Language, None) => {}
        (PermissionName::Settings | PermissionName::DebugAdapter, None) => {}
        (PermissionName::Settings | PermissionName::DebugAdapter, Some(_)) => {
            push(out, field, format!("权限 `{name}` 不支持 constraints"));
        }
        (PermissionName::Filesystem, None)
        | (PermissionName::Network, None)
        | (PermissionName::Process, None)
        | (PermissionName::Secrets, None) => {
            push(
                out,
                field,
                format!("权限 `{name}` 必须提供结构化 constraints，不能使用无约束形式"),
            );
        }
        (PermissionName::Commands | PermissionName::Language, Some(constraints)) => {
            check_only(field, constraints, &["ids"], out);
            if constraints.ids.is_none() {
                push(
                    out,
                    field,
                    format!("权限 `{name}` 的 constraints 需要非空 ids"),
                );
            }
            validate_id_list(field, constraints.ids.as_deref().unwrap_or(&[]), out);
        }
        (PermissionName::Filesystem, Some(constraints)) => {
            check_only(field, constraints, &["roots", "read", "write"], out);
            let roots = constraints.roots.as_deref().unwrap_or(&[]);
            if roots.is_empty() {
                push(out, field, "filesystem constraints 需要非空 roots");
            }
            for root in roots {
                validate_workspace_root(field, root, out);
            }
            if constraints.read != Some(true) && constraints.write != Some(true) {
                push(
                    out,
                    field,
                    "filesystem constraints 至少需要 read 或 write 为 true",
                );
            }
        }
        (PermissionName::Network, Some(constraints)) => {
            check_only(field, constraints, &["hosts"], out);
            let hosts = constraints.hosts.as_deref().unwrap_or(&[]);
            if hosts.is_empty() {
                push(out, field, "network constraints 需要非空 hosts");
            }
            for host in hosts {
                validate_host_pattern(field, host, out);
            }
        }
        (PermissionName::Secrets, Some(constraints)) => {
            check_only(field, constraints, &["keys"], out);
            let keys = constraints.keys.as_deref().unwrap_or(&[]);
            if keys.is_empty() {
                push(out, field, "secrets constraints 需要非空 keys");
            }
            let mut seen = BTreeSet::new();
            for key in keys {
                if key.is_empty() || key.len() > 128 {
                    push(out, field, "secret key 必须非空且长度不超过 128");
                } else if !key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
                {
                    push(
                        out,
                        field,
                        format!("secret key `{key}` 只能由字母、数字、`.`、`_`、`-` 组成"),
                    );
                }
                if !seen.insert(key.as_str()) {
                    push(out, field, format!("secret key `{key}` 重复"));
                }
            }
        }
        (PermissionName::Process, Some(constraints)) => {
            check_only(field, constraints, &["program", "args"], out);
            match constraints.program.as_deref() {
                Some(program) => validate_executable(field, program, out),
                None => push(out, field, "process constraints 需要 program"),
            }
            if let Some(args) = &constraints.args
                && args.iter().any(|arg| arg.trim().is_empty())
            {
                push(out, field, "process constraints 的 args 不能包含空参数");
            }
        }
    }
}

fn check_only(
    field: &str,
    constraints: &PermissionConstraints,
    allowed: &[&str],
    out: &mut Vec<ContractViolation>,
) {
    let present = [
        ("ids", constraints.ids.is_some()),
        ("roots", constraints.roots.is_some()),
        ("read", constraints.read.is_some()),
        ("write", constraints.write.is_some()),
        ("hosts", constraints.hosts.is_some()),
        ("keys", constraints.keys.is_some()),
        ("program", constraints.program.is_some()),
        ("args", constraints.args.is_some()),
    ];
    for (name, is_set) in present {
        if is_set && !allowed.contains(&name) {
            push(out, field, format!("当前权限不支持约束字段 `{name}`"));
            return;
        }
    }
}

fn validate_id_list(field: &str, ids: &[String], out: &mut Vec<ContractViolation>) {
    if ids.is_empty() {
        push(out, field, "ids 不能为空");
        return;
    }
    let mut seen = BTreeSet::new();
    for id in ids {
        if id.trim().is_empty() {
            push(out, field, "ids 不能包含空字符串");
            return;
        }
        if !seen.insert(id.as_str()) {
            push(out, field, format!("依权限 ids 重复: {id}"));
            return;
        }
    }
}

fn validate_workspace_root(field: &str, root: &str, out: &mut Vec<ContractViolation>) {
    if root == "workspace" {
        return;
    }
    let Some(relative) = root.strip_prefix("workspace:") else {
        push(
            out,
            field,
            format!("filesystem root `{root}` 必须是 `workspace` 或 `workspace:<相对路径>`"),
        );
        return;
    };
    if relative.is_empty()
        || relative.starts_with('/')
        || relative.starts_with('\\')
        || relative.contains(':')
        || relative
            .split(['/', '\\'])
            .any(|part| part.is_empty() || part == "..")
    {
        push(
            out,
            field,
            format!("filesystem root `{root}` 不是安全的相对路径"),
        );
    }
}

fn validate_host_pattern(field: &str, host: &str, out: &mut Vec<ContractViolation>) {
    let host = host.trim();
    if host.is_empty() || host.contains(['/', ':', ' ']) {
        push(out, field, format!("network host `{host}` 无效"));
        return;
    }
    let hostname = host.strip_prefix("*.").unwrap_or(host);
    if hostname.is_empty() || hostname.contains('*') || hostname.len() > 253 {
        push(out, field, format!("network host `{host}` 无效"));
        return;
    }
    for label in hostname.split('.') {
        if label.is_empty()
            || label.len() > 63
            || !label
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            || !label
                .as_bytes()
                .last()
                .is_some_and(u8::is_ascii_alphanumeric)
            || !label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            push(out, field, format!("network host `{host}` 无效"));
            return;
        }
    }
}

fn validate_dependencies(manifest: &PluginManifest, out: &mut Vec<ContractViolation>) {
    let mut seen = BTreeSet::new();
    for (index, dependency) in manifest.dependencies.iter().enumerate() {
        let field = format!("dependencies[{index}]");
        validate_dependency(&field, dependency, &manifest.id, &mut seen, out);
    }
}

fn validate_dependency(
    field: &str,
    dependency: &PluginDependency,
    plugin_id: &str,
    seen: &mut BTreeSet<String>,
    out: &mut Vec<ContractViolation>,
) {
    validate_plugin_id(&format!("{field}.id"), &dependency.id, out);
    if dependency.id == plugin_id {
        push(out, field, "插件不能依赖自身");
    }
    if !seen.insert(dependency.id.clone()) {
        push(out, field, format!("依赖 id 重复: {}", dependency.id));
    }
    if let (Some(min), Some(max)) = (&dependency.min_version, &dependency.max_version)
        && min > max
    {
        push(out, field, format!("版本区间下界 {min} 高于上界 {max}"));
    }
}

fn validate_activation(manifest: &PluginManifest, out: &mut Vec<ContractViolation>) {
    let code = !matches!(manifest.runtime, PluginRuntime::Declarative);
    if !code && !manifest.activation.is_empty() {
        push(
            out,
            "activation",
            "声明式插件不包含代码，不能声明 activation",
        );
    }
    if code && manifest.activation.is_empty() {
        push(
            out,
            "activation",
            "代码插件必须显式声明至少一条激活规则（例如 onStartup）",
        );
    }
    let mut seen = BTreeSet::new();
    for (index, rule) in manifest.activation.iter().enumerate() {
        let spec = rule.spec();
        if !seen.insert(spec.clone()) {
            push(
                out,
                &format!("activation[{index}]"),
                format!("激活规则重复: {spec}"),
            );
        }
        match rule {
            PluginActivation::Startup => {}
            PluginActivation::Command(id)
            | PluginActivation::Language(id)
            | PluginActivation::WorkspaceContains(id) => {
                if id.trim().is_empty() {
                    push(out, &format!("activation[{index}]"), "激活规则参数不能为空");
                }
            }
        }
    }
}

fn validate_contributions(manifest: &PluginManifest, out: &mut Vec<ContractViolation>) {
    let contributions = &manifest.contributes;
    if matches!(manifest.runtime, PluginRuntime::Declarative) && contributions.is_empty() {
        push(out, "contributes", "声明式插件必须至少提供一条静态贡献");
    }
    validate_commands(manifest, contributions, out);
    validate_settings(manifest, contributions, out);
    validate_languages(manifest, contributions, out);
    validate_file_types(manifest, contributions, out);
    validate_debug_adapters(manifest, contributions, out);
}

fn permission_grants(
    manifest: &PluginManifest,
    name: PermissionName,
) -> impl Iterator<Item = &PluginPermission> {
    manifest
        .permissions
        .iter()
        .filter(move |permission| permission.name == name)
}

fn permission_allows_id(manifest: &PluginManifest, name: PermissionName, id: &str) -> bool {
    permission_grants(manifest, name).any(|permission| permission.allows_id(id))
}

fn require_permission(
    manifest: &PluginManifest,
    out: &mut Vec<ContractViolation>,
    contribution_field: &str,
    name: PermissionName,
    id: Option<&str>,
) {
    let has_any = permission_grants(manifest, name).next().is_some();
    if !has_any {
        push(
            out,
            contribution_field,
            format!("声明该贡献需要 `{name}` 权限"),
        );
        return;
    }
    if let Some(id) = id
        && !permission_allows_id(manifest, name, id)
    {
        push(
            out,
            contribution_field,
            format!("贡献 `{id}` 不在 `{name}` 权限允许的 ids 范围内"),
        );
    }
}

fn validate_commands(
    manifest: &PluginManifest,
    contributions: &PluginContributions,
    out: &mut Vec<ContractViolation>,
) {
    let mut seen = BTreeSet::new();
    for (index, command) in contributions.commands.iter().enumerate() {
        let field = format!("contributes.commands[{index}]");
        validate_contribution_id(&format!("{field}.id"), &command.id, out);
        validate_text(&format!("{field}.title"), &command.title, MAX_TEXT_LEN, out);
        if !seen.insert(command.id.clone()) {
            push(out, &field, format!("命令 id 重复: {}", command.id));
        }
        require_permission(
            manifest,
            out,
            &field,
            PermissionName::Commands,
            Some(&command.id),
        );
    }
}

fn validate_settings(
    manifest: &PluginManifest,
    contributions: &PluginContributions,
    out: &mut Vec<ContractViolation>,
) {
    let mut seen = BTreeSet::new();
    for (index, setting) in contributions.settings.iter().enumerate() {
        let field = format!("contributes.settings[{index}]");
        validate_contribution_id(&format!("{field}.key"), &setting.key, out);
        validate_text(&format!("{field}.title"), &setting.title, MAX_TEXT_LEN, out);
        if let SettingKind::Choice { values } = &setting.kind {
            if values.is_empty() {
                push(out, &field, "choice 类型的值列表不能为空");
            }
            let mut choices = BTreeSet::new();
            for value in values {
                if value.trim().is_empty() {
                    push(out, &field, "choice 选项不能为空");
                } else if !choices.insert(value.as_str()) {
                    push(out, &field, format!("choice 选项重复: {value}"));
                }
            }
        }
        validate_setting_default(&field, setting, out);
        if !seen.insert(setting.key.clone()) {
            push(out, &field, format!("设置 key 重复: {}", setting.key));
        }
        require_permission(manifest, out, &field, PermissionName::Settings, None);
    }
}

fn validate_setting_default(
    field: &str,
    setting: &PluginSettingContribution,
    out: &mut Vec<ContractViolation>,
) {
    let value = setting.effective_default();
    if let Err(message) = setting.kind.validates(&value) {
        push(
            out,
            &format!("{field}.default"),
            format!("默认值无效: {message}"),
        );
    }
}

fn validate_languages(
    manifest: &PluginManifest,
    contributions: &PluginContributions,
    out: &mut Vec<ContractViolation>,
) {
    let mut seen = BTreeSet::new();
    for (index, language) in contributions.languages.iter().enumerate() {
        let field = format!("contributes.languages[{index}]");
        validate_contribution_id(&format!("{field}.id"), &language.id, out);
        validate_text(&format!("{field}.name"), &language.name, MAX_TEXT_LEN, out);
        if !seen.insert(language.id.clone()) {
            push(out, &field, format!("语言 id 重复: {}", language.id));
        }
        for extension in &language.extensions {
            validate_extension(&format!("{field}.extensions"), extension, out);
        }
        if let Some(server) = &language.server {
            validate_executable(&format!("{field}.server.command"), &server.command, out);
            if let Err(message) =
                validate_process_permission(manifest, &server.command, &server.args)
            {
                push(out, &format!("{field}.server"), message);
            }
        }
        require_permission(
            manifest,
            out,
            &field,
            PermissionName::Language,
            Some(&language.id),
        );
    }
}

fn validate_file_types(
    manifest: &PluginManifest,
    contributions: &PluginContributions,
    out: &mut Vec<ContractViolation>,
) {
    let mut seen = BTreeSet::new();
    for (index, file_type) in contributions.file_types.iter().enumerate() {
        let field = format!("contributes.fileTypes[{index}]");
        validate_contribution_id(&format!("{field}.id"), &file_type.id, out);
        validate_text(&format!("{field}.name"), &file_type.name, MAX_TEXT_LEN, out);
        if !seen.insert(file_type.id.clone()) {
            push(out, &field, format!("文件类型 id 重复: {}", file_type.id));
        }
        for extension in &file_type.extensions {
            validate_extension(&format!("{field}.extensions"), extension, out);
        }
        if file_type.extensions.is_empty()
            && file_type.file_names.is_empty()
            && file_type.patterns.is_empty()
        {
            push(
                out,
                &field,
                "文件类型至少需要 extensions、fileNames 或 patterns 之一",
            );
        }
        require_permission(manifest, out, &field, PermissionName::Language, None);
    }
}

fn validate_debug_adapters(
    manifest: &PluginManifest,
    contributions: &PluginContributions,
    out: &mut Vec<ContractViolation>,
) {
    let mut seen = BTreeSet::new();
    for (index, adapter) in contributions.debug_adapters.iter().enumerate() {
        let field = format!("contributes.debugAdapters[{index}]");
        validate_contribution_id(&format!("{field}.id"), &adapter.id, out);
        validate_text(
            &format!("{field}.displayName"),
            &adapter.display_name,
            MAX_TEXT_LEN,
            out,
        );
        validate_executable(&format!("{field}.command"), &adapter.command, out);
        if !seen.insert(adapter.id.clone()) {
            push(out, &field, format!("调试适配器 id 重复: {}", adapter.id));
        }
        if let Err(message) = validate_process_permission(manifest, &adapter.command, &adapter.args)
        {
            push(out, &field, message);
        }
        require_permission(manifest, out, &field, PermissionName::DebugAdapter, None);
    }
}

fn validate_process_permission(
    manifest: &PluginManifest,
    command: &str,
    args: &[String],
) -> Result<(), String> {
    let mut has_process = false;
    for permission in permission_grants(manifest, PermissionName::Process) {
        has_process = true;
        let Some(constraints) = &permission.constraints else {
            continue;
        };
        if constraints.program.as_deref() == Some(command)
            && constraints
                .args
                .as_deref()
                .is_none_or(|allowed| allowed == args)
        {
            return Ok(());
        }
    }
    if has_process {
        Err(format!(
            "宿主启动 `{command}` 需要一条匹配 program/args 的 process 权限声明"
        ))
    } else {
        Err(format!("宿主启动 `{command}` 需要声明 process 权限"))
    }
}

fn validate_extension(field: &str, extension: &str, out: &mut Vec<ContractViolation>) {
    let extension = extension.trim();
    if extension.is_empty()
        || extension.starts_with('.')
        || extension.contains(['/', '\\', '.', ' ', '\t'])
        || !extension
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'+'))
    {
        push(
            out,
            field,
            format!("扩展名 `{extension}` 必须是不带点号的 ASCII 标识"),
        );
    }
}
