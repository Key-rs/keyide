//! 语言服务运行时（产品侧 GPUI Entity）：按语言懒启动 LSP 服务器、维护进程生命周期、
//! 接入工程 Readiness，并把诊断事件写回编辑器标签。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, Entity, Task};
use keyide_platform::language::LspServer;
use keyide_platform::language::{
    LanguageDescriptor, LanguageEvent, LanguageEventStream, LanguageServerConfig, LanguageService,
    LanguageState,
};
use keyide_platform::readiness::{ReadinessGuard, ReadinessKind};

use crate::editor_session::EditorSession;

struct ServerSlot {
    _server: LspServer,
    service: Arc<dyn LanguageService>,
    _event_task: Task<()>,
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
        }
    }

    /// 当前工程根（用于诊断/测试）。
    #[allow(dead_code)]
    pub fn root(&self) -> Option<&std::path::Path> {
        self.root.as_deref()
    }

    /// 切换工程根：关停旧服务器（旧 ReadinessGuard 随槽位 drop）并清掉失败记忆。
    pub fn set_root(&mut self, root: Option<PathBuf>, _cx: &mut Context<Self>) {
        if self.root == root {
            return;
        }
        self.root = root;
        self.compile_commands_dir = None;
        self.servers.clear();
        self.reported_failures.clear();
    }

    /// 记录构建导入产出的 `compile_commands.json` 所在目录；c/cpp 下次启动 clangd 时带上
    /// `--compile-commands-dir`，并丢弃旧会话以便重新协商。
    pub fn set_compile_commands_dir(&mut self, dir: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.compile_commands_dir == dir {
            return;
        }
        self.compile_commands_dir = dir;
        for language_id in ["c", "cpp"] {
            self.servers.remove(language_id);
            self.reported_failures.remove(language_id);
        }
        cx.notify();
    }

    /// 丢弃某语言当前会话与失败记忆，下次 `ensure_server` 重新 spawn（重启入口）。
    #[allow(dead_code)]
    pub fn restart_language(&mut self, language_id: &str) {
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
                        _server: server,
                        service: service.clone(),
                        _event_task: event_task,
                        state: LanguageState::Starting,
                        readiness,
                    },
                );
                Ok(Some(service))
            }
            Err(error) => {
                drop(readiness);
                let reason = error.to_string();
                self.reported_failures.insert(language_id);
                eprintln!("keyide: 语言服务不可用，已降级为仅语法高亮: {reason}");
                Err(reason)
            }
        }
    }

    fn on_event(&mut self, language_id: &str, event: LanguageEvent, cx: &mut Context<Self>) {
        match event {
            LanguageEvent::StateChanged(state) => {
                if let Some(slot) = self.servers.get_mut(language_id) {
                    slot.state = state.clone();
                    if !matches!(state, LanguageState::Starting) {
                        slot.readiness = None;
                    }
                    if let LanguageState::Failed(reason) = &state {
                        eprintln!("keyide: 语言服务器 [{language_id}] 失败: {reason}");
                    }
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
                eprintln!("keyide: 语言服务 [{language_id}]: {line}");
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
