//! 语言服务运行时（产品侧 GPUI Entity）：按服务器槽位懒启动 LSP、
//! 应用分层配置覆盖、维护健康/日志/重启退避、多根与多服务器组合，
//! 接入工程 Readiness，并把诊断事件写回编辑器标签。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, Entity, Task};
use keyide_platform::application::Project;
use keyide_platform::language::{
    Diagnostic as PlatformDiagnostic, LanguageClientInfo, LanguageDescriptor, LanguageEvent,
    LanguageEventStream, LanguageServerConfig, LanguageService, LanguageState, LspServer,
    RestartPolicy, WorkspaceFolder, merge_language_services,
};
use keyide_platform::project_model::WorkspaceModel;
use keyide_platform::readiness::{ReadinessGuard, ReadinessKind};

use crate::editor::session::EditorSession;

/// 产品注入的平台内置语言服务工厂（不启动外部进程；按语言 id 与工程构造）。
pub type BuiltinLanguageServiceFactory =
    std::rc::Rc<dyn Fn(&str, &Project) -> Option<Arc<dyn LanguageService>>>;

/// 语言运行时产品侧注入选项：编译数据库产物/参数、LSP 客户端身份与内置语言服务。
#[derive(Clone)]
pub struct LanguageRuntimeOptions {
    pub compile_commands_artifact: String,
    pub client_info: LanguageClientInfo,
    pub compile_commands_languages: Vec<String>,
    pub compile_commands_arg: std::rc::Rc<dyn Fn(&Path) -> String>,
    pub builtin_language_service: Option<BuiltinLanguageServiceFactory>,
}

impl LanguageRuntimeOptions {
    pub fn neutral() -> Self {
        Self {
            compile_commands_artifact: String::new(),
            client_info: LanguageClientInfo::new(env!("CARGO_PKG_NAME"))
                .with_version(env!("CARGO_PKG_VERSION")),
            compile_commands_languages: Vec::new(),
            compile_commands_arg: std::rc::Rc::new(|dir| dir.display().to_string()),
            builtin_language_service: None,
        }
    }
}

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
    diagnostics: HashMap<PathBuf, PublishedDiagnostics>,
}

struct PublishedDiagnostics {
    version: Option<i64>,
    items: Vec<PlatformDiagnostic>,
}

pub struct LanguageRuntime {
    options: LanguageRuntimeOptions,
    project: Option<Project>,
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
    _facet_task: Option<Task<()>>,
}

impl LanguageRuntime {
    pub fn new(editor: Entity<EditorSession>, lsp_enabled: bool, cx: &mut Context<Self>) -> Self {
        Self::new_with_options(LanguageRuntimeOptions::neutral(), editor, lsp_enabled, cx)
    }

    pub fn new_with_options(
        options: LanguageRuntimeOptions,
        editor: Entity<EditorSession>,
        lsp_enabled: bool,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self {
            options,
            project: None,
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
            _facet_task: None,
        }
    }

    fn project(&self, cx: &gpui_kit::App) -> Option<Project> {
        self.project
            .clone()
            .or_else(|| crate::host::host_project(cx))
    }

    fn allows_external(&self, cx: &gpui_kit::App) -> bool {
        self.project(cx).is_none_or(|project| project.is_trusted())
    }

    fn can_run_external(&self, cx: &gpui_kit::App) -> bool {
        self.lsp_enabled && self.root.is_some() && self.allows_external(cx)
    }

    fn resume_open_servers(&mut self, compile_commands_only: bool, cx: &mut Context<Self>) {
        if !self.can_run_external(cx) {
            return;
        }
        let open_languages: HashSet<_> = self
            .editor
            .read(cx)
            .tabs()
            .iter()
            .filter_map(|tab| tab.language_id())
            .filter(|language| {
                !compile_commands_only
                    || self
                        .options
                        .compile_commands_languages
                        .iter()
                        .any(|id| id.as_str() == *language)
            })
            .map(str::to_owned)
            .collect();
        for language in open_languages {
            if let Some(descriptor) = self.descriptors.get(&language).cloned() {
                // The Running event rebinds the open tabs, including restored ones.
                let _ = self.ensure_server(&descriptor, cx);
            }
        }
    }

    pub(crate) fn trust_changed(
        &mut self,
        project: &Project,
        trusted: bool,
        cx: &mut Context<Self>,
    ) {
        if trusted {
            self.resume_open_servers(false, cx);
        } else {
            self.workspace_symbol_generation = self.workspace_symbol_generation.wrapping_add(1);
            let external: Vec<_> = self
                .health
                .iter()
                .filter(|(id, health)| {
                    id.strip_prefix("builtin:") != Some(health.language_id.as_str())
                })
                .map(|(id, health)| (id.clone(), health.language_id.clone()))
                .collect();
            let reason = if project.application().i18n().locale().starts_with("zh") {
                "工作区不受信任"
            } else {
                "Workspace is not trusted"
            };
            let mut affected = HashSet::new();
            for (id, language) in external {
                self.stop_server(&id, reason, cx);
                self.reported_failures.remove(&language);
                if let Some(health) = self.health.get_mut(&id) {
                    health.failures = 0;
                    health.retries = 0;
                }
                affected.insert(language);
            }
            for language in affected {
                let service = self.language_service_for(&language);
                self.editor.update(cx, |session, cx| {
                    session.clear_language_service_for_language(&language, cx);
                    if let Some(service) = service {
                        session.rebind_language_service_for_language(&language, service, cx);
                    }
                });
                self.request_pull_diagnostics(&builtin_server_id(&language), cx);
            }
        }
        cx.notify();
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

    #[doc(hidden)]
    pub fn set_restart_policy(&mut self, policy: RestartPolicy) {
        self.restart_policy = policy;
    }

    #[doc(hidden)]
    pub fn set_lsp_enabled_for_test(&mut self, enabled: bool) {
        self.lsp_enabled = enabled;
    }

    /// 切换工程根：关停旧服务器并清空健康/失败/重试状态。
    pub fn set_root(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        self._model_task = None;
        self._facet_task = None;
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
        self.project = Some(project.clone());
        self.set_root(root, cx);
        let facets = project.facets();
        facets.refresh();
        let mut facet_events = facets.event_stream();
        self._facet_task = Some(cx.spawn(async move |weak, cx| {
            while facet_events.next().await.is_some() {
                if weak
                    .update(cx, |runtime, cx| runtime.reconcile_facets(cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
        let workspace = project.model().workspace();
        let folders = workspace_folders_for(self.root.as_deref(), &workspace);
        self.set_workspace_folders(folders, cx);
        let database_dir = workspace
            .artifact(&self.options.compile_commands_artifact)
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
                            .artifact(&runtime.options.compile_commands_artifact)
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

    /// 记录构建导入产出的编译数据库所在目录；受影响语言下次启动服务器时附加产品约定的
    /// 参数，并丢弃旧会话以便重新协商。
    pub fn set_compile_commands_dir(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.compile_commands_dir == dir {
            return;
        }
        self.compile_commands_dir = dir;
        self.workspace_symbol_generation = self.workspace_symbol_generation.wrapping_add(1);
        let configured = &self.options.compile_commands_languages;
        let mut affected: Vec<String> = self
            .servers
            .iter()
            .filter(|(id, slot)| {
                configured.contains(&slot.language_id)
                    && id.strip_prefix("builtin:") != Some(slot.language_id.as_str())
            })
            .map(|(id, _)| id.clone())
            .collect();
        for descriptor in self.descriptors.values() {
            if configured.contains(&descriptor.id) {
                for (server_id, _) in descriptor.server_configs() {
                    if !affected.contains(&server_id) {
                        affected.push(server_id);
                    }
                }
            }
        }
        let mut restart_open_servers = false;
        for server_id in affected {
            restart_open_servers |= self
                .servers
                .remove(&server_id)
                .is_some_and(|slot| slot._server.is_some());
            self.retry_tasks.remove(&server_id);
            self.health.remove(&server_id);
            self.resolved_configs.remove(&server_id);
        }
        for language_id in configured {
            self.reported_failures.remove(language_id);
        }
        if restart_open_servers {
            self.resume_open_servers(true, cx);
        }
        cx.notify();
    }

    /// 手动重启某语言的全部服务器槽位（清空退避/失败记忆并立即 spawn）。
    #[allow(dead_code)] // 语言级重启入口（设置页按服务器入口之外的程序化入口/测试）
    pub fn restart_language(
        &mut self,
        language_id: &str,
        cx: &mut Context<Self>,
    ) -> Result<Option<Arc<dyn LanguageService>>, String> {
        if !self.allows_external(cx) {
            return Ok(self
                .servers
                .get(&builtin_server_id(language_id))
                .map(|slot| slot.service.clone()));
        }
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
        if !self.can_run_external(cx) {
            return Ok(None);
        }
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

    #[doc(hidden)]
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
        let language_id = descriptor.id.clone();
        let builtin_id = builtin_server_id(&language_id);
        let existing_builtin = self
            .servers
            .get(&builtin_id)
            .filter(|slot| {
                !matches!(
                    slot.state,
                    LanguageState::Failed(_) | LanguageState::Stopped
                )
            })
            .map(|slot| slot.service.clone());
        let builtin = if existing_builtin.is_some() {
            None
        } else {
            self.project(cx).and_then(|project| {
                self.options
                    .builtin_language_service
                    .as_ref()
                    .and_then(|factory| factory(&language_id, &project))
            })
        };
        let entries = descriptor.server_configs();
        if entries.is_empty() && existing_builtin.is_none() && builtin.is_none() {
            return Ok(None);
        }
        self.descriptors
            .insert(language_id.clone(), descriptor.clone());
        let project_facets = self.project(cx).map(|project| {
            let facets = project.facets();
            if entries.iter().any(|(_, base)| {
                !base.required_facets.is_empty() && !facets.has_all(&base.required_facets)
            }) {
                facets.refresh();
            }
            facets
        });
        let external_allowed = self.allows_external(cx);
        let can_spawn = external_allowed && self.lsp_enabled && self.root.is_some();

        let mut services: Vec<Arc<dyn LanguageService>> = Vec::new();
        if let Some(service) = existing_builtin {
            services.push(service);
        } else if let Some(service) = builtin {
            services.push(self.ensure_builtin_slot(&language_id, service));
        }
        let mut first_error: Option<String> = None;
        for (server_id, base) in entries {
            if !base.required_facets.is_empty()
                && !project_facets
                    .as_ref()
                    .is_some_and(|facets| facets.has_all(&base.required_facets))
            {
                if self.servers.contains_key(&server_id)
                    || self.retry_tasks.contains_key(&server_id)
                {
                    self.stop_server(&server_id, "当前工程未启用所需语言能力", cx);
                }
                continue;
            }
            let config = self.configured_server(&language_id, &server_id, &base, cx);
            self.resolved_configs
                .insert(server_id.clone(), config.clone());
            self.sync_health_config(&server_id, &language_id, &config);

            if !config.enabled {
                self.stop_server(&server_id, "设置中已禁用", cx);
                continue;
            }
            if !external_allowed {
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
            if !can_spawn || (already_failed && self.reported_failures.contains(&language_id)) {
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
            match crate::settings::schema::load_effective_language_server_override(
                &project, server_id,
            ) {
                Ok(Some(overlay)) => overlay.apply_to(&mut config),
                Ok(None) => {}
                Err(error) => {
                    let message = error.to_string();
                    keyide_platform::debug_log::warn_with_fields(
                        "读取语言服务器设置失败，使用默认配置",
                        [("server", server_id), ("error", message.as_str())],
                    );
                }
            }
        }
        apply_env_command_override(&mut config, language_id, server_id);
        self.apply_compile_db_arg(&mut config, language_id);
        config
    }

    fn apply_compile_db_arg(&self, config: &mut LanguageServerConfig, language_id: &str) {
        if !self
            .options
            .compile_commands_languages
            .contains(&language_id.to_string())
        {
            return;
        }
        let Some(dir) = self.compile_commands_dir.as_deref() else {
            return;
        };
        let arg = (self.options.compile_commands_arg)(dir);
        if !config.args.iter().any(|existing| existing == &arg) {
            config.args.push(arg);
        }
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
            &crate::runtime::dedicated_runtime(cx.background_executor()),
            language_id,
            &config,
            &self.workspace_folders,
            &self.options.client_info,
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
        keyide_platform::debug_log::error_with_fields(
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
        if !self.can_run_external(cx) || !health.enabled {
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
        if !self.can_run_external(cx)
            || !health.enabled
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
        if !self.facet_requirements_met(cx, &config.required_facets) {
            self.stop_server(server_id, "当前工程未启用所需语言能力", cx);
            return;
        }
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

    #[doc(hidden)]
    pub fn stop_server(&mut self, server_id: &str, reason: &str, cx: &mut Context<Self>) {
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

    fn facet_requirements_met(&self, cx: &gpui_kit::App, required: &[String]) -> bool {
        if required.is_empty() {
            return true;
        }
        self.project(cx).is_some_and(|project| {
            let facets = project.facets();
            facets.refresh();
            facets.has_all(required)
        })
    }

    fn reconcile_facets(&mut self, cx: &mut Context<Self>) {
        let descriptors: Vec<LanguageDescriptor> = self.descriptors.values().cloned().collect();
        let mut retry = Vec::new();
        for descriptor in &descriptors {
            for (server_id, base) in descriptor.server_configs() {
                if base.required_facets.is_empty() {
                    continue;
                }
                if !self.facet_requirements_met(cx, &base.required_facets) {
                    if self.servers.contains_key(&server_id)
                        || self.retry_tasks.contains_key(&server_id)
                    {
                        self.stop_server(&server_id, "工程语言特性已停用", cx);
                    }
                } else if !self.servers.contains_key(&server_id) && !retry.contains(descriptor) {
                    retry.push(descriptor.clone());
                }
            }
        }
        for descriptor in retry {
            let _ = self.ensure_server(&descriptor, cx);
        }
        cx.notify();
    }

    fn push_server_log(&mut self, server_id: &str, line: impl Into<String>) {
        let line = line.into();
        keyide_platform::debug_log::info(format!("语言服务 [{server_id}]: {line}"));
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

    fn aggregate_diagnostics(
        &self,
        language_id: &str,
        path: &Path,
        document_version: Option<i64>,
    ) -> (Vec<PlatformDiagnostic>, Vec<PlatformDiagnostic>) {
        let mut unversioned = Vec::new();
        let mut versioned = Vec::new();
        for slot in self.servers.values() {
            if slot.language_id != language_id {
                continue;
            }
            let Some(diagnostics) = slot.diagnostics.get(path) else {
                continue;
            };
            let out = match diagnostics.version {
                None => &mut unversioned,
                Some(version) if Some(version) == document_version => &mut versioned,
                Some(_) => continue,
            };
            for diagnostic in &diagnostics.items {
                if !out.contains(diagnostic) {
                    out.push(diagnostic.clone());
                }
            }
        }
        (unversioned, versioned)
    }

    /// 设置页应用后热重载：比较已解析配置，配置变化或启停切换的服务器槽位立即重启。
    pub fn reload_settings(&mut self, project: &Project, cx: &mut Context<Self>) {
        let effective =
            match crate::settings::schema::load_effective_language_server_settings(project) {
                Ok(settings) => settings,
                Err(error) => {
                    let message = error.to_string();
                    keyide_platform::debug_log::warn_with_fields(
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
                self.apply_compile_db_arg(&mut next, &descriptor.id);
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
        self.reload_builtin_services(project, cx);
        cx.notify();
    }

    /// 重装当前已打开语言的平台内置服务（如 JSON Schema 校验），并刷新打开文档的诊断。
    fn reload_builtin_services(&mut self, project: &Project, cx: &mut Context<Self>) {
        let Some(factory) = self.options.builtin_language_service.clone() else {
            return;
        };
        let language_ids: Vec<String> = self.descriptors.keys().cloned().collect();
        for language_id in language_ids {
            let Some(service) = factory(&language_id, project) else {
                continue;
            };
            let server_id = builtin_server_id(&language_id);
            let service = self.ensure_builtin_slot(&language_id, service);
            let editor = self.editor.clone();
            let language = language_id.clone();
            editor.update(cx, |session, cx| {
                session.rebind_language_service_for_language(&language, service.clone(), cx);
            });
            self.request_pull_diagnostics(&server_id, cx);
        }
    }

    fn ensure_builtin_slot(
        &mut self,
        language_id: &str,
        service: Arc<dyn LanguageService>,
    ) -> Arc<dyn LanguageService> {
        let server_id = builtin_server_id(language_id);
        let config = LanguageServerConfig::new("builtin");
        let mut health = LanguageServerHealth::new(&server_id, language_id, &config);
        health.enabled = true;
        health.state = LanguageState::Running;
        self.health.insert(server_id.clone(), health);
        self.resolved_configs.insert(server_id.clone(), config);
        self.servers.insert(
            server_id.clone(),
            ServerSlot {
                _server: None,
                service: service.clone(),
                _event_task: None,
                _workspace_symbol_task: None,
                _pull_diagnostics_task: None,
                language_id: language_id.to_string(),
                state: LanguageState::Running,
                readiness: None,
                diagnostics: HashMap::new(),
            },
        );
        self.push_server_log(&server_id, "内置语言服务已就绪");
        service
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
            .filter(|tab| tab.language_id() == Some(slot.language_id.as_str()))
            .map(|tab| tab.path().to_path_buf())
            .collect();
        if paths.is_empty() {
            return;
        }
        let editor = self.editor.clone();
        let task = cx.spawn(async move |_weak, cx| {
            for path in paths {
                let service = service.clone();
                let path_for_pull = path.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { service.pull_diagnostics(&path_for_pull).await })
                    .await;
                if let Ok(diagnostics) = result {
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

    #[doc(hidden)]
    pub fn on_event(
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
                        keyide_platform::debug_log::error_with_fields(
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
                version,
                diagnostics,
            } => {
                let editor = self.editor.clone();
                let document_version = editor
                    .read(cx)
                    .documents()
                    .and_then(|documents| documents.get(&path))
                    .and_then(|document| i64::try_from(document.borrow().version()).ok());
                if version.is_some() && version != document_version {
                    return;
                }
                let Some(slot) = self.servers.get_mut(server_id) else {
                    return;
                };
                if diagnostics.is_empty() {
                    slot.diagnostics.remove(&path);
                } else {
                    slot.diagnostics.insert(
                        path.clone(),
                        PublishedDiagnostics {
                            version,
                            items: diagnostics,
                        },
                    );
                }
                let (unversioned, versioned) =
                    self.aggregate_diagnostics(language_id, &path, document_version);
                editor.update(cx, |session, cx| {
                    session.apply_published_diagnostics(
                        &path,
                        document_version,
                        unversioned,
                        versioned,
                        cx,
                    );
                });
            }
            LanguageEvent::Log(line) => {
                self.push_server_log(server_id, line);
                cx.notify();
            }
            LanguageEvent::ProgressEnd { token } => {
                if !self.servers.contains_key(server_id) {
                    return;
                }
                self.push_server_log(server_id, format!("进度结束：{token}"));
                self.request_pull_diagnostics(server_id, cx);
                let editor = self.editor.clone();
                let language = language_id.to_string();
                editor.update(cx, |session, cx| {
                    session.refresh_language_features_for_language(&language, cx);
                });
                cx.notify();
            }
            LanguageEvent::WorkspaceDiagnosticsRefresh => {
                if !self.servers.contains_key(server_id) {
                    return;
                }
                self.request_pull_diagnostics(server_id, cx);
                let editor = self.editor.clone();
                let language = language_id.to_string();
                editor.update(cx, |session, cx| {
                    session.refresh_language_features_for_language(&language, cx);
                });
                cx.notify();
            }
        }
    }

    #[doc(hidden)]
    pub fn install_test_server(&mut self, language_id: &str, service: Arc<dyn LanguageService>) {
        let config = LanguageServerConfig::new("test-server");
        self.insert_test_slot(language_id, language_id, service, config);
    }

    #[doc(hidden)]
    pub fn install_test_server_for_descriptor(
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

fn builtin_server_id(language_id: &str) -> String {
    format!("builtin:{language_id}")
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
    let normalized: PathBuf = path.components().collect();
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

impl crate::runtime::window_services::WindowService for LanguageRuntime {
    fn open_project(
        &mut self,
        root: Option<std::path::PathBuf>,
        project: &keyide_platform::application::Project,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        LanguageRuntime::open_project(self, root, project, cx);
    }
}
