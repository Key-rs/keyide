//! 语言服务运行时（产品侧 GPUI Entity）：按语言懒启动 LSP 服务器、维护进程生命周期、
//! 接入工程 Readiness，并把诊断事件写回编辑器标签。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, Entity, Task};
use keyide_platform::application::Project;
use keyide_platform::language::LspServer;
use keyide_platform::language::{
    LanguageDescriptor, LanguageEvent, LanguageEventStream, LanguageServerConfig, LanguageService,
    LanguageState,
};
use keyide_platform::readiness::{ReadinessGuard, ReadinessKind};

use crate::editor_session::EditorSession;

struct ServerSlot {
    _server: Option<LspServer>,
    service: Arc<dyn LanguageService>,
    _event_task: Option<Task<()>>,
    _workspace_symbol_task: Option<Task<()>>,
    _pull_diagnostics_task: Option<Task<()>>,
    state: LanguageState,
    /// 启动/初始化期间持有工程级 `Indexing`；进入 Running/Failed/Stopped 或槽位销毁时释放。
    readiness: Option<ReadinessGuard>,
}

pub struct LanguageRuntime {
    editor: Entity<EditorSession>,
    root: Option<PathBuf>,
    lsp_enabled: bool,
    compile_commands_dir: Option<PathBuf>,
    servers: HashMap<String, ServerSlot>,
    reported_failures: HashSet<String>,
    workspace_symbol_generation: u64,
    _model_task: Option<Task<()>>,
}

impl LanguageRuntime {
    pub fn new(editor: Entity<EditorSession>, lsp_enabled: bool, _cx: &mut Context<Self>) -> Self {
        Self {
            editor,
            root: None,
            lsp_enabled,
            compile_commands_dir: None,
            servers: HashMap::new(),
            reported_failures: HashSet::new(),
            workspace_symbol_generation: 0,
            _model_task: None,
        }
    }

    /// 当前工程根（用于诊断/测试）。
    #[allow(dead_code)]
    pub fn root(&self) -> Option<&std::path::Path> {
        self.root.as_deref()
    }

    /// 切换工程根：关停旧服务器（旧 ReadinessGuard 随槽位 drop）并清掉失败记忆。
    pub fn set_root(&mut self, root: Option<PathBuf>, _cx: &mut Context<Self>) {
        self._model_task = None;
        if self.root == root {
            return;
        }
        self.root = root;
        self.compile_commands_dir = None;
        self.workspace_symbol_generation = self.workspace_symbol_generation.wrapping_add(1);
        self.servers.clear();
        self.reported_failures.clear();
    }

    /// 绑定工程：设置根、从 WorkspaceModel 恢复编译数据库，并订阅模型事件同步后续编辑。
    pub fn open_project(
        &mut self,
        root: Option<PathBuf>,
        project: &Project,
        cx: &mut Context<Self>,
    ) {
        self.set_root(root, cx);
        let workspace = project.model().workspace();
        let database_dir = workspace
            .compile_commands
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        self.set_compile_commands_dir(database_dir, cx);
        let mut events = project.model().event_stream();
        self._model_task = Some(cx.spawn(async move |weak, cx| {
            while events.next().await.is_some() {
                if weak
                    .update(cx, |runtime, cx| {
                        let Some(project) = crate::kernel::project(cx) else {
                            return;
                        };
                        let workspace = project.model().workspace();
                        let database_dir = workspace
                            .compile_commands
                            .as_deref()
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

    /// 记录构建导入产出的 `compile_commands.json` 所在目录；c/cpp 下次启动 clangd 时带上
    /// `--compile-commands-dir`，并丢弃旧会话以便重新协商。
    pub fn set_compile_commands_dir(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.compile_commands_dir == dir {
            return;
        }
        self.compile_commands_dir = dir;
        self.workspace_symbol_generation = self.workspace_symbol_generation.wrapping_add(1);
        for language_id in ["c", "cpp"] {
            self.servers.remove(language_id);
            self.reported_failures.remove(language_id);
        }
        cx.notify();
    }

    /// 丢弃某语言当前会话与失败记忆，下次 `ensure_server` 重新 spawn（重启入口）。
    #[allow(dead_code)]
    pub fn restart_language(&mut self, language_id: &str) {
        self.workspace_symbol_generation = self.workspace_symbol_generation.wrapping_add(1);
        self.servers.remove(language_id);
        self.reported_failures.remove(language_id);
    }

    #[allow(dead_code)]
    pub fn server_state(&self, language_id: &str) -> Option<LanguageState> {
        self.servers.get(language_id).map(|slot| slot.state.clone())
    }

    #[cfg(test)]
    pub fn compile_commands_dir(&self) -> Option<&Path> {
        self.compile_commands_dir.as_deref()
    }

    /// 确保某语言服务器已启动。无服务器配置/未启用/无工程根时返回 `Ok(None)`；
    /// 启动失败只在首次返回 `Err(reason)`（后续文件静默降级，避免重复通知）。
    pub fn ensure_server(
        &mut self,
        descriptor: &LanguageDescriptor,
        cx: &mut Context<Self>,
    ) -> Result<Option<Arc<dyn LanguageService>>, String> {
        let Some(config) = descriptor.server.as_ref() else {
            return Ok(None);
        };
        let language_id = descriptor.id.clone();
        if let Some(slot) = self.servers.get(&language_id) {
            match &slot.state {
                LanguageState::Failed(_) | LanguageState::Stopped => {
                    self.servers.remove(&language_id);
                }
                _ => return Ok(Some(slot.service.clone())),
            }
        }
        if !self.lsp_enabled || self.root.is_none() {
            return Ok(None);
        }
        if self.reported_failures.contains(&language_id) {
            return Ok(None);
        }

        let mut config = config.clone();
        let env_key = format!(
            "KEYIDE_LANGUAGE_SERVER_{}",
            language_id.to_ascii_uppercase().replace(['-', '.'], "_")
        );
        if let Ok(command) = std::env::var(&env_key)
            && !command.trim().is_empty()
        {
            config.command = command;
        }
        apply_compile_commands_dir(
            &mut config,
            &language_id,
            self.compile_commands_dir.as_deref(),
        );
        let readiness = crate::kernel::project(cx)
            .map(|project| project.readiness().begin(ReadinessKind::Indexing));
        let root = self.root.clone();
        match LspServer::spawn(cx.background_executor(), &language_id, &config, root) {
            Ok((server, lsp_service, events)) => {
                let service: Arc<dyn LanguageService> = Arc::new(lsp_service);
                let event_task = spawn_event_task(language_id.clone(), events, cx);
                self.servers.insert(
                    language_id,
                    ServerSlot {
                        _server: Some(server),
                        service: service.clone(),
                        _event_task: Some(event_task),
                        _workspace_symbol_task: None,
                        _pull_diagnostics_task: None,
                        state: LanguageState::Starting,
                        readiness,
                    },
                );
                Ok(Some(service))
            }
            Err(error) => {
                drop(readiness);
                let reason = error.to_string();
                crate::debug_log::error_with_fields(
                    "语言服务不可用，已降级为仅语法高亮",
                    [
                        ("language", language_id.as_str()),
                        ("reason", reason.as_str()),
                    ],
                );
                self.reported_failures.insert(language_id);
                Err(reason)
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn install_test_server(
        &mut self,
        language_id: &str,
        service: Arc<dyn LanguageService>,
    ) {
        self.servers.insert(
            language_id.to_string(),
            ServerSlot {
                _server: None,
                service,
                _event_task: None,
                _workspace_symbol_task: None,
                _pull_diagnostics_task: None,
                state: LanguageState::Starting,
                readiness: None,
            },
        );
    }

    /// 语言服务器进入 Running 后拉取 `workspace/symbol` 并写入工程符号索引。
    ///
    /// 结果按 `workspace_symbol_generation` 校验，切换工程/重启服务器后的迟到响应直接丢弃。
    fn request_workspace_symbols(&mut self, language_id: &str, cx: &mut Context<Self>) {
        let Some(slot) = self.servers.get(language_id) else {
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
                let Some(project) = crate::kernel::project(cx) else {
                    return;
                };
                if project.index().apply_lsp_workspace_symbols(symbols) > 0 {
                    cx.notify();
                }
            });
        });
        if let Some(slot) = self.servers.get_mut(language_id) {
            slot._workspace_symbol_task = Some(task);
        }
    }

    /// 服务器声明 pull diagnostics 时，为当前打开的编辑器标签拉取诊断并写回。
    fn request_pull_diagnostics(&mut self, language_id: &str, cx: &mut Context<Self>) {
        let Some(slot) = self.servers.get(language_id) else {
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
        if let Some(slot) = self.servers.get_mut(language_id) {
            slot._pull_diagnostics_task = Some(task);
        }
    }

    fn on_event(&mut self, language_id: &str, event: LanguageEvent, cx: &mut Context<Self>) {
        match event {
            LanguageEvent::StateChanged(state) => {
                let became_running = matches!(state, LanguageState::Running);
                if let Some(slot) = self.servers.get_mut(language_id) {
                    slot.state = state.clone();
                    if !matches!(state, LanguageState::Starting) {
                        slot.readiness = None;
                    }
                    if let LanguageState::Failed(reason) = &state {
                        crate::debug_log::error_with_fields(
                            "语言服务器失败",
                            [("language", language_id), ("reason", reason.as_str())],
                        );
                    }
                }
                if became_running {
                    self.request_workspace_symbols(language_id, cx);
                    self.request_pull_diagnostics(language_id, cx);
                    let editor = self.editor.clone();
                    editor.update(cx, |session, cx| {
                        let editors: Vec<_> = session
                            .tabs()
                            .iter()
                            .map(|tab| tab.editor().clone())
                            .collect();
                        for editor in editors {
                            editor.update(cx, |state, cx| state.refresh(cx));
                        }
                        cx.notify();
                    });
                }
                cx.notify();
            }
            LanguageEvent::Diagnostics {
                path, diagnostics, ..
            } => {
                let editor = self.editor.clone();
                editor.update(cx, |session, cx| {
                    session.apply_diagnostics(&path, &diagnostics, cx);
                });
            }
            LanguageEvent::Log(line) => {
                crate::debug_log::info(format!("语言服务 [{language_id}]: {line}"));
            }
        }
    }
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
    language_id: String,
    mut events: LanguageEventStream,
    cx: &mut Context<LanguageRuntime>,
) -> Task<()> {
    cx.spawn(async move |weak, cx| {
        while let Some(event) = events.next().await {
            if weak
                .update(cx, |runtime, cx| {
                    runtime.on_event(&language_id, event, cx);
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
    fn missing_server_command_degrades_once_and_releases_readiness(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let editor = cx.update(|cx| crate::workspace_session::editor(cx).expect("编辑器会话"));
        let root = temp_root("missing");
        let runtime = cx.update(|cx| cx.new(|cx| LanguageRuntime::new(editor, true, cx)));
        cx.update(|cx| {
            runtime.update(cx, |runtime, cx| runtime.set_root(Some(root.clone()), cx));
        });
        assert_eq!(
            cx.read(|cx| runtime.read(cx).root().map(PathBuf::from)),
            Some(root.clone())
        );

        let descriptor = LanguageDescriptor::new("rust", "Rust", [FileType::Rust])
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

        // 同一语言后续文件静默降级（不再重复 Err/通知）。
        let second = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        assert!(matches!(second, Ok(None)));

        // 显式重启后可重新尝试并再次报告一次失败。
        cx.update(|cx| runtime.update(cx, |runtime, _| runtime.restart_language("rust")));
        let third = cx
            .update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&descriptor, cx)));
        assert!(third.is_err());

        // 没有 server 配置的语言（如纯文本）永远返回 Ok(None)。
        let plain = LanguageDescriptor::new("text", "Plain Text", [FileType::Text]);
        let plain_result =
            cx.update(|cx| runtime.update(cx, |runtime, cx| runtime.ensure_server(&plain, cx)));
        assert!(matches!(plain_result, Ok(None)));
        std::fs::remove_dir_all(root).ok();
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
        .with_compile_commands(Some(root.join("build/compile_commands.json")));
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
        next.compile_commands = Some(root.join("out/compile_commands.json"));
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
    fn diagnostics_events_reach_the_open_editor_tab(cx: &mut TestAppContext) {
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
                runtime.on_event(
                    "rust",
                    LanguageEvent::Diagnostics {
                        path: file.clone(),
                        version: Some(1),
                        diagnostics,
                    },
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
        });
        std::fs::remove_dir_all(root).ok();
    }
}
