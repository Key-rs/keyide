//! 语言服务运行时（产品侧 GPUI Entity）：按服务器槽位懒启动 LSP、
//! 应用分层配置覆盖、维护健康/日志/重启退避、多根与多服务器组合，
//! 接入工程 Readiness，并把诊断事件写回编辑器标签。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, Entity, Task};
use keyide_platform::application::Project;
use keyide_platform::language::{
    Diagnostic as PlatformDiagnostic, LanguageDescriptor, LanguageEvent, LanguageEventStream,
    LanguageServerConfig, LanguageService, LanguageState, LspServer, RestartPolicy,
    WorkspaceFolder, merge_language_services,
};
use keyide_platform::project_model::WorkspaceModel;
use keyide_platform::readiness::{ReadinessGuard, ReadinessKind};

use crate::editor_session::EditorSession;

const MAX_HEALTH_LOGS: usize = 160;

/// 单个语言服务器槽位的健康快照（设置页/测试/日志诊断消费）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageServerHealth {
    pub server_id: String,
    pub language_id: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub enabled: bool,
    pub state: LanguageState,
    pub failures: u32,
    pub retries: u32,
    pub next_retry_ms: Option<u64>,
    pub last_error: Option<String>,
    pub logs: Vec<String>,
}

impl LanguageServerHealth {
    fn new(server_id: &str, language_id: &str, config: &LanguageServerConfig) -> Self {
        Self {
            server_id: server_id.to_string(),
            language_id: language_id.to_string(),
            command: config.command.clone(),
            args: config.args.clone(),
            env: config.env.clone(),
            enabled: config.enabled,
            state: LanguageState::Stopped,
            failures: 0,
            retries: 0,
            next_retry_ms: None,
            last_error: None,
            logs: Vec::new(),
        }
    }

    /// 设置页状态文案。
    pub fn state_label(&self) -> String {
        if !self.enabled {
            return "已禁用".to_string();
        }
        if matches!(self.state, LanguageState::Failed(_))
            && let Some(ms) = self.next_retry_ms
        {
            return format!("失败退避中（{ms} ms 后重试）");
        }
        match &self.state {
            LanguageState::Starting => "启动中".to_string(),
            LanguageState::Running => "运行中".to_string(),
            LanguageState::Failed(reason) => format!("失败：{reason}"),
            LanguageState::Stopped => "已停止".to_string(),
        }
    }
}

struct ServerSlot {
    _server: Option<LspServer>,
    service: Arc<dyn LanguageService>,
    _event_task: Option<Task<()>>,
    _workspace_symbol_task: Option<Task<()>>,
    _pull_diagnostics_task: Option<Task<()>>,
    language_id: String,
    state: LanguageState,
    /// 启动/初始化期间持有工程级 `Indexing`；进入 Running/Failed/Stopped 或槽位销毁时释放。
    readiness: Option<ReadinessGuard>,
    /// 本服务器最近一次发布的诊断（多服务器按语言聚合后写回编辑器）。
    diagnostics: HashMap<PathBuf, Vec<PlatformDiagnostic>>,
}

pub struct LanguageRuntime {
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    editor: Entity<EditorSession>,
    root: Option<PathBuf>,
    lsp_enabled: bool,
    compile_commands_dir: Option<PathBuf>,
    workspace_folders: Vec<WorkspaceFolder>,
    /// server_id → 运行中的 LSP 槽位（多语言/多服务器并发）。
    servers: HashMap<String, ServerSlot>,
    /// server_id → 健康快照与日志环。
    health: HashMap<String, LanguageServerHealth>,
    /// language_id → 最近一次注册的描述符（重启/退避重试/设置热重载使用）。
    descriptors: HashMap<String, LanguageDescriptor>,
    /// server_id → 最近一次解析出的启动配置（设置热重载时比较变更）。
    resolved_configs: HashMap<String, LanguageServerConfig>,
    /// language_id 首次启动失败已上报（避免每次打开文件重复 toast）。
    reported_failures: HashSet<String>,
    /// server_id → 待触发的退避重试任务。
    retry_tasks: HashMap<String, Task<()>>,
    /// server_id → 退避代际（重启/切工程后丢弃迟到重试）。
    retry_generations: HashMap<String, u64>,
    restart_policy: RestartPolicy,
    workspace_symbol_generation: u64,
    _model_task: Option<Task<()>>,
}

impl LanguageRuntime {
    #[cfg(test)]
    pub fn new(editor: Entity<EditorSession>, lsp_enabled: bool, cx: &mut Context<Self>) -> Self {
        let handle = crate::workspace_runtime::current_handle(cx);
        Self::new_with_handle(handle, editor, lsp_enabled, cx)
    }

    pub fn new_with_handle(
        handle: Option<crate::workspace_runtime::WorkspaceHandle>,
        editor: Entity<EditorSession>,
        lsp_enabled: bool,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            handle,
            editor,
            root: None,
            lsp_enabled,
            compile_commands_dir: None,
            workspace_folders: Vec::new(),
            servers: HashMap::new(),
            health: HashMap::new(),
            descriptors: HashMap::new(),
            resolved_configs: HashMap::new(),
            reported_failures: HashSet::new(),
            retry_tasks: HashMap::new(),
            retry_generations: HashMap::new(),
            restart_policy: RestartPolicy::default(),
            workspace_symbol_generation: 0,
            _model_task: None,
        }
    }

    fn project(&self, cx: &gpui_kit::App) -> Option<Project> {
        self.handle
            .as_ref()
            .map(crate::workspace_runtime::WorkspaceHandle::project)
            .or_else(|| crate::kernel::project(cx).cloned())
    }

    /// 当前工程根（用于诊断/测试）。
    #[allow(dead_code)]
    pub fn root(&self) -> Option<&std::path::Path> {
        self.root.as_deref()
    }

    /// 当前多根工作区文件夹（设置/测试诊断查询入口）。
    #[allow(dead_code)]
    pub fn workspace_folders(&self) -> &[WorkspaceFolder] {
        &self.workspace_folders
    }

    #[cfg(test)]
    pub fn set_restart_policy(&mut self, policy: RestartPolicy) {
        self.restart_policy = policy;
    }

    #[cfg(test)]
    pub(crate) fn set_lsp_enabled_for_test(&mut self, enabled: bool) {
        self.lsp_enabled = enabled;
    }

    /// 切换工程根：关停旧服务器并清空健康/失败/重试状态。
    pub fn set_root(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        self._model_task = None;
        if self.root == root {
            return;
        }
        self.root = root;
        self.workspace_folders = self.root.iter().map(WorkspaceFolder::new).collect();
        self.compile_commands_dir = None;
        self.workspace_symbol_generation = self.workspace_symbol_generation.wrapping_add(1);
        self.servers.clear();
        self.health.clear();
        self.descriptors.clear();
        self.resolved_configs.clear();
        self.reported_failures.clear();
        self.retry_tasks.clear();
        self.retry_generations.clear();
        cx.notify();
    }

    /// 绑定工程：设置根与多根 workspace folders、从 WorkspaceModel 恢复编译数据库，
    /// 并订阅模型事件同步后续编辑。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.set_root(root, cx);
        let workspace = project.model().workspace();
        let folders = workspace_folders_for(self.root.as_deref(), &workspace);
        self.set_workspace_folders(folders, cx);
        let database_dir = workspace
            .artifact(crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID)
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        self.set_compile_commands_dir(database_dir, cx);
        let mut events = project.model().event_stream();
        self._model_task = Some(cx.spawn(async move |weak, cx| {
            while events.next().await.is_some() {
                if weak
                    .update(cx, |runtime, cx| {
                        let Some(project) = runtime.project(cx) else {
                            return;
                        };
                        let workspace = project.model().workspace();
                        let root = runtime.root.clone();
                        runtime.set_workspace_folders(
                            workspace_folders_for(root.as_deref(), &workspace),
                            cx,
                        );
                        let database_dir = workspace
                            .artifact(crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID)
                            .and_then(Path::parent)
                            .map(Path::to_path_buf);
                        runtime.set_compile_commands_dir(database_dir, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn set_workspace_folders(&mut self, folders: Vec<WorkspaceFolder>, cx: &mut Context<Self>) {
        if self.workspace_folders == folders {
            return;
        }
        self.workspace_folders = folders;
        let server_ids: Vec<String> = self.servers.keys().cloned().collect();
        for server_id in &server_ids {
            if let Some(slot) = self.servers.get(server_id) {
                slot.service
                    .change_workspace_folders(&self.workspace_folders);
            }
        }
        let count = self.workspace_folders.len();
        for server_id in server_ids {
            self.push_server_log(&server_id, format!("工作区根已更新为 {count} 个"));
        }
        cx.notify();
    }

    /// 记录构建导入产出的 `compile_commands.json` 所在目录；c/cpp 下次启动 clangd 时带上
    /// `--compile-commands-dir`，并丢弃旧会话以便重新协商。
    pub fn set_compile_commands_dir(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.compile_commands_dir == dir {
            return;
        }
        self.compile_commands_dir = dir.clone();
        self.workspace_symbol_generation = self.workspace_symbol_generation.wrapping_add(1);
        let mut affected: Vec<String> = self
            .servers
            .iter()
            .filter(|(_, slot)| matches!(slot.language_id.as_str(), "c" | "cpp"))
            .map(|(id, _)| id.clone())
            .collect();
        for descriptor in self.descriptors.values() {
            if matches!(descriptor.id.as_str(), "c" | "cpp") {
                for (server_id, _) in descriptor.server_configs() {
                    if !affected.contains(&server_id) {
                        affected.push(server_id);
                    }
                }
            }
        }
        for server_id in affected {
            self.servers.remove(&server_id);
            self.retry_tasks.remove(&server_id);
            self.health.remove(&server_id);
            self.resolved_configs.remove(&server_id);
        }
        self.reported_failures.remove("c");
        self.reported_failures.remove("cpp");
        cx.notify();
    }

    /// 手动重启某语言的全部服务器槽位（清空退避/失败记忆并立即 spawn）。
    #[allow(dead_code)] // 语言级重启入口（设置页按服务器入口之外的程序化入口/测试）
    pub fn restart_language(
        &mut self,
        language_id: &str,
        cx: &mut Context<Self>,
    ) -> Result<Option<Arc<dyn LanguageService>>, String> {
        self.reported_failures.remove(language_id);
        self.workspace_symbol_generation = self.workspace_symbol_generation.wrapping_add(1);
        let mut ids: Vec<String> = self
            .servers
            .iter()
            .filter(|(_, slot)| slot.language_id == language_id)
            .map(|(id, _)| id.clone())
            .collect();
        for (server_id, health) in &self.health {
            if health.language_id == language_id && !ids.contains(server_id) {
                ids.push(server_id.clone());
            }
        }
        for server_id in ids {
            self.reset_server_runtime(&server_id, language_id, "手动重启语言服务器");
        }
        if let Some(descriptor) = self.descriptors.get(language_id).cloned() {
            self.ensure_server(&descriptor, cx)
        } else {
            cx.notify();
            Ok(None)
        }
    }

    /// 手动重启单个服务器槽位（多服务器/设置页按服务器重启）。
    pub fn restart_server(
        &mut self,
        server_id: &str,
        cx: &mut Context<Self>,
    ) -> Result<Option<Arc<dyn LanguageService>>, String> {
        let Some((language_id, descriptor)) =
            self.descriptors.iter().find_map(|(lang, descriptor)| {
                descriptor
                    .server_configs()
                    .iter()
                    .any(|(id, _)| id == server_id)
                    .then(|| (lang.clone(), descriptor.clone()))
            })
        else {
            return Ok(None);
        };
        self.reported_failures.remove(&language_id);
        self.reset_server_runtime(server_id, &language_id, "手动重启语言服务器");
        self.ensure_server(&descriptor, cx)
    }

    fn reset_server_runtime(&mut self, server_id: &str, language_id: &str, log: &str) {
        self.reported_failures.remove(language_id);
        self.retry_tasks.remove(server_id);
        let generation = self
            .retry_generations
            .entry(server_id.to_string())
            .or_insert(0);
        *generation = generation.wrapping_add(1);
        self.servers.remove(server_id);
        let mut has_health = false;
        if let Some(health) = self.health.get_mut(server_id) {
            has_health = true;
            health.failures = 0;
            health.retries = 0;
            health.next_retry_ms = None;
            health.last_error = None;
            health.state = LanguageState::Stopped;
        }
        if has_health {
            self.push_server_log(server_id, log);
        }
    }

    #[allow(dead_code)]
    pub fn server_state(&self, server_id: &str) -> Option<LanguageState> {
        self.servers.get(server_id).map(|slot| slot.state.clone())
    }

    pub fn server_health(&self, server_id: &str) -> Option<LanguageServerHealth> {
        self.health.get(server_id).cloned()
    }

    #[allow(dead_code)] // 日志诊断查询入口（设置页直接读取 server_health）
    pub fn server_logs(&self, server_id: &str) -> Vec<String> {
        self.health
            .get(server_id)
            .map(|health| health.logs.clone())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub fn compile_commands_dir(&self) -> Option<&Path> {
        self.compile_commands_dir.as_deref()
    }

    /// 确保描述符声明的全部服务器槽位已解析配置/启动；多个服务以组合服务返回。
    /// 没有服务器配置/全局禁用/无工程根时返回 `Ok(None)`；首次启动失败返回 `Err(reason)`，
    /// 后续文件静默降级并等待退避重试/手动重启。
    pub fn ensure_server(
        &mut self,
        descriptor: &LanguageDescriptor,
        cx: &mut Context<Self>,
    ) -> Result<Option<Arc<dyn LanguageService>>, String> {
        let entries = descriptor.server_configs();
        if entries.is_empty() {
            return Ok(None);
        }
        let language_id = descriptor.id.clone();
        self.descriptors
            .insert(language_id.clone(), descriptor.clone());
        let can_spawn = self.lsp_enabled && self.root.is_some();

        let mut services: Vec<Arc<dyn LanguageService>> = Vec::new();
        let mut first_error: Option<String> = None;
        for (server_id, base) in entries {
            let config = self.configured_server(&language_id, &server_id, &base, cx);
            self.resolved_configs
                .insert(server_id.clone(), config.clone());
            self.sync_health_config(&server_id, &language_id, &config);

            if !config.enabled {
                self.stop_server(&server_id, "设置中已禁用", cx);
                continue;
            }
            if let Some(slot) = self.servers.get(&server_id) {
                match slot.state {
                    LanguageState::Starting | LanguageState::Running => {
                        services.push(slot.service.clone());
                        continue;
                    }
                    LanguageState::Failed(_) | LanguageState::Stopped => {
                        if self
                            .health
                            .get(&server_id)
                            .and_then(|health| health.next_retry_ms)
                            .is_some()
                        {
                            continue;
                        }
                        self.servers.remove(&server_id);
                    }
                }
            }
            if self
                .health
                .get(&server_id)
                .and_then(|health| health.next_retry_ms)
                .is_some()
            {
                continue;
            }
            let already_failed = self
                .health
                .get(&server_id)
                .is_some_and(|health| health.failures > 0);
            if already_failed && self.reported_failures.contains(&language_id) {
                continue;
            }
            if !can_spawn {
                continue;
            }
            match self.spawn_slot(&language_id, &server_id, config.clone(), cx) {
                Ok(service) => services.push(service),
                Err(reason) => {
                    let first =
                        self.record_failure(&language_id, &server_id, &config, reason.clone(), cx);
                    if first && first_error.is_none() {
                        first_error = Some(reason);
                    }
                }
            }
        }
        if let Some(service) = merge_language_services(services) {
            return Ok(Some(service));
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(None),
        }
    }

    fn configured_server(
        &self,
        language_id: &str,
        server_id: &str,
        base: &LanguageServerConfig,
        cx: &gpui_kit::App,
    ) -> LanguageServerConfig {
        let mut config = base.clone();
        if let Some(project) = self.project(cx) {
            match crate::settings_schema::load_effective_language_server_override(
                &project, server_id,
            ) {
                Ok(Some(overlay)) => overlay.apply_to(&mut config),
                Ok(None) => {}
                Err(error) => {
                    let message = error.to_string();
                    crate::debug_log::warn_with_fields(
                        "读取语言服务器设置失败，使用默认配置",
                        [("server", server_id), ("error", message.as_str())],
                    );
                }
            }
        }
        apply_env_command_override(&mut config, language_id, server_id);
        apply_compile_commands_dir(
            &mut config,
            language_id,
            self.compile_commands_dir.as_deref(),
        );
        config
    }

    fn ensure_health_entry(
        &mut self,
        server_id: &str,
        language_id: &str,
        config: &LanguageServerConfig,
    ) -> &mut LanguageServerHealth {
        let entry = self
            .health
            .entry(server_id.to_string())
            .or_insert_with(|| LanguageServerHealth::new(server_id, language_id, config));
        entry.language_id = language_id.to_string();
        entry.command = config.command.clone();
        entry.args = config.args.clone();
        entry.env = config.env.clone();
        entry.enabled = config.enabled;
        entry
    }

    fn sync_health_config(
        &mut self,
        server_id: &str,
        language_id: &str,
        config: &LanguageServerConfig,
    ) {
        self.ensure_health_entry(server_id, language_id, config);
        if let Some(slot) = self.servers.get(server_id)
            && let Some(health) = self.health.get_mut(server_id)
        {
            health.state = slot.state.clone();
        }
    }

    fn spawn_slot(
        &mut self,
        language_id: &str,
        server_id: &str,
        config: LanguageServerConfig,
        cx: &mut Context<Self>,
    ) -> Result<Arc<dyn LanguageService>, String> {
        let readiness = self
            .project(cx)
            .map(|project| project.readiness().begin(ReadinessKind::Indexing));
        match LspServer::spawn_with_folders(
            &keyide_ui::runtime::dedicated_runtime(cx.background_executor()),
            language_id,
            &config,
            &self.workspace_folders,
            &crate::language::language_client_info(),
        ) {
            Ok((server, lsp_service, events)) => {
                let service: Arc<dyn LanguageService> = Arc::new(lsp_service);
                let event_task =
                    spawn_event_task(server_id.to_string(), language_id.to_string(), events, cx);
                self.servers.insert(
                    server_id.to_string(),
                    ServerSlot {
                        _server: Some(server),
                        service: service.clone(),
                        _event_task: Some(event_task),
                        _workspace_symbol_task: None,
                        _pull_diagnostics_task: None,
                        language_id: language_id.to_string(),
                        state: LanguageState::Starting,
                        readiness,
                        diagnostics: HashMap::new(),
                    },
                );
                let health = self.ensure_health_entry(server_id, language_id, &config);
                health.state = LanguageState::Starting;
                health.next_retry_ms = None;
                health.last_error = None;
                let root_count = self.workspace_folders.len();
                self.push_server_log(
                    server_id,
                    format!("启动 {}（工作区根 {root_count} 个）", config.command),
                );
                Ok(service)
            }
            Err(error) => {
                drop(readiness);
                Err(error.to_string())
            }
        }
    }

    fn record_failure(
        &mut self,
        language_id: &str,
        server_id: &str,
        config: &LanguageServerConfig,
        reason: String,
        cx: &mut Context<Self>,
    ) -> bool {
        let first_report = self.reported_failures.insert(language_id.to_string());
        crate::debug_log::error_with_fields(
            "语言服务不可用，已降级为仅语法高亮",
            [
                ("language", language_id.to_string()),
                ("server", server_id.to_string()),
                ("reason", reason.clone()),
            ],
        );
        let health = self.ensure_health_entry(server_id, language_id, config);
        health.state = LanguageState::Failed(reason.clone());
        health.failures = health.failures.saturating_add(1);
        health.last_error = Some(reason.clone());
        health.next_retry_ms = None;
        self.push_server_log(server_id, format!("启动失败: {reason}"));
        self.schedule_retry(server_id, cx);
        first_report
    }

    fn schedule_retry(&mut self, server_id: &str, cx: &mut Context<Self>) {
        let Some(health) = self.health.get(server_id) else {
            return;
        };
        if !self.lsp_enabled || self.root.is_none() || !health.enabled {
            return;
        }
        let failures = health.failures;
        let Some(delay) = self.restart_policy.delay_for_failure(failures) else {
            let max_retries = self.restart_policy.max_retries;
            self.push_server_log(
                server_id,
                format!("已达最大自动重试次数（{max_retries} 次），停止重试"),
            );
            return;
        };
        let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        let retry_number = self
            .health
            .get(server_id)
            .map(|health| health.retries.saturating_add(1))
            .unwrap_or(1);
        if let Some(health) = self.health.get_mut(server_id) {
            health.next_retry_ms = Some(delay_ms);
            health.retries = retry_number;
        }
        self.push_server_log(
            server_id,
            format!("{delay_ms} ms 后自动重试（第 {retry_number} 次）"),
        );
        let generation = {
            let entry = self
                .retry_generations
                .entry(server_id.to_string())
                .or_insert(0);
            *entry = entry.wrapping_add(1);
            *entry
        };
        let task_server_id = server_id.to_string();
        let task = cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(delay).await;
            let _ = weak.update(cx, |runtime, cx| {
                if runtime.retry_generations.get(&task_server_id).copied() == Some(generation) {
                    runtime.retry_server(&task_server_id, cx);
                }
            });
        });
        self.retry_tasks.insert(server_id.to_string(), task);
    }

    fn retry_server(&mut self, server_id: &str, cx: &mut Context<Self>) {
        self.retry_tasks.remove(server_id);
        let Some(health) = self.health.get(server_id).cloned() else {
            return;
        };
        if !health.enabled
            || matches!(
                health.state,
                LanguageState::Running | LanguageState::Starting
            )
        {
            return;
        }
        if let Some(entry) = self.health.get_mut(server_id) {
            entry.next_retry_ms = None;
        }
        let Some(descriptor) = self.descriptors.get(&health.language_id).cloned() else {
            return;
        };
        let Some((_, base)) = descriptor
            .server_configs()
            .into_iter()
            .find(|(id, _)| id == server_id)
        else {
            return;
        };
        let config = self.configured_server(&health.language_id, server_id, &base, cx);
        self.resolved_configs
            .insert(server_id.to_string(), config.clone());
        self.sync_health_config(server_id, &health.language_id, &config);
        if !config.enabled {
            self.stop_server(server_id, "设置中已禁用", cx);
            return;
        }
        self.servers.remove(server_id);
        match self.spawn_slot(&health.language_id, server_id, config.clone(), cx) {
            Ok(_) => self.push_server_log(server_id, "自动重试启动中"),
            Err(reason) => {
                self.record_failure(&health.language_id, server_id, &config, reason, cx);
            }
        }
        cx.notify();
    }

    fn stop_server(&mut self, server_id: &str, reason: &str, cx: &mut Context<Self>) {
        let _ = cx;
        self.retry_tasks.remove(server_id);
        let generation = self
            .retry_generations
            .entry(server_id.to_string())
            .or_insert(0);
        *generation = generation.wrapping_add(1);
        let removed_slot = self.servers.remove(server_id);
        let cleared_paths: Vec<PathBuf> = removed_slot
            .as_ref()
            .map(|slot| slot.diagnostics.keys().cloned().collect())
            .unwrap_or_default();
        if !cleared_paths.is_empty() {
            let editor = self.editor.clone();
            editor.update(cx, |session, cx| {
                for path in &cleared_paths {
                    // 只清空 LSP 诊断，编辑器会保留即时 PSI 语法诊断并回退到本地基线。
                    session.apply_diagnostics(path, &[], cx);
                }
            });
        }
        let had_slot = removed_slot.is_some();
        let Some(mut health) = self.health.get(server_id).cloned() else {
            return;
        };
        let was_active = had_slot || health.enabled;
        health.state = LanguageState::Stopped;
        health.next_retry_ms = None;
        health.last_error = None;
        if let Some(config) = self.resolved_configs.get(server_id) {
            health.enabled = config.enabled;
            health.command = config.command.clone();
            health.args = config.args.clone();
            health.env = config.env.clone();
        }
        self.health.insert(server_id.to_string(), health);
        if was_active {
            self.push_server_log(server_id, format!("已停止：{reason}"));
        }
    }

    fn push_server_log(&mut self, server_id: &str, line: impl Into<String>) {
        let line = line.into();
        crate::debug_log::info(format!("语言服务 [{server_id}]: {line}"));
        if let Some(health) = self.health.get_mut(server_id) {
            health.logs.push(line);
            if health.logs.len() > MAX_HEALTH_LOGS {
                let overflow = health.logs.len() - MAX_HEALTH_LOGS;
                health.logs.drain(0..overflow);
            }
        }
    }

    fn language_service_for(&self, language_id: &str) -> Option<Arc<dyn LanguageService>> {
        let services: Vec<Arc<dyn LanguageService>> = self
            .servers
            .values()
            .filter(|slot| {
                slot.language_id == language_id
                    && !matches!(
                        slot.state,
                        LanguageState::Failed(_) | LanguageState::Stopped
                    )
            })
            .map(|slot| slot.service.clone())
            .collect();
        merge_language_services(services)
    }

    fn aggregate_diagnostics(&self, language_id: &str, path: &Path) -> Vec<PlatformDiagnostic> {
        let mut out = Vec::new();
        for slot in self.servers.values() {
            if slot.language_id != language_id {
                continue;
            }
            if let Some(diagnostics) = slot.diagnostics.get(path) {
                for diagnostic in diagnostics {
                    if !out.contains(diagnostic) {
                        out.push(diagnostic.clone());
                    }
                }
            }
        }
        out
    }

    /// 设置页应用后热重载：比较已解析配置，配置变化或启停切换的服务器槽位立即重启。
    pub fn reload_settings(&mut self, project: &Project, cx: &mut Context<Self>) {
        let effective =
            match crate::settings_schema::load_effective_language_server_settings(project) {
                Ok(settings) => settings,
                Err(error) => {
                    let message = error.to_string();
                    crate::debug_log::warn_with_fields(
                        "读取语言服务器设置失败，跳过热重载",
                        [("error", message.as_str())],
                    );
                    return;
                }
            };
        let descriptors: Vec<LanguageDescriptor> = self.descriptors.values().cloned().collect();
        let mut changed_languages = HashSet::new();
        for descriptor in &descriptors {
            for (server_id, base) in descriptor.server_configs() {
                let mut next = base.clone();
                if let Some(overlay) = effective.servers.get(&server_id) {
                    overlay.apply_to(&mut next);
                }
                apply_env_command_override(&mut next, &descriptor.id, &server_id);
                apply_compile_commands_dir(
                    &mut next,
                    &descriptor.id,
                    self.compile_commands_dir.as_deref(),
                );
                match self.resolved_configs.get(&server_id) {
                    Some(previous) if *previous == next => continue,
                    None => {
                        self.resolved_configs.insert(server_id.clone(), next);
                        continue;
                    }
                    Some(_) => {}
                }
                self.resolved_configs
                    .insert(server_id.clone(), next.clone());
                self.reset_server_runtime(&server_id, &descriptor.id, "配置已更新，重启语言服务器");
                if let Some(health) = self.health.get_mut(&server_id) {
                    health.enabled = next.enabled;
                    health.command = next.command.clone();
                    health.args = next.args.clone();
                    health.env = next.env.clone();
                }
                if next.enabled {
                    changed_languages.insert(descriptor.id.clone());
                } else {
                    self.stop_server(&server_id, "设置已禁用", cx);
                }
            }
        }
        for descriptor in &descriptors {
            if changed_languages.contains(&descriptor.id) {
                let _ = self.ensure_server(descriptor, cx);
            }
        }
        cx.notify();
    }

    /// 语言服务器进入 Running 后拉取 `workspace/symbol` 并写入工程符号索引。
    fn request_workspace_symbols(&mut self, server_id: &str, cx: &mut Context<Self>) {
        let Some(slot) = self.servers.get(server_id) else {
            return;
        };
        if slot._workspace_symbol_task.is_some()
            || !slot.service.capabilities().workspace_symbols
            || !matches!(slot.state, LanguageState::Running)
        {
            return;
        }
        let service = slot.service.clone();
        let generation = self.workspace_symbol_generation;
        let task = cx.spawn(async move |weak, cx| {
            let Ok(symbols) = service.workspace_symbols("").await else {
                return;
            };
            let _ = weak.update(cx, |runtime, cx| {
                if runtime.workspace_symbol_generation != generation {
                    return;
                }
                let Some(project) = runtime.project(cx) else {
                    return;
                };
                if project.index().apply_lsp_workspace_symbols(symbols) > 0 {
                    cx.notify();
                }
            });
        });
        if let Some(slot) = self.servers.get_mut(server_id) {
            slot._workspace_symbol_task = Some(task);
        }
    }

    /// 服务器声明 pull diagnostics 时，为当前打开的编辑器标签拉取诊断并写回。
    fn request_pull_diagnostics(&mut self, server_id: &str, cx: &mut Context<Self>) {
        let Some(slot) = self.servers.get(server_id) else {
            return;
        };
        if !slot.service.capabilities().pull_diagnostics {
            return;
        }
        let service = slot.service.clone();
        let paths: Vec<PathBuf> = self
            .editor
            .read(cx)
            .tabs()
            .iter()
            .map(|tab| tab.path().to_path_buf())
            .collect();
        if paths.is_empty() {
            return;
        }
        let editor = self.editor.clone();
        let task = cx.spawn(async move |_weak, cx| {
            for path in paths {
                if let Ok(diagnostics) = service.pull_diagnostics(&path).await {
                    editor.update(cx, |session, cx| {
                        session.apply_diagnostics(&path, &diagnostics, cx);
                    });
                }
            }
        });
        if let Some(slot) = self.servers.get_mut(server_id) {
            slot._pull_diagnostics_task = Some(task);
        }
    }

    fn on_event(
        &mut self,
        server_id: &str,
        language_id: &str,
        event: LanguageEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            LanguageEvent::StateChanged(state) => {
                let became_running = matches!(state, LanguageState::Running);
                let failed_reason = match &state {
                    LanguageState::Failed(reason) => Some(reason.clone()),
                    _ => None,
                };
                if !self.servers.contains_key(server_id) {
                    return;
                }
                if let Some(slot) = self.servers.get_mut(server_id) {
                    slot.state = state.clone();
                    if !matches!(state, LanguageState::Starting) {
                        slot.readiness = None;
                    }
                    if matches!(state, LanguageState::Failed(_) | LanguageState::Stopped)
                        && !slot.diagnostics.is_empty()
                    {
                        let cleared_paths: Vec<PathBuf> =
                            slot.diagnostics.keys().cloned().collect();
                        slot.diagnostics.clear();
                        let editor = self.editor.clone();
                        editor.update(cx, |session, cx| {
                            for path in &cleared_paths {
                                session.apply_diagnostics(path, &[], cx);
                            }
                        });
                    }
                }
                if let Some(health) = self.health.get_mut(server_id) {
                    health.state = state.clone();
                    if became_running {
                        health.failures = 0;
                        health.retries = 0;
                        health.next_retry_ms = None;
                        health.last_error = None;
                    }
                    if let Some(reason) = &failed_reason {
                        health.failures = health.failures.saturating_add(1);
                        health.last_error = Some(reason.clone());
                        health.next_retry_ms = None;
                    }
                    if matches!(state, LanguageState::Stopped) {
                        health.next_retry_ms = None;
                    }
                }
                match &state {
                    LanguageState::Running => {
                        self.push_server_log(server_id, "语言服务器已就绪");
                    }
                    LanguageState::Failed(reason) => {
                        crate::debug_log::error_with_fields(
                            "语言服务器失败",
                            [
                                ("language", language_id.to_string()),
                                ("server", server_id.to_string()),
                                ("reason", reason.as_str().to_string()),
                            ],
                        );
                        self.push_server_log(server_id, format!("运行失败: {reason}"));
                    }
                    LanguageState::Stopped => {
                        self.push_server_log(server_id, "语言服务器已停止");
                    }
                    LanguageState::Starting => {}
                }
                if failed_reason.is_some() {
                    self.schedule_retry(server_id, cx);
                }
                if became_running {
                    self.request_workspace_symbols(server_id, cx);
                    self.request_pull_diagnostics(server_id, cx);
                    if let Some(service) = self.language_service_for(language_id) {
                        let editor = self.editor.clone();
                        let language = language_id.to_string();
                        editor.update(cx, |session, cx| {
                            session.rebind_language_service_for_language(&language, service, cx);
                        });
                    }
                }
                cx.notify();
            }
            LanguageEvent::Diagnostics {
                path,
                version: _,
                diagnostics,
            } => {
                let Some(slot) = self.servers.get_mut(server_id) else {
                    return;
                };
                if diagnostics.is_empty() {
                    slot.diagnostics.remove(&path);
                } else {
                    slot.diagnostics.insert(path.clone(), diagnostics);
                }
                let aggregated = self.aggregate_diagnostics(language_id, &path);
                let editor = self.editor.clone();
                editor.update(cx, |session, cx| {
                    session.apply_diagnostics(&path, &aggregated, cx);
                });
            }
            LanguageEvent::Log(line) => {
                self.push_server_log(server_id, line);
                cx.notify();
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn install_test_server(
        &mut self,
        language_id: &str,
        service: Arc<dyn LanguageService>,
    ) {
        let config = LanguageServerConfig::new("test-server");
        self.insert_test_slot(language_id, language_id, service, config);
    }

    #[cfg(test)]
    pub(crate) fn install_test_server_for_descriptor(
        &mut self,
        descriptor: &LanguageDescriptor,
        server_id: &str,
        service: Arc<dyn LanguageService>,
    ) {
        self.descriptors
            .insert(descriptor.id.clone(), descriptor.clone());
        let mut config = descriptor
            .server_configs()
            .into_iter()
            .find(|(id, _)| id == server_id)
            .map(|(_, config)| config)
            .unwrap_or_else(|| LanguageServerConfig::new("test-server"));
        config.id = server_id.to_string();
        self.insert_test_slot(&descriptor.id, server_id, service, config);
    }

    #[cfg(test)]
    fn insert_test_slot(
        &mut self,
        language_id: &str,
        server_id: &str,
        service: Arc<dyn LanguageService>,
        config: LanguageServerConfig,
    ) {
        let mut health = LanguageServerHealth::new(server_id, language_id, &config);
        health.state = LanguageState::Starting;
        self.health.insert(server_id.to_string(), health);
        self.resolved_configs
            .insert(server_id.to_string(), config.clone());
        self.servers.insert(
            server_id.to_string(),
            ServerSlot {
                _server: None,
                service,
                _event_task: None,
                _workspace_symbol_task: None,
                _pull_diagnostics_task: None,
                language_id: language_id.to_string(),
                state: LanguageState::Starting,
                readiness: None,
                diagnostics: HashMap::new(),
            },
        );
    }
}

fn language_server_env_key(server_id: &str) -> String {
    format!(
        "KEYIDE_LANGUAGE_SERVER_{}",
        server_id.to_ascii_uppercase().replace(['-', '.'], "_")
    )
}

fn apply_env_command_override(
    config: &mut LanguageServerConfig,
    language_id: &str,
    server_id: &str,
) {
    let env_key = language_server_env_key(server_id);
    if let Ok(command) = std::env::var(&env_key)
        && !command.trim().is_empty()
    {
        config.command = command;
        return;
    }
    if server_id != language_id {
        let fallback = language_server_env_key(language_id);
        if let Ok(command) = std::env::var(&fallback)
            && !command.trim().is_empty()
        {
            config.command = command;
        }
    }
}

fn push_workspace_folder(folders: &mut Vec<WorkspaceFolder>, seen: &mut Vec<PathBuf>, path: &Path) {
    if path.as_os_str().is_empty() {
        return;
    }
    let normalized = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if seen.iter().any(|existing| existing == &normalized) {
        return;
    }
    seen.push(normalized);
    folders.push(WorkspaceFolder::new(path));
}

fn workspace_folders_for(root: Option<&Path>, workspace: &WorkspaceModel) -> Vec<WorkspaceFolder> {
    let mut folders = Vec::new();
    let mut seen = Vec::new();
    if let Some(root) = root {
        push_workspace_folder(&mut folders, &mut seen, root);
    }
    for module in &workspace.snapshot.modules {
        for content_root in &module.content_roots {
            push_workspace_folder(&mut folders, &mut seen, &content_root.path);
        }
    }
    folders
}

fn apply_compile_commands_dir(
    config: &mut LanguageServerConfig,
    language_id: &str,
    dir: Option<&Path>,
) {
    if !matches!(language_id, "c" | "cpp") {
        return;
    }
    let Some(dir) = dir else {
        return;
    };
    if config
        .args
        .iter()
        .any(|arg| arg.starts_with("--compile-commands-dir="))
    {
        return;
    }
    config
        .args
        .push(format!("--compile-commands-dir={}", dir.display()));
}

fn spawn_event_task(
    server_id: String,
    language_id: String,
    mut events: LanguageEventStream,
    cx: &mut Context<LanguageRuntime>,
) -> Task<()> {
    cx.spawn(async move |weak, cx| {
        while let Some(event) = events.next().await {
            if weak
                .update(cx, |runtime, cx| {
                    runtime.on_event(&server_id, &language_id, event, cx);
                })
                .is_err()
            {
                break;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        AnyWindowHandle, AppContext as _, IntoElement, Render, TestAppContext, Window, div, px,
        size,
    };
    use keyide_platform::language::{LanguageServerConfig, LineColumn, TextRange};
    use keyide_platform::vfs::FileType;
    use std::time::Duration;

    struct Host;
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "keyide-language-runtime-{}-{tag}",
            std::process::id()
        ));
        if root.exists() {
            std::fs::remove_dir_all(&root).ok();
        }
        std::fs::create_dir_all(&root).expect("建临时根");
        root
    }

    #[test]
    fn compile_commands_dir_is_only_added_for_c_family_servers() {
        let dir = PathBuf::from("D:/demo/build");
        let mut cpp = LanguageServerConfig::new("clangd");
        apply_compile_commands_dir(&mut cpp, "cpp", Some(&dir));
        assert_eq!(
            cpp.args,
            vec!["--compile-commands-dir=D:/demo/build".to_string()]
        );
        apply_compile_commands_dir(&mut cpp, "cpp", Some(&dir));
        assert_eq!(cpp.args.len(), 1, "重复设置不应追加第二个参数");

        let mut rust = LanguageServerConfig::new("rust-analyzer");
        apply_compile_commands_dir(&mut rust, "rust", Some(&dir));
        assert!(rust.args.is_empty());

        let mut c = LanguageServerConfig::new("clangd");
        apply_compile_commands_dir(&mut c, "c", Some(&dir));
        assert_eq!(
            c.args,
            vec!["--compile-commands-dir=D:/demo/build".to_string()]
        );
        apply_compile_commands_dir(&mut c, "c", None);
        assert_eq!(c.args.len(), 1);
    }

    #[gpui_kit::test]
    fn missing_server_command_backs_off_then_degrades_and_restart_resets(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("missing");
        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor, true, cx)));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.set_restart_policy(RestartPolicy::new(
                    Duration::from_millis(50),
                    Duration::from_millis(50),
                    2,
                ));
                runtime.set_root(Some(root.clone()), cx)
            });
        });
        assert_eq!(
            cx.read(|cx| runtime.read(cx).root().map(PathBuf::from)),
            Some(root.clone())
        );

        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_syntax("rust")
            .with_server(LanguageServerConfig::new("keyide-missing-lsp-server"));
        let first = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        match first {
            Err(reason) => assert!(reason.contains("keyide-missing-lsp-server")),
            Ok(_) => panic!("缺失服务器命令应返回 Err"),
        }
        assert!(
            cx.update(|cx| crate::kernel::project(cx)
                .expect("工程")
                .readiness()
                .is_ready()),
            "spawn 失败后 Indexing guard 必须释放回 Ready"
        );
        assert!(cx.read(|cx| runtime.read(cx).server_state("rust").is_none()));
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("失败健康快照");
        assert_eq!(health.failures, 1);
        assert_eq!(health.next_retry_ms, Some(50));
        assert!(
            health
                .last_error
                .as_deref()
                .is_some_and(|r| r.contains("keyide-missing-lsp-server"))
        );
        assert!(health.logs.iter().any(|line| line.contains("启动失败")));
        assert!(
            health
                .logs
                .iter()
                .any(|line| line.contains("50 ms 后自动重试"))
        );

        // 同一语言后续文件静默降级（不再重复 Err/通知），等待退避重试。
        let second = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        assert!(matches!(second, Ok(None)));

        // 第一次退避后重试仍失败，进入第二次退避。
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("退避健康快照");
        assert_eq!(health.failures, 2);
        assert_eq!(health.retries, 2);
        assert_eq!(health.next_retry_ms, Some(50));

        // 第二次退避后重试失败，达到 max_retries=2 后不再调度。
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("耗尽健康快照");
        assert_eq!(health.failures, 3);
        assert_eq!(health.next_retry_ms, None);
        assert!(health.logs.iter().any(|line| line.contains("停止重试")));

        // 显式重启会重置失败计数/退避并立即再次尝试（首次失败重新上报 Err）。
        let restarted =
            cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.restart_language("rust", cx)));
        match restarted {
            Err(reason) => assert!(reason.contains("keyide-missing-lsp-server")),
            Ok(_) => panic!("重启缺失命令应返回 Err"),
        }
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("重启健康快照");
        assert_eq!(health.failures, 1);
        assert_eq!(health.next_retry_ms, Some(50));

        // 没有 server 配置的语言（如纯文本）永远返回 Ok(None)。
        let plain = LanguageDescriptor::new("text", "Plain Text", [FileType::new("text")]);
        let plain_result =
            cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&plain, cx)));
        assert!(matches!(plain_result, Ok(None)));
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn server_settings_override_command_layers_and_disable_launch(cx: &mut TestAppContext) {
        let base = temp_root("config-override");
        let root = base.join("project");
        std::fs::create_dir_all(&root).expect("建工程目录");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor, true, cx)));
        cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.set_root(Some(root.clone()), cx)));

        use keyide_platform::language::{LanguageServerOverride, LanguageServerSettings};
        use keyide_platform::settings::SettingScope;
        use std::collections::BTreeMap;
        let app_settings = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_string(),
                LanguageServerOverride {
                    command: Some("keyide-app-missing".into()),
                    args: Some(vec!["--app".into()]),
                    env: BTreeMap::from([("APP_ENV".into(), "1".into())]),
                    enabled: Some(true),
                },
            )]),
        };
        crate::settings_schema::save_language_server_settings_in(
            &project,
            SettingScope::Application,
            &app_settings,
        )
        .expect("保存应用层");
        let project_settings = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_string(),
                LanguageServerOverride {
                    args: Some(vec!["--project".into()]),
                    env: BTreeMap::from([("PROJECT_ENV".into(), "yes".into())]),
                    ..Default::default()
                },
            )]),
        };
        crate::settings_schema::save_language_server_settings_in(
            &project,
            SettingScope::Project,
            &project_settings,
        )
        .expect("保存工程层");

        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_server(LanguageServerConfig::new("rust-analyzer"));
        let result = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        assert!(matches!(result, Err(ref reason) if reason.contains("keyide-app-missing")));
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("健康快照");
        assert_eq!(health.command, "keyide-app-missing");
        assert_eq!(health.args, vec!["--project".to_string()]);
        assert!(
            health
                .env
                .contains(&("APP_ENV".to_string(), "1".to_string()))
        );
        assert!(
            health
                .env
                .contains(&("PROJECT_ENV".to_string(), "yes".to_string()))
        );

        // 工程级禁用后下次解析不再启动，健康状态标记已禁用。
        let disabled = LanguageServerSettings {
            servers: BTreeMap::from([(
                "rust".to_string(),
                LanguageServerOverride {
                    enabled: Some(false),
                    ..Default::default()
                },
            )]),
        };
        crate::settings_schema::save_language_server_settings_in(
            &project,
            SettingScope::Project,
            &disabled,
        )
        .expect("保存禁用");
        cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.reload_settings(&project, cx)));
        let health = cx
            .read(|cx| runtime.read(cx).server_health("rust"))
            .expect("禁用健康快照");
        assert!(!health.enabled);
        assert!(matches!(health.state, LanguageState::Stopped));
        assert!(cx.read(|cx| runtime.read(cx).server_state("rust").is_none()));
        let ensured = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        assert!(matches!(ensured, Ok(None)));
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn workspace_symbols_enter_the_project_symbol_index_when_server_becomes_running(
        cx: &mut TestAppContext,
    ) {
        use keyide_platform::language::{LanguageCapabilities, LanguageFuture, WorkspaceSymbol};
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct FakeSymbolService {
            symbols: Vec<WorkspaceSymbol>,
            capabilities: LanguageCapabilities,
            calls: Arc<AtomicUsize>,
        }

        impl LanguageService for FakeSymbolService {
            fn capabilities(&self) -> LanguageCapabilities {
                self.capabilities
            }

            fn workspace_symbols(&self, query: &str) -> LanguageFuture<Vec<WorkspaceSymbol>> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                assert_eq!(query, "");
                let symbols = self.symbols.clone();
                Box::pin(async move { Ok(symbols) })
            }
        }

        let base = temp_root("workspace-symbols");
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建工程目录");
        let source = root.join("src/generated.rs");
        std::fs::write(&source, "// generated symbols only from LSP\n").expect("写源文件");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let canonical_root = project.root().expect("工程根").to_path_buf();
        let source_path = canonical_root.join("src/generated.rs");
        let outside = base.join("outside.rs");
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor, true, cx)));

        let calls = Arc::new(AtomicUsize::new(0));
        let service: Arc<dyn LanguageService> = Arc::new(FakeSymbolService {
            capabilities: LanguageCapabilities {
                workspace_symbols: true,
                ..LanguageCapabilities::default()
            },
            calls: Arc::clone(&calls),
            symbols: vec![
                WorkspaceSymbol {
                    name: "LspOnlySymbol".into(),
                    detail: Some("lsp-crate".into()),
                    kind: keyide_platform::language::OutlineKind::Function,
                    location: keyide_platform::language::Location {
                        path: source_path.clone(),
                        range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 12)),
                    },
                },
                WorkspaceSymbol {
                    name: "OutsideRootSymbol".into(),
                    detail: None,
                    kind: keyide_platform::language::OutlineKind::Struct,
                    location: keyide_platform::language::Location {
                        path: outside,
                        range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 5)),
                    },
                },
            ],
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("rust", service);
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::StateChanged(LanguageState::Running),
                    cx,
                );
            });
        });
        cx.run_until_parked();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let symbols = project.index().search_symbols("LspOnlySymbol", 10);
        assert_eq!(symbols.len(), 1, "LSP workspace symbol 应进入符号索引");
        assert_eq!(symbols[0].path, source_path);
        assert_eq!(symbols[0].detail.as_deref(), Some("lsp-crate"));
        let search_hits = project.search().search_symbols(
            "LspOnlySymbol",
            &keyide_platform::search::SearchScope::Project,
            10,
        );
        assert_eq!(search_hits.len(), 1, "统一搜索 API 应检索到 LSP 符号");
        assert_eq!(search_hits[0].selection_range.start, LineColumn::new(0, 0));
        assert!(
            project
                .index()
                .symbols_for(&source_path)
                .iter()
                .any(|symbol| symbol.name == "LspOnlySymbol")
        );
        assert!(
            project.index().search_symbols("OutsideRoot", 10).is_empty(),
            "工程根外路径必须过滤"
        );

        // 能力未声明时不请求 workspace/symbol。
        let plain_calls = Arc::new(AtomicUsize::new(0));
        let plain: Arc<dyn LanguageService> = Arc::new(FakeSymbolService {
            capabilities: LanguageCapabilities::default(),
            calls: Arc::clone(&plain_calls),
            symbols: Vec::new(),
        });
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("text", plain);
                runtime.on_event(
                    "text",
                    "text",
                    LanguageEvent::StateChanged(LanguageState::Running),
                    cx,
                );
            });
        });
        cx.run_until_parked();
        assert_eq!(plain_calls.load(Ordering::SeqCst), 0);
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn model_events_update_compile_commands_and_restart_c_family_servers(cx: &mut TestAppContext) {
        use keyide_platform::project_model::{
            Module, ModuleKind, ProjectModelSnapshot, WorkspaceModel,
        };

        struct DummyService;
        impl LanguageService for DummyService {}

        let base = temp_root("model-events");
        let root = base.join("project");
        std::fs::create_dir_all(root.join("src")).expect("建 src");
        std::fs::write(root.join("src/main.cpp"), "int main() {}\n").expect("写 main.cpp");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor, true, cx)));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.clone()), &project, cx);
            });
        });
        cx.read(|cx| assert_eq!(runtime.read(cx).compile_commands_dir(), None));
        cx.update(|cx| {
            runtime.update(cx, |runtime, _| {
                runtime.install_test_server("cpp", Arc::new(DummyService));
            });
        });

        let model = project.model();
        let workspace = WorkspaceModel::new(ProjectModelSnapshot {
            modules: vec![Module::new(
                "app",
                "demo_app",
                ModuleKind::Executable,
                Vec::new(),
            )],
            ..Default::default()
        })
        .with_artifact(
            crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID,
            root.join("build/compile_commands.json"),
        );
        model.replace_workspace(workspace);
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(
                runtime.compile_commands_dir(),
                Some(root.join("build").as_path()),
                "模型事件应更新编译数据库目录"
            );
            assert!(
                runtime.server_state("cpp").is_none(),
                "编译数据库变化应丢弃旧 c/cpp 服务器槽位"
            );
        });

        let mut next = model.workspace();
        next.artifacts.insert(
            crate::project_import::COMPILE_COMMANDS_ARTIFACT_ID.to_string(),
            root.join("out/compile_commands.json"),
        );
        model.replace_workspace(next);
        cx.run_until_parked();
        cx.read(|cx| {
            assert_eq!(
                runtime.read(cx).compile_commands_dir(),
                Some(root.join("out").as_path())
            );
        });
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn model_events_update_multi_root_workspace_folders_for_running_services(
        cx: &mut TestAppContext,
    ) {
        use keyide_platform::language::WorkspaceFolder as PlatformWorkspaceFolder;
        use keyide_platform::project_model::{
            ContentRoot, Module, ModuleKind, ProjectModelSnapshot, WorkspaceModel,
        };
        use std::sync::Mutex;

        struct RecordingService {
            updates: Arc<Mutex<Vec<Vec<PlatformWorkspaceFolder>>>>,
        }
        impl LanguageService for RecordingService {
            fn change_workspace_folders(&self, folders: &[WorkspaceFolder]) {
                self.updates.lock().unwrap().push(folders.to_vec());
            }
            fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
                self.updates
                    .lock()
                    .unwrap()
                    .last()
                    .cloned()
                    .unwrap_or_default()
            }
        }

        let base = temp_root("multi-root");
        let root = base.join("project");
        let extra = base.join("shared");
        std::fs::create_dir_all(root.join("src")).expect("建 root/src");
        std::fs::create_dir_all(extra.join("include")).expect("建 extra/include");
        let config = base.join("config");
        cx.update(|cx| {
            crate::app::init_with_folder_in(cx, &root, config, &[]).expect("装入文件夹工程");
        });
        cx.run_until_parked();
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor, true, cx)));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.open_project(Some(root.clone()), &project, cx);
            });
        });
        let updates = Arc::new(Mutex::new(Vec::new()));
        cx.update(|cx| {
            runtime.update(cx, |runtime, _| {
                runtime.install_test_server(
                    "rust",
                    Arc::new(RecordingService {
                        updates: Arc::clone(&updates),
                    }),
                );
            });
        });

        let model = project.model();
        let workspace = WorkspaceModel::new(ProjectModelSnapshot {
            modules: vec![Module::new(
                "app",
                "demo",
                ModuleKind::Executable,
                vec![ContentRoot::new(root.clone(), Vec::new())],
            )],
            ..Default::default()
        });
        model.replace_workspace(workspace);
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(runtime.workspace_folders().len(), 1);
            assert_eq!(runtime.workspace_folders()[0].path, root);
        });
        assert!(updates.lock().unwrap().is_empty(), "单根未变化时不应广播");

        let mut next = model.workspace();
        next.snapshot.modules[0]
            .content_roots
            .push(ContentRoot::new(extra.clone(), Vec::new()));
        model.replace_workspace(next);
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            let folders = runtime.workspace_folders();
            assert_eq!(folders.len(), 2, "应同时包含工程根与额外内容根");
            assert!(folders.iter().any(|folder| folder.path == root));
            assert!(folders.iter().any(|folder| folder.path == extra));
        });
        let recorded = updates.lock().unwrap();
        assert_eq!(recorded.last().expect("收到多根更新").len(), 2);
        std::fs::remove_dir_all(&base).ok();
    }

    #[gpui_kit::test]
    fn multiple_servers_for_one_language_merge_into_composite_service(cx: &mut TestAppContext) {
        use keyide_platform::language::{Hover, LanguageCapabilities, LineColumn, WorkspaceFolder};

        struct PrimaryService;
        impl LanguageService for PrimaryService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities::default()
            }
        }
        struct ExtraService;
        impl LanguageService for ExtraService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    hover: true,
                    workspace_folders: true,
                    ..Default::default()
                }
            }
            fn hover(
                &self,
                _path: &Path,
                _position: LineColumn,
            ) -> keyide_platform::language::LanguageFuture<Option<Hover>> {
                Box::pin(async move {
                    Ok(Some(Hover {
                        contents: "from extra server".into(),
                        range: None,
                    }))
                })
            }
            fn workspace_folders(&self) -> Vec<WorkspaceFolder> {
                vec![WorkspaceFolder::new("extra-root")]
            }
        }

        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let root = temp_root("multi-server");
        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor, true, cx)));
        cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.set_root(Some(root.clone()), cx)));

        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_server(LanguageServerConfig::new("rust-analyzer"))
            .with_extra_server(LanguageServerConfig::new("rust-aux").with_id("rust-aux"));
        cx.update(|cx| {
            runtime.update(cx, |runtime, _| {
                runtime.install_test_server_for_descriptor(
                    &descriptor,
                    "rust",
                    Arc::new(PrimaryService),
                );
                runtime.install_test_server_for_descriptor(
                    &descriptor,
                    "rust-aux",
                    Arc::new(ExtraService),
                );
            });
        });
        let service = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)))
            .expect("组合服务")
            .expect("存在服务");
        assert!(service.capabilities().hover);
        assert!(service.capabilities().workspace_folders);
        assert_eq!(
            service.workspace_folders(),
            vec![WorkspaceFolder::new("extra-root")]
        );
        // 能力未声明时组合服务返回 Unsupported 的请求路由由平台组合服务测试覆盖。
        assert!(!service.capabilities().completion);
        let _ = (PrimaryService, ExtraService, LineColumn::new(0, 0));
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn crashing_server_schedules_backoff_and_retains_logs(cx: &mut TestAppContext) {
        struct FakeService;
        impl LanguageService for FakeService {}

        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器"));
        let root = temp_root("crash-backoff");
        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor, true, cx)));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.set_restart_policy(RestartPolicy::new(
                    Duration::from_millis(50),
                    Duration::from_millis(50),
                    1,
                ));
                runtime.set_root(Some(root.clone()), cx);
            });
        });
        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
            .with_server(LanguageServerConfig::new("keyide-missing-lsp-server"));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server_for_descriptor(
                    &descriptor,
                    "rust",
                    Arc::new(FakeService),
                );
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::Log("stderr: indexing".into()),
                    cx,
                );
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::StateChanged(LanguageState::Failed("boom".into())),
                    cx,
                );
            });
        });
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert_eq!(
                runtime.server_state("rust"),
                Some(LanguageState::Failed("boom".into()))
            );
            let health = runtime.server_health("rust").expect("健康快照");
            assert_eq!(health.failures, 1);
            assert_eq!(health.next_retry_ms, Some(50));
            assert_eq!(health.last_error.as_deref(), Some("boom"));
            assert!(health.logs.iter().any(|line| line == "stderr: indexing"));
            assert!(
                health
                    .logs
                    .iter()
                    .any(|line| line.contains("运行失败: boom"))
            );
            assert!(
                health
                    .logs
                    .iter()
                    .any(|line| line.contains("50 ms 后自动重试"))
            );
        });

        // 退避后自动重试（缺失命令再次失败），达到 max_retries=1 后停止。
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        cx.read(|cx| {
            let runtime = runtime.read(cx);
            assert!(runtime.server_state("rust").is_none());
            let health = runtime.server_health("rust").expect("重试后健康快照");
            assert_eq!(health.failures, 2);
            assert_eq!(health.next_retry_ms, None);
            assert!(health.logs.iter().any(|line| line.contains("停止重试")));
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn running_server_pulls_diagnostics_for_open_tabs(cx: &mut TestAppContext) {
        use keyide_platform::language::{
            Diagnostic as PlatformDiagnostic, DiagnosticSeverity, LanguageCapabilities,
        };

        struct PullService;
        impl LanguageService for PullService {
            fn capabilities(&self) -> LanguageCapabilities {
                LanguageCapabilities {
                    pull_diagnostics: true,
                    ..Default::default()
                }
            }

            fn pull_diagnostics(
                &self,
                _path: &std::path::Path,
            ) -> keyide_platform::language::LanguageFuture<Vec<PlatformDiagnostic>> {
                Box::pin(async move {
                    Ok(vec![PlatformDiagnostic {
                        range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 7)),
                        severity: DiagnosticSeverity::Warning,
                        message: "pulled while running".into(),
                        source: Some("fake".into()),
                        code: None,
                    }])
                })
            }
        }

        cx.update(crate::app::init);
        let editor_entity =
            cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("pull-running");
        let file = root.join("main.rs");
        std::fs::write(&file, "fn main() {}\n").expect("写 main.rs");
        let project = cx.update(|cx| crate::kernel::project(cx).expect("工程").clone());
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(600.), px(400.)), |_, _| Host).into();
        cx.update_window(window, |_, window, cx| {
            editor_entity.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开 main.rs");
            });
        })
        .expect("窗口更新");
        let runtime = cx.update(|cx| crate::workspace_session::language(cx).expect("语言运行时"));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("rust", Arc::new(PullService));
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::StateChanged(LanguageState::Running),
                    cx,
                );
            });
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let diagnostics = editor_entity.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("诊断集存在");
            assert_eq!(diagnostics.len(), 1);
            let first = diagnostics.range(0..usize::MAX).next().expect("第一条诊断");
            assert_eq!(first.message.as_ref(), "pulled while running");
        });
        std::fs::remove_dir_all(&root).ok();
    }

    #[gpui_kit::test]
    fn diagnostics_events_reach_the_open_editor_tab_and_logs_are_retained(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("events");
        let file = root.join("main.rs");
        std::fs::write(&file, "fn main() {}\n").expect("写 main.rs");
        let app = keyide_platform::Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();

        let window: AnyWindowHandle = cx.open_window(size(px(600.), px(400.)), |_, _| Host).into();
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开 main.rs");
            });
        })
        .expect("窗口更新");

        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor.clone(), true, cx)));
        let diagnostics = vec![keyide_platform::language::Diagnostic {
            range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 7)),
            severity: keyide_platform::language::DiagnosticSeverity::Error,
            message: "bad".into(),
            source: Some("fake".into()),
            code: None,
        }];
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("rust", Arc::new(PullServiceForLog));
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::Diagnostics {
                        path: file.clone(),
                        version: Some(1),
                        diagnostics,
                    },
                    cx,
                );
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::Log("stderr: indexing".into()),
                    cx,
                );
            });
        });
        cx.read(|cx| {
            let diagnostics = editor.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("诊断集存在");
            assert_eq!(diagnostics.len(), 1, "LSP 诊断事件应写进对应标签");
            let logs = runtime.read(cx).server_logs("rust");
            assert!(logs.iter().any(|line| line == "stderr: indexing"));
        });
        std::fs::remove_dir_all(root).ok();
    }

    #[gpui_kit::test]
    fn lsp_diagnostics_merge_with_psi_and_clear_on_server_stop(cx: &mut TestAppContext) {
        use keyide_platform::language::{Diagnostic as PlatformDiagnostic, DiagnosticSeverity};

        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("lsp-psi-merge");
        let file = root.join("main.rs");
        let source = "fn main( {\n    let x = 1;\n}\n// line four\n// line five\n// line six\n";
        std::fs::write(&file, source).expect("写 broken Rust");
        let app = keyide_platform::Application::new(root.join("config"));
        let project = app.open_folder(&root).expect("打开文件夹");
        let vfs = project.vfs().clone();
        let window: AnyWindowHandle = cx.open_window(size(px(600.), px(400.)), |_, _| Host).into();
        cx.update_window(window, |_, window, cx| {
            editor.update(cx, |session, cx| {
                session
                    .open_file(&file, &vfs, window, cx)
                    .expect("打开 main.rs");
            });
        })
        .expect("窗口更新");
        cx.run_until_parked();
        let psi_diagnostics = cx.read(|cx| editor.read(cx).diagnostics_for_path(&file));
        assert!(!psi_diagnostics.is_empty(), "PSI 语法诊断应即时产生");
        assert!(
            psi_diagnostics
                .iter()
                .all(|diagnostic| diagnostic.source.as_deref() == Some("keyide.psi"))
        );
        let colliding_range = psi_diagnostics[0].range;
        let lsp_diagnostic = PlatformDiagnostic {
            range: colliding_range,
            severity: DiagnosticSeverity::Error,
            message: "lsp merged".into(),
            source: Some("fake-lsp".into()),
            code: Some("E0001".into()),
        };

        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor.clone(), true, cx)));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.install_test_server("rust", Arc::new(PullServiceForLog));
                runtime.on_event(
                    "rust",
                    "rust",
                    LanguageEvent::Diagnostics {
                        path: file.clone(),
                        version: Some(1),
                        diagnostics: vec![lsp_diagnostic],
                    },
                    cx,
                );
            });
        });
        cx.read(|cx| {
            let merged = editor.read(cx).diagnostics_for_path(&file);
            assert_eq!(merged.len(), psi_diagnostics.len());
            assert!(merged.iter().any(|diagnostic| {
                diagnostic.message == "lsp merged"
                    && diagnostic.source.as_deref() == Some("fake-lsp")
            }));
            assert!(!merged.iter().any(|diagnostic| {
                diagnostic.range == colliding_range
                    && diagnostic.source.as_deref() == Some("keyide.psi")
            }));
            let editor_diags = editor.read(cx).tabs()[0]
                .editor()
                .read(cx)
                .diagnostics()
                .expect("编辑器诊断集");
            assert_eq!(editor_diags.len(), merged.len());
        });

        // 服务器停止后清空 LSP 诊断，但 PSI 语法诊断保留可见。
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| {
                runtime.stop_server("rust", "test stop", cx);
            });
        });
        cx.read(|cx| {
            assert_eq!(editor.read(cx).diagnostics_for_path(&file), psi_diagnostics);
        });
        std::fs::remove_dir_all(root).ok();
    }

    struct PullServiceForLog;
    impl LanguageService for PullServiceForLog {}
}
